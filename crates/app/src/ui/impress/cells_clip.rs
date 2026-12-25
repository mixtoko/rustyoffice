//! Tables of the slides to the clipboard, as the tables of the other programs, and cells pasted
//! over those of a table.
use super::*;
use crate::clip::{self, Ready};
use ooxml::tree::escape;
use presentation::edit::{CellRange, Table};
use presentation::CellView;
use std::fmt::Write as _;

/// The text of a cell with the letters it is seen with. `plain`: what it says.
fn letters(c: &CellView, plain: &str) -> String {
    let mut o = String::new();
    for (p, line) in plain.split('\n').enumerate() {
        if p > 0 {
            o += "<br>";
        }
        let mut at = 0;
        let between = |a: usize, b: usize| line.get(a..b.min(line.len())).map(|s| escape(s).replace('\u{b}', "<br>")).unwrap_or_default();
        for h in c.text.checkpoints.iter().filter(|h| h.para == p) {
            let (a, b) = (h.begin.max(at), h.end.min(line.len()));
            if a >= b {
                continue;
            }
            // The space where a line breaks is not drawn.
            o += &between(at, a);
            let g = &h.letter;
            let _ = write!(o, "<span style=\"color:#{:06X};font-family:'{}';font-size:{}pt\">", g.color & 0xFF_FFFF, escape(&g.font).replace('\'', ""), g.size);
            let tags: Vec<&str> = [(g.bold, "b"), (g.italic, "i"), (g.underline, "u"), (g.strike, "s")].iter().filter(|t| t.0).map(|t| t.1).collect();
            tags.iter().for_each(|t| o += &format!("<{t}>"));
            o += &if h.is_equation() { escape(h.said()) } else { between(a, b) };
            tags.iter().rev().for_each(|t| o += &format!("</{t}>"));
            o += "</span>";
            at = b;
        }
        o += &between(at, line.len());
    }
    o
}

impl SlidesView {
    /// The cells of a table, all or some, as text with tabs and as a web page.
    pub(super) fn cells_out(&mut self, id: u32, range: Option<CellRange>) -> Option<(String, String)> {
        let cells: Vec<CellView> = self.shape(id)?.cells.iter().filter(|c| range.is_none_or(|g| g.holds(c.row, c.col))).cloned().collect();
        let (row, col) = (cells.iter().map(|c| c.row).min()?, cells.iter().map(|c| c.col).min()?);
        let rows = cells.iter().map(|c| c.row + c.rows.max(1)).max()? - row;
        let cols = cells.iter().map(|c| c.col + c.cols.max(1)).max()? - col;
        let i = self.current;
        let said = self.editor.as_mut()?.cell_texts(i, id);
        let mut by_row: Vec<Vec<&CellView>> = vec![vec![]; rows];
        cells.iter().for_each(|c| by_row[c.row - row].push(c));
        let mut grid = vec![vec![String::new(); cols]; rows];
        let mut html = String::from("<html><head><meta charset=\"utf-8\"><meta name=\"generator\" content=\"RustyOffice\"></head><body><!--StartFragment--><table cellspacing=\"0\" style=\"border-collapse:collapse\">\n");
        for (line, here) in grid.iter_mut().zip(by_row) {
            html += "<tr>";
            for c in here {
                let plain = said.get(&c.text.body).map_or("", |s| s);
                // Where its equations are, among the letters.
                let logical = c.text.checkpoints.iter().any(|h| h.is_equation()).then(|| self.editor.as_mut().and_then(|e| e.lines_of(i, c.text.body))).flatten().map(|l| l.join("\n"));
                html += "<td";
                for (n, k) in [("rowspan", c.rows), ("colspan", c.cols)] {
                    if k > 1 {
                        let _ = write!(html, " {n}=\"{k}\"");
                    }
                }
                let align = ["left", "center", "right", "justify"][c.text.paragraphs.first().map_or(0, |p| p.align as usize).min(3)];
                let _ = write!(html, " style=\"text-align:{align}");
                if let Some(f) = c.fill {
                    let _ = write!(html, ";background-color:#{:06X}", f & 0xFF_FFFF);
                }
                let _ = write!(html, "\">{}</td>", letters(c, logical.as_deref().unwrap_or(plain)));
                line[c.col - col] = plain.replace(['\n', '\t', '\u{b}'], " ");
            }
            html += "</tr>\n";
        }
        html += "</table><!--EndFragment--></body></html>";
        let text = grid.iter().map(|r| r.join("\t") + "\n").collect();
        Some((text, html))
    }
}

