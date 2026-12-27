//! Everything that goes pixel by pixel. The crates that say what to draw are built for size; this one
//! is built for speed and has almost nothing else, and none of what it offers is generic: generic code
//! is built where it is used, with the settings of that crate.
pub mod blur;
pub mod cut_out;
pub mod film;
mod resize;
pub mod sprite;
mod write;
pub use resize::{resized, resized_rgba};
pub use write::{fast_png, jpeg, jpeg_of, png, png_of, png_with};

/// 0xRRGGBB.
pub type Color = u32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dash {
    Solid,
    Points,
    Dashed,
    /// Any other: how long each dash and each gap are, in widths of the line.
    Pattern(&'static [u8]),
    /// One dash and one gap of any length, in hundredths of the width of the line. Only in the outline
    /// of a figure: a line on its own has the usual dashes.
    Own(u16, u16),
}
impl Dash {
    /// By its DrawingML name (`prstDash`).
    pub fn preset(name: &str) -> Dash {
        match name {
            "solid" => Dash::Solid,
            "dot" | "sysDot" => Dash::Points,
            "lgDash" => Dash::Pattern(&[8, 3]),
            "dashDot" => Dash::Pattern(&[4, 3, 1, 3]),
            "lgDashDot" => Dash::Pattern(&[8, 3, 1, 3]),
            "lgDashDotDot" => Dash::Pattern(&[8, 3, 1, 3, 1, 3]),
            "sysDash" => Dash::Pattern(&[3, 1]),
            "sysDashDot" => Dash::Pattern(&[3, 1, 1, 1]),
            "sysDashDotDot" => Dash::Pattern(&[3, 1, 1, 1, 1, 1]),
            _ => Dash::Dashed,
        }
    }
    /// How long each dash and each gap of a straight line are, in widths of it. None if it has no gaps.
    pub fn rhythm(self) -> Option<&'static [u8]> {
        match self {
            Dash::Solid => None,
            Dash::Points => Some(&[1, 1]),
            Dash::Dashed | Dash::Own(..) => Some(&[3, 3]),
            Dash::Pattern(v) => Some(v).filter(|v| v.iter().any(|k| *k > 0)),
        }
    }
}
/// The dashes of a line that goes from `i` to `f`; of those before `lo`, only the nearest ones.
fn dashes(v: &'static [u8], g: f32, (i, f): (f32, f32), lo: f32) -> impl Iterator<Item = (f32, f32)> {
    let (g, i, f, lo) = (g as f64, i as f64, f as f64, lo as f64);
    let period = v.iter().map(|k| *k as f64 * g).sum::<f64>();
    let mut k = i + ((lo - i) / period).floor().max(0.) * period;
    if k < lo - 2. * period && i < lo {
        // It begins so far away that where its dashes fall is lost.
        k = lo;
    }
    v.chunks(2).cycle().map_while(move |p| {
        let (start, end) = (k, (k + p[0] as f64 * g).min(f));
        k += p.iter().map(|x| *x as f64 * g).sum::<f64>();
        (start < f).then_some((start as f32, end as f32))
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}
impl Rect {
    pub fn cut(self, o: Rect) -> Rect {
        Rect { x0: self.x0.max(o.x0), y0: self.y0.max(o.y0), x1: self.x1.min(o.x1), y1: self.y1.min(o.y1) }
    }
    pub fn is_blank(self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }
}

pub struct Canvas<'a> {
    px: &'a mut [u32],
    pub width: usize,
    pub height: usize,
    pub clip: Rect,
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
/// `blend` of one colour over many pixels. Channel by channel in sixteen bits, which every
/// processor can do eight at a time; the products of 32 bits are not in the oldest ones.
#[inline(never)]
fn blend_all(d: &mut [u32], s: u32, a: u32) {
    let k = (a + (a >> 7)) as u16;
    let i = 256 - k;
    let one = (s & 0xFFFFFF).to_ne_bytes().map(|c| c as u16 * k);
    let four: [u16; 16] = std::array::from_fn(|n| one[n % 4]);
    // The byte that is not a channel ends at zero, as in `blend`.
    d.iter_mut().for_each(|p| *p &= 0xFFFFFF);
    // SAFETY: any bytes are a valid `[u8; 16]`, and what does not fill one is left out.
    let (before, blocks, after) = unsafe { d.align_to_mut::<[u8; 16]>() };
    for b in blocks {
        for n in 0..16 {
            b[n] = ((b[n] as u16 * i + four[n]) >> 8) as u8;
        }
    }
    before.iter_mut().chain(after).for_each(|d| *d = blend(*d, s, a));
}
/// `blend` of one colour over some pixels, each one as much as `m` says.
#[inline]
fn blend_row(d: &mut [u32], m: &[u8], color: Color) {
    let n = d.len().min(m.len());
    let (d, m) = (&mut d[..n], &m[..n]);
    let done = blend_fours(d, m, color);
    for (p, a) in d[done..].iter_mut().zip(&m[done..]) {
        match *a {
            0 => {}
            255 => *p = color,
            a => *p = blend(*p, color, a as u32),
        }
    }
}
/// The same four at a time, channel by channel in sixteen bits, as many as can be. How many they were.
#[cfg(target_arch = "x86_64")]
#[inline]
fn blend_fours(d: &mut [u32], m: &[u8], color: Color) -> usize {
    use std::arch::x86_64::*;
    let (d, _) = d.as_chunks_mut::<4>();
    let (m, _) = m.as_chunks::<4>();
    if color >> 24 != 0 {
        return 0;
    }
    // SAFETY: every processor of 64 bits has these instructions, and each group is read and
    // written whole, wherever it is.
    unsafe {
        let zero = _mm_setzero_si128();
        let color = _mm_unpacklo_epi8(_mm_set1_epi32(color as i32), zero);
        let all = _mm_set1_epi16(256);
        let half = |p: __m128i, a: __m128i| {
            let a = _mm_add_epi16(a, _mm_srli_epi16::<7>(a));
            _mm_srli_epi16::<8>(_mm_add_epi16(_mm_mullo_epi16(p, _mm_sub_epi16(all, a)), _mm_mullo_epi16(color, a)))
        };
        for (k, (d, m)) in d.iter_mut().zip(m).enumerate() {
            let m = i32::from_ne_bytes(*m);
            // Most of them are nothing of the letter.
            if m == 0 {
                continue;
            }
            // What is over the 24 bits of a colour is not blended.
            if (d[0] | d[1] | d[2] | d[3]) >> 24 != 0 {
                return k * 4;
            }
            let p = _mm_loadu_si128(d.as_ptr().cast());
            let a = _mm_cvtsi32_si128(m);
            let a = _mm_unpacklo_epi8(a, a);
            let a = _mm_unpacklo_epi16(a, a);
            let low = half(_mm_unpacklo_epi8(p, zero), _mm_unpacklo_epi8(a, zero));
            let high = half(_mm_unpackhi_epi8(p, zero), _mm_unpackhi_epi8(a, zero));
            _mm_storeu_si128(d.as_mut_ptr().cast(), _mm_packus_epi16(low, high));
        }
    }
    d.len() * 4
}
#[cfg(not(target_arch = "x86_64"))]
fn blend_fours(_: &mut [u32], _: &[u8], _: Color) -> usize {
    0
}
/// To whole pixels.
pub fn red(v: f32) -> i32 {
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
    fn raw(&mut self) -> (&mut [u32], [i32; 4]) {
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
    /// The pixels of some whole rows, as they are now.
    pub fn rows(&self, from: usize, to: usize) -> &[u32] {
        let to = to.min(self.height);
        &self.px[from.min(to) * self.width..to * self.width]
    }
    /// How many clips there are inside each other.
    pub fn depth(&self) -> usize {
        self.stack.len()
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
    /// What is already there, in shades of grey.
    pub fn grey(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let c = self.clip.cut(Rect { x0: red(x), y0: red(y), x1: red(x + w), y1: red(y + h) });
        if c.is_blank() {
            return;
        }
        for y in c.y0..c.y1 {
            greyscale(self.row(y, c.x0, c.x1));
        }
    }
    pub fn overlay(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color, alpha: f32) {
        let c = self.clip.cut(Rect { x0: red(x), y0: red(y), x1: red(x + w), y1: red(y + h) });
        if c.is_blank() {
            return;
        }
        let a = (alpha.clamp(0., 1.) * 255.) as u32;
        for y in c.y0..c.y1 {
            blend_all(self.row(y, c.x0, c.x1), color, a);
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
        let rhythm = p.rhythm();
        if dx == 0. || dy == 0. {
            // Lines aligned with the pixels: sharp.
            let d = (g / 2.).floor();
            let h = dy == 0.;
            let (i, f) = if h { (a.0.min(b.0), a.0.max(b.0)) } else { (a.1.min(b.1), a.1.max(b.1)) };
            let lim = self.clip;
            let mut put = |i: f32, f: f32| {
                if h {
                    self.rect(i.round(), a.1.round() - d, f.round() - i.round(), g, color)
                } else {
                    self.rect(a.0.round() - d, i.round(), g, f.round() - i.round(), color)
                }
            };
            if let Some(v) = rhythm {
                // Only what falls on screen, so huge lines are not walked.
                let (lo, hi) = if h { (lim.x0, lim.x1) } else { (lim.y0, lim.y1) };
                dashes(v, g, (i, f.min(hi as f32)), lo as f32).for_each(|(k, end)| put(k, end));
            } else {
                put(i, f + 1.);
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
        match rhythm {
            Some(v) => dashes(v, g, (0., l), 0.).for_each(|(k, end)| run(k / l, end / l)),
            None => run(0., 1.),
        }
    }
    /// Antialiased fill: 4 scanlines per pixel and exact horizontal coverage.
    pub fn polygon(&mut self, p: &[(f32, f32)], color: Color) {
        self.cover_flat(&[p], false, color, 256);
    }
    /// Fills with one colour, at `k` of 256.
    pub fn cover_flat(&mut self, c: &[&[(f32, f32)]], nonzero: bool, color: Color, k: u32) {
        let put = |_, _, d: &mut u32, a: u32| *d = blend(*d, color, a * k >> 8);
        let whole = 255 * k >> 8;
        self.cover_runs(c, nonzero, put, |_, _, d| {
            if whole == 255 {
                d.fill(color & 0xFFFFFF)
            } else {
                blend_all(d, color, whole)
            }
        });
    }
    /// Fills with the colours of a table of 256, with their opacity, that go from `a` to `b`.
    pub fn cover_linear(&mut self, c: &[&[(f32, f32)]], table: &[(Color, u32)], a: (f32, f32), b: (f32, f32)) {
        let (vx, vy) = (b.0 - a.0, b.1 - a.1);
        let q = 255. / (vx * vx + vy * vy).max(1e-6);
        self.cover(c, false, |x, y, d, cover_buf| {
            let k = ((x as f32 + 0.5 - a.0) * vx + (y as f32 + 0.5 - a.1) * vy) * q;
            let (c, a) = table[k.clamp(0., 255.) as usize];
            *d = blend(*d, c, cover_buf * a >> 8);
        });
    }
    /// The same, from the centre out.
    pub fn cover_radial(&mut self, c: &[&[(f32, f32)]], table: &[(Color, u32)], center: (f32, f32), radio: f32) {
        let q = 255. / radio.max(1e-3);
        self.cover(c, false, |x, y, d, cover_buf| {
            let k = (x as f32 + 0.5 - center.0).hypot(y as f32 + 0.5 - center.1) * q;
            let (c, a) = table[k.clamp(0., 255.) as usize];
            *d = blend(*d, c, cover_buf * a >> 8);
        });
    }
    /// The same, out to the edge of an ellipse (`oval_way`).
    pub fn cover_oval(&mut self, c: &[&[(f32, f32)]], table: &[(Color, u32)], m: &[f32; 6]) {
        let Some(way) = oval_way(m) else { return };
        self.cover(c, false, |x, y, d, cover_buf| {
            let k = way(x as f32 + 0.5, y as f32 + 0.5) * 255.;
            let (c, a) = table[k.clamp(0., 255.) as usize];
            *d = blend(*d, c, cover_buf * a >> 8);
        });
    }
    /// The same, from the rectangle `focus` of the unit square out to the sides of that square,
    /// which `m` takes to its place.
    pub fn cover_rectangular(&mut self, c: &[&[(f32, f32)]], table: &[(Color, u32)], m: &[f32; 6], focus: &[f32; 4]) {
        let det = m[0] * m[3] - m[1] * m[2];
        if det == 0. || !det.is_finite() {
            return;
        }
        let [l, t, r, b] = *focus;
        // On the way to each side; nothing towards a side the rectangle is already at.
        let q = [l, t, 1. - r, 1. - b].map(|w| if w > 1e-4 { 255. / w } else { 0. });
        self.cover(c, false, |x, y, d, cover_buf| {
            let (px, py) = (x as f32 + 0.5 - m[4], y as f32 + 0.5 - m[5]);
            let u = (px * m[3] - py * m[2]) / det;
            let v = (py * m[0] - px * m[1]) / det;
            let k = ((l - u) * q[0]).max((t - v) * q[1]).max((u - r) * q[2]).max((v - b) * q[3]);
            let (c, a) = table[k.clamp(0., 255.) as usize];
            *d = blend(*d, c, cover_buf * a >> 8);
        });
    }
    /// Fills with a picture at `k` of 256, placed by the matrix `m`; without one, with grey.
    pub fn cover_picture(&mut self, c: &[&[(f32, f32)]], im: Option<&Scaled>, m: &[f32; 6], k: u32) {
        let det = m[0] * m[3] - m[1] * m[2];
        self.cover(c, false, |x, y, d, cover_buf| {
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
    /// The same with a picture repeated so many times across and down from where the matrix puts the
    /// first one. If every other one is turned over, `flips` says whether the first one is.
    pub fn cover_tiled(&mut self, c: &[&[(f32, f32)]], im: Option<&Scaled>, m: &[f32; 6], count: [u32; 2], flips: [Option<bool>; 2], k: u32) {
        let det = m[0] * m[3] - m[1] * m[2];
        // Which pixel of the picture, along one side.
        let pick = |v: f32, way: usize, side: i32| {
            let n = count[way] as f32;
            if !(-0.02..=n + 0.02).contains(&v) {
                return None;
            }
            let cell = v.floor().clamp(0., (n - 1.).max(0.));
            let part = ((v - cell) * side as f32) as i32;
            let part = part.clamp(0, side - 1);
            let turned = flips[way].is_some_and(|first| first != (cell as u32 % 2 == 1));
            Some(if turned { side - 1 - part } else { part })
        };
        self.cover(c, false, |x, y, d, cover_buf| {
            let Some(im) = im else {
                *d = blend(*d, 0xE8E8E8, cover_buf);
                return;
            };
            let (px, py) = (x as f32 + 0.5 - m[4], y as f32 + 0.5 - m[5]);
            let (Some(i), Some(j)) = (pick((px * m[3] - py * m[2]) / det, 0, im.w), pick((py * m[0] - px * m[1]) / det, 1, im.h)) else { return };
            let s = im.px[(j * im.w + i) as usize];
            let a = if im.opaque { 255 } else { s >> 24 };
            *d = blend(*d, s & 0xFFFFFF, (cover_buf * a / 255) * k >> 8);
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
    pub fn blend_mask(&mut self, g: &Glyph, m: &[u8], x: i32, y: i32, color: Color) {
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
                blend_row(d, &m[i..], color);
            }
        }
    }
    pub fn blit(&mut self, im: &Scaled, x: i32, y: i32) {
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

/// The size and place of the picture of a letter, and where it begins among those of all.
#[derive(Clone, Copy)]
pub struct Glyph {
    pub begin: usize,
    pub w: i32,
    pub h: i32,
    pub left: i32,
    pub up: i32,
    pub color: bool,
}
/// A picture at the size it is seen.
pub struct Scaled {
    pub w: i32,
    pub h: i32,
    /// 0xAARRGGBB
    pub px: Vec<u32>,
    pub opaque: bool,
    pub usage: u64,
}
/// The pixels (0xRRGGBB) as RGB bytes, to encode them.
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

/// Red, green, blue and alpha as 0xAARRGGBB.
#[inline(never)]
pub fn argb(px: &[u8]) -> Vec<u32> {
    px.chunks_exact(4).map(|p| u32::from_be_bytes([p[3], p[0], p[1], p[2]])).collect()
}

/// How far out each point is, from 0 to 1, in the ellipse that `m` makes of a circle of radius 1 around the
/// origin. As those of LibreOffice, it narrows as much on all sides: a long one ends in a line, not in a
/// point. `None` for one without width or height.
pub fn oval_way(m: &[f32; 6]) -> Option<impl Fn(f32, f32) -> f32> {
    let m = *m;
    let det = m[0] * m[3] - m[1] * m[2];
    let (a, b) = (m[0].hypot(m[1]), m[2].hypot(m[3]));
    let least = a.min(b);
    (det != 0. && det.is_finite() && least > 0. && a.max(b).is_finite()).then_some(move |x: f32, y: f32| {
        let (px, py) = (x - m[4], y - m[5]);
        // Along each axis, in its units.
        let (x, y) = (((px * m[3] - py * m[2]) / det * a).abs(), ((py * m[0] - px * m[1]) / det * b).abs());
        if (x / a).hypot(y / b) >= 1. {
            return 1.;
        }
        // How much narrower the ellipse through the point is: from more than that, each step comes nearer.
        let mut d = (a - x).min(b - y).min(least);
        for _ in 0..8 {
            let (p, q) = ((a - d).max(1e-6), (b - d).max(1e-6));
            let (u, v) = (x / p, y / q);
            let slope = 2. * (u * u / p + v * v / q);
            let step = (u * u + v * v - 1.) / slope;
            if !(step > least * 1e-4) {
                break;
            }
            d -= step;
        }
        (1. - d / least).clamp(0., 1.)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Four at a time or one by one, every amount over every channel is the same.
    #[test]
    fn letters_are_blended_as_one_pixel_is() {
        for color in [0u32, 0xFFFFFF, 0x123456, 0x80FF01, 0x7F00_1122] {
            for n in 0..14 {
                for under in [0u32, 0xFFFFFF, 0xFEDCBA, 0x5500_1234] {
                    for a in 0..=255u32 {
                        let was: Vec<u32> = (0..n).map(|k| if k == 6 { under } else { (under & 0xFFFFFF) ^ (k * 0x010305) }).collect();
                        let m: Vec<u8> = (0..n + 2).map(|k| if k % 5 == 3 { 0 } else { (a + k * k) as u8 }).collect();
                        let mut now = was.clone();
                        blend_row(&mut now, &m, color);
                        let one = |(d, a): (&u32, &u8)| match *a {
                            0 => *d,
                            255 => color,
                            a => blend(*d, color, a as u32),
                        };
                        assert_eq!(now, was.iter().zip(&m).map(one).collect::<Vec<_>>());
                    }
                }
            }
        }
    }
    /// Each kind of dash is seen, the same from the edge as when the line begins far outside.
    #[test]
    fn dashes_of_straight_lines() {
        let row = |x0: f32, thickness: f32, p: Dash| {
            let mut px = vec![0xFFFFFF; 24 * 5];
            Canvas::new(&mut px, 24, 5).line((x0, 2.), (30., 2.), thickness, 0, p);
            px[2 * 24..3 * 24].iter().map(|c| if *c == 0 { '#' } else { '.' }).collect::<String>()
        };
        for (p, seen) in [
            (Dash::Solid, "########################"),
            (Dash::Points, "#.#.#.#.#.#.#.#.#.#.#.#."),
            (Dash::Dashed, "###...###...###...###..."),
            (Dash::Pattern(&[5, 3, 1, 3]), "#####...#...#####...#..."),
            (Dash::Pattern(&[4, 2, 1, 2, 1, 2]), "####..#..#..####..#..#.."),
        ] {
            assert_eq!(row(0., 1., p), seen, "{p:?}");
            assert_eq!(row(-240_000., 1., p), seen, "{p:?}");
        }
        assert_eq!(row(0., 2., Dash::Pattern(&[2, 1, 1, 1])), "####..##..####..##..####");
        // However far it begins, it ends.
        for x in [-1e12, -1e30, f32::MIN, f32::NEG_INFINITY, f32::NAN] {
            row(x, 1., Dash::Pattern(&[8, 3, 3, 3]));
        }
        // Neither an empty pattern nor one without length hangs.
        for v in [&[][..], &[0, 0]] {
            assert_eq!(row(0., 1., Dash::Pattern(v)), "########################");
        }
        // Slanted, there are as many pieces.
        let mut px = vec![0xFFFFFF; 40 * 40];
        Canvas::new(&mut px, 40, 40).line((0., 0.), (39., 39.), 1., 0, Dash::Pattern(&[8, 3, 3, 3]));
        let ink: Vec<bool> = (0..40).map(|i| px[i * 41] != 0xFFFFFF).collect();
        let starts = (0..40).filter(|i| ink[*i] && (*i == 0 || !ink[*i - 1])).count();
        assert!((6..=7).contains(&starts), "{starts}");
    }
    /// Its colours go as far as the axes of the ellipse, however it is turned.
    #[test]
    fn a_gradient_of_ellipses() {
        let table: Vec<(Color, u32)> = (0..256).map(|i| (i, 256)).collect();
        let at = |m: [f32; 6]| {
            let mut px = vec![0xFFFFFF; 100 * 100];
            Canvas::new(&mut px, 100, 100).cover_oval(&[&[(0., 0.), (100., 0.), (100., 100.), (0., 100.)]], &table, &m);
            [(50, 50), (70, 50), (50, 70), (95, 50)].map(|(x, y)| (px[y * 100 + x] & 0xFFFFFF) as i32)
        };
        let near = |a: [i32; 4], b: [i32; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 5);
        // It ends in a line from 30 to 70, that is all of the first colour.
        let wide = at([40., 0., 0., 20., 50.5, 50.5]);
        assert!(near(wide, [0, 0, 255, 255]), "{wide:?}");
        let turned = at([0., 40., -20., 0., 50.5, 50.5]);
        assert!(near(turned, [0, 255, 0, 255]), "{turned:?}");
        // Each point is in the ellipse that is that much narrower.
        let way = oval_way(&[90., 0., 0., 30., 0., 0.]).unwrap();
        for k in 0..400 {
            let (t, d) = ((k as f32 * 0.7).sin_cos(), 30. * (k as f32 / 400.));
            let got = way((90. - d) * t.0, (30. - d) * t.1);
            assert!((got - (1. - d / 30.)).abs() < 0.01, "{k}: {got} {d}");
        }
        assert_eq!(at([0.; 6]), [0xFFFFFF; 4]);
    }
    #[test]
    fn many_pixels_are_blended_as_one() {
        let px: Vec<u32> = (0..4099u32).map(|i| i.wrapping_mul(2_654_435_761)).collect();
        for a in [0, 1, 77, 127, 128, 200, 254, 255] {
            for s in [0, 0xFFFFFF, 0x3366CC, 0xFF00FF00] {
                let mut d = px.clone();
                blend_all(&mut d, s, a);
                assert!(d.iter().zip(&px).all(|(d, p)| *d == blend(*p, s, a)), "{s:x} at {a}");
            }
        }
    }
}
