//! *(VERA, Warpzone fork)* A CPU canvas for the warp menu: rounded
//! boxes, circles, lines and gradients (tiny-skia) and text in DejaVu Sans (as the prototype draws) with
//! colour emoji and VERA's bundled fonts (swash), into one RGBA picture that `panel_overlay` lays over
//! the match. The menu redraws only when what it shows changes.

use std::collections::HashMap;

use swash::scale::{Render, ScaleContext, Source, image::Image};
use swash::zeno::Format;
use swash::{FontRef, NormalizedCoord};
use tiny_skia::{
    FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, Rect, Shader,
    Stroke, StrokeDash, Transform,
};

/// A colour, straight alpha.
pub(crate) type Rgba = [u8; 4];

pub(crate) const fn hex(v: u32) -> Rgba {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]
}

pub(crate) const fn hexa(v: u32, a: u8) -> Rgba {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8, a]
}

/// `c` with alpha scaled by `f` (0..1).
pub(crate) fn fade(c: Rgba, f: f32) -> Rgba {
    [c[0], c[1], c[2], (c[3] as f32 * f.clamp(0.0, 1.0)) as u8]
}

/// The prototype's `shade`: towards black (f < 0) or white (f > 0).
pub(crate) fn shade(c: Rgba, f: f32) -> Rgba {
    let m = |v: u8| {
        let v = v as f32;
        (if f < 0.0 { v * (1.0 + f) } else { v + (255.0 - v) * f }).round().clamp(0.0, 255.0) as u8
    };
    [m(c[0]), m(c[1]), m(c[2]), c[3]]
}

pub(crate) enum Fill {
    Solid(Rgba),
    /// Top to bottom.
    Down(Rgba, Rgba),
    /// From (x0, y0) to (x1, y1), canvas pixels.
    Line(f32, f32, f32, f32, Rgba, Rgba),
    /// An ellipse around (cx, cy) with radii (rx, ry): `a` in the middle,
    /// `b` from `stop` (0..1) of the radii on.
    Radial(f32, f32, f32, f32, Rgba, Rgba, f32),
}

impl From<Rgba> for Fill {
    fn from(c: Rgba) -> Fill {
        Fill::Solid(c)
    }
}

fn color(c: Rgba) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8(c[0], c[1], c[2], c[3])
}

/// The shell's owner-draw bevel colours (packed `0x00C5BEA7`, `0x00807A68`).
pub(crate) const BEVEL_LIGHT: Rgba = hex(0xa7bec5);
pub(crate) const BEVEL_DARK: Rgba = hex(0x687a80);

/// Font weights as CSS numbers.
pub(crate) const REGULAR: f32 = 400.0;
pub(crate) const SEMI: f32 = 600.0;
pub(crate) const BOLD: f32 = 700.0;
pub(crate) const HEAVY: f32 = 800.0;

struct Face {
    data: &'static [u8],
    offset: u32,
    key: swash::CacheKey,
    /// A variable font: weight through its `wght` axis.
    variable: bool,
    /// Colour bitmaps (the emoji).
    color: bool,
}

impl Face {
    fn font(&self) -> FontRef<'static> {
        FontRef { data: self.data, offset: self.offset, key: self.key }
    }
}

static REGULAR_TTF: &[u8] = include_bytes!("fonts/DejaVuSans.ttf");
static BOLD_TTF: &[u8] = include_bytes!("fonts/DejaVuSans-Bold.ttf");
static EMOJI_TTF: &[u8] = include_bytes!("fonts/NotoColorEmoji-wz.ttf");

/// A rasterised glyph: an alpha mask, or colour pixels (straight RGBA).
struct Glyph {
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    color: bool,
    data: Vec<u8>,
}

/// The fonts and their rasterised glyphs, kept between frames: DejaVu Sans
/// (as the prototype draws), the emoji, then VERA's bundled Noto fonts for
/// every other script.
pub(crate) struct Text {
    faces: Vec<Face>,
    scale: ScaleContext,
    glyphs: HashMap<(usize, u16, u32, u32), Option<Glyph>>,
    coords: HashMap<(usize, u32), Vec<NormalizedCoord>>,
    /// GAME.FNT's face once the game files gave it ([`super::skin`]): drawn
    /// first, in every weight (the game's menus have one).
    game: Option<usize>,
}

