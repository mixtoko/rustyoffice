//! What to paint onto 0x00RRGGBB pixels, and the pictures and letters for it. How is in `pixels`.
use crate::look::Filter;
use crate::{Color, Command, Dash, Face, Figure, Paint};
pub use pixels::{greyscale, rgb8, Canvas};
use pixels::{argb, red, Glyph, Rect, Scaled};
use ooxml::fast_hash::FastMap;
use ooxml::stand_in;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Weak};
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use swash::zeno::{Angle, Format, Transform, Vector};

const MAX_GLYPHS: usize = 8 << 20;
const MAX_IMAGES: usize = 48 << 20;
/// Pictures with more pixels than this are not drawn.
pub const MAX_PIXELS: u64 = 64_000_000;

type GlyphKey = (u64, u16, u32, u8, i16);
type ImageKey = (usize, usize, i32, i32, [u32; 4], Filter);

/// Paints commands and keeps the glyphs and images already prepared.
#[derive(Default)]
pub struct Painter {
    cx: ScaleContext,
    glyphs: FastMap<GlyphKey, Glyph>,
    bits: Vec<u8>,
    /// With the bytes each one comes from, held weakly: while the entry is here, no other picture
    /// can be at the same address and be taken for it.
    images: HashMap<ImageKey, (Weak<Vec<u8>>, Option<Scaled>)>,
    usage: u64,
    /// For the text of metafiles; made when the first one is painted.
    fonts: Option<Box<crate::Fonts>>,
    /// Of the letters with a line around, made when the first one is painted.
    outlines: Option<Box<crate::letter_look::Outlines>>,
    /// Metafiles this one is inside of.
    depth: u8,
    /// The pictures of embedded objects that have to be painted first are left for another time
    /// (`ooxml::stand_in::soon`). Otherwise they are waited for.
    pub later: bool,
    /// Some were left: what was painted is not to be kept.
    pub unfinished: bool,
    /// How little the letters being painted cover, in 255ths; 0 for those that cover all, as almost always.
    faint: u8,
}

/// Formats that can be shown.
pub fn is_supported_image(b: &[u8]) -> bool {
    image::guess_format(b).is_ok_and(|f| f.reading_enabled()) || stand_in::of(b).is_some() || crate::metafile::is_metafile(b)
}
/// Width, height and file extension of an image Word can open.
pub fn image_size(b: &[u8]) -> Option<(u32, u32, &'static str)> {
    use image::ImageFormat::*;
    let e = match image::guess_format(b).ok()? {
        Png => "png",
        Jpeg => "jpg",
        Gif => "gif",
        Bmp => "bmp",
        _ => return None,
    };
    let (w, h) = crate::image_read::dimensions(b)?;
    Some((w, h, e))
}

/// Changes the colours according to the lightness of each pixel.
pub fn recolor(b: &[u8], table: &[Color; 256]) -> Option<Vec<u8>> {
    let (w, h) = image_dims(b)?;
    if w as u64 * h as u64 > MAX_PIXELS {
        return None;
    }
    let mut im = crate::image_read::decode(b)?;
    // It is for backgrounds and decorations: more detail is not noticeable and costs memory.
    if w > 1920 || h > 1920 {
        let k = 1920. / w.max(h) as f64;
        let side = |n: u32| ((n as f64 * k).round() as u32).max(1);
        im = crate::image_write::resized(im, side(w), side(h));
    }
    let mut p = im.into_rgba8();
    for q in p.pixels_mut() {
        let y = (q[0] as u32 * 54 + q[1] as u32 * 183 + q[2] as u32 * 19) >> 8;
        let c = table[y.min(255) as usize];
        (q[0], q[1], q[2]) = ((c >> 16) as u8, (c >> 8) as u8, c as u8);
    }
    crate::image_write::png_of(&p.into())
}

