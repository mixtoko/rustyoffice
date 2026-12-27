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
    /// Whether it has something, and not only its looks.
    pub(crate) fn is_written(&self) -> bool {
        self.kind != crate::Kind::Blank || self.formula
    }
    /// The number of its error, if it is one.
    pub(crate) fn fault(&self) -> usize {
        (self.datum & 255) as usize
    }
    /// Its formula gives #NAME?. Wherever it goes, it says so while it calls what does not exist.
    pub(crate) fn misnamed(&self) -> bool {
        self.formula && self.kind == Kind::Error && self.fault() == crate::eval::NAME as usize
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
    /// The picture that a cell has inside.
    pub fn cell_picture(&self, c: &Cell) -> Option<&Arc<CellPicture>> {
        self.picture_of(c.vm().map(|_| c.datum)?)
    }
    /// The same, from what [`Cell::kept`] gives.
    pub(crate) fn picture_of(&self, kept: u64) -> Option<&Arc<CellPicture>> {
        self.pictures.get((kept >> 8).checked_sub(1)? as usize)?.as_ref()
    }
}

#[cfg(test)]
#[path = "cell_pictures_tests.rs"]
mod tests;
