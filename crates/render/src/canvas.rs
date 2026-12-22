//! CPU painting onto 0x00RRGGBB pixels.
use crate::look::Filter;
use crate::{Face, Color, Figure, Command, Dash, Paint};
use std::collections::HashMap;
use std::sync::Arc;
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use swash::zeno::{Angle, Format, Transform, Vector};

const MAX_GLYPHS: usize = 8 << 20;
const MAX_IMAGES: usize = 48 << 20;
/// Pictures with more pixels than this are not drawn.
pub const MAX_PIXELS: u64 = 64_000_000;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
}
impl Rect {
    fn cut(self, o: Rect) -> Rect {
        Rect { x0: self.x0.max(o.x0), y0: self.y0.max(o.y0), x1: self.x1.min(o.x1), y1: self.y1.min(o.y1) }
    }
    fn is_blank(self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }
}

pub struct Canvas<'a> {
    px: &'a mut [u32],
    pub width: usize,
    pub height: usize,
    clip: Rect,
    stack: Vec<Rect>,
    /// Reused between shapes of the same frame.
    cover_buf: Vec<f32>,
}

#[inline]
fn blend(d: u32, s: u32, a: u32) -> u32 {
    // a: 0..=255, mapped to 0..=256
    let a = a + (a >> 7);
    let i = 256 - a;
    let rb = ((d & 0xFF00FF) * i + (s & 0xFF00FF) * a) >> 8 & 0xFF00FF;
    let g = ((d & 0x00FF00) * i + (s & 0x00FF00) * a) >> 8 & 0x00FF00;
    rb | g
}
fn red(v: f32) -> i32 {
    v.round().clamp(-1e6, 1e6) as i32
}