/// Image turned a quarter of a turn, as JPEG if it was one (photos) and PNG otherwise.
pub fn rotate_image(b: &[u8], right_side: bool) -> Option<(Vec<u8>, &'static str)> {
    turned(b, |im| if right_side { im.rotate90() } else { im.rotate270() })
}
/// Image turned over, from left to right or upside down.
pub fn flip_image(b: &[u8], upside_down: bool) -> Option<(Vec<u8>, &'static str)> {
    turned(b, |im| if upside_down { im.flipv() } else { im.fliph() })
}
fn turned(b: &[u8], how: impl FnOnce(image::DynamicImage) -> image::DynamicImage) -> Option<(Vec<u8>, &'static str)> {
    let (w, h) = image_dims(b)?;
    if w as u64 * h as u64 > MAX_PIXELS {
        return None;
    }
    let jpeg = crate::image_read::format(b) == Some(image::ImageFormat::Jpeg);
    let im = crate::image_read::decode(b)?;
    let im = how(im);
    if jpeg {
        Some((crate::image_write::jpeg_of(im.into_rgb8().into(), 92)?, "jpeg"))
    } else {
        Some((crate::image_write::png_of(&im)?, "png"))
    }
}

pub fn image_dims(b: &[u8]) -> Option<(u32, u32)> {
    crate::image_read::dimensions(b)
}

fn scale_cmd(b: &[u8], w: i32, h: i32, r: [f32; 4], look: Filter) -> Option<Scaled> {
    let (iw, ih) = image_dims(b)?;
    if iw as u64 * ih as u64 > MAX_PIXELS || iw == 0 || ih == 0 {
        return None;
    }
    let im = look.cleared(b, crate::image_read::decode(b)?);
    let k = |v: f32, n: u32| (v.clamp(0., 0.99) * n as f32) as u32;
    let (x, y) = (k(r[0], iw), k(r[1], ih));
    let (cw, ch) = ((iw - x).saturating_sub(k(r[2], iw)).max(1), (ih - y).saturating_sub(k(r[3], ih)).max(1));
    let im = if (x, y, cw, ch) == (0, 0, iw, ih) { im } else { im.crop_imm(x, y, cw, ch) };
    let (w2, h2) = (w as u32, h as u32);
    let im = if (w2, h2) == (cw, ch) { im } else { look.resized(im, w2, h2) };
    let opaque = !im.color().has_alpha();
    let px = argb(&im.into_rgba8());
    Some(Scaled { w, h, px, opaque, usage: 0 })
}

impl Painter {
    /// For what is inside a metafile.
    pub(crate) fn nested(depth: u8) -> Painter {
        Painter { depth, ..Painter::default() }
    }
    /// A metafile at its on-screen size.
    fn metafile(&mut self, b: &[u8], w: i32, h: i32, r: [f32; 4]) -> Option<Scaled> {
        let px = crate::metafile::pixels(b, self.fonts.get_or_insert_with(Default::default), w as usize, h as usize, r, self.depth)?;
        Some(Scaled { w, h, opaque: px.iter().all(|p| p >> 24 == 255), px, usage: 0 })
    }
    /// Paints with `scale` pixels per unit and the origin shifted.
    pub fn paint(&mut self, l: &mut Canvas, commands: &[Command], e: f32, dx: f32, dy: f32) {
        let base = l.depth();
        for o in commands {
            match o {
                Command::Rect { x, y, w, h, color } => l.rect(x * e + dx, y * e + dy, w * e, h * e, *color),
                Command::Overlay { x, y, w, h, color, alpha } => l.overlay(x * e + dx, y * e + dy, w * e, h * e, *color, *alpha),
                Command::Line { x0, y0, x1, y1, thickness, color, dash } => {
                    l.line((x0 * e + dx, y0 * e + dy), (x1 * e + dx, y1 * e + dy), thickness * e, *color, *dash)
                }
                Command::Polygon { points, color } => {
                    let p: Vec<_> = points.iter().map(|p| (p.0 * e + dx, p.1 * e + dy)).collect();
                    l.polygon(&p, *color)
                }
                Command::Figure(g) => self.figure(l, g, e, dx, dy),
                Command::Text { x, y, size, color, shape, rotation } => {
                    let (x, y, t) = (x * e + dx, y * e + dy, size * e);
                    let outside = *rotation == 0.
                        && (y + t < l.clip.y0 as f32
                            || y - 1.5 * t > l.clip.y1 as f32
                            || x > l.clip.x1 as f32
                            || x + (shape.width + 1.) * t < l.clip.x0 as f32);
                    if t < 1. || outside {
                        continue;
                    }
                    if shape.look.is_painted_plain() {
                        self.letters(l, shape, (x, y), t, *color, *rotation);
                    } else {
                        self.dressed(l, shape, (x, y), t, *color, *rotation);
                    }
                }
                Command::Image { x, y, w, h, data, clip } => {
                    let (x0, y0) = (red(x * e + dx), red(y * e + dy));
                    let (w, h) = (red(x * e + dx + w * e) - x0, red(y * e + dy + h * e) - y0);
                    self.image(l, data, x0, y0, w, h, *clip, Filter::default());
                }
                Command::Clip { x, y, w, h } => l.push_clip(x * e + dx, y * e + dy, w * e, h * e),
                Command::ScreenOnly(_) => {}
                Command::EndClip => {
                    if l.depth() > base {
                        l.pop_clip()
                    }
                }
            }
        }
        while l.depth() > base {
            l.pop_clip();
        }
    }

