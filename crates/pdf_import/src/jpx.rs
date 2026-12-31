//! JPEG 2000 pictures. The decoder asks for memory for whatever the headers say (a picture of
//! two hundred bytes can declare millions of tiles, precincts and layers), so they are gone
//! through here first: only files whose every header is understood get to it, with what they
//! will need worked out and within limits.
use crate::file::File;
use hayro_jpeg2000::{CancelHandle, DecodeSettings, DecoderContext, Image};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// Largest side.
const MAX_SIDE: u32 = 1 << 20;
/// Samples decoded (a page at 300 dpi in colour fits): a larger picture is decoded at half its size, or a quarter...
const MAX_SAMPLES: usize = 27 << 20;
/// Tiles by components: the decoder keeps the headers of each.
const MAX_TILES: usize = 1 << 14;
/// Memory for the blocks of a tile, besides its samples.
const MAX_BLOCKS: usize = 64 << 20;
/// Decompositions. Five are usual.
const MAX_LEVELS: u8 = 16;
/// Bytes of a table of quantization steps: three for each decomposition, and one.
const MAX_STEPS: usize = 2 * (3 * 32 + 1) + 1;
/// Samples each one counts as against what the document may decode: they cost more than others.
const WEIGHT: usize = 4;
/// Time for all the pictures of a document, and what each sample adds to it (a few bytes can
/// ask for a hundred passes over every sample).
pub const TIME: Duration = Duration::from_secs(5);
const TIME_PER_SAMPLE: Duration = Duration::from_nanos(200);

/// A picture decoded: `n` interleaved components of 8 bits.
pub struct Jpx {
    pub w: usize,
    pub h: usize,
    pub n: usize,
    pub v: Vec<u8>,
}

/// What the headers say.
#[derive(Debug, PartialEq)]
struct Shape {
    w: u32,
    h: u32,
    n: usize,
    /// Halvings that can be left undone.
    levels: u8,
    /// Part of its data is missing.
    cut: bool,
}

fn be16(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize)
}
fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The coded picture, out of the boxes of a JP2 file if it is in one. Those of a palette say
/// that its samples are not colours: such a picture is not taken.
fn codestream(b: &[u8]) -> Option<&[u8]> {
    if b.starts_with(&[0xFF, 0x4F]) {
        return Some(b);
    }
    let mut at = 0;
    while let Some(kind) = b.get(at + 4..at + 8) {
        let (from, len) = match be32(b, at)? as usize {
            0 => (8, b.len() - at),
            1 if be32(b, at + 8)? == 0 => (16, be32(b, at + 12)? as usize),
            1 => return None,
            n => (8, n),
        };
        // What goes on past the end is cut.
        let end = at.checked_add(len)?.min(b.len());
        let inside = b.get(at + from..end)?;
        match kind {
            b"jp2c" => return Some(inside),
            b"jp2h" if inside.windows(4).any(|w| w == b"pclr") => return None,
            _ => {}
        }
        at = end;
    }
    None
}

/// The next marker and its segment, as long as it says.
fn segment<'b>(b: &'b [u8], at: &mut usize) -> Option<(u8, &'b [u8])> {
    let m = be16(b, *at)?;
    let len = be16(b, *at + 2)?;
    let s = b.get(*at + 4..(*at + 2).checked_add(len)?)?;
    *at += 2 + len;
    (m >> 8 == 0xFF).then_some((m as u8, s))
}

