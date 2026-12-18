//! The interface follows the language; the document never does.
use super::pruebas::Banco;
use super::*;
use crate::idioma::{fijar, tomar_dibujados, Idioma};

/// Restores Spanish for the rest of the thread even if the test fails.
struct EnIngles;
impl EnIngles {
    fn poner() -> EnIngles {
        fijar(Idioma::En);
        EnIngles
    }
}
impl Drop for EnIngles {
    fn drop(&mut self) {
        fijar(Idioma::Es);
    }
}

/// A sheet named like a button and a cell holding a button's word stay as they are,
/// while the real button next to them is in English.
#[test]
fn el_documento_no_se_traduce() {
    let _en = EnIngles::poner();
    let mut b = Banco::nuevo();
    b.abrir("a.csv", "Cancelar;Abrir\n1;2\n".as_bytes());
    if let Vista::Hoja(v) = &mut b.app.pestanas[0].vista {
        std::sync::Arc::make_mut(&mut v.libro.hojas[0]).nombre = "Guardar".into();
    }
    tomar_dibujados();
    b.pintar();
    let d = tomar_dibujados();
    let hay = |s: &str| d.iter().any(|x| x == s);
    assert!(hay("Save"), "the Save button is in English: {d:?}");
    assert!(hay("Find"), "{d:?}");
    assert!(hay("Guardar"), "the sheet tab keeps its name: {d:?}");
    assert!(hay("Cancelar"), "the formula bar shows the cell as written: {d:?}");
    assert!(!hay("Cancel"), "{d:?}");
}

#[test]
fn menus_y_barra_en_ingles() {
    let _en = EnIngles::poner();
    let mut b = Banco::nuevo();
    b.abrir("a.csv", "1;2\n3;4\n".as_bytes());
    b.accion(Accion::MenuArchivo);
    let d = tomar_dibujados();
    for s in ["File ▾", "Save As…", "Print…", "Export as PDF…", "Close", "Ctrl+Shift+S"] {
        assert!(d.iter().any(|x| x == s), "{s} not drawn: {d:?}");
    }
    assert!(!d.iter().any(|x| x == "Guardar como…"), "{d:?}");
}

#[test]
fn en_espanol_queda_igual() {
    let mut b = Banco::nuevo();
    b.abrir("a.csv", "1;2\n".as_bytes());
    b.accion(Accion::MenuArchivo);
    let d = tomar_dibujados();
    assert!(d.iter().any(|x| x == "Guardar como…"), "{d:?}");
    assert!(d.iter().any(|x| x == "Ctrl+Mayús+S"), "{d:?}");
}
