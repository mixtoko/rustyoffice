//! Live pictures of some cells: insert one, paste one of what was copied, and go to the cells of one.
use super::dialog::form::{range, Form, Item as Field, Values};
use super::pointing::Points;
use super::*;
use ::spreadsheet::objects_many::Item;
use ::spreadsheet::{names, Content, Range, MAX_COLS};

impl App {
    /// Asks which cells it shows, those that are chosen to begin with, and where it goes: beside them.
    pub(super) fn open_camera(&mut self) {
        if !self.can_edit() {
            return;
        }
        let Some((i, r, _)) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        // Of whole rows or columns, what there is.
        let used = v.workbook.sheets[i].used;
        let end = if r.c1 >= MAX_COLS - 1 { used.1.max(r.c0) } else { r.c1 };
        let at = Range::single(if r.f1 >= ::spreadsheet::MAX_ROWS - 1 { 0 } else { r.f0 }, (end + 2).min(MAX_COLS - 1));
        let texts = vec![(1, format!("={}", ::spreadsheet::r1c1::shown_reference(&names::absolute_ref(&v.workbook, i, r)))), (2, ::spreadsheet::r1c1::cells(at))];
        let items = vec![Field::Text(1, "Celdas que se ven", 200., ""), Field::Text(2, "Se pone en la celda", 200., ""), Field::Note("Es una imagen de esas celdas que cambia con ellas.")];
        let apply = |app: &mut App, v: &Values| -> Result<(), String> {
            let (i, to) = range(app, v.text(2))?;
            let source = dialog::form::typed(app, v.text(1));
            app.put_camera(i, (to.f0, to.c0), source)
        };
        let mut f = Form::new("Imagen vinculada a celdas", items, Box::new(apply));
        f.cells = &[(1, Points::Name), (2, Points::Cell)];
        self.open_form(f, texts);
    }
    fn put_camera(&mut self, i: usize, at: (u32, u32), source: String) -> Result<(), String> {
        let k = self.dialog_edit(|e, v| e.insert_camera(&mut v.workbook, i, at, &source))?;
        if let Some(v) = self.sheet_view() {
            v.go_to_sheet(i);
        }
        self.choose_picture(k);
        Ok(())
    }
    /// Pastes a picture of what was copied, linked to it.
    pub(super) fn paste_camera(&mut self, of: usize, r: Range) -> Result<(), String> {
        let Some((i, to, _)) = self.active() else { return Ok(()) };
        let source = self.sheet_view().filter(|v| of < v.workbook.sheets.len()).map(|v| names::absolute_ref(&v.workbook, of, r)).ok_or("No existe esa hoja")?;
        self.put_camera(i, (to.f0, to.c0), source)
    }
    /// The same, from the menu.
    pub(super) fn paste_copied_camera(&mut self) {
        let id = self.tabs.get(self.current).map(|t| t.id);
        let Some((of, r)) = self.internal.as_ref().filter(|c| Some(c.0) == id && !c.1.cut).map(|c| (c.2, c.1.mark)) else {
            return self.warn("Copia antes las celdas que se verán");
        };
        if let Err(e) = self.paste_camera(of, r) {
            self.notify(e);
        }
    }
    /// To the cells that a picture shows, if it is one of those and they are still there.
    pub(super) fn go_to_seen(&mut self, item: Item) -> bool {
        let Item::Object(k) = item else { return false };
        let Some(v) = self.sheet_view() else { return false };
        let Some(Content::Image(p)) = v.workbook.sheets.get(v.idx).and_then(|h| h.objects.get(k)).map(|o| &o.content) else { return false };
        let Some(c) = p.camera.clone() else { return false };
        match v.workbook.seen_by(v.idx, &c) {
            Some((j, _)) if v.workbook.sheets[j].hidden => self.notify("Esas celdas están en una hoja oculta"),
            Some((j, r)) => {
                v.go_to_sheet(j);
                v.selected = None;
                v.choose_pasted(r);
            }
            None => self.notify("Las celdas que enseñaba esta imagen ya no están"),
        }
        self.dnd = Drag::No;
        true
    }
}

#[cfg(test)]
#[path = "cameras_tests.rs"]
mod tests;
