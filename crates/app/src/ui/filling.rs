//! Filling cells from the keyboard and the fill handle: down to where the data beside goes,
//! everything selected at once with Ctrl+Enter, and one more row of a table with Tab.
use super::dialog::data::region;
use super::*;
use ::spreadsheet::{Range, MAX_ROWS};

impl App {
    /// Double click on the fill handle: as far as the block of data around goes, also past a gap
    /// in the column beside. What follows right below is written again; after empty cells, what is
    /// written, as a total, is not covered.
    pub(super) fn fill_down(&mut self, r: Range) {
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
        let full = |f: u32, c: u32| h.cell(f, c).is_some_and(|x| x.kind != ::spreadsheet::Kind::Blank || x.formula);
        let sides: Vec<u32> = [r.c0.checked_sub(1), Some(r.c1 + 1)].into_iter().flatten().filter(|c| full(r.f1, *c) || full(r.f1 + 1, *c)).collect();
        let Some(last) = sides.iter().map(|c| region(&h, if full(r.f1, *c) { r.f1 } else { r.f1 + 1 }, *c).f1).max() else { return };
        let (mut f, mut empty) = (r.f1, false);
        while f < last && f + 1 < MAX_ROWS {
            let written = (r.c0..=r.c1).any(|c| full(f + 1, c));
            if written && (empty || !sides.iter().any(|c| full(f + 1, *c))) {
                break;
            }
            empty |= !written;
            f += 1;
        }
        self.fill_in(r, Range { f1: f, ..r });
    }
    /// Ctrl+Enter with several cells selected: all of them get what was typed. Returns whether
    /// there were several.
    pub(super) fn fill_typed(&mut self) -> bool {
        let Some((sheet, at)) = self.tabs.get(self.current).and_then(|p| p.cell.as_ref()).map(|c| (c.sheet, c.pos)) else { return false };
        let ranges = self.sheet_view().filter(|v| v.idx == sheet).map(|v| v.typed_over.clone()).unwrap_or_default();
        if ranges.is_empty() {
            return false;
        }
        self.autocorrect_cell("\n");
        let version = |app: &mut App| app.tabs.get(app.current).and_then(|p| p.editor.as_ref()).map(|e| e.version());
        let before = version(self);
        // The cells below are filled too: there is no list to go on with.
        self.calc.filling = true;
        let went = self.confirm_cell(0, 0);
        self.calc.filling = false;
        if !went {
            return true;
        }
        // Empty ones are written too.
        let cells = ranges.iter().map(super::apart::size).sum();
        let filled = ranges.clone();
        let went = self.edit_group_apart(cells, move |e, l, i| e.repeat(l, i, at, &ranges), {
            let filled = filled.clone();
            move |app, ()| {
                // What was typed and the rest are one step.
                if let Some((b, e)) = before.zip(app.tabs.get_mut(app.current).and_then(|p| p.editor.as_mut())) {
                    e.join_since(b);
                }
                app.grow_columns(&filled);
                app.choose_filled(&filled);
            }
        });
        if went != super::apart::Went::Done {
            self.choose_filled(&filled);
        }
        true
    }
    fn choose_filled(&mut self, v: &[Range]) {
        if let Some(s) = self.sheet_view() {
            s.choose_many(v);
        }
        self.mark();
    }
    /// Tab in the last cell of a table goes on in a new row of it. Returns whether it was there.
    pub(super) fn tab_in_cells(&mut self) -> bool {
        let Some((sheet, r, at)) = self.active() else { return false };
        let last = |h: &::spreadsheet::Sheet| h.tables.iter().any(|t| (t.range.f1, t.range.c1) == at);
        if (r.f0, r.c0) != (r.f1, r.c1) || !self.sheet_view().and_then(|v| v.sheet()).is_some_and(|h| last(&h)) || !self.can_edit() {
            return false;
        }
        let Some(Some((f, c))) = self.edit(|e, v| e.next_table_row(&mut v.workbook, sheet, at)) else { return false };
        if let Some(v) = self.sheet_view() {
            v.go_to_cell(f, c);
        }
        self.mark();
        true
    }
}

#[cfg(test)]
#[path = "filling_tests.rs"]
mod tests;
