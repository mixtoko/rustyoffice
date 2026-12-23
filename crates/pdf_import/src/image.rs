//! Image XObjects and inline images to files a drawing can hold: JPEG data as it is, the rest
//! decoded to 8-bit samples and written as PNG, with soft masks, stencil masks and colour-key
//! masks as alpha.
use crate::color::Space;
use crate::content::Paint;
use crate::file::File;
use crate::filters::Codec;
use crate::object::{Dict, Obj, Stream};
use std::io::Write;

/// Largest image decoded, in pixels.
pub const MAX_PIXELS: usize = 32 << 20;
/// Largest image decoded, in samples (pixels by components).
const MAX_SAMPLES: usize = 128 << 20;

pub struct Picture {
    pub data: Vec<u8>,
    pub png: bool,
    /// Pixels of a PNG written.
    pub pixels: usize,
}

/// An image read: JPEG data as it is, or pixels to write as PNG at some size.
pub enum Decoded {
    Jpeg(Vec<u8>),
    Pixels(Pixels),
}

impl Decoded {
    /// The picture, with at most `max_pixels` pixels.
    pub fn encode(&self, max_pixels: usize) -> Picture {
        match self {
            Decoded::Jpeg(d) => Picture { data: d.clone(), png: false, pixels: 0 },
            Decoded::Pixels(p) if p.w * p.h <= max_pixels.max(1) => Picture { data: png(p), png: true, pixels: p.w * p.h },
            Decoded::Pixels(p) => {
                let p = smaller(p, max_pixels);
                Picture { data: png(&p), png: true, pixels: p.w * p.h }
            }
        }
    }
}

/// Bytes the data of an image of `w`×`h` takes, with some room (a predictor adds a byte to
/// each row): more is not read.
fn data_cap(w: usize, h: usize, comps: usize, bpc: usize) -> usize {
    let n = w.saturating_mul(comps).saturating_mul(bpc).div_ceil(8).saturating_mul(h);
    n.saturating_add(n / 8).saturating_add(h).saturating_add(4096)
}

/// Samples of an image: `n` bytes per pixel (1 grey, 2 grey and alpha, 3 RGB, 4 RGBA).
pub struct Pixels {
    w: usize,
    h: usize,
    n: usize,
    v: Vec<u8>,
}

fn get(d: &Dict, k: &[u8], f: &File) -> Option<i64> {
    d.get(k).and_then(|x| f.resolve(x).as_i64())
}

/// `bpc`-bit samples of each row to bytes 0..=255 (or the raw index for `index`).
fn unpack(data: &[u8], w: usize, h: usize, comps: usize, bpc: usize, index: bool) -> Option<Vec<u8>> {
    let row = (w * comps * bpc).div_ceil(8);
    // Short data: what is missing is black, as most readers do; but not when there is next to
    // nothing (a few bytes must not become a huge picture).
    if data.len() < row || data.len().saturating_mul(100) < row.saturating_mul(h) {
        return None;
    }
    let mut out = Vec::with_capacity(w * h * comps);
    let max = ((1u32 << bpc.min(16)) - 1) as f32;
    for y in 0..h {
        let r = data.get(y * row..(y * row + row).min(data.len())).unwrap_or(&[]);
        for i in 0..w * comps {
            let v = match bpc {
                8 => r.get(i).copied().unwrap_or(0) as u32,
                16 => r.get(2 * i).copied().unwrap_or(0) as u32,
                1 | 2 | 4 => {
                    let bit = i * bpc;
                    let b = r.get(bit / 8).copied().unwrap_or(0) as u32;
                    (b >> (8 - bpc - bit % 8)) & ((1 << bpc) - 1)
                }
                _ => return None,
            };
            out.push(if index || bpc == 8 || bpc == 16 { v as u8 } else { (v as f32 / max * 255.).round() as u8 });
        }
    }
    Some(out)
}

