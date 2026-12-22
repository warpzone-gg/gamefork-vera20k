//! *(VERA, Warpzone fork)* The warp menu's small pictures, drawn
//! as the prototype draws them for Yuri's Revenge (docs/warp-menu/prototype.html
//! `AV.yr`, `CREST.yr`): a base per faction and a crest per side, in the
//! figure's colour, plus the icons its font lacks (⧉, ⏻).

use tiny_skia::PathBuilder;

use super::canvas::{Canvas, Fill, Rgba, hex, shade};

/// Maps the prototype's SVG coordinates (a `vw` × `vh` view box) onto a box.
struct Svg {
    x: f32,
    y: f32,
    k: f32,
}

impl Svg {
    fn new(x: f32, y: f32, w: f32, h: f32, vw: f32, vh: f32) -> Svg {
        let k = (w / vw).min(h / vh);
        Svg { x: x + (w - vw * k) / 2.0, y: y + (h - vh * k) / 2.0, k }
    }
    fn p(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x * self.k, self.y + y * self.k)
    }
    fn rect(&self, c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, fill: Rgba, stroke: Option<(Rgba, f32)>) {
        let (px, py) = self.p(x, y);
        c.rrect(px, py, w * self.k, h * self.k, 0.0, Some(Fill::Solid(fill)), None);
        if let Some((sc, sw)) = stroke {
            let pb = {
                let mut pb = PathBuilder::new();
                pb.move_to(px, py);
                pb.line_to(px + w * self.k, py);
                pb.line_to(px + w * self.k, py + h * self.k);
                pb.line_to(px, py + h * self.k);
                pb.close();
                pb
            };
            c.path(pb, None, Some((sc, sw * self.k)));
        }
    }
    /// A path from move/line/quad commands in view-box units.
    fn path(&self, cmds: &[Cmd]) -> PathBuilder {
        let mut pb = PathBuilder::new();
        for cmd in cmds {
            match *cmd {
                Cmd::M(x, y) => {
                    let (a, b) = self.p(x, y);
                    pb.move_to(a, b)
                }
                Cmd::L(x, y) => {
                    let (a, b) = self.p(x, y);
                    pb.line_to(a, b)
                }
                Cmd::Q(x1, y1, x, y) => {
                    let (a, b) = self.p(x1, y1);
                    let (c, d) = self.p(x, y);
                    pb.quad_to(a, b, c, d)
                }
                Cmd::Z => pb.close(),
            }
        }
        pb
    }
}

#[derive(Clone, Copy)]
enum Cmd {
    M(f32, f32),
    L(f32, f32),
    Q(f32, f32, f32, f32),
    Z,
}
use Cmd::*;

/// The base of a faction (0 Allies, 1 Soviets, 2 Yuri) in colour `c`,
/// fitted into the box (the prototype's 64 × 64 view box).
pub(crate) fn avatar(cv: &mut Canvas, x: f32, y: f32, w: f32, h: f32, c: Rgba, variant: u8) {
    let s = Svg::new(x, y, w, h, 64.0, 64.0);
    let (cx, cy) = s.p(32.0, 56.0);
    ellipse(cv, cx, cy, 30.0 * s.k, 6.0 * s.k, hex(0x4e5a3c));
    let (rx, ry) = s.p(4.0, 50.0);
    cv.rrect(rx, ry, 56.0 * s.k, 4.0 * s.k, 2.0 * s.k, Some(Fill::Solid(hex(0x37474f))), None);
    let line = 1.5;
    match variant {
        0 => {
            s.rect(cv, 10.0, 34.0, 34.0, 18.0, hex(0x90a4ae), Some((hex(0x455a64), line)));
            cv.path(s.path(&[M(14.0, 34.0), Q(27.0, 18.0, 40.0, 34.0), Z]), Some(Fill::Solid(hex(0xb0bec5))), Some((hex(0x455a64), line * s.k)));
            s.rect(cv, 10.0, 44.0, 34.0, 4.0, c, None);
            cv.path(s.path(&[M(46.0, 52.0), L(46.0, 12.0), L(60.0, 12.0)]), None, Some((hex(0xffb300), 3.0 * s.k)));
            cv.path(s.path(&[M(56.0, 12.0), L(56.0, 24.0)]), None, Some((hex(0x555555), 1.5 * s.k)));
        }
        1 => {
            s.rect(cv, 8.0, 30.0, 40.0, 22.0, hex(0x8d6e63), Some((hex(0x3e2723), line)));
            s.rect(cv, 38.0, 10.0, 7.0, 22.0, hex(0x6d4c41), Some((hex(0x3e2723), 1.0)));
            s.rect(cv, 38.0, 12.0, 7.0, 4.0, c, None);
            s.rect(cv, 8.0, 36.0, 40.0, 5.0, c, None);
            s.rect(cv, 14.0, 44.0, 10.0, 8.0, hex(0x3e2723), None);
            cv.path(s.path(&[M(50.0, 52.0), L(50.0, 20.0), L(60.0, 24.0), L(50.0, 28.0)]), Some(Fill::Solid(c)), Some((hex(0x333333), s.k)));
        }
        _ => {
            cv.path(s.path(&[M(6.0, 52.0), L(28.0, 14.0), L(50.0, 52.0), Z]), Some(Fill::Solid(hex(0x7b1fa2))), Some((hex(0x311b92), line * s.k)));
            cv.path(s.path(&[M(16.0, 52.0), L(28.0, 30.0), L(40.0, 52.0), Z]), Some(Fill::Solid(c)), None);
            let (px, py) = s.p(28.0, 26.0);
            cv.circle(px, py, 4.0 * s.k, Some(Fill::Solid(hex(0xe1bee7))), None);
            cv.path(s.path(&[M(52.0, 52.0), Q(50.0, 36.0, 58.0, 30.0), Q(60.0, 42.0, 56.0, 52.0), Z]), Some(Fill::Solid(hex(0x4a148c))), None);
        }
    }
}

