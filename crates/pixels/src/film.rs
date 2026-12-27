//! A picture that changes many times a second (a video) inside a drawing that does not: its
//! outline, its line, its shadow. The drawing is made once; each frame only fills the picture.
use crate::sprite::Sprite;

/// From this many pixels on, a frame that is scaled or turned is drawn by several threads.
const BIG: usize = 150_000;

/// Pixels as the libraries of video want them: blue, green, red and nothing. These loops are here because the
/// program is compiled for size, and they go through every pixel of every frame.
pub fn to_bytes(px: &[u32], out: &mut Vec<u8>) {
    out.resize(px.len() * 4, 0);
    out.as_chunks_mut::<4>().0.iter_mut().zip(px).for_each(|(o, p)| *o = p.to_le_bytes());
}
/// The other way round, after what there is.
pub fn from_bytes(b: &[u8], out: &mut Vec<u32>) {
    out.extend(b.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b) & 0xFF_FFFF));
}
/// Darker, from 0, which is black, to 256.
pub fn darken(px: &mut [u32], light: u32) {
    let n = light.min(256);
    px.iter_mut().for_each(|p| *p = ((*p & 0xFF00FF) * n >> 8 & 0xFF00FF) | ((*p & 0x00FF00) * n >> 8 & 0x00FF00));
}
/// A picture turned clockwise, as those of a phone on its side need: the libraries of some systems give them as
/// they are in the file. Its lines may be longer than what is seen, and begin with the last one.
pub fn upright(from: &[u8], (w, h, row): (usize, usize, usize), flip: bool, degrees: u32, out: &mut Vec<u8>) -> Option<(u32, u32)> {
    let long = w.checked_mul(4)?;
    if w == 0 || h == 0 || row < long || from.len() < row.checked_mul(h - 1)?.checked_add(long)? {
        return None;
    }
    let line = |y: usize| &from[if flip { h - 1 - y } else { y } * row..][..long];
    out.clear();
    out.reserve(long * h);
    match degrees {
        90 => (0..w).for_each(|x| (0..h).rev().for_each(|y| out.extend_from_slice(&line(y)[x * 4..][..4]))),
        180 => (0..h).rev().for_each(|y| line(y).as_chunks::<4>().0.iter().rev().for_each(|p| out.extend_from_slice(p))),
        270 => (0..w).rev().for_each(|x| (0..h).for_each(|y| out.extend_from_slice(&line(y)[x * 4..][..4]))),
        _ => (0..h).for_each(|y| out.extend_from_slice(line(y))),
    }
    Some(if degrees % 180 == 90 { (h as u32, w as u32) } else { (w as u32, h as u32) })
}

/// A drawing with the hole where the frames go.
pub struct Hole {
    /// The drawing with the last frame in it.
    pub image: Sprite,
    /// The same with its picture in black.
    dark: Vec<u32>,
    /// How much of the picture shows at each pixel.
    cover: Vec<u8>,
    /// First and last pixel of each row where it does.
    rows: Vec<(u32, u32)>,
    /// From a pixel of the drawing to the unit square of the picture: u = 0·x + 1·y + 2, v = 3·x + 4·y + 5.
    inv: [f32; 6],
}