/// The image's samples, by its colour space, with its own Decode array.
fn samples(f: &File, d: &Dict, data: &[u8], space: &Space, (w, h, bpc): (usize, usize, usize)) -> Option<Pixels> {
    let decode: Vec<f64> = d.get(b"Decode").map(|x| f.resolve(x)).and_then(|a| a.as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).collect())).unwrap_or_default();
    let comps = space.components();
    let index = matches!(space, Space::Indexed { .. });
    let raw = unpack(data, w, h, comps, bpc, index)?;
    let inverted = decode.len() >= 2 && decode[0] > decode[1];
    let px = match space {
        Space::Gray => Pixels { w, h, n: 1, v: if inverted { raw.iter().map(|x| 255 - x).collect() } else { raw } },
        Space::Rgb => Pixels { w, h, n: 3, v: raw },
        s => {
            // Through the colour space: one component by a table of its 256 values (an index,
            // or a tint), the rest one pixel at a time (the last one kept, for flat areas).
            let mut v = Vec::with_capacity(w * h * 3);
            let mut lut: Vec<Option<u32>> = vec![None; 256];
            let mut c: Vec<f64> = Vec::with_capacity(comps);
            let mut last: Option<(Vec<u8>, u32)> = None;
            for p in raw.chunks_exact(comps) {
                let rgb = if comps == 1 {
                    *lut[p[0] as usize].get_or_insert_with(|| s.rgb(&[if index { p[0] as f64 } else { p[0] as f64 / 255. }]))
                } else if let Some((_, rgb)) = last.as_ref().filter(|l| l.0 == p) {
                    *rgb
                } else {
                    c.clear();
                    c.extend(p.iter().map(|x| *x as f64 / 255.));
                    let rgb = s.rgb(&c);
                    last = Some((p.to_vec(), rgb));
                    rgb
                };
                v.extend_from_slice(&[(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8]);
            }
            Pixels { w, h, n: 3, v }
        }
    };
    Some(px)
}

/// A mask (soft or stencil) as one byte of alpha per pixel at `w`×`h`.
fn alpha(f: &File, s: &Stream, w: usize, h: usize, stencil: bool) -> Option<Vec<u8>> {
    let d = &s.dict;
    let mw = get(d, b"Width", f)?.clamp(1, 1 << 20) as usize;
    let mh = get(d, b"Height", f)?.clamp(1, 1 << 20) as usize;
    if !affordable(f, mw, mh, 1) {
        return None;
    }
    let bpc = if stencil { 1 } else { get(d, b"BitsPerComponent", f).unwrap_or(8).clamp(1, 16) as usize };
    let (data, codec) = f.decode_image(s, data_cap(mw, mh, 1, bpc))?;
    let (data, bpc, mw, mh) = match codec {
        Codec::None => (data, bpc, mw, mh),
        Codec::Jpx if !stencil => {
            let j = crate::jpx::decode(f, &data, false).filter(|j| j.n == 1)?;
            (j.v, 8, j.w, j.h)
        }
        Codec::Ccitt | Codec::Jbig2 => (crate::bilevel::decode(f, s, &data, codec, mw, mh)?, 1, mw, mh),
        _ => return None,
    };
    let mut m = unpack(&data, mw, mh, 1, bpc, false)?;
    let decode = d.get(b"Decode").and_then(|x| x.as_array()).and_then(|a| a.first()).and_then(|x| x.as_f64()).unwrap_or(0.);
    // A stencil /Mask hides where it is 1; a soft mask is the alpha itself.
    if stencil == (decode == 0.) {
        m.iter_mut().for_each(|x| *x = 255 - *x);
    }
    Some(resample(&m, mw, mh, w, h))
}

/// Whether an image of `w`×`h` with `comps` components may be decoded, counting it against
/// what the document may decode in all.
fn affordable(f: &File, w: usize, h: usize, comps: usize) -> bool {
    affordable_at(f, w, h, comps, comps)
}

/// [`affordable`], counting each pixel as `weight` against the document.
fn affordable_at(f: &File, w: usize, h: usize, comps: usize, weight: usize) -> bool {
    let px = w.saturating_mul(h);
    px <= MAX_PIXELS && px.saturating_mul(comps.max(1)) <= MAX_SAMPLES && f.spend_samples(px.saturating_mul(weight.max(1)))
}

/// The pixels scaled down (nearest neighbour) to at most `max` of them.
fn smaller(p: &Pixels, max: usize) -> Pixels {
    let k = (max.max(1) as f64 / (p.w * p.h) as f64).sqrt();
    let (w, h) = (((p.w as f64 * k) as usize).max(1), ((p.h as f64 * k) as usize).max(1));
    let n = p.n;
    let mut v = Vec::with_capacity(w * h * n);
    for y in 0..h {
        let sy = (y * p.h / h).min(p.h - 1);
        for x in 0..w {
            let sx = (x * p.w / w).min(p.w - 1);
            let at = (sy * p.w + sx) * n;
            v.extend_from_slice(&p.v[at..at + n]);
        }
    }
    Pixels { w, h, n, v }
}