/// A side of a shape: top, bottom, x at the top, slope and direction.
type Edge = (f32, f32, f32, f32, i32);
/// The sides that cross some row, from top to bottom, and the rows there are to paint.
#[inline(never)]
fn edges(c: &[&[(f32, f32)]], r: Rect) -> Option<(Vec<Edge>, i32, i32)> {
    let (mut y0, mut y1) = (f32::MAX, f32::MIN);
    let mut sides: Vec<Edge> = vec![];
    for p in c {
        if p.len() < 3 {
            continue;
        }
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            if ![a.0, a.1, b.0, b.1].iter().all(|v| v.is_finite()) {
                return None;
            }
            if a.1 == b.1 {
                continue;
            }
            let (u, v, s) = if a.1 < b.1 { (a, b, 1) } else { (b, a, -1) };
            sides.push((u.1, v.1, u.0, (v.0 - u.0) / (v.1 - u.1), s));
            y0 = y0.min(u.1);
            y1 = y1.max(v.1);
        }
    }
    let y0 = (y0.floor().max(r.y0 as f32)) as i32;
    let y1 = (y1.ceil().min(r.y1 as f32)) as i32;
    if r.is_blank() || y0 >= y1 {
        return None;
    }
    sides.sort_by(|a, b| a.0.total_cmp(&b.0));
    Some((sides, y0, y1))
}
/// A covered stretch of one of the lines of a row: where it begins and ends, and in which pixels.
struct Run {
    a: f32,
    b: f32,
    i: usize,
    j: usize,
    line: i32,
}
/// There are few of them, and each line already has its own in order.
#[inline(never)]
fn left_to_right(v: &mut [Run]) {
    if v.len() > 32 {
        v.sort_by_key(|q| q.i);
        return;
    }
    for k in 1..v.len() {
        let mut k = k;
        while k > 0 && v[k - 1].i > v[k].i {
            v.swap(k - 1, k);
            k -= 1;
        }
    }
}
/// Where a row crosses the sides, from left to right. There are nearly always two.
#[inline]
fn in_order(xs: &mut [(f32, i32)]) {
    #[inline(never)]
    fn many(xs: &mut [(f32, i32)]) {
        xs.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    match xs {
        [] | [_] => {}
        [a, b] => {
            if a.0.total_cmp(&b.0).is_gt() {
                std::mem::swap(a, b);
            }
        }
        _ => many(xs),
    }
}

impl<'a> Canvas<'a> {
    pub fn new(px: &'a mut [u32], width: usize, height: usize) -> Canvas<'a> {
        assert!(px.len() >= width * height);
        let clip = Rect { x0: 0, y0: 0, x1: width as i32, y1: height as i32 };
        Canvas { px, width, height, clip, stack: vec![], cover_buf: vec![] }
    }
    /// The pixels, and the clip as left, top, right and bottom.
    pub(crate) fn raw(&mut self) -> (&mut [u32], [i32; 4]) {
        (&mut *self.px, [self.clip.x0, self.clip.y0, self.clip.x1, self.clip.y1])
    }
    fn row(&mut self, y: i32, x0: i32, x1: i32) -> &mut [u32] {
        let b = y as usize * self.width;
        &mut self.px[b + x0 as usize..b + x1 as usize]
    }
    pub fn push_clip(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.stack.push(self.clip);
        self.clip = self.clip.cut(Rect { x0: red(x), y0: red(y), x1: red(x + w), y1: red(y + h) });
    }
    pub fn pop_clip(&mut self) {
        if let Some(r) = self.stack.pop() {
            self.clip = r;
        }
    }
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        let c = self.clip.cut(Rect { x0: red(x), y0: red(y), x1: red(x + w), y1: red(y + h) });
        if c.is_blank() {
            return;
        }
        for y in c.y0..c.y1 {
            self.row(y, c.x0, c.x1).fill(color);
        }
    }
    pub fn overlay(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color, alpha: f32) {
        let c = self.clip.cut(Rect { x0: red(x), y0: red(y), x1: red(x + w), y1: red(y + h) });
        if c.is_blank() {
            return;
        }
        let a = (alpha.clamp(0., 1.) * 255.) as u32;
        for y in c.y0..c.y1 {
            for p in self.row(y, c.x0, c.x1) {
                *p = blend(*p, color, a);
            }
        }
    }
    /// Copies an already drawn image of `w`×`h` points with its corner at (x, y).
    pub fn dump(&mut self, x: i32, y: i32, w: usize, h: usize, src: &[u32]) {
        self.mix(x, y, w, h, src, 1.);
    }
    /// The same, over what is there with opacity `alpha`: this is how two images are blended.
    pub fn mix(&mut self, x: i32, y: i32, w: usize, h: usize, src: &[u32], alpha: f32) {
        if src.len() < w * h || w > i32::MAX as usize || h > i32::MAX as usize {
            return;
        }
        let c = self.clip.cut(Rect { x0: x, y0: y, x1: x.saturating_add(w as i32), y1: y.saturating_add(h as i32) });
        if c.is_blank() || alpha <= 0. {
            return;
        }
        let a = (alpha.min(1.) * 255.) as u32;
        for yy in c.y0..c.y1 {
            let o = (yy - y) as usize * w + (c.x0 - x) as usize;
            let s = &src[o..o + (c.x1 - c.x0) as usize];
            let d = self.row(yy, c.x0, c.x1);
            if a >= 255 {
                d.copy_from_slice(s);
            } else {
                d.iter_mut().zip(s).for_each(|(d, s)| *d = blend(*d, *s, a));
            }
        }
    }
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), thickness: f32, color: Color, p: Dash) {
        let g = thickness.max(1.).round();
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let chunk = match p {
            Dash::Solid => 0.,
            Dash::Points => g.max(1.),
            Dash::Dashed | Dash::Pattern(_) => g * 3.,
        };
        if dx == 0. || dy == 0. {
            // Lines aligned with the pixels: sharp.
            let d = (g / 2.).floor();
            let h = dy == 0.;
            let (i, f) = if h { (a.0.min(b.0), a.0.max(b.0)) } else { (a.1.min(b.1), a.1.max(b.1)) };
            let mut put = |i: f32, f: f32| {
                if h {
                    self.rect(i.round(), a.1.round() - d, f.round() - i.round(), g, color)
                } else {
                    self.rect(a.0.round() - d, i.round(), g, f.round() - i.round(), color)
                }
            };
            if chunk == 0. {
                put(i, f + 1.);
            } else {
                // Only what falls on screen, so huge lines are not walked.
                let lim = self.clip;
                let (lo, hi) = if h { (lim.x0, lim.x1) } else { (lim.y0, lim.y1) };
                let mut k = i + ((lo as f32 - i) / (chunk * 2.)).floor().max(0.) * chunk * 2.;
                let f = f.min(hi as f32);
                while k < f {
                    let end = (k + chunk).min(f);
                    if h {
                        self.rect(k.round(), a.1.round() - d, end.round() - k.round(), g, color)
                    } else {
                        self.rect(a.0.round() - d, k.round(), g, end.round() - k.round(), color)
                    }
                    k += chunk * 2.;
                }
            }
            return;
        }
        let l = dx.hypot(dy);
        if !l.is_finite() || l > 1e5 {
            return;
        }
        let (nx, ny) = (-dy / l * thickness.max(1.) / 2., dx / l * thickness.max(1.) / 2.);
        let mut run = |t0: f32, t1: f32| {
            let p = |t: f32| (a.0 + dx * t, a.1 + dy * t);
            let (p, q) = (p(t0), p(t1));
            self.polygon(&[(p.0 + nx, p.1 + ny), (q.0 + nx, q.1 + ny), (q.0 - nx, q.1 - ny), (p.0 - nx, p.1 - ny)], color);
        };
        if chunk == 0. {
            run(0., 1.);
        } else {
            let mut k = 0.;
            while k < l {
                run(k / l, ((k + chunk) / l).min(1.));
                k += chunk * 2.;
            }
        }
    }
    /// Antialiased fill: 4 scanlines per pixel and exact horizontal coverage.
    pub fn polygon(&mut self, p: &[(f32, f32)], color: Color) {
        self.cover_flat(&[p], false, color, 256);
    }
    /// Fills with one colour, at `k` of 256.
    fn cover_flat(&mut self, c: &[&[(f32, f32)]], nonzero: bool, color: Color, k: u32) {
        let put = |_, _, d: &mut u32, a: u32| *d = blend(*d, color, a * k >> 8);
        let whole = 255 * k >> 8;
        self.cover_runs(c, nonzero, put, |_, _, d| {
            if whole == 255 {
                d.fill(color & 0xFFFFFF)
            } else {
                d.iter_mut().for_each(|d| *d = blend(*d, color, whole))
            }
        });
    }
    /// Walks the covered pixels. With `nonzero`, overlaps do not leave holes.
    fn cover(&mut self, c: &[&[(f32, f32)]], nonzero: bool, put: impl Fn(i32, i32, &mut u32, u32)) {
        self.cover_runs(c, nonzero, &put, |x, y, d| d.iter_mut().enumerate().for_each(|(k, d)| put(x + k as i32, y, d, 255)));
    }
    /// The same, with the pixels inside a row that are wholly covered given to `fill` all at once:
    /// in a big shape they are nearly all.
    fn cover_runs(&mut self, c: &[&[(f32, f32)]], nonzero: bool, put: impl Fn(i32, i32, &mut u32, u32), fill: impl Fn(i32, i32, &mut [u32])) {
        const S: i32 = 4;
        let r = self.clip;
        let Some((sides, y0, y1)) = edges(c, r) else { return };
        let n = (r.x1 - r.x0) as usize;
        // Coverage of one row, as wide as the clip: only the touched stretch is cleared after
        // each row, not the whole width (small shapes on a wide window cost a lot otherwise).
        let mut cover_buf = std::mem::take(&mut self.cover_buf);
        cover_buf.clear();
        cover_buf.resize(n + 1, 0.);
        let mut xs: Vec<(f32, i32)> = vec![];
        let mut runs: Vec<Run> = vec![];
        let (mut active, mut next): (Vec<usize>, usize) = (vec![], 0);
        for y in y0..y1 {
            while next < sides.len() && sides[next].0 < (y + 1) as f32 {
                active.push(next);
                next += 1;
            }
            active.retain(|i| sides[*i].1 > y as f32);
            if active.is_empty() {
                continue;
            }
            runs.clear();
            for s in 0..S {
                let yy = y as f32 + (s as f32 + 0.5) / S as f32;
                xs.clear();
                xs.extend(active.iter().map(|i| &sides[*i]).filter(|l| l.0 <= yy && l.1 > yy).map(|l| (l.2 + (yy - l.0) * l.3, l.4)));
                in_order(&mut xs);
                let (mut turns, mut from) = (0, 0f32);
                for (x, d) in &xs {
                    let before = turns != 0;
                    turns = if nonzero { turns + d } else { 1 - turns };
                    if !before {
                        from = *x;
                        continue;
                    }
                    if turns != 0 {
                        continue;
                    }
                    let a = (from - r.x0 as f32).clamp(0., n as f32);
                    let b = (x - r.x0 as f32).clamp(0., n as f32);
                    if b > a {
                        runs.push(Run { a, b, i: (a as usize).min(n - 1), j: (b as usize).min(n - 1), line: s });
                    }
                }
            }
            left_to_right(&mut runs);
            let x0 = r.x0;
            let mut rest = &runs[..];
            while let Some(first) = rest.first() {
                // The runs that touch each other, and what is inside all of them if there is one in each line.
                let (mut end, mut count, mut lines) = (first.j + 1, 0, 0);
                let (mut in0, mut in1) = (0, n);
                while let Some(q) = rest.get(count).filter(|q| q.i < end) {
                    end = end.max(q.j + 1);
                    lines |= 1 << q.line;
                    (in0, in1) = (in0.max(q.i + 1), in1.min(q.j));
                    count += 1;
                }
                let begin = first.i;
                // Without a stretch worth filling apart, it is empty and at the end.
                let whole = count == S as usize && lines == (1 << S) - 1 && in1 >= in0 + 8;
                let (in0, in1) = if whole { (in0, in1) } else { (end, end) };
                for q in &rest[..count] {
                    if q.i >= q.j {
                        cover_buf[q.i] += q.b - q.a;
                    } else {
                        cover_buf[q.i] += (q.i + 1) as f32 - q.a;
                        cover_buf[q.i + 1..q.j.min(in0)].iter_mut().for_each(|c| *c += 1.);
                        if in1 < q.j {
                            cover_buf[in1..q.j].iter_mut().for_each(|c| *c += 1.);
                        }
                        cover_buf[q.j] += q.b - q.j as f32;
                    }
                }
                rest = &rest[count..];
                for (from, to) in [(begin, in0), (in1, end)] {
                    if from >= to {
                        continue;
                    }
                    let f = self.row(y, x0 + from as i32, x0 + to as i32);
                    for (k, (d, c)) in f.iter_mut().zip(&cover_buf[from..to]).enumerate() {
                        let a = (c * 255. / S as f32).min(255.) as u32;
                        if a > 0 {
                            put(x0 + (from + k) as i32, y, d, a);
                        }
                    }
                    cover_buf[from..to].fill(0.);
                }
                if in0 < in1 {
                    fill(x0 + in0 as i32, y, self.row(y, x0 + in0 as i32, x0 + in1 as i32));
                }
            }
        }
        self.cover_buf = cover_buf;
    }
    fn blend_mask(&mut self, g: &Map, m: &[u8], x: i32, y: i32, color: Color) {
        let c = self.clip.cut(Rect { x0: x, y0: y, x1: x + g.w, y1: y + g.h });
        if c.is_blank() {
            return;
        }
        for yy in c.y0..c.y1 {
            let i = ((yy - y) * g.w + c.x0 - x) as usize;
            let d = self.row(yy, c.x0, c.x1);
            if g.color {
                for (k, p) in d.iter_mut().enumerate() {
                    let q = &m[(i + k) * 4..(i + k) * 4 + 4];
                    let s = (q[0] as u32) << 16 | (q[1] as u32) << 8 | q[2] as u32;
                    *p = blend(*p, s, q[3] as u32);
                }
            } else {
                for (p, a) in d.iter_mut().zip(&m[i..]) {
                    match *a {
                        0 => {}
                        255 => *p = color,
                        a => *p = blend(*p, color, a as u32),
                    }
                }
            }
        }
    }
    fn blit(&mut self, im: &Scaled, x: i32, y: i32) {
        let c = self.clip.cut(Rect { x0: x, y0: y, x1: x + im.w, y1: y + im.h });
        if c.is_blank() {
            return;
        }
        for yy in c.y0..c.y1 {
            let i = ((yy - y) * im.w + c.x0 - x) as usize;
            let d = self.row(yy, c.x0, c.x1);
            let s = &im.px[i..i + d.len()];
            if im.opaque {
                for (p, s) in d.iter_mut().zip(s) {
                    *p = s & 0xFFFFFF;
                }
            } else {
                for (p, s) in d.iter_mut().zip(s) {
                    *p = blend(*p, s & 0xFFFFFF, s >> 24);
                }
            }
        }
    }
}