impl Text {
    pub(crate) fn new() -> Text {
        let mut faces = Vec::new();
        let mut add = |data: &'static [u8], variable: bool, color: bool| {
            if let Some(font) = FontRef::from_index(data, 0) {
                faces.push(Face { data, offset: font.offset, key: font.key, variable, color });
            }
        };
        add(REGULAR_TTF, false, false);
        add(BOLD_TTF, false, false);
        add(EMOJI_TTF, false, true);
        for f in crate::render::text_engine::fonts::bundled() {
            if let Some(data) = f.data {
                add(data, true, false);
            }
        }
        Text { faces, scale: ScaleContext::new(), glyphs: HashMap::new(), coords: HashMap::new(), game: None }
    }

    /// Takes GAME.FNT on as the first face once the skin has it.
    fn game_face(&mut self) -> Option<usize> {
        if self.game.is_none()
            && let Some(data) = super::skin::get().and_then(|k| k.font)
            && let Some(font) = FontRef::from_index(data, 0)
        {
            self.faces.push(Face { data, offset: font.offset, key: font.key, variable: false, color: false });
            self.game = Some(self.faces.len() - 1);
            self.glyphs.clear();
        }
        self.game
    }

    fn coords(&mut self, face: usize, weight: f32) -> Vec<NormalizedCoord> {
        if !self.faces[face].variable {
            return Vec::new();
        }
        let font = self.faces[face].font();
        self.coords
            .entry((face, weight as u32))
            .or_insert_with(|| font.variations().normalized_coords([("wght", weight)]).collect())
            .clone()
    }

    /// The face that has `ch` (DejaVu Sans in the weight first), and its glyph.
    fn glyph(&self, ch: char, weight: f32) -> Option<(usize, u16)> {
        let first = if weight >= SEMI { 1 } else { 0 };
        self.game
            .into_iter()
            .chain(std::iter::once(first))
            .chain((2..self.faces.len()).filter(|i| *i != first && Some(*i) != self.game))
            .find_map(|i| {
                let g = self.faces[i].font().charmap().map(ch);
                (g != 0).then_some((i, g))
            })
    }

    /// Glyphs and pen positions of `text` at `size` pixels (x from 0).
    fn layout(&mut self, text: &str, size: f32, weight: f32) -> (Vec<(usize, u16, f32)>, f32) {
        self.game_face();
        let mut out = Vec::new();
        let mut x = 0.0;
        for ch in text.chars() {
            let ch = match ch {
                '\u{a0}' => ' ',
                '\u{fe0f}' | '\u{fe0e}' => continue,
                c => c,
            };
            let Some((face, g)) = self.glyph(ch, weight) else { continue };
            let coords = self.coords(face, weight);
            let font = self.faces[face].font();
            let upem = font.metrics(&coords).units_per_em.max(1) as f32;
            let mut adv = font.glyph_metrics(&coords).advance_width(g) * size / upem;
            if self.faces[face].color {
                // Browsers draw an emoji about 1.15 em wide at this size.
                adv = size * 1.15;
            }
            out.push((face, g, x));
            x += adv;
        }
        (out, x)
    }

    pub(crate) fn width(&mut self, text: &str, size: f32, weight: f32) -> f32 {
        self.layout(text, size, weight).1
    }

    fn raster(&mut self, face: usize, g: u16, size: f32, weight: f32) -> Option<&Glyph> {
        let key = (face, g, (size * 4.0) as u32, weight as u32);
        if !self.glyphs.contains_key(&key) {
            let f = &self.faces[face];
            let (font, variable, color) = (f.font(), f.variable, f.color);
            let mut b = self.scale.builder(font).size(size).hint(false);
            if variable {
                b = b.variations([("wght", weight)]);
            }
            let mut scaler = b.build();
            let glyph = if color {
                Render::new(&[Source::ColorBitmap(swash::scale::StrikeWith::BestFit)])
                    .render(&mut scaler, g)
                    .map(|i: Image| {
                        // The strike's size, scaled to an emoji of `size` pixels.
                        let target = (size * 1.15).round().max(1.0) as u32;
                        let (w, h) = (i.placement.width.max(1), i.placement.height.max(1));
                        let th = (target as f32 * h as f32 / w as f32).round().max(1.0) as u32;
                        Glyph {
                            left: 0,
                            top: (size * 0.95).round() as i32,
                            width: target,
                            height: th,
                            color: true,
                            data: resize_rgba(&i.data, w, h, target, th),
                        }
                    })
            } else {
                Render::new(&[Source::Outline]).format(Format::Alpha).render(&mut scaler, g).map(|i| Glyph {
                    left: i.placement.left,
                    top: i.placement.top,
                    width: i.placement.width,
                    height: i.placement.height,
                    color: false,
                    data: i.data,
                })
            };
            self.glyphs.insert(key, glyph);
        }
        self.glyphs.get(&key).and_then(Option::as_ref)
    }

    /// Ascent and descent of the first face (GAME.FNT, else DejaVu Sans) at `size`.
    fn metrics(&mut self, size: f32, _weight: f32) -> (f32, f32) {
        let face = self.game_face().unwrap_or(0);
        let m = self.faces[face].font().metrics(&[]).scale(size);
        (m.ascent, m.descent)
    }
}