impl App {
    /// Ctrl+C or Ctrl+X with several cells chosen. `None` if there are none.
    pub(super) fn copy_cells(&mut self, cut: bool) -> Option<WindowCommand> {
        let v = self.slides()?;
        let (id, g) = v.chosen_cells()?;
        let (text, html) = v.cells_out(id, Some(g))?;
        self.offer(Ready(clip::HTML, Arc::new(html.into_bytes())));
        self.copied_text = None;
        if cut {
            self.empty_cells();
        }
        Some(WindowCommand::Copy(text))
    }
    /// Lines with tabs over the cells of a table, from the one written in or the first of those
    /// chosen, with more rows and columns if they are needed. False if that is not what there is.
    pub(super) fn paste_over_cells(&mut self, s: &str) -> bool {
        let Some(v) = self.slides() else { return false };
        let chosen = v.chosen_cells();
        let Some((id, g)) = v.table_target().filter(|_| v.text.is_some()) else { return false };
        if !s.contains('\t') && !(chosen.is_some() && s.trim_end().contains('\n')) {
            return false;
        }
        let what: Vec<Vec<&str>> = s.strip_suffix('\n').unwrap_or(s).split('\n').map(|l| l.split('\t').collect()).collect();
        let (rows, cols) = (g.row + what.len(), g.col + what.iter().map(Vec::len).max().unwrap_or(0));
        self.with_slides(|v, f| {
            let i = v.current;
            let cells = v.shape(id).map(|x| x.cells.clone()).unwrap_or_default();
            let has = (cells.iter().map(|c| c.row + c.rows.max(1)).max().unwrap_or(0), cells.iter().map(|c| c.col + c.cols.max(1)).max().unwrap_or(0));
            v.editor.as_mut().ok_or("no se puede editar")?.at_once(|e| {
                for (is_row, want, has) in [(true, rows, has.0), (false, cols, has.1)] {
                    // Twice as many at most each time: those added are like some that there are.
                    let mut has = has;
                    while has > 0 && has < want {
                        let n = (want - has).min(has);
                        e.table_lines(i, id, is_row, (has - n, has - 1), Table::Behind)?;
                        has += n;
                    }
                }
                let now = e.draw(i, f)?.1.into_iter().find(|x| x.id == id).map(|x| x.cells).unwrap_or_default();
                let there = |c: &CellView| Some((c.text.body, *what.get(c.row.checked_sub(g.row)?)?.get(c.col.checked_sub(g.col)?)?));
                e.write_cells(i, id, &now.iter().filter_map(there).collect())
            })?;
            v.extra.cells = None;
            if let Some(t) = &mut v.text {
                (t.cur, t.anchor) = Default::default();
            }
            v.relayout(id, f);
            Ok(())
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::{Memory, Offer};
    use crate::ui::tests::Bench;

    fn bench() -> (Bench, u32) {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        let v = b.app.slides().unwrap();
        let id = v.editor.as_mut().unwrap().insert_table(0, 2, 2).unwrap();
        v.sel = vec![id];
        b.paint();
        (b, id)
    }
    fn said(b: &mut Bench, id: u32) -> String {
        b.paint();
        b.app.slides().unwrap().cells_out(id, None).unwrap().0
    }
    fn write_in(b: &mut Bench, id: u32) {
        let body = b.app.slides().unwrap().shape(id).unwrap().cells[0].text.body;
        b.app.slides().unwrap().write_cell(id, body, Default::default());
        b.paint();
    }
    fn copy(b: &mut Bench, a: Action) -> Memory {
        let Some(WindowCommand::Copy(s)) = b.app.make(a) else { panic!("nothing copied") };
        Memory(Some(Offer::new(s, b.app.take_extra())))
    }

    #[test]
    fn a_table_is_a_table_in_the_other_programs() {
        let (mut b, id) = bench();
        write_in(&mut b, id);
        assert!(b.app.paste_over_cells("Mes\tNorte y sur\nEnero\t120,5\n"));
        assert_eq!(said(&mut b, id), "Mes\tNorte y sur\nEnero\t120,5\n");
        b.app.slides().unwrap().leave_text();
        b.app.slides().unwrap().sel = vec![id];
        let mut c = copy(&mut b, Action::Copy);
        // In a slide it is still the same one.
        b.app.paste_from(&mut c);
        b.paint();
        assert_eq!(b.app.slides().unwrap().shapes().iter().filter(|s| s.cells.len() == 4).count(), 2);
        // In a sheet, in its cells.
        b.app.make(Action::New);
        b.paint();
        b.app.paste_from(&mut c);
        b.paint();
        let Some(View::Sheet(v)) = b.app.view() else { panic!() };
        let h = v.sheet().unwrap();
        let text = |r, c| v.workbook.visible(&h, r, c);
        assert_eq!((text(0, 1), text(1, 0), text(2, 0)), ("Norte y sur".into(), "Enero".into(), String::new()));
    }
    #[test]
    fn some_cells_go_and_come() {
        let (mut b, id) = bench();
        write_in(&mut b, id);
        // More than there is: rows and columns are added, and it is one step.
        let all = "a\tb\tc\nd\te\tf\ng\th\ti\nj\tk\tl\nm\tn\to\n";
        assert!(b.app.paste_over_cells(all));
        assert_eq!(said(&mut b, id), all);
        b.app.make(Action::Undo);
        assert_eq!(said(&mut b, id), "\t\n\t\n");
        b.app.make(Action::Redo);
        b.paint();
        write_in(&mut b, id);
        let choose = |b: &mut Bench| {
            b.app.slides().unwrap().extra.cells = Some(cells::ChosenCells { shape: id, from: (1, 1), to: (2, 2) });
            b.paint();
        };
        choose(&mut b);
        let c = copy(&mut b, Action::Cut);
        assert_eq!(c.0.as_ref().unwrap().text, "e\tf\nh\ti\n");
        assert!(c.0.as_ref().unwrap().has(clip::HTML));
        assert_eq!(said(&mut b, id), "a\tb\tc\nd\t\t\ng\t\t\nj\tk\tl\nm\tn\to\n");
        choose(&mut b);
        let mut c = c;
        b.app.paste_from(&mut c);
        assert_eq!(said(&mut b, id), all);
        // Text without tabs goes where the cursor is, as always.
        write_in(&mut b, id);
        assert!(!b.app.paste_over_cells("x\ny"));
    }
}
