//! Orders that are in no menu, only in a key, a tab or a box: `palette` finds them by their name,
//! says their keys and does the same.
use super::*;
use crate::ui::dialog::{names, Act};
use crate::ui::menus::{Go, Kind};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Loose {
    /// The first place of the text, or the last one.
    Edge(bool),
    /// A line that goes down from where the cursor is.
    VerticalLine,
    Today,
    /// What there is to choose in the cell.
    CellList,
}
pub(super) type Row = (&'static str, &'static str, Action);

const fn own(l: Loose) -> Action {
    Action::Shared(Cmd::Loose(l))
}
const WRITER: &[Row] = &[
    ("Ir al principio del documento", "Ctrl+Inicio", own(Loose::Edge(false))),
    ("Ir al final del documento", "Ctrl+Fin", own(Loose::Edge(true))),
    ("Línea vertical", "", own(Loose::VerticalLine)),
];
const CALC: &[Row] = &[
    ("Elegir todas las hojas", "", crate::ui::calc_cells::order(crate::ui::calc_cells::CellsOp::Group(true))),
    ("Fecha de hoy", "Ctrl+;", own(Loose::Today)),
    ("Desplegar la lista de la celda", "Alt+Abajo", own(Loose::CellList)),
    ("Cuadro de nombre", "F5", Action::Dialog(Act::Name(names::Cmd::Rect))),
];

impl App {
    /// Those of the document in view: name, keys and order.
    pub(super) fn loose_orders(&self) -> Vec<Row> {
        let mut v = match (self.menus_kind(), self.view()) {
            (Kind::Calc, _) => CALC.to_vec(),
            (_, Some(View::Word(w))) if w.is_editing() => WRITER.to_vec(),
            _ => vec![],
        };
        // The list of windows is at the end of their menu.
        let mut tops = 0..self.menus_count();
        if let Some(i) = tops.find(|i| self.menus_title(*i) == crate::lang::tr("Ventana")) {
            v.push(("Cambiar de ventana", "", Action::Menus(Go::Top(i))));
        }
        v
    }
    pub(super) fn loose_cmd(&mut self, l: Loose) {
        match l {
            Loose::Edge(end) => {
                self.key(if end { Key::End } else { Key::Home }, Mods { ctrl: true, ..Mods::default() }, None);
            }
            Loose::VerticalLine => self.put_vertical_line(),
            Loose::Today => self.write_today(),
            Loose::CellList => self.open_cell_list(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    /// Looks for it as people write it, and does it.
    fn asked(b: &mut Bench, name: &str) {
        b.app.key(Key::Esc, Mods { shift: true, ..Mods::default() }, None);
        b.paint();
        type_in(b, name);
        b.key(Key::Enter, false);
        b.paint();
        assert!(b.app.dialog.is_none(), "{name}");
    }
    fn type_in(b: &mut Bench, s: &str) {
        for c in s.chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
    }
    #[test]
    fn those_of_a_text() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.paint();
        type_in(&mut b, "dos");
        asked(&mut b, "ir al principio");
        type_in(&mut b, "uno ");
        asked(&mut b, "final del documento");
        type_in(&mut b, " tres");
        let text = |b: &Bench| {
            let Some(View::Word(v)) = b.app.view() else { panic!() };
            v.pages.iter().map(|p| p.text()).collect::<String>()
        };
        assert_eq!(text(&b).trim(), "uno dos tres");
        asked(&mut b, "línea vertical");
        let id = b.app.chosen_drawing().expect("the line is chosen");
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let i = v.with_editor(|e| e.object_info(id)).flatten().unwrap();
        assert!(i.width < 1. && i.height > 100., "{} {}", i.width, i.height);
        asked(&mut b, "cambiar ventanas");
        assert!(b.app.menu.is_some());
    }
    #[test]
    fn those_of_a_sheet() {
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.app.make(Action::NewSheet);
        b.paint();
        type_in(&mut b, "pera");
        b.key(Key::Enter, false);
        asked(&mut b, "lista de selección");
        assert!(b.app.menu.take().is_some());
        asked(&mut b, "insertar fecha actual");
        let v = b.app.sheet_view().unwrap();
        assert!(v.sheet().unwrap().cell(1, 0).is_some());
        asked(&mut b, "agrupar hojas");
        assert_eq!(b.app.sheet_view().unwrap().chosen_sheets().len(), 2);
        asked(&mut b, "seleccionar rango");
        assert_eq!(b.app.focus, Some(FieldId::Rect));
    }
}
