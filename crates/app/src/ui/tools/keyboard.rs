//! The menus without the mouse, as in LibreOffice: F10 opens the first menu of the top bar,
//! Alt and a letter opens the one with that letter (Alt+A Archivo, Alt+H Herramientas,
//! Alt+V Ver, Alt+D Datos, Alt+U Ayuda), Left and Right go to the neighbouring menu, and a
//! letter inside a menu goes to the next entry that starts with it (straight to it when only
//! one does).
use super::*;
use crate::interfaz::barra::Lista;

/// The menus of the top bar, and the letter that opens each with Alt (in Spanish and English).
fn de_barra(a: Accion) -> Option<[char; 2]> {
    Some(match a {
        Accion::MenuArchivo => ['a', 'f'],
        Accion::Orto(ortografia::Oo::Herramientas) => ['h', 't'],
        Accion::Maq(maqueta::Am::MenuVer) => ['v', 'v'],
        Accion::Dialogo(dialogo::Act::MenuDatos) => ['d', 'd'],
        Accion::Ayuda(ayuda::Ay::Menu) => ['u', 'h'],
        _ => return None,
    })
}
/// What a menu entry starts with, without the check mark and the spaces before it.
fn inicial(s: &str) -> Option<char> {
    crate::idioma::tr(s).trim_start_matches(['✓', ' ']).chars().next().map(|c| c.to_lowercase().next().unwrap_or(c))
}