impl Hole {
    /// From the drawing with its picture in black and in white. `m` takes the unit square of the
    /// picture to its place on the canvas: x = m0·u + m2·v + m4, y = m1·u + m3·v + m5.
    pub fn new(dark: Sprite, light: &Sprite, m: [f32; 6]) -> Option<Hole> {
        let det = m[0] * m[3] - m[1] * m[2];
        if (dark.x, dark.y, dark.w, dark.h) != (light.x, light.y, light.w, light.h) || !m.iter().all(|v| v.is_finite()) || det.abs() < 1e-6 {
            return None;
        }
        let cover: Vec<u8> = dark.px.iter().zip(&light.px).map(|(d, l)| (l >> 8 & 255).saturating_sub(d >> 8 & 255) as u8).collect();
        let rows: Vec<(u32, u32)> = cover.chunks(dark.w.max(1)).map(|r| match r.iter().position(|c| *c != 0) {
            Some(a) => (a as u32, r.iter().rposition(|c| *c != 0).unwrap_or(a) as u32 + 1),
            None => (0, 0),
        }).collect();
        if rows.iter().all(|r| r.1 == 0) {
            return None;
        }
        let (a, b, c, d) = (m[3] / det, -m[2] / det, -m[1] / det, m[0] / det);
        // Pixel centres are at halves.
        let (x, y) = (dark.x as f32 + 0.5 - m[4], dark.y as f32 + 0.5 - m[5]);
        let inv = [a, b, a * x + b * y, c, d, c * x + d * y];
        Some(Hole { dark: dark.px.clone(), image: dark, cover, rows, inv })
    }
    /// Puts a frame of `w` by `h` pixels (0x00RRGGBB) in it.
    pub fn fill(&mut self, px: &[u32], w: usize, h: usize) {
        if w == 0 || h == 0 || px.len() < w * h {
            return;
        }
        // Much smaller here than it comes: halved first, or its thin lines would flicker.
        let i = &self.inv;
        let step = (i[0] * w as f32).hypot(i[3] * h as f32).min((i[1] * w as f32).hypot(i[4] * h as f32));
        if step >= 2. && w >= 2 && h >= 2 {
            let (half, w, h) = halved(px, w, h);
            return self.fill(&half, w, h);
        }
        let (fw, fh) = (w as f32, h as f32);
        // Texels from here on: (u, v) at the centre of the first pixel, and what each step adds.
        let t = [i[0] * fw, i[1] * fw, i[2] * fw - 0.5, i[3] * fh, i[4] * fh, i[5] * fh - 0.5];
        let (iw, ih) = (self.image.w, self.image.h);
        // The size it was asked for: each pixel is one of the frame.
        let near = |k: f32, n: usize| k * n as f32 > -0.75 && k * (n as f32) < 0.75;
        let exact = near(t[1], ih) && near(t[3], iw) && near(t[0] - 1., iw) && near(t[4] - 1., ih);
        let (dark, cover, rows) = (&self.dark, &self.cover, &self.rows);
        let paint = |first: usize, part: &mut [u32]| {
            for (j, out) in part.chunks_mut(iw).enumerate() {
                let y = first + j;
                let (a, b) = (rows[y].0 as usize, rows[y].1 as usize);
                if a >= b {
                    continue;
                }
                let (out, dark, cover) = (&mut out[a..b], &dark[y * iw + a..y * iw + b], &cover[y * iw + a..y * iw + b]);
                if exact {
                    let sy = ((y as f32 + t[5] + 0.01).round().max(0.) as usize).min(h - 1);
                    let line = &px[sy * w..(sy + 1) * w];
                    let sx = (a as f32 + t[2] + 0.01).round() as i64;
                    // What is out of the frame repeats its edge.
                    let before = (-sx).clamp(0, out.len() as i64) as usize;
                    let inside = ((w as i64 - sx).clamp(0, out.len() as i64) as usize).max(before);
                    let from = (sx + before as i64) as usize;
                    put(&mut out[before..inside], &dark[before..inside], &cover[before..inside], line[from.min(w)..].iter().copied());
                    put(&mut out[..before], &dark[..before], &cover[..before], std::iter::repeat(line[0]));
                    put(&mut out[inside..], &dark[inside..], &cover[inside..], std::iter::repeat(line[w - 1]));
                } else {
                    let (u, v) = (t[0] * a as f32 + t[1] * y as f32 + t[2], t[3] * a as f32 + t[4] * y as f32 + t[5]);
                    put(out, dark, cover, (0..).map(|k| sample(px, w, h, u + k as f32 * t[0], v + k as f32 * t[3])));
                }
            }
        };
        let threads = if exact || iw * ih < BIG { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8) };
        if threads == 1 {
            return paint(0, &mut self.image.px);
        }
        let each = ih.div_ceil(threads);
        std::thread::scope(|s| {
            for (i, part) in self.image.px.chunks_mut(each * iw).enumerate() {
                let paint = &paint;
                s.spawn(move || paint(i * each, part));
            }
        });
    }
}

