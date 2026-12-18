//! RustyCalc everyday tools that hook into the shared interface: the fx button of the
//! formula bar, the Function Wizard shortcut (Ctrl+F2) and AutoInput.
use super::dialogo::{Abre, Act};
use super::*;
use ::hoja::autoinput::{self, ColumnIndex};
use ::hoja::Rango;

/// Preference key of AutoInput ("0" turns it off).
const AUTOINPUT_KEY: &str = "entrada_automatica";

fn autoinput_preference() -> bool {
    crate::ajustes::actuales().valor(AUTOINPUT_KEY) != Some("0")
}

/// Menu commands of these tools.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum CalcAct {
    ToggleAutoInput,
    /// Window > Split, or remove the split.
    Split,
    /// Cell styles: apply the one at that position of the style list, update the active
    /// cell's style from its format, delete it.
    ApplyStyle(u16),
    UpdateStyle,
    DeleteStyle,
}

/// State of these tools that lives with the window.
#[derive(Default)]
pub(super) struct CalcState {
    /// AutoInput on; read from the preferences the first time.
    autoinput: Option<bool>,
    /// Index of the column being typed: tab, sheet, column, row and editor version it is for.
    index: Option<((u64, usize, u32, u32, u64), ColumnIndex)>,
    /// Ctrl was held when the mouse was pressed: the fill handle copies instead of a series.
    pub press_ctrl: bool,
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
            CalcAct::Split => self.split_window(),
            CalcAct::ApplyStyle(_) | CalcAct::UpdateStyle | CalcAct::DeleteStyle => self.cell_style_act(a),
        }
    }
    /// «Split window» or «Remove split», for the menus.
    pub(super) fn split_menu_entry(&self) -> barra::Opcion {
        let split = matches!(self.vista(), Some(Vista::Hoja(v)) if v.is_split());
        barra::op(if split { "Quitar la división" } else { "Dividir ventana" }, "", Accion::Dialogo(Act::Calc(CalcAct::Split)))
    }
    /// Splits the window at the cell cursor, or removes the split.
    fn split_window(&mut self) {
        let Some((sheet, ..)) = self.activa() else { return };
        let Some(v) = self.vista_hoja() else { return };
        let d = if v.is_split() { (0., 0.) } else { v.split_here() };
        v.prepare_split(d);
        self.editar(|e, v| e.split(&mut v.libro, sheet, d));
    }
    /// The fill handle dropped with Ctrl.
    pub(super) fn fill_copy(&mut self, from: Rango, to: Rango) {
        let Some((sheet, ..)) = self.activa() else { return };
        if from != to && self.editar(|e, v| e.fill_copy(&mut v.libro, sheet, from, to)).is_some() {
            if let Some(v) = self.vista_hoja() {
                v.elegir(to);
            }
        }
    }
    /// A split bar dropped at (x, y).
    pub(super) fn release_split(&mut self, rows: bool, x: f32, y: f32) {
        let Some((sheet, ..)) = self.activa() else { return };
        let Some(v) = self.vista_hoja() else { return };
        let d = v.split_drag(rows, x, y);
        v.prepare_split(d);
        self.editar(|e, v| e.split(&mut v.libro, sheet, d));
    }
    /// Entries of the Tools menu for sheets.
    pub(super) fn calc_tools_entries(&self, marca: &dyn Fn(bool, &str) -> String) -> Vec<barra::Opcion> {
        if !matches!(self.vista(), Some(Vista::Hoja(_))) {
            return vec![];
        }
        let on = self.calc.autoinput.unwrap_or_else(autoinput_preference);
        let split = matches!(self.vista(), Some(Vista::Hoja(v)) if v.is_split());
        vec![
            raya(),
            barra::op(marca(on, "Entrada automática"), "", Accion::Dialogo(Act::Calc(CalcAct::ToggleAutoInput))),
            barra::op(marca(split, "Dividir ventana"), "", Accion::Dialogo(Act::Calc(CalcAct::Split))),
        ]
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
    /// Named orders of these tools for `--guion` (`o:split`, `o:function-wizard`, `o:sort`).
    pub(super) fn calc_order(&mut self, s: &str) -> Option<Orden2> {
        match s.trim() {
            "split" => self.calc_act(CalcAct::Split),
            "function-wizard" => self.open_function_wizard(),
            "sort" => self.tocar_dialogo(Act::Abrir(Abre::Ordenar)),
            _ => {}
        }
        None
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

    fn view(b: &mut Banco) -> &mut crate::vista_hoja::VistaHoja {
        let Some(Vista::Hoja(v)) = b.app.pestanas.get_mut(b.app.actual).map(|p| &mut p.vista) else { panic!() };
        v
    }

    #[test]
    fn split_window_drag_and_remove() {
        let mut b = Banco::nuevo();
        b.accion(Accion::Nuevo);
        go(&mut b, 6, 2);
        b.app.calc_act(CalcAct::Split);
        b.pintar();
        let (l, i) = book(&b);
        let d = l.hojas[i].division;
        assert!(d.0 > 0. && d.1 > 0., "{d:?}");
        assert!(view(&mut b).is_split());
        // The bar between top and bottom is found on screen and dragged lower.
        let area = b.app.contenido;
        let x = area[0] + area[2] / 2.;
        // The first row that grabs it is 4 px above its middle.
        let y = (area[1] as i32..(area[1] + area[3]) as i32).map(|y| y as f32).find(|y| view(&mut b).split_at(x, *y) == Some(true)).expect("bar on screen") + 4.;
        b.app.mover(x, y);
        b.app.pulsar(x, y, Mods::default(), 1);
        b.app.mover(x, y + 40.);
        b.app.soltar(x, y + 40.);
        b.pintar();
        let (l, i) = book(&b);
        assert!((l.hojas[i].division.0 - (d.0 + 40.)).abs() <= 1., "{:?}", l.hojas[i].division);
        // The wheel over the top pane scrolls only that pane.
        let before = view(&mut b).seleccion();
        b.app.mover(x, area[1] + 30.);
        b.app.rueda(0., 60., Mods::default());
        assert_eq!(view(&mut b).seleccion(), before);
        // Dropped at the top edge, that bar goes away; the command removes the rest.
        let y = (area[1] as i32..(area[1] + area[3]) as i32).map(|y| y as f32).find(|y| view(&mut b).split_at(x, *y) == Some(true)).unwrap();
        b.app.mover(x, y);
        b.app.pulsar(x, y, Mods::default(), 1);
        b.app.mover(x, area[1] + 2.);
        b.app.soltar(x, area[1] + 2.);
        let (l, i) = book(&b);
        assert_eq!(l.hojas[i].division.0, 0.);
        b.app.calc_act(CalcAct::Split);
        let (l, i) = book(&b);
        assert_eq!(l.hojas[i].division, (0., 0.));
        assert!(!view(&mut b).is_split());
    }

    #[test]
    fn cell_styles_from_the_toolbar_box() {
        let mut b = Banco::nuevo();
        b.accion(Accion::Nuevo);
        go(&mut b, 1, 1);
        b.pintar();
        assert_eq!(b.app.cell_style_label().as_deref(), Some("Predeterminado"));
        let menu = b.app.cell_style_menu();
        let good = menu.iter().position(|o| o.texto.ends_with("Bueno")).expect("Good is offered");
        b.app.calc_act(CalcAct::ApplyStyle(good as u16));
        let named = |b: &mut Banco| {
            let (_, _, (f, c)) = b.app.activa().unwrap();
            let (l, i) = book(b);
            l.estilos.named_style(l.hojas[i].estilo(f, c)).map(|s| s.name.clone())
        };
        assert_eq!(named(&mut b).as_deref(), Some("Good"));
        assert_eq!(b.app.cell_style_label().as_deref(), Some("Bueno"));
        // A new style from the cell, named in the dialog.
        b.accion(Accion::Negrita);
        b.app.open_new_cell_style();
        b.pintar();
        type_text(&mut b, "Mine");
        b.tecla(Tecla::Intro, false);
        assert!(b.app.dialogo.is_none());
        assert_eq!(named(&mut b).as_deref(), Some("Mine"));
        assert!(b.app.cell_style_menu().iter().any(|o| o.texto.contains("Borrar el estilo «Mine»")));
        b.app.calc_act(CalcAct::DeleteStyle);
        assert_eq!(named(&mut b).as_deref(), Some("Normal"));
    }

    #[test]
    fn fill_handle_with_ctrl_counts_a_single_number() {
        let mut b = Banco::nuevo();
        b.accion(Accion::Nuevo);
        go(&mut b, 0, 0);
        type_text(&mut b, "7");
        b.tecla(Tecla::Intro, false);
        go(&mut b, 0, 0);
        b.pintar();
        let area = b.app.contenido;
        let handle = (area[1] as i32..(area[1] + 80.) as i32)
            .flat_map(|y| (0..300).map(move |x| (x as f32, y as f32)))
            .find(|(x, y)| view(&mut b).en_tirador(*x, *y))
            .expect("fill handle on screen");
        let drag = |b: &mut Banco, ctrl: bool, rows: f32| {
            b.app.mover(handle.0, handle.1);
            b.app.pulsar(handle.0, handle.1, Mods { ctrl, ..Default::default() }, 1);
            b.app.mover(handle.0, handle.1 + rows * 20.);
            b.app.soltar(handle.0, handle.1 + rows * 20.);
            b.pintar();
        };
        drag(&mut b, true, 2.);
        assert_eq!((shown(&b, 1, 0), shown(&b, 2, 0)), ("8".into(), "9".into()));
        go(&mut b, 0, 0);
        b.pintar();
        drag(&mut b, false, 2.);
        assert_eq!((shown(&b, 1, 0), shown(&b, 2, 0)), ("7".into(), "7".into()));
    }

    #[test]
    fn sort_dialog_sorts_columns_in_month_order() {
        let mut b = Banco::nuevo();
        b.accion(Accion::Nuevo);
        for (c, t) in ["marzo", "enero", "febrero"].iter().enumerate() {
            go(&mut b, 0, c as u32);
            type_text(&mut b, t);
            b.tecla(Tecla::Intro, false);
        }
        go(&mut b, 0, 0);
        b.app.calc_order("sort");
        assert!(b.app.dialogo.is_some());
        b.app.tocar_dialogo(Act::Elegir(23, 1));
        b.app.tocar_dialogo(Act::Elegir(22, 3));
        b.pintar();
        b.tecla(Tecla::Intro, false);
        assert!(b.app.dialogo.is_none());
        assert_eq!((0..3).map(|c| shown(&b, 0, c)).collect::<Vec<_>>(), ["enero", "febrero", "marzo"]);
    }
}
