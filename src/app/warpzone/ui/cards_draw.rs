//! *(VERA, Warpzone fork)* The figure cards (docs/warp-menu.md §4
//! "Set up figures"), drawn as the prototype's `renderEdit`: the whole
//! menu, a card per figure in a grid that always fits (`fitCards`), cards
//! grown with the room (`zoomCards`), a cursor per controller in its
//! player's colour, value lists inside the card under their row.

use super::art;
use super::canvas::{BOLD, Canvas, Fill, HEAVY, REGULAR, Rgba, SEMI, fade, hex, hexa};
use super::draw::{ACC2, DIM, Extra, Hit, LINE, TXT, WHITE};
use super::view::{CardRowView, CardView, CursorView, View};
use crate::app::warpzone::text::t;

/// The prototype's `fitCards`: columns × rows so every card gets the most room.
pub(crate) fn fit(n: usize, w: f32, h: f32, gap: f32) -> (usize, usize) {
    let n = n.max(1);
    let (mut best, mut bs) = (1, -1.0f32);
    for c in 1..=n {
        let r = n.div_ceil(c);
        let cw = (w - gap * (c - 1) as f32) / c as f32;
        let ch = (h - gap * (r - 1) as f32) / r as f32;
        let sc = (cw / 210.0).min(ch / 230.0);
        if sc > bs + 1e-6 {
            bs = sc;
            best = c;
        }
    }
    (best, n.div_ceil(best))
}

struct Cv<'a, 'c, 't> {
    c: &'a mut Canvas<'t>,
    s: f32,
    hits: &'a mut Vec<Hit>,
    _p: std::marker::PhantomData<&'c ()>,
}

impl Cv<'_, '_, '_> {
    fn text(&mut self, x: f32, y: f32, lh: f32, t: &str, size: f32, w: f32, c: Rgba) -> f32 {
        self.c.text(x, y, lh * self.s, t, size * self.s, w, c)
    }
    fn measure(&mut self, t: &str, size: f32, w: f32) -> f32 {
        self.c.measure(t, size * self.s, w)
    }
}

