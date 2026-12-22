//! *(VERA, Warpzone fork)* "Who plays?" as one big controller
//! (docs/warp-menu.md §4, 2026-11-18), drawn as the prototype's `wpRender`:
//! the strip of inputs on top, the controller drawing with every account
//! beside its button (`wpPadHtml`), or the never-scrolling list with a
//! cursor per input and the shared keyboard (`wpListHtml`, `wpFit`).

use super::canvas::{BOLD, Canvas, Fill, HEAVY, REGULAR, Rgba, SEMI, fade, hex, hexa};
use super::draw::{ACC2, DIM, Hit, WHITE};
use super::who_plays::{InputState, ListItem, Pick, TypeMode, WhoPlays, WpButton, WpKey, WpView, fit_list, spread_labels};
use crate::app::warpzone::text::{t, tf};

/// The prototype's controller colours (`PADCOL`).
pub(crate) const PADCOL: [u32; 8] = [0x38d6c4, 0xff8a3d, 0xb48cff, 0xffd54f, 0x6fb6ff, 0xff6fae, 0x7bd389, 0xe0e0e0];

/// What the drawing needs besides the model.
pub(crate) struct WhoLook<'a> {
    /// Why it is open ("Spielstart", "Neuer Controller: Controller 3").
    pub why: &'a str,
    /// An account's colour by id.
    pub colour: &'a dyn Fn(&str) -> Rgba,
    /// The input that mouse and keyboard act as.
    pub active: &'a str,
    /// A message on top (the prototype's toast).
    pub toast: Option<&'a str>,
}

fn col(w: &WhoPlays, input: &str) -> Rgba {
    hex(PADCOL[w.colour(input) % PADCOL.len()])
}

fn tag(w: &WhoPlays, input: &str) -> String {
    w.inputs().iter().find(|i| i.key == input).map(|i| i.tag.clone()).unwrap_or_default()
}

fn pick_name(w: &WhoPlays, p: &Pick) -> String {
    match p {
        Pick::Account(id) => w.accounts().iter().find(|a| &a.id == id).map(|a| a.name.clone()).unwrap_or_default(),
        Pick::Guest(Some(n)) => n.clone(),
        Pick::Guest(None) => t("Guest"),
    }
}

/// A button's face colour (A green, B red, X blue, Y yellow, the rest blue-grey).
fn face(w: &WhoPlays, b: WpButton) -> Rgba {
    w.face_colour(b).map_or(hex(0xa7bec5), hex)
}

/// The label drawn on a button (the sticks' arrows without L/R).
fn on_button(w: &WhoPlays, b: WpButton) -> String {
    let g = w.glyph(b);
    match b {
        WpButton::LUp | WpButton::LRight | WpButton::LDown | WpButton::LLeft | WpButton::RUp | WpButton::RRight | WpButton::RDown | WpButton::RLeft => {
            g.chars().skip(1).collect()
        }
        _ => g.to_owned(),
    }
}

