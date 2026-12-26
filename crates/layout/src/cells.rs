//! The cells of a table already laid out: with each letter typed in one, the others are not again.
use crate::pages::{Engine, Piece};
use document::{Cell, TextStamp};
use std::collections::HashMap;
use std::sync::Arc;

/// Pieces, texts and commands kept: those of a few dozen pages of tables.
const MOST: usize = 100_000;
/// Tables inside others beyond this are not kept: the last ones are not even laid out.
const DEEP: usize = 30;

/// Which text it is, how wide, whether inside a turned cell or a box that is being measured, and
/// the colour it is over, and the paragraph whose shapes are seen straight.
type Key = (u64, u32, bool, bool, Option<document::Color>, u32, u32);
type Kept = Arc<(Vec<Piece>, usize)>;
/// Those of the last time and those of now.
#[derive(Default)]
pub(crate) struct Cells {
    before: HashMap<Key, Kept>,
    now: HashMap<Key, Kept>,
    size: usize,
    #[cfg(test)]
    pub reused: usize,
}
impl Cells {
    /// Another layout begins: what the last one did not use goes, unless it had no tables.
    pub fn turn(&mut self) {
        if !self.now.is_empty() {
            self.before = std::mem::take(&mut self.now);
        }
        self.size = 0;
    }
    /// What was being laid out was left halfway: those it did not reach are still good.
    pub fn unused(&mut self) {
        for (k, v) in std::mem::take(&mut self.before) {
            self.keep(k, v);
        }
    }
    fn keep(&mut self, k: Key, v: Kept) {
        if self.size + v.1 <= MOST {
            self.size += v.1;
            self.now.insert(k, v);
        }
    }
}
fn size(v: &[Piece]) -> usize {
    v.iter().map(|p| 1 + p.d.texts.len() + p.d.cmds.len() + p.row.as_ref().map_or(0, |r| r.size())).sum()
}

impl Engine<'_> {
    /// The text of a cell in lines, or as it was if nothing has changed in it.
    pub(crate) fn cell_pieces(&mut self, c: &Cell, text: Option<&TextStamp>, w: f32) -> Vec<Piece> {
        self.in_cell = true;
        let Some(text) = text.filter(|_| self.cells.is_some()) else { return self.stack_waiting(&c.blocks, w) };
        if self.doc.shows_headings || self.doc.linked_boxes || self.depth > DEEP || self.drop.is_some() {
            return self.stack_waiting(&c.blocks, w);
        }
        let k = (text.number(), w.to_bits(), self.in_turned, self.in_grown, self.over, self.straight, if self.doc.grid_in_tables { self.grid.to_bits() } else { 0 });
        let known = self.cells.as_mut().and_then(|x| x.now.get(&k).cloned().or_else(|| {
            let v = x.before.remove(&k)?;
            x.keep(k, v.clone());
            Some(v)
        }));
        if let Some(v) = known {
            #[cfg(test)]
            if let Some(x) = &mut self.cells {
                x.reused += 1;
            }
            #[cfg(debug_assertions)]
            {
                let cells = self.cells.take();
                assert!(format!("{:?}", self.stack_waiting(&c.blocks, w)) == format!("{:?}", v.0), "a cell that is not as it was");
                self.cells = cells;
            }
            self.in_cell = false;
            return v.0.clone();
        }
        let before = std::mem::take(&mut self.varies);
        let v = self.stack_waiting(&c.blocks, w);
        if let Some(x) = self.cells.as_mut().filter(|_| !self.varies && self.drop.is_none()) {
            x.keep(k, Arc::new((v.clone(), size(&v))));
        }
        self.varies |= before;
        v
    }
}

#[cfg(test)]
mod tests {
    use crate::*;
    use document::edit::{Change, Editor, TextPos};

    /// With each letter in a cell all its table was laid out again.
    #[test]
    fn only_the_cell_that_changes_is_laid_out() {
        let mut e = Editor::blank();
        let at = e.start();
        let mut s = e.insert_table((at, at), 40, 3).unwrap();
        s = e.write(s, "Uno, dos y tres palabras que no caben en una sola línea de la celda.", &[]).unwrap();
        s = e.split(s).unwrap();
        s = e.insert_table(s, 2, 2).unwrap();
        e.take_change();
        let mut f = Fonts::default();
        let (mut p, mut h) = layout_editable(&e.doc, &mut f);
        h.keep_cells();
        let mut check = |e: &mut Editor, least: usize, what: &str| {
            let (Change::Paragraph(i, b) | Change::Block(i, b)) = e.take_change() else { panic!("{what}") };
            h.cells.as_mut().unwrap().reused = 0;
            assert!(relayout(&e.doc, &mut f, i, b, &mut p, &mut h), "{what}");
            assert_eq!(format!("{p:?}"), format!("{:?}", layout_editable(&e.doc, &mut f).0), "{what}");
            let n = h.cells.as_ref().unwrap().reused;
            assert!(n >= least, "{what}: {n}");
        };
        // The first time there is nothing yet; then, all but the cell and the one it is in.
        for (i, c) in ["a", "b", " ", "palabra"].iter().enumerate() {
            s = e.write(s, c, &[]).unwrap();
            check(&mut e, if i == 0 { 0 } else { 119 + 3 }, c);
        }
        s = e.split(s).unwrap();
        check(&mut e, 122, "Enter");
        s = e.delete_forward(s.1, -1, false).unwrap();
        check(&mut e, 122, "Backspace");
        // In another cell of the one outside, and undoing it.
        let mut q = s.1.p;
        for _ in 0..12 {
            q = e.neighbor(q, 1).unwrap();
        }
        let at = TextPos { p: q, i: 0 };
        e.write((at, at), "otra", &[]).unwrap();
        check(&mut e, 118, "another");
        e.undo(false).unwrap();
        check(&mut e, 118, "undone");
    }
}
