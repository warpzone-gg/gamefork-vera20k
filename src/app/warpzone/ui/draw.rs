//! *(VERA, Warpzone fork)* Draws the kit's warp-menu `View` the way
//! docs/warp-menu/prototype.html draws it: the same window, tabs, rows,
//! hint line, footer, dialogs, value lists and keyboard, the same sizes
//! (CSS pixels of the prototype at 1280×720, scaled with the window) and
//! colours. What the kit's view leaves to the game (colours, factions,
//! who is main account, device icons) comes from [`Extra`].

use std::collections::{BTreeMap, BTreeSet};

use super::art;
use super::canvas::{BOLD, Canvas, Fill, HEAVY, REGULAR, Rgba, SEMI, fade, hex, hexa};
use super::view::{CellView, DialogView, KeyboardView, ListView, RowView, View};
use crate::app::warpzone::text::{t, tf};

pub(crate) const BG: Rgba = hexa(0x000000, 219);
pub(crate) const LINE: Rgba = hex(0x687a80);
pub(crate) const PANEL2: Rgba = hexa(0x0a0404, 0x80);
pub(crate) const TXT: Rgba = hex(0xffff00);
pub(crate) const DIM: Rgba = hex(0xa7bec5);
pub(crate) const ACC: Rgba = hex(0xc80000);
pub(crate) const ACC2: Rgba = hex(0xfca000);
pub(crate) const BAR: Rgba = hexa(0x000000, 0xc8);
/// Text on buttons and values: the shell's yellow (#FFFF00).
pub(crate) const WHITE: Rgba = hex(0xffff00);
/// Controller glyph letters, white as on the pads.
pub(crate) const GLYPH: Rgba = hex(0xffffff);

