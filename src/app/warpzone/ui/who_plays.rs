//! *(VERA, Warpzone fork)* "Who plays?" as one big controller
//! (docs/warp-menu.md §4), through libwarpzone's C API (0.3.46,
//! `wz_whoplays_*`): the kit owns the state and the rules, VERA feeds every
//! press of every local input and the time, draws the view in its own style
//! (`who_draw.rs`) and carries out the [`WpEvent`]s. The types here are the
//! kit's, as the C API serialises them.

use crate::app::warpzone::ffi::{self, WhoApi, WhoPlaysHandle, c};
use serde::{Deserialize, Serialize};

/// A button of the drawn controller. Stick directions count as buttons
/// (the sticks are in four directions, the request: "Die Sticks bitte wieder
/// die verschiedenen Richtungen belegen").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WpButton {
    A,
    B,
    X,
    Y,
    DUp,
    DRight,
    DDown,
    DLeft,
    LUp,
    LRight,
    LDown,
    LLeft,
    RUp,
    RRight,
    RDown,
    RLeft,
    Lb,
    Rb,
    Lt,
    Rt,
    L3,
    R3,
    /// ☰ "Go": start at once.
    Start,
    /// ⧉ "List": everybody to the list and back.
    View,
}

/// An account of this device, in the order the accounts came (that order
/// gives out the buttons).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WpAccount {
    pub id: String,
    pub name: String,
}

/// What one input chose.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pick {
    Account(String),
    /// A guest; `None` = a new guest the game names ("Gast", "Gast 2").
    Guest(Option<String>),
}

/// One local input that can answer (keyboard/touch first, then controller 1, 2, …).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WpInput {
    /// Its stable key (`wz_controller_key`).
    pub key: String,
    /// "🎮2", "⌨".
    pub tag: String,
    /// A controller (or a handheld's built-in controls): it can be remapped.
    pub pad: bool,
    /// Who holds it now (at the start: the remembered assignment); pre-selected.
    pub current: Option<Pick>,
}

/// The two views; View switches everybody between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WpView {
    Pad,
    List,
}

/// An entry of the list: the accounts, then what only the list has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListItem {
    Account(usize),
    NewAccount,
    Guest,
    LinkCode,
    NotPlaying,
    Remap,
}

/// What someone types on the shared keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypeMode {
    NewAccount,
    LinkCode,
}

/// One typing input: its text and its cursor on the shared keyboard.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Typing {
    pub mode: TypeMode,
    pub text: String,
    pub row: usize,
    pub col: usize,
}

/// A key of the shared keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WpKey {
    Char(char),
    Backspace,
    Space,
    Done,
}

/// What one input's chip in the strip on top says.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputState {
    /// "tippt Namen …" / "tippt Link-Code …".
    Typing(TypeMode),
    /// "✓ Kim" (pressed here) or "Kim · bisher" (`pressed` false: pre-selected).
    Chosen { pick: Pick, pressed: bool },
    /// "spielt nicht mit".
    NotPlaying,
    /// "wählt noch …" (asked, nothing yet).
    Choosing,
}

/// Something for the game to toast; the model has already done its part.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Notice {
    /// "<account> ist zu <to> gewechselt · <from> hat niemanden".
    Moved { account: String, to: String, from: String },
    /// "<button> ist frei · ein neues Konto legst du unter ⧉ Liste an".
    ButtonFree(WpButton),
    /// "<name> gibt es schon · einfach in der Liste wählen".
    NameTaken(String),
    /// "Der Link-Code hat 6 Zeichen".
    LinkCodeShort,
    /// "<input> hat keine Knöpfe zum Zuordnen".
    NoButtons(String),
}

/// What the game does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WpEvent {
    Notice(Notice),
    /// Create the account `name` on this device, then
    /// [`WhoPlays::add_account`] and [`WhoPlays::choose`] it for `input`.
    NewAccount {
        input: String,
        name: String,
    },
    /// Check the link code (from the phone's Warpzone app "Konto › Gerät
    /// verbinden"); when it is good, [`WhoPlays::add_account`] and
    /// [`WhoPlays::choose`] the account for `input`.
    LinkCode {
        input: String,
        code: String,
    },
    /// Remap this controller's buttons, over the list.
    Remap {
        input: String,
    },
    /// Closed: seat these (in input order). `None` = does not play; a
    /// player who had that input keeps their figure, which waits.
    Started {
        picks: Vec<(String, Option<Pick>)>,
    },
}

/// An input as the view has it.
#[derive(Clone, Debug, Deserialize)]
pub struct InputView {
    pub key: String,
    pub tag: String,
    pub colour: usize,
    pub pressed: bool,
    pub cursor: Option<usize>,
    pub state: InputState,
}

