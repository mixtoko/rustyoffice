//! A drawing with nothing behind it, from the same drawing over white and over black.

use crate::{Canvas, Command, Painter};

/// Pixels for each unit of a drawing, and the most on a side.
const DETAIL: f32 = 3.;
const MAX_SIDE: f32 = 2000.;

/// A piece of a drawing, as a PNG.
pub fn png(cmds: &[Command], [l, t, w, h]: [f32; 4], painter: &mut Painter) -> Option<Vec<u8>> {
    // Also if it is not a number.
    if !(w >= 1. && h >= 1.) {
        return None;
    }
    let k = DETAIL.min(MAX_SIDE / w.max(h));
    let (pw, ph) = (((w * k).round() as usize).max(1), ((h * k).round() as usize).max(1));
    let mut over = |color: u32| {
        let mut px = vec![color; pw * ph];
        painter.paint(&mut Canvas::new(&mut px, pw, ph), cmds, k, -l * k, -t * k);
        px
    };
    let (light, dark) = (over(0xFFFFFF), over(0));
    crate::image_write::fast_png(&pixels(&light, &dark), pw as u32, ph as u32)
}
/// Colour and opacity of each pixel, as RGBA.
pub fn pixels(white: &[u32], black: &[u32]) -> Vec<u8> {
    let mut o = vec![0; white.len() * 4];
    for ((d, w), b) in o.chunks_exact_mut(4).zip(white).zip(black) {
        let c = |v: u32, s: u32| (v >> s & 0xFF) as i32;
        // The channel that changes least says it best.
        let see = [16, 8, 0].map(|s| c(*w, s) - c(*b, s)).into_iter().min().unwrap_or(0).clamp(0, 255);
        let a = 255 - see;
        if a > 0 {
            for (k, s) in [16, 8, 0].into_iter().enumerate() {
                d[k] = (c(*b, s) * 255 / a).clamp(0, 255) as u8;
            }
            d[3] = a as u8;
        }
    }
    o
}
