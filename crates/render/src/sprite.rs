//! Sprites: drawing orders painted once with their transparency, then moved, scaled, turned,
//! masked or faded as an image. What moves on a slide costs the same whatever it is made of.
use crate::{Canvas, Command, Paint, Painter};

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

/// Most pixels of one sprite.
const MAX_PIXELS: usize = 64 << 20;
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
    /// The orders as `Painter::paint` would draw them, only what is inside `region` (left, top,
    /// right, bottom, in pixels). `None` if nothing is.
    pub fn of(painter: &mut Painter, cmds: &[Command], scale: f32, dx: f32, dy: f32, region: [i32; 4]) -> Option<Sprite> {
        let b = bounds(cmds)?;
        let at = |v: f32, d: f32, up: bool| {
            let v = (v * scale + d).clamp(-1e6, 1e6);
            if up { v.ceil() as i32 + 2 } else { v.floor() as i32 - 2 }
        };
        let (x0, y0) = (at(b[0], dx, false).max(region[0]), at(b[1], dy, false).max(region[1]));
        let (x1, y1) = (at(b[2], dx, true).min(region[2]), at(b[3], dy, true).min(region[3]));
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
        if w.checked_mul(h).is_none_or(|n| n > MAX_PIXELS) {
            return None;
        }
        // What differs between a black and a white background is how much shows through.
        let mut px = vec![0u32; w * h];
        let mut white = vec![0xFF_FFFFu32; w * h];
        painter.paint(&mut Canvas::new(&mut px, w, h), cmds, scale, dx - x0 as f32, dy - y0 as f32);
        painter.paint(&mut Canvas::new(&mut white, w, h), cmds, scale, dx - x0 as f32, dy - y0 as f32);
        for (p, q) in px.iter_mut().zip(&white) {
            let g = |s: u32| ((q >> s & 255) as i32 - (*p >> s & 255) as i32).clamp(0, 255) as u32;
            let a = 255 - g(0).min(g(8)).min(g(16));
            *p = if a == 0 { 0 } else { a << 24 | *p & 0xFF_FFFF };
        }
        Some(Sprite::from_pixels(x0, y0, w, h, px))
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

/// The box that holds what some orders draw, in their units: left, top, right and bottom.
pub fn bounds(cmds: &[Command]) -> Option<[f32; 4]> {
    let mut b: Option<[f32; 4]> = None;
    let mut clips: Vec<[f32; 4]> = vec![];
    for c in cmds {
        let mut add = |x0: f32, y0: f32, x1: f32, y1: f32| {
            let (mut x0, mut y0, mut x1, mut y1) = (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1));
            for c in &clips {
                (x0, y0, x1, y1) = (x0.max(c[0]), y0.max(c[1]), x1.min(c[2]), y1.min(c[3]));
            }
            if x0 <= x1 && y0 <= y1 {
                b = Some(b.map_or([x0, y0, x1, y1], |b| [b[0].min(x0), b[1].min(y0), b[2].max(x1), b[3].max(y1)]));
            }
        };
        match c {
            Command::Rect { x, y, w, h, .. } | Command::Overlay { x, y, w, h, .. } | Command::Image { x, y, w, h, .. } => add(*x, *y, x + w, y + h),
            Command::Line { x0, y0, x1, y1, thickness, .. } => {
                let g = thickness.max(1.);
                add(x0.min(*x1) - g, y0.min(*y1) - g, x0.max(*x1) + g, y0.max(*y1) + g)
            }
            Command::Polygon { points, .. } => points.iter().for_each(|p| add(p.0, p.1, p.0, p.1)),
            Command::Figure(f) => {
                // Corners of a thick outline stick out a little.
                let g = f.stroke.map_or(0., |s| s.thickness.max(1.) * 2.);
                f.contours.iter().flat_map(|c| &c.0).for_each(|p| add(p.0 - g, p.1 - g, p.0 + g, p.1 + g));
            }
            Command::Text { x, y, size, shape, rotation, .. } => {
                // Room for accents and slanted letters.
                let (x0, x1) = (-0.5 * size, (shape.width + 0.5) * size);
                let (s, c) = rotation.to_radians().sin_cos();
                for (u, v) in [(x0, -0.6 * size), (x1, -0.6 * size), (x0, 1.4 * size), (x1, 1.4 * size)] {
                    let (px, py) = (x + u * c - v * s, y - u * s - v * c);
                    add(px, py, px, py);
                }
            }
            Command::Clip { x, y, w, h } => clips.push([*x, *y, x + w, y + h]),
            Command::ScreenOnly(_) => {}
            Command::EndClip => {
                clips.pop();
            }
        }
    }
    b.filter(|b| b.iter().all(|v| v.is_finite()))
}