/// The colours of a frame through what covers it.
#[inline(always)]
fn put(out: &mut [u32], dark: &[u32], cover: &[u8], from: impl Iterator<Item = u32>) {
    for (((o, d), c), s) in out.iter_mut().zip(dark).zip(cover).zip(from) {
        *o = match *c {
            255 => 0xFF00_0000 | s,
            0 => *d,
            // What it adds never goes over what white did.
            c => {
                let c = c as u32;
                let rb = ((s & 0xFF00FF) * c + 0x7F007F) >> 8 & 0xFF00FF;
                let g = ((s & 0x00FF00) * c + 0x007F00) >> 8 & 0x00FF00;
                *d + (rb | g)
            }
        };
    }
}
/// The colour between the four nearest pixels; out of the frame, that of its edge.
#[inline(always)]
fn sample(px: &[u32], w: usize, h: usize, u: f32, v: f32) -> u32 {
    let (u, v) = (u.clamp(0., (w - 1) as f32), v.clamp(0., (h - 1) as f32));
    let (i, j) = (u as usize, v as usize);
    let (a, b) = (((u - i as f32) * 256.) as u32, ((v - j as f32) * 256.) as u32);
    let (i1, j1) = ((i + 1).min(w - 1), (j + 1).min(h - 1));
    let mix = |a: u32, b: u32, k: u32| {
        let i = 256 - k;
        (((a & 0xFF00FF) * i + (b & 0xFF00FF) * k) >> 8 & 0xFF00FF) | (((a & 0x00FF00) * i + (b & 0x00FF00) * k) >> 8 & 0x00FF00)
    };
    mix(mix(px[j * w + i], px[j * w + i1], a), mix(px[j1 * w + i], px[j1 * w + i1], a), b)
}
/// Half as big: the mean of each four pixels.
fn halved(px: &[u32], w: usize, h: usize) -> (Vec<u32>, usize, usize) {
    let (nw, nh) = (w / 2, h / 2);
    let mut out = Vec::with_capacity(nw * nh);
    for y in 0..nh {
        let (a, b) = (&px[2 * y * w..][..2 * nw], &px[(2 * y + 1) * w..][..2 * nw]);
        out.extend(a.chunks_exact(2).zip(b.chunks_exact(2)).map(|(a, b)| {
            let sum = |m: u32| (a[0] & m) + (a[1] & m) + (b[0] & m) + (b[1] & m);
            (sum(0xFF00FF) >> 2 & 0xFF00FF) | (sum(0x00FF00) >> 2 & 0x00FF00)
        }));
    }
    (out, nw, nh)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A drawing of `w` by `h` that is only its picture, but for one column half covered.
    fn hole(w: usize, h: usize, m: [f32; 6]) -> Hole {
        let one = |c: u32| Sprite::from_pixels(10, 20, w, h, (0..w * h).map(|i| if i % w == w - 1 { 0x80 << 24 | (c & 0x808080) } else { 0xFF << 24 | c }).collect());
        Hole::new(one(0), &one(0xFFFFFF), m).unwrap()
    }
    #[test]
    fn a_frame_of_its_size_is_copied() {
        let mut o = hole(4, 3, [4., 0., 0., 3., 10., 20.]);
        let px: Vec<u32> = (0..12).map(|i| i * 0x010203).collect();
        o.fill(&px, 4, 3);
        for (i, p) in o.image.px.iter().enumerate() {
            if i % 4 == 3 {
                assert_eq!(p >> 24, 0x80);
                assert!((p & 255).abs_diff((px[i] & 255) / 2) <= 1);
            } else {
                assert_eq!(*p, 0xFF00_0000 | px[i]);
            }
        }
        // One pixel more or less, as the rounding of a crop gives, is no reason to blur it.
        let mut o = hole(4, 3, [8., 0., 0., 3., 8., 20.]);
        let px: Vec<u32> = (0..24).collect();
        o.fill(&px, 8, 3);
        assert_eq!(o.image.px[..3], [2, 3, 4].map(|v| 0xFF00_0000 | v));
    }
    #[test]
    fn turned_mirrored_and_scaled() {
        // A quarter turn: the first column of the frame is the first row here.
        let mut o = hole(3, 3, [0., 3., -3., 0., 13., 20.]);
        let px: Vec<u32> = (0..9).map(|i| i * 10).collect();
        o.fill(&px, 3, 3);
        assert_eq!([0, 1, 3, 4].map(|i| o.image.px[i] & 255), [60, 30, 70, 40]);
        let mut o = hole(3, 3, [-3., 0., 0., 3., 13., 20.]);
        o.fill(&px, 3, 3);
        assert_eq!([0, 1].map(|i| o.image.px[i] & 255), [20, 10]);
        // Much bigger and much smaller than it comes, a flat colour stays.
        for (w, h) in [(1, 1), (2, 2), (64, 48), (500, 300)] {
            let mut o = hole(5, 4, [5., 0., 0., 4., 10., 20.]);
            o.fill(&vec![0x336699; w * h], w, h);
            assert!((0..4).all(|i| o.image.px[i] == 0xFF336699), "{w}x{h}: {:x?}", &o.image.px[..5]);
        }
        // And what is not a frame changes nothing.
        let mut o = hole(5, 4, [5., 0., 0., 4., 10., 20.]);
        let was = o.image.px.clone();
        o.fill(&[1, 2], 5, 4);
        o.fill(&[], 0, 0);
        assert_eq!(o.image.px, was);
    }
    #[test]
    fn several_threads_draw_the_same() {
        let (w, h) = (600, 400);
        let px: Vec<u32> = (0..100 * 80).map(|i| (i % 100 * 2) << 16 | (i / 100 * 3)).collect();
        let mut o = hole(w, h, [w as f32, 0., 0., h as f32, 10., 20.]);
        o.fill(&px, 100, 80);
        // Left to right and top to bottom the colours only grow.
        for y in 1..h {
            for x in 1..w - 1 {
                let (p, q, r) = (o.image.px[y * w + x], o.image.px[y * w + x - 1], o.image.px[(y - 1) * w + x]);
                assert!(p >> 16 & 255 >= q >> 16 & 255 && p & 255 >= r & 255, "{x},{y}");
            }
        }
    }
    #[test]
    fn nothing_to_fill() {
        let s = Sprite::from_pixels(0, 0, 2, 2, vec![0; 4]);
        assert!(Hole::new(s.clone(), &s, [1., 0., 0., 1., 0., 0.]).is_none());
        let l = Sprite::from_pixels(0, 0, 2, 2, vec![!0; 4]);
        assert!(Hole::new(s.clone(), &l, [0.; 6]).is_none() && Hole::new(s.clone(), &l, [f32::NAN; 6]).is_none());
    }
}