fn resample(m: &[u8], mw: usize, mh: usize, w: usize, h: usize) -> Vec<u8> {
    if mw == w && mh == h {
        return m.to_vec();
    }
    let mut o = Vec::with_capacity(w * h);
    for y in 0..h {
        let sy = (y * mh / h).min(mh - 1);
        for x in 0..w {
            o.push(m[sy * mw + (x * mw / w).min(mw - 1)]);
        }
    }
    o
}

/// The image read, flipped (`flip`: horizontally, vertically) and cut to `crop` (fractions of
/// the image: left, top, right, bottom). JPEG data is given as it is, not cut, unless it has a
/// mask, is flipped or `cut` asks for it. An error if it cannot be shown.
pub fn picture(f: &File, s: &Stream, paint: Paint, res: Option<&Dict>, flip: (bool, bool), crop: [f64; 4], cut: bool) -> Result<Decoded, &'static str> {
    let d = &s.dict;
    let stencil = d.get(b"ImageMask").is_some_and(|x| *f.resolve(x) == Obj::Bool(true));
    let mut w = get(d, b"Width", f).unwrap_or(0).clamp(0, 1 << 20) as usize;
    let mut h = get(d, b"Height", f).unwrap_or(0).clamp(0, 1 << 20) as usize;
    let mut bpc = if stencil { 1 } else { get(d, b"BitsPerComponent", f).unwrap_or(8).clamp(1, 16) as usize };
    let mut space = if stencil { Space::Gray } else { d.get(b"ColorSpace").map(|c| Space::load(f, c, res, 0)).unwrap_or(Space::Gray) };
    let mut comps = space.components();
    // What could not be decoded is not inflated (JPEG data is kept whatever its size).
    let jpeg = match d.get(b"Filter").map(|x| f.resolve(x)).as_deref() {
        Some(Obj::Name(n)) => n == b"DCTDecode" || n == b"DCT",
        Some(Obj::Array(a)) => a.iter().any(|n| matches!(n.as_name(), Some(b"DCTDecode" | b"DCT"))),
        _ => false,
    };
    let px = w.saturating_mul(h);
    if !jpeg && (px == 0 || px > MAX_PIXELS || px.saturating_mul(comps) > MAX_SAMPLES) {
        return Err("an image is too large");
    }
    let masked = [&b"SMask"[..], b"Mask"].iter().any(|k| d.get(k).is_some_and(|x| f.resolve(x).as_stream().is_some()));
    let (mut data, codec) = f.decode_image(s, data_cap(w.max(1), h.max(1), comps, bpc)).ok_or("an image could not be read")?;
    match codec {
        Codec::Dct => {
            if cut || flip.1 || masked {
                if let Some(mut px) = jpeg_pixels(f, &data) {
                    if let Some(m) = mask(f, d, px.w, px.h) {
                        px = with_alpha(px, m);
                    }
                    return Ok(Decoded::Pixels(transform(px, flip, crop)));
                }
            }
            return Ok(Decoded::Jpeg(data));
        }
        Codec::None => {}
        // Its size, its bits and, if they are not given, its colours are its own.
        Codec::Jpx => {
            let index = matches!(space, Space::Indexed { .. });
            let mut j = crate::jpx::decode(f, &data, index).filter(|_| !stencil).ok_or("an image could not be read")?;
            if d.get(b"ColorSpace").is_none() {
                space = match j.n {
                    1 | 2 => Space::Gray,
                    4 => Space::Cmyk,
                    _ => Space::Rgb,
                };
                comps = space.components();
            }
            if j.n < comps {
                return Err("an image could not be read");
            }
            // One more is its own alpha, which does not count unless it is asked for.
            if j.n > comps {
                j.v = j.v.chunks_exact(j.n).flat_map(|p| &p[..comps]).copied().collect();
            }
            (data, w, h, bpc) = (j.v, j.w, j.h, 8);
        }
        // One bit per pixel, whatever it says.
        Codec::Ccitt | Codec::Jbig2 => {
            if comps != 1 || !affordable(f, w, h, 1) {
                return Err("an image could not be read");
            }
            bpc = 1;
            data = crate::bilevel::decode(f, s, &data, codec, w, h).ok_or("an image could not be read")?;
        }
    }
    // Counted before it is decoded: the bytes written for each pixel, and what turning its
    // components to RGB costs beyond that.
    let weight = match space {
        _ if stencil => 4,
        Space::Gray => 1,
        _ => 3 + comps * (space.cost() - 1),
    };
    // (Those of fax and JBIG2 have been, to decode them.)
    let counted = matches!(codec, Codec::Ccitt | Codec::Jbig2) && weight == 1;
    if w == 0 || h == 0 || !counted && !affordable_at(f, w, h, if stencil { 1 } else { comps }, weight) {
        return Err("an image is too large");
    }
    let mut px = if stencil {
        let m = unpack(&data, w, h, 1, 1, false).ok_or("an image could not be read")?;
        let painted_is_zero = d.get(b"Decode").and_then(|x| x.as_array()).and_then(|a| a.first()).and_then(|x| x.as_f64()).unwrap_or(0.) == 0.;
        let (r, g, b) = ((paint.rgb >> 16) as u8, (paint.rgb >> 8) as u8, paint.rgb as u8);
        let a = (paint.alpha * 255.) as u8;
        let v = m.iter().flat_map(|x| [r, g, b, if (*x == 0) == painted_is_zero { a } else { 0 }]).collect();
        Pixels { w, h, n: 4, v }
    } else {
        samples(f, d, &data, &space, (w, h, bpc)).ok_or("an image could not be read")?
    };
    if !stencil {
        let (w, h) = (px.w, px.h);
        let mask = match mask(f, d, w, h) {
            Some(m) => Some(m),
            None => match d.get(b"Mask").map(|x| f.resolve(x)).as_deref() {
                Some(Obj::Array(a)) => {
                    // Colour-key masking, on the samples before decoding.
                    let ranges: Vec<i64> = a.iter().filter_map(|x| x.as_i64()).collect();
                    let index = matches!(space, Space::Indexed { .. });
                    unpack(&data, w, h, comps, bpc, true).filter(|_| ranges.len() >= 2 * comps).map(|raw| {
                        let scale = |v: u8| if bpc < 8 && !index { v as i64 } else { v as i64 };
                        raw.chunks_exact(comps).map(|p| if p.iter().enumerate().all(|(k, v)| (ranges[2 * k]..=ranges[2 * k + 1]).contains(&scale(*v))) { 0 } else { 255 }).collect()
                    })
                }
                _ => None,
            },
        };
        if let Some(m) = mask {
            px = with_alpha(px, m);
        }
    }
    Ok(Decoded::Pixels(transform(px, flip, crop)))
}

