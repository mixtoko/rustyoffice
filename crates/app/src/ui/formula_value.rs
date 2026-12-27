//! F9 while a formula is being typed: the part that is selected is changed for its value.
use super::*;
use ::spreadsheet::{r1c1, wizard};

impl App {
    /// Whether a formula was being typed.
    pub(super) fn value_of_part(&mut self) -> bool {
        let Some(p) = self.tabs.get_mut(self.current) else { return false };
        let (Some(c), View::Sheet(v)) = (p.cell.as_mut().filter(|c| c.field.text.starts_with('=')), &p.view) else { return false };
        let (a, b) = match c.field.range() {
            (a, b) if a == b => (1, c.field.text.len()),
            (a, b) => (a.max(1), b.max(1)),
        };
        let part = &c.field.text[a..b];
        if part.trim().is_empty() {
            return true;
        }
        let read = if r1c1::on() { r1c1::to_a1(&format!("={part}"), c.pos) } else { part.to_string() };
        match wizard::literal(&v.workbook, c.sheet, c.pos, &read) {
            Ok(t) => {
                (c.field.anchor, c.field.cur) = (a, b);
                c.field.insert(&t);
                (c.field.anchor, c.field.cur) = (a, a + t.len());
                c.arrowhead = None;
                self.note_cell_text();
                self.mark();
            }
            Err(e) if e.is_empty() => self.notify("Lo elegido no se puede calcular: elige una parte entera de la fórmula"),
            Err(e) => self.notify(e),
        }
        true
    }
    /// The formula just typed depends on its own cell.
    pub(super) fn tell_circular(&mut self) {
        let Some(id) = self.tabs.get(self.current).map(|p| p.id) else { return };
        let text = "La fórmula depende de su propia celda (referencia circular) y no se puede calcular";
        if self.calc.circular.replace(id) == Some(id) || self.prompt.is_some() {
            return self.notify(text);
        }
        self.prompt = Some(file::Prompt {
            de: Some(id),
            text: text.into(),
            detail: "Cambia la fórmula para que no lea su propia celda, ni otra que dependa de ella. Si es a propósito, marca «Repetir las referencias circulares» en las opciones de cálculo.".into(),
            buttons: vec![("Cerrar", Action::Cancelled), ("Opciones de cálculo…", Action::Dialog(dialog::Act::Calc(calc_tools::CalcAct::Cells(calc_cells::CellsOp::Calculation))))],
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    #[test]
    fn what_is_selected_becomes_its_value() {
        let mut b = Bench::new();
        b.action(Action::New);
        b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(0, 0, "3".into()), (1, 0, "4".into())]));
        b.app.sheet_view().unwrap().go_to_cell(0, 2);
        b.type_text("=A1*A2+1");
        let text = |b: &Bench| b.app.tabs[0].cell.as_ref().unwrap().field.text.clone();
        {
            let f = &mut b.app.tabs[0].cell.as_mut().unwrap().field;
            (f.anchor, f.cur) = (1, 6);
        }
        b.app.key(Key::F9, Mods::default(), None);
        assert_eq!(text(&b), "=12+1");
        // It can be taken back, and with nothing selected it is the whole formula.
        b.app.key(Key::Char('z'), Mods { ctrl: true, ..Default::default() }, None);
        assert_eq!(text(&b), "=A1*A2+1");
        let f = &mut b.app.tabs[0].cell.as_mut().unwrap().field;
        (f.anchor, f.cur) = (8, 8);
        b.app.key(Key::F9, Mods::default(), None);
        assert_eq!(text(&b), "=13");
        b.app.key(Key::Esc, Mods::default(), None);
        assert!(!b.app.is_editing());
    }
    #[test]
    fn a_function_that_does_not_exist_is_an_error_in_its_cell() {
        let mut b = Bench::new();
        b.action(Action::New);
        b.type_text("=SUMAR(A2:A3)");
        b.app.key(Key::Enter, Mods::default(), None);
        assert!(!b.app.is_editing());
        assert!(b.app.tabs[0].note.as_ref().unwrap().contains("SUMAR"));
        let v = b.app.sheet_view().unwrap();
        let h = v.sheet().unwrap();
        assert_eq!((h.formula(0, 0).as_deref(), v.workbook.visible(&h, 0, 0).as_str()), (Some("SUMAR(A2:A3)"), "#¿NOMBRE?"));
        // Written well, it is computed.
        b.app.sheet_view().unwrap().go_to_cell(0, 0);
        b.type_text("=SUMA(A2:A3)");
        b.app.key(Key::Enter, Mods::default(), None);
        let v = b.app.sheet_view().unwrap();
        let h = v.sheet().unwrap();
        assert_eq!(v.workbook.visible(&h, 0, 0), "0");
    }
    #[test]
    fn a_formula_that_reads_itself_is_explained_once() {
        let mut b = Bench::new();
        b.action(Action::New);
        b.type_text("=A1+1");
        b.app.confirm_cell(0, 1);
        assert_eq!(b.app.prompt.as_ref().unwrap().buttons.len(), 2);
        b.app.key(Key::Esc, Mods { ctrl: false, shift: false, alt: false }, None);
        assert!(b.app.prompt.is_none());
        // Through another one.
        b.app.sheet_view().unwrap().go_to_cell(0, 2);
        b.type_text("=C2");
        b.app.confirm_cell(1, 0);
        assert!(b.app.tabs[b.app.current].note.is_none());
        b.type_text("=C1");
        b.app.confirm_cell(1, 0);
        assert!(b.app.prompt.is_none() && b.app.tabs[b.app.current].note.is_some());
    }
}
