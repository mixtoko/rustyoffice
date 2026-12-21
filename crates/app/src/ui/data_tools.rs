//! Calc tools of the «Datos» menu that are not panels: page break view, formula tracer and the
//! menus that lead to the dialogs of `dialog::analysis`, `dialog::drawings` and the like.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Tool {
    /// A menu that opens in the place of this one.
    Menu(Group),
    BreakView,
    RemoveBreaks,
}
/// The menus.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Group {
    Breaks,
}

fn cmd(t: Tool) -> Action {
    Action::Data(data::DataAction::Tool(t))
}

impl App {
    /// Entries of the «Datos» menu.
    pub(super) fn tool_entries(&mut self) -> Vec<bar::Choice> {
        let menu = |s: &str, g: Group| op(format!("{} ▸", crate::lang::tr(s)), "", cmd(Tool::Menu(g)));
        vec![rule(), menu("Saltos de página", Group::Breaks)]
    }
    fn tool_menu(&mut self, g: Group) {
        let v = match g {
            Group::Breaks => {
                let on = self.sheet_view().is_some_and(|v| v.overlay.breaks);
                let mut v = vec![op(if on { "Ocultar los saltos de página" } else { "Ver los saltos de página" }, "", cmd(Tool::BreakView))];
                v.extend(self.break_options());
                if self.sheet_view().and_then(|v| v.sheet()).is_some_and(|h| h.print.breaks != (vec![], vec![])) {
                    v.push(op("Quitar todos los saltos de página", "", cmd(Tool::RemoveBreaks)));
                }
                v
            }
        };
        let (x, y) = self.menu_pos;
        self.open_menu(x, y, v);
    }
    pub(super) fn data_tool(&mut self, t: Tool) {
        if !self.confirm_cell(0, 0) {
            return;
        }
        let Some((i, ..)) = self.active() else { return };
        match t {
            Tool::Menu(g) => self.tool_menu(g),
            Tool::BreakView => {
                if let Some(v) = self.sheet_view() {
                    v.show_breaks(!v.overlay.breaks);
                }
            }
            Tool::RemoveBreaks => {
                self.edit(|e, v| e.remove_breaks(&mut v.workbook, i));
            }
        }
    }
    /// A page break line is being dragged.
    pub(super) fn break_drag(&mut self, x: f32, y: f32) -> (bool, Cursor) {
        let rows = self.sheet_view().and_then(|v| {
            v.drag_break(x, y);
            v.overlay.dragged
        });
        (true, if rows.is_some_and(|d| d.0) { Cursor::RowResize } else { Cursor::ColResize })
    }
    pub(super) fn release_break(&mut self, x: f32, y: f32) {
        let moved = (x - self.pressed.0).abs() >= 4. || (y - self.pressed.1).abs() >= 4.;
        let Some((i, ..)) = self.active() else { return };
        let Some((rows, from, to)) = self.sheet_view().and_then(|v| {
            v.drag_break(x, y);
            v.overlay.dragged.take()
        }) else {
            return;
        };
        if moved {
            self.edit(|e, v| e.move_break(&mut v.workbook, i, rows, from, to));
        }
    }
}
