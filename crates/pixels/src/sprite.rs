//! Sprites: what was painted once with its transparency, then moved, scaled, turned,
//! masked or faded as an image. What moves on a slide costs the same whatever it is made of.
use crate::Canvas;

/// An image with premultiplied transparency (0xAARRGGBB), and where it goes at rest.
#[derive(Clone, Debug, Default)]
pub struct Sprite {
    /// Corner on the canvas, in pixels.
    pub x: i32,
    pub y: i32,
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
    /// First and last pixel with something in each row.
    rows: Vec<(u32, u32)>,
}
/// How a sprite is drawn: a point `(u, v)` of the canvas at rest goes to
/// `(a·u + b·v + e, c·u + d·v + f)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub m: [f32; 6],
    pub opacity: f32,
}
impl Placement {
    /// Around `center` (at rest): scaled, turned `degrees` clockwise, and with that point at `to`.
    pub fn new(center: (f32, f32), to: (f32, f32), scale: (f32, f32), degrees: f32, opacity: f32) -> Placement {
        let (s, c) = if degrees == 0. { (0., 1.) } else { degrees.to_radians().sin_cos() };
        let (a, b, cc, d) = (scale.0 * c, -scale.1 * s, scale.0 * s, scale.1 * c);
        Placement { m: [a, b, cc, d, to.0 - a * center.0 - b * center.1, to.1 - cc * center.0 - d * center.1], opacity }
    }
    fn only_moves(&self) -> bool {
        let m = &self.m;
        (m[0] - 1.).abs() < 1e-4 && (m[3] - 1.).abs() < 1e-4 && m[1].abs() < 1e-4 && m[2].abs() < 1e-4
    }
}
/// Gives the runs of a row to draw: (width, height, row, where to put them).
pub type Mask<'a> = &'a (dyn Fn(usize, usize, usize, &mut Vec<(usize, usize)>) + Sync);

/// From this many pixels on, a turned or scaled sprite is drawn by several threads.
const BIG: usize = 150_000;

/// `s` (premultiplied) over `d`, with `s` at `k` of 256.
#[inline(always)]
fn over(d: u32, s: u32, k: u32) -> u32 {
    let i = 256 - (((s >> 24) * k >> 8) + (s >> 31)).min(256);
    let rb = (((d & 0xFF00FF) * i) >> 8 & 0xFF00FF) + (((s & 0xFF00FF) * k) >> 8 & 0xFF00FF);
    let g = (((d & 0x00FF00) * i) >> 8 & 0x00FF00) + (((s & 0x00FF00) * k) >> 8 & 0x00FF00);
    // Roundings could carry from one channel to the next.
    let c = ((rb >> 8 | rb >> 24) & 1 | g >> 16 & 1) != 0;
    if c { saturated(rb, g) } else { rb | g }
}
#[cold]
fn saturated(rb: u32, g: u32) -> u32 {
    (rb >> 16).min(255) << 16 | (g >> 8).min(255) << 8 | (rb & 0xFFFF).min(255)
}