impl App {
    /// The menus of the top bar as painted last, from left to right.
    fn menus_barra(&self) -> Vec<(Caja, Accion)> {
        let mut v: Vec<(Caja, Accion)> = self.zonas.iter().filter(|z| de_barra(z.1).is_some() && z.0[1] < ALTO_PEST + ALTO_BARRA).copied().collect();
        v.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
        v.dedup_by(|a, b| a.1 == b.1);
        v
    }
    /// Opens a menu of the top bar with its first entry chosen.
    fn abrir_de_barra(&mut self, a: Accion) -> Option<Orden2> {
        self.menu = None;
        let r = self.hacer(a);
        if let Some(m) = &mut self.menu {
            if let Lista::Opciones(v) = &m.que {
                m.cual = v.iter().position(|o| o.orden.is_some());
            }
        }
        r
    }
    /// Keys for the menus; `None` when they are not for them.
    pub(in crate::interfaz) fn tecla_barra(&mut self, k: Tecla, m: Mods) -> Option<Option<Orden2>> {
        let Some(menu) = &self.menu else {
            // Only where nothing else is asking for keys.
            let ocupada = self.dialogo.is_some() || self.pregunta.is_some() || self.imp.dialogo.is_some() || self.comun.dialogo.is_some() || self.folio.dialogo.is_some();
            if ocupada || self.herr.especiales.is_some() || self.ecuacion.is_some() || self.zona_papel.is_some() || self.datos.abierto() || self.pase.is_some() {
                return None;
            }
            let a = match k {
                Tecla::F10 if !m.ctrl && !m.alt => self.menus_barra().first()?.1,
                Tecla::Letra(c) if m.alt && !m.ctrl => {
                    let ingles = crate::idioma::ingles() as usize;
                    self.menus_barra().into_iter().find(|z| de_barra(z.1).is_some_and(|l| l[ingles] == c.to_lowercase().next().unwrap_or(c)))?.1
                }
                _ => return None,
            };
            return Some(self.abrir_de_barra(a));
        };
        let Lista::Opciones(v) = &menu.que else { return None };
        match k {
            Tecla::Izq | Tecla::Der | Tecla::F10 => {
                let barra = self.menus_barra();
                // The menu open is one of the bar's if it hangs from one of its buttons.
                let i = barra.iter().position(|z| (z.0[0] - menu.x).abs() < 1. && (z.0[1] + z.0[3] + 1. - menu.y).abs() < 1.);
                if k == Tecla::F10 {
                    self.menu = None;
                    return Some(None);
                }
                let i = i?;
                let n = barra.len();
                let j = if k == Tecla::Der { (i + 1) % n } else { (i + n - 1) % n };
                Some(self.abrir_de_barra(barra[j].1))
            }
            Tecla::Letra(c) if !m.ctrl && !m.alt => {
                let c = c.to_lowercase().next().unwrap_or(c);
                let n = v.len();
                let desde = menu.cual.map_or(0, |i| i + 1);
                let todas: Vec<usize> = (0..n).map(|d| (desde + d) % n).filter(|i| v[*i].orden.is_some() && inicial(&v[*i].texto) == Some(c)).collect();
                match todas[..] {
                    [] => {}
                    // Lists of styles and fonts only move: a letter must not apply one.
                    [i] if !barra::de_documento(v[i].orden) => {
                        let a = v[i].orden;
                        self.menu = None;
                        return Some(a.and_then(|a| self.hacer(a)));
                    }
                    [i, ..] => {
                        if let Some(m) = &mut self.menu {
                            m.cual = Some(i);
                        }
                    }
                }
                Some(None)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::super::super::pruebas::Banco;
    use super::*;

    fn elegida(b: &Banco) -> Option<String> {
        let m = b.app.menu.as_ref()?;
        let Lista::Opciones(v) = &m.que else { return None };
        Some(v[m.cual?].texto.clone())
    }

    #[test]
    fn menus_con_el_teclado() {
        let mut b = Banco::nuevo();
        b.accion(Accion::NuevoWord);
        let alt = Mods { alt: true, ..Default::default() };
        // F10: the first menu, its first entry.
        b.app.tecla(Tecla::F10, Mods::default(), None);
        b.pintar();
        assert_eq!(elegida(&b).as_deref(), Some("Nuevo libro"));
        // Right: Herramientas, then Ver, and round to Archivo from the end.
        b.app.tecla(Tecla::Der, Mods::default(), None);
        b.pintar();
        assert!(elegida(&b).is_some_and(|s| s.contains("Ortografía")), "{:?}", elegida(&b));
        b.app.tecla(Tecla::Izq, Mods::default(), None);
        b.pintar();
        assert_eq!(elegida(&b).as_deref(), Some("Nuevo libro"));
        b.app.tecla(Tecla::Izq, Mods::default(), None);
        b.pintar();
        assert!(b.app.menu.is_some(), "the last menu of the bar");
        b.app.tecla(Tecla::Esc, Mods::default(), None);
        assert!(b.app.menu.is_none());
        // Alt+A, and a letter: «Nuevo …» has several, so it moves; «Propiedades…» is alone.
        b.app.tecla(Tecla::Letra('a'), alt, Some("a"));
        b.pintar();
        assert_eq!(elegida(&b).as_deref(), Some("Nuevo libro"));
        b.app.tecla(Tecla::Letra('n'), Mods::default(), Some("n"));
        assert_eq!(elegida(&b).as_deref(), Some("Nuevo desde plantilla…"));
        b.app.tecla(Tecla::Letra('g'), Mods::default(), Some("g"));
        b.app.tecla(Tecla::Letra('g'), Mods::default(), Some("g"));
        assert_eq!(elegida(&b).as_deref(), Some("Guardar como…"));
        b.app.tecla(Tecla::Esc, Mods::default(), None);
        // Alt+H: Herramientas; «Preferencias…» is the only one with P, so it opens.
        b.app.tecla(Tecla::Letra('h'), alt, Some("h"));
        b.pintar();
        assert!(elegida(&b).is_some_and(|s| s.contains("Ortografía")));
        b.app.tecla(Tecla::Letra('p'), Mods::default(), Some("p"));
        assert!(b.app.menu.is_none() && b.app.comun.dialogo.is_some(), "Preferencias… opened");
        // With a dialog open, Alt+A is not for the menus.
        b.pintar();
        assert_eq!(b.app.tecla_barra(Tecla::Letra('a'), alt), None);
    }
}
