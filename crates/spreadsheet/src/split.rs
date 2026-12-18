//! Split window: the sheet view divided into two or four panes that scroll on their own, at a
//! position in pixels (frozen panes, in `fijas`, divide at a row and a column instead).
//! XLSX keeps it as `<pane state="split">` with the position in twips; ODS as
//! `HorizontalSplitMode`/`VerticalSplitMode` 1 with the position in pixels.
use crate::edicion::{Editor, R};
use crate::{Hoja, Libro, Rango};
use ooxml::arbol::{Arbol, Hijo};
use ooxml::xml::Nodo;
use std::sync::Arc;

/// Twips per pixel at 96 dpi.
pub const TWIPS: f32 = 15.;
/// Largest split position kept, in pixels.
const MAX: f32 = 20_000.;

/// Height of the top panes and width of the left ones, in sheet pixels, of a `<pane>` in
/// split state; `None` for anything else.
pub fn read_pane(pane: &Nodo) -> Option<(f32, f32)> {
    if pane.atr("state").is_some_and(|s| s != "split") {
        return None;
    }
    let k = |a: &str| (pane.num::<f32>(a).unwrap_or(0.) / TWIPS).clamp(0., MAX).round();
    let d = (k("ySplit"), k("xSplit"));
    (d != (0., 0.)).then_some(d)
}

/// Writes the split of `h` into its `sheetView`, after the frozen panes have been written
/// (or removed). Nothing when there is no split or the panes are frozen.
pub(crate) fn write_pane(a: &mut Arbol, pre: &str, h: &Hoja) {
    let (rows, cols) = h.division;
    if h.fijas != (0, 0) || (rows, cols) == (0., 0.) {
        return;
    }
    if a.raiz.hijo("sheetViews").is_none() {
        let e = a.de_texto(&format!("<{pre}sheetViews><{pre}sheetView workbookViewId=\"0\"/></{pre}sheetViews>"));
        ooxml::arbol::insertar(&mut a.raiz, e, crate::volcar::ORDEN);
    }
    let mut pane = a.nuevo(&format!("{pre}pane"));
    if cols > 0. {
        pane.poner_atr("xSplit", &((cols * TWIPS).round() as u32).to_string());
    }
    if rows > 0. {
        pane.poner_atr("ySplit", &((rows * TWIPS).round() as u32).to_string());
    }
    let (f, c) = (h.alto.indice(rows as f64, crate::MAX_FILAS), h.ancho.indice(cols as f64, crate::MAX_COLS));
    pane.poner_atr("topLeftCell", &format!("{}{}", crate::letras(c), f + 1));
    let zone = match (rows > 0., cols > 0.) {
        (true, true) => "bottomRight",
        (true, false) => "bottomLeft",
        _ => "topRight",
    };
    pane.poner_atr("activePane", zone);
    pane.poner_atr("state", "split");
    let mut sel = a.nuevo(&format!("{pre}selection"));
    sel.poner_atr("pane", zone);
    let Some(v) = a.raiz.hijo_mut("sheetViews").and_then(|v| v.hijo_mut("sheetView")) else { return };
    v.quitar("pane");
    v.quitar("selection");
    v.hijos.insert(0, Hijo::E(sel));
    v.hijos.insert(0, Hijo::E(pane));
}

impl Editor {
    /// Splits the view of sheet `i` at that height and width in sheet pixels (0 on an axis:
    /// not split there), or removes the split with `(0, 0)`. Frozen panes go away.
    pub fn split(&mut self, l: &mut Libro, i: usize, division: (f32, f32)) -> R<()> {
        let d = (division.0.clamp(0., MAX).round(), division.1.clamp(0., MAX).round());
        let h = l.hojas.get(i).ok_or("No existe esa hoja")?;
        if h.division == d && (h.fijas == (0, 0) || d == (0., 0.)) {
            return Ok(());
        }
        self.tabla_estilos()?;
        self.entero(l, (i, Rango::una(0, 0)), |s, l| {
            let h = Arc::make_mut(&mut l.hojas[i]);
            h.division = d;
            h.fijas = (0, 0);
            s.k[i].fijas = true;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::edicion::Editor;
    use crate::Libro;
    use ooxml::Paquete;

    fn reopen(b: Vec<u8>) -> Libro {
        Libro::de_paquete(&mut Paquete::de_bytes(b).unwrap(), &mut |_| {}).unwrap()
    }

    #[test]
    fn split_is_saved_and_read_back() {
        let b = crate::nuevo::plantilla("Hoja1").escribir().unwrap();
        let mut l = reopen(b.clone());
        let mut e = Editor::nuevo(b, false).unwrap();
        e.split(&mut l, 0, (120., 200.)).unwrap();
        let g = reopen(e.bytes(&l).unwrap());
        assert_eq!((g.hojas[0].division, g.hojas[0].fijas), ((120., 200.), (0, 0)));
        // Freezing takes the split away, and splitting the frozen panes.
        e.inmovilizar(&mut l, 0, 2, 1).unwrap();
        let g = reopen(e.bytes(&l).unwrap());
        assert_eq!((g.hojas[0].division, g.hojas[0].fijas), ((0., 0.), (2, 1)));
        e.split(&mut l, 0, (60., 0.)).unwrap();
        let g = reopen(e.bytes(&l).unwrap());
        assert_eq!((g.hojas[0].division, g.hojas[0].fijas), ((60., 0.), (0, 0)));
        e.split(&mut l, 0, (0., 0.)).unwrap();
        let g = reopen(e.bytes(&l).unwrap());
        assert_eq!((g.hojas[0].division, g.hojas[0].fijas), ((0., 0.), (0, 0)));
        // Undo brings it back.
        e.deshacer(&mut l, false).unwrap();
        assert_eq!(l.hojas[0].division, (60., 0.));
    }
}
