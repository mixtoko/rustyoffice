//! The room between a cell's edges and its text, and the text turned a quarter.
use super::table_grid::{cell_indexes, places};
use super::table_layout::{cells, rows, InTable, TCPR_ORDER, TRPR_ORDER};
use super::table_tools::TBLPR_ORDER;
use super::*;

/// Widest margin of a cell, in points: what the readers take.
pub const MAX_CELL_MARGIN: f32 = 200.;

/// How the text of a cell is: its margins (top, right, bottom and left, in points) and whether
/// it is turned to read upwards (-1) or downwards (1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellText {
    pub margin: [f32; 4],
    pub turn: i8,
    pub fill: Option<u32>,
    pub borders: crate::Borders,
}

impl Editor {
    /// What the cell of a paragraph has, with what its table and its style give it.
    pub fn cell_text(&self, p: u32) -> Option<CellText> {
        fn search(blocks: &[Block], p: u32) -> Option<CellText> {
            blocks.iter().find_map(|b| {
                let Block::Table(t) = b else { return None };
                t.rows.iter().flat_map(|f| &f.cells).find_map(|c| {
                    let own = c.blocks.iter().any(|b| matches!(b, Block::Paragraph(x) if x.id == p));
                    if own { Some(CellText { margin: c.margin, turn: c.turn, fill: c.background, borders: c.borders }) } else { search(&c.blocks, p) }
                })
            })
        }
        let stories = self.doc.sections.iter().flat_map(|s| std::iter::once(&s.blocks).chain(s.headers.iter().chain(&s.footers).flatten().map(|b| &**b)));
        stories.chain(self.doc.notes.iter().map(|n| &n.blocks)).find_map(|b| search(b, p))
    }
    /// The margins (top, right, bottom and left, in points) of the chosen cells, or of the whole table.
    pub fn set_cell_margins(&mut self, sel: Selection, margin: [f32; 4], whole: bool) -> R<Selection> {
        self.change_cell_margins(sel, margin.map(Some), whole)
    }
    /// The same, only of some of the sides: the others stay in each cell as they are.
    pub fn change_cell_margins(&mut self, sel: Selection, margin: [Option<f32>; 4], whole: bool) -> R<Selection> {
        if margin.iter().flatten().any(|m| !(0. ..=MAX_CELL_MARGIN).contains(m)) {
            return Err("anchos no válidos".into());
        }
        let c = self.chosen(sel)?;
        let [top, right, bottom, left] = margin.map(|m| m.map(|m| ((m * 20.).round() as i64).to_string()));
        let sides: Vec<(&str, &str, String)> = [("top", "top", top), ("left", "start", left), ("bottom", "bottom", bottom), ("right", "end", right)].into_iter().filter_map(|(n, o, w)| Some((n, o, w?))).collect();
        self.step(sel, false, |e| {
            let InTable { parent, i, mut table, .. } = c.t;
            let was = table.clone();
            // Those sides go from an element, and it too if nothing is left in it.
            let bare = |pr: &mut Elem, n: &str| {
                let Some(x) = pr.child_mut(n) else { return };
                for (n, other, _) in &sides {
                    x.remove(n);
                    x.remove(other);
                }
                if x.elems().next().is_none() {
                    pr.remove(n);
                }
            };
            let put = |e: &mut Editor, pr: &mut Elem, n: &str, order: &[&str]| {
                bare(pr, n);
                let mut x = pr.child(n).cloned().unwrap_or_else(|| e.e(n, &[]));
                pr.remove(n);
                for (n, _, w) in &sides {
                    let m = e.e(n, &[("w", w), ("type", "dxa")]);
                    insert(&mut x, m, &["top", "left", "start", "bottom", "right", "end"]);
                }
                insert(pr, x, order);
            };
            if whole {
                if table.child("tblPr").is_none() {
                    let x = e.e("tblPr", &[]);
                    table.children.insert(0, Child::E(x));
                }
                put(e, table.child_mut("tblPr").expect("recién puesto"), "tblCellMar", TBLPR_ORDER);
                // The cells or rows with their own would stay as they were.
                for f in table.elems_mut().filter(|x| x.is("tr")) {
                    if let Some(x) = f.child_mut("tblPrEx") {
                        bare(x, "tblCellMar");
                    }
                    for x in f.elems_mut().filter(|x| x.is("tc")) {
                        if let Some(p) = x.child_mut("tcPr") {
                            bare(p, "tcMar");
                        }
                    }
                }
            } else {
                e.each_cell(&mut table, &c.rows, (c.from, c.to), |e, pr| put(e, pr, "tcMar", TCPR_ORDER));
            }
            e.note_table(&was, &mut table);
            e.subst(parent, i, 1, vec![Child::E(table)]);
            Ok(sel)
        })
    }
    /// Turns the text of the chosen cells: upwards (-1), downwards (1) or as usual (0). A row
    /// without a height gets one that its text fits in: LibreOffice hides it otherwise.
    pub fn turn_cell_text(&mut self, sel: Selection, turn: i8) -> R<Selection> {
        let c = self.chosen(sel)?;
        // Looked up once: asking for each paragraph would go through the table every time.
        let shown = self.shown();
        let heights: Vec<(usize, i64)> = c.rows.iter().filter_map(|k| if let Child::E(f) = &c.t.table.children[*k] { Some((*k, height_when_turned(&shown, f, (c.from, c.to)))) } else { None }).collect();
        self.step(sel, false, |e| {
            let InTable { parent, i, mut table, .. } = c.t;
            let was = table.clone();
            for (k, h) in heights {
                let Child::E(f) = &mut table.children[k] else { continue };
                let now = f.child("trPr").and_then(|p| p.child("trHeight")).map(|x| x.attr("val").and_then(|v| v.parse::<i64>().ok()));
                let pr = e.trpr_of(f);
                match now {
                    None if turn != 0 => e.set_in(pr, "trHeight", &[("val", &h.to_string()), ("hRule", "atLeast")], TRPR_ORDER),
                    // The one put on turning it goes too.
                    Some(x) if turn == 0 && x == Some(h) => {
                        pr.remove("trHeight");
                    }
                    _ => {}
                }
            }
            e.each_cell(&mut table, &c.rows, (c.from, c.to), |e, pr| match turn {
                0 => {
                    pr.remove("textDirection");
                }
                _ => e.set_in(pr, "textDirection", &[("val", if turn < 0 { "btLr" } else { "tbRl" })], TCPR_ORDER),
            });
            e.note_table(&was, &mut table);
            e.subst(parent, i, 1, vec![Child::E(table)]);
            Ok(sel)
        })
    }
    /// The properties of the cells of some rows that touch these columns of the grid.
    fn each_cell(&mut self, table: &mut Elem, chosen: &[usize], (from, to): (usize, usize), mut change: impl FnMut(&mut Self, &mut Elem)) {
        let chosen: HashSet<usize> = chosen.iter().copied().collect();
        let of: Vec<usize> = rows(table).map(|x| x.0).filter(|k| chosen.contains(k)).collect();
        for k in of {
            let Child::E(f) = &mut table.children[k] else { continue };
            for ((a, b), j) in places(f).into_iter().zip(cell_indexes(f)) {
                if a >= to || from >= b {
                    continue;
                }
                let Child::E(x) = &mut f.children[j] else { continue };
                let mut pr = x.child("tcPr").cloned().unwrap_or_else(|| self.e("tcPr", &[]));
                change(self, &mut pr);
                x.remove("tcPr");
                x.children.insert(0, Child::E(pr));
            }
        }
    }
}

