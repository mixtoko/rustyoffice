//! Photos taken with the camera on its side: the sensor's pixels are stored as they come and the
//! EXIF data says how to turn them. Neither Word nor LibreOffice look at it when they draw a
//! document, so what goes into one is turned before, once, and the documents of others are drawn
//! as they are.
use image::ImageFormat;

/// The orientation the file gives, from 1 (upright) to 8, as in EXIF. Only headers are read.
pub fn of(b: &[u8]) -> u8 {
    let found = match crate::image_read::format(b) {
        Some(ImageFormat::Jpeg) => in_jpeg(b),
        Some(ImageFormat::Png) => in_png(b),
        Some(ImageFormat::WebP) => in_webp(b),
        Some(ImageFormat::Tiff) => in_tiff(b),
        _ => None,
    };
    found.unwrap_or(1)
}

fn in_jpeg(b: &[u8]) -> Option<u8> {
    let mut i = 2;
    loop {
        if *b.get(i)? != 0xFF {
            return None;
        }
        let m = *b.get(i + 1)?;
        match m {
            0xFF => {
                i += 1;
                continue;
            }
            1 | 0xD0..=0xD8 => {
                i += 2;
                continue;
            }
            // The picture itself, or the end.
            0xD9 | 0xDA => return None,
            _ => {}
        }
        let n = u16::from_be_bytes([*b.get(i + 2)?, *b.get(i + 3)?]) as usize;
        let s = b.get(i + 4..i + 2 + n)?;
        if let (0xE1, Some(t)) = (m, s.strip_prefix(b"Exif\0\0")) {
            return in_tiff(t);
        }
        i += 2 + n;
    }
}

fn in_png(b: &[u8]) -> Option<u8> {
    let mut i = 8usize;
    loop {
        let n = u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize;
        let d = i + 8;
        let end = d.checked_add(n)?;
        if b.get(i + 4..d)? == b"eXIf" {
            return in_tiff(b.get(d..end)?);
        }
        i = end.checked_add(4)?;
    }
}

fn in_webp(b: &[u8]) -> Option<u8> {
    let mut i = 12usize;
    loop {
        let n = u32::from_le_bytes(b.get(i + 4..i + 8)?.try_into().ok()?) as usize;
        let end = (i + 8).checked_add(n)?;
        if &b[i..i + 4] == b"EXIF" {
            let t = b.get(i + 8..end)?;
            return in_tiff(t.strip_prefix(b"Exif\0\0").unwrap_or(t));
        }
        i = end.checked_add(n & 1)?;
    }
}

/// The tag in the first directory; the others are of the thumbnail and the camera.
fn in_tiff(t: &[u8]) -> Option<u8> {
    let little = match t.get(..4)? {
        [b'I', b'I', 42, 0] => true,
        [b'M', b'M', 0, 42] => false,
        _ => return None,
    };
    let short = |b: &[u8]| if little { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) };
    let at: [u8; 4] = t.get(4..8)?.try_into().ok()?;
    let at = if little { u32::from_le_bytes(at) } else { u32::from_be_bytes(at) } as usize;
    let d = t.get(at..)?;
    let n = short(d.get(..2)?) as usize;
    let e = d[2..].chunks_exact(12).take(n).find(|e| short(e) == 0x112)?;
    // A short number, and only one.
    if short(&e[2..]) != 3 {
        return None;
    }
    u8::try_from(short(&e[8..])).ok().filter(|o| (1..=8).contains(o))
}

/// The picture as it has to be seen, to put it in a document: as it comes if it is upright (or if
/// it cannot be read), and turned otherwise. A photo does not lose quality for it, nor grows.
pub fn upright(b: Vec<u8>) -> Vec<u8> {
    match of(&b) {
        1 => b,
        o => turn(&b, o).unwrap_or(b),
    }
}
/// A picture made from another one that had this orientation.
pub fn turned(b: Vec<u8>, o: u8) -> Option<Vec<u8>> {
    if o == 1 { Some(b) } else { turn(&b, o) }
}

