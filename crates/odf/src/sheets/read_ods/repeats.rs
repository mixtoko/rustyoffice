//! Rows that repeat the one before them many times: their XML is kept once, and written out while the
//! sheet is compressed.
//!
//! Each copy says its row, but not where its cells are (the format lets it be left out: they come one
//! after another). So all of them have the same text, that takes nothing once compressed and that
//! the reader of `spreadsheet` compares instead of reading it again.
use super::{push_num, Sheet};
use std::io::Read;

/// From this many copies on.
pub(super) const MANY: u32 = 16;
/// Cells of a row that is worth it however few copies it has.
pub(super) const WIDE: usize = 1024;
/// Empty cells written to fill a gap, at most.
pub(super) const MAX_GAP: u32 = 64;

pub(super) struct Repeat {
    /// Where its copies go in the rows of the sheet.
    pub at: usize,
    /// The first copy, from zero, and how many there are.
    pub first: u32,
    pub n: u32,
    /// What follows the number of the row, from its quote on.
    pub tail: String,
}
impl Repeat {
    fn write(&self, o: &mut String, k: u32) {
        o.push_str(super::ROW);
        push_num(o, self.first + k + 1);
        o.push_str(&self.tail);
    }
}

impl Sheet {
    /// All the rows, with the copies.
    pub(super) fn rows(&self) -> Rows<'_> {
        Rows { data: &self.data, repeats: &self.repeats, pos: 0, next: (0, 0), some: String::new(), read: 0 }
    }
    /// The XML of a row that is a copy.
    pub(super) fn copy_of_row(&self, f: u32) -> Option<String> {
        let i = self.repeats.partition_point(|r| r.first <= f).checked_sub(1)?;
        let r = &self.repeats[i];
        let mut o = String::new();
        (f - r.first < r.n).then(|| r.write(&mut o, f - r.first))?;
        Some(o)
    }
}

pub(super) struct Rows<'a> {
    data: &'a str,
    repeats: &'a [Repeat],
    pos: usize,
    /// Repeat and copy that come next.
    next: (usize, u32),
    /// Copies already made, and how much of them has been read.
    some: String,
    read: usize,
}
impl Read for Rows<'_> {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        if self.read == self.some.len() {
            self.read = 0;
            self.some.clear();
            let repeat = self.repeats.get(self.next.0);
            let end = repeat.map_or(self.data.len(), |r| r.at);
            if self.pos < end {
                let n = b.len().min(end - self.pos);
                b[..n].copy_from_slice(&self.data.as_bytes()[self.pos..self.pos + n]);
                self.pos += n;
                return Ok(n);
            }
            let Some(r) = repeat else { return Ok(0) };
            while self.next.1 < r.n && self.some.len() < 1 << 16 {
                r.write(&mut self.some, self.next.1);
                self.next.1 += 1;
            }
            if self.next.1 == r.n {
                self.next = (self.next.0 + 1, 0);
            }
        }
        let n = b.len().min(self.some.len() - self.read);
        b[..n].copy_from_slice(&self.some.as_bytes()[self.read..self.read + n]);
        self.read += n;
        Ok(n)
    }
}