/// Box-filtered downscale of straight RGBA pixels.
fn resize_rgba(src: &[u8], w: u32, h: u32, tw: u32, th: u32) -> Vec<u8> {
    let mut out = vec![0u8; (tw * th * 4) as usize];
    for ty in 0..th {
        let y0 = ty * h / th;
        let y1 = ((ty + 1) * h / th).max(y0 + 1).min(h);
        for tx in 0..tw {
            let x0 = tx * w / tw;
            let x1 = ((tx + 1) * w / tw).max(x0 + 1).min(w);
            let mut acc = [0u32; 4];
            let mut n = 0u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = ((y * w + x) * 4) as usize;
                    if i + 3 < src.len() {
                        let a = src[i + 3] as u32;
                        for k in 0..3 {
                            acc[k] += src[i + k] as u32 * a;
                        }
                        acc[3] += a;
                        n += 1;
                    }
                }
            }
            let o = ((ty * tw + tx) * 4) as usize;
            if n > 0 && acc[3] > 0 {
                for k in 0..3 {
                    out[o + k] = (acc[k] / acc[3]) as u8;
                }
                out[o + 3] = (acc[3] / n) as u8;
            }
        }
    }
    out
}

pub(crate) struct Canvas<'t> {
    pub pm: Pixmap,
    pub text: &'t mut Text,
    /// Clip for text and boxes (x, y, w, h), canvas pixels.
    clip: Option<(f32, f32, f32, f32)>,
    mask: Option<tiny_skia::Mask>,
    /// The game's look ([`super::skin`]): its art, square corners.
    skin: Option<&'static super::skin::Skin>,
    /// With the game's look: emoji drawn in the text's colour (a game's
    /// covers keep theirs).
    pub tint_emoji: bool,
}

