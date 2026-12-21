//! Device-independent bitmaps (DIB) of the records, and PNG for the painter.
use super::{from, u16_, u32_};
use std::io::Cursor;

/// Most pixels of all the bitmaps of a metafile.
pub const MAX_PIXELS: usize = 64_000_000;

#[derive(Clone)]
pub struct Bitmap {
    pub w: usize,
    pub h: usize,
    /// Four bytes per pixel: red, green, blue and opacity, from the top row.
    pub px: Vec<u8>,
    pub alpha: bool,
    /// The rows of the file go from the bottom up.
    pub upwards: bool,
}

/// What is in a bitmap record.
pub enum Source {
    Pixels(Bitmap),
    /// A PNG or JPEG file kept as it is.
    File(Vec<u8>),
}

impl Bitmap {
    /// The part at (`x`, `y`) of `w` by `h` pixels, or all of it if that part is not inside.
    pub fn part(self, x: f64, y: f64, w: f64, h: f64) -> Bitmap {
        let (x0, y0) = (x.max(0.) as usize, y.max(0.) as usize);
        let (cw, ch) = ((w.abs() as usize).min(self.w.saturating_sub(x0)), (h.abs() as usize).min(self.h.saturating_sub(y0)));
        if cw == 0 || ch == 0 || (cw, ch) == (self.w, self.h) {
            return self;
        }
        let y0 = if self.upwards { self.h - ch - y0 } else { y0 };
        let mut px = Vec::with_capacity(cw * ch * 4);
        for r in y0..y0 + ch {
            let i = (r * self.w + x0) * 4;
            px.extend_from_slice(&self.px[i..i + cw * 4]);
        }
        Bitmap { w: cw, h: ch, px, ..self }
    }
    pub fn each(&mut self, f: impl Fn([u8; 4]) -> [u8; 4]) {
        self.px.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&f([p[0], p[1], p[2], p[3]])));
        self.alpha = true;
    }
    /// Mean colour, for brushes made of a pattern.
    pub fn mean(&self) -> u32 {
        let mut s = [0u64; 3];
        for p in self.px.chunks_exact(4) {
            (0..3).for_each(|k| s[k] += p[k] as u64);
        }
        let n = (self.w * self.h).max(1) as u64;
        ((s[0] / n) << 16 | (s[1] / n) << 8 | s[2] / n) as u32
    }
    pub fn png(self) -> Option<Vec<u8>> {
        let alpha = self.alpha && self.px.chunks_exact(4).any(|p| p[3] != 255);
        png(self.w as u32, self.h as u32, self.px, alpha)
    }
}

/// PNG file of these pixels (four bytes each).
pub fn png(w: u32, h: u32, px: Vec<u8>, alpha: bool) -> Option<Vec<u8>> {
    use image::ImageEncoder;
    let mut o = vec![];
    let e = image::codecs::png::PngEncoder::new_with_quality(Cursor::new(&mut o), image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::Up);
    if alpha {
        e.write_image(&px, w, h, image::ExtendedColorType::Rgba8).ok()?;
    } else {
        let rgb: Vec<u8> = px.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        e.write_image(&rgb, w, h, image::ExtendedColorType::Rgb8).ok()?;
    }
    Some(o)
}

/// Bytes the header and the palette take, when the pixels come right after them.
fn header_len(b: &[u8]) -> usize {
    let head = u32_(b, 0) as usize;
    if head == 12 {
        let bits = u16_(b, 10) as usize;
        return 12 + if bits <= 8 { 3 << bits } else { 0 };
    }
    let (bits, used) = (u16_(b, 14), u32_(b, 32) as usize);
    let palette = if bits > 0 && bits <= 8 { if used > 0 { used.min(256) } else { 1 << bits } } else { 0 };
    let masks = if head == 40 && u32_(b, 16) == 3 { 12 } else { 0 };
    head.saturating_add(4 * palette + masks)
}

/// A DIB with its pixels after the header.
pub fn packed(b: &[u8], left: &mut usize) -> Option<Source> {
    dib(b, from(b, header_len(b)), left)
}

