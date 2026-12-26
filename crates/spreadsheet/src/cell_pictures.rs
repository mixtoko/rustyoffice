//! Pictures that are the content of a cell («Place in Cell» of Excel). In the file the cell is a `#VALUE!` with a
//! `vm`, which leads through `xl/metadata.xml` and `xl/richData` to the picture. Here the cell is that same
//! error, with its `vm` in the upper part of its number: it goes with the cell wherever this one does.
use crate::{Cell, Kind, Workbook};
pub use ooxml::cell_pictures::{CellPicture, Pictures};
use std::sync::Arc;

/// The number of an error that is a picture.
pub(crate) fn mark(error: u64, vm: u32) -> u64 {
    error & 255 | (vm as u64) << 8
}
impl Cell {
    /// The number of its error, if it is one.
    pub(crate) fn fault(&self) -> usize {
        (self.datum & 255) as usize
    }
    /// What a copy of the cell needs besides its value: its shared string, or its picture.
    pub(crate) fn kept(&self) -> Option<u64> {
        (!self.formula && (self.kind == Kind::SharedStr || self.vm().is_some())).then_some(self.datum)
    }
    /// Its `vm`, if it is a picture.
    pub(crate) fn vm(&self) -> Option<u32> {
        (self.kind == Kind::Error && self.datum > 255).then_some((self.datum >> 8) as u32)
    }
}
impl Workbook {
    /// Whether some cell of that sheet has one.
    pub fn has_cell_pictures(&self, i: usize) -> bool {
        !self.pictures.is_empty() && self.sheets.get(i).is_some_and(|h| h.in_range(crate::Range { f0: 0, c0: 0, f1: h.used.0, c1: h.used.1 }).any(|(_, c)| self.cell_picture(c).is_some()))
    }
    /// The picture that a cell has inside.
    pub fn cell_picture(&self, c: &Cell) -> Option<&Arc<CellPicture>> {
        self.pictures.get(c.vm()?.checked_sub(1)? as usize)?.as_ref()
    }
}

#[cfg(test)]
#[path = "cell_pictures_tests.rs"]
mod tests;