impl Sprite {
    /// From the same drawing over black and over white: what differs is how much shows through.
    pub fn from_both(x: i32, y: i32, w: usize, h: usize, mut px: Vec<u32>, white: &[u32]) -> Sprite {
        for (p, q) in px.iter_mut().zip(white) {
            let g = |s: u32| ((q >> s & 255) as i32 - (*p >> s & 255) as i32).clamp(0, 255) as u32;
            let a = 255 - g(0).min(g(8)).min(g(16));
            *p = if a == 0 { 0 } else { a << 24 | *p & 0xFF_FFFF };
        }
        Sprite::from_pixels(x, y, w, h, px)
    }
    pub fn from_pixels(x: i32, y: i32, w: usize, h: usize, px: Vec<u32>) -> Sprite {
        let rows = px.chunks(w.max(1)).map(|r| match r.iter().position(|p| *p != 0) {
            Some(a) => (a as u32, r.iter().rposition(|p| *p != 0).unwrap_or(a) as u32 + 1),
            None => (0, 0),
        });
        let rows = rows.collect();
        Sprite { x, y, w, h, px, rows }
    }
    /// Between this one and another of the same size.
    pub fn mix(&self, o: &Sprite, k: f32) -> Sprite {
        if (o.w, o.h) != (self.w, self.h) {
            return self.clone();
        }
        let k = (k.clamp(0., 1.) * 256.) as u32;
        let i = 256 - k;
        let px = self.px.iter().zip(&o.px).map(|(a, b)| {
            let low = (((a & 0xFF00FF) * i + (b & 0xFF00FF) * k) >> 8) & 0xFF00FF;
            let high = ((a >> 8 & 0xFF00FF) * i + (b >> 8 & 0xFF00FF) * k) & 0xFF00FF00;
            low | high
        });
        Sprite { px: px.collect(), rows: self.rows.iter().zip(&o.rows).map(|(a, b)| if a.1 == 0 { *b } else if b.1 == 0 { *a } else { (a.0.min(b.0), a.1.max(b.1)) }).collect(), ..*self }
    }
    /// Draws it where `p` says.
    pub fn draw(&self, l: &mut Canvas, p: &Placement, mask: Option<Mask>) {
        let k = (p.opacity.clamp(0., 1.) * 256.).round() as u32;
        if k == 0 || self.w == 0 || self.h == 0 || !p.m.iter().all(|v| v.is_finite()) {
            return;
        }
        if p.only_moves() {
            self.moved(l, p.m[4].clamp(-1e6, 1e6).round() as i32, p.m[5].clamp(-1e6, 1e6).round() as i32, k, mask);
        } else {
            self.warped(l, &p.m, k, mask);
        }
    }
    fn moved(&self, l: &mut Canvas, dx: i32, dy: i32, k: u32, mask: Option<Mask>) {
        let (x, y) = (self.x + dx, self.y + dy);
        let width = l.width;
        let (px, [cx0, cy0, cx1, cy1]) = l.raw();
        let mut runs = vec![];
        for yy in y.max(cy0)..(y + self.h as i32).min(cy1) {
            let j = (yy - y) as usize;
            let (r0, r1) = self.rows[j];
            let mut run = |a: usize, b: usize| {
                let (a, b) = ((x + a as i32).max(cx0).max(x + r0 as i32), (x + b as i32).min(cx1).min(x + r1 as i32));
                if a >= b {
                    return;
                }
                let s = &self.px[j * self.w + (a - x) as usize..j * self.w + (b - x) as usize];
                let o = yy as usize * width;
                let d = &mut px[o + a as usize..o + b as usize];
                if k == 256 {
                    d.iter_mut().zip(s).for_each(|(d, s)| match s >> 24 {
                        255 => *d = s & 0xFF_FFFF,
                        0 => {}
                        _ => *d = over(*d, *s, 256),
                    });
                } else {
                    d.iter_mut().zip(s).for_each(|(d, s)| *d = over(*d, *s, k));
                }
            };
            match mask {
                None => run(0, self.w),
                Some(m) => {
                    m(self.w, self.h, j, &mut runs);
                    runs.iter().for_each(|r| run(r.0, r.1));
                }
            }
        }
    }
    fn warped(&self, l: &mut Canvas, m: &[f32; 6], k: u32, mask: Option<Mask>) {
        let det = m[0] * m[3] - m[1] * m[2];
        if det.abs() < 1e-7 {
            return;
        }
        let (x0, y0, x1, y1) = (self.x as f32, self.y as f32, (self.x + self.w as i32) as f32, (self.y + self.h as i32) as f32);
        let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(u, v)| (m[0] * u + m[1] * v + m[4], m[2] * u + m[3] * v + m[5]));
        let lim = |f: fn(f32, f32) -> f32, g: fn(&(f32, f32)) -> f32| corners.iter().map(g).reduce(f).unwrap_or(0.).clamp(-1e6, 1e6);
        let (bx0, bx1) = (lim(f32::min, |p| p.0).floor() as i32, lim(f32::max, |p| p.0).ceil() as i32);
        let (by0, by1) = (lim(f32::min, |p| p.1).floor() as i32, lim(f32::max, |p| p.1).ceil() as i32);
        let width = l.width;
        let (px, [cx0, cy0, cx1, cy1]) = l.raw();
        let (ax0, ax1, ay0, ay1) = (bx0.max(cx0), bx1.min(cx1), by0.max(cy0), by1.min(cy1));
        if ax0 >= ax1 || ay0 >= ay1 {
            return;
        }
        // From the canvas back to the sprite.
        let inv = [m[3] / det, -m[1] / det, -m[2] / det, m[0] / det];
        let (sw, sh) = (self.w as f32, self.h as f32);
        let row = |yy: i32, d: &mut [u32], runs: &mut Vec<(usize, usize)>| {
            let (qy, step_u, step_v) = (yy as f32 + 0.5 - m[5], inv[0], inv[2]);
            // Pixel centres of the sprite are at halves.
            let u0 = (ax0 as f32 + 0.5 - m[4]) * inv[0] + qy * inv[1] - x0 - 0.5;
            let v0 = (ax0 as f32 + 0.5 - m[4]) * inv[2] + qy * inv[3] - y0 - 0.5;
            let (mut a, mut b) = (0f32, (ax1 - ax0) as f32);
            for (p, s, top) in [(u0, step_u, sw), (v0, step_v, sh)] {
                if s.abs() < 1e-9 {
                    if p <= -1. || p >= top {
                        return;
                    }
                } else {
                    let (t0, t1) = ((-1. - p) / s, (top - p) / s);
                    (a, b) = (a.max(t0.min(t1).ceil()), b.min(t0.max(t1).floor() + 1.));
                }
            }
            let mut run = |a: usize, b: usize| {
                for (i, d) in d.iter_mut().enumerate().take(b).skip(a) {
                    let (u, v) = (u0 + i as f32 * step_u, v0 + i as f32 * step_v);
                    let s = self.sample(u, v);
                    if s != 0 {
                        *d = over(*d, s, k);
                    }
                }
            };
            if a >= b {
                return;
            }
            let (a, b) = (a as usize, b as usize);
            match mask {
                None => run(a, b),
                Some(f) => {
                    f((bx1 - bx0) as usize, (by1 - by0) as usize, (yy - by0) as usize, runs);
                    let off = (ax0 - bx0) as usize;
                    runs.iter().for_each(|r| run(r.0.saturating_sub(off).max(a), r.1.saturating_sub(off).min(b)));
                }
            }
        };
        let rows = (ay1 - ay0) as usize;
        let area = rows * (ax1 - ax0) as usize;
        let block = &mut px[ay0 as usize * width..ay1 as usize * width];
        let paint = |first: i32, part: &mut [u32]| {
            let mut runs = vec![];
            for (j, d) in part.chunks_mut(width).enumerate() {
                row(first + j as i32, &mut d[ax0 as usize..ax1 as usize], &mut runs);
            }
        };
        let threads = if area < BIG { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8) };
        if threads == 1 {
            return paint(ay0, block);
        }
        let each = rows.div_ceil(threads);
        std::thread::scope(|s| {
            for (i, part) in block.chunks_mut(each * width).enumerate() {
                let paint = &paint;
                s.spawn(move || paint(ay0 + (i * each) as i32, part));
            }
        });
    }
    /// The colour between the four nearest pixels.
    #[inline(always)]
    fn sample(&self, u: f32, v: f32) -> u32 {
        let (fu, fv) = ((u + 1.).max(0.), (v + 1.).max(0.));
        let (i, j) = (fu as i32 - 1, fv as i32 - 1);
        let (a, b) = (((fu - (i + 1) as f32) * 256.) as u32, ((fv - (j + 1) as f32) * 256.) as u32);
        let (w, h) = (self.w as i32, self.h as i32);
        let (p, q, r, s) = if i >= 0 && j >= 0 && i + 1 < w && j + 1 < h {
            let o = j as usize * self.w + i as usize;
            (self.px[o], self.px[o + 1], self.px[o + self.w], self.px[o + self.w + 1])
        } else {
            let at = |i: i32, j: i32| if i >= 0 && j >= 0 && i < w && j < h { self.px[j as usize * self.w + i as usize] } else { 0 };
            (at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1))
        };
        if p == q && r == s && p == r {
            return p;
        }
        let mix = |a: u32, b: u32, k: u32| {
            let i = 256 - k;
            (((a & 0xFF00FF) * i + (b & 0xFF00FF) * k) >> 8 & 0xFF00FF) | (((a >> 8 & 0xFF00FF) * i + (b >> 8 & 0xFF00FF) * k) & 0xFF00FF00)
        };
        mix(mix(p, q, a), mix(r, s, a), b)
    }
}

/// Draws an image of `w` by `h` pixels and, over it, the runs of another one that `mask` gives.
pub fn reveal(l: &mut Canvas, under: &[u32], over: &[u32], (w, h): (usize, usize), mask: Mask) {
    if under.len() < w * h || over.len() < w * h {
        return;
    }
    l.dump(0, 0, w, h, under);
    let width = l.width;
    let (px, [x0, y0, x1, y1]) = l.raw();
    let (x0, x1) = (x0.max(0) as usize, (x1.max(0) as usize).min(w));
    let mut runs = vec![];
    for y in y0.max(0) as usize..(y1.max(0) as usize).min(h) {
        mask(w, h, y, &mut runs);
        for (a, b) in &runs {
            let (a, b) = ((*a).max(x0), (*b).min(x1));
            if a < b {
                px[y * width + a..y * width + b].copy_from_slice(&over[y * w + a..y * w + b]);
            }
        }
    }
}