/// Goes through every header of a coded picture, up to where the decoder reads. `None` if it
/// asks for too much, or has something that changes what it asks for along the way (it is
/// allowed, but nobody writes it).
fn look(b: &[u8]) -> Option<Shape> {
    if !b.starts_with(&[0xFF, 0x4F]) {
        return None;
    }
    let mut at = 2;
    let (0x51, siz) = segment(b, &mut at)? else { return None };
    let (w, h, tw, th) = (be32(siz, 2)?, be32(siz, 6)?, be32(siz, 18)?, be32(siz, 22)?);
    let n = be16(siz, 34)?;
    // Neither the picture nor its tiles start anywhere but at the corner.
    if siz.get(10..18)? != [0; 8] || siz.get(26..34)? != [0; 8] || siz.len() != 36 + 3 * n {
        return None;
    }
    if w == 0 || h == 0 || tw == 0 || th == 0 || w > MAX_SIDE || h > MAX_SIDE || !(1..=5).contains(&n) {
        return None;
    }
    // All with as many samples, or the first and some with fewer.
    if siz[36..].chunks_exact(3).any(|c| !(1..=4).contains(&c[1]) || !(1..=4).contains(&c[2]) || (c[0] & 0x7F) + 1 > 16) || siz[37..39] != [1, 1] {
        return None;
    }
    let tiles = w.div_ceil(tw) as usize * h.div_ceil(th) as usize;
    if tiles.saturating_mul(n) > MAX_TILES {
        return None;
    }
    let mut cod = None;
    while be16(b, at)? != 0xFF90 {
        match segment(b, &mut at)? {
            (0x52, s) if cod.is_none() => cod = Some(s),
            (0x5C, s) if steps(s) => {}
            // That of a component, after its number.
            (0x5D, [_, s @ ..]) if steps(s) => {}
            // Lengths of the tiles, places of the components and comments.
            (0x55 | 0x63 | 0x64, _) => {}
            _ => return None,
        }
    }
    let cod = cod?;
    let levels = *cod.get(5)?;
    let sizes = cod.get(10..)?;
    if levels > MAX_LEVELS || sizes.len() != if cod[0] & 1 != 0 { levels as usize + 1 } else { 0 } {
        return None;
    }
    if blocks(cod, sizes, w.min(tw), h.min(th), b.len())?.saturating_mul(n) > MAX_BLOCKS {
        return None;
    }
    // The parts of the tiles: nothing but comments and lengths before their data.
    let (mut seen, mut cut) = (vec![false; tiles], false);
    while be16(b, at) == Some(0xFF90) {
        let start = at;
        let (_, sot) = segment(b, &mut at)?;
        if sot.len() != 8 {
            return None;
        }
        let len = be32(sot, 2)? as usize;
        let end = if len == 0 { b.len() } else { start.checked_add(len)? };
        if let Some(t) = be16(sot, 0).and_then(|t| seen.get_mut(t)) {
            *t = true;
        }
        // One without a length goes up to the mark of the end.
        cut |= end > b.len() || len == 0 && !b[b.len().saturating_sub(16)..].windows(2).any(|w| w == [0xFF, 0xD9]);
        while be16(b, at)? != 0xFF93 {
            let (0x58 | 0x64, _) = segment(b, &mut at)? else { return None };
        }
        if at + 2 > end {
            return None;
        }
        at = end;
    }
    cut |= seen.contains(&false);
    Some(Shape { w, h, n, levels, cut })
}

/// Whether a table of quantization steps is as long as the decoder reads it.
fn steps(s: &[u8]) -> bool {
    s.len() <= MAX_STEPS
        && match s.first().map(|x| x & 0x1F) {
            Some(0) => true,
            Some(1) => s.len() == 3,
            Some(2) => s.len() % 2 == 1,
            _ => false,
        }
}

/// Memory for the blocks of one component of a tile of `w`×`h`, about, from above.
fn blocks(cod: &[u8], sizes: &[u8], w: u32, h: u32, data: usize) -> Option<usize> {
    let layers = be16(cod, 2)?;
    let (levels, cw, ch) = (cod[5], *cod.get(6)?, *cod.get(7)?);
    if !(1..=32).contains(&layers) || cw > 8 || ch > 8 || cw + ch > 8 {
        return None;
    }
    // A block can be cut in a piece for each pass, if the style says so; each piece takes some
    // bits of the data.
    let pieces = if *cod.get(8)? & 5 != 0 { 94 } else { 0 };
    let (mut parts, mut all) = (0usize, 0usize);
    for r in 0..=levels {
        let (pw, ph) = sizes.get(r as usize).map_or((15, 15), |p| (p & 15, p >> 4));
        // Each decomposition has three bands of half its size; the last, what is left.
        let (bands, half) = if r == 0 { (1, 0) } else { (3, 1) };
        if pw < half || ph < half {
            return None;
        }
        let down = |x: u32| x.div_ceil(1 << (levels - r + half)) as usize;
        let (bw, bh) = (down(w), down(h));
        let (pw, ph) = ((pw - half) as u32, (ph - half) as u32);
        let count = |x: usize, size: u32| (x >> size) + 2;
        parts += bands * count(bw, pw) * count(bh, ph);
        all += bands * count(bw, pw.min(cw as u32 + 2)) * count(bh, ph.min(ch as u32 + 2));
    }
    let cut = (all.saturating_mul(pieces)).min(data.saturating_mul(3));
    // The block with its two trees; its layers with a piece of each; a precinct.
    Some(all.saturating_mul(400 + 64 * layers).saturating_add(cut.saturating_mul(32)).saturating_add(parts.saturating_mul(256)))
}