/// Room for the longest line of those cells of a row once turned, in twips, by the size of
/// its letters: at least a word, at most a third of a page.
fn height_when_turned(shown: &HashMap<u32, &Paragraph>, f: &Elem, (from, to): (usize, usize)) -> i64 {
    let mut most = 40f32;
    for ((a, b), c) in places(f).into_iter().zip(cells(f)) {
        if a < to && from < b {
            c.walk(&mut |x| {
                if let Some(p) = Some(x).filter(|x| x.is("p")).and_then(|x| shown.get(&x.id)) {
                    let size = p.chunks.iter().map(|t| t.prop.size).fold(0f32, f32::max);
                    most = most.max(p.text().chars().take(200).count() as f32 * size * 0.6 + 8.);
                }
            });
        }
    }
    (most.min(250.) * 20.).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::TablePart;

    fn table() -> (Editor, Vec<u32>) {
        let mut e = Editor::blank();
        let s = e.start();
        e.insert_table((s, s), 2, 2).unwrap();
        let mut v = vec![];
        crate::paragraphs(&e.doc.sections[0].blocks, &mut |p| v.push(p.id));
        v.truncate(4);
        (e, v)
    }
    fn margins(e: &Editor, v: &[u32]) -> Vec<[f32; 4]> {
        v.iter().map(|p| e.cell_text(*p).unwrap().margin).collect()
    }
    fn at(p: u32) -> Selection {
        (TextPos { p, i: 0 }, TextPos { p, i: 0 })
    }

    #[test]
    fn margins_of_a_cell_and_of_the_table() {
        let (mut e, v) = table();
        let before = margins(&e, &v);
        e.set_cell_margins(at(v[1]), [2., 3., 4., 5.], false).unwrap();
        assert_eq!(margins(&e, &v), [before[0], [2., 3., 4., 5.], before[2], before[3]]);
        // The whole table takes those of the cell too.
        e.set_cell_margins(at(v[0]), [10.; 4], true).unwrap();
        assert_eq!(margins(&e, &v), [[10.; 4]; 4]);
        e.undo(false).unwrap();
        e.undo(false).unwrap();
        assert_eq!(margins(&e, &v), before);
        for bad in [-1., 201., f32::NAN] {
            assert!(e.set_cell_margins(at(v[0]), [bad, 0., 0., 0.], true).is_err());
        }
        // Reading what was written gives the same.
        e.set_cell_margins(at(v[3]), [0., 1., 0., 1.], false).unwrap();
        let again = Editor::new(e.bytes().unwrap()).unwrap();
        let mut w = vec![];
        crate::paragraphs(&again.doc.sections[0].blocks, &mut |p| w.push(p.id));
        assert_eq!(margins(&again, &w[..4])[3], [0., 1., 0., 1.]);
    }
    #[test]
    fn text_turned_in_a_column() {
        let (mut e, v) = table();
        let turns = |e: &Editor| v.iter().map(|p| e.cell_text(*p).unwrap().turn).collect::<Vec<_>>();
        let s = e.select_cells(v[1], TablePart::Column).unwrap();
        e.turn_cell_text(s, -1).unwrap();
        assert_eq!(turns(&e), [0, -1, 0, -1]);
        assert_eq!((e.row_height(v[0]), e.row_height(v[2])), (Some((40., false)), Some((40., false))));
        e.turn_cell_text(at(v[1]), 1).unwrap();
        assert_eq!(turns(&e), [0, 1, 0, -1]);
        e.turn_cell_text(s, 0).unwrap();
        assert_eq!(turns(&e), [0; 4]);
        assert_eq!((e.row_height(v[0]), e.row_height(v[2])), (None, None));
        e.undo(false).unwrap();
        assert_eq!(turns(&e), [0, 1, 0, -1]);
        assert!(e.turn_cell_text(at(e.neighbor(v[3], 1).unwrap()), 1).is_err());
    }
    /// `cargo test -p document long_table -- --ignored --nocapture` says how long it takes.
    #[test]
    #[ignore = "it measures"]
    fn a_column_of_a_long_table() {
        let row: String = (0..4).map(|c| format!("<w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/></w:tcPr><w:p><w:r><w:t>celda {c}</w:t></w:r></w:p></w:tc>")).collect();
        for n in [1000, 5000] {
            let mut e = Editor::blank();
            let x = format!("<w:tbl xmlns:w=\"{W}\"><w:tblGrid>{}</w:tblGrid>{}</w:tbl>", "<w:gridCol w:w=\"2000\"/>".repeat(4), format!("<w:tr>{row}</w:tr>").repeat(n));
            let b = String::from_utf8(e.tree.write()).unwrap().replace("<w:body>", &format!("<w:body>{x}"));
            e.q.set(&e.part.clone(), b.into_bytes());
            let mut e = Editor::new(e.q.write().unwrap()).unwrap();
            let first = e.start().p;
            let s = e.select_cells(first, TablePart::Column).unwrap();
            let mut time = |what: &str, f: &mut dyn FnMut(&mut Editor)| {
                let t = std::time::Instant::now();
                f(&mut e);
                println!("{n} rows, {what}: {:.0} ms", t.elapsed().as_secs_f64() * 1000.);
            };
            time("nothing but choosing", &mut |e| drop(e.chosen(s).unwrap()));
            time("reading it all", &mut |e| {
                e.pending.all = true;
                e.reread().unwrap()
            });
            time("turned", &mut |e| { e.turn_cell_text(s, 1).unwrap(); });
            time("margins", &mut |e| { e.set_cell_margins(s, [3.; 4], false).unwrap(); });
            time("back", &mut |e| { e.turn_cell_text(s, 0).unwrap(); });
            time("cell_text", &mut |e| { e.cell_text(s.1.p).unwrap(); });
        }
    }
}