fn cursor_colour(x: &Extra, c: &CursorView) -> Rgba {
    x.players.get(&c.player).map_or(hex(0xa7bec5), |p| p.colour)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw(c: &mut Canvas, s: f32, compact: bool, view: &View, x: &Extra, wx: f32, top: f32, ww: f32, bh: f32, hits: &mut Vec<Hit>) {
    let Some(cards) = &view.cards else { return };
    let mut v = Cv { c, s, hits, _p: std::marker::PhantomData };
    let pad = if compact { 10.0 } else { 16.0 } * s;
    let (bx, bw) = (wx + pad, ww - 2.0 * pad);
    let mut y = top + pad;
    // Top: ‹ Overview, the note, a tag per controller.
    let back = cards.back.clone();
    let bwid = v.measure(&back, 13.5, SEMI) + 26.0 * s;
    let bth = (7.0 * 2.0 + 18.2 + 2.0) * s;
    v.c.rrect(bx, y, bwid, bth, 10.0 * s, Some(Fill::Solid(hex(0x3a0a08))), Some((hex(0x687a80), s)));
    v.text(bx + 13.0 * s, y + 8.0 * s, 18.2, &back, 13.5, SEMI, WHITE);
    v.hits.push(Hit { x: bx, y, w: bwid, h: bth, target: "{\"back\":true}".into() });
    let open = cards.cursors.iter().filter(|c| c.state != "done").count();
    let note = if open > 0 { t("Everybody sets up with their own controller") } else { t("All done.") };
    let mut tx = bx + bwid + 10.0 * s;
    tx += v.text(tx, y + (bth - 17.55 * s) / 2.0, 17.55, &note, 13.0, REGULAR, DIM) + 10.0 * s;
    for cur in &cards.cursors {
        let cc = cursor_colour(x, cur);
        let state = match cur.state.as_str() {
            "done" => " ✓",
            "waiting" => " –",
            _ => " …",
        };
        let label = format!("🎮{} {}{state}", cur.number, cur.label);
        let w = v.measure(&label, 13.5, REGULAR) + 26.0 * s;
        if tx + w > bx + bw {
            break;
        }
        v.c.rrect(tx, y, w, bth, 10.0 * s, None, Some((cc, 3.0 * s)));
        v.text(tx + 13.0 * s, y + 8.0 * s, 18.2, &label, 13.5, REGULAR, hex(0xd8d0a0));
        tx += w + 10.0 * s;
    }
    y += bth + 8.0 * s;
    // The grid.
    let gap = if compact { 5.0 } else { 8.0 } * s;
    let gh = top + bh - pad - y;
    let n = cards.cards.len();
    if n == 0 {
        return;
    }
    let (cols, rows) = fit(n, bw, gh, gap);
    let cw = (bw - gap * (cols - 1) as f32) / cols as f32;
    let ch = (gh - gap * (rows - 1) as f32) / rows as f32;
    let tiny = cw < 190.0 * s || ch < 190.0 * s;
    let narrow = cw < 150.0 * s;
    // zoomCards: as large as the fullest card's base rows allow.
    let mut z = 1.8f32;
    for card in &cards.cards {
        let base = card.rows.iter().filter(|r| r.depth == 0 && r.kind() != "header").count() as f32;
        let row_h = if narrow { 40.0 } else { 34.0 };
        let need = head_h(tiny) + 5.0 + base * row_h + (base - 1.0).max(0.0) * 4.0 + 8.0;
        let inner = ch / s - 12.0 - 5.0 - 4.0;
        z = z.min(inner / need);
    }
    let z = ((z * 0.94).min(cw / s / 250.0).max(1.0) * 20.0).floor() / 20.0;
    for (i, card) in cards.cards.iter().enumerate() {
        let (col, row) = (i % cols, i / cols);
        let (cx, cy) = (bx + col as f32 * (cw + gap), y + row as f32 * (ch + gap));
        card_draw(&mut v, card, &cards.cursors, x, cx, cy, cw, ch, z, tiny, narrow);
    }
}

fn head_h(tiny: bool) -> f32 {
    if tiny { 44.0 } else { 58.0 }
}

#[allow(clippy::too_many_arguments)]
fn card_draw(v: &mut Cv, card: &CardView, cursors: &[CursorView], x: &Extra, cx: f32, cy: f32, cw: f32, ch: f32, z: f32, tiny: bool, narrow: bool) {
    let s = v.s;
    let look = x.seats.get(&card.seat).cloned().unwrap_or_default();
    let col = look.colour;
    let a = if card.done { 0.72 } else { 1.0 };
    v.c.rrect(cx, cy, cw, ch, 14.0 * s, Some(Fill::Solid(fade(hex(0x140c0a), a))), Some((fade(LINE, a), s)));
    v.c.rrect_full(cx, cy, cw, 4.0 * s + 14.0 * s, [14.0 * s, 14.0 * s, 0.0, 0.0], Some(Fill::Solid(col)), None, false);
    v.c.rect(cx + s, cy + 4.0 * s, cw - 2.0 * s, 14.0 * s, fade(hex(0x140c0a), a));
    let zs = s * z;
    let here: Vec<&CursorView> = cursors.iter().filter(|c| c.seat == card.seat).collect();
    let pad = if tiny { 4.0 } else { 6.0 } * s;
    let (ix, iw) = (cx + pad + s, cw - 2.0 * pad - 2.0 * s);
    let mut y = cy + 4.0 * s + pad;
    // Header.
    let hh = head_h(tiny) * zs;
    let on_head: Vec<&&CursorView> = here.iter().filter(|c| c.row == 0 && c.state != "done").collect();
    if let Some(c0) = on_head.first() {
        let cc = cursor_colour(x, c0);
        v.c.rrect(ix - s, y - s, iw + 2.0 * s, hh + 2.0 * s, 9.0 * s, Some(Fill::Solid(hex(0x2a0e0c))), Some((cc, 3.0 * s)));
    }
    let fa = if tiny { 30.0 } else { 40.0 } * zs;
    v.c.rrect(ix + 4.0 * zs, y + (hh - fa) / 2.0, fa, fa, 10.0 * zs, Some(Fill::Solid(fade(col, 0x22 as f32 / 255.0))), None);
    art::avatar(v.c, ix + 4.0 * zs + fa * 0.05, y + (hh - fa) / 2.0 + fa * 0.05, fa * 0.9, fa * 0.9, col, look.faction);
    let tx = ix + 4.0 * zs + fa + 8.0 * zs;
    let right = if on_head.is_empty() && !tiny { ix + iw - 32.0 * zs } else { ix + iw - 4.0 * zs };
    let title = card.controller.clone();
    let tsz = if tiny { 13.5 } else { 15.0 };
    let tt = v.c.fit(&title, right - tx, tsz * zs, HEAVY);
    let mut ty = y + 4.0 * zs;
    v.c.text(tx, ty, tsz * 1.35 * zs, &tt, tsz * zs, HEAVY, col);
    ty += tsz * 1.35 * zs;
    if !tiny {
        let stats = card.rows.first().map(|r| r.value.clone()).unwrap_or_default();
        let sub = if stats.is_empty() { format!("{} {}", t("Seat"), look.place) } else { stats };
        let st = v.c.fit(&sub, right - tx, 11.5 * zs, REGULAR);
        v.c.text(tx, ty, 15.5 * zs, &st, 11.5 * zs, REGULAR, DIM);
        ty += 15.5 * zs;
    }
    if !narrow {
        let mut mx = tx;
        ty += 3.0 * zs;
        for c in &here {
            let cc = cursor_colour(x, c);
            let label = format!("🎮{} {}{}", c.number, c.label, if c.state == "done" { " ✓" } else { "" });
            let w = v.c.measure(&label, 11.5 * zs, HEAVY) + 14.0 * zs;
            if mx + w > ix + iw {
                break;
            }
            let h = 17.5 * zs;
            match c.state.as_str() {
                "done" => v.c.rrect(mx, ty, w, h, 7.0 * zs, None, Some((cc, s))),
                "waiting" => v.c.rrect_dashed(mx, ty, w, h, 7.0 * zs, None, (fade(cc, 0.75), s)),
                _ => v.c.rrect(mx, ty, w, h, 7.0 * zs, Some(Fill::Solid(cc)), None),
            }
            let fg = if c.state == "editing" { hex(0x080808) } else { cc };
            v.c.text(mx + 7.0 * zs, ty + 1.0 * zs, 15.5 * zs, &label, 11.5 * zs, HEAVY, fg);
            mx += w + 4.0 * zs;
        }
        if !card.remote.is_empty() {
            let w = v.c.measure(&card.remote, 11.5 * zs, SEMI) + 14.0 * zs;
            v.c.rrect(mx, ty, w, 17.5 * zs, 7.0 * zs, Some(Fill::Solid(hex(0x3a1a10))), None);
            v.c.text(mx + 7.0 * zs, ty + zs, 15.5 * zs, &card.remote, 11.5 * zs, SEMI, hex(0xffff90));
        }
    }
    if !on_head.is_empty() {
        let cc = cursor_colour(x, on_head[0]);
        let l = format!("◀ {} ▶", t("Figure"));
        let w = v.c.measure(&l, 11.0 * zs, HEAVY);
        v.c.text(ix + iw - 4.0 * zs - w, y + (hh - 15.0 * zs) / 2.0, 15.0 * zs, &l, 11.0 * zs, HEAVY, cc);
    } else if !tiny {
        let names = [x.crest_names[0].as_str(), x.crest_names[1].as_str(), x.crest_names[2].as_str()];
        art::crest(v.c, ix + iw - 28.0 * zs, y + (hh - 32.0 * zs) / 2.0, 26.0 * zs, 32.0 * zs, col, look.faction, names);
    }
    v.hits.push(Hit { x: ix, y, w: iw, h: hh, target: format!("{{\"card\":{},\"row\":0}}", card.seat) });
    y += hh + 5.0 * s;
    // Rows (scroll inside the card so every cursor shows).
    let area_top = y;
    let area_h = cy + ch - pad - y;
    let rows: Vec<(usize, &CardRowView)> = card.rows.iter().enumerate().skip(1).collect();
    let row_h = |r: &CardRowView| -> f32 {
        let base = match r.kind() {
            "add_seat" | "remove_seat" => 30.0,
            _ if narrow => 40.0,
            _ => 34.0,
        };
        base * zs
    };
    let list_h = |l: &super::view::ListView| -> f32 { (12.0 + 3.0 + 17.5 + l.items.len() as f32 * (27.0 + 3.0) + 16.0) * zs };
    let mut heights = Vec::new();
    for (j, r) in &rows {
        let mut h = row_h(r);
        for c in here.iter().filter(|c| c.row == *j) {
            if let Some(l) = &c.list {
                h += 4.0 * zs + list_h(l);
            }
        }
        heights.push(h);
    }
    let total: f32 = heights.iter().sum::<f32>() + 4.0 * zs * (heights.len().max(1) - 1) as f32 + 8.0 * zs;
    let mut scroll = 0.0;
    if total > area_h {
        // Keep the first live cursor's row (and its list) inside.
        if let Some(c) = here.iter().find(|c| c.state != "done" && c.row > 0) {
            let mut top_of = 4.0 * zs;
            for (k, (j, _)) in rows.iter().enumerate() {
                if *j == c.row {
                    let bottom = top_of + heights[k];
                    if bottom > area_h {
                        scroll = (bottom - area_h + 4.0 * zs).min(total - area_h);
                    }
                    break;
                }
                top_of += heights[k] + 4.0 * zs;
            }
        }
    }
    v.c.clip(cx, area_top, cw, area_h.max(0.0));
    let mut ry = area_top + 4.0 * zs - scroll;
    for (k, (j, r)) in rows.iter().enumerate() {
        let on: Vec<&&CursorView> = here.iter().filter(|c| c.row == *j && c.state != "done").collect();
        let indent = if r.depth > 0 { 10.0 * zs } else { 0.0 };
        let (rx, rw) = (ix + 4.0 * zs + indent, iw - 8.0 * zs - indent);
        let rh = row_h(r);
        let cc = on.first().map(|c| cursor_colour(x, c));
        let idle = !on.is_empty() && on.iter().all(|c| c.state == "waiting");
        let kind = r.kind();
        let sub = kind == "sub";
        let bg = if cc.is_some() { hex(0x2a0e0c) } else if sub { hex(0x120a08) } else { hex(0x1e0e0c) };
        v.c.rrect(rx, ry, rw, rh, 9.0 * zs, Some(Fill::Solid(fade(bg, a))), Some((if sub && r.open == Some(true) { hex(0xa7bec5) } else { LINE }, s)));
        if sub {
            v.c.rrect_full(rx, ry, 3.0 * zs, rh, [9.0 * zs, 0.0, 0.0, 9.0 * zs], Some(Fill::Solid(ACC2)), None, false);
        } else if r.depth > 0 {
            v.c.rrect_full(rx, ry, 3.0 * zs, rh, [9.0 * zs, 0.0, 0.0, 9.0 * zs], Some(Fill::Solid(hex(0x687a80))), None, false);
        }
        if let Some(cc) = cc {
            if idle {
                v.c.rrect_dashed(rx - 2.0 * s, ry - 2.0 * s, rw + 4.0 * s, rh + 4.0 * s, 10.0 * zs, None, (cc, 3.0 * s));
            } else {
                v.c.rrect(rx - 2.5 * s, ry - 2.5 * s, rw + 5.0 * s, rh + 5.0 * s, 10.0 * zs, None, Some((cc, 3.0 * s)));
            }
        }
        let fs = 12.5 * zs;
        let lh = 15.0 * zs;
        let ty = ry + (rh - lh) / 2.0;
        match kind {
            "add_seat" | "remove_seat" => {
                let colr = if kind == "remove_seat" { hex(0xffb4b4) } else { TXT };
                let lw = v.c.measure(&r.label, fs, SEMI);
                v.c.text(rx + (rw - lw) / 2.0, ty, lh, &r.label, fs, SEMI, colr);
            }
            "sub" => {
                let mut lx = rx + 8.0 * zs;
                lx += v.c.text(lx, ty, lh, "☰", fs, SEMI, ACC2) + 5.0 * zs;
                let lab = v.c.fit(&r.label, rw * 0.55, fs, SEMI);
                lx += v.c.text(lx, ty, lh, &lab, fs, SEMI, TXT) + 4.0 * zs;
                v.c.text(lx, ty, lh, if r.open == Some(true) { "▾" } else { "›" }, fs, BOLD, ACC2);
                let sum = v.c.fit(&r.value, rw * 0.4, 11.5 * zs, REGULAR);
                let sw = v.c.measure(&sum, 11.5 * zs, REGULAR);
                v.c.text(rx + rw - 8.0 * zs - sw, ty, lh, &sum, 11.5 * zs, REGULAR, DIM);
            }
            _ => {
                let label_y = if narrow { ry + 3.0 * zs } else { ty };
                let lab_size = if narrow { 10.5 * zs } else { fs };
                let lab_col = if narrow { DIM } else { TXT };
                let lab = v.c.fit(&r.label, if narrow { rw - 12.0 * zs } else { rw * 0.45 }, lab_size, SEMI);
                let lw = v.c.text(rx + 7.0 * zs, label_y, lh, &lab, lab_size, SEMI, lab_col);
                if r.own && !tiny {
                    v.c.text(rx + 7.0 * zs + lw + 4.0 * zs, label_y, lh, &t("own value"), 10.5 * zs, BOLD, ACC2);
                }
                // ‹ value ›
                let arrows = !tiny;
                let aw = 24.0 * zs;
                let vy = if narrow { ry + rh - 4.0 * zs - lh } else { ty };
                let swatch = matches!(&r.row, serde_json::Value::Object(m) if m.get("option").and_then(|o| o.as_str()) == Some("colour"));
                let val = v.c.fit(&r.value, (rw * 0.5).min(120.0 * zs), fs, REGULAR);
                let vw = v.c.measure(&val, fs, REGULAR) + if swatch { 18.0 * zs } else { 0.0 };
                let mut x1 = rx + rw - 6.0 * zs;
                if arrows {
                    let ay = ry + (rh - aw) / 2.0;
                    for (sym, dx) in [("›", x1 - aw), ("‹", x1 - aw - 3.0 * zs - vw - 3.0 * zs - aw)] {
                        v.c.rrect(dx, ay, aw, aw, 7.0 * zs, Some(Fill::Solid(hex(0x3a0a08))), Some((hex(0x687a80), s)));
                        let w = v.c.measure(sym, 14.0 * zs, REGULAR);
                        v.c.text(dx + (aw - w) / 2.0, ay + (aw - 19.0 * zs) / 2.0, 19.0 * zs, sym, 14.0 * zs, REGULAR, TXT);
                    }
                    x1 -= aw + 3.0 * zs;
                }
                let mut vx = x1 - vw;
                if swatch {
                    v.c.circle(vx + 7.0 * zs, vy + lh / 2.0, 7.0 * zs, Some(Fill::Solid(col)), None);
                    vx += 18.0 * zs;
                }
                v.c.text(vx, vy, lh, &val, fs, REGULAR, WHITE);
            }
        }
        v.hits.push(Hit { x: rx, y: ry, w: rw, h: rh, target: format!("{{\"card\":{},\"row\":{j}}}", card.seat) });
        ry += rh;
        // The inline value lists under this row.
        for c in here.iter().filter(|c| c.row == *j) {
            if let Some(l) = &c.list {
                ry += 4.0 * zs;
                let lh2 = list_h(l);
                let ccol = cursor_colour(x, c);
                v.c.rrect(rx, ry, rw, lh2, 10.0 * zs, Some(Fill::Solid(hex(0x0d0f0b))), Some((ccol, 3.0 * s)));
                let mut ly = ry + 6.0 * zs;
                v.c.text(rx + 9.0 * zs, ly, 17.5 * zs, &l.title, 13.0 * zs, HEAVY, TXT);
                ly += 17.5 * zs + 2.0 * zs;
                for (k2, (label, taken, current)) in l.items.iter().enumerate() {
                    let sel = k2 == l.selected;
                    let ia = if *taken { 0.4 } else { 1.0 };
                    v.c.rrect(rx + 6.0 * zs, ly, rw - 12.0 * zs, 27.0 * zs, 7.0 * zs, Some(Fill::Solid(fade(if sel { ccol } else { hex(0x1e0e0c) }, ia))), None);
                    let mut text = label.clone();
                    if *current {
                        text.push_str(" ✓");
                    }
                    let fg = if sel { hex(0x080808) } else { TXT };
                    let tw = v.c.text(rx + 14.0 * zs, ly + 6.0 * zs, 15.0 * zs, &text, fs, if sel { HEAVY } else { REGULAR }, fade(fg, ia));
                    if *taken {
                        v.c.text(rx + 14.0 * zs + tw + 6.0 * zs, ly + 6.0 * zs, 15.0 * zs, &t("taken"), 11.5 * zs, REGULAR, DIM);
                    }
                    v.hits.push(Hit { x: rx, y: ly, w: rw, h: 27.0 * zs, target: format!("{{\"card\":{},\"row\":{j},\"item\":{k2}}}", card.seat) });
                    ly += 30.0 * zs;
                }
                v.c.text(rx + 9.0 * zs, ly, 15.0 * zs, &t("A takes it · B cancels"), 11.0 * zs, REGULAR, DIM);
                ry += lh2;
            }
        }
        ry += 4.0 * zs;
        let _ = k;
    }
    v.c.unclip();
    let _ = (hexa(0, 0), BOLD);
}
