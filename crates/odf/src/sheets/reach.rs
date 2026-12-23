//! Which tables of a spreadsheet have rows down to the last one. LibreOffice gives a column the
//! format that most of its cells have, and only then does it reach below the rows with something.
use super::read_ods::{MANY_ROWS, MAX_ROWS};
use memchr::memmem;
use ooxml::light_sort::LightSort as _;
use ooxml::Error;
use std::io::Read;

/// Bytes looked at each time, the longest tag, and most tables.
const CHUNK: usize = 1 << 18;
const MAX_TAG: usize = 1 << 16;
const MAX_TABLES: usize = 100_000;

/// The number of an attribute in the text of a tag.
fn repeated(tag: &[u8]) -> u32 {
    let k = b"number-rows-repeated=";
    let Some(i) = memmem::find(tag, k) else { return 1 };
    let v = tag.get(i + k.len() + 1..).unwrap_or_default();
    let n = v.iter().take_while(|c| c.is_ascii_digit()).take(10).fold(0u64, |n, c| n * 10 + (c - b'0') as u64);
    n.clamp(1, MAX_ROWS as u64) as u32
}

/// For each table, in the order of the file, whether a run of many rows, or the last row, is in it.
/// Only the rows and the tables are looked for, in large pieces: far less work than reading the cells.
pub(super) fn tables(mut r: impl Read) -> Result<Vec<bool>, Error> {
    let marks = [&b"<table:table-row"[..], b"<table:table ", b"<table:table>", b"</table:table>", b"<table:table/>"].map(memmem::Finder::new);
    let mut out = vec![];
    // Open tables: one inside a cell of another is not a sheet.
    let (mut open, mut row, mut whole) = (0u32, 0u32, false);
    let mut buf = vec![0u8; CHUNK + MAX_TAG];
    let mut len = 0;
    let mut at: Vec<(usize, usize)> = vec![];
    loop {
        let n = r.read(&mut buf[len..]).map_err(|e| Error::Corrupt(e.to_string()))?;
        len += n;
        if n > 0 && len < CHUNK {
            continue;
        }
        // Up to the end of the last whole tag; what is left goes with the next piece.
        let end = memchr::memrchr(b'>', &buf[..len]).map_or(0, |i| i + 1);
        at.clear();
        for (k, m) in marks.iter().enumerate() {
            at.extend(m.find_iter(&buf[..end]).map(|i| (i, k)));
        }
        at.light_sort();
        for (i, k) in &at {
            let tag = &buf[*i..end];
            let tag = &tag[..memchr::memchr(b'>', tag).unwrap_or(tag.len())];
            match k {
                0 if open == 1 && tag.get(16).is_none_or(|c| c.is_ascii_whitespace() || *c == b'/') => {
                    let n = repeated(tag);
                    row = row.saturating_add(n);
                    whole |= n > MANY_ROWS || row >= MAX_ROWS;
                }
                0 => {}
                3 => {
                    if open == 1 && out.len() < MAX_TABLES {
                        out.push(whole);
                    }
                    open = open.saturating_sub(1);
                }
                _ if tag.ends_with(b"/") => {
                    if open == 0 && out.len() < MAX_TABLES {
                        out.push(false);
                    }
                }
                _ => {
                    if open == 0 {
                        (row, whole) = (0, false);
                    }
                    open += 1;
                }
            }
        }
        if n == 0 {
            return Ok(out);
        }
        // Longer than any tag: it is not one of those.
        let rest = if len - end > MAX_TAG { len } else { end };
        buf.copy_within(rest..len, 0);
        len -= rest;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tables_and_how_far_they_go() {
        let t = |s: &str| tables(s.as_bytes()).unwrap();
        let row = |n: u32| format!("<table:table-row table:style-name=\"a\" table:number-rows-repeated=\"{n}\"><table:table-cell/></table:table-row>");
        assert_eq!(t(&format!("<a><table:table table:name=\"x\"><table:table-rows>{}</table:table-rows></table:table><table:table>{}{}</table:table></a>", row(3), row(5), row(1_048_571))), [false, true]);
        assert_eq!(t(&format!("<table:table><table:table-row><table:table-cell><table:table>{}</table:table></table:table-cell></table:table-row></table:table><table:table/><table:table>{}</table:table>", row(9999), row(9999))), [false, false, true]);
        // Cut anywhere between two pieces.
        for n in [CHUNK - 60, CHUNK - 30, CHUNK - 7, CHUNK + MAX_TAG - 40, CHUNK * 2] {
            assert_eq!(t(&format!("<table:table><t>{}</t>{}</table:table><table:table>{}</table:table>", "a".repeat(n), row(9999), row(2))), [true, false], "{n}");
        }
        for s in ["", "<", "<t", "<table:table", "</table:table></table:table>", "<table:table><table:table-row table:number-rows-repeated=", "<table:table><table:table-row table:number-rows-repeated=\"99999999999999\"/></table:table>"] {
            t(s);
        }
    }
}
