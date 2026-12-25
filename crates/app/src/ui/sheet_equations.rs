//! The equations over the cells: in the text of a shape, or in a box of their own.
use super::equation::Of;
use super::*;
use crate::sheet_view::equations::boxed;
use ::spreadsheet::objects_many::Item;
use document::equations::Row;
use ooxml::text_edit::BodyPos;

impl App {
    /// The panel for the equation that is chosen, or for a new one.
    pub(super) fn open_sheet_equation(&mut self, existing_only: bool) -> bool {
        if !self.can_edit() {
            return false;
        }
        // One that is all there is in the shape that is chosen.
        let alone = !self.writes_in_shape();
        if alone && self.holds_an_equation() {
            self.enter_shape_text(None);
        }
        let chosen = self.sheet_view().and_then(|v| v.writing.as_ref()).and_then(|w| {
            let at = w.chosen_equation(alone)?;
            Some((at, w.equation_at(at)?))
        });
        match chosen {
            Some((at, e)) => self.ask_equation(Of::Sheet(at), Some(&e)),
            None if existing_only => return false,
            None => {
                if alone && self.writes_in_shape() {
                    self.leave_shape_text();
                }
                self.ask_equation(Of::New, None);
            }
        }
        true
    }
    fn holds_an_equation(&mut self) -> bool {
        let [Item::Object(k)] = self.picks()[..] else { return false };
        let Some(v) = self.sheet_view() else { return false };
        let written = v.member_to_write(k, None).and_then(|x| x.1.written);
        written.is_some_and(|w| ooxml::math_run::inside_node(&w.body))
    }
    /// A double click where the text of a shape is being written: on an equation, its panel opens.
    pub(super) fn sheet_equation_click(&mut self, x: f32, y: f32) -> bool {
        let Some(at) = self.sheet_view().and_then(|v| v.equation_under(x, y)) else { return false };
        let Some(e) = self.sheet_view().and_then(|v| v.writing.as_ref()?.equation_at(at)) else { return false };
        self.on_writing(|w| {
            w.go(at, false);
            w.go(BodyPos { i: at.i + 1, ..at }, true);
        });
        self.ask_equation(Of::Sheet(at), Some(&e));
        true
    }
    /// What was written in the panel. A new one with nothing being written goes in a box of its own.
    pub(super) fn put_sheet_equation(&mut self, of: Of, f: &Row) {
        match of {
            Of::Sheet(at) => self.on_writing(|w| w.change_equation(at, f)),
            _ if f.is_empty() => {}
            _ if self.writes_in_shape() => self.on_writing(|w| w.put_equation(f)),
            _ => self.put_equation_boxes(std::slice::from_ref(f)),
        }
    }
    /// Each in a box of its own from the cell with the cursor down, and all chosen.
    pub(super) fn put_equation_boxes(&mut self, v: &[Row]) {
        let Some((sheet, _, (row, col))) = self.active() else { return };
        let Some(View::Sheet(view)) = self.tabs.get(self.current).map(|p| &p.view) else { return };
        let theme = view.workbook.styles.theme.clone();
        let boxes: Vec<_> = v.iter().filter_map(|f| boxed(f, &theme, &mut self.fonts)).collect();
        if boxes.is_empty() {
            return;
        }
        let new = self.edit(|e, v| {
            let s = v.workbook.sheets.get(sheet).ok_or("no es una hoja")?;
            let (x, mut y) = (s.width.pos(col), s.height.pos(row));
            let mut all = vec![];
            for (shape, text, (w, h)) in &boxes {
                all.push(([x, y, *w, *h], shape, &text.root));
                y += h;
            }
            e.insert_all_written(&mut v.workbook, sheet, &all)
        });
        if let (Some(new), Some(v)) = (new, self.sheet_view()) {
            v.pick(new.into_iter().map(Item::Object).collect());
            v.reveal_picks();
        }
    }
}

#[cfg(test)]
#[path = "sheet_equations_tests.rs"]
mod tests;
