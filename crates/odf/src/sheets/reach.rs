//! Which tables of a spreadsheet have rows down to the last one. LibreOffice gives a column the
//! format that most of its cells have, and only then does it reach below the rows with something.
use super::read_ods::MANY_ROWS;
use ooxml::Error;
use spreadsheet::MAX_ROWS;
use std::io::{BufRead, BufReader, Read};

/// Longest tag looked at, and most tables.
const MAX_TAG: usize = 1 << 16;
const MAX_TABLES: usize = 100_000;

/// The number of an attribute in the text of a tag.
fn repeated(tag: &[u8]) -> u32 {
    let k = b"number-rows-repeated=";
    let Some(i) = memchr::memmem::find(tag, k) else { return 1 };
    let v = tag.get(i + k.len() + 1..).unwrap_or_default();
    let n = v.iter().take_while(|c| c.is_ascii_digit()).take(10).fold(0u64, |n, c| n * 10 + (c - b'0') as u64);
    n.clamp(1, MAX_ROWS as u64) as u32
}

/// For each table, in the order of the file, whether a run of many rows, or the last row, is in it.
/// It only looks for the tags that count: far less work than reading the cells.
pub(super) fn tables(r: impl Read) -> Result<Vec<bool>, Error> {
    let mut r = BufReader::with_capacity(1 << 16, r);
    let mut out = vec![];
    // Open tables: one inside a cell of another is not a sheet.
    let (mut open, mut row, mut whole) = (0u32, 0u32, false);
    let mut tag = vec![];
    loop {
        if r.skip_until(b'<').map_err(|e| Error::Corrupt(e.to_string()))? == 0 {
            return Ok(out);
        }
        // Most tags are of cells and their text: a look at the beginning is enough.
        let b = r.fill_buf().map_err(|e| Error::Corrupt(e.to_string()))?;
        if !matches!(b.first(), Some(b't' | b'/')) || b.len() > 8 && !b.starts_with(b"table:ta") && !b.starts_with(b"/table:t") {
            continue;
        }
        tag.clear();
        (&mut r).take(MAX_TAG as u64).read_until(b'>', &mut tag).map_err(|e| Error::Corrupt(e.to_string()))?;
        let end = tag.iter().position(|c| c.is_ascii_whitespace() || matches!(c, b'>')).unwrap_or(tag.len());
        let empty = tag.ends_with(b"/>");
        match tag[..end].strip_suffix(b"/").unwrap_or(&tag[..end]) {
            b"table:table" => {
                if open == 0 {
                    (row, whole) = (0, false);
                }
                open += !empty as u32;
                if empty && open == 0 && out.len() < MAX_TABLES {
                    out.push(false);
                }
            }
            b"/table:table" => {
                if open == 1 && out.len() < MAX_TABLES {
                    out.push(whole);
                }
                open = open.saturating_sub(1);
            }
            b"table:table-row" if open == 1 => {
                let n = repeated(&tag);
                row = row.saturating_add(n);
                whole |= n > MANY_ROWS || row >= MAX_ROWS;
            }
            _ => {}
        }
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
        for s in ["", "<", "<t", "<table:table", "</table:table></table:table>", "<table:table><table:table-row table:number-rows-repeated=", "<table:table><table:table-row table:number-rows-repeated=\"99999999999999\"/></table:table>"] {
            t(s);
        }
    }
}
