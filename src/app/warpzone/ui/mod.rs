//! *(VERA, Warpzone fork)* The warp menu of docs/warp-menu.md
//! (2026-11-17), built on the kit's model through libwarpzone
//! (`wz_warpui_*`, kit `warp_ui`): the kit decides what the menu shows and
//! does on every press; VERA draws its view the way the Warpzone prototype
//! (docs/warp-menu/prototype.html) draws it ([`draw`], [`cards_draw`]),
//! feeds keyboard, mouse and every controller, and carries out its events
//! (`super::wpmenu`). "Who plays?" as one big controller ([`who_plays`],
//! the kit's model through `wz_whoplays_*`, libwarpzone 0.3.46) is drawn by
//! [`who_draw`].

pub(crate) mod art;
pub(crate) mod canvas;
pub(crate) mod skin;
mod beta_covers;
mod cards_draw;
pub(crate) mod draw;
pub(crate) mod view;
pub(crate) mod who_draw;
pub(crate) mod who_plays;

use std::collections::HashMap;
use std::ffi::c_char;
use std::sync::Arc;
use std::time::Instant;

use super::ffi::{self, UiApi, WarpSaves, WarpUi, c};
use super::panel_overlay::CanvasLayer;
use draw::{Extra, Hit, Scroll};
use view::View;

/// A stick counts as a d-pad press from this much deflection on (kit `STICK_THRESHOLD`).
pub(crate) const STICK_THRESHOLD: f32 = 0.6;
/// Held directions repeat (kit `REPEAT_FIRST_MS`, `REPEAT_MS`).
const REPEAT_FIRST_MS: u32 = 320;
const REPEAT_MS: u32 = 140;

/// Where an input came from (the kit's `Source`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Pad = 0,
    Keyboard = 1,
    Pointer = 2,
}

/// The kit's intents.
pub(crate) const UP: &str = "up";
pub(crate) const DOWN: &str = "down";
pub(crate) const LEFT: &str = "left";
pub(crate) const RIGHT: &str = "right";
pub(crate) const ACCEPT: &str = "accept";
pub(crate) const BACK: &str = "back";

fn repeats(intent: &str) -> bool {
    matches!(intent, UP | DOWN | LEFT | RIGHT)
}

/// One held direction of one controller.
struct Held {
    intent: &'static str,
    next: u32,
}

/// The menu: the kit's model, its last view, and what VERA drew of it.
pub(crate) struct Host {
    api: &'static UiApi,
    ui: *mut WarpUi,
    saves: *mut WarpSaves,
    pub extra: Extra,
    pub view: View,
    view_json: String,
    sent: HashMap<&'static str, String>,
    scroll: Scroll,
    text: canvas::Text,
    layer: Option<CanvasLayer>,
    generation: u64,
    drawn: Option<(String, u32, u32)>,
    hits: Vec<Hit>,
    held: HashMap<String, Held>,
    last_tick: Instant,
    /// The pointer, window pixels.
    pub pointer: (f32, f32),
    /// "Who plays?" while it is open.
    pub who: Option<Who>,
}

/// The open "Who plays?".
pub(crate) struct Who {
    pub model: who_plays::WhoPlays,
    pub why: String,
    /// The input mouse and keyboard act as.
    pub active: String,
    hits: Vec<Hit>,
    /// A message over it, and until when.
    pub toast: Option<(String, Instant)>,
    /// Stick directions last seen per input (a press when it changes).
    sticks: HashMap<String, (Option<who_plays::WpButton>, Option<who_plays::WpButton>)>,
}

impl Drop for Host {
    fn drop(&mut self) {
        // SAFETY: handles this host created and owns.
        unsafe {
            (self.api.wz_warpui_free)(self.ui);
            if !self.saves.is_null() {
                (self.api.wz_warp_saves_free)(self.saves);
            }
        }
    }
}

