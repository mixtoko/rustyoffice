//! Page layout options of RustyWriter: columns of the section and colour of the pages.
use super::dialogo::COLORES;
use super::*;

const COLUMNAS: [&str; 3] = ["Una columna", "Dos columnas", "Tres columnas"];

impl App {
    /// Options added to the page menu of a document.
    pub(in crate::interfaz) fn opciones_pagina_maq(&self) -> Vec<barra::Opcion> {
        let Some(Vista::Word(v)) = self.vista() else { return vec![] };
        let n = v.seccion().map_or(1, |s| s.columnas);
        let mut o = vec![raya()];
        o.extend(COLUMNAS.iter().enumerate().map(|(i, t)| op(format!("{}{t}", if n == i + 1 { "✓ " } else { "     " }), "", Accion::Maq(Am::Columnas(i as u8 + 1)))));
        o.extend([raya(), op("     Color de página ▸", "", Accion::Maq(Am::MenuColorPagina))]);
        o
    }
    pub(super) fn orden_pagina_maq(&mut self, a: Am) {
        match a {
            Am::Columnas(n) => self.editar_word(|e, s| e.columnas_seccion(s, n)),
            Am::MenuColorPagina => {
                let actual = match self.vista() {
                    Some(Vista::Word(v)) => v.con_ed(|e| e.doc.fondo).flatten(),
                    _ => None,
                };
                let v = COLORES.iter().enumerate().filter(|c| c.1 .1 != Some(0x000000)).map(|(i, c)| op(format!("{}{}", if c.1 == actual { "✓ " } else { "     " }, c.0), "", Accion::Maq(Am::ColorPagina(i as u8)))).collect();
                self.abrir_menu(self.raton.0, self.raton.1, v);
            }
            Am::ColorPagina(i) => {
                let c = COLORES.get(i as usize).and_then(|c| c.1);
                self.editar_word(|e, s| e.color_pagina(s, c));
            }
            _ => {}
        }
    }
}
