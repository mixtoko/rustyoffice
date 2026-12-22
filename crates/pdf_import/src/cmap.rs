//! CMaps (ISO 32000-2, 9.7.5 and 9.10.3): how the bytes of a string split into codes, which
//! CID each code is, and which text each code stands for (`ToUnicode`).
use crate::object::{Lexer, Obj, Tok};
use std::collections::HashMap;

/// Most mappings kept from one CMap.
const MAX_MAPPINGS: usize = 1 << 20;
/// Longest range expanded one by one.
const MAX_RANGE: u32 = 1 << 16;
/// Longest text of one code, in UTF-16 units (ligatures and decomposed letters are short).
const MAX_UNITS: usize = 32;
/// Memory one CMap may take: its text, and some for each mapping.
const MAX_SIZE: usize = 16 << 20;
/// Memory counted for each mapping besides its text.
const ENTRY: usize = 48;

#[derive(Default, Debug)]
pub struct CMap {
    /// Code space ranges: (bytes, low, high).
    pub spaces: Vec<(usize, u32, u32)>,
    pub cids: HashMap<u32, u32>,
    /// CID ranges kept as ranges: (low, high, first CID).
    pub cid_ranges: Vec<(u32, u32, u32)>,
    pub text: HashMap<u32, String>,
    /// Memory taken, and what it may take.
    size: usize,
    budget: usize,
}

fn code(s: &[u8]) -> u32 {
    s.iter().take(4).fold(0u32, |a, b| a << 8 | *b as u32)
}
fn utf16(s: &[u8]) -> String {
    let u: Vec<u16> = s.chunks(2).take(MAX_UNITS).map(|c| if c.len() == 2 { u16::from_be_bytes([c[0], c[1]]) } else { c[0] as u16 }).collect();
    String::from_utf16_lossy(&u)
}