/// Draws it over the whole canvas; returns the click targets
/// (`{"wp":"a"}` for a button, `{"wp_item":3}` for a list entry, `{"wp_key":[r,c]}`).
pub(crate) fn draw(c: &mut Canvas, w: &mut WhoPlays, look: &WhoLook) -> Vec<Hit> {
    let (cw, ch) = (c.width(), c.height());
    let s = (cw / 1280.0).min(ch / 720.0).max(0.5);
    let small = ch / s <= 440.0;
    let mut hits = Vec::new();
    c.rect(0.0, 0.0, cw, ch, hex(0x050505));
    if !c.game_page(0.0, 0.0, cw, ch) {
        let far = ((cw / 2.0).powi(2) + (ch * 0.55).powi(2)).sqrt();
        c.rrect(0.0, 0.0, cw, ch, 0.0, Some(Fill::Radial(cw / 2.0, ch * 0.45, far * cw / (cw + ch) * 1.4, far * ch / (cw + ch) * 1.4, hex(0x240c0a), hex(0x050505), 0.78)), None);
    }
    // Top: title and the strip.
    let (px, py) = (12.0 * s, if small { 4.0 } else { 8.0 } * s);
    let tsize = if small { 17.0 } else { 22.0 };
    let title = t("Who plays?");
    let tw = c.text(px, py, tsize * 1.35 * s, &title, tsize * s, BOLD, super::draw::TXT);
    c.text(px + tw + 10.0 * s, py + 5.0 * s, tsize * 1.35 * s, look.why, 13.0 * s, REGULAR, DIM);
    let mut chips: Vec<(String, Rgba, bool)> = Vec::new();
    for i in w.inputs() {
        let state = match w.state(&i.key) {
            InputState::Typing(TypeMode::LinkCode) => t("typing link code …"),
            InputState::Typing(TypeMode::NewAccount) => t("typing a name …"),
            InputState::Chosen { pick, pressed: true } => format!("✓ {}", pick_name(w, &pick)),
            InputState::Chosen { pick, pressed: false } => tf("{name} · before", &[("name", &pick_name(w, &pick))]),
            InputState::NotPlaying => t("not playing"),
            InputState::Choosing => t("choosing …"),
        };
        chips.push((format!("{}\u{1}{}", i.tag, state), col(w, &i.key), i.key == look.active));
    }
    // Right-aligned, wrapping leftwards.
    let chip_h = (13.0 * 1.35 + 6.0 + 4.0) * s;
    let mut x = cw - 12.0 * s;
    let mut y = py + 2.0 * s;
    let mut widths = Vec::new();
    for (label, _, _) in &chips {
        let (a, b) = label.split_once('\u{1}').unwrap_or((label, ""));
        widths.push(c.measure(a, 13.0 * s, BOLD) + c.measure(&format!(" {b}"), 13.0 * s, REGULAR) + 24.0 * s);
    }
    let left_limit = px + tw + 10.0 * s + c.measure(look.why, 13.0 * s, REGULAR) + 14.0 * s;
    let total: f32 = widths.iter().sum::<f32>() + 6.0 * s * widths.len().saturating_sub(1) as f32;
    let mut header_bottom = py + tsize * 1.35 * s;
    if x - total >= left_limit {
        x -= total;
        for ((label, cc, active), w2) in chips.iter().zip(&widths) {
            chip(c, s, x, y, *w2, chip_h, label, *cc, *active);
            x += w2 + 6.0 * s;
        }
    } else {
        // Its own line(s) under the title, from the right.
        y = header_bottom + 4.0 * s;
        let mut line: Vec<usize> = Vec::new();
        let mut lw = 0.0;
        let flush = |c: &mut Canvas, line: &mut Vec<usize>, lw: f32, y: f32| {
            let mut x = cw - 12.0 * s - lw;
            for &k in line.iter() {
                let (label, cc, active) = &chips[k];
                chip(c, s, x, y, widths[k], chip_h, label, *cc, *active);
                x += widths[k] + 6.0 * s;
            }
            line.clear();
        };
        for k in 0..chips.len() {
            let add = widths[k] + if line.is_empty() { 0.0 } else { 6.0 * s };
            if lw + add > cw - 24.0 * s && !line.is_empty() {
                flush(c, &mut line, lw, y);
                y += chip_h + 6.0 * s;
                lw = 0.0;
            }
            lw += if line.is_empty() { widths[k] } else { widths[k] + 6.0 * s };
            line.push(k);
        }
        flush(c, &mut line, lw, y);
        header_bottom = y + chip_h;
    }
    let top = header_bottom.max(py + chip_h) + 4.0 * s;
    // Bottom: the hint line, the countdown.
    let foot_fs = if small { 11.5 } else { 13.0 };
    let foot_h = (foot_fs * 1.35 + if small { 6.0 } else { 13.0 }) * s;
    let typing = !w.typing().is_empty();
    let count_h = if w.countdown().is_some() || (w.view() == WpView::Pad && typing) { 26.0 * s } else { 0.0 };
    let bottom = ch - foot_h - count_h;
    match w.view() {
        WpView::Pad => pad(c, w, look, s, 10.0 * s, top, cw - 20.0 * s, bottom - top - 4.0 * s, &mut hits),
        WpView::List => list(c, w, look, s, small, 12.0 * s, top + 6.0 * s, cw - 24.0 * s, bottom - top - 12.0 * s, &mut hits),
    }
    if let Some(ms) = w.countdown() {
        let secs = ms.div_ceil(1000);
        let line = tf("Everybody chose · starting in {n} …", &[("n", &secs)]);
        let lw = c.measure(&line, 15.0 * s, REGULAR);
        let gw = 30.0 * s;
        let sw = c.measure(&t("now"), 15.0 * s, REGULAR);
        let mut x = (cw - lw - gw - sw - 8.0 * s) / 2.0;
        x += c.text(x, bottom, 22.0 * s, &line, 15.0 * s, REGULAR, ACC2) + 6.0 * s;
        glyph(c, s, x, bottom + 11.0 * s, "☰", false, 22.0);
        c.text(x + 28.0 * s, bottom, 22.0 * s, &t("now"), 15.0 * s, REGULAR, ACC2);
    } else if w.view() == WpView::Pad && typing {
        let who: Vec<String> = w.typing().iter().map(|(k, _)| tag(w, k)).collect();
        let line = tf("{who} goes on typing in the list ·", &[("who", &who.join(", "))]);
        let lw = c.measure(&line, 15.0 * s, REGULAR);
        let x = (cw - lw - 30.0 * s) / 2.0;
        c.text(x, bottom, 22.0 * s, &line, 15.0 * s, REGULAR, ACC2);
        glyph(c, s, x + lw + 6.0 * s, bottom + 11.0 * s, "⧉", false, 22.0);
    }
    // The hint line.
    let hints: Vec<(Option<&str>, String)> = match w.view() {
        WpView::Pad => vec![
            (None, t("Everybody presses the button of their name")),
            (Some("⧉"), if small { t("List") } else { t("List: all accounts, new account, guest, link code") }),
            (Some("☰"), if small { t("Go") } else { t("Go · without a choice not playing") }),
        ],
        WpView::List if typing => vec![
            (Some("✚"), t("Key")),
            (Some("A"), t("type")),
            (Some("X"), t("delete")),
            (Some("Y"), t("Space")),
            (Some("B"), t("cancel")),
            (Some("☰"), t("done")),
            (Some("⧉"), t("Controller")),
        ],
        WpView::List => vec![
            (Some("✚"), t("/ stick move")),
            (Some("A"), t("choose")),
            (Some("⧉"), t("back to the controller")),
            (Some("☰"), t("Go")),
        ],
    };
    let fs = foot_fs * s;
    let widths: Vec<f32> = hints.iter().map(|(g, l)| c.measure(l, fs, REGULAR) + if g.is_some() { 27.0 * s } else { 0.0 }).collect();
    let total: f32 = widths.iter().sum::<f32>() + 16.0 * s * (widths.len().max(1) - 1) as f32;
    let mut x = (cw - total) / 2.0;
    let fy = ch - foot_h + if small { 2.0 } else { 5.0 } * s;
    for ((g, l), wd) in hints.iter().zip(&widths) {
        let mut hx = x;
        if let Some(g) = g {
            glyph(c, s, hx, fy + fs * 1.35 / 2.0, g, false, 22.0);
            hx += 27.0 * s;
        }
        c.text(hx, fy, fs * 1.35, l, fs, REGULAR, DIM);
        x += wd + 16.0 * s;
    }
    if let Some(text) = look.toast {
        let tw = c.measure(text, 15.0 * s, REGULAR).min(cw * 0.9 - 34.0 * s);
        let (w2, h2) = (tw + 34.0 * s, 42.0 * s);
        let x = (cw - w2) / 2.0;
        c.rrect(x, 14.0 * s, w2, h2, 12.0 * s, Some(Fill::Solid(hexa(0, 0xdd))), Some((hex(0x444444), s)));
        let t2 = c.fit(text, tw, 15.0 * s, REGULAR);
        c.text(x + 17.0 * s, 25.0 * s, 20.25 * s, &t2, 15.0 * s, REGULAR, hex(0xffff00));
    }
    hits
}