/// An account as the view has it.
#[derive(Clone, Debug, Deserialize)]
pub struct AccountView {
    pub id: String,
    pub name: String,
    pub button: Option<WpButton>,
    pub chosen_by: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct TypingView {
    input: String,
    #[serde(flatten)]
    typing: Typing,
}

/// A button of the drawing: where it is (in the drawing's box), what it shows.
#[derive(Clone, Debug, Deserialize)]
pub struct ButtonView {
    pub button: WpButton,
    pub glyph: String,
    pub x: f32,
    pub y: f32,
    /// Its name stands left of the controller (else right).
    pub left: bool,
    /// A, B, X, Y: green, red, blue, yellow (RGB).
    pub face_colour: Option<u32>,
    pub account: Option<String>,
}

/// `wz_whoplays_view_json`.
#[derive(Clone, Debug, Deserialize)]
struct View {
    view: WpView,
    countdown: Option<u32>,
    inputs: Vec<InputView>,
    accounts: Vec<AccountView>,
    guests: Vec<String>,
    list: Vec<ListItem>,
    typing: Vec<TypingView>,
    /// The account buttons in give-out order, then View and Start.
    buttons: Vec<ButtonView>,
    keyboard: Vec<Vec<WpKey>>,
}

/// The open "Who plays?": the library's model and its last view.
pub struct WhoPlays {
    api: &'static WhoApi,
    handle: *mut WhoPlaysHandle,
    v: View,
    /// The view as the library wrote it (changes whenever the view does).
    text: String,
}

impl Drop for WhoPlays {
    fn drop(&mut self) {
        // SAFETY: the handle this value created and owns.
        unsafe { (self.api.wz_whoplays_free)(self.handle) };
    }
}

fn json<T: Serialize>(v: &T) -> std::ffi::CString {
    c(&serde_json::to_string(v).unwrap_or_else(|_| "null".into()))
}

fn button_name(b: WpButton) -> String {
    serde_json::to_value(b).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

impl WhoPlays {
    /// Open for these local inputs (keyboard/touch first). `ask`: who must
    /// answer before it closes by itself (`None` = all). `None` without
    /// libwarpzone 0.3.46.
    pub fn open(inputs: Vec<WpInput>, ask: Option<Vec<String>>, accounts: Vec<WpAccount>) -> Option<WhoPlays> {
        let api = ffi::who_api()?;
        // SAFETY: NUL-terminated JSON strings; NULL on error.
        let handle = unsafe { (api.wz_whoplays_new)(json(&inputs).as_ptr(), json(&ask).as_ptr(), json(&accounts).as_ptr()) };
        if handle.is_null() {
            log::warn!("Warpzone: Who plays? refused: {}", ffi::api().map(ffi::last_error).unwrap_or_default());
            return None;
        }
        let Some((v, text)) = Self::read(api, handle) else {
            // SAFETY: the handle just created.
            unsafe { (api.wz_whoplays_free)(handle) };
            return None;
        };
        Some(WhoPlays { api, handle, v, text })
    }

    fn read(api: &WhoApi, handle: *mut WhoPlaysHandle) -> Option<(View, String)> {
        // SAFETY: a live handle; the buffer is as long as said.
        let text = ffi::buffered(|buf, cap| unsafe { (api.wz_whoplays_view_json)(handle, buf, cap) });
        let v = serde_json::from_str(&text).map_err(|e| log::warn!("Warpzone: Who plays? view: {e}")).ok()?;
        Some((v, text))
    }

    /// After a call: the new view and the events it queued.
    fn after(&mut self) -> Vec<WpEvent> {
        if let Some((v, text)) = Self::read(self.api, self.handle) {
            self.v = v;
            self.text = text;
        }
        let mut out = Vec::new();
        loop {
            // SAFETY: as above; 0 = no event.
            let text = ffi::buffered(|buf, cap| unsafe { (self.api.wz_whoplays_next_event)(self.handle, buf, cap) });
            if text.is_empty() {
                return out;
            }
            match serde_json::from_str(&text) {
                Ok(e) => out.push(e),
                Err(e) => log::warn!("Warpzone: Who plays? event {text}: {e}"),
            }
        }
    }

    /// The view's JSON: redraw when it changed.
    pub fn view_text(&self) -> &str {
        &self.text
    }
    pub fn inputs(&self) -> &[InputView] {
        &self.v.inputs
    }
    pub fn accounts(&self) -> &[AccountView] {
        &self.v.accounts
    }
    pub fn view(&self) -> WpView {
        self.v.view
    }
    fn input(&self, input: &str) -> Option<&InputView> {
        self.v.inputs.iter().find(|i| i.key == input)
    }
    /// The colour index of an input (its position).
    pub fn colour(&self, input: &str) -> usize {
        self.input(input).map_or(0, |i| i.colour)
    }
    /// A button of the drawing.
    pub fn button(&self, b: WpButton) -> Option<&ButtonView> {
        self.v.buttons.iter().find(|x| x.button == b)
    }
    /// The symbol drawn on and next to a button.
    pub fn glyph(&self, b: WpButton) -> &str {
        self.button(b).map_or("", |x| x.glyph.as_str())
    }
    /// A button's centre in the drawing (x 0..1200, y 80..700).
    pub fn position(&self, b: WpButton) -> (f32, f32) {
        self.button(b).map_or((0.0, 0.0), |x| (x.x, x.y))
    }
    pub fn left_side(&self, b: WpButton) -> bool {
        self.button(b).is_some_and(|x| x.left)
    }
    pub fn face_colour(&self, b: WpButton) -> Option<u32> {
        self.button(b).and_then(|x| x.face_colour)
    }
    /// The account buttons in give-out order.
    pub fn account_buttons(&self) -> Vec<WpButton> {
        self.v.buttons.iter().map(|x| x.button).filter(|b| !matches!(b, WpButton::Start | WpButton::View)).collect()
    }
    /// The account on a button (None: the button is dark, no name).
    pub fn account_on(&self, b: WpButton) -> Option<&AccountView> {
        let id = self.button(b)?.account.as_ref()?;
        self.v.accounts.iter().find(|a| &a.id == id)
    }
    /// The button of an account (None from account 23 on: list only).
    pub fn button_of(&self, account: &str) -> Option<WpButton> {
        self.v.accounts.iter().find(|a| a.id == account)?.button
    }
    /// Whether `input` pressed something itself (a solid mark; a dashed one = "bisher").
    pub fn pressed(&self, input: &str) -> bool {
        self.input(input).is_some_and(|i| i.pressed)
    }
    /// The inputs whose choice is this account.
    pub fn chosen_by(&self, account: &str) -> Vec<&str> {
        self.v.accounts.iter().find(|a| a.id == account).map(|a| a.chosen_by.iter().map(String::as_str).collect()).unwrap_or_default()
    }
    /// The inputs that chose to play as a guest.
    pub fn guests(&self) -> Vec<&str> {
        self.v.guests.iter().map(String::as_str).collect()
    }
    /// The chip in the strip on top.
    pub fn state(&self, input: &str) -> InputState {
        self.input(input).map_or(InputState::Choosing, |i| i.state.clone())
    }
    pub fn list(&self) -> &[ListItem] {
        &self.v.list
    }
    /// The list entry an input's cursor is on (no cursor while it types).
    pub fn cursor(&self, input: &str) -> Option<usize> {
        self.input(input)?.cursor
    }
    /// The typing inputs, in input order.
    pub fn typing(&self) -> Vec<(&str, &Typing)> {
        self.v.typing.iter().map(|t| (t.input.as_str(), &t.typing)).collect()
    }
    /// Milliseconds until it closes by itself, if counting.
    pub fn countdown(&self) -> Option<u32> {
        self.v.countdown
    }
    /// The shared keyboard's rows.
    pub fn keyboard(&self) -> &[Vec<WpKey>] {
        &self.v.keyboard
    }

    /// The list's columns as laid out ([`fit_list`]); ▲▼ move by this.
    pub fn set_columns(&mut self, columns: usize) {
        // SAFETY: a live handle.
        unsafe { (self.api.wz_whoplays_set_columns)(self.handle, columns as u32) };
    }
    /// An account came (a new one, a linked one): it gets the next free button.
    pub fn add_account(&mut self, a: WpAccount) -> Vec<WpEvent> {
        // SAFETY: a live handle and a NUL-terminated JSON string.
        unsafe { (self.api.wz_whoplays_add_account)(self.handle, json(&a).as_ptr()) };
        self.after()
    }
    /// The game chose for an input (a new or linked account, a click on a name).
    pub fn choose(&mut self, input: &str, pick: Option<Pick>) -> Vec<WpEvent> {
        // SAFETY: as above.
        unsafe { (self.api.wz_whoplays_choose)(self.handle, c(input).as_ptr(), json(&pick).as_ptr()) };
        self.after()
    }
    /// Time passed. Closing by itself yields [`WpEvent::Started`].
    pub fn tick(&mut self, ms: u32) -> Vec<WpEvent> {
        // SAFETY: a live handle.
        unsafe { (self.api.wz_whoplays_tick)(self.handle, ms) };
        self.after()
    }
    /// One button from one local input.
    pub fn press(&mut self, input: &str, b: WpButton) -> Vec<WpEvent> {
        // SAFETY: as above.
        unsafe { (self.api.wz_whoplays_press)(self.handle, c(input).as_ptr(), c(&button_name(b)).as_ptr()) };
        self.after()
    }
    /// Text typed by `input` on a real keyboard.
    pub fn type_text(&mut self, input: &str, text: &str) -> Vec<WpEvent> {
        // SAFETY: as above.
        unsafe { (self.api.wz_whoplays_type_text)(self.handle, c(input).as_ptr(), c(text).as_ptr()) };
        self.after()
    }
}

/// The list's layout: (columns, rows, entry height) so that `n` entries fit
/// a `w`×`h` box without scrolling (`wz_whoplays_fit_list`).
pub fn fit_list(n: usize, w: f32, h: f32, gap: f32) -> (usize, usize, f32) {
    let Some(api) = ffi::who_api() else { return (1, n.max(1), 0.0) };
    let (mut cols, mut rows, mut height) = (1u32, 1u32, 0.0f32);
    // SAFETY: plain values and pointers to locals.
    unsafe { (api.wz_whoplays_fit_list)(n as u32, w, h, gap, &mut cols, &mut rows, &mut height) };
    (cols.max(1) as usize, rows.max(1) as usize, height)
}

/// A stick position (-1..1, y down) as one of its four direction buttons
/// (`wz_whoplays_stick_button`; `None` inside the dead zone).
pub fn stick_button(left: bool, x: f32, y: f32) -> Option<WpButton> {
    let api = ffi::who_api()?;
    // SAFETY: the buffer is as long as said.
    let name = ffi::buffered(|buf, cap| unsafe { (api.wz_whoplays_stick_button)(i32::from(left), x, y, buf, cap) });
    serde_json::from_value(serde_json::Value::String(name)).ok()
}

/// The y of the names on one side, as close to their buttons' (sorted) ys as
/// `gap` allows inside `lo..=hi` (`wz_whoplays_spread_labels`).
pub fn spread_labels(ys: &[f32], gap: f32, lo: f32, hi: f32) -> Vec<f32> {
    let mut out = ys.to_vec();
    if let Some(api) = ffi::who_api() {
        // SAFETY: `out` holds as many values as `ys`.
        unsafe { (api.wz_whoplays_spread_labels)(ys.as_ptr(), ys.len(), gap, lo, hi, out.as_mut_ptr()) };
    }
    out
}

#[cfg(all(test, tests_app))]
mod tests {
    use super::*;

    /// The library's view and events parse into these types (needs
    /// `VERA_LIBWARPZONE` = a libwarpzone 0.3.46 or newer).
    #[test]
    fn who_plays_runs_on_the_library() {
        if std::env::var_os("VERA_LIBWARPZONE").is_none() {
            eprintln!("SKIPPED: VERA_LIBWARPZONE not set");
            return;
        }
        let inputs = vec![
            WpInput { key: "kb".into(), tag: "⌨".into(), pad: false, current: None },
            WpInput { key: "p1".into(), tag: "🎮1".into(), pad: true, current: Some(Pick::Account("a1".into())) },
        ];
        let accounts = vec![WpAccount { id: "a0".into(), name: "Robin".into() }, WpAccount { id: "a1".into(), name: "Kim".into() }];
        let mut w = WhoPlays::open(inputs, None, accounts).expect("libwarpzone 0.3.46");
        assert_eq!(w.view(), WpView::Pad);
        assert_eq!(w.state("p1"), InputState::Chosen { pick: Pick::Account("a1".into()), pressed: false });
        assert_eq!(w.button_of("a1"), Some(WpButton::B));
        assert_eq!(w.account_buttons().len(), 22);
        assert_eq!(w.glyph(WpButton::DUp), "▲");
        assert_eq!(w.press("kb", WpButton::X), vec![WpEvent::Notice(Notice::ButtonFree(WpButton::X))]);
        w.press("kb", WpButton::A);
        w.press("p1", WpButton::B);
        assert!(w.countdown().is_some());
        let started = w.tick(3000);
        assert_eq!(
            started,
            vec![WpEvent::Started { picks: vec![("kb".into(), Some(Pick::Account("a0".into()))), ("p1".into(), Some(Pick::Account("a1".into())))] }]
        );
        assert_eq!(stick_button(true, 0.0, -0.9), Some(WpButton::LUp));
        assert_eq!(spread_labels(&[100.0, 110.0, 690.0], 46.0, 104.0, 676.0), vec![104.0, 150.0, 676.0]);
    }
}
