//! A drawing with nothing behind it, from the same drawing over white and over black.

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
