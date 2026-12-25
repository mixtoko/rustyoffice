//! The rows of a sheet: which cells are theirs. Equal rows, one after another, may share them: a
//! column filled down to the last row, or a file of 1 KB that repeats a row a million times.
use crate::{Cell, Sheet, Workbook};

const NO_STYLE: u16 = u16::MAX;
const SHARED: u16 = 1 << 15;
/// Cells of a row. A sheet has fewer columns; only broken files write more, and the rest is left out.
const MAX_LEN: usize = SHARED as usize - 1;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Row {
    pub num: u32,
    pub begin: u32,
    style: u16,
    /// How many cells, and whether other rows may have the same ones.
    size: u16,
}
impl Row {
    /// Without cells yet: `Sheet::end_row` counts them.
    pub fn new(num: u32, begin: u32, style: Option<u16>) -> Row {
        Row { num, begin, style: style.unwrap_or(NO_STYLE), size: 0 }
    }
    /// The same, with that many cells of its own.
    pub fn sized(self, n: usize) -> Row {
        Row { size: n.min(MAX_LEN) as u16, ..self }
    }
    /// The same with its cells in another place.
    pub fn at(self, begin: u32) -> Row {
        Row { begin, ..self }
    }
    /// The same, with cells that are only its own and are still to come.
    pub fn alone(self, begin: u32) -> Row {
        Row { begin, size: 0, ..self }
    }
    /// This one with the number and the style of another.
    pub fn like(self, o: &Row) -> Row {
        Row { num: o.num, style: o.style, ..self }
    }
    pub fn style(&self) -> Option<u16> {
        (self.style != NO_STYLE).then_some(self.style)
    }
    pub fn set_style(&mut self, e: Option<u16>) {
        self.style = e.unwrap_or(NO_STYLE);
    }
    pub fn len(&self) -> usize {
        (self.size & !SHARED) as usize
    }
    pub fn is_shared(&self) -> bool {
        self.size & SHARED != 0
    }
    pub fn range(&self) -> std::ops::Range<usize> {
        self.begin as usize..self.begin as usize + self.len()
    }
}

impl Sheet {
    pub(crate) fn row_range(&self, i: usize) -> &[Cell] {
        &self.cells[self.rows[i].range()]
    }
    /// The cells after those of the other rows are of the last one.
    pub(crate) fn end_row(&mut self) {
        let Some(r) = self.rows.last_mut().filter(|r| !r.is_shared()) else { return };
        let n = (self.cells.len() - r.begin as usize).min(MAX_LEN);
        r.size = n as u16;
        self.cells.truncate(r.begin as usize + n);
    }
    /// If the last row, just ended, is equal to the one before it, it keeps no cells of its own.
    pub(crate) fn share_row(&mut self) {
        let [.., a, b] = &mut self.rows[..] else { return };
        if a.len() != b.len() || a.len() == 0 {
            return;
        }
        let same = |x: &Cell, y: &Cell| (x.datum, x.col, x.style, x.kind) == (y.datum, y.col, y.style, y.kind) && !x.formula && !y.formula;
        if self.cells[a.range()].iter().zip(&self.cells[b.range()]).all(|(x, y)| same(x, y)) {
            self.cells.truncate(b.begin as usize);
            a.size |= SHARED;
            (b.begin, b.size) = (a.begin, a.size);
        }
    }
    /// Lets other rows have the cells of the last one, and returns it.
    pub(crate) fn share_last(&mut self) -> Option<Row> {
        let r = self.rows.last_mut()?;
        r.size |= if r.len() > 0 { SHARED } else { 0 };
        Some(*r)
    }
    /// One more row with the same cells as the last one.
    pub(crate) fn repeat_row(&mut self, num: u32, style: Option<u16>) {
        let Some(a) = self.rows.last_mut() else { return };
        if a.len() > 0 {
            a.size |= SHARED;
        }
        let (begin, size) = (a.begin, a.size);
        self.rows.push(Row { size, ..Row::new(num, begin, style) });
    }
    /// Gives a row cells of its own, to change them.
    pub(crate) fn own_row(&mut self, i: usize) {
        let r = &mut self.rows[i];
        if r.is_shared() {
            let cells = r.range();
            r.begin = self.cells.len() as u32;
            r.size &= !SHARED;
            self.cells.extend_from_within(cells);
        }
    }
}

impl Workbook {
    /// Whether that many cells more fit: with more than that, what is saved could not be opened whole. Some
    /// room is left for those that are typed one by one.
    pub(crate) fn room(&self, more: usize) -> Result<(), String> {
        const MOST: usize = ooxml::MAX_CELLS as usize / 64 * 63;
        let all: usize = self.sheets.iter().map(|h| h.num_cells()).sum();
        if more > 0 && all + more > MOST { Err("El libro tendría demasiadas celdas: repártelas en varios archivos".into()) } else { Ok(()) }
    }
    /// The same for the cells of each sheet that are not there yet.
    pub(crate) fn room_for<P: Iterator<Item = (u32, u32)>>(&self, all: impl Iterator<Item = (usize, P)> + Clone) -> Result<(), String>
    where
        P: Clone,
    {
        if self.room(all.clone().map(|x| x.1.count()).sum()).is_ok() {
            return Ok(());
        }
        self.room(all.map(|(i, v)| v.filter(|p| self.sheets[i].cell(p.0, p.1).is_none()).count()).sum())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;

    #[test]
    fn equal_rows_share_until_they_change() {
        let mut h = Sheet::default();
        let rows: [&[(u16, u64)]; 6] = [&[(0, 1), (2, 5)], &[(0, 1), (2, 5)], &[(0, 1), (2, 5)], &[(0, 1), (3, 5)], &[], &[]];
        for (i, r) in rows.iter().enumerate() {
            h.rows.push(Row::new(i as u32, h.cells.len() as u32, None));
            h.cells.extend(r.iter().map(|(col, datum)| Cell { datum: *datum, col: *col, style: 0, kind: Kind::Num, formula: false }));
            h.end_row();
            h.share_row();
        }
        assert_eq!((h.cells.len(), h.num_cells(), h.rows[1].is_shared(), h.rows[3].is_shared()), (4, 8, true, false));
        assert_eq!(std::mem::size_of::<Row>(), 12);
        // The one in the middle changes, and then those around it.
        h.cell_mut(1, 0).unwrap().datum = 7;
        h.cell_mut(0, 2).unwrap().datum = 8;
        let all = |h: &Sheet| (0..4).map(|f| h.row(f).iter().map(|c| c.datum).collect::<Vec<_>>()).collect::<Vec<_>>();
        assert_eq!(all(&h), [[1, 8], [7, 5], [1, 5], [1, 5]]);
        h.repeat_row(6, None);
        assert_eq!((h.num_cells(), h.row(6).len()), (8, 0));
    }
}
