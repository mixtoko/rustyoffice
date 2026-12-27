//! The width of the columns and the height of the rows of a table on a slide: dragging the line after
//! them, with a double click on it, or with numbers.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::super::measures;
use super::objects::cm;
use super::*;
use render::Dash;
use presentation::edit::{CellRange, LEAST_LINE, MOST_LINE};

/// The line after a column, or after a row, of a table.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) struct TableLine {
    pub id: u32,
    pub rows: bool,
    pub k: usize,
    /// Where the column begins, where the line was and where it is now, in slide points.
    begin: f32,
    was: f32,
    at: f32,
    /// From where it was caught to the line.
    off: f32,
}
/// What can be asked for with numbers, in points.
const SIZES: std::ops::RangeInclusive<f32> = LEAST_LINE..=MOST_LINE;
pub(super) const WIDTH: u8 = 60;
pub(super) const HEIGHT: u8 = 61;

impl SlidesView {
    /// The line under a point of the screen, of the table that is chosen or written in.
    pub(super) fn table_line_at(&self, x: f32, y: f32) -> Option<TableLine> {
        /// How far from it, in pixels.
        const NEAR: f32 = 4.;
        if self.editor.is_none() || self.sel.len() > 1 || self.tool().is_some() {
            return None;
        }
        let id = self.a_table()?;
        let f = self.shape(id).filter(|f| !f.lock.size)?;
        let p = self.to_slide(x, y);
        let (sx, sy) = paint::rotate(p, f, -f.rotation);
        let near = NEAR / self.position.k.max(1e-6);
        let mut best: Option<(f32, TableLine)> = None;
        for c in &f.cells {
            let [cx, cy, w, h] = c.bbox;
            for (rows, k, begin, at, p, across) in [
                (false, c.col + c.cols.max(1) - 1, cx, cx + w, sx, (cy..=cy + h).contains(&sy)),
                (true, c.row + c.rows.max(1) - 1, cy, cy + h, sy, (cx..=cx + w).contains(&sx)),
            ] {
                let far = (p - at).abs();
                if across && far <= near && best.is_none_or(|b| far < b.0) {
                    best = Some((far, TableLine { id, rows, k, begin, was: at, at, off: at - p }));
                }
            }
        }
        let mut l = best?.1;
        // Of a merged one, only its last column changes.
        l.begin = f.cells.iter().find(|c| if l.rows { c.row == l.k } else { c.col == l.k })?.bbox[l.rows as usize];
        Some(l)
    }
    pub(super) fn table_line_cursor(&self, x: f32, y: f32) -> Option<Cursor> {
        self.table_line_at(x, y).map(|l| self.along(&l))
    }
    /// The cursor of the way it goes: that of a table on its side is the other one.
    fn along(&self, l: &TableLine) -> Cursor {
        let side = self.shape(l.id).is_some_and(|f| f.rotation.to_radians().sin().abs() > 0.7);
        if l.rows != side { Cursor::RowResize } else { Cursor::ColResize }
    }
    pub(super) fn table_line_drag(&mut self, sx: f32, sy: f32, still: bool) -> Cursor {
        let Gesture::Line(l) = self.gesture else { return Cursor::Arrow };
        let cursor = self.along(&l);
        let (sx, sy) = self.shape(l.id).map_or((sx, sy), |f| paint::rotate((sx, sy), f, -f.rotation));
        let Gesture::Line(l) = &mut self.gesture else { return cursor };
        let to = if l.rows { sy } else { sx } + l.off;
        l.at = if still { l.was } else { to.max(l.begin + LEAST_LINE).min(l.begin + MOST_LINE) };
        cursor
    }
    /// Where the line would be, over all of the table.
    pub(super) fn table_line_mark(&self, o: &mut Vec<Command>, t: &Theme) {
        let Gesture::Line(l) = self.gesture else { return };
        let Some(f) = self.shape(l.id) else { return };
        let [x, y, w, h] = f.bbox;
        let (a, b) = if l.rows { ((x, l.at), (x + w, l.at)) } else { ((l.at, y), (l.at, y + h)) };
        let (a, b) = (self.to_screen(Some(f), a), self.to_screen(Some(f), b));
        o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: 1.5, color: t.accent, dash: Dash::Dashed });
    }
    /// The table chosen, the cells an order on it is for and the width and the height that all of them have.
    pub(super) fn line_sizes(&self) -> Option<(u32, CellRange, [Option<f32>; 2])> {
        let id = self.a_table()?;
        let (rows, cols) = self.shape(id)?.cells.iter().fold((0, 0), |m, c| (m.0.max(c.row + c.rows.max(1)), m.1.max(c.col + c.cols.max(1))));
        let all = CellRange { row: 0, col: 0, last_row: rows.max(1) - 1, last_col: cols.max(1) - 1 };
        let g = self.table_target().filter(|_| self.text.is_some()).map_or(all, |t| t.1);
        Some((id, g, [self.line_size(id, false, (g.col, g.last_col)), self.line_size(id, true, (g.row, g.last_row))]))
    }
    /// That of some columns or rows, if it is the same.
    fn line_size(&self, id: u32, rows: bool, n: (usize, usize)) -> Option<f32> {
        let cells = &self.shape(id)?.cells;
        // Where each one begins and ends; between two merged ones there may be none that says it.
        let edge = |k: usize| {
            let begins = cells.iter().find(|c| if rows { c.row == k } else { c.col == k }).map(|c| c.bbox[rows as usize]);
            begins.or_else(|| cells.iter().find(|c| if rows { c.row + c.rows == k } else { c.col + c.cols == k }).map(|c| c.bbox[rows as usize] + c.bbox[rows as usize + 2]))
        };
        let mut sizes = (n.0..=n.1).map(|k| Some(edge(k + 1)? - edge(k)?));
        let first = sizes.next()??;
        sizes.all(|s| s.is_some_and(|s| (s - first).abs() < 0.05)).then_some(first)
    }
}

