//! Slicers of tables and pivot tables: clicking their buttons and making new ones.
use super::data_tools::Tool;
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use ::spreadsheet::Of;

const FIELDS: u8 = 1;

/// Data > Slicer: the columns that will have one.
struct NewSlicers {
    of: Of,
    names: Vec<String>,
    on: Vec<bool>,
    last: usize,
}
impl Content for NewSlicers {
    fn title(&self) -> String {
        "Insertar segmentación de datos".into()
    }
    fn width(&self) -> f32 {
        380.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let options = self.names.iter().zip(&self.on).map(|(n, on)| if *on { format!("✓ {n}") } else { format!("    {n}") }).collect();
        vec![vec![Control::Label("Columnas para filtrar con botones".into())], vec![Control::List { id: FIELDS, width: 340., rows: 10, options, selected: self.last }]]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        if let Act::Choose(FIELDS, i) = a {
            let i = i as usize;
            if let Some(x) = self.on.get_mut(i) {
                *x = !*x;
                self.last = i;
            }
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        let which: Vec<usize> = self.on.iter().enumerate().filter(|x| *x.1).map(|x| x.0).collect();
        match &mut self.of {
            Of::Table { columns, .. } => *columns = which,
            Of::Pivot { fields, .. } => *fields = which,
        }
        let of = &self.of;
        app.dialog_edit(|e, v| e.insert_slicers(&mut v.workbook, of)).map(|_| ())
    }
}

impl App {
    /// The columns to choose from, of the table or the pivot table under the cursor.
    pub(super) fn open_slicers(&mut self) {
        let Some((i, _, (f, c))) = self.active() else { return };
        let (of, names) = if let Some((sheet, pivot)) = self.pivot_here() {
            let Some(d) = self.edit(|e, v| e.read_pivot(&v.workbook, sheet, pivot)) else { return };
            let Some(v) = self.sheet_view() else { return };
            (Of::Pivot { sheet, pivot, fields: vec![] }, ::spreadsheet::pivot::fields(&v.workbook, &d))
        } else {
            let Some(v) = self.sheet_view() else { return };
            let Some((k, t)) = v.workbook.table_at(i, f, c) else {
                return self.notify("Pon el cursor en una tabla o en una tabla dinámica");
            };
            (Of::Table { sheet: i, table: k, columns: vec![] }, t.columns.clone())
        };
        let on = vec![false; names.len()];
        self.open_dialog(Box::new(NewSlicers { of, names, on, last: 0 }), vec![], FIELDS);
    }
    /// What can be clicked of the slicers in view.
    pub(super) fn slicer_areas(&mut self) {
        let Some(v) = self.sheet_view() else { return };
        let list = v.slicer_spots();
        let cmd = |t| Action::Data(data::DataAction::Tool(t));
        for (i, s) in list {
            let i = i as u16;
            self.areas.extend(s.buttons.into_iter().map(|(c, n)| (c, cmd(Tool::Slicer(i, n as u16)))));
            self.areas.extend(s.clear.map(|c| (c, cmd(Tool::ClearSlicer(i)))));
            self.areas.extend(s.up.map(|c| (c, cmd(Tool::ScrollSlicer(i, false)))));
            self.areas.extend(s.down.map(|c| (c, cmd(Tool::ScrollSlicer(i, true)))));
        }
    }
    /// A button of a slicer: only it or, with Ctrl, it as well.
    pub(super) fn slicer_click(&mut self, i: usize, n: usize) {
        let toggle = self.ctrl_pressed;
        self.edit(|e, v| e.choose_slicer(&mut v.workbook, v.idx, i, n, toggle));
    }
    pub(super) fn clear_slicer(&mut self, i: usize) {
        self.edit(|e, v| e.clear_slicer(&mut v.workbook, v.idx, i));
    }
    /// The wheel over a slicer moves its buttons.
    pub(super) fn slicer_wheel(&mut self, dy: f64) -> bool {
        let (x, y) = self.mouse;
        let x = self.sheet_x(x, y);
        let Some(v) = self.sheet_view() else { return false };
        let Some(i) = v.slicer_under(x, y) else { return false };
        if dy != 0. {
            v.scroll_slicer(i, if dy > 0. { 2 } else { -2 }, false);
        }
        true
    }
}

#[cfg(test)]
#[path = "slicers_tests.rs"]
mod tests;