    fn letters(&mut self, l: &mut Canvas, shape: &crate::Shape, (x, y): (f32, f32), t: f32, color: Color, rotation: f32) {
        let (s, c) = rotation.to_radians().sin_cos();
        for g in &shape.glyphs {
            let (gx, gy) = (g.x * t, g.y * t);
            let px = x + gx * c - gy * s;
            let py = y - gx * s - gy * c;
            self.glyph(l, &shape.faces[g.face as usize], g.id, t, px, py, color, rotation, shape.look.stretch);
        }
    }
    /// Hollow, with a shadow or in relief.
    #[inline(never)]
    fn dressed(&mut self, l: &mut Canvas, shape: &crate::Shape, (x, y): (f32, f32), t: f32, color: Color, rotation: f32) {
        let alpha = shape.look.opacity.clamp(1, 100) as f32 / 100.;
        self.faint = if alpha < 1. { (alpha * 255.) as u8 } else { 0 };
        if let Some((d, under)) = shape.look.under(color) {
            // It is seen however small the letters are.
            let d = d.signum() * (d.abs() * t).max(1.);
            self.letters(l, shape, (x + d, y + d), t, under, rotation);
        }
        self.letters(l, shape, (x, y), t, shape.look.inside(color), rotation);
        self.faint = 0;
        let Some((color, thickness)) = shape.look.contour(color) else { return };
        let stroke = crate::Stroke { thickness: thickness * t, color, alpha, dash: crate::Dash::Solid, cap: Default::default(), join: Default::default() };
        for contours in self.outlines.get_or_insert_with(Default::default).letters(shape, (x, y), t, rotation) {
            self.figure(l, &Figure { contours, fill: None, stroke: Some(stroke) }, 1., 0., 0.);
        }
    }

    /// Draws a letter for the first time.
    #[inline(never)]
    fn new_glyph(&mut self, c: &Face, k: GlyphKey, t: f32, rotation: f32, stretch: f32) -> Glyph {
        let (_, id, _, sub, _) = k;
        if self.bits.len() > MAX_GLYPHS {
            self.bits = Vec::new();
            self.glyphs.clear();
        }
        let mut s = self.cx.builder(c.font()).size(t).hint(false).variations(c.variations()).build();
        let fonts = [
            Source::ColorOutline(0),
            Source::ColorBitmap(StrikeWith::BestFit),
            Source::Outline,
        ];
        let mut r = Render::new(&fonts);
        r.format(Format::Alpha).offset(Vector::new(sub as f32 / 4., 0.));
        if c.fake_bold {
            r.embolden(t / 40.);
        }
        let mut tr = None;
        if c.fake_italic {
            tr = Some(Transform::skew(Angle::from_degrees(12.), Angle::from_degrees(0.)));
        }
        if stretch != 1. {
            let g = Transform::scale(stretch, 1.);
            tr = Some(tr.map_or(g, |s| s.then(&g)));
        }
        if rotation != 0. {
            let g = Transform::rotation(Angle::from_degrees(rotation));
            tr = Some(tr.map_or(g, |s| s.then(&g)));
        }
        r.transform(tr);
        let m = match r.render(&mut s, id) {
            Some(im) => {
                let begin = self.bits.len();
                self.bits.extend_from_slice(&im.data);
                Glyph {
                    begin,
                    w: im.placement.width as i32,
                    h: im.placement.height as i32,
                    left: im.placement.left,
                    up: im.placement.top,
                    color: im.content == swash::scale::image::Content::Color,
                }
            }
            None => Glyph { begin: 0, w: 0, h: 0, left: 0, up: 0, color: false },
        };
        self.glyphs.insert(k, m);
        m
    }