impl<'t> Canvas<'t> {
    pub(crate) fn new(w: u32, h: u32, text: &'t mut Text) -> Option<Canvas<'t>> {
        Some(Canvas { pm: Pixmap::new(w.max(1), h.max(1))?, text, clip: None, mask: None, skin: super::skin::get(), tint_emoji: true })
    }

    /// Drawn in the game's look.
    pub(crate) fn skinned(&self) -> bool {
        self.skin.is_some()
    }

    /// The part `src` (x, y, w, h) of `img` stretched onto `dst`.
    fn blit(&mut self, img: &Pixmap, src: (f32, f32, f32, f32), dst: (f32, f32, f32, f32), alpha: f32) {
        let ((sx, sy, sw, sh), (dx, dy, dw, dh)) = (src, dst);
        let Some(r) = Rect::from_xywh(dx, dy, dw, dh) else { return };
        if sw <= 0.0 || sh <= 0.0 {
            return;
        }
        let (kx, ky) = (dw / sw, dh / sh);
        let ts = Transform::from_row(kx, 0.0, 0.0, ky, dx - sx * kx, dy - sy * ky);
        let shader = tiny_skia::Pattern::new(img.as_ref(), tiny_skia::SpreadMode::Pad, tiny_skia::FilterQuality::Bilinear, alpha, ts);
        let paint = Paint { shader, anti_alias: false, ..Default::default() };
        self.pm.fill_rect(r, &paint, Transform::identity(), self.mask.as_ref());
    }

    /// The game's dialog button (MNBTTN: 0 up, 1 pressed, 2 highlighted)
    /// stretched onto the box: its ends kept, its middle widened. `false`
    /// without the game's art.
    pub(crate) fn game_button(&mut self, x: f32, y: f32, w: f32, h: f32, frame: usize, alpha: f32) -> bool {
        let Some(img) = self.skin.and_then(|k| k.button.get(frame)) else { return false };
        let (iw, ih) = (img.width() as f32, img.height() as f32);
        // Whole pixels, so the three pieces meet without a seam.
        let (x0, y0, x1, y1) = (x.round(), y.round(), (x + w).round(), (y + h).round());
        let (x, y, w, h) = (x0, y0, x1 - x0, y1 - y0);
        let cap = 8.0_f32.min(iw / 3.0);
        let dcap = (cap * h / ih).min(w / 2.0).round();
        self.blit(img, (0.0, 0.0, cap, ih), (x, y, dcap, h), alpha);
        self.blit(img, (cap, 0.0, iw - 2.0 * cap, ih), (x + dcap, y, (w - 2.0 * dcap).max(0.0), h), alpha);
        self.blit(img, (iw - cap, 0.0, cap, ih), (x + w - dcap, y, dcap, h), alpha);
        true
    }

    /// The shell page's background (MNSCRNL) covering the box, cut to it.
    pub(crate) fn game_page(&mut self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let Some(img) = self.skin.and_then(|k| k.page.as_ref()) else { return false };
        // The art's own 4-pixel frame stays out; the box gets the shell's bevel.
        let (iw, ih) = (img.width() as f32 - 8.0, img.height() as f32 - 8.0);
        let k = (w / iw).max(h / ih);
        let (sw, sh) = (w / k, h / k);
        self.blit(img, (4.0 + (iw - sw) / 2.0, 4.0 + (ih - sh) / 2.0, sw, sh), (x, y, w, h), 1.0);
        true
    }

    /// The shell's owner-draw bevel (`0x00C5BEA7` light top and left,
    /// `0x00807A68` dark bottom and right), `t` pixels thick.
    pub(crate) fn bevel(&mut self, x: f32, y: f32, w: f32, h: f32, t: f32, sunken: bool) {
        let (a, b) = if sunken { (BEVEL_DARK, BEVEL_LIGHT) } else { (BEVEL_LIGHT, BEVEL_DARK) };
        self.rect(x, y, w, t, a);
        self.rect(x, y, t, h, a);
        self.rect(x, y + h - t, w, t, b);
        self.rect(x + w - t, y, t, h, b);
    }

    pub(crate) fn width(&self) -> f32 {
        self.pm.width() as f32
    }
    pub(crate) fn height(&self) -> f32 {
        self.pm.height() as f32
    }

    /// Draw only inside this box until [`Canvas::unclip`].
    pub(crate) fn clip(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let mut mask = tiny_skia::Mask::new(self.pm.width(), self.pm.height());
        if let (Some(mask), Some(r)) = (&mut mask, Rect::from_xywh(x, y, w.max(0.1), h.max(0.1))) {
            mask.fill_path(&PathBuilder::from_rect(r), FillRule::Winding, false, Transform::identity());
        }
        self.mask = mask;
        self.clip = Some((x, y, w, h));
    }
    pub(crate) fn unclip(&mut self) {
        self.mask = None;
        self.clip = None;
    }

    fn paint(&self, fill: &Fill) -> Paint<'static> {
        let mut p = Paint { anti_alias: true, ..Default::default() };
        match *fill {
            Fill::Solid(c) => p.set_color(color(c)),
            Fill::Down(..) | Fill::Line(..) | Fill::Radial(..) => {}
        }
        p
    }