/// The soft mask or the stencil of an image, as its alpha.
fn mask(f: &File, d: &Dict, w: usize, h: usize) -> Option<Vec<u8>> {
    let get = |k: &[u8]| d.get(k).map(|x| f.resolve(x)).and_then(|m| m.as_stream().cloned());
    match get(b"SMask") {
        Some(m) => alpha(f, &m, w, h, false),
        None => alpha(f, &*get(b"Mask")?, w, h, true),
    }
}

fn with_alpha(px: Pixels, m: Vec<u8>) -> Pixels {
    let n = px.n;
    let mut v = Vec::with_capacity(px.w * px.h * (n + 1));
    for (p, a) in px.v.chunks_exact(n).zip(m) {
        v.extend_from_slice(p);
        v.push(a);
    }
    Pixels { w: px.w, h: px.h, n: n + 1, v }
}

/// JPEG data to pixels, for what cannot be done with it as it is.
fn jpeg_pixels(f: &File, b: &[u8]) -> Option<Pixels> {
    let (w, h) = render::image_read::dimensions(b)?;
    let (w, h) = (w as usize, h as usize);
    // It is decoded and written again.
    if w == 0 || h == 0 || !affordable_at(f, w, h, 3, 8) {
        return None;
    }
    let i = render::image_read::decode(b)?;
    let (w, h) = (i.width() as usize, i.height() as usize);
    Some(match i {
        image::DynamicImage::ImageLuma8(p) => Pixels { w, h, n: 1, v: p.into_raw() },
        i => Pixels { w, h, n: 3, v: i.into_rgb8().into_raw() },
    })
}