impl CMap {
    #[cfg(test)]
    pub fn parse(b: &[u8]) -> CMap {
        CMap::parse_within(b, MAX_SIZE)
    }
    /// Reads a CMap taking at most `budget` bytes (and `MAX_SIZE`); what does not fit is left out.
    pub fn parse_within(b: &[u8], budget: usize) -> CMap {
        let mut m = CMap { budget: budget.min(MAX_SIZE), ..CMap::default() };
        let mut l = Lexer::new(b, 0);
        let mut stack: Vec<Obj> = vec![];
        let mut n = 0usize;
        while let Some(t) = l.token() {
            n += 1;
            if n > 4 * MAX_MAPPINGS {
                break;
            }
            match t {
                Tok::Keyword(k) => {
                    match &k[..] {
                        b"endcodespacerange" => {
                            for p in stack.chunks_exact(2) {
                                if let (Some(a), Some(b)) = (p[0].as_str(), p[1].as_str()) {
                                    if !a.is_empty() && a.len() <= 4 {
                                        m.spaces.push((a.len(), code(a), code(b)));
                                    }
                                }
                            }
                        }
                        b"endbfchar" => {
                            for p in stack.chunks_exact(2) {
                                if let (Some(a), Some(b)) = (p[0].as_str(), p[1].as_str()) {
                                    m.put_text(code(a), utf16(b));
                                } else if let (Some(a), Some(n)) = (p[0].as_str(), p[1].as_name()) {
                                    if let Some(c) = crate::font::glyph_unicode(n) {
                                        m.put_text(code(a), c.to_string());
                                    }
                                }
                            }
                        }
                        b"endbfrange" => {
                            for p in stack.chunks_exact(3) {
                                let (Some(lo), Some(hi)) = (p[0].as_str(), p[1].as_str()) else { continue };
                                let (lo, hi) = (code(lo), code(hi));
                                if hi < lo || hi - lo > MAX_RANGE {
                                    continue;
                                }
                                match &p[2] {
                                    Obj::Str(d) => {
                                        // The last UTF-16 unit counts up.
                                        let mut u: Vec<u16> = d.chunks(2).take(MAX_UNITS).map(|c| if c.len() == 2 { u16::from_be_bytes([c[0], c[1]]) } else { c[0] as u16 }).collect();
                                        for c in lo..=hi {
                                            m.put_text(c, String::from_utf16_lossy(&u));
                                            if let Some(x) = u.last_mut() {
                                                *x = x.wrapping_add(1);
                                            }
                                        }
                                    }
                                    Obj::Array(a) => {
                                        for (c, d) in (lo..=hi).zip(a) {
                                            if let Some(d) = d.as_str() {
                                                m.put_text(c, utf16(d));
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                        b"endcidchar" => {
                            for p in stack.chunks_exact(2) {
                                if let (Some(a), Some(c)) = (p[0].as_str(), p[1].as_i64()) {
                                    if m.cids.len() < MAX_MAPPINGS && c >= 0 && m.take(ENTRY) {
                                        m.cids.insert(code(a), c as u32);
                                    }
                                }
                            }
                        }
                        b"endcidrange" => {
                            for p in stack.chunks_exact(3) {
                                if let (Some(lo), Some(hi), Some(c)) = (p[0].as_str(), p[1].as_str(), p[2].as_i64()) {
                                    if m.cid_ranges.len() < MAX_MAPPINGS && c >= 0 && code(hi) >= code(lo) && m.take(ENTRY) {
                                        m.cid_ranges.push((code(lo), code(hi), c as u32));
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                    stack.clear();
                }
                Tok::ArrayStart => {
                    // Arrays only appear as the last operand of a bfrange line.
                    if let Some(o) = l.object_from(Tok::ArrayStart, 1) {
                        stack.push(o);
                    }
                }
                Tok::Obj(o) => {
                    if stack.len() < 3 * 100 + 3 {
                        stack.push(o);
                    }
                }
                _ => {}
            }
        }
        m
    }
    fn put_text(&mut self, c: u32, s: String) {
        if self.text.len() < MAX_MAPPINGS && self.take(ENTRY + s.len()) {
            self.text.insert(c, s);
        }
    }
    fn take(&mut self, n: usize) -> bool {
        let ok = self.size + n <= self.budget;
        if ok {
            self.size += n;
        }
        ok
    }
    /// Memory it takes, roughly.
    pub fn size(&self) -> usize {
        self.size
    }
    /// The next code in `b` and its length, by the code space ranges (2 bytes without them).
    pub fn next_code(&self, b: &[u8]) -> (u32, usize) {
        if self.spaces.is_empty() {
            let n = b.len().min(2);
            return (code(&b[..n]), n);
        }
        for n in 1..=4.min(b.len()) {
            let c = code(&b[..n]);
            if self.spaces.iter().any(|&(k, lo, hi)| k == n && c >= lo && c <= hi) {
                return (c, n);
            }
        }
        // Not in any range: as many bytes as the shortest range.
        let n = self.spaces.iter().map(|x| x.0).min().unwrap_or(1).min(b.len()).max(1);
        (code(&b[..n]), n)
    }
    pub fn cid(&self, c: u32) -> u32 {
        if let Some(x) = self.cids.get(&c) {
            return *x;
        }
        self.cid_ranges.iter().find(|r| c >= r.0 && c <= r.1).map_or(c, |r| r.2.wrapping_add(c - r.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_unicode_and_cids() {
        let m = CMap::parse(
            b"/CIDInit /ProcSet findresource begin 12 dict begin begincmap 1 begincodespacerange <0000> <FFFF> endcodespacerange
            2 beginbfchar <0003> <0020> <0011> <D835DC00> endbfchar
            2 beginbfrange <0020> <0022> <0041> <0030> <0031> [<0066006C> <00E9>] endbfrange
            1 begincidrange <0100> <01FF> 5 endcidrange endcmap",
        );
        assert_eq!(m.text[&3], " ");
        assert_eq!(m.text[&0x11], "\u{1D400}");
        assert_eq!((m.text[&0x21].as_str(), m.text[&0x22].as_str()), ("B", "C"));
        assert_eq!((m.text[&0x30].as_str(), m.text[&0x31].as_str()), ("fl", "é"));
        assert_eq!(m.next_code(&[0, 3, 0]), (3, 2));
        assert_eq!((m.cid(0x105), m.cid(7)), (10, 7));
        let one = CMap::parse(b"1 begincodespacerange <00> <80> endcodespacerange 1 begincodespacerange <8140> <9FFC> endcodespacerange");
        assert_eq!(one.next_code(&[0x41, 0x81, 0x40]), (0x41, 1));
        assert_eq!(one.next_code(&[0x81, 0x40]), (0x8140, 2));
        let _ = CMap::parse(b"<00> <FFFFFFFF> <0041> endbfrange beginbfrange [ [ [ endbfchar");
        // A text of thousands of characters for each code is cut, and the whole has a ceiling.
        let long = format!("1 beginbfchar <01> <{}> endbfchar 1 beginbfrange <0000> <FFFF> <{}> endbfrange", "0041".repeat(30_000), "0042".repeat(30_000));
        let m = CMap::parse(long.as_bytes());
        assert_eq!(m.text[&1].len(), MAX_UNITS);
        assert!(m.size() <= MAX_SIZE && m.text.values().map(|t| t.len()).sum::<usize>() <= MAX_SIZE);
        assert!(CMap::parse_within(long.as_bytes(), 1000).text.len() < 20);
    }
}