struct Map {
    begin: usize,
    w: i32,
    h: i32,
    left: i32,
    up: i32,
    color: bool,
}
struct Scaled {
    w: i32,
    h: i32,
    /// 0xAARRGGBB
    px: Vec<u32>,
    opaque: bool,
    usage: u64,
}
type GlyphKey = (u64, u16, u32, u8, i16);
type ImageKey = (usize, usize, i32, i32, [u32; 4], Filter);

/// Paints commands and keeps the glyphs and images already prepared.
#[derive(Default)]
pub struct Painter {
    cx: ScaleContext,
    glyphs: HashMap<GlyphKey, Map>,
    bits: Vec<u8>,
    images: HashMap<ImageKey, Option<Scaled>>,
    usage: u64,
    /// For the text of metafiles; made when the first one is painted.
    fonts: Option<Box<crate::Fonts>>,
    /// Metafiles this one is inside of.
    depth: u8,
}

/// Formats that can be shown.
pub fn is_supported_image(b: &[u8]) -> bool {
    image::guess_format(b).is_ok_and(|f| f.reading_enabled()) || crate::metafile::is_metafile(b)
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

/// The pixels (0xRRGGBB) as RGB bytes, to encode them. Here and not inlined where it is used:
/// the interface is built for size, and this loop wants vector instructions.
#[inline(never)]
pub fn rgb8(px: &[u32]) -> Vec<u8> {
    let mut o = vec![0u8; px.len() * 3];
    for (d, p) in o.chunks_exact_mut(3).zip(px) {
        d.copy_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
    }
    o
}

/// The pixels in shades of grey, with the weights of the eye.
#[inline(never)]
pub fn greyscale(px: &mut [u32]) {
    px.iter_mut().for_each(|c| *c = ((*c >> 16 & 255) * 299 + (*c >> 8 & 255) * 587 + (*c & 255) * 114) / 1000 * 0x010101);
}

pub fn image_dims(b: &[u8]) -> Option<(u32, u32)> {
    crate::image_read::dimensions(b)
}

fn scale_cmd(b: &[u8], w: i32, h: i32, r: [f32; 4]) -> Option<Scaled> {
    let (iw, ih) = image_dims(b)?;
    if iw as u64 * ih as u64 > MAX_PIXELS || iw == 0 || ih == 0 {
        return None;
    }
    let im = crate::image_read::decode(b)?;
    let k = |v: f32, n: u32| (v.clamp(0., 0.99) * n as f32) as u32;
    let (x, y) = (k(r[0], iw), k(r[1], ih));
    let (cw, ch) = ((iw - x).saturating_sub(k(r[2], iw)).max(1), (ih - y).saturating_sub(k(r[3], ih)).max(1));
    let im = if (x, y, cw, ch) == (0, 0, iw, ih) { im } else { im.crop_imm(x, y, cw, ch) };
    let (w2, h2) = (w as u32, h as u32);
    let im = if (w2, h2) == (cw, ch) { im } else { crate::image_write::resized(im, w2, h2) };
    let opaque = !im.color().has_alpha();
    let px = im.into_rgba8().pixels().map(|p| u32::from_be_bytes([p[3], p[0], p[1], p[2]])).collect();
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
        let base = l.stack.len();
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
                    let (s, c) = rotation.to_radians().sin_cos();
                    for g in &shape.glyphs {
                        let (gx, gy) = (g.x * t, g.y * t);
                        let px = x + gx * c - gy * s;
                        let py = y - gx * s - gy * c;
                        self.glyph(l, &shape.faces[g.face as usize], g.id, t, px, py, *color, *rotation);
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
                    if l.stack.len() > base {
                        l.pop_clip()
                    }
                }
            }
        }
        while l.stack.len() > base {
            l.pop_clip();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn glyph(&mut self, l: &mut Canvas, c: &Arc<Face>, id: u16, t: f32, x: f32, y: f32, color: Color, rotation: f32) {
        if !(x.abs() < 1e6 && y.abs() < 1e6) || t > 2000. {
            return;
        }
        let (fx, sub) = if rotation == 0. {
            let q = (x * 4.).round() as i32;
            (q.div_euclid(4), q.rem_euclid(4) as u8)
        } else {
            (x.round() as i32, 0)
        };
        let k = (c.key, id, (t * 32.).round() as u32, sub, rotation as i16);
        if !self.glyphs.contains_key(&k) {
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
            if rotation != 0. {
                let g = Transform::rotation(Angle::from_degrees(rotation));
                tr = Some(tr.map_or(g, |s| s.then(&g)));
            }
            r.transform(tr);
            let m = match r.render(&mut s, id) {
                Some(im) => {
                    let begin = self.bits.len();
                    self.bits.extend_from_slice(&im.data);
                    Map {
                        begin,
                        w: im.placement.width as i32,
                        h: im.placement.height as i32,
                        left: im.placement.left,
                        up: im.placement.top,
                        color: im.content == swash::scale::image::Content::Color,
                    }
                }
                None => Map { begin: 0, w: 0, h: 0, left: 0, up: 0, color: false },
            };
            self.glyphs.insert(k, m);
        }
        let m = &self.glyphs[&k];
        if m.w > 0 {
            l.blend_mask(m, &self.bits[m.begin..], fx + m.left, y.round() as i32 - m.up, color);
        }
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
            Some(Paint::Linear { a, b, stops }) => {
                let t = table(stops);
                let (vx, vy) = (b.0 - a.0, b.1 - a.1);
                let q = 255. / (vx * vx + vy * vy).max(1e-6);
                l.cover(&c, false, |x, y, d, cover_buf| {
                    let k = ((x as f32 + 0.5 - a.0) * vx + (y as f32 + 0.5 - a.1) * vy) * q;
                    let (c, a) = t[k.clamp(0., 255.) as usize];
                    *d = blend(*d, c, cover_buf * a >> 8);
                });
            }
            Some(Paint::Radial { center, radio, stops }) => {
                let t = table(stops);
                let q = 255. / radio.max(1e-3);
                l.cover(&c, false, |x, y, d, cover_buf| {
                    let k = (x as f32 + 0.5 - center.0).hypot(y as f32 + 0.5 - center.1) * q;
                    let (c, a) = t[k.clamp(0., 255.) as usize];
                    *d = blend(*d, c, cover_buf * a >> 8);
                });
            }
            Some(Paint::Image { data, clip, m, alpha, look }) => {
                let (w, h) = (red(m[0].hypot(m[1])).max(1), red(m[2].hypot(m[3])).max(1));
                let det = m[0] * m[3] - m[1] * m[2];
                if det == 0. {
                    return;
                }
                let k = op(*alpha);
                let im = self.prepare(data, w, h, *clip, *look);
                l.cover(&c, false, |x, y, d, cover_buf| {
                    let Some(im) = im else {
                        *d = blend(*d, 0xE8E8E8, cover_buf);
                        return;
                    };
                    let (px, py) = (x as f32 + 0.5 - m[4], y as f32 + 0.5 - m[5]);
                    let u = (px * m[3] - py * m[2]) / det;
                    let v = (py * m[0] - px * m[1]) / det;
                    if !(-0.02..=1.02).contains(&u) || !(-0.02..=1.02).contains(&v) {
                        return;
                    }
                    let (i, j) = (((u * im.w as f32) as i32).clamp(0, im.w - 1), ((v * im.h as f32) as i32).clamp(0, im.h - 1));
                    let s = im.px[(j * im.w + i) as usize];
                    let a = if im.opaque { 255 } else { s >> 24 };
                    *d = blend(*d, s & 0xFFFFFF, (cover_buf * a / 255) * k >> 8);
                });
            }
        }
        if let Some(t) = &g.stroke {
            let k = op(t.alpha);
            // The thinnest strokes get lighter instead of thinner.
            let g2 = t.thickness.max(1.);
            let v = crate::figure::stroke_outline(&g.contours, g2, t.dash);
            let c: Vec<&[(f32, f32)]> = v.iter().map(|c| &c[..]).collect();
            l.cover_flat(&c, true, t.color, k);
        }
    }

    /// The image at its on-screen size, from the cache if it is there.
    fn prepare(&mut self, d: &Arc<Vec<u8>>, w: i32, h: i32, r: [f32; 4], look: Filter) -> Option<&Scaled> {
        if w <= 0 || h <= 0 || w > 16_000 || h > 16_000 || w as i64 * h as i64 > MAX_PIXELS as i64 {
            return None;
        }
        self.usage += 1;
        let drawn = crate::metafile::is_metafile(d);
        // The colours of a drawing stay as they are.
        let look = if drawn { Filter::default() } else { look };
        let k = (Arc::as_ptr(d) as usize, d.len(), w, h, r.map(f32::to_bits), look);
        if !self.images.contains_key(&k) {
            let n = if !look.is_plain() {
                // From the one without changes, which is read only once for all its looks.
                self.prepare(d, w, h, r, Filter::default()).map(|i| {
                    let mut px = i.px.clone();
                    look.apply(&mut px);
                    Scaled { w: i.w, h: i.h, px, opaque: i.opaque && look.look().alpha >= 1., usage: 0 }
                })
            } else if drawn {
                self.metafile(d, w, h, r)
            } else {
                scale_cmd(d, w, h, r)
            };
            let new = n.as_ref().map_or(0, |n| n.px.len() * 4);
            let mut total: usize = self.images.values().flatten().map(|i| i.px.len() * 4).sum();
            while total + new > MAX_IMAGES {
                let Some(v) = self
                    .images
                    .iter()
                    .filter_map(|(k, i)| i.as_ref().map(|i| (i.usage, *k, i.px.len() * 4)))
                    .min_by_key(|x| x.0)
                else {
                    break;
                };
                self.images.remove(&v.1);
                total -= v.2;
            }
            self.images.insert(k, n);
        }
        let usage = self.usage;
        self.images.get_mut(&k)?.as_mut().map(|i| {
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
        let y = (200 * 54 + 100 * 183 + 50 * 19) / 256 * 0x010101;
        assert_eq!([px[5] & 0xFFFFFF, px[15] & 0xFFFFFF, px[35] & 0xFFFFFF], [0xC86432, y, y]);
        assert!((px[25] & 255).abs_diff(152) < 3, "half of it over white: {:06x}", px[25]);
        assert_eq!(p.images.len(), 3, "the same ones serve the second time");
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