#[allow(clippy::too_many_arguments)]
fn chip(c: &mut Canvas, s: f32, x: f32, y: f32, w: f32, h: f32, label: &str, cc: Rgba, active: bool) {
    let bg = if active { mix(cc, hex(0x0a0a0a), 0.28) } else { hex(0x0a0a0a) };
    if active {
        c.rrect(x - 2.0 * s, y - 2.0 * s, w + 4.0 * s, h + 4.0 * s, h, None, Some((hexa(0xffffff, 0x55), 2.0 * s)));
    }
    c.rrect(x, y, w, h, h / 2.0, Some(Fill::Solid(bg)), Some((cc, 2.0 * s)));
    let (a, b) = label.split_once('\u{1}').unwrap_or((label, ""));
    let tx = x + 12.0 * s;
    let aw = c.text(tx, y + 2.0 * s, h - 4.0 * s, a, 13.0 * s, BOLD, cc);
    c.text(tx + aw, y + 2.0 * s, h - 4.0 * s, &format!(" {b}"), 13.0 * s, REGULAR, hex(0xffff60));
}

fn mix(a: Rgba, b: Rgba, f: f32) -> Rgba {
    let m = |x: u8, y: u8| (x as f32 * f + y as f32 * (1.0 - f)).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2]), 255]
}

/// A small glyph pill (`.gl`) centred on `cy`.
fn glyph(c: &mut Canvas, s: f32, x: f32, cy: f32, label: &str, round: bool, h: f32) -> f32 {
    let (bg, r) = match label {
        "A" => (hex(0x2f7a3a), true),
        "B" => (hex(0x8a2c35), true),
        "X" => (hex(0x2a4f8f), true),
        "Y" => (hex(0x8a7420), true),
        _ => (hex(0x3a3a3a), round),
    };
    let tw = if label == "⧉" { 12.0 * s } else { c.measure(label, 12.0 * s, HEAVY) };
    let w = (tw + 10.0 * s).max(h * s);
    let hh = h * s;
    c.rrect(x, cy - hh / 2.0, w, hh, if r { hh / 2.0 } else { 7.0 * s }, Some(Fill::Solid(bg)), Some((hexa(0xffffff, 0x44), s)));
    if label == "⧉" {
        super::art::icon_view(c, x + (w - 12.0 * s) / 2.0, cy - 6.0 * s, 12.0 * s, super::draw::GLYPH);
    } else {
        c.text(x + (w - tw) / 2.0, cy - hh / 2.0, hh, label, 12.0 * s, HEAVY, super::draw::GLYPH);
    }
    w
}

