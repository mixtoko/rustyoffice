//! RustyCalc everyday tools that hook into the shared interface: the fx button of the
//! formula bar and the Function Wizard shortcut (Ctrl+F2).
use super::dialogo::{Abre, Act};
use super::*;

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
}