    #[allow(clippy::too_many_arguments)]
    fn glyph(&mut self, l: &mut Canvas, c: &Arc<Face>, id: u16, t: f32, x: f32, y: f32, color: Color, rotation: f32, stretch: f32) {
        if !(x.abs() < 1e6 && y.abs() < 1e6) || t > 2000. {
            return;
        }
        let (fx, sub) = if rotation == 0. {
            let q = (x * 4.).round() as i32;
            (q.div_euclid(4), q.rem_euclid(4) as u8)
        } else {
            (x.round() as i32, 0)
        };
        // Faces are numbered from one: the rest of the key says how wide, nothing for 1.
        let wide = ((stretch.to_bits() ^ 1f32.to_bits()) as u64) << 32;
        let k = (c.key ^ wide, id, (t * 32.).round() as u32, sub, rotation as i16);
        let m = match self.glyphs.get(&k) {
            Some(m) => *m,
            None => self.new_glyph(c, k, t, rotation, stretch),
        };
        if m.w > 0 && self.faint > 0 {
            self.faint_glyph(l, &m, fx + m.left, y.round() as i32 - m.up, color);
        } else if m.w > 0 {
            l.blend_mask(&m, &self.bits[m.begin..], fx + m.left, y.round() as i32 - m.up, color);
        }
    }

    #[inline(never)]
    fn faint_glyph(&self, l: &mut Canvas, m: &Glyph, x: i32, y: i32, color: Color) {
        let n = (m.w * m.h) as usize * if m.color { 4 } else { 1 };
        let mut v = self.bits[m.begin..m.begin + n].to_vec();
        // Of a letter in colours, only how much it covers.
        for b in v.iter_mut().skip(if m.color { 3 } else { 0 }).step_by(if m.color { 4 } else { 1 }) {
            *b = (*b as u16 * self.faint as u16 / 255) as u8;
        }
        l.blend_mask(m, &v, x, y, color);
    }

    fn figure(&mut self, l: &mut Canvas, g: &Figure, e: f32, dx: f32, dy: f32) {
        let mut g2;
        let g = if (e, dx, dy) == (1., 0., 0.) {
            g
        } else {
            g2 = g.clone();
            g2.transform(&|p| (p.0 * e + dx, p.1 * e + dy));
            if let Some(Paint::Radial { radio, .. }) = &mut g2.fill {
                *radio *= e;
            }
            &g2
        };
        let c: Vec<&[(f32, f32)]> = g.contours.iter().map(|c| &c.0[..]).collect();
        let op = |a: f32| (a.clamp(0., 1.) * 256.) as u32;
        // Gradients are looked up in a table of 256 colours.
        let table = |v: &[crate::figure::GradientStop]| -> Vec<(u32, u32)> {
            (0..256).map(|i| { let (c, a) = crate::figure::color_at(v, i as f32 / 255.); (c, op(a)) }).collect()
        };
        match &g.fill {
            None => {}
            // A picture upright in its box, as fast as one with nothing to change.
            Some(Paint::Image { data, clip, m: [w, _, _, h, x, y], alpha, look }) if *alpha >= 1. && g.is_upright_picture() => {
                let (x0, y0) = (red(*x), red(*y));
                self.image(l, data, x0, y0, red(x + w) - x0, red(y + h) - y0, *clip, *look);
            }
            Some(Paint::Solid(color, alpha)) => {
                l.cover_flat(&c, false, *color, op(*alpha));
            }
            Some(Paint::Linear { a, b, stops }) => l.cover_linear(&c, &table(stops), *a, *b),
            Some(Paint::Radial { center, radio, stops }) => l.cover_radial(&c, &table(stops), *center, *radio),
            Some(Paint::Oval { m, stops }) => l.cover_oval(&c, &table(stops), m),
            Some(Paint::Rectangular { m, focus, stops }) => l.cover_rectangular(&c, &table(stops), m, focus),
            Some(Paint::Image { data, clip, m, alpha, look }) => {
                let (w, h) = (red(m[0].hypot(m[1])).max(1), red(m[2].hypot(m[3])).max(1));
                let det = m[0] * m[3] - m[1] * m[2];
                if det == 0. {
                    return;
                }
                let k = op(*alpha);
                let im = self.prepare(data, w, h, *clip, *look);
                l.cover_picture(&c, im, m, k);
            }
            Some(Paint::Tiled(t)) => {
                let m = &t.m;
                let (w, h) = (red(m[0].hypot(m[1])).max(1), red(m[2].hypot(m[3])).max(1));
                if m[0] * m[3] - m[1] * m[2] == 0. {
                    return;
                }
                let im = self.prepare(&t.data, w, h, t.clip, t.look);
                l.cover_tiled(&c, im, m, t.count, t.flips, op(t.alpha));
            }
        }
        if let Some(t) = &g.stroke {
            let k = op(t.alpha);
            // The thinnest strokes get lighter instead of thinner.
            let g2 = (t.thickness * e).max(1.);
            let v = crate::figure::stroke_outline(&g.contours, g2, t);
            let c: Vec<&[(f32, f32)]> = v.iter().map(|c| &c[..]).collect();
            l.cover_flat(&c, true, t.color, k);
        }
    }

