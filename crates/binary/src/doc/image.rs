//! Inline images in Word 97: PICF and OfficeArt in the `Data` stream.
use crate::reading::{u16_, u32_};

pub struct Image {
    pub bytes: Vec<u8>,
    pub ext: &'static str,
    /// Size in EMU.
    pub width: i64,
    pub height: i64,
}

/// Image starting at `pos` in the Data stream. `Err` carries the reason if it cannot be used.
pub fn read(data: &[u8], pos: u32) -> Result<Image, &'static str> {
    let p = pos as usize;
    let lcb = u32_(data, p) as usize;
    let header = u16_(data, p + 4) as usize;
    let end = p.saturating_add(lcb).min(data.len());
    if lcb < 68 || header < 68 || p + header > end {
        return Err("una imagen está dañada");
    }
    let mm = u16_(data, p + 6);
    let length = |i: usize| u16_(data, p + i) as i16 as i64;
    let scale = |i: usize| match u16_(data, p + i) {
        0 => 1000,
        e => e as i64,
    };
    let width = length(28) * scale(32) / 1000 * 635;
    let height = length(30) * scale(34) / 1000 * 635;
    let mut i = p + header;
    if mm == 0x66 {
        i += 1 + *data.get(i).unwrap_or(&0) as usize;
    }
    // Shape container and then the FBSE records with the image inside.
    let mut seen = 0;
    while i + 8 <= end && seen < 64 {
        seen += 1;
        let kind = u16_(data, i + 2);
        let len = u32_(data, i + 4) as usize;
        let body = data.get(i + 8..(i + 8).saturating_add(len).min(end)).unwrap_or(&[]);
        i = i.saturating_add(8 + len);
        if kind != 0xF007 || body.len() < 36 {
            continue;
        }
        let name = body[33] as usize;
        let blip = body.get(36 + name..).unwrap_or(&[]);
        let (b, ext) = blip_(blip)?;
        return Ok(Image { bytes: b, ext, width: width.max(635), height: height.max(635) });
    }
    Err("una imagen no se encontró")
}

/// Data of an OfficeArtBlip record: PNG and JPEG as they are, DIB with its BMP header.
pub fn blip_(b: &[u8]) -> Result<(Vec<u8>, &'static str), &'static str> {
    let inst = u16_(b, 0) >> 4;
    let kind = u16_(b, 2);
    let len = u32_(b, 4) as usize;
    let d = b.get(8..(8usize).saturating_add(len).min(b.len())).unwrap_or(&[]);
    // One or two 16-byte identifiers, depending on whether the instance is even or odd.
    let uids = |para: u16| if inst == para { 16 } else { 32 };
    let (brk, ext) = match kind {
        0xF01D | 0xF02A => (uids(if kind == 0xF01D { 0x46A } else { 0x6E2 }) + 1, "jpeg"),
        0xF01E => (uids(0x6E0) + 1, "png"),
        0xF01F => (uids(0x7A8) + 1, "bmp"),
        0xF029 => (uids(0x6E4) + 1, "tiff"),
        0xF01A | 0xF01B | 0xF01C => return Err("las imágenes WMF, EMF y PICT no se ven"),
        _ => return Err("una imagen tiene un formato desconocido"),
    };
    let x = d.get(brk..).ok_or("una imagen está dañada")?;
    if ext == "bmp" {
        return Ok((bmp(x), ext));
    }
    Ok((x.to_vec(), ext))
}

/// A Windows or Mac metafile of an OfficeArtBlip, uncompressed: it is not drawn, but it is kept.
pub(crate) fn metafile(b: &[u8]) -> Option<(Vec<u8>, &'static str)> {
    use std::io::Read;
    /// Most that a metafile takes up uncompressed.
    const MAX: u64 = 64 << 20;
    let inst = u16_(b, 0) >> 4;
    let (one, ext) = match u16_(b, 2) {
        0xF01A => (0x3D4, "emf"),
        0xF01B => (0x216, "wmf"),
        _ => return None,
    };
    let end = 8usize.saturating_add(u32_(b, 4) as usize).min(b.len());
    let h = 8 + if inst == one { 16 } else { 32 };
    let header = b.get(h..h + 34)?;
    let data = b.get(h + 34..end)?;
    let mut o = vec![];
    if ext == "wmf" {
        // The header with the size, which the drawing keeps apart.
        let side = |i: usize| (crate::reading::i32_(header, i + 8) as i64 - crate::reading::i32_(header, i) as i64).clamp(1, 32_000) as u16;
        let words = [0xCDD7, 0x9AC6, 0, 0, 0, side(4), side(8), 1440, 0, 0];
        o.extend(words.iter().flat_map(|v: &u16| v.to_le_bytes()));
        o.extend(words.iter().fold(0, |a, v| a ^ v).to_le_bytes());
    }
    if header[32] == 0 {
        flate2::read::ZlibDecoder::new(data).take(MAX).read_to_end(&mut o).ok()?;
    } else {
        o.extend_from_slice(data);
    }
    Some((o, ext))
}

/// A DIB has no BMP file header: one is added.
pub(crate) fn bmp(d: &[u8]) -> Vec<u8> {
    let header = u32_(d, 0) as usize;
    // The header of OS/2 is shorter, and its colours take 3 bytes.
    let old = header == 12;
    let bits = u16_(d, if old { 10 } else { 14 });
    let used = u32_(d, 32) as usize;
    let palette = if old {
        if bits <= 8 { 3 << bits } else { 0 }
    } else if bits <= 8 {
        4 * if used > 0 { used.min(256) } else { 1 << bits }
    } else if u32_(d, 16) == 3 {
        12
    } else {
        0
    };
    let mut o = Vec::with_capacity(14 + d.len());
    o.extend_from_slice(b"BM");
    o.extend_from_slice(&((14 + d.len()) as u32).to_le_bytes());
    o.extend_from_slice(&[0; 4]);
    o.extend_from_slice(&((14 + header + palette) as u32).to_le_bytes());
    o.extend_from_slice(d);
    o
}