impl Host {
    /// A menu for this game (`setup`: the kit's `Setup` as JSON) with its
    /// saves in `saves_dir`.
    pub(crate) fn new(setup: &str, saves_dir: &std::path::Path) -> Option<Host> {
        let api = ffi::ui_api()?;
        // SAFETY: a NUL-terminated JSON string; NULL on error.
        let ui = unsafe { (api.wz_warpui_new)(c(setup).as_ptr()) };
        if ui.is_null() {
            log::warn!("Warpzone: warp menu setup refused: {}", ffi::api().map(ffi::last_error).unwrap_or_default());
            return None;
        }
        let _ = std::fs::create_dir_all(saves_dir);
        // SAFETY: a path string; NULL on error.
        let saves = unsafe { (api.wz_warp_saves_open)(c(&saves_dir.to_string_lossy()).as_ptr()) };
        Some(Host {
            api,
            ui,
            saves,
            extra: Extra::default(),
            view: View::default(),
            view_json: String::new(),
            sent: HashMap::new(),
            scroll: Scroll::default(),
            text: canvas::Text::new(),
            layer: None,
            generation: 0,
            drawn: None,
            hits: Vec::new(),
            held: HashMap::new(),
            last_tick: Instant::now(),
            pointer: (0.0, 0.0),
            who: None,
        })
    }