    fn fill_path(&mut self, path: &tiny_skia::Path, fill: &Fill) {
        let mut paint = self.paint(fill);
        let b = path.bounds();
        if let Fill::Radial(cx, cy, rx, ry, a, c, stop) = *fill {
            let k = ry / rx.max(0.01);
            paint.shader = tiny_skia::RadialGradient::new(
                Point::from_xy(cx, cy / k),
                Point::from_xy(cx, cy / k),
                rx.max(0.01),
                vec![GradientStop::new(0.0, color(a)), GradientStop::new(stop, color(c))],
                tiny_skia::SpreadMode::Pad,
                Transform::from_scale(1.0, k),
            )
            .unwrap_or(Shader::SolidColor(color(c)));
        }
        let grad = match *fill {
            Fill::Solid(_) | Fill::Radial(..) => None,
            Fill::Down(a, c) => Some((b.left(), b.top(), b.left(), b.bottom(), a, c)),
            Fill::Line(x0, y0, x1, y1, a, c) => Some((x0, y0, x1, y1, a, c)),
        };
        if let Some((x0, y0, x1, y1, a, c)) = grad {
            paint.shader = LinearGradient::new(
                Point::from_xy(x0, y0),
                Point::from_xy(x1, y1.max(y0 + 0.01)),
                vec![GradientStop::new(0.0, color(a)), GradientStop::new(1.0, color(c))],
                tiny_skia::SpreadMode::Pad,
                Transform::identity(),
            )
            .unwrap_or(Shader::SolidColor(color(a)));
        }
        self.pm.fill_path(path, &paint, FillRule::Winding, Transform::identity(), self.mask.as_ref());
    }

    fn stroke_path(&mut self, path: &tiny_skia::Path, c: Rgba, width: f32, dash: Option<f32>) {
        let paint = self.paint(&Fill::Solid(c));
        let mut stroke = Stroke { width, ..Default::default() };
        if let Some(d) = dash {
            stroke.dash = StrokeDash::new(vec![d, d * 0.7], 0.0);
        }
        stroke.line_cap = tiny_skia::LineCap::Round;
        stroke.line_join = tiny_skia::LineJoin::Round;
        self.pm.stroke_path(path, &paint, &stroke, Transform::identity(), self.mask.as_ref());
    }