fn ellipse(cv: &mut Canvas, cx: f32, cy: f32, rx: f32, ry: f32, c: Rgba) {
    if let Some(r) = tiny_skia::Rect::from_xywh(cx - rx, cy - ry, rx * 2.0, ry * 2.0) {
        cv.path(PathBuilder::from_oval(r).map_or_else(PathBuilder::new, |p| {
            let mut pb = PathBuilder::new();
            pb.push_path(&p);
            pb
        }), Some(Fill::Solid(c)), None);
    }
}

/// The side's crest (the prototype's 40 × 48 view box): 0 Allies, 1 Soviets, 2 Yuri.
pub(crate) fn crest(cv: &mut Canvas, x: f32, y: f32, w: f32, h: f32, c: Rgba, variant: u8, names: [&str; 3]) {
    let s = Svg::new(x, y, w, h, 40.0, 48.0);
    let (cx, cy) = s.p(20.0, 22.0);
    cv.circle(cx, cy, 18.0 * s.k + s.k, Some(Fill::Solid(shade(c, -0.25))), Some((hex(0xffffff), 2.0 * s.k)));
    let white = hex(0xffffff);
    match variant {
        0 => {
            cv.path(s.path(&[M(8.0, 22.0), L(20.0, 14.0), L(32.0, 22.0), L(20.0, 19.0), Z, M(20.0, 10.0), L(22.0, 16.0), L(18.0, 16.0), Z]), Some(Fill::Solid(white)), None);
            let (px, py) = s.p(20.0, 26.0);
            cv.circle(px, py, 5.0 * s.k, Some(Fill::Solid(white)), None);
        }
        1 => {
            cv.path(
                s.path(&[M(20.0, 9.0), L(23.0, 18.0), L(32.0, 18.0), L(25.0, 24.0), L(28.0, 33.0), L(20.0, 27.0), L(12.0, 33.0), L(15.0, 24.0), L(8.0, 18.0), L(17.0, 18.0), Z]),
                Some(Fill::Solid(hex(0xffeb3b))),
                None,
            );
        }
        _ => {
            cv.path(s.path(&[M(11.0, 10.0), L(20.0, 22.0), L(29.0, 10.0), M(20.0, 22.0), L(20.0, 36.0)]), None, Some((white, 4.0 * s.k)));
        }
    }
    let size = 7.0 * s.k;
    let (tx, ty) = s.p(20.0, 46.0);
    let name = names[(variant as usize).min(2)];
    let tw = cv.measure(name, size, super::canvas::BOLD);
    cv.text(tx - tw / 2.0, ty - size, size * 1.2, name, size, super::canvas::BOLD, white);
}

/// ⧉ (two overlapping squares), `size` pixels.
pub(crate) fn icon_view(cv: &mut Canvas, x: f32, y: f32, size: f32, c: Rgba) {
    let w = size * 0.62;
    let t = (size * 0.1).max(1.0);
    cv.rrect(x + size * 0.08, y + size * 0.08, w, w, size * 0.08, None, Some((c, t)));
    cv.rrect(x + size * 0.3, y + size * 0.3, w, w, size * 0.08, Some(Fill::Solid(super::canvas::hexa(0, 0))), Some((c, t)));
}

/// ⏻ (power), `size` pixels.
pub(crate) fn icon_power(cv: &mut Canvas, x: f32, y: f32, size: f32, c: Rgba) {
    let (cx, cy) = (x + size / 2.0, y + size * 0.55);
    let r = size * 0.36;
    let t = (size * 0.12).max(1.0);
    let mut pb = PathBuilder::new();
    // An open circle, gap at the top.
    let start = -60.0f32.to_radians();
    let steps = 20;
    for i in 0..=steps {
        let a = start - (300.0f32.to_radians()) * i as f32 / steps as f32;
        let (px, py) = (cx + r * a.cos(), cy + r * a.sin());
        if i == 0 { pb.move_to(px, py) } else { pb.line_to(px, py) }
    }
    cv.path(pb, None, Some((c, t)));
    cv.line(&[(cx, y + size * 0.08), (cx, cy - r * 0.2)], c, t);
}
