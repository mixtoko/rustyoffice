//! The pixels of a glow and of soft edges.
use crate::Color;

/// Pixels a blur spreads: with more, it is made smaller first.
pub const SPREAD: f32 = 8.;

/// The glow that pixels with their opacity in the top byte leave `r` pixels around them: red,
/// green, blue and opacity.
pub fn glow(px: &[u32], w: usize, h: usize, r: f32, c: Color, a: f32) -> Vec<u8> {
    of_mask(&spread(px.iter().map(|p| (p >> 24) as u8).collect(), w, h, r, Some(true)), c, a)
}
/// The shadow of a drawing: its edge fades along `r` pixels, half of them outside.
pub fn shade(px: &[u32], w: usize, h: usize, r: f32, c: Color, a: f32) -> Vec<u8> {
    of_mask(&spread(px.iter().map(|p| (p >> 24) as u8).collect(), w, h, r, None), c, a)
}
fn of_mask(m: &[u8], c: Color, a: f32) -> Vec<u8> {
    let a = a.clamp(0., 1.);
    m.iter().flat_map(|m| [(c >> 16) as u8, (c >> 8) as u8, c as u8, (*m as f32 * a).round() as u8]).collect()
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
    let m = spread(small, sw, sh, r / f as f32, Some(false));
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

/// The shadow that the edge of those pixels casts on them, moved and blurred `r` pixels.
pub fn inner(px: &[u32], w: usize, h: usize, r: f32, by: (f32, f32), c: Color, a: f32) -> Vec<u8> {
    let m = spread(px.iter().map(|p| (p >> 24) as u8).collect(), w, h, r, None);
    let by = (by.0.round() as i64, by.1.round() as i64);
    let a = a.clamp(0., 1.) / 255.;
    let mut out = Vec::with_capacity(px.len() * 4);
    for (i, p) in px.iter().enumerate() {
        let (x, y) = ((i % w) as i64 - by.0, (i / w) as i64 - by.1);
        let covered = if x >= 0 && y >= 0 && x < w as i64 && y < h as i64 { m[y as usize * w + x as usize] } else { 0 };
        out.extend([(c >> 16) as u8, (c >> 8) as u8, c as u8, ((p >> 24) as f32 * (255 - covered) as f32 * a).round() as u8]);
    }
    out
}

/// An edge that stands out, as wide as `r`, with the light towards `-by`: white on one side and black on the other, with
/// the opacity of each.
pub fn bevel(px: &[u32], w: usize, h: usize, r: f32, by: (f32, f32), [light, dark]: [f32; 2]) -> Vec<u8> {
    let m = spread(px.iter().map(|p| (p >> 24) as u8).collect(), w, h, r, None);
    let by = (by.0.round() as i64, by.1.round() as i64);
    let covered = |x: i64, y: i64| if x >= 0 && y >= 0 && x < w as i64 && y < h as i64 { m[y as usize * w + x as usize] } else { 0 };
    let mut out = Vec::with_capacity(px.len() * 4);
    for (i, p) in px.iter().enumerate() {
        let (x, y) = ((i % w) as i64, (i / w) as i64);
        if p >> 24 == 0 {
            out.extend([0; 4]);
            continue;
        }
        let side = |x: i64, y: i64, a: f32| (255 - covered(x, y)) as f32 / 255. * a.clamp(0., 1.);
        // The dark one goes over the light one.
        let (l, d) = (side(x - by.0, y - by.1, light), side(x + by.0, y + by.1, dark));
        let a = 1. - (1. - l) * (1. - d);
        let grey = if a > 0. { (l * (1. - d) / a * 255.).round() as u8 } else { 0 };
        out.extend([grey, grey, grey, ((p >> 24) as f32 * a).round() as u8]);
    }
    out
}

/// Those pixels upside down, with the opacity that `fade` gives for each part of the way down.
pub fn mirrored(px: &[u32], w: usize, h: usize, fade: impl Fn(f32) -> f32) -> Vec<u8> {
    let mut out = Vec::with_capacity(px.len() * 4);
    for (y, row) in px.chunks_exact(w).rev().enumerate() {
        let k = fade((y as f32 + 0.5) / h as f32).clamp(0., 1.);
        for p in row {
            let a = p >> 24;
            let c = |s: u32| ((p >> s & 255) * 255).checked_div(a).unwrap_or(0).min(255) as u8;
            out.extend([c(16), c(8), c(0), (a as f32 * k).round() as u8]);
        }
    }
    out
}

/// A mask that grows `r` pixels fading away, that fades that much from its edge inwards or, with
/// neither, that is only blurred on both sides of its edge.
fn spread(mut m: Vec<u8>, w: usize, h: usize, r: f32, grow: Option<bool>) -> Vec<u8> {
    // Half the way whole, and a blur as wide as the other half on both sides of there.
    let whole = if grow.is_some() { (r / 2.).round() as usize } else { 0 };
    let blur = [(r / 4.).ceil() as usize, (r / 4.).floor() as usize];
    let mut o = vec![0; m.len()];
    // Rows, and what comes out turned, so that columns are rows the second time.
    for (w, h) in [(w, h), (h, w)] {
        for (y, row) in m.chunks(w).enumerate() {
            for x in 0..w {
                let near = &row[x.saturating_sub(whole)..(x + whole + 1).min(w)];
                o[x * h + y] = if grow != Some(false) { near.iter().max() } else { near.iter().min() }.copied().unwrap_or(0);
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
