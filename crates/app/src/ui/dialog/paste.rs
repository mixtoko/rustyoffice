//! Paste Special (Ctrl+Shift+V): what to paste, with which operation and whether to transpose.
use super::*;
use ::spreadsheet::edit::{Axis2, Clipboard};
use ::spreadsheet::paste::{Special, Operation, Paste};

const PASTE_WHAT: [(&str, Paste); 9] = [("Todo", Paste::All), ("Solo valores", Paste::Values), ("Valores y formatos", Paste::ValuesFormats), ("Fórmulas, sin formatos", Paste::Formulas), ("Solo formatos", Paste::Formats), ("Solo comentarios", Paste::Comments), ("Solo validación", Paste::Validation), ("Todo menos los bordes", Paste::AllButBorders), ("Ancho de las columnas", Paste::Widths)];
/// Not a way of pasting: a picture of the cells that changes with them.
pub(in crate::ui) const LINKED_PICTURE: &str = "Imagen vinculada";
const ROOM: [&str; 3] = ["No desplazar", "Hacia abajo", "Hacia la derecha"];
const OPERATIONS: [(&str, Operation); 5] = [("Ninguna", Operation::Nothing), ("Sumar", Operation::Add), ("Restar", Operation::Subtract), ("Multiplicar", Operation::Multiply), ("Dividir", Operation::Divide)];

struct PasteSpecial {
    clipboard: std::sync::Arc<Clipboard>,
    /// Where it was copied from.
    sheet: usize,
    what: usize,
    operation: usize,
    transpose: bool,
    skip: bool,
    link: bool,
    /// Where the cells there were go: see `ROOM`.
    room: usize,
}

impl App {
    /// What was copied in Oficina is pasted choosing how; anything from outside, as plain text.
    pub(in super::super) fn open_paste_special(&mut self, c: Clipboard, sheet: usize) {
        if c.cut {
            return self.warn("Lo cortado solo se pega entero: cópialo para el pegado especial");
        }
        let d = PasteSpecial { clipboard: std::sync::Arc::new(c), sheet, what: 1, operation: 0, transpose: false, skip: false, link: false, room: 0 };
        self.open_dialog(Box::new(d), vec![], 10);
    }
}

impl Content for PasteSpecial {
    fn title(&self) -> String {
        "Pegado especial".into()
    }
    fn width(&self) -> f32 {
        440.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let list = |id, v: &[&str], e| Control::List { id, width: 190., rows: 9, options: v.iter().map(|s| s.to_string()).collect(), selected: e };
        vec![
            vec![Control::Label("Pegar".into()), Control::Label(" ".repeat(34)), Control::Label("Operación".into())],
            vec![list(10, &PASTE_WHAT.iter().map(|x| x.0).chain([LINKED_PICTURE]).collect::<Vec<_>>(), self.what), list(11, &OPERATIONS.map(|x| x.0), self.operation)],
            vec![Control::Checkbox { id: 12, text: "Saltar las celdas vacías".into(), on: self.skip }, Control::Checkbox { id: 13, text: "Trasponer".into(), on: self.transpose }],
            vec![Control::Checkbox { id: 14, text: "Pegar como enlace".into(), on: self.link }, Control::Label("Desplazar celdas".into()), Control::Dropdown { id: 15, width: 150., options: ROOM.iter().map(|s| s.to_string()).collect(), selected: self.room }],
        ]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Choose(10, i) => self.what = i as usize % (PASTE_WHAT.len() + 1),
            Act::Choose(11, i) => self.operation = i as usize % OPERATIONS.len(),
            Act::Toggle(12) => self.skip = !self.skip,
            Act::Toggle(13) => self.transpose = !self.transpose,
            Act::Toggle(14) => self.link = !self.link,
            Act::Choose(15, i) => self.room = i as usize % ROOM.len(),
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        if app.several() {
            return Err("Esto no se puede hacer con varios rangos a la vez".into());
        }
        let Some((sheet, r, _)) = app.active() else { return Ok(()) };
        let Some((_, what)) = PASTE_WHAT.get(self.what).copied() else { return app.paste_camera(self.sheet, self.clipboard.mark) };
        let p = Special { what, operation: OPERATIONS[self.operation].1, transpose: self.transpose, skip_blanks: self.skip, link: self.link, shift: [None, Some(Axis2::Rows), Some(Axis2::Columns)][self.room] };
        let c = self.clipboard.clone();
        app.dialog_apart(c.num_cells().saturating_mul(5), move |e, l| e.paste_special(l, sheet, r, &c, p), |app, done| {
            if let Some(v) = app.sheet_view() {
                v.choose_pasted(done);
            }
        }).map(drop)
    }
}
