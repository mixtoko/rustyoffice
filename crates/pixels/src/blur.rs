//! The pixels of a glow and of soft edges.
use crate::Color;

/// Pixels a blur spreads: with more, it is made smaller first.
pub const SPREAD: f32 = 8.;

/// The glow that pixels with their opacity in the top byte leave `r` pixels around them: red,
/// green, blue and opacity.
pub fn glow(px: &[u32], w: usize, h: usize, r: f32, c: Color, a: f32) -> Vec<u8> {
    let m = spread(px.iter().map(|p| (p >> 24) as u8).collect(), w, h, r, true);
    let mut out = Vec::with_capacity(px.len() * 4);
    let a = a.clamp(0., 1.);
    out.extend(m.iter().flat_map(|m| [(c >> 16) as u8, (c >> 8) as u8, c as u8, (*m as f32 * a).round() as u8]));
    out
}

/// Those pixels, fading `r` of them inwards from their edge.
pub fn soft(px: &[u32], w: usize, h: usize, r: f32) -> Vec<u8> {
    let mut out = Vec::with_capacity(px.len() * 4);
    // The mask changes slowly: made smaller, and read in between.
    let f = ((r / SPREAD).ceil() as usize).max(1);
    let (sw, sh) = (w.div_ceil(f) + 2, h.div_ceil(f) + 2);
    let mut sum = vec![0u32; sw * sh];
    for (i, p) in px.iter().enumerate() {
        sum[(i / w / f + 1) * sw + i % w / f + 1] += p >> 24;
    }
    let small = sum.iter().map(|v| (v / (f * f) as u32) as u8).collect();
    let m = spread(small, sw, sh, r / f as f32, false);
    for (i, p) in px.iter().enumerate() {
        let a = p >> 24;
        if a == 0 {
            out.extend([0; 4]);
            continue;
        }
        let place = |v: usize| {
            let v = (v as f32 + 0.5) / f as f32 + 0.5;
            (v as usize, v.fract())
        };
        let ((x, u), (y, v)) = (place(i % w), place(i / w));
        let get = |x: usize, y: usize| m[y.min(sh - 1) * sw + x.min(sw - 1)] as f32;
        let mask = (get(x, y) * (1. - u) + get(x + 1, y) * u) * (1. - v) + (get(x, y + 1) * (1. - u) + get(x + 1, y + 1) * u) * v;
        let c = |s: u32| ((p >> s & 255) * 255 / a).min(255) as u8;
        out.extend([c(16), c(8), c(0), (a as f32 * mask / 255.).round() as u8]);
    }
    out
}

/// A mask that grows `r` pixels fading away, or that fades that much from its edge inwards.
fn spread(mut m: Vec<u8>, w: usize, h: usize, r: f32, grow: bool) -> Vec<u8> {
    // Half the way whole, and a blur as wide as the other half on both sides of there.
    let whole = (r / 2.).round() as usize;
    let blur = [(r / 4.).ceil() as usize, (r / 4.).floor() as usize];
    let mut o = vec![0; m.len()];
    // Rows, and what comes out turned, so that columns are rows the second time.
    for (w, h) in [(w, h), (h, w)] {
        for (y, row) in m.chunks(w).enumerate() {
            for x in 0..w {
                let near = &row[x.saturating_sub(whole)..(x + whole + 1).min(w)];
                o[x * h + y] = if grow { near.iter().max() } else { near.iter().min() }.copied().unwrap_or(0);
            }
        }
        std::mem::swap(&mut m, &mut o);
    }
    for b in blur.into_iter().filter(|b| *b > 0) {
        for (w, h) in [(w, h), (h, w)] {
            for (y, row) in m.chunks(w).enumerate() {
                let mut sum: u32 = row[..b.min(w)].iter().map(|v| *v as u32).sum();
                for x in 0..w {
                    sum += row.get(x + b).map_or(0, |v| *v as u32);
                    o[x * h + y] = (sum / (2 * b as u32 + 1)) as u8;
                    sum -= if x >= b { row[x - b] as u32 } else { 0 };
                }
            }
            std::mem::swap(&mut m, &mut o);
        }
    }
    m
}
