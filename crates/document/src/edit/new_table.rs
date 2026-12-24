//! A new table with everything it is asked for: size, heading row and style.
use super::*;

/// Rows, and the columns that Word opens.
pub const MAX_TABLE: (usize, usize) = (1000, 63);
/// How the new table looks.
pub enum NewLook {
    /// A plain grid.
    Grid,
    /// Without lines: to put things side by side.
    Bare,
    Style(TableLook),
}
/// Every cell is a paragraph that is laid out.
const MAX_CELLS: usize = 20_000;

impl Editor {
    /// Inserts a table, with its first row repeated on every page if it is a `header`, and with the
    /// `look`. A single undo step.
    pub fn insert_table_as(&mut self, sel: Selection, rows: usize, cols: usize, header: bool, look: &NewLook) -> R<Selection> {
        if rows == 0 || cols == 0 || rows > MAX_TABLE.0 || cols > MAX_TABLE.1 || rows * cols > MAX_CELLS {
            return Err("la tabla es demasiado grande".into());
        }
        self.as_one(|e| {
            let s = e.insert_grid(sel, rows, cols, header, !matches!(look, NewLook::Bare))?;
            match look {
                NewLook::Style(l) => e.set_table_look(s, l, true),
                _ => Ok(s),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(e: &Editor) -> (usize, usize, bool) {
        let b = e.doc.sections[0].blocks.iter().find_map(|b| if let crate::Block::Table(t) = b { Some(t) } else { None });
        b.map_or((0, 0, false), |t| (t.rows.len(), t.rows[0].cells.len(), t.rows[0].cells[0].background.is_some()))
    }
    #[test]
    fn size_heading_and_style_in_one_step() {
        let mut e = Editor::blank();
        let at = e.start();
        let look = e.table_looks("").into_iter().find(|l| l.own.is_some_and(|o| o.0 == LookKind::Grid)).unwrap();
        let look = NewLook::Style(TableLook { style: look.style, parts: [true, false, false, false, true, false] });
        let s = e.insert_table_as((at, at), 30, 12, true, &look).unwrap();
        assert_eq!(table(&e), (30, 12, true));
        assert!(e.table_props(s.1.p).unwrap().header == 1);
        let b = e.bytes().unwrap();
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
        assert_eq!((x.matches("<w:tblHeader").count(), x.matches("<w:tblBorders").count(), x.matches("<w:tblStyle").count()), (1, 0, 1));
        e.undo(false).unwrap();
        assert_eq!(table(&e).0, 0);
        e.undo(true).unwrap();
        assert_eq!(table(&e), (30, 12, true));
    }
    #[test]
    fn sizes_that_cannot_be() {
        let mut e = Editor::blank();
        let at = e.start();
        for (r, c) in [(0, 2), (2, 0), (1001, 1), (1, 64), (1000, 63)] {
            assert!(e.insert_table_as((at, at), r, c, false, &NewLook::Grid).is_err(), "{r}×{c}");
        }
        let t = testdir::CpuTimer::start();
        e.insert_table_as((at, at), 317, 63, true, &NewLook::Grid).unwrap();
        assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
    }
}