/// The controller drawing in the prototype's 1200 × 620 view box (y from 80).
#[allow(clippy::too_many_arguments)]
fn pad(c: &mut Canvas, w: &WhoPlays, look: &WhoLook, _s: f32, bx: f32, by: f32, bw: f32, bh: f32, hits: &mut Vec<Hit>) {
    let (vw, vh) = (1200.0, 620.0);
    let width = bw.min(bh * vw / vh);
    let k = width / vw;
    let ox = bx + (bw - width) / 2.0;
    let oy = by + (bh - vh * k) / 2.0;
    let p = |x: f32, y: f32| (ox + x * k, oy + (y - 80.0) * k);
    let chosen_by = |b: WpButton| -> Vec<String> {
        w.account_on(b).map(|a| w.chosen_by(&a.id).into_iter().map(str::to_owned).collect()).unwrap_or_default()
    };
    let bound = |b: WpButton| w.account_on(b).is_some();
    let fill = |b: WpButton| if bound(b) { face(w, b) } else { hex(0x180c0a) };
    let stroke = |b: WpButton| if bound(b) { hex(0xffff60) } else { hex(0x505050) };
    let gcol = |b: WpButton| if bound(b) { WHITE } else { hex(0x7a8a90) };
    let label = |c: &mut Canvas, b: WpButton, x: f32, y: f32, fs: f32| {
        let t = on_button(w, b);
        let (cx, cy) = p(x, y);
        let tw = c.measure(&t, fs * k, HEAVY);
        c.text(cx - tw / 2.0, cy - fs * k * 0.7, fs * k * 1.4, &t, fs * k, HEAVY, gcol(b));
    };
    let mut name_hits: Vec<Hit> = Vec::new();
    let mut hit = |b: WpButton, x: f32, y: f32, w2: f32, h2: f32| {
        let (hx, hy) = p(x, y);
        hits.push(Hit { x: hx, y: hy, w: w2 * k, h: h2 * k, target: format!("{{\"wp\":{}}}", serde_json::to_string(&b).unwrap_or_default()) });
    };
    // Shoulders and triggers (under the body).
    for b in [WpButton::Lt, WpButton::Rt] {
        let (x, y) = w.position(b);
        let (rx, ry) = p(x - 36.0, y - 18.0);
        c.rrect(rx, ry, 72.0 * k, 36.0 * k, 13.0 * k, Some(Fill::Solid(fill(b))), Some((stroke(b), 2.0 * k)));
        label(c, b, x, y, 17.0);
        hit(b, x - 36.0, y - 18.0, 72.0, 36.0);
    }
    for b in [WpButton::Lb, WpButton::Rb] {
        let (x, y) = w.position(b);
        let (rx, ry) = p(x - 52.0, y - 13.0);
        c.rrect(rx, ry, 104.0 * k, 26.0 * k, 13.0 * k, Some(Fill::Solid(fill(b))), Some((stroke(b), 2.0 * k)));
        label(c, b, x, y, 16.0);
        hit(b, x - 52.0, y - 13.0, 104.0, 26.0);
    }
    // The body.
    {
        let mut pb = tiny_skia::PathBuilder::new();
        let pts: &[(char, &[f32])] = &[
            ('M', &[430.0, 168.0]),
            ('Q', &[600.0, 148.0, 770.0, 168.0]),
            ('Q', &[852.0, 178.0, 884.0, 262.0]),
            ('Q', &[924.0, 404.0, 902.0, 560.0]),
            ('Q', &[890.0, 622.0, 830.0, 616.0]),
            ('Q', &[780.0, 610.0, 742.0, 522.0]),
            ('Q', &[722.0, 482.0, 682.0, 482.0]),
            ('L', &[518.0, 482.0]),
            ('Q', &[478.0, 482.0, 458.0, 522.0]),
            ('Q', &[420.0, 610.0, 370.0, 616.0]),
            ('Q', &[310.0, 622.0, 298.0, 560.0]),
            ('Q', &[276.0, 404.0, 316.0, 262.0]),
            ('Q', &[348.0, 178.0, 430.0, 168.0]),
        ];
        for (cmd, a) in pts {
            match cmd {
                'M' => {
                    let (x, y) = p(a[0], a[1]);
                    pb.move_to(x, y)
                }
                'L' => {
                    let (x, y) = p(a[0], a[1]);
                    pb.line_to(x, y)
                }
                _ => {
                    let (x1, y1) = p(a[0], a[1]);
                    let (x, y) = p(a[2], a[3]);
                    pb.quad_to(x1, y1, x, y)
                }
            }
        }
        pb.close();
        c.path(pb, Some(Fill::Solid(hex(0x2a0e0c))), Some((hex(0xa7bec5), 4.0 * k)));
    }
    // The names beside their buttons, with a line to each.
    for left in [true, false] {
        let mut bs: Vec<WpButton> = w.account_buttons().into_iter().filter(|b| w.left_side(*b) == left && bound(*b)).collect();
        bs.sort_by(|a, b| {
            let (ax, ay) = w.position(*a);
            let (bx2, by2) = w.position(*b);
            ay.total_cmp(&by2).then(if left { ax.total_cmp(&bx2) } else { bx2.total_cmp(&ax) })
        });
        let ys = spread_labels(&bs.iter().map(|b| w.position(*b).1).collect::<Vec<_>>(), 46.0, 104.0, 676.0);
        let lx = if left { 300.0 } else { 900.0 };
        for (i, b) in bs.iter().enumerate() {
            let Some(acc) = w.account_on(*b) else { continue };
            let (bx2, by2) = w.position(*b);
            let y = ys[i];
            let sb = chosen_by(*b);
            let lc = sb.first().map_or(hex(0x7a8a90), |i| col(w, i));
            let pts = [p(lx, y), p(if left { lx + 24.0 } else { lx - 24.0 }, y), p(bx2, by2)];
            c.line(&pts, lc, if sb.is_empty() { 2.0 } else { 4.0 } * k);
            // name label: chips, name, glyph (left side right-aligned at lx).
            let f = 25.8 * k;
            let gap = 0.35 * f;
            let name = c.fit(&acc.name, 300.0 * k, f, BOLD);
            let nw = c.measure(&name, f, BOLD);
            let gs = 0.8 * f;
            let gw = (c.measure(w.glyph(*b), gs, HEAVY) + 0.5 * gs).max(1.55 * gs);
            let chip_list: Vec<(String, Rgba, bool)> = w.chosen_by(&acc.id).iter().map(|i| (tag(w, i), col(w, i), w.pressed(i))).collect();
            let cs = 0.72 * f;
            let cwid: Vec<f32> = chip_list.iter().map(|(t2, _, _)| c.measure(t2, cs, HEAVY) + 0.8 * cs + 4.0 * k).collect();
            let chips_w: f32 = cwid.iter().map(|x| x + gap).sum();
            let total = chips_w + nw + gap + gw;
            let (cx, cy) = p(lx, y);
            let mut x = if left { cx - total } else { cx };
            let draw_chips = |c: &mut Canvas, x: &mut f32| {
                for ((t2, cc, pressed), wd) in chip_list.iter().zip(&cwid) {
                    let h = cs * 1.45;
                    if *pressed {
                        c.rrect(*x, cy - h / 2.0, *wd, h, h / 2.0, Some(Fill::Solid(*cc)), None);
                    } else {
                        c.rrect_dashed(*x, cy - h / 2.0, *wd, h, h / 2.0, None, (*cc, 2.0 * k));
                    }
                    let fg = if *pressed { hex(0x1a0a00) } else { *cc };
                    c.text(*x + 0.4 * cs + 2.0 * k, cy - h / 2.0, h, t2, cs, HEAVY, fg);
                    *x += wd + gap;
                }
            };
            let draw_glyph = |c: &mut Canvas, x: f32| {
                let gh = 1.55 * gs;
                let r = if w.face_colour(*b).is_some() || matches!(b, WpButton::L3 | WpButton::R3) || !matches!(b, WpButton::DUp | WpButton::DRight | WpButton::DDown | WpButton::DLeft) { gh / 2.0 } else { 0.3 * gs };
                let r = if matches!(b, WpButton::DUp | WpButton::DRight | WpButton::DDown | WpButton::DLeft) { 0.3 * gs } else { r };
                c.rrect(x, cy - gh / 2.0, gw, gh, r, Some(Fill::Solid(face(w, *b))), None);
                let tw = c.measure(w.glyph(*b), gs, HEAVY);
                c.text(x + (gw - tw) / 2.0, cy - gh / 2.0, gh, w.glyph(*b), gs, HEAVY, super::draw::GLYPH);
            };
            let acol = (look.colour)(&acc.id);
            let draw_name = |c: &mut Canvas, x: f32| {
                c.text(x, cy - f * 0.7, f * 1.4, &name, f, BOLD, hex(0xffff00));
                c.rect(x, cy + f * 0.62, nw, 0.12 * f, acol);
            };
            let hx = x;
            if left {
                draw_chips(c, &mut x);
                draw_name(c, x);
                x += nw + gap;
                draw_glyph(c, x);
            } else {
                draw_glyph(c, x);
                x += gw + gap;
                draw_name(c, x);
                x += nw + gap;
                draw_chips(c, &mut x);
            }
            name_hits.push(Hit { x: hx, y: cy - f * 0.8, w: total, h: f * 1.6, target: format!("{{\"wp\":{}}}", serde_json::to_string(b).unwrap_or_default()) });
        }
    }
    // D-pad.
    let (dx, dy) = p(421.0, 269.0);
    c.rect(dx, dy, 38.0 * k, 38.0 * k, hex(0x100c0a));
    for (b, x, y) in [(WpButton::DUp, 421.0, 232.0), (WpButton::DDown, 421.0, 307.0), (WpButton::DLeft, 384.0, 269.0), (WpButton::DRight, 459.0, 269.0)] {
        let (rx, ry) = p(x, y);
        c.rrect(rx, ry, 38.0 * k, 38.0 * k, 7.0 * k, Some(Fill::Solid(fill(b))), Some((stroke(b), 2.0 * k)));
        label(c, b, x + 19.0, y + 19.0, 18.0);
        hit(b, x, y, 38.0, 38.0);
    }
    // Face buttons.
    for b in [WpButton::Y, WpButton::B, WpButton::A, WpButton::X] {
        let (x, y) = w.position(b);
        let (cx, cy) = p(x, y);
        c.circle(cx, cy, 19.0 * k, Some(Fill::Solid(fill(b))), Some((stroke(b), 2.0 * k)));
        label(c, b, x, y, 19.0);
        hit(b, x - 19.0, y - 19.0, 38.0, 38.0);
    }
    // Sticks: a well, four directions, the click.
    for (left, sx) in [(true, 530.0), (false, 670.0)] {
        let (cx, cy) = p(sx, 400.0);
        c.circle(cx, cy, 54.0 * k, Some(Fill::Solid(hex(0x100c0a))), Some((hex(0x687a80), 2.0 * k)));
        let dirs = if left {
            [WpButton::LUp, WpButton::LRight, WpButton::LDown, WpButton::LLeft]
        } else {
            [WpButton::RUp, WpButton::RRight, WpButton::RDown, WpButton::RLeft]
        };
        for b in dirs {
            let (x, y) = w.position(b);
            let (bx2, by2) = p(x, y);
            c.circle(bx2, by2, 15.0 * k, Some(Fill::Solid(fill(b))), Some((stroke(b), 2.0 * k)));
            label(c, b, x, y, 14.0);
            hit(b, x - 15.0, y - 15.0, 30.0, 30.0);
        }
        let b = if left { WpButton::L3 } else { WpButton::R3 };
        c.circle(cx, cy, 17.0 * k, Some(Fill::Solid(fill(b))), Some((stroke(b), 2.0 * k)));
        label(c, b, sx, 400.0, 13.0);
        hit(b, sx - 17.0, 383.0, 34.0, 34.0);
    }
    // ⧉ List and ☰ Go.
    for (b, x, bg, st, fg, word, wc) in [
        (WpButton::View, 545.0, hex(0x4a4a4a), hex(0xffff80), WHITE, t("List"), hex(0xffff80)),
        (WpButton::Start, 615.0, ACC2, WHITE, hex(0x200800), t("Go"), ACC2),
    ] {
        let (rx, ry) = p(x, 252.0);
        c.rrect(rx, ry, 40.0 * k, 22.0 * k, 11.0 * k, Some(Fill::Solid(bg)), Some((st, 2.0 * k)));
        if b == WpButton::View {
            super::art::icon_view(c, rx + 13.0 * k, ry + 4.0 * k, 14.0 * k, fg);
        } else {
            let tw = c.measure("☰", 14.0 * k, REGULAR);
            c.text(rx + 20.0 * k - tw / 2.0, ry + 1.0 * k, 20.0 * k, "☰", 14.0 * k, REGULAR, fg);
        }
        let ww = c.measure(&word, 17.0 * k, BOLD);
        let (wx, wy) = p(x + 20.0, 296.0);
        c.text(wx - ww / 2.0, wy - 12.0 * k, 24.0 * k, &word, 17.0 * k, BOLD, wc);
        hit(b, x, 252.0, 40.0, 56.0);
    }
    drop(hit);
    hits.extend(name_hits);
    // Rings: who chose the account on a button.
    for b in w.account_buttons() {
        let (x, y) = w.position(b);
        let base = match b {
            WpButton::A | WpButton::B | WpButton::X | WpButton::Y => 25.0,
            WpButton::DUp | WpButton::DRight | WpButton::DDown | WpButton::DLeft => 27.0,
            WpButton::L3 | WpButton::R3 => 23.0,
            _ => 19.0,
        };
        for (kk, i) in chosen_by(b).iter().enumerate() {
            let (cx, cy) = p(x, y);
            c.circle(cx, cy, (base + kk as f32 * 6.0 + 2.0) * k, None, Some((col(w, i), 4.0 * k)));
        }
    }
}