/// Size of a JPEG at its own resolution, in points: what the cuts of a picture are given in.
pub fn jpeg_size(b: &[u8]) -> Option<(f64, f64)> {
    let be = |i: usize| b.get(i..i + 2).map(|x| u16::from_be_bytes([x[0], x[1]]) as usize);
    let (mut dx, mut dy) = (96., 96.);
    let mut i = 2;
    while i + 9 < b.len() {
        if b[i] != 0xFF {
            i += 1;
            continue;
        }
        let (m, len) = (b[i + 1], be(i + 2)?);
        if m == 0xE0 && b.get(i + 4..i + 9) == Some(b"JFIF\0") {
            let (x, y) = (be(i + 12)? as f64, be(i + 14)? as f64);
            let k = match b[i + 11] {
                1 => 1.,
                2 => 2.54,
                _ => 0.,
            };
            if x > 1. && y > 1. && k > 0. {
                (dx, dy) = (x * k, y * k);
            }
        }
        if matches!(m, 0xC0..=0xCF) && !matches!(m, 0xC4 | 0xC8 | 0xCC) {
            return Some((be(i + 7)? as f64 / dx * 72., be(i + 5)? as f64 / dy * 72.));
        }
        i += 2 + len;
    }
    None
}

fn transform(p: Pixels, flip: (bool, bool), crop: [f64; 4]) -> Pixels {
    let (w, h, n) = (p.w, p.h, p.n);
    let x0 = ((crop[0] * w as f64).floor().max(0.) as usize).min(w - 1);
    let y0 = ((crop[1] * h as f64).floor().max(0.) as usize).min(h - 1);
    let x1 = ((crop[2] * w as f64).ceil() as usize).clamp(x0 + 1, w);
    let y1 = ((crop[3] * h as f64).ceil() as usize).clamp(y0 + 1, h);
    if !flip.0 && !flip.1 && (x0, y0, x1, y1) == (0, 0, w, h) {
        return p;
    }
    let mut v = Vec::with_capacity((x1 - x0) * (y1 - y0) * n);
    for y in y0..y1 {
        let sy = if flip.1 { h - 1 - y } else { y };
        for x in x0..x1 {
            let sx = if flip.0 { w - 1 - x } else { x };
            let i = (sy * w + sx) * n;
            v.extend_from_slice(&p.v[i..i + n]);
        }
    }
    Pixels { w: x1 - x0, h: y1 - y0, n, v }
}

fn crc32(parts: &[&[u8]]) -> u32 {
    static T: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let t = T.get_or_init(|| {
        let mut t = [0u32; 256];
        for (n, x) in t.iter_mut().enumerate() {
            let mut c = n as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            *x = c;
        }
        t
    });
    let mut c = 0xFFFF_FFFFu32;
    for p in parts {
        for b in *p {
            c = t[((c ^ *b as u32) & 0xFF) as usize] ^ (c >> 8);
        }
    }
    c ^ 0xFFFF_FFFF
}

fn png(p: &Pixels) -> Vec<u8> {
    let color = match p.n {
        1 => 0,
        2 => 4,
        3 => 2,
        _ => 6,
    };
    let mut raw = Vec::with_capacity((p.w * p.n + 1) * p.h);
    for r in p.v.chunks_exact(p.w * p.n) {
        raw.push(0);
        raw.extend_from_slice(r);
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    // Writing to memory does not fail.
    let _ = z.write_all(&raw);
    let idat = z.finish().unwrap_or_default();
    let mut o = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], data: &[u8]| {
        o.extend_from_slice(&(data.len() as u32).to_be_bytes());
        o.extend_from_slice(kind);
        o.extend_from_slice(data);
        o.extend_from_slice(&crc32(&[kind, data]).to_be_bytes());
    };
    let mut ihdr = vec![];
    ihdr.extend_from_slice(&(p.w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(p.h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, color, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &idat);
    chunk(b"IEND", &[]);
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_and_png() {
        assert_eq!(crc32(&[b"IEND"]), 0xAE42_6082);
        let p = Pixels { w: 2, h: 1, n: 3, v: vec![255, 0, 0, 0, 0, 255] };
        let b = png(&p);
        assert!(b.starts_with(b"\x89PNG") && b.ends_with(&[0xAE, 0x42, 0x60, 0x82]));
        assert_eq!(unpack(&[0b1010_0000], 3, 1, 1, 1, false).unwrap(), [255, 0, 255]);
        assert_eq!(unpack(&[0x1F], 2, 1, 1, 4, true).unwrap(), [1, 15]);
        let t = transform(Pixels { w: 2, h: 2, n: 1, v: vec![1, 2, 3, 4] }, (true, false), [0., 0.5, 1., 1.]);
        assert_eq!((t.w, t.h, t.v), (2, 1, vec![4, 3]));
        assert_eq!(resample(&[0, 255], 2, 1, 4, 1), [0, 0, 255, 255]);
    }
}
