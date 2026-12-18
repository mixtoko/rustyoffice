//! Show frames of the transitions added after the first ones: uncover, split, dissolve, zoom and
//! shape (a circle). Each draws only what changes, by clipping, so a frame costs about one copy
//! of the slide.
use super::*;
use presentation::transition::{Direction, Kind, Transition};

/// Side of a dissolve block, in pixels.
const BLOCK: usize = 24;

/// Draws a frame of `t` at `k` (0 to 1); false if it is not one of these.
pub(super) fn frame(l: &mut Canvas, m0: &Map, m1: &Map, t: &Transition, k: f32) -> bool {
    let (w, h) = (m0.w as f32, m0.h as f32);
    let k = k.clamp(0., 1.);
    match t.kind {
        Kind::Uncover => {
            // The old slide moves towards `dir` and the new one is under it.
            let (ux, uy) = match t.dir {
                Direction::Left => (-1., 0.),
                Direction::Right => (1., 0.),
                Direction::Up => (0., -1.),
                Direction::Down => (0., 1.),
            };
            l.dump(0, 0, m1.w, m1.h, &m1.px);
            l.dump((ux * w * k).round() as i32, (uy * h * k).round() as i32, m0.w, m0.h, &m0.px);
        }
        Kind::Split => {
            let vertical = matches!(t.dir, Direction::Left | Direction::Right);
            let outside = matches!(t.dir, Direction::Right | Direction::Down);
            let side = if vertical { w } else { h };
            l.dump(0, 0, m0.w, m0.h, &m0.px);
            // Out: a band from the middle; in: two bands from the edges.
            let bands: Vec<(f32, f32)> = if outside { vec![(side * (1. - k) / 2., side * k)] } else { vec![(0., side * k / 2.), (side * (1. - k / 2.), side * k / 2.)] };
            for (a, b) in bands {
                if vertical {
                    l.push_clip(a, 0., b, h);
                } else {
                    l.push_clip(0., a, w, b);
                }
                l.dump(0, 0, m1.w, m1.h, &m1.px);
                l.pop_clip();
            }
        }
        Kind::Dissolve => {
            l.dump(0, 0, m0.w, m0.h, &m0.px);
            let (cols, rows) = (m0.w.div_ceil(BLOCK), m0.h.div_ceil(BLOCK));
            let threshold = (k * 65_536.) as u32;
            for f in 0..rows {
                for c in 0..cols {
                    if mezcla_bloque(c, f) < threshold {
                        l.push_clip((c * BLOCK) as f32, (f * BLOCK) as f32, BLOCK as f32, BLOCK as f32);
                        l.dump(0, 0, m1.w, m1.h, &m1.px);
                        l.pop_clip();
                    }
                }
            }
        }
        Kind::Zoom => {
            l.dump(0, 0, m0.w, m0.h, &m0.px);
            let (zw, zh) = (((m1.w as f32) * k).round() as usize, ((m1.h as f32) * k).round() as usize);
            if zw > 0 && zh > 0 {
                let px = scale_cmd(m1, zw, zh);
                l.dump(((m1.w - zw) / 2) as i32, ((m1.h - zh) / 2) as i32, zw, zh, &px);
            }
        }
        Kind::Shape => {
            l.dump(0, 0, m0.w, m0.h, &m0.px);
            let (cx, cy) = (w / 2., h / 2.);
            let r = (cx * cx + cy * cy).sqrt() * k;
            let (y0, y1) = ((cy - r).floor().max(0.) as usize, ((cy + r).ceil() as usize).min(m1.h));
            for y in y0..y1 {
                let dy = y as f32 + 0.5 - cy;
                let hw = (r * r - dy * dy).max(0.).sqrt();
                if hw > 0. {
                    l.push_clip(cx - hw, y as f32, 2. * hw, 1.);
                    l.dump(0, 0, m1.w, m1.h, &m1.px);
                    l.pop_clip();
                }
            }
        }
        _ => return false,
    }
    true
}

/// When a block appears in a dissolve, from 0 to 65535: the same every frame.
fn mezcla_bloque(c: usize, f: usize) -> u32 {
    let mut x = (c as u32).wrapping_mul(0x9E37_79B1) ^ (f as u32).wrapping_mul(0x85EB_CA77);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x & 0xFFFF
}
/// The image at another size, by its nearest pixels.
fn scale_cmd(m: &Map, w: usize, h: usize) -> Vec<u32> {
    let mut out = Vec::with_capacity(w * h);
    let xs: Vec<usize> = (0..w).map(|x| (x * m.w / w).min(m.w - 1)).collect();
    for y in 0..h {
        let row = (y * m.h / h).min(m.h - 1) * m.w;
        out.extend(xs.iter().map(|x| m.px[row + x]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mapping(c: u32) -> Map {
        Map { w: 64, h: 48, px: vec![c; 64 * 48] }
    }
    fn count(t: Kind, dir: Direction, k: f32) -> usize {
        let (a, b) = (mapping(1), mapping(2));
        let mut px = vec![0u32; 64 * 48];
        let mut l = Canvas::new(&mut px, 64, 48);
        assert!(frame(&mut l, &a, &b, &Transition { kind: t, dir, ms: 500 }, k));
        px.iter().filter(|p| **p == 2).count()
    }

    #[test]
    fn new_transitions_go_from_old_to_new() {
        let all = 64 * 48;
        for (t, d) in [(Kind::Uncover, Direction::Left), (Kind::Split, Direction::Right), (Kind::Split, Direction::Up), (Kind::Dissolve, Direction::Left), (Kind::Zoom, Direction::Left), (Kind::Shape, Direction::Left)] {
            assert_eq!(count(t, d, 0.), 0, "{t:?} starts with the old slide");
            let half = count(t, d, 0.5);
            assert!(half > 0 && half < all, "{t:?} {d:?} halfway: {half}");
            assert_eq!(count(t, d, 1.), all, "{t:?} ends with the new slide");
        }
    }
}