    /// A rounded box. `stroke`: colour and width, drawn inside the box.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn rrect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        fill: Option<Fill>,
        stroke: Option<(Rgba, f32)>,
    ) {
        self.rrect_full(x, y, w, h, [r; 4], fill, stroke, false);
    }

    /// Like [`Canvas::rrect`] with a dashed border.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn rrect_dashed(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: Option<Fill>, stroke: (Rgba, f32)) {
        self.rrect_full(x, y, w, h, [r; 4], fill, Some(stroke), true);
    }

    /// Corners top-left, top-right, bottom-right, bottom-left.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn rrect_full(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: [f32; 4],
        fill: Option<Fill>,
        stroke: Option<(Rgba, f32)>,
        dashed: bool,
    ) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        // The game's menus have square corners; circles and pills stay.
        let r = if self.skin.is_some() { r.map(|v| if v >= w.min(h) / 2.0 - 0.5 { v } else { 0.0 }) } else { r };
        if let Some(f) = fill
            && let Some(p) = rounded(x, y, w, h, r)
        {
            self.fill_path(&p, &f);
        }
        if let Some((c, sw)) = stroke {
            let i = sw / 2.0;
            let r = r.map(|v| (v - i).max(0.0));
            if let Some(p) = rounded(x + i, y + i, w - sw, h - sw, r) {
                self.stroke_path(&p, c, sw, dashed.then_some(sw * 3.0));
            }
        }
    }

    pub(crate) fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgba) {
        self.rrect(x, y, w, h, 0.0, Some(Fill::Solid(c)), None);
    }

    pub(crate) fn circle(&mut self, cx: f32, cy: f32, r: f32, fill: Option<Fill>, stroke: Option<(Rgba, f32)>) {
        if let Some(f) = fill
            && let Some(p) = PathBuilder::from_circle(cx, cy, r)
        {
            self.fill_path(&p, &f);
        }
        if let Some((c, w)) = stroke
            && let Some(p) = PathBuilder::from_circle(cx, cy, (r - w / 2.0).max(0.1))
        {
            self.stroke_path(&p, c, w, None);
        }
    }

    pub(crate) fn circle_dashed(&mut self, cx: f32, cy: f32, r: f32, c: Rgba, w: f32) {
        if let Some(p) = PathBuilder::from_circle(cx, cy, (r - w / 2.0).max(0.1)) {
            self.stroke_path(&p, c, w, Some(w * 2.5));
        }
    }

    /// An open line through `pts`.
    pub(crate) fn line(&mut self, pts: &[(f32, f32)], c: Rgba, w: f32) {
        let mut pb = PathBuilder::new();
        for (i, (x, y)) in pts.iter().enumerate() {
            if i == 0 { pb.move_to(*x, *y) } else { pb.line_to(*x, *y) }
        }
        if let Some(p) = pb.finish() {
            self.stroke_path(&p, c, w, None);
        }
    }

    /// A filled polygon.
    pub(crate) fn poly(&mut self, pts: &[(f32, f32)], c: Rgba) {
        let mut pb = PathBuilder::new();
        for (i, (x, y)) in pts.iter().enumerate() {
            if i == 0 { pb.move_to(*x, *y) } else { pb.line_to(*x, *y) }
        }
        pb.close();
        if let Some(p) = pb.finish() {
            self.fill_path(&p, &Fill::Solid(c));
        }
    }

    /// A path from a builder, filled and/or stroked.
    pub(crate) fn path(&mut self, pb: PathBuilder, fill: Option<Fill>, stroke: Option<(Rgba, f32)>) {
        if let Some(p) = pb.finish() {
            if let Some(f) = fill {
                self.fill_path(&p, &f);
            }
            if let Some((c, w)) = stroke {
                self.stroke_path(&p, c, w, None);
            }
        }
    }

    pub(crate) fn measure(&mut self, text: &str, size: f32, weight: f32) -> f32 {
        self.text.width(text, size, weight)
    }

    /// `text` with its line box's top at `y` (line height `lh`), left at `x`.
    /// Returns the width.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn text(&mut self, x: f32, y: f32, lh: f32, text: &str, size: f32, weight: f32, c: Rgba) -> f32 {
        let (asc, desc) = self.text.metrics(size, weight);
        let base = y + (lh - (asc + desc)) / 2.0 + asc;
        self.text_at(x, base, text, size, weight, c)
    }

    /// `text` centred on `cx`, its line box's top at `y`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn text_center(&mut self, cx: f32, y: f32, lh: f32, text: &str, size: f32, weight: f32, c: Rgba) -> f32 {
        let w = self.measure(text, size, weight);
        self.text(cx - w / 2.0, y, lh, text, size, weight, c)
    }

    /// `text` cut with "…" to fit `max` pixels.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn text_fit(&mut self, x: f32, y: f32, lh: f32, max: f32, text: &str, size: f32, weight: f32, c: Rgba) -> f32 {
        let t = self.fit(text, max, size, weight);
        self.text(x, y, lh, &t, size, weight, c)
    }

    /// `text` shortened with "…" until it is at most `max` wide.
    pub(crate) fn fit(&mut self, text: &str, max: f32, size: f32, weight: f32) -> String {
        if self.measure(text, size, weight) <= max {
            return text.to_owned();
        }
        let mut chars: Vec<char> = text.chars().collect();
        while !chars.is_empty() {
            chars.pop();
            let t: String = chars.iter().collect::<String>().trim_end().to_owned() + "…";
            if self.measure(&t, size, weight) <= max {
                return t;
            }
        }
        String::new()
    }

    /// Breaks `text` into lines at most `max` wide.
    pub(crate) fn wrap(&mut self, text: &str, max: f32, size: f32, weight: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut line = String::new();
        for word in text.split(' ') {
            let try_ = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if !line.is_empty() && self.measure(&try_, size, weight) > max {
                lines.push(std::mem::take(&mut line));
                line = word.to_owned();
            } else {
                line = try_;
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
        lines
    }

    /// `text` with its baseline at `base`.
    fn text_at(&mut self, x: f32, base: f32, text: &str, size: f32, weight: f32, c: Rgba) -> f32 {
        let (glyphs, width) = self.text.layout(text, size, weight);
        let (w, h) = (self.pm.width() as i32, self.pm.height() as i32);
        let clip = self.clip.map(|(cx, cy, cw, ch)| {
            (cx.floor() as i32, cy.floor() as i32, (cx + cw).ceil() as i32, (cy + ch).ceil() as i32)
        });
        for (face, g, gx) in glyphs {
            let Some(img) = self.text.raster(face, g, size, weight) else { continue };
            let ox = (x + gx).round() as i32 + img.left;
            let oy = base.round() as i32 - img.top;
            let iw = img.width as i32;
            let data = self.pm.data_mut();
            for row in 0..img.height as i32 {
                let py = oy + row;
                if py < 0 || py >= h || clip.is_some_and(|(_, y0, _, y1)| py < y0 || py >= y1) {
                    continue;
                }
                for col in 0..iw {
                    let px = ox + col;
                    if px < 0 || px >= w || clip.is_some_and(|(x0, _, x1, _)| px < x0 || px >= x1) {
                        continue;
                    }
                    let (src, a) = if img.color && self.skin.is_some() && self.tint_emoji {
                        // The game's font has no colour pictures: its colour instead.
                        let k = ((row * iw + col) * 4) as usize;
                        ([c[0], c[1], c[2]], img.data[k + 3] as u32 * c[3] as u32 / 255)
                    } else if img.color {
                        let k = ((row * iw + col) * 4) as usize;
                        ([img.data[k], img.data[k + 1], img.data[k + 2]], img.data[k + 3] as u32 * c[3] as u32 / 255)
                    } else {
                        ([c[0], c[1], c[2]], img.data[(row * iw + col) as usize] as u32 * c[3] as u32 / 255)
                    };
                    if a == 0 {
                        continue;
                    }
                    let i = ((py * w + px) * 4) as usize;
                    let inv = 255 - a;
                    for k in 0..3 {
                        let s = src[k] as u32 * a / 255;
                        data[i + k] = (s + data[i + k] as u32 * inv / 255) as u8;
                    }
                    data[i + 3] = (a + data[i + 3] as u32 * inv / 255) as u8;
                }
            }
        }
        width
    }

    /// The picture as straight-alpha RGBA bytes.
    pub(crate) fn into_rgba(self) -> (Vec<u8>, u32, u32) {
        let (w, h) = (self.pm.width(), self.pm.height());
        let mut data = self.pm.take();
        for px in data.chunks_exact_mut(4) {
            let a = px[3] as u32;
            if a > 0 && a < 255 {
                for k in 0..3 {
                    px[k] = (px[k] as u32 * 255 / a).min(255) as u8;
                }
            }
        }
        (data, w, h)
    }
}

fn rounded(x: f32, y: f32, w: f32, h: f32, r: [f32; 4]) -> Option<tiny_skia::Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let m = (w.min(h)) / 2.0;
    let [tl, tr, br, bl] = r.map(|v| v.clamp(0.0, m));
    let k = 0.447_715; // 1 - 0.552285: the cubic's handle for a quarter circle
    let mut pb = PathBuilder::new();
    pb.move_to(x + tl, y);
    pb.line_to(x + w - tr, y);
    pb.cubic_to(x + w - tr * k, y, x + w, y + tr * k, x + w, y + tr);
    pb.line_to(x + w, y + h - br);
    pb.cubic_to(x + w, y + h - br * k, x + w - br * k, y + h, x + w - br, y + h);
    pb.line_to(x + bl, y + h);
    pb.cubic_to(x + bl * k, y + h, x, y + h - bl * k, x, y + h - bl);
    pb.line_to(x, y + tl);
    pb.cubic_to(x, y + tl * k, x + tl * k, y, x + tl, y);
    pb.close();
    pb.finish()
}

