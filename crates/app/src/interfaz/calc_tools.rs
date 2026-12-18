//! RustyCalc everyday tools that hook into the shared interface: the fx button of the
//! formula bar, the Function Wizard shortcut (Ctrl+F2) and AutoInput.
use super::dialogo::{Abre, Act};
use super::*;
use ::hoja::autoinput::{self, ColumnIndex};

/// Preference key of AutoInput ("0" turns it off).
const AUTOINPUT_KEY: &str = "entrada_automatica";

fn autoinput_preference() -> bool {
    crate::ajustes::actuales().valor(AUTOINPUT_KEY) != Some("0")
}

/// Menu commands of these tools.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum CalcAct {
    ToggleAutoInput,
}

/// State of these tools that lives with the window.
#[derive(Default)]
pub(super) struct CalcState {
    /// AutoInput on; read from the preferences the first time.
    autoinput: Option<bool>,
    /// Index of the column being typed: tab, sheet, column, row and editor version it is for.
    index: Option<((u64, usize, u32, u32, u64), ColumnIndex)>,
}

/// Where the text of the formula bar starts: after the Name Box and the fx button.
pub(super) const FORMULA_X: f32 = 160.;

impl App {
    /// The fx button left of the formula bar. Returns where the text field starts.
    pub(super) fn paint_fx_button(&mut self, o: &mut Vec<Orden>, y: f32, t: &Tema) -> f32 {
        let c = [130., y + 2., 26., ALTO_FORMULA - 4.];
        let over = dentro(c, self.raton.0, self.raton.1);
        if over {
            o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.encima });
            self.ayuda = Some(("Asistente de funciones (Ctrl+F2)", c[0], c[1] + c[3]));
        }
        let face = self.fuentes.buscar("Carlito", false, true);
        let forma = self.fuentes.formar(&face, "fx");
        let w = forma.ancho * TAM;
        o.push(Orden::Texto { x: c[0] + (c[2] - w) / 2., y: y + ALTO_FORMULA / 2. + face.altura_x * TAM * 0.55, tam: TAM, color: t.texto, forma, giro: 0. });
        self.zonas.push((c, Accion::Dialogo(Act::Abrir(Abre::FunctionWizard))));
        FORMULA_X
    }
    pub(super) fn calc_act(&mut self, a: CalcAct) {
        match a {
            CalcAct::ToggleAutoInput => self.toggle_autoinput(),
        }
    }
    /// Entries of the Tools menu for sheets.
    pub(super) fn calc_tools_entries(&self, marca: &dyn Fn(bool, &str) -> String) -> Vec<barra::Opcion> {
        if !matches!(self.vista(), Some(Vista::Hoja(_))) {
            return vec![];
        }
        let on = self.calc.autoinput.unwrap_or_else(autoinput_preference);
        vec![raya(), barra::op(marca(on, "Entrada automática"), "", Accion::Dialogo(Act::Calc(CalcAct::ToggleAutoInput)))]
    }
    pub(super) fn autoinput_on(&mut self) -> bool {
        *self.calc.autoinput.get_or_insert_with(autoinput_preference)
    }
    /// Tools > AutoInput: switches it and keeps the choice in the preferences.
    pub(super) fn toggle_autoinput(&mut self) {
        let on = !self.autoinput_on();
        self.calc.autoinput = Some(on);
        self.calc.index = None;
        if let Err(e) = crate::ajustes::cambiar(|a| a.poner(AUTOINPUT_KEY, if on { "1" } else { "0" })) {
            self.anotar(e);
        }
    }
    /// After a character typed in a cell: proposes the rest of a text of the same column,
    /// selected, so that typing on replaces it and Enter accepts it.
    pub(super) fn autoinput_after_key(&mut self, k: Tecla, texto: Option<&str>) {
        if !matches!(k, Tecla::Letra(_)) || texto.is_none_or(|t| t.is_empty() || t.chars().any(char::is_control)) || !self.autoinput_on() {
            return;
        }
        let Some(p) = self.pestanas.get(self.actual) else { return };
        let (Vista::Hoja(v), Some(c), Some(e)) = (&p.vista, &p.celda, &p.editor) else { return };
        let t = &c.campo.texto;
        let at_end = c.campo.cur == t.len() && c.campo.ancla == t.len();
        if !at_end || t.trim().is_empty() || t.starts_with(['=', '+', '-', '\'']) || t.contains('\n') {
            return;
        }
        let key = (p.id, c.hoja, c.pos.1, c.pos.0, e.version());
        if self.calc.index.as_ref().is_none_or(|x| x.0 != key) {
            let x = ColumnIndex::build(&v.libro, c.hoja, c.pos.1, c.pos.0);
            self.calc.index = Some((key, x));
        }
        let Some(full) = self.calc.index.as_ref().and_then(|x| x.1.complete(t)).and_then(|m| autoinput::extend(t, m)) else { return };
        let Some(c) = self.pestanas.get_mut(self.actual).and_then(|p| p.celda.as_mut()) else { return };
        let typed = c.campo.texto.len();
        c.campo.texto = full;
        c.campo.ancla = typed;
        c.campo.cur = c.campo.texto.len();
    }
    /// Spreadsheet shortcuts that also work while a cell is being typed. Returns whether
    /// the key was one of them.
    pub(super) fn calc_keys(&mut self, k: Tecla, m: Mods) -> bool {
        if self.dialogo.is_some() || !matches!(self.vista(), Some(Vista::Hoja(_))) {
            return false;
        }
        match k {
            Tecla::F2 if m.ctrl && !m.alt => self.open_function_wizard(),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::pruebas::Banco;
    use super::*;

    fn type_text(b: &mut Banco, s: &str) {
        for c in s.chars() {
            let t = c.to_string();
            b.app.tecla(Tecla::Letra(c.to_lowercase().next().unwrap_or(c)), Mods::default(), Some(&t));
        }
        b.pintar();
    }
    fn ctrl_f2(b: &mut Banco) {
        b.app.tecla(Tecla::F2, Mods { ctrl: true, ..Default::default() }, None);
        b.pintar();
    }
    fn book(b: &Banco) -> (&::hoja::Libro, usize) {
        let Some(Vista::Hoja(v)) = b.app.vista() else { panic!("not a sheet") };
        (&v.libro, v.idx)
    }
    fn shown(b: &Banco, f: u32, c: u32) -> String {
        let (l, i) = book(b);
        l.visible(&l.hojas[i], f, c)
    }
    fn go(b: &mut Banco, f: u32, c: u32) {
        let Some(Vista::Hoja(v)) = b.app.pestanas.get_mut(b.app.actual).map(|p| &mut p.vista) else { panic!() };
        v.ir_a_celda(f, c);
        v.elegir(::hoja::Rango::una(f, c));
    }

    #[test]
    fn function_wizard_inserts_and_reopens() {
        ::ooxml::regional::con(::ooxml::regional::Regional::EsEs, || {
            let mut b = Banco::nuevo();
            b.accion(Accion::Nuevo);
            for (i, x) in ["1", "2", "3"].iter().enumerate() {
                go(&mut b, i as u32, 0);
                type_text(&mut b, x);
                b.tecla(Tecla::Intro, false);
            }
            go(&mut b, 4, 0);
            ctrl_f2(&mut b);
            assert!(b.app.dialogo.is_some());
            type_text(&mut b, "suma");
            // Enter first goes to the arguments.
            b.tecla(Tecla::Intro, false);
            assert!(b.app.dialogo.is_some());
            type_text(&mut b, "a1:a3");
            b.pintar();
            b.tecla(Tecla::Intro, false);
            assert!(b.app.dialogo.is_none());
            let (l, i) = book(&b);
            assert_eq!(l.hojas[i].formula(4, 0).as_deref(), Some("SUM(A1:A3)"));
            assert_eq!(shown(&b, 4, 0), "6");
            // Opening it again on that cell shows its function and arguments.
            ctrl_f2(&mut b);
            assert_eq!(b.app.dialogo.as_ref().map(|d| d.texto(10).to_string()).as_deref(), Some("A1:A3"));
            b.tecla(Tecla::Esc, false);
            // While typing a formula it inserts at the cursor; the last function used comes first.
            go(&mut b, 5, 0);
            type_text(&mut b, "=1+");
            ctrl_f2(&mut b);
            b.tecla(Tecla::Intro, false);
            type_text(&mut b, "a2");
            b.tecla(Tecla::Intro, false);
            assert!(b.app.dialogo.is_none() && b.app.editando());
            b.tecla(Tecla::Intro, false);
            assert_eq!(shown(&b, 5, 0), "3");
        });
    }

    #[test]
    fn fx_button_opens_the_wizard() {
        let mut b = Banco::nuevo();
        b.accion(Accion::Nuevo);
        b.accion(Accion::Dialogo(Act::Abrir(Abre::FunctionWizard)));
        assert!(b.app.dialogo.is_some());
    }

    #[test]
    fn autoinput_completes_from_the_column() {
        let mut b = Banco::nuevo();
        b.accion(Accion::Nuevo);
        b.app.calc.autoinput = Some(true);
        for (i, x) in ["Manzana", "Pera", "Mango"].iter().enumerate() {
            go(&mut b, i as u32, 0);
            type_text(&mut b, x);
            b.tecla(Tecla::Intro, false);
        }
        go(&mut b, 3, 0);
        type_text(&mut b, "p");
        let edit = |b: &Banco| b.app.pestanas[b.app.actual].celda.as_ref().map(|c| (c.campo.texto.clone(), c.campo.elegido().to_string()));
        assert_eq!(edit(&b), Some(("pera".into(), "era".into())));
        // Typing on replaces the proposal; a letter that does not match takes it away.
        type_text(&mut b, "x");
        assert_eq!(edit(&b), Some(("px".into(), String::new())));
        b.tecla(Tecla::Borrar, false);
        b.tecla(Tecla::Borrar, false);
        type_text(&mut b, "man");
        assert_eq!(edit(&b), Some(("mango".into(), "go".into())));
        // Backspace removes the proposal and does not bring it back.
        b.tecla(Tecla::Borrar, false);
        assert_eq!(edit(&b), Some(("man".into(), String::new())));
        type_text(&mut b, "z");
        assert_eq!(edit(&b), Some(("manzana".into(), "ana".into())));
        b.tecla(Tecla::Intro, false);
        assert_eq!(shown(&b, 3, 0), "manzana");
        // Formulas and numbers are never completed; switched off, nothing is proposed.
        go(&mut b, 4, 0);
        type_text(&mut b, "=p");
        assert_eq!(edit(&b), Some(("=p".into(), String::new())));
        b.tecla(Tecla::Esc, false);
        b.app.calc_act(CalcAct::ToggleAutoInput);
        type_text(&mut b, "p");
        assert_eq!(edit(&b), Some(("p".into(), String::new())));
    }
}