/// The same orders with other colours: `f` gives the new one for a fill, a line or a text.
pub fn recoloured(cmds: &[Command], f: &dyn Fn(Role, u32) -> u32) -> Vec<Command> {
    cmds.iter()
        .cloned()
        .map(|mut c| {
            match &mut c {
                Command::Rect { color, .. } | Command::Overlay { color, .. } | Command::Polygon { color, .. } => *color = f(Role::Fill, *color),
                Command::Line { color, .. } => *color = f(Role::Line, *color),
                Command::Text { color, .. } => *color = f(Role::Text, *color),
                Command::Figure(g) => {
                    match &mut g.fill {
                        Some(Paint::Solid(c, _)) => *c = f(Role::Fill, *c),
                        Some(Paint::Linear { stops, .. } | Paint::Radial { stops, .. }) => stops.iter_mut().for_each(|s| s.1 = f(Role::Fill, s.1)),
                        _ => {}
                    }
                    if let Some(s) = &mut g.stroke {
                        s.color = f(Role::Line, s.color);
                    }
                }
                _ => {}
            }
            c
        })
        .collect()
}
/// What a colour is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Fill,
    Line,
    Text,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn painted(cmds: &[Command], p: Placement, back: u32, mask: Option<Mask>) -> Vec<u32> {
        let mut px = vec![back; 100 * 80];
        let s = Sprite::of(&mut Painter::default(), cmds, 1., 0., 0., [0, 0, 100, 80]).unwrap();
        s.draw(&mut Canvas::new(&mut px, 100, 80), &p, mask);
        px
    }
    const STILL: Placement = Placement { m: [1., 0., 0., 1., 0., 0.], opacity: 1. };

    #[test]
    fn at_rest_it_is_what_the_painter_draws() {
        let cmds = [
            Command::Rect { x: 10., y: 10., w: 40., h: 30., color: 0x3366CC },
            Command::Overlay { x: 30., y: 20., w: 40., h: 30., color: 0xFF0000, alpha: 0.4 },
            Command::Line { x0: 12., y0: 60., x1: 80., y1: 13., thickness: 3., color: 0x118811, dash: crate::Dash::Solid },
        ];
        for back in [0u32, 0xFFFFFF, 0x808080, 0x12F0A7] {
            let mut px = vec![back; 100 * 80];
            Painter::default().paint(&mut Canvas::new(&mut px, 100, 80), &cmds, 1., 0., 0.);
            for (a, b) in px.iter().zip(painted(&cmds, STILL, back, None)) {
                for s in [0, 8, 16] {
                    assert!((a >> s & 255).abs_diff(b >> s & 255) <= 4, "{a:06X} {b:06X} on {back:06X}");
                }
            }
        }
    }

    #[test]
    fn moved_scaled_turned_and_faded() {
        let cmds = [Command::Rect { x: 20., y: 20., w: 20., h: 20., color: 0xFFFFFF }];
        let lit = |p: Placement| painted(&cmds, p, 0, None).iter().filter(|p| **p > 0x7F7F7F).count() as f32;
        assert_eq!(lit(STILL), 400.);
        let c = (30., 30.);
        assert_eq!(lit(Placement::new(c, (60., 50.), (1., 1.), 0., 1.)), 400.);
        assert!((lit(Placement::new(c, (40., 40.), (2., 1.5), 0., 1.)) - 1200.).abs() < 80.);
        assert!((lit(Placement::new(c, (40., 40.), (1., 1.), 45., 1.)) - 400.).abs() < 40.);
        let px = painted(&cmds, Placement::new(c, c, (1., 1.), 0., 0.5), 0, None);
        assert!((px[30 * 100 + 30] & 255).abs_diff(128) <= 1);
        // Out of the canvas, flat, or broken: nothing, and no panic.
        for p in [Placement::new(c, (5000., 0.), (1., 1.), 0., 1.), Placement::new(c, c, (0., 1.), 0., 1.), Placement::new(c, (f32::NAN, 0.), (1., 1.), 3., 1.)] {
            assert_eq!(lit(p), 0.);
        }
        // Mirrored is still there.
        assert!((lit(Placement::new(c, c, (-1., 1.), 0., 1.)) - 400.).abs() < 2.);
    }

    #[test]
    fn a_mask_leaves_only_its_runs() {
        let cmds = [Command::Rect { x: 20., y: 20., w: 20., h: 20., color: 0xFFFFFF }];
        let half = |w: usize, _: usize, _: usize, v: &mut Vec<(usize, usize)>| {
            v.clear();
            v.push((0, w / 2));
        };
        for p in [STILL, Placement::new((30., 30.), (30., 30.), (1.001, 1.), 0., 1.)] {
            let n = painted(&cmds, p, 0, Some(&half)).iter().filter(|p| **p > 0x7F7F7F).count();
            assert!((180..=220).contains(&n), "{n}");
        }
    }

    #[test]
    fn colours_change_by_role() {
        let cmds = [Command::Rect { x: 0., y: 0., w: 1., h: 1., color: 1 }, Command::Line { x0: 0., y0: 0., x1: 1., y1: 1., thickness: 1., color: 1, dash: crate::Dash::Solid }];
        let r = recoloured(&cmds, &|r, c| if r == Role::Fill { 7 } else { c });
        assert!(matches!(r[0], Command::Rect { color: 7, .. }) && matches!(r[1], Command::Line { color: 1, .. }));
    }
}
