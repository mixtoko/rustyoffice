//! Which parts of a table style apply to a cell, and which of their lines goes on each side of it.
use crate::xml::Node;

/// Where a cell is, and what its table asks for.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub row: usize,
    pub col: usize,
    /// The row and the column after those it covers.
    pub row_end: usize,
    pub col_end: usize,
    pub rows: usize,
    pub cols: usize,
    /// The first row, last row, bands of rows, first column, last column and bands of columns.
    pub on: [bool; 6],
}
/// The sides of a cell: left, right, top and bottom.
pub const SIDES: [&str; 4] = ["left", "right", "top", "bottom"];

impl Place {
    /// The parts that apply, from strongest to weakest, with how strong each one is.
    pub fn parts<'n>(&self, style: &'n Node) -> Vec<(u8, &'n Node)> {
        let [first_row, last_row, band_row, first_col, last_col, band_col] = self.on;
        let (top, bottom) = (first_row && self.row == 0, last_row && self.row + 1 == self.rows);
        let (left, right) = (first_col && self.col == 0, last_col && self.col + 1 == self.cols);
        let odd = |k: usize, titles: bool| (k - (titles && k > 0) as usize) % 2 == 1;
        let names = [
            (top && left, "nwCell"),
            (top && right, "neCell"),
            (bottom && left, "swCell"),
            (bottom && right, "seCell"),
            (top, "firstRow"),
            (bottom, "lastRow"),
            (left, "firstCol"),
            (right, "lastCol"),
            (band_row && !top && !bottom, if odd(self.row, first_row) { "band2H" } else { "band1H" }),
            (band_col && !left && !right, if odd(self.col, first_col) { "band2V" } else { "band1V" }),
            (true, "wholeTbl"),
        ];
        (0u8..).zip(names).filter(|(_, n)| n.0).filter_map(|(k, n)| Some((10 - k, style.child(n.1)?))).collect()
    }
    /// What a part says of a side of the cell. The lines around a part are only on its edge; on
    /// the other sides of its cells go those of its inside.
    pub fn line<'n>(&self, part: &'n Node, side: usize) -> Option<&'n Node> {
        let edge = match (side, &*part.name) {
            (0, "wholeTbl" | "firstRow" | "lastRow" | "band1H" | "band2H") => self.col == 0,
            (1, "wholeTbl" | "firstRow" | "lastRow" | "band1H" | "band2H") => self.col_end >= self.cols,
            (2, "wholeTbl") => self.row == 0,
            (3, "wholeTbl") => self.row_end >= self.rows,
            (2, "firstCol" | "lastCol" | "band1V" | "band2V") => self.row <= self.on[0] as usize,
            (3, "firstCol" | "lastCol" | "band1V" | "band2V") => self.row_end + self.on[1] as usize >= self.rows,
            _ => true,
        };
        part.path(&["tcStyle", "tcBdr"])?.child(if edge { SIDES[side] } else if side < 2 { "insideV" } else { "insideH" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(row: usize, col: usize) -> Place {
        Place { row, col, row_end: row + 1, col_end: col + 1, rows: 4, cols: 4, on: [true, true, true, true, false, false] }
    }
    fn names(p: Place, s: &Node) -> Vec<&str> {
        p.parts(s).iter().map(|n| &*n.1.name).collect()
    }
    #[test]
    fn parts_and_their_lines() {
        // Themed 1, which has nearly all of them, and dark 1 for the corners.
        let s = super::super::known("{3C2FFA5D-87B4-456A-9821-1D502468CF0F}").unwrap();
        assert_eq!(names(place(0, 1), &s), ["firstRow", "wholeTbl"]);
        assert_eq!(names(place(1, 0), &s), ["firstCol", "band1H", "wholeTbl"]);
        assert_eq!(names(place(2, 2), &s), ["wholeTbl"]);
        assert_eq!(names(place(3, 3), &s), ["lastRow", "wholeTbl"]);
        let d = super::super::known("{125E5076-3810-47DD-B79F-674D7AD40C01}").unwrap();
        assert_eq!(names(place(0, 0), &d), ["nwCell", "firstRow", "firstCol", "wholeTbl"]);
        assert!(place(0, 0).parts(&d).windows(2).all(|w| w[0].0 > w[1].0));
        // The header only has lines at its two ends, and none between its cells.
        let head = s.child("firstRow").unwrap();
        let what = |p: Place, side: usize| p.line(head, side).map(|n| (n.name.to_string(), n.child("lnRef").is_some()));
        assert_eq!(what(place(0, 0), 0), Some(("left".into(), true)));
        assert_eq!(what(place(0, 1), 0), Some(("insideV".into(), false)));
        assert_eq!(what(place(0, 3), 1), Some(("right".into(), true)));
        assert_eq!(what(place(0, 2), 3), Some(("bottom".into(), true)));
        // The first column begins under the header and ends above the totals.
        let col = s.child("firstCol").unwrap();
        let side = |p: Place, k: usize| p.line(col, k).map(|n| n.name.to_string()).unwrap();
        assert_eq!([side(place(1, 0), 2), side(place(1, 0), 3), side(place(2, 0), 2), side(place(2, 0), 3)], ["top", "insideH", "insideH", "bottom"]);
    }
}
