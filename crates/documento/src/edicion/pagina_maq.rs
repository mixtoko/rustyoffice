//! Page layout of a section: text in columns, and the colour of the pages.
use super::*;

const ORDEN_SECTPR: &[&str] = &[
    "headerReference", "footerReference", "footnotePr", "endnotePr", "type", "pgSz", "pgMar", "paperSrc", "pgBorders", "lnNumType", "pgNumType", "cols", "formProt", "vAlign", "noEndnote", "titlePg",
    "textDirection", "bidi", "rtlGutter", "docGrid", "printerSettings", "sectPrChange",
];

/// What goes before `displayBackgroundShape` in the settings.
const ANTES_FONDO: &[&str] = &["writeProtection", "view", "zoom", "removePersonalInformation", "removeDateAndTime", "doNotDisplayPageBoundaries"];

impl Editor {
    fn parte_ajustes(&mut self) -> R<usize> {
        let vacia = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:settings xmlns:w=\"{W}\"/>");
        let p = match self.parte_de("settings") {
            Some(p) => p,
            None => self.leer_parte("settings", "settings", &vacia)?.0,
        };
        self.cargar_parte(&p).ok_or_else(|| "no se pueden leer los ajustes".into())
    }
    /// Text of the cursor's section in `n` columns (1 to 4), with a gap of 1.25 cm.
    pub fn columnas_seccion(&mut self, sel: Seleccion, n: u8) -> R<Seleccion> {
        let n = n.clamp(1, 4);
        self.en_seccion(sel, |e, s| {
            s.quitar("cols");
            let c = e.e("cols", &[("space", "708"), ("num", &n.to_string())]);
            insertar(s, c, ORDEN_SECTPR);
            Ok(())
        })
    }
    /// Colour of all the pages; `None` leaves them white.
    pub fn color_pagina(&mut self, sel: Seleccion, color: Option<u32>) -> R<Seleccion> {
        // Other programs only show it with this setting.
        let ajustes = if color.is_some() { self.parte_ajustes().ok() } else { None };
        self.paso(sel, false, |e| {
            if let Some(i) = ajustes {
                let r = &e.otras[i].arbol.raiz;
                if r.hijo("displayBackgroundShape").is_none() && r.prefijo() == e.pre {
                    let id = r.id;
                    let k = r.hijos.iter().rposition(|h| matches!(h, Hijo::E(x) if ANTES_FONDO.contains(&x.local()))).map_or(0, |k| k + 1);
                    let x = e.e("displayBackgroundShape", &[]);
                    e.sust(id, k, 0, vec![Hijo::E(x)]);
                }
            }
            let r = &e.arbol.raiz;
            let id = r.id;
            let i = r.hijos.iter().position(|h| matches!(h, Hijo::E(x) if x.es("background")));
            let nuevo: Vec<Hijo> = color.map(|c| Hijo::E(e.e("background", &[("color", &format!("{c:06X}"))]))).into_iter().collect();
            match i {
                Some(i) => e.sust(id, i, 1, nuevo),
                None => {
                    if nuevo.is_empty() {
                        return Ok(sel);
                    }
                    e.sust(id, 0, 0, nuevo)
                }
            }
            Ok(sel)
        })
    }
}