/// Reads a DIB: `b` starts at its header and `bits` are the pixels. `left`: pixels that may
/// still be decoded.
pub fn dib(b: &[u8], bits: &[u8], left: &mut usize) -> Option<Source> {
    let head = u32_(b, 0) as usize;
    let (w, h, depth, method) = match head {
        12 => (u16_(b, 4) as i32, u16_(b, 6) as i16 as i32, u16_(b, 10), 0),
        40..=1024 => (u32_(b, 4) as i32, u32_(b, 8) as i32, u16_(b, 14), u32_(b, 16)),
        _ => return None,
    };
    if matches!(method, 4 | 5) {
        return Some(Source::File(bits.to_vec()));
    }
    let (upwards, w, h) = (h > 0, usize::try_from(w).ok()?, h.unsigned_abs() as usize);
    let n = w.checked_mul(h).filter(|n| *n > 0 && *n <= *left)?;
    let d = depth as usize;
    if !matches!(d, 1 | 4 | 8 | 16 | 24 | 32) {
        return None;
    }
    let row = (w * d).div_ceil(32) * 4;
    let rle = matches!((method, d), (1, 8) | (2, 4));
    // A bitmap that claims more than there is in the file is not worth its memory.
    if !rle && bits.len() < (row * h).min(row * h / 2 + row) || rle && bits.len() < 2 {
        return None;
    }
    if rle && n > bits.len().saturating_mul(2048) {
        return None;
    }
    *left -= n;
    let palette: Vec<[u8; 3]> = if d <= 8 {
        let (at, each) = if head == 12 { (12, 3) } else { (head, 4) };
        (0..1usize << d).map(|k| { let c = from(b, at + k * each); [c.get(2), c.get(1), c.first()].map(|v| v.copied().unwrap_or(0)) }).collect()
    } else {
        vec![]
    };
    let unpacked;
    let (bits, d, row) = if rle {
        unpacked = unrle(bits, w, h, d == 4);
        (&unpacked[..], 8, w)
    } else {
        (bits, d, row)
    };
    let mask = |k: usize| u32_(b, 40 + 4 * k);
    let masks = match (d, method) {
        (16 | 32, 3 | 6) => [mask(0), mask(1), mask(2), if head >= 56 { mask(3) } else { 0 }],
        (16, _) => [0x7C00, 0x3E0, 0x1F, 0],
        _ => [0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000],
    };
    let mut px = vec![255u8; n * 4];
    let mut alpha = false;
    for y in 0..h {
        let line = from(bits, y * row);
        let line = &line[..line.len().min(row)];
        let at = if upwards { h - 1 - y } else { y } * w * 4;
        let out = &mut px[at..at + w * 4];
        match d {
            24 => out.chunks_exact_mut(4).zip(line.chunks_exact(3)).for_each(|(o, c)| (o[0], o[1], o[2]) = (c[2], c[1], c[0])),
            32 if masks[..3] == [0xFF_0000, 0xFF00, 0xFF] => {
                for (o, c) in out.chunks_exact_mut(4).zip(line.chunks_exact(4)) {
                    o.copy_from_slice(&[c[2], c[1], c[0], c[3]]);
                    alpha |= c[3] != 0;
                }
            }
            16 | 32 => {
                for (k, o) in out.chunks_exact_mut(4).enumerate() {
                    let v = if d == 16 { u16_(line, 2 * k) as u32 } else { u32_(line, 4 * k) };
                    for c in 0..3 {
                        o[c] = channel(v, masks[c]);
                    }
                    o[3] = if masks[3] != 0 { channel(v, masks[3]) } else { 0 };
                    alpha |= o[3] != 0;
                }
            }
            _ => {
                for (k, o) in out.chunks_exact_mut(4).enumerate() {
                    let v = line.get(k * d / 8).copied().unwrap_or(0) as usize;
                    let i = v >> (8 - d - k * d % 8) & ((1 << d) - 1);
                    o[..3].copy_from_slice(&palette.get(i).copied().unwrap_or_default());
                }
            }
        }
    }
    // The fourth byte is only opacity if somebody filled it in.
    if !alpha {
        px.chunks_exact_mut(4).for_each(|p| p[3] = 255);
    }
    Some(Source::Pixels(Bitmap { w, h, px, alpha, upwards }))
}

/// The bits of `v` under `mask`, as 0 to 255.
fn channel(v: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let s = mask.trailing_zeros();
    let max = (mask >> s) as u64;
    (((v & mask) >> s) as u64 * 255 / max) as u8
}

/// Run-length encoded rows, to one byte per pixel.
fn unrle(b: &[u8], w: usize, h: usize, four: bool) -> Vec<u8> {
    let mut o = vec![0u8; w * h];
    let (mut x, mut y, mut i) = (0usize, 0usize, 0usize);
    let mut put = |x: &mut usize, y: usize, v: u8| {
        if *x < w && y < h {
            o[y * w + *x] = v;
        }
        *x += 1;
    };
    let nibble = |v: u8, k: usize| if !four { v } else if k % 2 == 0 { v >> 4 } else { v & 15 };
    while let Some(&[n, v]) = b.get(i..i + 2) {
        i += 2;
        match (n, v) {
            (0, 0) => (x, y) = (0, y + 1),
            (0, 1) => break,
            (0, 2) => {
                x += *b.get(i).unwrap_or(&0) as usize;
                y += *b.get(i + 1).unwrap_or(&0) as usize;
                i += 2;
            }
            (0, n) => {
                let bytes = if four { (n as usize).div_ceil(2) } else { n as usize };
                for k in 0..n as usize {
                    let v = b.get(i + if four { k / 2 } else { k }).copied().unwrap_or(0);
                    put(&mut x, y, nibble(v, k));
                }
                i += bytes + bytes % 2;
            }
            (n, v) => (0..n as usize).for_each(|k| put(&mut x, y, nibble(v, k))),
        }
        if y >= h {
            break;
        }
    }
    o
}