#[cfg(all(test, tests_app))]
mod tests {
    use super::*;

    /// The game's button drawn at a fractional box leaves no unpainted
    /// column between its three pieces (the seam of the first wz.31 try).
    #[test]
    fn game_button_has_no_seams_at_fractional_boxes() {
        // As MNBTTN: its outermost columns are transparent.
        let mut art = Pixmap::new(126, 25).expect("pixmap");
        art.fill(tiny_skia::Color::from_rgba8(200, 0, 0, 255));
        for y in 0..25 {
            for x in [0usize, 125] {
                art.pixels_mut()[y * 126 + x] = tiny_skia::PremultipliedColorU8::TRANSPARENT;
            }
        }
        let skin: &'static super::super::skin::Skin =
            Box::leak(Box::new(super::super::skin::Skin { font: None, button: vec![art.clone(), art.clone(), art], page: None }));
        let mut text = Text::new();
        let mut unpainted = Vec::new();
        for f in [0.2_f32, 0.5, 0.8] {
            let mut c = Canvas::new(300, 60, &mut text).expect("canvas");
            c.skin = Some(skin);
            assert!(c.game_button(10.0 + f, 5.0 + f, 170.0 + f, 44.6, 0, 1.0));
            let row = 25 * 300;
            unpainted.extend((15..175).filter(|x| c.pm.data()[(row + x) * 4 + 3] < 250).map(|x| (f, x)));
        }
        assert!(unpainted.is_empty(), "unpainted columns {unpainted:?}");
    }
}
