//! Embedded OpenType, the wrapping of the fonts inside PPTX files: a header before the font,
//! which may be compressed (not read) or have its bytes flipped.
use crate::truetype::Tables;

const MAGIC: u16 = 0x504C;
const COMPRESSED: u32 = 0x4;
const FLIPPED: u32 = 0x1000_0000;

/// The font with an EOT header, uncompressed. `font` must be a whole TrueType file.
pub fn wrap(font: &[u8], family: &str, bold: bool, italic: bool) -> Vec<u8> {
    let sum = Tables::parse(font.to_vec()).and_then(|t| t.get(b"head").and_then(|h| h.get(8..12)).map(|x| [x[3], x[2], x[1], x[0]])).unwrap_or_default();
    let mut o = vec![0u8; 8];
    o.extend_from_slice(&0x0002_0001u32.to_le_bytes());
    o.extend_from_slice(&0u32.to_le_bytes());
    o.extend_from_slice(&[0; 10]);
    o.extend_from_slice(&[1, italic as u8]);
    o.extend_from_slice(&if bold { 700u32 } else { 400 }.to_le_bytes());
    o.extend_from_slice(&0u16.to_le_bytes());
    o.extend_from_slice(&MAGIC.to_le_bytes());
    for v in [1u32, 0, 0, 0, 1, 0] {
        o.extend_from_slice(&v.to_le_bytes());
    }
    o.extend_from_slice(&sum);
    o.extend_from_slice(&[0; 16]);
    let family: String = family.chars().take(100).collect();
    let style = ["Regular", "Bold", "Italic", "Bold Italic"][bold as usize + 2 * italic as usize];
    for s in [&family, style, "Version 1.0", &format!("{family} {style}"), ""] {
        let b: Vec<u8> = s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        o.extend_from_slice(&0u16.to_le_bytes());
        o.extend_from_slice(&(b.len() as u16).to_le_bytes());
        o.extend_from_slice(&b);
    }
    o.extend_from_slice(font);
    let n = o.len() as u32;
    o[..4].copy_from_slice(&n.to_le_bytes());
    o[4..8].copy_from_slice(&(font.len() as u32).to_le_bytes());
    o
}

/// Whether it is a font of a PPTX compressed as PowerPoint does, which is not read here.
pub fn compressed(b: &[u8]) -> bool {
    b.get(34..36) == Some(&MAGIC.to_le_bytes()) && b.get(12..16).is_some_and(|f| f[0] as u32 & COMPRESSED != 0)
}

/// The font inside, or the bytes themselves if they are a font already.
pub fn unwrap(b: &[u8]) -> Option<Vec<u8>> {
    if matches!(b.get(..4)?, [0, 1, 0, 0] | b"true" | b"OTTO" | b"ttcf") {
        return Some(b.to_vec());
    }
    let u = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    if b.get(34..36)? != MAGIC.to_le_bytes() {
        return None;
    }
    let (n, flags) = (u(4)? as usize, u(12)?);
    if flags & COMPRESSED != 0 {
        return None;
    }
    let mut v = b.get(b.len().checked_sub(n)?..)?.to_vec();
    if flags & FLIPPED != 0 {
        v.iter_mut().for_each(|x| *x ^= 0x50);
    }
    Some(v)
}