/// A width and a height as they are written in their fields.
pub(super) fn shown(sizes: [Option<f32>; 2]) -> Vec<(u8, String)> {
    [WIDTH, HEIGHT].into_iter().zip(sizes).map(|(id, s)| (id, s.map(cm).unwrap_or_default())).collect()
}
/// What those fields ask for: nothing if they are as they were, or empty.
pub(super) fn asked(d: &Dialog, was: [Option<f32>; 2]) -> Result<[Option<f32>; 2], String> {
    let mut o = [None; 2];
    for (k, id) in [WIDTH, HEIGHT].into_iter().enumerate() {
        let s = d.text(id).trim();
        if !s.is_empty() && was[k].is_none_or(|w| cm(w) != s) {
            o[k] = Some(measures::between(s, SIZES)?);
        }
    }
    Ok(o)
}
/// The columns and the rows of some cells with these sizes.
pub(super) fn put(e: &mut Editor, i: usize, id: u32, g: CellRange, sizes: [Option<f32>; 2]) -> Result<(), String> {
    if let Some(w) = sizes[0] {
        e.size_lines(i, id, false, (g.col, g.last_col), w)?;
    }
    if let Some(h) = sizes[1] {
        e.size_lines(i, id, true, (g.row, g.last_row), h)?;
    }
    Ok(())
}

struct Sizes {
    id: u32,
    range: CellRange,
    was: [Option<f32>; 2],
}
impl Content for Sizes {
    fn title(&self) -> String {
        "Ancho de columna y alto de fila".into()
    }
    fn width(&self) -> f32 {
        360.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let row = |s: &str, id: u8| vec![Control::Column(220., vec![vec![Control::Label(units::label(s))]]), Control::TextField { id, width: 80. }];
        vec![row("Ancho de columna (cm)", WIDTH), row("Alto de fila (cm)", HEIGHT), vec![Control::Muted("Una fila no baja de lo que ocupa su texto".into())]]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, _: Act) {}
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let sizes = asked(d, self.was)?;
        let (id, g) = (self.id, self.range);
        if sizes != [None; 2] {
            app.with_slides(|v, _| {
                let i = v.current;
                v.editor.as_mut().ok_or("no se puede editar")?.group(|e| put(e, i, id, g, sizes))
            });
        }
        Ok(())
    }
}

impl App {
    /// The mouse goes down on a line: it is dragged, or with a double click it fits what is before it.
    pub(super) fn table_line_press(&mut self, x: f32, y: f32, times: u32) -> bool {
        let Some(l) = self.slides().and_then(|v| v.table_line_at(x, y)) else { return false };
        if times >= 2 {
            self.fit_table_line(Some((l.id, l.rows, l.k)));
        } else if let Some(v) = self.slides() {
            v.gesture = Gesture::Line(l);
        }
        true
    }
    pub(super) fn table_line_release(&mut self, l: TableLine) {
        if (l.at - l.was).abs() < 0.05 {
            return;
        }
        self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.size_lines(v.current, l.id, l.rows, (l.k, l.k), l.at - l.begin));
    }
    /// A line fitted to what it has or, with none said, the columns of the cells chosen.
    pub(super) fn fit_table_line(&mut self, line: Option<(u32, bool, usize)>) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let lines: Vec<(u32, bool, usize)> = match line {
            Some(l) => vec![l],
            None => match self.slides().and_then(|v| v.line_sizes()) {
                Some((id, g, _)) => (g.col..=g.last_col).map(|k| (id, false, k)).collect(),
                None => return self.notify("Elige antes una tabla"),
            },
        };
        self.with_slides(|v, f| {
            let i = v.current;
            v.editor.as_mut().ok_or("no se puede editar")?.group(|e| lines.iter().try_for_each(|(id, rows, k)| e.fit_line(i, *id, *rows, *k, f)))
        });
    }
    pub(super) fn open_line_sizes(&mut self, rows: bool) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let fonts = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        v.ensure(fonts);
        let Some((id, range, was)) = v.line_sizes() else { return self.notify("Elige antes una tabla") };
        self.open_dialog(Box::new(Sizes { id, range, was }), shown(was), if rows { HEIGHT } else { WIDTH });
    }
}

#[cfg(test)]
#[path = "table_lines_tests.rs"]
mod tests;