/// Decodes a picture. `index`: its samples are those of a palette, not amounts.
pub fn decode(f: &File, b: &[u8], index: bool) -> Option<Jpx> {
    let b = codestream(b)?;
    let s = look(b)?;
    // How many times it is halved to fit.
    let samples = |k: u8| s.w.div_ceil(1 << k) as usize * s.h.div_ceil(1 << k) as usize * s.n;
    let k = (0..=s.levels).find(|k| samples(*k) <= MAX_SAMPLES)?;
    if index && (k > 0 || s.n != 1) || !f.spend_samples(samples(k).saturating_mul(WEIGHT)) {
        return None;
    }
    let left = f.jpx_time.get() + TIME_PER_SAMPLE * samples(k) as u32;
    let (cancel, start) = (f.cancel.borrow().clone(), Instant::now());
    let stop = move || start.elapsed() > left || cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed));
    let set = DecodeSettings {
        resolve_palette_indices: false,
        strict: false,
        target_resolution: (k > 0).then(|| (s.w >> k, s.h >> k)),
        cancel: Some(CancelHandle::new(stop)),
    };
    let r = (|| {
        let i = Image::new(b, &set).ok()?;
        let (w, h) = (i.width() as usize, i.height() as usize);
        // Halved as many times as it was asked to.
        if (w * h).checked_mul(s.n)? > MAX_SAMPLES {
            return None;
        }
        let mut c = DecoderContext::default();
        let d = i.decode(&mut c).ok()?;
        let planes = d.components();
        if planes.len() != s.n || planes.iter().any(|p| p.samples().len() != w * h) {
            return None;
        }
        let mut v = vec![0; w * h * s.n];
        for (k, p) in planes.iter().enumerate() {
            let scale = if index { 1. } else { 255. / ((1u32 << p.bit_depth()) - 1) as f32 };
            for (o, x) in v[k..].iter_mut().step_by(s.n).zip(p.samples()) {
                *o = (x * scale + 0.5) as u8;
            }
        }
        Some(Jpx { w, h, n: s.n, v })
    })();
    f.jpx_time.set(left.saturating_sub(start.elapsed()));
    if s.cut && r.is_some() {
        f.cut_picture.set(true);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{assemble, sample_objects};

    const COLOR: &[u8] = include_bytes!("../tests/fixtures/color.jp2");
    const GREY: &[u8] = include_bytes!("../tests/fixtures/grey.j2k");

    fn read(b: &[u8]) -> Option<Jpx> {
        let d = crate::Document::open(assemble(&sample_objects(), "/Root 1 0 R"), None).ok()?;
        decode(&d.file, b, false)
    }

    /// Without loss, so each sample is that of the picture they were made from.
    #[test]
    fn pictures() {
        let j = read(COLOR).unwrap();
        assert_eq!((j.w, j.h, j.n), (60, 44, 3));
        let v: Vec<u8> = (0..44).flat_map(|y| (0..60).flat_map(move |x| [x * 4, y * 5, (x ^ y) * 3])).collect();
        assert!(j.v == v);
        // Precincts, small blocks and passes cut in pieces.
        let j = read(GREY).unwrap();
        assert_eq!((j.w, j.h, j.n), (60, 44, 1));
        let v: Vec<u8> = (0..44).flat_map(|y| (0..60).map(move |x| (x * 2 + y * 3) as u8)).collect();
        assert!(j.v == v);
    }

    #[test]
    fn what_is_cut_or_changed_does_not_break_it() {
        for b in [COLOR, GREY] {
            for n in (0..b.len()).step_by(7) {
                read(&b[..n]);
                let mut c = b.to_vec();
                c[n] ^= 1 << (n % 8);
                read(&c);
            }
        }
    }

    /// What there is of it is shown, and it is told.
    #[test]
    fn what_is_cut_is_told() {
        for b in [COLOR, GREY] {
            let cut = |b: &[u8]| {
                let d = crate::Document::open(assemble(&sample_objects(), "/Root 1 0 R"), None).ok().unwrap();
                decode(&d.file, b, false).map(|_| d.file.cut_picture.get())
            };
            assert_eq!(cut(b), Some(false));
            // Without the mark of the end nothing is missing.
            assert_eq!(cut(&b[..b.len() - 2]), Some(false));
            for part in [3, 2] {
                assert_eq!(cut(&b[..b.len() - b.len() / part]), Some(true), "{part}");
            }
        }
    }

    #[test]
    fn headers() {
        let start = GREY.windows(2).position(|w| w == [0xFF, 0x90]).unwrap();
        assert_eq!(look(GREY), Some(Shape { w: 60, h: 44, n: 1, levels: 2, cut: false }));
        // A style in the header of the tile, as long as a comment there.
        let with = |m: u8| {
            let mut b = GREY.to_vec();
            b.splice(start + 12..start + 12, [0xFF, m, 0, 4, 0, 1]);
            let len = be32(&b, start + 6).unwrap() + 6;
            b[start + 6..start + 10].copy_from_slice(&len.to_be_bytes());
            look(&b)
        };
        assert!(with(0x64).is_some());
        for m in [0x52, 0x53, 0x5C, 0x5D, 0x5E, 0x5F, 0x60, 0x61] {
            assert_eq!(with(m), None);
        }
    }
}
