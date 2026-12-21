//! Reading integers and strings from little-endian binaries, without panics: everything returns `Option`.

#[derive(Clone, Copy)]
pub struct L<'a> {
    pub b: &'a [u8],
    pub p: usize,
}

impl<'a> L<'a> {
    pub fn new(b: &'a [u8]) -> L<'a> {
        L { b, p: 0 }
    }
    pub fn at(b: &'a [u8], p: usize) -> L<'a> {
        L { b, p }
    }
    pub fn remaining(&self) -> usize {
        self.b.len().saturating_sub(self.p)
    }
    pub fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.p..self.p.checked_add(n)?)?;
        self.p += n;
        Some(s)
    }
    pub fn skip(&mut self, n: usize) -> Option<()> {
        self.bytes(n).map(|_| ())
    }
    pub fn u8(&mut self) -> Option<u8> {
        self.bytes(1).map(|s| s[0])
    }
    pub fn u16(&mut self) -> Option<u16> {
        self.bytes(2).map(|s| u16::from_le_bytes([s[0], s[1]]))
    }
    pub fn i16(&mut self) -> Option<i16> {
        self.u16().map(|v| v as i16)
    }
    pub fn u32(&mut self) -> Option<u32> {
        self.bytes(4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    pub fn f64(&mut self) -> Option<f64> {
        self.bytes(8).map(|s| f64::from_le_bytes(s.try_into().unwrap_or([0; 8])))
    }
    /// `n` UTF-16 or single-byte characters (Latin-1, which is what BIFF8 calls compressed).
    pub fn chars(&mut self, n: usize, widths: bool) -> Option<String> {
        if widths {
            Some(utf16(self.bytes(n.checked_mul(2)?)?))
        } else {
            Some(latin1(self.bytes(n)?))
        }
    }
}

pub fn u16_(b: &[u8], i: usize) -> u16 {
    b.get(i..i.saturating_add(2)).map_or(0, |s| u16::from_le_bytes([s[0], s[1]]))
}
pub fn u32_(b: &[u8], i: usize) -> u32 {
    b.get(i..i.saturating_add(4)).map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}
pub fn i32_(b: &[u8], i: usize) -> i32 {
    u32_(b, i) as i32
}

pub fn utf16(b: &[u8]) -> String {
    char::decode_utf16(b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])))
        .map(|c| c.unwrap_or('\u{FFFD}'))
        .collect()
}
pub fn latin1(b: &[u8]) -> String {
    b.iter().map(|&c| c as char).collect()
}

/// Characters of the bytes 0x80 to 0x9F in Windows code page 1252.
const HEIGHTS: [u16; 32] = [
    0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8D,
    0x017D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161,
    0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
];
/// Windows code page 1252 (the one used by almost all Western European files).
pub fn cp1252(b: &[u8]) -> String {
    b.iter()
        .map(|&c| match c {
            0x80..=0x9F => char::from_u32(HEIGHTS[(c - 0x80) as usize] as u32).unwrap_or('?'),
            c => c as char,
        })
        .collect()
}

/// The byte of a character in Windows code page 1252, if it has one.
pub fn cp1252_byte(c: char) -> Option<u8> {
    match c as u32 {
        n @ (0..=0x7F | 0xA0..=0xFF) => Some(n as u8),
        n => HEIGHTS.iter().position(|&h| h as u32 == n).map(|k| 0x80 + k as u8),
    }
}