    pub(crate) fn api(&self) -> &'static UiApi {
        self.api
    }

    /// Tells the kit `what` ("seats", "inputs", "accounts", "main", "figures",
    /// "saves", "switch", "figure_values", "remote") when it changed.
    pub(crate) fn set(&mut self, what: &'static str, json: String) {
        if self.sent.get(what) == Some(&json) {
            return;
        }
        // SAFETY: a live handle and NUL-terminated strings.
        let r = unsafe { (self.api.wz_warpui_set_json)(self.ui, c(what).as_ptr(), c(&json).as_ptr()) };
        if r != 0 {
            log::warn!("Warpzone: warp menu refused {what}: {}", ffi::api().map(ffi::last_error).unwrap_or_default());
        }
        self.sent.insert(what, json);
    }

    /// The option change the game applied (`{"game":{"id","value"}}` ...).
    pub(crate) fn apply_option(&mut self, change: &str) {
        // SAFETY: as above.
        unsafe { (self.api.wz_warpui_apply_option)(self.ui, c(change).as_ptr()) };
    }

    pub(crate) fn open(&mut self, player: Option<u32>, tab: Option<&str>) {
        let tab = tab.map(c);
        // SAFETY: as above.
        unsafe { (self.api.wz_warpui_open)(self.ui, player.map_or(-1, i64::from), ffi::c_opt(tab.as_ref())) };
        self.held.clear();
        self.refresh();
    }

    pub(crate) fn is_open(&self) -> bool {
        // SAFETY: a live handle.
        unsafe { (self.api.wz_warpui_is_open)(self.ui) != 0 }
    }

    /// One intent from one controller (`source`: who sent it).
    pub(crate) fn input(&mut self, controller: &str, intent: &str, source: Source) {
        // SAFETY: as above.
        unsafe { (self.api.wz_warpui_input)(self.ui, c(controller).as_ptr(), c(intent).as_ptr(), source as i32) };
        self.refresh();
    }

    /// A direction pressed (`true`) or let go: one press now, repeats while held.
    pub(crate) fn hold(&mut self, controller: &str, intent: &'static str, down: bool, source: Source) {
        if down {
            self.input(controller, intent, source);
            if repeats(intent) {
                self.held.insert(controller.to_owned(), Held { intent, next: REPEAT_FIRST_MS });
            }
        } else if self.held.get(controller).is_some_and(|h| h.intent == intent) {
            self.held.remove(controller);
        }
    }

    pub(crate) fn type_text(&mut self, text: &str) {
        // SAFETY: as above.
        unsafe { (self.api.wz_warpui_type_text)(self.ui, c(text).as_ptr()) };
        self.refresh();
    }

    pub(crate) fn backspace(&mut self) {
        // SAFETY: as above.
        unsafe { (self.api.wz_warpui_backspace)(self.ui) };
        self.refresh();
    }

    pub(crate) fn toast(&mut self, text: &str) {
        // SAFETY: as above.
        unsafe { (self.api.wz_warpui_toast)(self.ui, c(text).as_ptr()) };
        self.refresh();
    }

    pub(crate) fn cards_focus(&mut self, controller: &str, seat: u32) {
        // SAFETY: as above.
        unsafe { (self.api.wz_warpui_cards_focus)(self.ui, c(controller).as_ptr(), seat) };
        self.refresh();
    }

    pub(crate) fn remap_press(&mut self, physical: &str) {
        // SAFETY: as above.
        unsafe { (self.api.wz_warpui_remap_press)(self.ui, c(physical).as_ptr()) };
        self.refresh();
    }

    pub(crate) fn show_main_switch(&mut self, player: u32, rows: &str, has_progress: bool) {
        // SAFETY: as above.
        unsafe { (self.api.wz_warpui_show_main_switch)(self.ui, player, c(rows).as_ptr(), has_progress as i32) };
        self.refresh();
    }

    /// Time: held directions repeat, toasts and the map's quiet time run out.
    pub(crate) fn tick(&mut self) {
        let now = Instant::now();
        let ms = now.duration_since(self.last_tick).as_millis().min(1000) as u32;
        self.last_tick = now;
        if ms == 0 {
            return;
        }
        let mut repeat = Vec::new();
        for (k, h) in &mut self.held {
            if h.next <= ms {
                h.next = REPEAT_MS.saturating_sub(ms - h.next).max(1);
                repeat.push((k.clone(), h.intent));
            } else {
                h.next -= ms;
            }
        }
        for (k, i) in repeat {
            let source = if k == "keyboard" { Source::Keyboard } else { Source::Pad };
            self.input(&k, i, source);
        }
        // SAFETY: a live handle.
        unsafe { (self.api.wz_warpui_tick)(self.ui, ms) };
        if let Some(w) = &mut self.who {
            let events = w.model.tick(ms);
            WHO_EVENTS.with_borrow_mut(|e| e.extend(events));
        }
        self.refresh();
    }

    /// The kit's events since the last call (JSON each).
    pub(crate) fn events(&mut self) -> Vec<serde_json::Value> {
        let mut out = Vec::new();
        loop {
            let ev = ffi::buffered(|buf, cap| unsafe { (self.api.wz_warpui_next_event)(self.ui, buf, cap) });
            if ev.is_empty() {
                break;
            }
            match serde_json::from_str(&ev) {
                Ok(v) => out.push(v),
                Err(e) => log::warn!("Warpzone: warp menu event {ev}: {e}"),
            }
        }
        out
    }

    fn refresh(&mut self) {
        let json = ffi::buffered(|buf, cap| unsafe { (self.api.wz_warpui_view_json)(self.ui, buf, cap) });
        if json != self.view_json {
            match serde_json::from_str::<View>(&json) {
                Ok(v) => self.view = v,
                Err(e) => log::warn!("Warpzone: warp menu view: {e}"),
            }
            self.view_json = json;
        }
    }

    /// The focused cell's kind (`name_field` takes typed text).
    pub(crate) fn focused_kind(&self) -> Option<&str> {
        self.view.rows.iter().flat_map(|r| r.cells.iter()).find(|c| c.focused).map(|c| c.kind.as_str())
    }

    /// The picture of the menu at this size (redrawn only when it changed).
    pub(crate) fn layer(&mut self, width: u32, height: u32) -> Option<CanvasLayer> {
        let open = self.view.open || self.who.is_some();
        if !open || width == 0 || height == 0 {
            self.layer = None;
            self.drawn = None;
            return None;
        }
        let who_key = self.who.as_ref().map(|w| format!("{:?}{:?}{}{:?}", w.model.view_text(), w.model.countdown().map(|c| c.div_ceil(1000)), w.active, w.toast.as_ref().map(|t| (&t.0, Instant::now() < t.1)))).unwrap_or_default();
        let key = format!("{}|{who_key}|{:?}", self.view_json, extra_key(&self.extra));
        if self.drawn.as_ref().is_some_and(|(k, w, h)| *k == key && *w == width && *h == height) {
            return self.layer.clone();
        }
        let mut canvas = canvas::Canvas::new(width, height, &mut self.text)?;
        if let Some(w) = &mut self.who {
            let colour = |id: &str| account_colour(id);
            if w.toast.as_ref().is_some_and(|(_, until)| Instant::now() >= *until) {
                w.toast = None;
            }
            let toast = w.toast.as_ref().map(|(t, _)| t.as_str());
            let look = who_draw::WhoLook { why: &w.why, colour: &colour, active: &w.active, toast };
            w.hits = who_draw::draw(&mut canvas, &mut w.model, &look);
            self.hits.clear();
        } else {
            self.hits = draw::draw(&mut canvas, &self.view, &self.extra, &mut self.scroll);
        }
        let (rgba, w, h) = canvas.into_rgba();
        log::debug!("Warpzone: warp menu drawn at {w}x{h}");
        self.generation += 1;
        let layer = CanvasLayer { rgba: Arc::new(rgba), width: w, height: h, generation: self.generation };
        self.layer = Some(layer.clone());
        self.drawn = Some((key, width, height));
        Some(layer)
    }

    /// A click at window pixels (the canvas is the window's size).
    pub(crate) fn click(&mut self, x: f32, y: f32) -> Option<String> {
        if let Some(w) = &self.who {
            return w.hits.iter().rev().find(|h| x >= h.x && y >= h.y && x < h.x + h.w && y < h.y + h.h).map(|h| h.target.clone());
        }
        let hit = self.hits.iter().rev().find(|h| x >= h.x && y >= h.y && x < h.x + h.w && y < h.y + h.h)?.target.clone();
        Some(hit)
    }

    /// Sends a click target the kit understands.
    pub(crate) fn kit_click(&mut self, target: &str) {
        // SAFETY: a live handle and a NUL-terminated JSON string.
        unsafe { (self.api.wz_warpui_click)(self.ui, c(target).as_ptr()) };
        self.refresh();
    }

    /// The mouse wheel over the open tab.
    pub(crate) fn wheel(&mut self, lines: f32) {
        self.scroll.body = (self.scroll.body - lines * 48.0).max(0.0);
        self.drawn = None;
    }

    // ---- saves ------------------------------------------------------------

    pub(crate) fn saves_list(&self) -> String {
        if self.saves.is_null() {
            return "[]".into();
        }
        ffi::buffered(|buf, cap| unsafe { (self.api.wz_warp_saves_list_json)(self.saves, buf, cap) })
    }

    /// Adds a save (entry JSON as the kit's `SaveEntry` without id); its id.
    pub(crate) fn saves_add(&mut self, entry: &str, data: &[u8]) -> Option<String> {
        if self.saves.is_null() {
            return None;
        }
        let mut id = vec![0u8; 256];
        // SAFETY: a live handle, NUL-terminated JSON, a byte buffer and an id buffer.
        let r = unsafe { (self.api.wz_warp_saves_add)(self.saves, c(entry).as_ptr(), data.as_ptr(), data.len(), id.as_mut_ptr().cast::<c_char>(), id.len()) };
        if r != 0 {
            log::warn!("Warpzone: saving into the save list failed: {}", ffi::api().map(ffi::last_error).unwrap_or_default());
            return None;
        }
        let end = id.iter().position(|b| *b == 0).unwrap_or(id.len());
        Some(String::from_utf8_lossy(&id[..end]).into_owned())
    }

    pub(crate) fn saves_read(&self, id: &str) -> Option<Vec<u8>> {
        if self.saves.is_null() {
            return None;
        }
        let id = c(id);
        // SAFETY: NULL buffer asks for the size.
        let n = unsafe { (self.api.wz_warp_saves_read)(self.saves, id.as_ptr(), std::ptr::null_mut(), 0) };
        if n <= 0 {
            return None;
        }
        let mut buf = vec![0u8; n as usize];
        let m = unsafe { (self.api.wz_warp_saves_read)(self.saves, id.as_ptr(), buf.as_mut_ptr(), buf.len()) };
        (m == n).then_some(buf)
    }

    pub(crate) fn saves_rename(&mut self, id: &str, name: &str) {
        if !self.saves.is_null() {
            // SAFETY: a live handle and NUL-terminated strings.
            unsafe { (self.api.wz_warp_saves_rename)(self.saves, c(id).as_ptr(), c(name).as_ptr()) };
        }
    }

    pub(crate) fn saves_delete(&mut self, id: &str) {
        if !self.saves.is_null() {
            // SAFETY: as above.
            unsafe { (self.api.wz_warp_saves_delete)(self.saves, c(id).as_ptr()) };
        }
    }

    // ---- who plays --------------------------------------------------------

    /// Open "Who plays?" for these local inputs (`ask`: who must answer).
    pub(crate) fn who_open(&mut self, inputs: Vec<who_plays::WpInput>, ask: Option<Vec<String>>, accounts: Vec<who_plays::WpAccount>, why: String) {
        let active = inputs.iter().find(|i| !i.pad).or(inputs.first()).map(|i| i.key.clone()).unwrap_or_default();
        let Some(model) = who_plays::WhoPlays::open(inputs, ask, accounts) else { return };
        self.who = Some(Who { model, why, active, hits: Vec::new(), toast: None, sticks: HashMap::new() });
        self.drawn = None;
    }

    /// One button of one local input.
    pub(crate) fn who_press(&mut self, input: &str, b: who_plays::WpButton) {
        if let Some(w) = &mut self.who {
            let events = w.model.press(input, b);
            WHO_EVENTS.with_borrow_mut(|e| e.extend(events));
        }
    }

    /// A stick of one input: a press when it points in a new direction.
    pub(crate) fn who_stick(&mut self, input: &str, left: bool, x: f32, y: f32) {
        let Some(w) = &mut self.who else { return };
        let b = who_plays::stick_button(left, x, y);
        let entry = w.sticks.entry(input.to_owned()).or_default();
        let last = if left { &mut entry.0 } else { &mut entry.1 };
        let was = *last;
        // Back to the middle (under about a third) forgets the direction.
        if b.is_none() && x.hypot(y) > 0.35 {
            return;
        }
        *last = b;
        if b.is_some() && b != was {
            let events = w.model.press(input, b.expect("some"));
            WHO_EVENTS.with_borrow_mut(|e| e.extend(events));
        }
    }

    /// A message over "Who plays?" for three seconds (the kit's toast time).
    pub(crate) fn who_toast(&mut self, text: &str) {
        if let Some(w) = &mut self.who {
            w.toast = Some((text.to_owned(), Instant::now() + std::time::Duration::from_millis(3000)));
        }
    }

    pub(crate) fn who_events(&mut self) -> Vec<who_plays::WpEvent> {
        WHO_EVENTS.with_borrow_mut(std::mem::take)
    }
}

thread_local! {
    static WHO_EVENTS: std::cell::RefCell<Vec<who_plays::WpEvent>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A stable colour per account: the prototype's colours, by the account's id.
pub(crate) fn account_colour(id: &str) -> canvas::Rgba {
    const COLORS: [u32; 12] = [0xe53935, 0x1e88e5, 0x43a047, 0xfdd835, 0x8e24aa, 0xfb8c00, 0x00acc1, 0xec407a, 0x795548, 0xeeeeee, 0x607d8b, 0xc0ca33];
    let h = id.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    canvas::hex(COLORS[(h % COLORS.len() as u32) as usize])
}

fn extra_key(x: &Extra) -> String {
    format!("{:?}{:?}{:?}{:?}{:?}{:?}{}", x.seats.len(), x.players.len(), x.save_text, x.subtitle, x.differ, x.seat_order, x.save_hint)
        + &x.seats.values().map(|s| format!("{:?}{}{}{}", s.colour, s.faction, s.ai, s.nobody)).collect::<String>()
}