/// The list: every account and action, never scrolling, a cursor per input;
/// the shared keyboard under it while anybody types.
#[allow(clippy::too_many_arguments)]
fn list(c: &mut Canvas, w: &mut WhoPlays, look: &WhoLook, s: f32, small: bool, bx: f32, by: f32, bw: f32, bh: f32, hits: &mut Vec<Hit>) {
    let typing: Vec<(String, super::who_plays::Typing)> = w.typing().into_iter().map(|(k, t2)| (k.to_owned(), t2.clone())).collect();
    // The keyboard's height first.
    let rows = w.keyboard().to_vec();
    let key_w = (34.0 * s).min(bw * 0.064);
    let key_h = (32.0 * s).min(c.height() * 0.054);
    let kb_h = if typing.is_empty() { 0.0 } else { 4.0 * s + 30.0 * s + 5.0 * s + rows.len() as f32 * (key_h + 4.0 * s) + 18.0 * s };
    let list_h = bh - kb_h;
    let items = w.list().to_vec();
    let n = items.len();
    let gap = 8.0 * s;
    let (cols, nrows, rh) = fit_list(n, bw, list_h, gap);
    w.set_columns(cols);
    let item_w = ((bw - gap * (cols - 1) as f32) / cols as f32).min(rh * 4.8);
    let gx0 = bx + (bw - (item_w * cols as f32 + gap * (cols - 1) as f32)) / 2.0;
    let fs = (rh.min(item_w / 4.6).min(78.0 * s) * 0.36).clamp(10.0 * s, 24.0 * s);
    let grid_h = nrows as f32 * rh + (nrows - 1) as f32 * gap;
    let gy = by + (list_h - grid_h).max(0.0) / 2.0;
    for (j, item) in items.iter().enumerate() {
        let (col_i, row_i) = (j % cols, j / cols);
        let x = gx0 + col_i as f32 * (item_w + gap);
        let y = gy + row_i as f32 * (rh + gap);
        let account = matches!(item, ListItem::Account(_));
        let cursors: Vec<String> = w.inputs().iter().filter(|i| w.cursor(&i.key) == Some(j)).map(|i| i.key.clone()).collect();
        // Cursor rings (box-shadow 3px, 7px, …).
        for (kk, ci) in cursors.iter().enumerate().rev() {
            let r = (3.0 + kk as f32 * 4.0) * s;
            c.rrect(x - r, y - r, item_w + 2.0 * r, rh + 2.0 * r, 12.0 * s + r, Some(Fill::Solid(col(w, ci))), None);
        }
        if account {
            c.rrect(x, y, item_w, rh, 12.0 * s, Some(Fill::Solid(hex(0x200c0a))), Some((hex(0x687a80), s)));
        } else {
            c.rrect(x, y, item_w, rh, 12.0 * s, Some(Fill::Solid(hex(0x140c0a))), None);
            c.rrect_dashed(x, y, item_w, rh, 12.0 * s, None, (hex(0x687a80), s));
        }
        let ini = 1.7 * fs;
        let cx = x + 0.6 * fs;
        let cy = y + rh / 2.0;
        let (icon, name, icon_bg): (String, String, Rgba) = match item {
            ListItem::Account(i) => {
                let a = &w.accounts()[*i];
                (a.name.chars().next().map(|ch| ch.to_uppercase().to_string()).unwrap_or_default(), a.name.clone(), (look.colour)(&a.id))
            }
            ListItem::NewAccount => ("+".into(), t("New account"), hex(0x3a3a3a)),
            ListItem::Guest => ("👤".into(), t("Play as a guest"), hex(0x3a3a3a)),
            ListItem::LinkCode => ("🔗".into(), t("Enter link code"), hex(0x3a3a3a)),
            ListItem::NotPlaying => ("–".into(), t("Not playing"), hex(0x3a3a3a)),
            ListItem::Remap => ("🎛".into(), t("Remap buttons"), hex(0x3a3a3a)),
        };
        c.circle(cx + ini / 2.0, cy, ini / 2.0, Some(Fill::Solid(icon_bg)), None);
        let isz = 0.9 * fs;
        let iw = c.measure(&icon, isz, HEAVY);
        c.text(cx + (ini - iw) / 2.0, cy - isz * 0.7, isz * 1.4, &icon, isz, HEAVY, if account { WHITE } else { DIM });
        // Right: the account's button, the marks of who chose it.
        let mut right = x + item_w - 0.6 * fs;
        let mut marks: Vec<(String, Rgba, bool)> = Vec::new();
        match item {
            ListItem::Account(i) => {
                let id = w.accounts()[*i].id.clone();
                for k2 in w.chosen_by(&id) {
                    marks.push((tag(w, k2), col(w, k2), w.pressed(k2)));
                }
            }
            ListItem::Guest => {
                for k2 in w.guests() {
                    marks.push((tag(w, k2), col(w, k2), w.pressed(k2)));
                }
            }
            _ => {}
        }
        let cs = 0.72 * fs;
        for (t2, cc, pressed) in marks.iter().rev() {
            let wd = c.measure(t2, cs, HEAVY) + 0.8 * cs + 4.0 * s;
            right -= wd;
            let h = cs * 1.45;
            if *pressed {
                c.rrect(right, cy - h / 2.0, wd, h, h / 2.0, Some(Fill::Solid(*cc)), None);
            } else {
                c.rrect_dashed(right, cy - h / 2.0, wd, h, h / 2.0, None, (*cc, 2.0 * s));
            }
            c.text(right + 0.4 * cs + 2.0 * s, cy - h / 2.0, h, t2, cs, HEAVY, if *pressed { hex(0x1a0a00) } else { *cc });
            right -= 0.3 * fs;
        }
        if let ListItem::Account(i) = item
            && let Some(b) = &w.accounts()[*i].button
        {
            let gs = 0.8 * fs;
            let gw = (c.measure(w.glyph(*b), gs, HEAVY) + 0.5 * gs).max(1.55 * gs);
            right -= gw;
            let gh = 1.55 * gs;
            let r = if matches!(b, WpButton::DUp | WpButton::DRight | WpButton::DDown | WpButton::DLeft) { 0.3 * gs } else { gh / 2.0 };
            c.rrect(right, cy - gh / 2.0, gw, gh, r, Some(Fill::Solid(face(w, *b))), None);
            let tw = c.measure(w.glyph(*b), gs, HEAVY);
            c.text(right + (gw - tw) / 2.0, cy - gh / 2.0, gh, w.glyph(*b), gs, HEAVY, super::draw::GLYPH);
            right -= 0.3 * fs;
        }
        let nx = cx + ini + 0.5 * fs;
        let nm = c.fit(&name, (right - nx).max(10.0), fs, BOLD);
        c.text(nx, cy - fs * 0.7, fs * 1.4, &nm, fs, BOLD, hex(0xffff00));
        // Cursor tags, top right.
        let ts = 0.6 * fs;
        let mut tx = x + item_w - 0.4 * fs;
        for ci in cursors.iter().rev() {
            let t2 = tag(w, ci);
            let wd = c.measure(&t2, ts, HEAVY) + 0.7 * ts;
            tx -= wd;
            c.rrect(tx, y - 0.55 * fs, wd, ts * 1.3, 6.0 * s, Some(Fill::Solid(col(w, ci))), None);
            c.text(tx + 0.35 * ts, y - 0.55 * fs, ts * 1.3, &t2, ts, HEAVY, hex(0x1a0a00));
            tx -= 3.0 * s;
        }
        hits.push(Hit { x, y, w: item_w, h: rh, target: format!("{{\"wp_item\":{j}}}") });
    }
    if typing.is_empty() {
        return;
    }
    // The typing inputs' fields, then the shared keyboard.
    let mut y = by + list_h + 4.0 * s;
    let fields: Vec<(String, Rgba)> = typing
        .iter()
        .map(|(k2, t2)| {
            let what = if t2.mode == TypeMode::LinkCode { t("Link code") } else { t("New account") };
            (format!("{}\u{1} {what}: \u{2}{}", tag(w, k2), t2.text), col(w, k2))
        })
        .collect();
    let fsz = if small { 13.0 } else { 15.0 } * s;
    let widths: Vec<f32> = fields
        .iter()
        .zip(&typing)
        .map(|((f, _), (_, t2))| {
            let ph = if t2.mode == TypeMode::LinkCode { "·".repeat(6usize.saturating_sub(t2.text.chars().count())) } else if t2.text.is_empty() { t("Name") } else { String::new() };
            c.measure(&f.replace(['\u{1}', '\u{2}'], ""), fsz, BOLD) + c.measure(&ph, fsz, BOLD) + 26.0 * s
        })
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + 14.0 * s * (widths.len().max(1) - 1) as f32;
    let mut x = bx + (bw - total) / 2.0;
    let fh = fsz * 1.35 + 10.0 * s;
    for (((f, cc), wd), (_, t2)) in fields.iter().zip(&widths).zip(&typing) {
        c.rrect(x, y, *wd, fh, 10.0 * s, Some(Fill::Solid(hex(0x0d0f0b))), Some((*cc, 2.0 * s)));
        let (tagp, rest) = f.split_once('\u{1}').unwrap_or((f, ""));
        let (label, val) = rest.split_once('\u{2}').unwrap_or((rest, ""));
        let mut tx = x + 11.0 * s;
        tx += c.text(tx, y + 4.0 * s, fsz * 1.35, tagp, fsz, BOLD, *cc);
        tx += c.text(tx, y + 4.0 * s, fsz * 1.35, label, fsz, REGULAR, hex(0xffff00));
        tx += c.text(tx, y + 4.0 * s, fsz * 1.35, val, fsz, BOLD, WHITE);
        c.rect(tx + s, y + 6.0 * s, 2.0 * s, fsz, *cc);
        let ph = if t2.mode == TypeMode::LinkCode { "·".repeat(6usize.saturating_sub(t2.text.chars().count())) } else if t2.text.is_empty() { t("Name") } else { String::new() };
        c.text(tx + 4.0 * s, y + 4.0 * s, fsz * 1.35, &ph, fsz, BOLD, hex(0x8a9aa0));
        x += wd + 14.0 * s;
    }
    y += fh + 5.0 * s;
    for (r, row) in rows.iter().enumerate() {
        let labels: Vec<String> = row
            .iter()
            .map(|k2| match k2 {
                WpKey::Char(ch) if *ch == 'ß' => "ß".into(),
                WpKey::Char(ch) => ch.to_uppercase().to_string(),
                WpKey::Backspace => "⌫".into(),
                WpKey::Space => t("Space"),
                WpKey::Done => format!("✓ {}", t("Done")),
            })
            .collect();
        let kw: Vec<f32> = labels.iter().zip(row).map(|(l, k2)| if matches!(k2, WpKey::Char(_)) { key_w } else { c.measure(l, 14.0 * s, SEMI) + 28.0 * s }).collect();
        let total: f32 = kw.iter().sum::<f32>() + 4.0 * s * (kw.len() - 1) as f32;
        let mut x = bx + (bw - total) / 2.0;
        for (ci, (l, wd)) in labels.iter().zip(&kw).enumerate() {
            let on: Vec<&(String, super::who_plays::Typing)> = typing.iter().filter(|(_, t2)| t2.row == r && t2.col == ci).collect();
            for (q, (k2, _)) in on.iter().enumerate().rev() {
                let rr = (3.0 + q as f32 * 3.0) * s;
                c.rrect(x - rr, y - rr, wd + 2.0 * rr, key_h + 2.0 * rr, 8.0 * s + rr, Some(Fill::Solid(col(w, k2))), None);
            }
            let done = l.starts_with('✓');
            let (bg, bd) = if done { (hex(0xc80000), hex(0xfcdc00)) } else { (hex(0x3a0a08), hex(0x687a80)) };
            c.rrect(x, y, *wd, key_h, 8.0 * s, Some(Fill::Solid(bg)), Some((bd, s)));
            let lw = c.measure(l, 14.0 * s, SEMI);
            c.text(x + (wd - lw) / 2.0, y + (key_h - 18.9 * s) / 2.0, 18.9 * s, l, 14.0 * s, SEMI, WHITE);
            hits.push(Hit { x, y, w: *wd, h: key_h, target: format!("{{\"wp_key\":[{r},{ci}]}}") });
            x += wd + 4.0 * s;
        }
        y += key_h + 4.0 * s;
    }
    let hint = t("Link code: in the Warpzone app \"Account › Connect device\" · checked as soon as it has 6 characters");
    let hw = c.measure(&hint, 12.0 * s, REGULAR);
    c.text(bx + (bw - hw) / 2.0, y, 16.2 * s, &hint, 12.0 * s, REGULAR, DIM);
    let _ = fade(WHITE, 1.0);
}