/// One figure as the menu shows it.
#[derive(Clone, Debug, Default)]
pub(crate) struct SeatLook {
    pub colour: Rgba,
    pub colour_name: String,
    /// 0 Allies, 1 Soviets, 2 Yuri.
    pub faction: u8,
    pub faction_name: String,
    pub team: String,
    pub place: usize,
    /// Controlled by the AI / by nobody.
    pub ai: bool,
    pub nobody: bool,
    /// The AI follows the shared strength.
    pub ai_shared: bool,
    /// Nobody: the AI takes over soon.
    pub ai_takes_over: bool,
    pub own_rules: usize,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct PlayerLook {
    pub colour: Rgba,
    pub guest: bool,
    pub main: bool,
    pub figures: usize,
    pub remote: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct InputLook {
    /// `keyboard_mouse`, `touch`, `builtin`, `pad`.
    pub kind: String,
    pub main: bool,
    pub remembered: bool,
    pub remapped: bool,
    pub connected: bool,
}

/// What the kit's view leaves to the game.
#[derive(Clone, Debug, Default)]
pub(crate) struct Extra {
    pub game: String,
    pub subtitle: String,
    pub seats: BTreeMap<u32, SeatLook>,
    /// Seats in their order (the dots on the Players tab).
    pub seat_order: Vec<u32>,
    pub players: BTreeMap<u32, PlayerLook>,
    pub inputs: Vec<InputLook>,
    pub per_player: BTreeSet<String>,
    pub differ: BTreeMap<String, usize>,
    pub max_seats: usize,
    pub devices: usize,
    /// A save's figures' colours and factions, by save id.
    pub save_seats: BTreeMap<String, Vec<(Rgba, u8)>>,
    /// The save name field's suggestion.
    pub save_hint: String,
    /// What the save name field holds while it is typed into (mouse/keyboard).
    pub save_text: Option<String>,
    /// A save's second line: its summary when it has a name, and its time.
    pub save_sub: BTreeMap<String, String>,
    pub players_in_round: Vec<String>,
    pub crest_names: [String; 3],
    /// The covers per row the kit was told (`set_switch`).
    pub switch_columns: usize,
    /// The newest save's time ("heute 23:11") for the Saves tab.
    pub saves_newest: String,
    /// A game's "up to 4 players".
    pub cover_detail: BTreeMap<String, String>,
}

/// Where a click goes: the kit's click targets (`wz_warpui_click` JSON).
#[derive(Clone, Debug)]
pub(crate) struct Hit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub target: String,
}

/// What stays between frames: the body's scroll, the cards' zoom.
#[derive(Default, Clone, Debug)]
pub(crate) struct Scroll {
    pub body: f32,
    pub tab: String,
}

struct Ui<'c, 't> {
    c: &'c mut Canvas<'t>,
    s: f32,
    compact: bool,
    narrow: bool,
    glyphs: bool,
    show_focus: bool,
    hits: Vec<Hit>,
    record: bool,
    focus: Option<(f32, f32)>,
    footer_symbols: Vec<(String, &'static str)>,
}

fn esc_json(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// Draws the whole menu (or nothing when it is closed). Returns the click targets.
pub(crate) fn draw(c: &mut Canvas, view: &View, x: &Extra, scroll: &mut Scroll) -> Vec<Hit> {
    let (w, h) = (c.width(), c.height());
    let s = (w / 1280.0).min(h / 720.0).max(1.0).min(4.0);
    let mut ui = Ui {
        c,
        s,
        compact: h / s <= 440.0,
        narrow: w / s <= 760.0,
        glyphs: !view.hints.is_empty(),
        show_focus: view.show_focus,
        hits: Vec::new(),
        record: true,
        focus: None,
        footer_symbols: view
            .footer
            .iter()
            .filter_map(|f| match f.action.as_str() {
                "restart" => Some((f.label.clone(), "↻")),
                "main_menu" => Some((f.label.clone(), "⌂")),
                _ => None,
            })
            .collect(),
    };
    if !view.open {
        return Vec::new();
    }
    ui.c.rect(0.0, 0.0, w, h, BG);
    ui.window(view, x, scroll);
    if let Some(d) = &view.dialog {
        ui.dialog(d);
    }
    if let Some(l) = &view.list {
        ui.value_list(l);
    }
    if let Some(k) = &view.keyboard {
        ui.keyboard(k);
    }
    if let Some(r) = &view.remap {
        ui.remap(r);
    }
    if let Some(tst) = &view.toast {
        ui.toast(tst);
    }
    ui.hits
}

impl Ui<'_, '_> {
    fn p(&self, v: f32) -> f32 {
        v * self.s
    }

    fn hit(&mut self, x: f32, y: f32, w: f32, h: f32, target: String) {
        if self.record {
            self.hits.push(Hit { x, y, w, h, target });
        }
    }

    /// The focus ring: outline 3px acc2, 2px off, and a 6px glow.
    fn focus_ring(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let s = self.s;
        self.c.rrect(x - 6.0 * s, y - 6.0 * s, w + 12.0 * s, h + 12.0 * s, r + 6.0 * s, None, Some((hexa(0xfca000, 0x33), 6.0 * s)));
        self.c.rrect(x - 5.0 * s, y - 5.0 * s, w + 10.0 * s, h + 10.0 * s, r + 5.0 * s, None, Some((ACC2, 3.0 * s)));
        self.focus = Some((y, y + h));
    }

    /// Text with the CSS line box `lh` (in CSS px) at `y`.
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, x: f32, y: f32, lh: f32, t: &str, size: f32, weight: f32, c: Rgba) -> f32 {
        let s = self.s;
        self.c.text(x, y, lh * s, t, size * s, weight, c)
    }

    fn measure(&mut self, t: &str, size: f32, weight: f32) -> f32 {
        let s = self.s;
        self.c.measure(t, size * s, weight)
    }

    /// A controller glyph (`.gl`): A/B/X/Y round in their colours, the rest rounded squares.
    fn glyph(&mut self, x: f32, cy: f32, name: &str, h: f32) -> f32 {
        let s = self.s;
        let (label, bg, round) = match name {
            "south" | "a" => ("A", 0x2f7a3a, true),
            "east" | "b" => ("B", 0x8a2c35, true),
            "west" | "x" => ("X", 0x2a4f8f, true),
            "north" | "y" => ("Y", 0x8a7420, true),
            "lb" => ("LB", 0x2a2f55, false),
            "rb" => ("RB", 0x2a2f55, false),
            "menu" | "start" => ("☰", 0x2a2f55, false),
            "view" => ("", 0x2a2f55, false),
            "dpad" => ("✚", 0x2a2f55, false),
            "dpad-leftright" => ("◀▶", 0x2a2f55, false),
            "dpad-updown" => ("▲▼", 0x2a2f55, false),
            other => (other, 0x3a4070, true),
        };
        let size = if h > 24.0 { 12.0 } else if h < 20.0 { 10.0 } else { 12.0 };
        let tw = self.measure(label, size, HEAVY);
        let min = if h > 24.0 { 34.0 } else { h };
        let w = (tw / s + 10.0).max(min);
        let (gx, gy, gw, gh) = (x, cy - h * s / 2.0, w * s, h * s);
        let r = if round { gh / 2.0 } else { 7.0 * s };
        self.c.rrect(gx, gy, gw, gh, r, Some(Fill::Solid(hex(bg))), Some((hexa(0xffffff, 0x44), s)));
        if name == "view" {
            art::icon_view(self.c, gx + gw / 2.0 - 6.0 * s, cy - 6.0 * s, 12.0 * s, GLYPH);
        } else {
            let lh = h;
            self.text(gx + (gw - tw) / 2.0, gy, lh, label, size, HEAVY, GLYPH);
        }
        gw
    }

    fn window(&mut self, view: &View, x: &Extra, scroll: &mut Scroll) {
        let s = self.s;
        let (cw, ch) = (self.c.width(), self.c.height());
        let pad = (cw.min(ch) * 0.025).floor();
        let cards = view.cards.is_some();
        let ww = if cards { cw - 2.0 * pad } else { (1180.0 * s).min(cw - 2.0 * pad) };
        let wx = ((cw - ww) / 2.0).floor();
        let (wy, wh) = (pad, ch - 2.0 * pad);
        if !self.c.game_page(wx, wy, ww, wh) {
            self.c.rrect(wx, wy, ww, wh, 20.0 * s, Some(Fill::Down(hex(0x180c0a), hex(0x0d0f0b))), None);
        }
        // Head: WARPZONE · the game.
        let mut y = wy + 10.0 * s;
        let lw = self.c.measure("WARPZONE", 15.0 * s, HEAVY);
        // letter-spacing .08em
        let mut lx = wx + 16.0 * s;
        for ch in "WARPZONE".chars() {
            let t = ch.to_string();
            let cwid = self.c.measure(&t, 15.0 * s, HEAVY);
            self.text(lx, y, 20.25, &t, 15.0, HEAVY, TXT);
            lx += cwid + 1.2 * s;
        }
        let _ = lw;
        let sub = if x.subtitle.is_empty() { x.game.clone() } else { format!("{} · {}", x.game, x.subtitle) };
        self.text(lx + 10.0 * s, y + 1.0 * s, 20.25, &sub, 13.0, REGULAR, DIM);
        y += 20.25 * s;

        // Tabs.
        let foot_h = if cards || view.footer.is_empty() {
            0.0
        } else if self.compact {
            (6.0 + 32.0 + 6.0 + 1.0) * s
        } else {
            (12.0 + 44.25 + 12.0 + 1.0) * s
        };
        let hint_h = if self.glyphs { if self.compact { 29.0 * s } else { 35.0 * s } } else { 0.0 };
        if !view.tabs.is_empty() {
            y = self.tabs(view, x, wx, y, ww);
        } else {
            y += 10.0 * s;
        }
        let body_top = y;
        let body_bottom = wy + wh - foot_h - hint_h;
        self.c.rect(wx, body_top, ww, (body_bottom - body_top).max(0.0), PANEL2);
        self.c.rect(wx, body_top, ww, s, LINE);
        // The body: drawn once to measure (nothing shows), once for real.
        let pad_b = if self.compact { 10.0 } else { 16.0 } * s;
        let (bx, bw) = (wx + pad_b, ww - 2.0 * pad_b);
        let bh = body_bottom - body_top;
        if scroll.tab != view.tab || cards {
            scroll.body = 0.0;
            scroll.tab = view.tab.clone();
        }
        if cards {
            self.cards(view, x, wx, body_top, ww, bh);
        } else {
            self.record = false;
            self.focus = None;
            self.c.clip(0.0, 0.0, 0.0, 0.0);
            let content = self.body(view, x, bx, body_top + pad_b, bw);
            let total = content - body_top + pad_b;
            if let Some((fy0, fy1)) = self.focus {
                let (fy0, fy1) = (fy0 - body_top - 8.0 * s, fy1 - body_top + 8.0 * s);
                if fy0 < scroll.body {
                    scroll.body = fy0.max(0.0);
                } else if fy1 > scroll.body + bh {
                    scroll.body = fy1 - bh;
                }
            }
            scroll.body = scroll.body.clamp(0.0, (total - bh).max(0.0));
            self.record = true;
            self.focus = None;
            self.c.clip(wx, body_top + s, ww, bh - s);
            self.body(view, x, bx, body_top + pad_b - scroll.body, bw);
            self.c.unclip();
            if total > bh + 1.0 {
                // A thin scroll bar, as the browser's overlay one.
                let th = (bh * bh / total).max(20.0 * s);
                let ty = body_top + (bh - th) * scroll.body / (total - bh).max(1.0);
                self.c.rrect(wx + ww - 6.0 * s, ty, 4.0 * s, th, 2.0 * s, Some(Fill::Solid(hexa(0xffffff, 0x30))), None);
            }
        }
        // Hint line.
        if self.glyphs && hint_h > 0.0 {
            let hy = body_bottom;
            self.c.rect(wx, hy, ww, hint_h, BAR);
            self.c.rect(wx, hy, ww, s, LINE);
            let mut hx = wx + 14.0 * s;
            let cy = hy + hint_h / 2.0 + 0.5 * s;
            let fs = if self.compact { 12.0 } else { 13.0 };
            for (g, label) in &view.hints {
                if self.compact && g == "dpad" {
                    continue;
                }
                if g == "lb" {
                    hx += self.glyph(hx, cy, "lb", 22.0) + 6.0 * s;
                    hx += self.glyph(hx, cy, "rb", 22.0) + 6.0 * s;
                } else {
                    hx += self.glyph(hx, cy, g, 22.0) + 6.0 * s;
                }
                hx += self.text(hx, cy - fs * 1.35 * s / 2.0, fs * 1.35, label, fs, REGULAR, DIM) + 16.0 * s;
            }
        }
        // Footer.
        if foot_h > 0.0 {
            let fy = wy + wh - foot_h;
            self.c.rrect_full(wx, fy, ww, foot_h, [0.0, 0.0, 20.0 * s, 20.0 * s], Some(Fill::Solid(BAR)), None, false);
            self.c.rect(wx, fy, ww, s, LINE);
            self.footer(view, wx, fy + s, ww, foot_h - s);
        }
        if self.c.skinned() {
            self.c.bevel(wx, wy, ww, wh, (2.0 * s).round(), false);
        } else {
            self.c.rrect(wx, wy, ww, wh, 20.0 * s, None, Some((LINE, s)));
        }
    }

    fn tabs(&mut self, view: &View, x: &Extra, wx: f32, y: f32, ww: f32) -> f32 {
        let s = self.s;
        let top = y + if self.compact { 6.0 } else { 10.0 } * s;
        let padx = if self.compact { 8.0 } else { 14.0 } * s;
        let gap = if self.compact { 5.0 } else { 8.0 } * s;
        let th = if self.compact { (6.0 + 18.9 + 7.0) * s } else { (10.0 + 21.6 + 3.0 + 16.9 + 12.0) * s };
        let mut x0 = wx + padx;
        let mut x1 = wx + ww - padx;
        if self.glyphs {
            let gh = if self.compact { 24.0 } else { 28.0 };
            let lbw = self.glyph(x0, top + th / 2.0, "lb", gh);
            x0 += lbw + gap;
            let rbw = self.glyph_width("RB", gh);
            self.glyph(x1 - rbw, top + th / 2.0, "rb", gh);
            x1 -= rbw + gap;
        }
        let n = view.tabs.len().max(1) as f32;
        let tw = (x1 - x0 - gap * (n - 1.0)) / n;
        for (i, tab) in view.tabs.iter().enumerate() {
            let tx = x0 + i as f32 * (tw + gap);
            let r = if self.compact { 10.0 } else { 14.0 } * s;
            let (bg, border) = if tab.active { (PANEL2, ACC) } else { (BAR, LINE) };
            if self.c.skinned() {
                // The active tab is the game's button, the others its panels.
                if !(tab.active && self.c.game_button(tx, top, tw, th, 0, 1.0)) {
                    self.c.rect(tx, top, tw, th, BAR);
                    self.c.bevel(tx, top, tw, th, s.round(), false);
                }
            } else {
                self.c.rrect_full(tx, top, tw, th + s, [r, r, 0.0, 0.0], Some(Fill::Solid(border)), None, false);
                self.c.rrect_full(tx + s, top + s, tw - 2.0 * s, th, [r - s, r - s, 0.0, 0.0], Some(Fill::Solid(bg)), None, false);
                if tab.active {
                    self.c.rect(tx, top + th - 2.0 * s, tw, 3.0 * s, ACC);
                }
            }
            let (px, py) = (if self.compact { 8.0 } else { 12.0 } * s, if self.compact { 6.0 } else { 10.0 } * s);
            let fs = if self.compact { 14.0 } else { 16.0 };
            let title = self.c.fit(&tab.title, tw - 2.0 * px, fs * s, BOLD);
            self.text(tx + px, top + py, fs * 1.35, &title, fs, BOLD, TXT);
            if !self.compact {
                let sy = top + py + 21.6 * s + 3.0 * s;
                let mut sx = tx + px;
                if tab.tab == "players" {
                    // A dot per seat in its colour (AI seats square, nobody dashed).
                    for id in &x.seat_order {
                        if let Some(l) = x.seats.get(id) {
                            let cy = sy + 8.45 * s;
                            if l.ai {
                                self.c.rrect(sx, cy - 5.0 * s, 10.0 * s, 10.0 * s, 2.0 * s, Some(Fill::Solid(l.colour)), Some((hexa(0, 0x66), s)));
                            } else if l.nobody {
                                self.c.circle_dashed(sx + 5.0 * s, cy, 5.0 * s, hex(0xa7bec5), 1.5 * s);
                            } else {
                                self.c.circle(sx + 5.0 * s, cy, 5.0 * s, Some(Fill::Solid(l.colour)), Some((hexa(0, 0x66), s)));
                            }
                            sx += 12.0 * s;
                        }
                    }
                    sx += 2.0 * s;
                }
                let summary = if tab.tab == "saves" && !x.saves_newest.is_empty() { format!("{} · {}", tab.summary, x.saves_newest) } else { tab.summary.clone() };
                let sum = self.c.fit(&summary, tx + tw - px - sx, 12.5 * s, REGULAR);
                self.text(sx, sy, 16.9, &sum, 12.5, REGULAR, DIM);
            }
            self.hit(tx, top, tw, th, format!("{{\"tab\":{}}}", esc_json(&tab.tab)));
        }
        top + th
    }

    fn glyph_width(&mut self, label: &str, h: f32) -> f32 {
        let s = self.s;
        let tw = self.measure(label, 12.0, HEAVY);
        let min = if h > 24.0 { 34.0 } else { h };
        (tw / s + 10.0).max(min) * s
    }

    /// The footer's four buttons: Resume (highlighted) left, the rest right.
    fn footer(&mut self, view: &View, wx: f32, fy: f32, ww: f32, fh: f32) {
        let s = self.s;
        let padx = if self.compact { 8.0 } else { 14.0 } * s;
        let gap = if self.compact { 6.0 } else { 10.0 } * s;
        let by = fy + if self.compact { 6.0 } else { 12.0 } * s;
        let bh = fh - 2.0 * (by - fy);
        let mut widths = Vec::new();
        for f in &view.footer {
            widths.push(self.footer_button(f, 0.0, by, bh, None, true));
        }
        if self.compact {
            let n = view.footer.len().max(1) as f32;
            let bw = (ww - 2.0 * padx - gap * (n - 1.0)) / n;
            for (i, f) in view.footer.iter().enumerate() {
                let bx = wx + padx + i as f32 * (bw + gap);
                self.footer_button(f, bx, by, bh, Some(bw), false);
            }
            return;
        }
        let mut right = wx + ww - padx;
        for (i, f) in view.footer.iter().enumerate().rev() {
            if i == 0 {
                self.footer_button(f, wx + padx, by, bh, None, false);
            } else {
                right -= widths[i];
                self.footer_button(f, right, by, bh, None, false);
                right -= gap;
            }
        }
    }

    /// One footer button; returns its width. `dry`: measure only.
    fn footer_button(&mut self, f: &super::view::FooterView, x: f32, y: f32, h: f32, w: Option<f32>, dry: bool) -> f32 {
        let s = self.s;
        let fs = if self.compact { 12.0 } else { 15.0 };
        let (bg, border) = match f.action.as_str() {
            "resume" => (ACC, hex(0xfcdc00)),
            "quit" => (hex(0x3a0808), hex(0x9f0000)),
            _ => (hex(0x3a0a08), hex(0x687a80)),
        };
        let sym = match f.action.as_str() {
            "resume" => "▶",
            "restart" => "↻",
            "main_menu" => "⌂",
            _ => "",
        };
        let label = if sym.is_empty() { f.label.clone() } else { format!("{sym} {}", f.label) };
        let gap = if self.compact { 4.0 } else { 8.0 } * s;
        let pad = if self.compact { 4.0 } else { 18.0 } * s;
        let gw = if self.glyphs { self.glyph_width(glyph_label(&f.glyph), if self.compact { 18.0 } else { 22.0 }) } else { 0.0 };
        let power = if f.action == "quit" { fs * s + 4.0 * s } else { 0.0 };
        let tw = self.measure(&label, fs, SEMI);
        let natural = pad * 2.0 + if self.glyphs { gw + gap - 6.0 * s } else { 0.0 } + power + tw + 2.0 * s;
        if dry {
            return natural;
        }
        let bw = w.unwrap_or(natural);
        if !self.c.game_button(x, y, bw, h, 0, 1.0) {
            self.c.rrect(x, y, bw, h, if self.compact { 10.0 } else { 12.0 } * s, Some(Fill::Solid(bg)), Some((border, s)));
        }
        let mut cx = if w.is_some() { x + (bw - (natural - 2.0 * pad)) / 2.0 } else { x + pad };
        let cy = y + h / 2.0;
        if self.glyphs {
            cx -= if self.compact { 0.0 } else { 6.0 * s };
            cx += self.glyph(cx, cy, &f.glyph, if self.compact { 18.0 } else { 22.0 }) + gap;
        }
        if power > 0.0 {
            art::icon_power(self.c, cx, cy - fs * s * 0.55, fs * s, WHITE);
            cx += power;
        }
        self.text(cx, cy - fs * 1.35 * s / 2.0, fs * 1.35, &label, fs, SEMI, WHITE);
        self.hit(x, y, bw, h, format!("{{\"footer\":{}}}", esc_json(&f.action)));
        bw
    }

    /// The open tab's rows. Returns the bottom.
    fn body(&mut self, view: &View, x: &Extra, bx: f32, y: f32, bw: f32) -> f32 {
        match view.tab.as_str() {
            "players" => self.players(view, x, bx, y, bw),
            "mode" => self.mode(view, x, bx, y, bw),
            "saves" => self.saves(view, x, bx, y, bw),
            _ => self.switch(view, x, bx, y, bw),
        }
    }

    /// A `.btn` (or `.btn.small`); returns its width.
    #[allow(clippy::too_many_arguments)]
    fn button(&mut self, x: f32, y: f32, label: &str, kind: Btn, focused: bool, enabled: bool, target: Option<String>) -> (f32, f32) {
        let s = self.s;
        let (fs, px, py, r) = match kind {
            Btn::Small | Btn::SmallProto => (13.5, 12.0, 7.0, 10.0),
            _ => (15.0, 18.0, 11.0, 12.0),
        };
        let weight = if kind == Btn::SmallProto { REGULAR } else { SEMI };
        let tw = self.measure(label, fs, weight);
        let (w, h) = (tw + 2.0 * px * s + 2.0 * s, (fs * 1.35 + 2.0 * py + 2.0) * s);
        let (bg, border) = match kind {
            Btn::Pri => (ACC, hex(0xfcdc00)),
            Btn::Danger => (hex(0x3a0808), hex(0x9f0000)),
            Btn::SmallProto => (hexa(0, 0), hex(0x687a80)),
            _ => (hex(0x3a0a08), hex(0x687a80)),
        };
        let a = if enabled { 1.0 } else { 0.4 };
        if kind == Btn::SmallProto && self.c.skinned() {
            self.c.rect(x, y, w, h, fade(BAR, a));
            self.c.bevel(x, y, w, h, s.round(), false);
        } else if kind == Btn::SmallProto || !self.c.game_button(x, y, w, h, 0, a) {
            self.c.rrect(x, y, w, h, r * s, Some(Fill::Solid(fade(bg, a))), Some((fade(border, a), s)));
        }
        let tc = if kind == Btn::SmallProto { hex(0xd8d0a0) } else { WHITE };
        self.text(x + px * s + s, y + (py + 1.0) * s, fs * 1.35, label, fs, weight, fade(tc, a));
        if focused && self.show_focus {
            self.focus_ring(x, y, w, h, r * s);
        }
        if let Some(t) = target {
            self.hit(x, y, w, h, t);
        }
        (w, h)
    }

    fn h3(&mut self, x: f32, y: f32, t: &str) -> f32 {
        let s = self.s;
        // h3: 14px bold, uppercase, letter-spacing .08em, dim; margin 4px 0 10px.
        let up = t.to_uppercase();
        let mut cx = x;
        for ch in up.chars() {
            let tt = ch.to_string();
            let w = self.measure(&tt, 14.0, BOLD);
            self.text(cx, y + 4.0 * s, 18.9, &tt, 14.0, BOLD, DIM);
            cx += w + 14.0 * 0.08 * s;
        }
        y + (4.0 + 18.9 + 10.0) * s
    }

    fn note(&mut self, x: f32, y: f32, w: f32, t: &str) -> f32 {
        let s = self.s;
        let lines = self.c.wrap(t, w, 13.0 * s, REGULAR);
        let mut yy = y;
        for l in lines {
            self.text(x, yy, 17.55, &l, 13.0, REGULAR, DIM);
            yy += 17.55 * s;
        }
        yy
    }

    // ---- Players --------------------------------------------------------

    fn players(&mut self, view: &View, x: &Extra, bx: f32, y: f32, bw: f32) -> f32 {
        let s = self.s;
        let mut y = y;
        let rows = &view.rows;
        let mut i = 0;
        while i < rows.len() {
            let r = &rows[i];
            if r.key == "toolbar" {
                let mut cx = bx;
                let mut h = 0.0f32;
                for (k, cell) in r.cells.iter().enumerate() {
                    let label = match cell.kind.as_str() {
                        "add_player" | "add_ai" => cell.label.replacen("+ ", "＋ ", 1).replace('＋', "+"),
                        "edit_figures" => format!("✎ {}", cell.label),
                        "invite" => format!("🌐 {}", cell.label),
                        _ => cell.label.clone(),
                    };
                    let kind = if k == 0 { Btn::Pri } else { Btn::Normal };
                    let (w, bh) = self.button(cx, y, &label, kind, cell.focused, cell.enabled, Some(cell_target(i, k)));
                    cx += w + 10.0 * s;
                    h = h.max(bh);
                }
                let figures = x.seats.len();
                let note = if x.devices == 1 {
                    tf("{n} of {max} figures · 1 device", &[("n", &figures), ("max", &x.max_seats)])
                } else {
                    tf("{n} of {max} figures · {d} devices", &[("n", &figures), ("max", &x.max_seats), ("d", &x.devices)])
                };
                self.text(cx, y + (h - 17.55 * s) / 2.0, 17.55, &note, 13.0, REGULAR, DIM);
                y += h + 12.0 * s;
                // The three columns' heads.
                let cols = self.hub_columns(bx, bw);
                for (k, head) in [t("Input · device"), t("Player"), t("Figure in the game")].iter().enumerate() {
                    let up = head.to_uppercase();
                    let mut cx = cols[k].0 + 7.0 * s;
                    for ch in up.chars() {
                        let tt = ch.to_string();
                        let w = self.measure(&tt, 12.0, REGULAR);
                        self.text(cx, y, 16.2, &tt, 12.0, REGULAR, DIM);
                        cx += w + 0.72 * s;
                    }
                }
                y += (16.2 + 6.0) * s;
                i += 1;
                continue;
            }
            if r.key == "free" {
                let cell = &r.cells[0];
                let h = (7.0 + 14.5 * 1.35 + 2.0 + 12.5 * 1.35 + 7.0 + 2.0) * s;
                self.c.rrect_dashed(bx, y, bw, h, 14.0 * s, None, (LINE, s));
                self.text(bx + 13.0 * s, y + 8.0 * s, 14.5 * 1.35, &cell.label.replace("+ ", "＋ ").replace('＋', "+"), 14.5, BOLD, DIM);
                self.text(bx + 13.0 * s, y + (8.0 + 14.5 * 1.35 + 2.0) * s, 12.5 * 1.35, &t("Press Start on a controller or tap here"), 12.5, REGULAR, DIM);
                if cell.focused && self.show_focus {
                    self.focus_ring(bx, y, bw, h, 14.0 * s);
                }
                self.hit(bx, y, bw, h, cell_target(i, 0));
                y += h + 6.0 * s;
                i += 1;
                continue;
            }
            // A chain group: consecutive rows with the same group.
            let g = r.group;
            let mut j = i;
            while j < rows.len() && rows[j].group == g && g.is_some() {
                j += 1;
            }
            if j == i {
                j = i + 1;
            }
            y = self.hub(&rows[i..j], i, x, bx, y, bw);
            i = j;
        }
        y
    }

    /// The columns of the chain: 1fr .9fr 1fr, gap 22, inside the hub's 6px padding.
    fn hub_columns(&self, bx: f32, bw: f32) -> [(f32, f32); 3] {
        let s = self.s;
        let gap = if self.narrow { 16.0 } else { 22.0 } * s;
        let inner = bw - 14.0 * s - 2.0 * gap;
        let unit = inner / 2.9;
        let x0 = bx + 7.0 * s;
        let w0 = unit;
        let w1 = unit * 0.9;
        [(x0, w0), (x0 + w0 + gap, w1), (x0 + w0 + gap + w1 + gap, w0)]
    }

    fn hub(&mut self, lines: &[RowView], first: usize, x: &Extra, bx: f32, y: f32, bw: f32) -> f32 {
        let s = self.s;
        let cols = self.hub_columns(bx, bw);
        // The middle cell decides the look of the group.
        let mid = &lines[0].cells.get(1);
        let (mkind, mid_id) = mid.map_or(("", None), |c| c.chain());
        let steer_seat = (mkind == "steer").then_some(mid_id).flatten().and_then(|i| x.seats.get(&(i as u32)));
        let ai = steer_seat.is_some_and(|l| l.ai);
        let nobody = steer_seat.is_some_and(|l| !l.ai);
        let idle = mkind == "who_plays" || lines.iter().any(|l| l.cells.get(2).is_some_and(|c| c.chain().0 == "give"));
        // Each column: its distinct cells, one under the other.
        let mut columns: [Vec<(usize, usize, &CellView)>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        for (li, line) in lines.iter().enumerate() {
            for (k, cell) in line.cells.iter().enumerate().take(3) {
                let dup = columns[k].last().is_some_and(|(_, _, c): &(usize, usize, &CellView)| c.cell == cell.cell && c.label == cell.label);
                if !dup {
                    columns[k].push((first + li, k, cell));
                }
            }
        }
        let cell_h = |this: &Self, c: &CellView| -> f32 {
            let _ = this;
            let (k, _) = c.chain();
            match k {
                "figure" | "give" => (7.0 + 40.0 + 7.0 + 2.0) * s,
                "no_input" | "empty" => 48.0 * s,
                _ => (7.0 + 20.25 + 16.9 + 7.0 + 2.0) * s,
            }
        };
        let col_h: Vec<f32> = columns
            .iter()
            .map(|col| col.iter().map(|(_, _, c)| cell_h(self, c)).sum::<f32>() + 6.0 * s * (col.len().max(1) - 1) as f32)
            .collect();
        let inner = col_h.iter().cloned().fold(48.0 * s, f32::max);
        let h = inner + 14.0 * s;
        let (bg, border, dashed) = if idle {
            (None, LINE, true)
        } else if ai {
            (Some(hex(0x1d1a12)), LINE, false)
        } else if nobody {
            (Some(hex(0x140c0a)), hex(0x6a3a2a), false)
        } else {
            (Some(hex(0x140c0a)), LINE, false)
        };
        if dashed {
            self.c.rrect_dashed(bx, y, bw, h, 14.0 * s, bg.map(Fill::Solid), (border, s));
        } else {
            self.c.rrect(bx, y, bw, h, 14.0 * s, bg.map(Fill::Solid), Some((border, s)));
        }
        for (k, col) in columns.iter().enumerate() {
            let (cx, cw) = cols[k];
            let mut cy = y + 7.0 * s + (inner - col_h[k]) / 2.0;
            if col.is_empty() {
                self.cell_none(cx, y + 7.0 * s + (inner - 48.0 * s) / 2.0, cw, 48.0 * s, "—");
            }
            for (row, idx, cell) in col {
                let ch = cell_h(self, cell);
                self.cell(*row, *idx, cell, x, cx, cy, cw, ch);
                cy += ch + 6.0 * s;
            }
            if k > 0 {
                let ay = y + h / 2.0 - 20.25 * s / 2.0;
                self.text(cx - 17.0 * s, ay, 20.25, "→", 15.0, HEAVY, hex(0x7a8a90));
            }
        }
        y + h + 8.0 * s
    }

    fn cell_none(&mut self, x: f32, y: f32, w: f32, h: f32, label: &str) {
        let s = self.s;
        self.c.rrect_dashed(x, y, w, h, 11.0 * s, None, (hex(0x4a3a38), s));
        let t = self.c.fit(label, w - 20.0 * s, 12.5 * s, REGULAR);
        let tw = self.measure(&t, 12.5, REGULAR);
        self.text(x + (w - tw) / 2.0, y + (h - 16.9 * s) / 2.0, 16.9, &t, 12.5, REGULAR, hex(0x7a8a90));
    }

    #[allow(clippy::too_many_arguments)]
    fn cell(&mut self, row: usize, idx: usize, cell: &CellView, x: &Extra, cx: f32, cy: f32, cw: f32, ch: f32) {
        let s = self.s;
        let (kind, id) = cell.chain();
        if kind == "no_input" || kind == "empty" {
            let label = if cell.label.is_empty() { "—".to_owned() } else { cell.label.clone() };
            self.cell_none(cx, cy, cw, ch, &label);
            return;
        }
        let r = 11.0 * s;
        let (bg, border, dashed) = match kind {
            "give" => (None, hex(0x4a3a38), true),
            "who_plays" => (Some(hex(0x1a0e0c)), hex(0x4a3a38), true),
            "steer" if x.seats.get(&(id.unwrap_or(0) as u32)).is_some_and(|l| !l.ai) => (Some(hex(0x1a0e0c)), hex(0x4a3a38), true),
            "input" if !cell.enabled => (Some(hex(0x240e0c)), hex(0x9f0000), false),
            _ => (Some(hex(0x240e0c)), hex(0x4a3a38), false),
        };
        if dashed {
            self.c.rrect_dashed(cx, cy, cw, ch, r, bg.map(Fill::Solid), (border, s));
        } else {
            self.c.rrect(cx, cy, cw, ch, r, bg.map(Fill::Solid), Some((border, s)));
        }
        let mut tx = cx + 10.0 * s;
        let (title, sub, title_col): (String, String, Rgba) = match kind {
            "input" => {
                let look = id.and_then(|i| x.inputs.get(i as usize));
                let icon = match look.map(|l| l.kind.as_str()) {
                    Some("keyboard_mouse") => "⌨️",
                    Some("touch") => "📱",
                    Some("builtin") => "🕹️",
                    _ => "🎮",
                };
                self.text(tx + 3.0 * s, cy + (ch - 29.7 * s) / 2.0, 29.7, icon, 22.0, REGULAR, WHITE);
                tx += 38.0 * s;
                // The kit's badges (device · main · remembered · remapped ·
                // unplugged) with the prototype's icons; "main" is a tag.
                let mut parts = cell.detail.split(" · ").map(str::to_owned).collect::<Vec<_>>().into_iter();
                let mut sub = Vec::new();
                if let Some(device) = parts.next() {
                    sub.push(format!("💻 {device}"));
                }
                if let Some(l) = look {
                    if l.main {
                        parts.next();
                    }
                    if l.remembered && let Some(p) = parts.next() {
                        sub.push(format!("📌 {p}"));
                    }
                    if l.remapped && let Some(p) = parts.next() {
                        sub.push(format!("🎛 {p}"));
                    }
                    if !l.connected && let Some(p) = parts.next() {
                        sub.push(format!("🔌 {p}"));
                    }
                }
                sub.extend(parts);
                (cell.label.clone(), sub.join(" · "), TXT)
            }
            "player" => {
                let p = id.and_then(|i| x.players.get(&(i as u32)));
                let col = p.map_or(hex(0x7a8a90), |p| p.colour);
                let ini = cell.label.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
                self.initial(tx + 14.0 * s, cy + ch / 2.0, 14.0, &ini, Fill::Solid(col), WHITE);
                tx += 38.0 * s;
                let guest = p.is_some_and(|p| p.guest) || (!cell.detail.is_empty() && cell.detail.split(" · ").any(|d| d == t("Guest")));
                let sub = if guest { t("no account · nothing is saved") } else { format!("👤 {}", t("Warpzone account")) };
                let sub = if p.is_some_and(|p| p.remote) { format!("{sub} · 🌐") } else { sub };
                (cell.label.clone(), sub, TXT)
            }
            "steer" => {
                let l = id.and_then(|i| x.seats.get(&(i as u32)));
                if l.is_some_and(|l| l.ai) {
                    self.initial(tx + 14.0 * s, cy + ch / 2.0, 14.0, "🤖", Fill::Solid(hex(0x3a2f15)), WHITE);
                    tx += 38.0 * s;
                    let shared = l.is_some_and(|l| l.ai_shared);
                    let sub = format!("{} · {}", if shared { t("like all AI") } else { t("own strength") }, t("take over"));
                    let title = if cell.detail.is_empty() { cell.label.clone() } else { format!("{} · {}", cell.label, cell.detail) };
                    (title, sub, TXT)
                } else {
                    self.initial(tx + 14.0 * s, cy + ch / 2.0, 14.0, "–", Fill::Solid(hex(0x3a3a3a)), DIM);
                    tx += 38.0 * s;
                    let soon = l.is_some_and(|l| l.ai_takes_over);
                    let what = if cell.detail.is_empty() { if soon { t("AI takes over soon") } else { t("stands still") } } else { cell.detail.clone() };
                    let sub = format!("{what} · {}", t("who controls?"));
                    (cell.label.clone(), sub, TXT)
                }
            }
            "who_plays" => {
                self.initial(tx + 14.0 * s, cy + ch / 2.0, 14.0, "?", Fill::Solid(hex(0x3a3a3a)), DIM);
                tx += 38.0 * s;
                (cell.label.clone(), t("account, new account or guest"), TXT)
            }
            "figure" => {
                let l = id.and_then(|i| x.seats.get(&(i as u32))).cloned().unwrap_or_default();
                self.c.rrect(cx, cy + 6.0 * s, 4.0 * s, ch - 12.0 * s, 3.0 * s, Some(Fill::Solid(l.colour)), None);
                let (fx, fy) = (tx, cy + (ch - 40.0 * s) / 2.0);
                self.c.rrect(fx, fy, 40.0 * s, 40.0 * s, 9.0 * s, Some(Fill::Solid(fade(l.colour, 0x22 as f32 / 255.0))), None);
                art::avatar(self.c, fx + 2.0 * s, fy + 2.0 * s, 36.0 * s, 36.0 * s, l.colour, l.faction);
                tx += 50.0 * s;
                if !self.narrow {
                    let crest_x = cx + cw - 10.0 * s - 26.0 * s;
                    let names = [x.crest_names[0].as_str(), x.crest_names[1].as_str(), x.crest_names[2].as_str()];
                    art::crest(self.c, crest_x, cy + (ch - 32.0 * s) / 2.0, 26.0 * s, 32.0 * s, l.colour, l.faction, names);
                }
                (format!("● {}", cell.label), cell.detail.clone(), l.colour)
            }
            "give" => {
                self.text(tx, cy + (ch - 27.0 * s) / 2.0, 27.0, "+", 20.0, REGULAR, DIM);
                tx += 50.0 * s;
                (cell.label.clone(), cell.detail.clone(), TXT)
            }
            _ => (cell.label.clone(), cell.detail.clone(), TXT),
        };
        let right = if kind == "figure" && !self.narrow { cx + cw - 46.0 * s } else { cx + cw - 10.0 * s };
        let tw = right - tx;
        let has_sub = !sub.is_empty();
        let ty = if has_sub { cy + (ch - (20.25 + 16.9) * s) / 2.0 } else { cy + (ch - 20.25 * s) / 2.0 };
        let mut lx = tx;
        let title_fit = self.c.fit(&title, tw, 15.0 * s, BOLD);
        lx += self.text(lx, ty, 20.25, &title_fit, 15.0, BOLD, title_col);
        // Badges after the name.
        if kind == "player"
            && let Some(p) = id.and_then(|i| x.players.get(&(i as u32)))
        {
            let parts: Vec<&str> = cell.detail.split(" · ").filter(|d| !d.is_empty()).collect();
            let mut k = 0;
            if p.main {
                let badge = if parts.len() >= 2 { format!("{} · {}", parts[0], parts[1]) } else { t("Main account · progress") };
                k = 2.min(parts.len());
                lx += 6.0 * s;
                let room = right - lx - 12.0 * s;
                let text = self.c.fit(&format!("★ {badge}"), room.max(0.0), 12.5 * s, SEMI);
                if !text.is_empty() {
                    lx += self.chip(lx, ty + 1.0 * s, &text, hex(0x3a3212), hex(0xffd54f), 6.0);
                }
            }
            if p.figures > 1 {
                let n = parts.get(k).map(|s| s.to_string()).unwrap_or_else(|| tf("{n} figures", &[("n", &p.figures)]));
                lx += 6.0 * s;
                self.chip(lx, ty + 1.0 * s, &n, hex(0x501008), hex(0xffc040), 8.0);
            }
        }
        if kind == "input" && id.and_then(|i| x.inputs.get(i as usize)).is_some_and(|l| l.main) && !self.narrow {
            lx += 6.0 * s;
            let label = t("main input");
            let w = self.measure(&label, 10.5, SEMI) + 12.0 * s;
            self.c.rrect(lx, ty + 3.0 * s, w, 16.0 * s, 8.0 * s, Some(Fill::Solid(hex(0x402800))), None);
            self.text(lx + 6.0 * s, ty + 3.0 * s, 16.0, &label, 10.5, SEMI, hex(0xfcc000));
        }
        if has_sub {
            let sub = self.c.fit(&sub, tw, 12.5 * s, REGULAR);
            self.text(tx, ty + 20.25 * s, 16.9, &sub, 12.5, REGULAR, DIM);
        }
        if cell.focused && self.show_focus {
            self.focus_ring(cx, cy, cw, ch, r);
        }
        self.hit(cx, cy, cw, ch, cell_target(row, idx));
    }

    /// A round initial (`.ini`, 28px).
    fn initial(&mut self, cx: f32, cy: f32, r: f32, t: &str, fill: Fill, c: Rgba) {
        let s = self.s;
        self.c.circle(cx, cy, r * s, Some(fill), None);
        let emoji = t.chars().next().is_some_and(|c| c as u32 > 0x2000 && c != '–');
        let fs = if emoji { 15.0 } else { 15.0 };
        let w = self.measure(t, fs, HEAVY);
        self.text(cx - w / 2.0, cy - fs * 1.35 * s / 2.0, fs * 1.35, t, fs, HEAVY, c);
    }

    /// A `.chip`; returns its width.
    #[allow(clippy::too_many_arguments)]
    fn chip(&mut self, x: f32, y: f32, t: &str, bg: Rgba, fg: Rgba, padx: f32) -> f32 {
        let s = self.s;
        let w = self.measure(t, 12.5, SEMI) + 2.0 * padx * s;
        let h = (12.5 * 1.35 + 4.0) * s;
        self.c.rrect(x, y, w, h, h / 2.0, Some(Fill::Solid(bg)), None);
        self.text(x + padx * s, y + 2.0 * s, 12.5 * 1.35, t, 12.5, SEMI, fg);
        w
    }

    // ---- Game mode ------------------------------------------------------

    fn mode(&mut self, view: &View, x: &Extra, bx: f32, y: f32, bw: f32) -> f32 {
        let s = self.s;
        let mut y = y;
        if view.path.is_empty() {
            y = self.note(bx, y, bw, &t("Everything applies at once, mid-game, without a restart. A map change saves automatically first. Up/down chooses, left/right changes, A shows every value as a list or opens a submenu.")) + 12.0 * s;
        }
        for (i, r) in view.rows.iter().enumerate() {
            let Some(cell) = r.cells.first() else { continue };
            match cell.kind.as_str() {
                "up" => {
                    let label = format!("‹ {}", cell.label);
                    let (w, h) = self.button(bx, y, &label, Btn::Normal, cell.focused, true, Some(cell_target(i, 0)));
                    let crumb = view.path.join(" › ");
                    self.text(bx + w + 10.0 * s, y + (h - 20.25 * s) / 2.0, 20.25, &crumb, 15.0, BOLD, hex(0xffff90));
                    y += h + 12.0 * s;
                }
                "submenu" => {
                    let h = (12.0 * 2.0 + 36.0 + 2.0) * s;
                    self.c.rrect(bx, y, bw, h, 12.0 * s, Some(Fill::Solid(hex(0x120a08))), Some((LINE, s)));
                    self.c.rrect_full(bx, y, 4.0 * s, h, [12.0 * s, 0.0, 0.0, 12.0 * s], Some(Fill::Solid(ACC2)), None, false);
                    let ly = y + (h - 20.25 * s) / 2.0;
                    let mut lx = bx + 18.0 * s;
                    lx += self.text(lx, ly, 20.25, "☰", 15.0, SEMI, ACC2) + 8.0 * s;
                    self.text(lx, ly, 20.25, &cell.label, 15.0, SEMI, TXT);
                    // Right: summary, then the "Submenu ›" pill.
                    let pill = format!("{} ›", t("Submenu"));
                    let pw = self.measure(&pill, 12.5, BOLD) + 22.0 * s;
                    let px = bx + bw - 14.0 * s - pw;
                    let ph = 21.0 * s;
                    self.c.rrect(px, y + (h - ph) / 2.0, pw, ph, ph / 2.0, None, Some((ACC2, s)));
                    self.text(px + 11.0 * s, y + (h - ph) / 2.0 + 1.0 * s, 18.0, &pill, 12.5, BOLD, ACC2);
                    let sw = self.measure(&cell.detail, 14.0, REGULAR);
                    self.text(px - 10.0 * s - sw, y + (h - 18.9 * s) / 2.0, 18.9, &cell.detail, 14.0, REGULAR, DIM);
                    if cell.focused && self.show_focus {
                        self.focus_ring(bx, y, bw, h, 12.0 * s);
                    }
                    self.hit(bx, y, bw, h, cell_target(i, 0));
                    y += h + 6.0 * s;
                }
                _ => {
                    let help = if cell.focused && self.show_focus && !r.help.is_empty() { r.help.clone() } else { String::new() };
                    let help_lines = if help.is_empty() { Vec::new() } else { self.c.wrap(&help, bw - 28.0 * s, 13.0 * s, REGULAR) };
                    let h = (12.0 * 2.0 + 36.0 + 2.0) * s + if help_lines.is_empty() { 0.0 } else { 10.0 * s + help_lines.len() as f32 * 17.55 * s };
                    self.c.rrect(bx, y, bw, h, 12.0 * s, Some(Fill::Solid(hex(0x1e0e0c))), Some((LINE, s)));
                    let top = y + 13.0 * s;
                    let ly = top + (36.0 - 20.25) / 2.0 * s;
                    let mut lx = bx + 15.0 * s;
                    lx += self.text(lx, ly, 20.25, &cell.label, 15.0, SEMI, TXT);
                    let per = x.per_player.contains(&cell.option);
                    if per {
                        lx += 6.0 * s;
                        lx += self.chip(lx, ly + 1.0 * s, &format!("👤 {}", t("optionally also per player")), hex(0x203038), hex(0xa7bec5), 8.0);
                    }
                    if let Some(n) = x.differ.get(&cell.option).filter(|n| **n > 0) {
                        lx += 6.0 * s;
                        self.chip(lx, ly + 1.0 * s, &tf("{n} differ", &[("n", n)]), hex(0x501008), hex(0xffc040), 8.0);
                    }
                    // ‹ value ›
                    let vw = (self.measure(&cell.detail, 15.0, BOLD) + 8.0 * s).max(150.0 * s);
                    let ax2 = bx + bw - 15.0 * s - 36.0 * s;
                    let vx = ax2 - 6.0 * s - vw;
                    let ax1 = vx - 6.0 * s - 36.0 * s;
                    for (ax, sym, fwd) in [(ax1, "‹", false), (ax2, "›", true)] {
                        self.c.rrect(ax, top, 36.0 * s, 36.0 * s, 10.0 * s, Some(Fill::Solid(hex(0x3a0a08))), Some((hex(0x687a80), s)));
                        let w = self.measure(sym, 18.0, REGULAR);
                        self.text(ax + (36.0 * s - w) / 2.0, top + (36.0 - 24.3) / 2.0 * s, 24.3, sym, 18.0, REGULAR, TXT);
                        self.hit(ax, top, 36.0 * s, 36.0 * s, format!("{{\"step\":{{\"row\":{i},\"forward\":{fwd}}}}}"));
                    }
                    let tw = self.measure(&cell.detail, 15.0, BOLD);
                    self.text(vx + (vw - tw) / 2.0, ly, 20.25, &cell.detail, 15.0, BOLD, WHITE);
                    for (k, l) in help_lines.iter().enumerate() {
                        self.text(bx + 15.0 * s, top + 36.0 * s + 10.0 * s + k as f32 * 17.55 * s, 17.55, l, 13.0, REGULAR, DIM);
                    }
                    if cell.focused && self.show_focus {
                        self.focus_ring(bx, y, bw, h, 12.0 * s);
                    }
                    self.hit(vx, y, vw, h, cell_target(i, 0));
                    self.hit(bx, y, ax1 - bx, h, cell_target(i, 0));
                    y += h + 6.0 * s;
                }
            }
        }
        y
    }

    // ---- Saves ----------------------------------------------------------

    fn saves(&mut self, view: &View, x: &Extra, bx: f32, y: f32, bw: f32) -> f32 {
        let s = self.s;
        let mut y = self.h3(bx, y, &t("Save the current game"));
        let mut listed = false;
        for (i, r) in view.rows.iter().enumerate() {
            if r.key == "save" {
                // Name field + Save.
                let save_cell = r.cells.iter().position(|c| c.kind == "save_now");
                let btn_label = save_cell.map_or_else(|| t("Save"), |k| r.cells[k].label.clone());
                let bwid = self.measure(&btn_label, 15.0, SEMI) + 38.0 * s;
                let fh = (11.0 * 2.0 + 20.25 + 2.0) * s;
                let fw = bw - bwid - 10.0 * s;
                if let Some(field) = r.cells.iter().find(|c| c.kind == "name_field") {
                    self.c.rrect(bx, y, fw, fh, 12.0 * s, Some(Fill::Solid(hex(0x0d0f0b))), Some((hex(0x687a80), s)));
                    let typed = x.save_text.clone().filter(|t| !t.is_empty()).or_else(|| (!field.label.is_empty()).then(|| field.label.clone()));
                    match typed {
                        Some(tx) => {
                            let w = self.text(bx + 13.0 * s, y + 12.0 * s, 20.25, &tx, 15.0, REGULAR, WHITE);
                            if x.save_text.is_some() {
                                self.c.rect(bx + 14.0 * s + w, y + 13.0 * s, 2.0 * s, 18.0 * s, ACC2);
                            }
                        }
                        None => {
                            let hint = if x.save_hint.is_empty() { field.detail.clone() } else { x.save_hint.clone() };
                            self.text(bx + 13.0 * s, y + 12.0 * s, 20.25, &hint, 15.0, REGULAR, hex(0x757575));
                        }
                    }
                    if field.focused && self.show_focus {
                        self.focus_ring(bx, y, fw, fh, 12.0 * s);
                    }
                    let k = r.cells.iter().position(|c| c.kind == "name_field").unwrap_or(0);
                    self.hit(bx, y, fw, fh, cell_target(i, k));
                }
                if let Some(k) = save_cell {
                    let c = &r.cells[k];
                    self.button(bx + fw + 10.0 * s, y, &btn_label, Btn::Pri, c.focused, c.enabled, Some(cell_target(i, k)));
                }
                y += fh + 12.0 * s;
                y = self.note(bx, y, bw, &t("The name is optional – without one the save is called as suggested in grey above.")) + 12.0 * s;
                continue;
            }
            if !listed {
                y = self.h3(bx, y + 2.0 * s, &t("Saved games"));
                listed = true;
            }
            y = self.save_row(r, i, x, bx, y, bw);
        }
        if !listed {
            y = self.h3(bx, y + 2.0 * s, &t("Saved games"));
            self.text(bx + 2.0 * s, y + 10.0 * s, 20.25, &t("Nothing saved yet."), 15.0, REGULAR, DIM);
            y += 40.0 * s;
        }
        y
    }

    fn save_row(&mut self, r: &RowView, i: usize, x: &Extra, bx: f32, y: f32, bw: f32) -> f32 {
        let s = self.s;
        let h = (10.0 * 2.0 + 68.0 + 2.0) * s;
        let load = r.cells.iter().position(|c| c.kind == "load");
        let focused_row = load.is_some_and(|k| r.cells[k].focused);
        self.c.rrect(bx, y, bw, h, 14.0 * s, Some(Fill::Solid(hex(0x1e0e0c))), Some((LINE, s)));
        let Some(k) = load else { return y + h + 8.0 * s };
        let cell = &r.cells[k];
        // Preview: the figures on a gradient.
        let (px, py) = (bx + 13.0 * s, y + 11.0 * s);
        let seats = x.save_seats.get(&cell.save).cloned().unwrap_or_default();
        let first = seats.first().map_or(hex(0x43a047), |s| s.0);
        self.c.rrect(px, py, 120.0 * s, 68.0 * s, 10.0 * s, Some(Fill::Line(px, py, px + 120.0 * s, py + 68.0 * s, fade(first, 0x66 as f32 / 255.0), hex(0x0a0a0a))), None);
        let n = seats.len().min(8) as f32;
        let mut ax = px + (120.0 * s - n * 24.0 * s - (n - 1.0).max(0.0) * 2.0 * s) / 2.0;
        for (c, f) in seats.iter().take(8) {
            art::avatar(self.c, ax, py + 68.0 * s - 30.0 * s, 24.0 * s, 24.0 * s, *c, *f);
            ax += 26.0 * s;
        }
        // Title, chip, time.
        let ix = px + 120.0 * s + 14.0 * s;
        let rename = r.cells.iter().position(|c| c.kind == "rename");
        let delete = r.cells.iter().position(|c| c.kind == "delete");
        let ren_label = rename.map_or_else(String::new, |k| r.cells[k].label.clone());
        let ren_w = self.measure(&ren_label, 13.5, SEMI) + 26.0 * s;
        let right = bx + bw - 13.0 * s - 42.0 * s - 14.0 * s - ren_w - 14.0 * s;
        let (title, auto) = (cell.label.clone(), cell.detail.clone());
        let sub = x.save_sub.get(&cell.save).cloned().unwrap_or_default();
        let ty = y + (h - (22.95 + 3.0 + 18.2) * s) / 2.0;
        let title = self.c.fit(&title, right - ix, 17.0 * s, BOLD);
        let mut tx = ix + self.text(ix, ty, 22.95, &title, 17.0, BOLD, TXT);
        if !auto.is_empty() {
            tx += 8.0 * s;
            let w = self.measure(&auto, 12.5, SEMI) + 16.0 * s;
            if tx + w < right {
                self.chip(tx, ty + 2.0 * s, &auto, hex(0x3a1a10), hex(0xffff90), 8.0);
            }
        }
        let sub = self.c.fit(&sub, right - ix, 13.5 * s, REGULAR);
        self.text(ix, ty + 25.95 * s, 18.2, &sub, 13.5, REGULAR, DIM);
        // Rename, ✕.
        let bh = (7.0 * 2.0 + 18.2 + 2.0) * s;
        let rx = bx + bw - 13.0 * s - 42.0 * s - 14.0 * s - ren_w;
        if let Some(k) = rename {
            let c = &r.cells[k];
            self.button(rx, y + (h - bh) / 2.0, &ren_label, Btn::Small, c.focused, c.enabled, Some(cell_target(i, k)));
        }
        if let Some(k) = delete {
            let c = &r.cells[k];
            let (dx, dy) = (bx + bw - 13.0 * s - 42.0 * s, y + (h - 42.0 * s) / 2.0);
            self.c.rrect(dx, dy, 42.0 * s, 42.0 * s, 10.0 * s, Some(Fill::Solid(hex(0x3a0a0a))), Some((hex(0x8a2020), s)));
            let w = self.measure("✕", 18.0, REGULAR);
            self.text(dx + (42.0 * s - w) / 2.0, dy + (42.0 - 24.3) / 2.0 * s, 24.3, "✕", 18.0, REGULAR, WHITE);
            if c.focused && self.show_focus {
                self.focus_ring(dx, dy, 42.0 * s, 42.0 * s, 10.0 * s);
            }
            self.hit(dx, dy, 42.0 * s, 42.0 * s, cell_target(i, k));
        }
        if focused_row && self.show_focus {
            self.focus_ring(bx, y, bw, h, 14.0 * s);
        }
        self.hit(bx, y, rx - bx - 8.0 * s, h, cell_target(i, k));
        y + h + 8.0 * s
    }

    // ---- Switch game ----------------------------------------------------

    fn switch(&mut self, view: &View, x: &Extra, bx: f32, y: f32, bw: f32) -> f32 {
        let s = self.s;
        let names = x.players_in_round.join(", ");
        let mut y = self.note(bx, y, bw, &tf("Only games all {n} ({names}) can play together. Everybody switches along.", &[("n", &x.players_in_round.len()), ("names", &names)])) + 12.0 * s;
        let mut i = 0;
        let rows = &view.rows;
        let mut any = false;
        while i < rows.len() {
            let r = &rows[i];
            if !r.heading.is_empty() {
                y = self.h3(bx, y, &r.heading);
            }
            let Some(first) = r.cells.first() else {
                i += 1;
                continue;
            };
            if first.kind == "hidden_toggle" {
                y += 4.0 * s;
                let label = format!("▸ {}", first.label);
                let w = self.text(bx, y, 20.25, &label, 15.0, REGULAR, DIM);
                if first.focused && self.show_focus {
                    self.focus_ring(bx - 4.0 * s, y - 2.0 * s, w + 8.0 * s, 24.0 * s, 6.0 * s);
                }
                self.hit(bx, y, w, 20.25 * s, cell_target(i, 0));
                y += 28.0 * s;
                i += 1;
                continue;
            }
            // A row of covers: "recent" ones 170px wide, the others fill the width.
            any = true;
            let recent = r.key.starts_with("recent");
            let n = x.switch_columns.max(1) as f32;
            let gap = 12.0 * s;
            let cw = if recent { 170.0 * s } else { ((bw - gap * (n - 1.0)) / n).max(1.0) };
            let ch = cw * 4.0 / 3.0;
            let mut cx = bx;
            for (k, cell) in r.cells.iter().enumerate() {
                self.cover(cell, x, i, k, cx, y, cw, ch);
                cx += cw + gap;
            }
            y += ch + gap;
            i += 1;
        }
        if !any {
            y = self.note(bx, y, bw, &t("No other game fits this round.")) + 8.0 * s;
        }
        y
    }

    #[allow(clippy::too_many_arguments)]
    fn cover(&mut self, cell: &CellView, xt: &Extra, row: usize, k: usize, x: f32, y: f32, w: f32, h: f32) {
        let s = self.s;
        let (c0, c1, emoji) = cover_art(&cell.game);
        let off = cell.kind == "hidden_cover";
        let a = if off { 0.38 } else { 1.0 };
        // 160deg gradient.
        let ang = 160f32.to_radians();
        let (dx, dy) = (ang.sin(), -ang.cos());
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let half = (w * dx.abs() + h * dy.abs()) / 2.0;
        self.c.rrect(x, y, w, h, 14.0 * s, Some(Fill::Line(cx - dx * half, cy - dy * half, cx + dx * half, cy + dy * half, fade(c0, a), fade(c1, a))), Some((fade(LINE, a), s)));
        let ew = self.measure(emoji, 54.0, REGULAR);
        self.c.tint_emoji = false;
        self.text(x + (w - ew) / 2.0, y + h * 0.18, 72.0, emoji, 54.0, REGULAR, fade(WHITE, a));
        self.c.tint_emoji = true;
        let name_lines = self.c.wrap(&cell.label, w - 20.0 * s, 16.0 * s, HEAVY);
        let detail = if cell.detail.is_empty() { xt.cover_detail.get(&cell.game).cloned().unwrap_or_default() } else { cell.detail.clone() };
        let mut ty = y + h - 10.0 * s - 16.2 * s - name_lines.len() as f32 * 17.6 * s;
        for l in &name_lines {
            self.text(x + 11.0 * s, ty + s, 17.6, l, 16.0, HEAVY, fade(hexa(0, 0xaa), a));
            self.text(x + 10.0 * s, ty, 17.6, l, 16.0, HEAVY, fade(WHITE, a));
            ty += 17.6 * s;
        }
        let d = self.c.fit(&detail, w - 20.0 * s, 12.0 * s, REGULAR);
        self.text(x + 10.0 * s, ty, 16.2, &d, 12.0, REGULAR, fade(WHITE, 0.9 * a));
        if cell.focused && self.show_focus {
            self.focus_ring(x, y, w, h, 14.0 * s);
        }
        if !off {
            self.hit(x, y, w, h, cell_target(row, k));
        }
    }

    // ---- Figure cards ---------------------------------------------------

    fn cards(&mut self, view: &View, x: &Extra, wx: f32, top: f32, ww: f32, bh: f32) {
        super::cards_draw::draw(self.c, self.s, self.compact, view, x, wx, top, ww, bh, &mut self.hits);
    }

    // ---- Dialogs --------------------------------------------------------

    /// `#modal .box`: centred, max 520 wide.
    fn modal_box(&mut self, w: f32, h: f32) -> (f32, f32) {
        let s = self.s;
        let (cw, ch) = (self.c.width(), self.c.height());
        self.c.rect(0.0, 0.0, cw, ch, hexa(0, 0xaa));
        let (x, y) = (((cw - w) / 2.0).floor(), ((ch - h) / 2.0).floor().max(16.0 * s));
        if self.c.game_page(x, y, w, h) {
            self.c.bevel(x, y, w, h, (2.0 * s).round(), false);
        } else {
            self.c.rrect(x, y, w, h, 18.0 * s, Some(Fill::Solid(hex(0x200c0a))), Some((hex(0xa7bec5), s)));
        }
        (x, y)
    }

    fn dialog(&mut self, d: &DialogView) {
        let s = self.s;
        let pad = if self.compact { 10.0 } else { 20.0 } * s;
        let w = (520.0 * s).min(self.c.width() - 32.0 * s);
        let inner = w - 2.0 * pad;
        let title = self.c.wrap(&d.title, inner, 20.0 * s, BOLD);
        let text = if d.text.is_empty() { Vec::new() } else { self.c.wrap(&d.text, inner, 15.0 * s, REGULAR) };
        // A confirmation: its one choice is the action button beside Cancel.
        let confirm = d.choices.len() == 1 && d.choices[0].action == serde_json::json!("close");
        let choice_h = (11.0 * 2.0 + 20.25 + 2.0) * s;
        let mut h = pad * 2.0 + title.len() as f32 * 27.0 * s + 8.0 * s;
        if !text.is_empty() {
            h += text.len() as f32 * 20.25 * s + 16.0 * s;
        }
        if !d.table.is_empty() {
            h += (d.table.len() + 1) as f32 * 26.0 * s + 14.0 * s;
        }
        if !confirm {
            for c in &d.choices {
                h += choice_h + if c.detail.is_empty() { 0.0 } else { 17.55 * s } + 8.0 * s;
            }
            h += 6.0 * s;
        }
        h += choice_h;
        let h = h.min(self.c.height() - 32.0 * s);
        let (bx, by) = self.modal_box(w, h);
        let mut y = by + pad;
        for l in &title {
            self.text(bx + pad, y, 27.0, l, 20.0, BOLD, TXT);
            y += 27.0 * s;
        }
        y += 8.0 * s;
        for l in &text {
            self.text(bx + pad, y, 20.25, l, 15.0, REGULAR, hex(0xe0e0a0));
            y += 20.25 * s;
        }
        if !text.is_empty() {
            y += 16.0 * s;
        }
        if !d.table.is_empty() {
            let cw = inner / 3.0;
            for (ri, row) in d.table.iter().enumerate() {
                for (k, cell) in row.iter().enumerate() {
                    let c = if k == 0 || ri == 0 { DIM } else { TXT };
                    let wgt = if ri == 0 { SEMI } else { REGULAR };
                    let tt = self.c.fit(cell, cw - 12.0 * s, 13.5 * s, wgt);
                    self.text(bx + pad + k as f32 * cw + 6.0 * s, y + 4.0 * s, 18.2, &tt, 13.5, wgt, c);
                }
                self.c.rect(bx + pad, y + 26.0 * s, inner, s, LINE);
                y += 26.0 * s;
            }
            y += 14.0 * s;
        }
        if !confirm {
            for (k, c) in d.choices.iter().enumerate() {
                let ch = choice_h + if c.detail.is_empty() { 0.0 } else { 17.55 * s };
                let (bg, border) = if c.current { (ACC, hex(0xfcdc00)) } else { (hex(0x3a0a08), hex(0x687a80)) };
                let a = if c.enabled { 1.0 } else { 0.4 };
                self.c.rrect(bx + pad, y, inner, ch, 12.0 * s, Some(Fill::Solid(fade(bg, a))), Some((fade(border, a), s)));
                let label = if c.current { format!("{} ✓", c.label) } else { c.label.clone() };
                self.text(bx + pad + 18.0 * s, y + 12.0 * s, 20.25, &label, 15.0, SEMI, fade(WHITE, a));
                if !c.detail.is_empty() {
                    let dt = self.c.fit(&c.detail, inner - 36.0 * s, 13.0 * s, REGULAR);
                    self.text(bx + pad + 18.0 * s, y + 12.0 * s + 20.25 * s, 17.55, &dt, 13.0, REGULAR, DIM);
                }
                if k == d.selected {
                    self.focus_ring(bx + pad, y, inner, ch, 12.0 * s);
                }
                self.hit(bx + pad, y, inner, ch, format!("{{\"choice\":{k}}}"));
                y += ch + 8.0 * s;
            }
            y += 6.0 * s;
        }
        // Actions, right-aligned: Cancel (and the confirming button).
        let mut rx = bx + w - pad;
        if confirm {
            // The footer's symbol on its confirmation (the prototype's "↻ Neu starten").
            let label = d.choices[0].label.clone();
            let sym = self.footer_symbols.iter().find(|(l, _)| *l == label).map(|(_, s)| *s);
            let label = sym.map_or(label.clone(), |s| format!("{s} {label}"));
            let bw2 = self.measure(&label, 15.0, SEMI) + 38.0 * s;
            rx -= bw2;
            let kind = if d.title.contains('?') && (label.contains("beenden") || label.contains("Quit")) { Btn::Danger } else { Btn::Pri };
            self.button(rx, y, &label, kind, d.selected == 0, true, Some("{\"choice\":0}".into()));
            rx -= 10.0 * s;
        }
        let cw2 = self.measure(&d.cancel, 15.0, SEMI) + 38.0 * s;
        rx -= cw2;
        self.button(rx, y, &d.cancel, Btn::Normal, false, true, Some("{\"choice\":null}".into()));
        if self.glyphs {
            self.glyph(rx - 30.0 * s, y + choice_h / 2.0, "east", 22.0);
        }
    }

    fn value_list(&mut self, l: &ListView) {
        let s = self.s;
        let pad = if self.compact { 10.0 } else { 20.0 } * s;
        let w = (520.0 * s).min(self.c.width() - 32.0 * s);
        let inner = w - 2.0 * pad;
        let item_h = (11.0 * 2.0 + 20.25 + 2.0) * s;
        let n = l.items.len();
        let avail = self.c.height() - 32.0 * s - pad * 2.0 - 35.0 * s - item_h - 14.0 * s;
        let fit = ((avail + 8.0 * s) / (item_h + 8.0 * s)).floor().max(1.0) as usize;
        let shown = n.min(fit);
        let first = if l.selected >= shown { l.selected + 1 - shown } else { 0 };
        let h = pad * 2.0 + 35.0 * s + shown as f32 * (item_h + 8.0 * s) + 6.0 * s + item_h;
        let (bx, by) = self.modal_box(w, h);
        let mut y = by + pad;
        self.text(bx + pad, y, 27.0, &l.title, 20.0, BOLD, TXT);
        y += 35.0 * s;
        for (k, (label, taken, current)) in l.items.iter().enumerate().skip(first).take(shown) {
            let a = if *taken { 0.4 } else { 1.0 };
            let (bg, border) = if *current { (ACC, hex(0xfcdc00)) } else { (hex(0x3a0a08), hex(0x687a80)) };
            self.c.rrect(bx + pad, y, inner, item_h, 12.0 * s, Some(Fill::Solid(fade(bg, a))), Some((fade(border, a), s)));
            let mut tx = bx + pad + 18.0 * s;
            tx += self.text(tx, y + 12.0 * s, 20.25, label, 15.0, SEMI, fade(WHITE, a));
            if *current {
                self.text(tx, y + 12.0 * s, 20.25, " ✓", 15.0, SEMI, WHITE);
            }
            if *taken {
                self.text(tx + 8.0 * s, y + 13.0 * s, 17.55, &t("taken"), 13.0, REGULAR, DIM);
            }
            if k == l.selected {
                self.focus_ring(bx + pad, y, inner, item_h, 12.0 * s);
            }
            self.hit(bx + pad, y, inner, item_h, format!("{{\"choice\":{k}}}"));
            y += item_h + 8.0 * s;
        }
        y += 6.0 * s;
        let cw2 = self.measure(&l.cancel, 15.0, SEMI) + 38.0 * s;
        let rx = bx + w - pad - cw2;
        self.button(rx, y, &l.cancel, Btn::Normal, false, true, Some("{\"choice\":null}".into()));
        if self.glyphs {
            self.glyph(rx - 30.0 * s, y + item_h / 2.0, "east", 22.0);
        }
    }

    fn keyboard(&mut self, k: &KeyboardView) {
        let s = self.s;
        let small = self.compact;
        let pad = if small { 10.0 } else { 20.0 } * s;
        let key = if small { 28.0 } else { 36.0 } * s;
        let keyh = if small { 26.0 } else { 36.0 } * s;
        let gap = if small { 3.0 } else { 5.0 } * s;
        let fs = if small { 12.0 } else { 15.0 };
        let rows: Vec<Vec<String>> = k
            .rows
            .iter()
            .map(|r| {
                r.iter()
                    .map(|v| match v {
                        serde_json::Value::Object(m) => m.get("char").and_then(|c| c.as_str()).map(|c| if k.upper { c.to_uppercase() } else { c.to_owned() }).unwrap_or_default(),
                        serde_json::Value::String(n) => match n.as_str() {
                            "shift" => "⇧".into(),
                            "space" => t("Space"),
                            "backspace" => "⌫".into(),
                            "done" => format!("✓ {}", t("Done")),
                            o => o.into(),
                        },
                        _ => String::new(),
                    })
                    .collect()
            })
            .collect();
        let widths: Vec<Vec<f32>> = rows
            .iter()
            .map(|r| r.iter().map(|l| if l.chars().count() > 1 { self.measure(l, fs, SEMI) + 28.0 * s } else { key }).collect())
            .collect();
        let rw = widths.iter().map(|r| r.iter().sum::<f32>() + gap * (r.len().max(1) - 1) as f32).fold(0.0, f32::max);
        let w = (rw + 2.0 * pad).max(380.0 * s).min(self.c.width() - 32.0 * s);
        let field_h = if small { 32.0 } else { 46.0 } * s;
        let h = pad * 2.0 + field_h + if small { 6.0 } else { 12.0 } * s + rows.len() as f32 * (keyh + gap);
        let (bx, by) = self.modal_box(w, h);
        let mut y = by + pad;
        self.c.rrect(bx + pad, y, w - 2.0 * pad, field_h, 12.0 * s, Some(Fill::Solid(hex(0x0d0f0b))), Some((hex(0x687a80), s)));
        let ffs = if small { 14.0 } else { 18.0 };
        let tw = self.text(bx + pad + 12.0 * s, y + (field_h - ffs * 1.35 * s) / 2.0, ffs * 1.35, &k.text, ffs, REGULAR, WHITE);
        self.c.rect(bx + pad + 13.0 * s + tw, y + (field_h - 20.0 * s) / 2.0, 2.0 * s, 20.0 * s, ACC2);
        y += field_h + if small { 6.0 } else { 12.0 } * s;
        for (ri, r) in rows.iter().enumerate() {
            let total = widths[ri].iter().sum::<f32>() + gap * (r.len().max(1) - 1) as f32;
            let mut x = bx + (w - total) / 2.0;
            for (ci, label) in r.iter().enumerate() {
                let kw = widths[ri][ci];
                let done = label.starts_with('✓');
                let (bg, border) = if done { (ACC, hex(0xfcdc00)) } else { (hex(0x3a0a08), hex(0x687a80)) };
                self.c.rrect(x, y, kw, keyh, 9.0 * s, Some(Fill::Solid(bg)), Some((border, s)));
                let lw = self.measure(label, fs, SEMI);
                self.text(x + (kw - lw) / 2.0, y + (keyh - fs * 1.35 * s) / 2.0, fs * 1.35, label, fs, SEMI, WHITE);
                if k.cursor == (ri, ci) {
                    self.focus_ring(x, y, kw, keyh, 9.0 * s);
                }
                x += kw + gap;
            }
            y += keyh + gap;
        }
    }

    fn remap(&mut self, r: &super::view::RemapView) {
        let s = self.s;
        let pad = 20.0 * s;
        let w = (520.0 * s).min(self.c.width() - 32.0 * s);
        let h = 260.0 * s;
        let (bx, by) = self.modal_box(w, h);
        let mut y = by + pad;
        self.text(bx + pad, y, 27.0, &tf("Remap {input}", &[("input", &r.input)]), 20.0, BOLD, TXT);
        y += 35.0 * s;
        self.c.rrect(bx + pad, y, w - 2.0 * pad, 92.0 * s, 14.0 * s, Some(Fill::Solid(hex(0x0d0f0b))), Some((hex(0x687a80), s)));
        self.c.rrect(bx + pad + 14.0 * s, y + 14.0 * s, 64.0 * s, 64.0 * s, 16.0 * s, Some(Fill::Solid(hex(0x3a3a3a))), None);
        let gl = glyph_label(&r.glyph).to_owned();
        let gw = self.measure(&gl, 24.0, HEAVY);
        self.text(bx + pad + 14.0 * s + (64.0 * s - gw) / 2.0, y + 14.0 * s + 16.0 * s, 32.4, &gl, 24.0, HEAVY, WHITE);
        let note = self.c.wrap(&r.note, w - 2.0 * pad - 110.0 * s, 20.0 * s, HEAVY);
        for (k, l) in note.iter().enumerate().take(2) {
            self.text(bx + pad + 94.0 * s, y + 20.0 * s + k as f32 * 27.0 * s, 27.0, l, 20.0, HEAVY, TXT);
        }
        y += 104.0 * s;
        let frac = (r.left_ms as f32 / 8000.0).clamp(0.0, 1.0);
        self.c.rrect(bx + pad, y, w - 2.0 * pad, 6.0 * s, 3.0 * s, Some(Fill::Solid(hex(0x3a0a08))), None);
        self.c.rrect(bx + pad, y, (w - 2.0 * pad) * frac, 6.0 * s, 3.0 * s, Some(Fill::Solid(ACC2)), None);
        y += 20.0 * s;
        let mut cx = bx + pad;
        for (f, p) in r.changes.iter().take(6) {
            let tt = format!("{f} → {p}");
            cx += self.text(cx, y, 17.0, &tt, 12.5, BOLD, WHITE) + 12.0 * s;
        }
    }

    fn toast(&mut self, text: &str) {
        let s = self.s;
        let cw = self.c.width();
        let tw = self.measure(text, 15.0, REGULAR).min(cw * 0.9 - 34.0 * s);
        let (w, h) = (tw + 34.0 * s, (10.0 * 2.0 + 20.25 + 2.0) * s);
        let x = (cw - w) / 2.0;
        let y = 14.0 * s;
        self.c.rrect(x, y, w, h, 12.0 * s, Some(Fill::Solid(hexa(0, 0xdd))), Some((hex(0x444444), s)));
        let t = self.c.fit(text, tw, 15.0 * s, REGULAR);
        self.text(x + 17.0 * s, y + 11.0 * s, 20.25, &t, 15.0, REGULAR, TXT);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Btn {
    Normal,
    Pri,
    Danger,
    Small,
    SmallProto,
}

fn cell_target(row: usize, cell: usize) -> String {
    format!("{{\"row\":{row},\"cell\":{cell}}}")
}

/// The glyph's label (for width and the remap dialog).
pub(crate) fn glyph_label(name: &str) -> &str {
    match name {
        "south" => "A",
        "east" => "B",
        "west" => "X",
        "north" => "Y",
        "lb" => "LB",
        "rb" => "RB",
        "lt" => "LT",
        "rt" => "RT",
        "menu" => "☰",
        "view" => "⧉",
        "dpad" => "✚",
        "dpad-up" => "▲",
        "dpad-down" => "▼",
        "dpad-left" => "◀",
        "dpad-right" => "▶",
        "ls" => "L3",
        "rs" => "R3",
        o => o,
    }
}

/// The prototype's cover colours and emoji per Warpzone game.
fn cover_art(game: &str) -> (Rgba, Rgba, &'static str) {
    let g = game.trim_end_matches("-port");
    if let Some((a, b, e)) = super::beta_covers::cover(g) {
        return (hex(a), hex(b), e);
    }
    let (a, b, e) = match g {
        "tetrinet" | "gtetrinet-ng" => (0x26c6da, 0x311b92, "🧱"),
        "siedler" | "s25coop" => (0x9ccc65, 0x3e2723, "🏰"),
        "vera20k" | "yr" => (0xab47bc, 0xb71c1c, "🪖"),
        "opents-coop" => (0x8d9e5c, 0x1b2e1b, "🪖"),
        "quake-iii-arena" => (0xff7043, 0x212121, "🔫"),
        "horizon" => (0x66bb6a, 0x4e342e, "⛏️"),
        "diablo" | "diablo-splitscreen" => (0xb71c1c, 0x000000, "😈"),
        "diablo2" | "diablo2-couch" => (0x8d6e63, 0x1a0000, "👹"),
        "opens4" | "wusel-engine" => (0xaed581, 0x33691e, "🌾"),
        "command-conquer-generals" => (0xbcaaa4, 0x263238, "🎖️"),
        "jedi-outcast" => (0x4dd0e1, 0x000000, "⚔️"),
        "transport-tycoon-deluxe" => (0xffd54f, 0x1b5e20, "🚗"),
        _ => (0x5c6bc0, 0x1a1f38, "🎯"),
    };
    (hex(a), hex(b), e)
}
