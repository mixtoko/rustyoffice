//! «Password to modify» and «read-only recommended» of legacy files: the `FILESHARING` record
//! of .xls ([MS-XLS] 2.4.118) and, in .doc, two bits of the FIB and the string of `SttbfAssoc`
//! ([MS-DOC] 2.5.2 and 2.9.274), which holds the password as it was typed. A .ppt keeps it like
//! that too, and has no «read-only recommended».
use crate::cfb::Cfb;
use crate::reading::u16_;
use crate::{doc, ppt, xls};

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Modify {
    pub recommended: bool,
    /// Excel's 16-bit hash of the password.
    pub hash: Option<u16>,
    /// The password itself, as Word and PowerPoint keep it.
    pub text: Option<String>,
}

const FILESHARING: u16 = 0x005B;
const EOF: u16 = 0x000A;
/// Index of `SttbfAssoc` among the tables of the FIB, and of the password in it.
const ASSOC: usize = 32;
const PASSWORD: usize = 17;

/// What a file without encryption says; nothing if it is not a legacy file.
pub fn read(b: &[u8]) -> Modify {
    Cfb::open(b).ok().and_then(|c| workbook(&c).or_else(|| document(&c)).or_else(|| ppt::modify_password(&c).map(|s| Modify { text: Some(s), ..Modify::default() }))).unwrap_or_default()
}

fn workbook(c: &Cfb) -> Option<Modify> {
    let w = c.stream("Workbook").or_else(|| c.stream("Book"))?;
    let (_, d) = xls::Records::new(&w).take(10_000).take_while(|r| r.0 != EOF).find(|r| r.0 == FILESHARING)?;
    if d.len() < 4 {
        return None;
    }
    Some(Modify { recommended: u16_(d, 0) != 0, hash: Some(u16_(d, 2)).filter(|h| *h != 0), text: None })
}

fn document(c: &Cfb) -> Option<Modify> {
    let w = c.stream("WordDocument")?;
    let flags = u16_(&w, 0x0A);
    let recommended = flags & 0x0400 != 0;
    let text = (flags & 0x0800 != 0).then(|| {
        let fib = doc::Fib::read(&w).ok()?;
        let table = c.stream(if fib.table1 { "1Table" } else { "0Table" })?;
        let (at, n) = fib.table(ASSOC);
        string(table.get(at..at.checked_add(n)?)?, PASSWORD)
    });
    Some(Modify { recommended, hash: None, text: text.flatten().filter(|s| !s.is_empty()) })
}

/// The string at `index` of an extended STTB with two-byte lengths.
fn string(b: &[u8], index: usize) -> Option<String> {
    if b.len() < 6 || u16_(b, 0) != 0xFFFF || index >= u16_(b, 2) as usize {
        return None;
    }
    let extra = u16_(b, 4) as usize;
    let mut at = 6;
    for i in 0..=index {
        let n = 2 * u16_(b.get(at..at + 2)?, 0) as usize;
        let s = b.get(at + 2..at + 2 + n)?;
        if i == index {
            return Some(String::from_utf16_lossy(&s.chunks_exact(2).map(|c| u16_(c, 0)).collect::<Vec<_>>()));
        }
        at += 2 + n + extra;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cfb::tests::create;

    #[test]
    fn excel_record() {
        let mut w = vec![];
        for (t, d) in [(0x0809u16, &[0, 6, 5, 0][..]), (FILESHARING, &[1, 0, 0x34, 0x12, 0, 0]), (EOF, &[])] {
            w.extend_from_slice(&t.to_le_bytes());
            w.extend_from_slice(&(d.len() as u16).to_le_bytes());
            w.extend_from_slice(d);
        }
        let f = create(&[("Workbook", &w)]);
        assert!(read(&f) == Modify { recommended: true, hash: Some(0x1234), text: None });
        for n in 0..w.len() {
            read(&create(&[("Workbook", &w[..n])]));
        }
        assert!(read(b"nothing") == Modify::default());
    }

    /// A .doc with only its FIB and the table of strings.
    fn doc_with(flags: u16, assoc: &[u8]) -> Vec<u8> {
        let mut w = vec![0u8; 0x9A + 8 * 40];
        w[0..2].copy_from_slice(&0xA5ECu16.to_le_bytes());
        w[2..4].copy_from_slice(&0x00C1u16.to_le_bytes());
        w[0x0A..0x0C].copy_from_slice(&(flags | 0x0200).to_le_bytes());
        w[0x20..0x22].copy_from_slice(&14u16.to_le_bytes());
        w[0x3E..0x40].copy_from_slice(&22u16.to_le_bytes());
        w[0x98..0x9A].copy_from_slice(&40u16.to_le_bytes());
        w[0x9A + 8 * ASSOC + 4..0x9A + 8 * ASSOC + 8].copy_from_slice(&(assoc.len() as u32).to_le_bytes());
        create(&[("WordDocument", &w[..]), ("1Table", assoc)])
    }

    #[test]
    fn word_bits_and_string() {
        let mut t = vec![0xFF, 0xFF, 18, 0, 0, 0];
        for i in 0..18 {
            let s: Vec<u16> = if i == PASSWORD { "clavé".encode_utf16().collect() } else { vec![65; i % 3] };
            t.extend_from_slice(&(s.len() as u16).to_le_bytes());
            t.extend(s.iter().flat_map(|c| c.to_le_bytes()));
        }
        assert!(read(&doc_with(0x0C00, &t)) == Modify { recommended: true, hash: None, text: Some("clavé".into()) });
        assert!(read(&doc_with(0x0400, &t)) == Modify { recommended: true, hash: None, text: None });
        assert!(read(&doc_with(0, &t)) == Modify::default());
        for n in 0..t.len() {
            assert!(read(&doc_with(0x0800, &t[..n])).text.is_none());
        }
    }
}
