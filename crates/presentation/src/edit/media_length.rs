//! How long a video or a sound lasts, and the shape of a video, by its headers: what comes after it in the slide's effects
//! waits for it. Only WAV, MP4 (and its kin) and MP3 say it in a simple way; the bytes come from
//! outside, so nothing in them is trusted.

/// Longest length told, in milliseconds.
const MAX: u64 = 24 * 3_600_000;
/// Boxes looked at in an MP4, and bytes looked through for the first frame of an MP3.
const MAX_BOXES: usize = 10_000;
const MAX_SCAN: usize = 1 << 16;

fn be32(b: &[u8], i: usize) -> Option<u64> {
    b.get(i..i.checked_add(4)?).map(|x| x.iter().fold(0, |n, x| n << 8 | *x as u64))
}
fn le32(b: &[u8], i: usize) -> Option<u64> {
    b.get(i..i.checked_add(4)?).map(|x| x.iter().rev().fold(0, |n, x| n << 8 | *x as u64))
}
/// `n` things, so many a second, in milliseconds.
fn ms(n: u64, rate: u64) -> Option<u32> {
    let v = n.checked_mul(1000)?.checked_div(rate)?;
    (v > 0).then_some(v.min(MAX) as u32)
}

/// Length in milliseconds, if its kind is known.
pub fn of(b: &[u8]) -> Option<u32> {
    if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WAVE") {
        wav(b)
    } else if b.get(4..8) == Some(b"ftyp") {
        mp4(b)
    } else {
        mp3(b)
    }
}
fn wav(b: &[u8]) -> Option<u32> {
    let (mut i, mut rate) = (12usize, 0);
    for _ in 0..MAX_BOXES {
        let n = le32(b, i.checked_add(4)?)?;
        match b.get(i..i + 4)? {
            b"fmt " => rate = le32(b, i + 16)?,
            // A recording cut short says more than it has.
            b"data" => return ms(n.min((b.len() - i).saturating_sub(8) as u64), rate),
            _ => {}
        }
        i = i.checked_add(8)?.checked_add(usize::try_from(n + n % 2).ok()?)?;
    }
    None
}
/// The boxes among these, one after the other: their kind and what is in them.
fn boxes(b: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut i = 0usize;
    std::iter::from_fn(move || {
        let (n, head) = match be32(b, i)? {
            0 => ((b.len() - i) as u64, 8),
            1 => (be32(b, i + 8)? << 32 | be32(b, i + 12)?, 16),
            n => (n, 8),
        };
        let (from, end) = (i, i.checked_add(usize::try_from(n).ok()?)?);
        if n < head {
            return None;
        }
        i = end;
        Some((b.get(from + 4..from + 8)?, b.get(from + head as usize..end.min(b.len()))?))
    })
    .take(MAX_BOXES)
}
/// The contents of the first box of that kind among these.
fn child<'a>(b: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(b).find(|x| x.0 == kind).map(|x| x.1)
}
/// The width and height that an MP4, or one of its kin, says that its video is seen with: with the shape of its
/// pixels, and turned as the camera was. For a video that the system cannot show.
pub fn shape(b: &[u8]) -> Option<(f32, f32)> {
    let film = |t: &&[u8]| child(t, b"mdia").and_then(|m| child(m, b"hdlr")).and_then(|h| h.get(8..12)) == Some(b"vide");
    let h = boxes(child(b, b"moov")?).filter(|x| x.0 == b"trak").map(|x| x.1).find(film).and_then(|t| child(t, b"tkhd"))?;
    let m = if *h.first()? == 0 { 40 } else { 52 };
    let n = |i: usize| be32(h, m + i * 4).map(|v| v as i32 as f32 / 65536.);
    let (across, down) = ((n(0)?, n(1)?), (n(3)?, n(4)?));
    let (w, h) = (be32(h, m + 36)? as f32 / 65536., be32(h, m + 40)? as f32 / 65536.);
    // On its side, or not: one turned some other way has no upright shape.
    let on_its_side = across.0.abs().max(down.1.abs()) < across.1.abs().min(down.0.abs());
    let (w, h) = if on_its_side { (h, w) } else { (w, h) };
    (w >= 1. && h >= 1. && (1. / 32. ..=32.).contains(&(w / h))).then_some((w, h))
}
fn mp4(b: &[u8]) -> Option<u32> {
    let h = child(child(b, b"moov")?, b"mvhd")?;
    match h.first()? {
        0 => ms(be32(h, 16)?, be32(h, 12)?),
        _ => ms(be32(h, 24)?.checked_shl(32)? | be32(h, 28)?, be32(h, 20)?),
    }
}
fn mp3(b: &[u8]) -> Option<u32> {
    // The tag in front, whose size is in groups of seven bits.
    let tag = b.get(6..10).filter(|_| b.starts_with(b"ID3")).map_or(0, |s| 10 + s.iter().fold(0usize, |n, x| n << 7 | (*x & 0x7F) as usize));
    let b = b.get(tag..)?;
    let at = (0..b.len().min(MAX_SCAN)).find(|i| frame(b, *i).is_some_and(|f| *i == 0 || frame(b, i + f.size).is_some()))?;
    let f = frame(b, at)?;
    // A variable rate says how many frames there are in the first one.
    let first = b.get(at..b.len().min(at + 200))?;
    if let Some(x) = first.windows(4).position(|w| w == b"Xing" || w == b"Info") {
        if be32(first, x + 4)? & 1 != 0 {
            return ms(be32(first, x + 8)?.checked_mul(f.samples)?, f.rate);
        }
    }
    ms((b.len() - at) as u64 * 8, f.bits)
}
struct Frame {
    size: usize,
    samples: u64,
    /// Samples and bits a second.
    rate: u64,
    bits: u64,
}
/// The header of an MPEG layer III frame.
fn frame(b: &[u8], i: usize) -> Option<Frame> {
    let h = b.get(i..i.checked_add(4)?)?;
    if h[0] != 0xFF || h[1] & 0xE6 != 0xE2 {
        return None;
    }
    let one = h[1] >> 3 & 3 == 3;
    const ONE: [u64; 15] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
    const TWO: [u64; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    let bits = *(if one { ONE } else { TWO }).get((h[2] >> 4) as usize)? * 1000;
    let base = *[44_100u64, 48_000, 32_000].get((h[2] >> 2 & 3) as usize)?;
    let rate = match h[1] >> 3 & 3 {
        3 => base,
        2 => base / 2,
        0 => base / 4,
        _ => return None,
    };
    let samples = if one { 1152 } else { 576 };
    (bits > 0).then(|| Frame { size: (samples / 8 * bits / rate) as usize + (h[2] >> 1 & 1) as usize, samples, rate, bits })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atom(kind: &[u8; 4], b: &[u8]) -> Vec<u8> {
        [&(b.len() as u32 + 8).to_be_bytes()[..], kind, b].concat()
    }
    #[test]
    fn lengths_by_their_headers() {
        let mut w = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x80\x3e\0\0".to_vec();
        w.extend([128; 16_000]);
        assert_eq!(of(&w), Some(2000));
        let mut h = vec![0u8; 12];
        h.extend(600u32.to_be_bytes());
        h.extend(2100u32.to_be_bytes());
        let film = [atom(b"ftyp", b"mp42"), atom(b"mdat", &[7; 50]), atom(b"moov", &atom(b"mvhd", &h))].concat();
        assert_eq!(of(&film), Some(3500));
        // 128 kbit/s, 44100 Hz: frames of 417 bytes. A constant rate by its size.
        let mut one = vec![0xFF, 0xFB, 0x90, 0];
        one.resize(417, 0);
        let song = one.repeat(100);
        assert_eq!(of(&song), Some(2606));
        let tagged = [&b"ID3\x04\0\0\0\0\x01\x02"[..], &[0; 130], &song].concat();
        assert_eq!(of(&tagged), Some(2606));
        // A variable one, by how many it says it has.
        let mut x = song.clone();
        x[36..48].copy_from_slice(b"Xing\0\0\0\x01\0\0\x03\xE8");
        assert_eq!(of(&x), Some(26_122));
    }
    #[test]
    fn broken_ones_say_nothing() {
        let mut w = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0".to_vec();
        assert_eq!(of(&w), None);
        w.extend([0xFF; 40]);
        assert_eq!(of(&w), None);
        for b in [&b""[..], b"ID3", b"ID3\x04\0\0\x7f\x7f\x7f\x7f", b"\0\0\0\x08ftyp\0\0\0\x01moov\xff\xff\xff\xff\xff\xff\xff\xff", b"\0\0\0\x08ftyp\0\0\0\x03moov", &[0xFF; 4000]] {
            assert_eq!(of(b), None);
        }
        // Cut anywhere, it is read without a fault.
        let film = [atom(b"ftyp", b"mp42"), atom(b"moov", &atom(b"mvhd", &[1; 40]))].concat();
        (0..film.len()).for_each(|n| _ = of(&film[..n]));
    }
    /// A track with its size and the first four numbers of its matrix.
    fn track(kind: &[u8; 4], v: u8, (w, h): (u32, u32), m: [i32; 4]) -> Vec<u8> {
        let mut t = vec![v];
        t.resize(if v == 0 { 40 } else { 52 }, 0);
        for n in [m[0], m[1], 0, m[2], m[3], 0, 0, 0, 0x4000] {
            t.extend((n << 16).to_be_bytes());
        }
        t.extend([(w << 16).to_be_bytes(), (h << 16).to_be_bytes()].concat());
        let mdia = atom(b"mdia", &atom(b"hdlr", &[&[0; 8], &kind[..], &[0; 12]].concat()));
        atom(b"trak", &[atom(b"tkhd", &t), mdia].concat())
    }
    #[test]
    fn the_shape_of_a_video_by_its_track() {
        let film = |tracks: &[Vec<u8>]| [atom(b"ftyp", b"mp42"), atom(b"mdat", &[7; 50]), atom(b"moov", &tracks.concat())].concat();
        let (sound, straight) = (track(b"soun", 0, (0, 0), [1, 0, 0, 1]), [1, 0, 0, 1]);
        for (v, m, seen) in [(0, straight, (512., 288.)), (1, straight, (512., 288.)), (0, [0, 1, -1, 0], (288., 512.)), (1, [0, -1, 1, 0], (288., 512.)), (0, [-1, 0, 0, -1], (512., 288.)), (0, [0; 4], (512., 288.))] {
            assert_eq!(shape(&film(&[sound.clone(), track(b"vide", v, (512, 288), m)])), Some(seen), "{v} {m:?}");
        }
        // Without a video, without a size or of a shape that is none.
        assert_eq!(shape(&film(&[sound])), None);
        for size in [(0, 0), (9, 0), (1, 6000), (6000, 1)] {
            assert_eq!(shape(&film(&[track(b"vide", 0, size, straight)])), None);
        }
        let whole = film(&[track(b"vide", 0, (512, 288), straight)]);
        (0..whole.len()).for_each(|n| _ = shape(&whole[..n]));
        // Any of its bytes wrong.
        for i in 0..whole.len() {
            for x in [0, 1, 0x7F, 0xFF] {
                let mut b = whole.clone();
                b[i] = x;
                assert!(shape(&b).is_none_or(|(w, h)| (1. ..=65536.).contains(&w) && (1. ..=65536.).contains(&h)));
            }
        }
    }
}