    /// The image at its on-screen size, from the cache if it is there.
    fn prepare(&mut self, d: &Arc<Vec<u8>>, w: i32, h: i32, r: [f32; 4], look: Filter) -> Option<&Scaled> {
        if w <= 0 || h <= 0 || w > 16_000 || h > 16_000 || w as i64 * h as i64 > MAX_PIXELS as i64 {
            return None;
        }
        if stand_in::of(d).is_some() {
            let p = if self.later {
                let Some(p) = stand_in::soon(d) else {
                    self.unfinished = true;
                    static NOTHING: LazyLock<Arc<Vec<u8>>> = LazyLock::new(|| Arc::new(stand_in::NO_PICTURE.to_vec()));
                    return self.prepare(&NOTHING, w, h, [0.; 4], Filter::default());
                };
                p
            } else {
                stand_in::now(d)
            };
            return self.prepare(&p.filter(|p| stand_in::of(p).is_none())?, w, h, r, look);
        }
        self.usage += 1;
        let drawn = crate::metafile::is_metafile(d);
        // The colours of a drawing stay as they are.
        let look = if drawn { Filter::default() } else { look };
        let k = (Arc::as_ptr(d) as usize, d.len(), w, h, r.map(f32::to_bits), look);
        if !self.images.contains_key(&k) {
            let (first, then) = look.split();
            let n = if !then.is_plain() {
                // From the one without changes, which is read only once for all its looks.
                self.prepare(d, w, h, r, first).map(|i| {
                    let mut px = i.px.clone();
                    then.apply(&mut px);
                    Scaled { w: i.w, h: i.h, px, opaque: i.opaque && then.look().alpha >= 1., usage: 0 }
                })
            } else if drawn {
                self.metafile(d, w, h, r)
            } else {
                scale_cmd(d, w, h, r, first)
            };
            let new = n.as_ref().map_or(0, |n| n.px.len() * 4);
            // First those nobody has any more.
            self.images.retain(|_, i| i.0.strong_count() > 0);
            let mut total: usize = self.images.values().filter_map(|i| i.1.as_ref()).map(|i| i.px.len() * 4).sum();
            while total + new > MAX_IMAGES {
                let Some(v) = self
                    .images
                    .iter()
                    .filter_map(|(k, i)| i.1.as_ref().map(|i| (i.usage, *k, i.px.len() * 4)))
                    .min_by_key(|x| x.0)
                else {
                    break;
                };
                self.images.remove(&v.1);
                total -= v.2;
            }
            self.images.insert(k, (Arc::downgrade(d), n));
        }
        let usage = self.usage;
        self.images.get_mut(&k)?.1.as_mut().map(|i| {
            i.usage = usage;
            &*i
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn image(&mut self, l: &mut Canvas, d: &Arc<Vec<u8>>, x: i32, y: i32, w: i32, h: i32, r: [f32; 4], look: Filter) {
        let visible = l.clip.cut(Rect { x0: x, y0: y, x1: x.saturating_add(w), y1: y.saturating_add(h) });
        if visible.is_blank() || w > 16_000 || h > 16_000 || w as i64 * h as i64 > MAX_PIXELS as i64 {
            return;
        }
        match self.prepare(d, w, h, r, look) {
            Some(i) => l.blit(i, x, y),
            _ => {
                l.rect(x as f32, y as f32, w as f32, h as f32, 0xE8E8E8);
                l.line((x as f32, y as f32), ((x + w) as f32, (y + h) as f32), 1., 0xB0B0B0, Dash::Solid);
                l.line(((x + w) as f32, y as f32), (x as f32, (y + h) as f32), 1., 0xB0B0B0, Dash::Solid);
            }
        }
    }

    /// Forgets prepared images, for example when a document is closed.
    pub fn clear_images(&mut self) {
        self.images = HashMap::new();
    }
    /// Nothing is open: as it was made.
    pub fn forget_all(&mut self) {
        *self = Painter::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    #[test]
    fn rgb_bytes_and_grey() {
        assert_eq!(rgb8(&[0x112233, 0xFFA0B0C0]), [0x11, 0x22, 0x33, 0xA0, 0xB0, 0xC0]);
        let mut p = [0xFF0000, 0xFFFFFF, 0];
        greyscale(&mut p);
        assert_eq!(p, [76 * 0x010101, 0xFFFFFF, 0]);
    }
    #[test]
    fn clip_respected() {
        let mut px = vec![0u32; 100];
        let mut l = Canvas::new(&mut px, 10, 10);
        l.push_clip(2., 2., 3., 3.);
        l.rect(-5., -5., 100., 100., 7);
        l.polygon(&[(-50., -50.), (50., -50.), (50., 50.), (-50., 50.)], 9);
        l.pop_clip();
        l.pop_clip();
        assert_eq!(px.iter().filter(|p| **p != 0).count(), 9);
        assert_eq!((px[22], px[44], px[55]), (9, 9, 0));
    }
    #[test]
    fn blit_and_blend() {
        let mut px = vec![0u32; 100];
        let mut l = Canvas::new(&mut px, 10, 10);
        let src = vec![0xFF00FF; 16];
        // Half outside: only what falls inside.
        l.dump(8, 8, 4, 4, &src);
        l.mix(0, 0, 4, 4, &src, 0.5);
        l.dump(0, 0, 4, 4, &src[..3]);
        assert_eq!(px.iter().filter(|p| **p == 0xFF00FF).count(), 4);
        assert_eq!(px[99], 0xFF00FF);
        assert!(px[0] > 0x700070 && px[0] < 0x900090 && px[0] & 0xFF00 == 0, "{:X}", px[0]);
    }
    #[test]
    fn smooth_polygon() {
        let mut px = vec![0u32; 100];
        Canvas::new(&mut px, 10, 10).polygon(&[(1.5, 1.), (4., 1.), (4., 4.), (1.5, 4.)], 0xFFFFFF);
        assert!((0x70..0x90).contains(&(px[11] & 255)), "{:x}", px[11]);
        assert_eq!((px[12], px[14], px[42]), (0xFFFFFF, 0, 0));
    }
    /// A shape painted whole is the same as painted in strips too narrow to fill any stretch at once.
    #[test]
    fn wide_shapes_fill_like_narrow_ones() {
        let star: Vec<(f32, f32)> = (0..5).map(|i| (i as f32 * 144f32).to_radians().sin_cos()).map(|(s, c)| (100. + 95.3 * s, 60. - 55.7 * c)).collect();
        let shapes = [star, vec![(3.25, 2.5), (190.6, 10.1), (170.2, 110.8), (12.9, 90.3)], vec![(0., 0.), (200., 0.), (200., 120.), (0., 120.)]];
        let gradient = Paint::Linear { a: (0., 0.), b: (200., 50.), stops: vec![(0., 0xFF0000, 1.), (1., 0x00FF80, 0.4)] };
        for points in shapes {
            for fill in [Paint::Solid(0x3366CC, 1.), Paint::Solid(0xCC6633, 0.35), gradient.clone()] {
                let g = Command::Figure(Box::new(Figure { contours: vec![(points.clone(), true)], fill: Some(fill), stroke: None }));
                let draw = |step: usize| {
                    let mut px: Vec<u32> = (0..200 * 120).map(|i| i * 531 & 0xFFFFFF).collect();
                    let mut l = Canvas::new(&mut px, 200, 120);
                    for x in (0..200).step_by(step) {
                        l.push_clip(x as f32, 0., step as f32, 120.);
                        Painter::default().paint(&mut l, std::slice::from_ref(&g), 1., 0., 0.);
                        l.pop_clip();
                    }
                    px
                };
                let near = |a: u32, b: u32| [0, 8, 16].iter().all(|s| (a >> s & 255).abs_diff(b >> s & 255) <= 1);
                assert!(draw(200).iter().zip(draw(8)).all(|(a, b)| near(*a, b)));
            }
        }
    }
    #[test]
    fn extreme_values() {
        let mut px = vec![0u32; 100];
        let mut l = Canvas::new(&mut px, 10, 10);
        for v in [f32::NAN, f32::INFINITY, -1e30, 1e30, 0.] {
            l.rect(v, v, v, v, 1);
            l.line((v, 0.), (3., v), v, 1, Dash::Dashed);
            l.line((v, 1.), (3., 1.), 1., 1, Dash::Points);
            l.polygon(&[(v, 0.), (3., v), (v, v)], 1);
        }
    }
    #[test]
    fn paints_text_and_image() {
        let mut f = crate::Fonts::default();
        let c = f.find("Carlito", false, false);
        let shape = f.shape_text(&c, "Hola");
        let mut px = vec![0xFFFFFFu32; 100 * 40];
        let mut p = Painter::default();
        let mut l = Canvas::new(&mut px, 100, 40);
        p.paint(&mut l, &[Command::Text { x: 2., y: 30., size: 24., color: 0, shape, rotation: 0. }], 1., 0., 0.);
        assert!(px.iter().filter(|p| **p == 0).count() > 50);
        let mut png = vec![];
        image::RgbImage::from_pixel(4, 4, image::Rgb([255, 0, 0]))
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let mut l = Canvas::new(&mut px, 100, 40);
        let im = |d: Vec<u8>| Command::Image { x: 0., y: 0., w: 10., h: 10., data: Arc::new(d), clip: [0.; 4] };
        p.paint(&mut l, &[im(png), im(vec![1, 2, 3])], 2., 40., 0.);
        assert!(px[45 + 500] != 0xFFFFFF);
    }
    /// The line around a figure grows and shrinks with it: in a thumbnail it covered all of it.
    #[test]
    fn the_line_of_a_figure_is_scaled() {
        let square = Figure {
            contours: vec![(vec![(10., 10.), (90., 10.), (90., 90.), (10., 90.)], true)],
            fill: None,
            stroke: Some(crate::Stroke { thickness: 8., color: 0, alpha: 1., dash: crate::Dash::Solid, cap: Default::default(), join: Default::default() }),
        };
        let dark = |e: f32| {
            let n = (100. * e) as usize;
            let mut px = vec![0xFFFFFFu32; n * n];
            Painter::default().paint(&mut Canvas::new(&mut px, n, n), &[Command::Figure(Box::new(square.clone()))], e, 0., 0.);
            px.iter().filter(|p| **p == 0).count() as f32 / (e * e)
        };
        assert!([0.5, 2.].iter().all(|e| (dark(*e) - 2560.).abs() < 30.), "{} {}", dark(0.5), dark(2.));
    }
    /// Pictures that go and others that come, all of one size: in a long session one of them ends up
    /// where another was.
    #[test]
    fn a_picture_is_not_taken_for_one_that_is_gone() {
        let mut p = Painter::default();
        for i in 0..200u8 {
            let mut bmp = b"BM".to_vec();
            for n in [58u32, 0, 54, 40, 1, 1, 24 << 16 | 1, 0, 0, 0, 0, 0, 0] {
                bmp.extend(n.to_le_bytes());
            }
            bmp.extend([0, 0, i, 0]);
            let mut px = vec![0u32; 4];
            let c = [Command::Image { x: 0., y: 0., w: 2., h: 2., data: Arc::new(bmp), clip: [0.; 4] }];
            p.paint(&mut Canvas::new(&mut px, 2, 2), &c, 1., 0., 0.);
            assert_eq!(px[0] & 0xFFFFFF, (i as u32) << 16);
        }
        assert_eq!(p.images.len(), 1, "those that are gone are let go");
    }
    #[test]
    fn looks_of_one_picture_are_painted_once_each() {
        use ooxml::picture::{Look, Tone};
        let d = Arc::new(crate::image_write::png(&[200, 100, 50].repeat(100), 10, 10, image::ExtendedColorType::Rgb8).unwrap());
        let of = |look: Look, x: f32| crate::look::command([x, 0., 10., 10.], d.clone(), [0.; 4], look.into());
        let grey = Look { tone: Tone::Grey, ..Look::default() };
        let half = Look { alpha: 0.5, ..Look::default() };
        let v = [of(Look::default(), 0.), of(grey, 10.), of(half, 20.), of(grey, 30.)];
        let mut px = vec![0xFFFFFFu32; 40 * 10];
        let mut p = Painter::default();
        for _ in 0..2 {
            px.fill(0xFFFFFF);
            p.paint(&mut Canvas::new(&mut px, 40, 10), &v, 1., 0., 0.);
        }
        let y = (200 * 76 + 100 * 151 + 50 * 29) / 256 * 0x010101;
        assert_eq!([px[5] & 0xFFFFFF, px[15] & 0xFFFFFF, px[35] & 0xFFFFFF], [0xC86432, y, y]);
        assert!((px[25] & 255).abs_diff(152) < 3, "half of it over white: {:06x}", px[25]);
        assert_eq!(p.images.len(), 3, "the same ones serve the second time");
    }
    #[test]
    fn what_stands_for_an_object_can_wait() {
        const DATA: &[u8] = b"PK-the object";
        let red = |b: &[u8], _| (b == DATA).then(|| crate::image_write::png(&[255, 0, 0].repeat(4), 2, 2, image::ExtendedColorType::Rgb8).unwrap());
        stand_in::PAINT.get_or_init(|| red);
        let mut q = ooxml::Package::new(&[("[Content_Types].xml", "<Types/>")]);
        q.set("word/embeddings/a.xlsx", DATA.to_vec());
        stand_in::open(1, &Arc::new(q.write().unwrap()), &|| false);
        let d = Arc::new(stand_in::marked(b"VCLMTF", &stand_in::Key::new(stand_in::content(DATA), (10., 10.))));
        let c = [Command::Image { x: 0., y: 0., w: 10., h: 10., data: d, clip: [0.; 4] }];
        let mut px = vec![0xFFFFFFu32; 100];
        let mut p = Painter { later: true, ..Painter::default() };
        p.paint(&mut Canvas::new(&mut px, 10, 10), &c, 1., 0., 0.);
        assert!(p.unfinished);
        // Other programs have to read it too.
        let dot = image::load_from_memory(stand_in::NO_PICTURE).unwrap().to_rgba8();
        assert_eq!((dot.dimensions(), dot.into_raw()), ((1, 1), vec![0; 4]));
        assert_eq!(px.iter().map(|p| p & 0xFFFFFF).min(), Some(0xFFFFFF), "nothing, not even a cross");
        // Whoever exports waits.
        Painter::default().paint(&mut Canvas::new(&mut px, 10, 10), &c, 1., 0., 0.);
        assert_eq!(px[55] & 0xFFFFFF, 0xFF0000);
        px.fill(0xFFFFFF);
        p.unfinished = false;
        p.paint(&mut Canvas::new(&mut px, 10, 10), &c, 1., 0., 0.);
        assert!(!p.unfinished && px[55] & 0xFFFFFF == 0xFF0000);
        stand_in::close(1);
    }
}

#[cfg(test)]
mod rotate_tests {
    #[test]
    fn rotate_swaps_width_and_height() {
        let im = image::RgbImage::from_fn(30, 10, |x, _| image::Rgb([x as u8 * 8, 0, 0]));
        let mut b = vec![];
        image::DynamicImage::ImageRgb8(im).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
        let (g, ext) = super::rotate_image(&b, true).unwrap();
        assert_eq!((super::image_dims(&g), ext), (Some((10, 30)), "png"));
        assert!(super::rotate_image(b"nada", false).is_none());
    }
}