fn turn(b: &[u8], o: u8) -> Option<Vec<u8>> {
    if let Some(j) = crate::jpeg_turn::upright(b, o) {
        return Some(j);
    }
    let (w, h) = crate::image_read::dimensions(b)?;
    // Few bytes that say they are a huge picture are not worth its memory.
    if w as u64 * h as u64 > crate::canvas::MAX_PIXELS.min(b.len() as u64 * 4000) {
        return None;
    }
    let mut im = crate::image_read::decode(b)?;
    im.apply_orientation(image::metadata::Orientation::from_exif(o)?);
    if crate::image_read::format(b)? == ImageFormat::Jpeg {
        crate::image_write::jpeg_of(im, 92)
    } else {
        crate::image_write::png_of(&im)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jpeg_turn::tests::{photo, sample};
    use image::DynamicImage;
    use std::io::Cursor;

    /// EXIF data with the orientation after another tag.
    fn exif(o: u16, little: bool) -> Vec<u8> {
        let s = |v: u16| if little { v.to_le_bytes() } else { v.to_be_bytes() };
        let l = |v: u32| if little { v.to_le_bytes() } else { v.to_be_bytes() };
        let mut t = if little { b"II".to_vec() } else { b"MM".to_vec() };
        t.extend(s(42));
        t.extend(l(8));
        t.extend(s(2));
        for (tag, v) in [(0x100, 7), (0x112, o)] {
            t.extend(s(tag));
            t.extend(s(3));
            t.extend(l(1));
            t.extend(s(v));
            t.extend(s(0));
        }
        t.extend(l(0));
        t
    }
    fn in_photo(j: &[u8], t: &[u8]) -> Vec<u8> {
        let mut b = j[..2].to_vec();
        b.extend([0xFF, 0xE1]);
        b.extend((t.len() as u16 + 8).to_be_bytes());
        b.extend(b"Exif\0\0");
        b.extend(t);
        b.extend(&j[2..]);
        b
    }
    fn png(t: &[u8]) -> Vec<u8> {
        let mut b = crate::image_write::png_of(&DynamicImage::ImageRgb8(sample(30, 20))).unwrap();
        let mut c = (t.len() as u32).to_be_bytes().to_vec();
        c.extend(b"eXIf");
        c.extend(t);
        let crc = !c[4..].iter().fold(!0u32, |r, b| (0..8).fold(r ^ *b as u32, |r, _| (r >> 1) ^ if r & 1 == 1 { 0xEDB8_8320 } else { 0 }));
        c.extend(crc.to_be_bytes());
        b.splice(33..33, c);
        b
    }
    fn webp(t: &[u8]) -> Vec<u8> {
        let mut o = Cursor::new(vec![]);
        DynamicImage::ImageRgb8(sample(30, 20)).write_to(&mut o, ImageFormat::WebP).unwrap();
        let mut b = o.into_inner();
        b.extend(b"EXIF");
        b.extend((t.len() as u32).to_le_bytes());
        b.extend(t);
        b
    }

    #[test]
    fn found_in_every_format() {
        let j = photo(&sample(40, 24), true);
        for little in [true, false] {
            for o in 1..=8 {
                let t = exif(o, little);
                for b in [in_photo(&j, &t), png(&t), webp(&t), t] {
                    assert_eq!(of(&b), o as u8);
                }
            }
            // Values that mean nothing.
            assert_eq!(of(&in_photo(&j, &exif(0, little))), 1);
            assert_eq!(of(&in_photo(&j, &exif(0x106, little))), 1);
        }
        assert_eq!(of(&j), 1);
        assert_eq!((of(b""), of(b"GIF89a"), of(b"\xFF\xD8\xFF")), (1, 1, 1));
    }

    #[test]
    fn upright_whatever_the_format() {
        let im = sample(30, 20);
        let t = exif(6, true);
        let mut want = DynamicImage::ImageRgb8(im.clone());
        want.apply_orientation(image::metadata::Orientation::Rotate90);
        let b = upright(png(&t));
        assert_eq!(crate::image_read::decode(&b).unwrap().into_rgb8(), want.to_rgb8());
        assert_eq!(of(&b), 1, "it is not turned twice");
        let b = upright(in_photo(&photo(&im, true), &t));
        assert_eq!((crate::image_read::dimensions(&b), of(&b)), (Some((20, 30)), 1));
        assert!(b.starts_with(b"\xFF\xD8") && !b.windows(4).any(|w| w == b"Exif"));
        // One that is upright, or broken, stays as it was.
        for b in [in_photo(&photo(&im, true), &exif(1, true)), in_photo(b"\xFF\xD8", &t)] {
            assert_eq!(upright(b.clone()), b);
        }
    }

    #[test]
    fn broken_data_is_no_orientation() {
        let j = photo(&sample(8, 8), false);
        let t = exif(6, true);
        for good in [in_photo(&j, &t), png(&t), webp(&t), t.clone()] {
            for n in 0..good.len().min(200) {
                let _ = of(&good[..n]);
                for v in [0, 1, 0x7F, 0xFF] {
                    let mut b = good.clone();
                    b[n] = v;
                    let _ = of(&b);
                }
            }
        }
        // The directory far away, or over the header.
        for at in [0u32, 4, 26, u32::MAX] {
            let mut t = t.clone();
            t[4..8].copy_from_slice(&at.to_le_bytes());
            assert_eq!(of(&t), 1);
        }
    }
}
