//! The interface follows the language; the document never does.
use super::tests::Bench;
use super::*;
use crate::lang::{set_global, take_drawn, Lang};

/// Restores Spanish for the rest of the thread even if the test fails.
struct InEnglish;
impl InEnglish {
    fn set() -> InEnglish {
        set_global(Lang::En);
        InEnglish
    }
}
impl Drop for InEnglish {
    fn drop(&mut self) {
        set_global(Lang::Es);
    }
}

/// A sheet named like a button and a cell holding a button's word stay as they are,
/// while the real button next to them is in English.
#[test]
fn document_is_not_translated() {
    let _en = InEnglish::set();
    let mut b = Bench::new();
    b.open("a.csv", "Cancelar;Abrir\n1;2\n".as_bytes());
    if let View::Sheet(v) = &mut b.app.tabs[0].view {
        std::sync::Arc::make_mut(&mut v.workbook.sheets[0]).name = "Guardar".into();
    }
    take_drawn();
    b.paint();
    let d = take_drawn();
    let any = |s: &str| d.iter().any(|x| x == s);
    assert!(any("Save"), "the Save button is in English: {d:?}");
    assert!(any("Edit"), "{d:?}");
    assert!(any("Guardar"), "the sheet tab keeps its name: {d:?}");
    assert!(any("Cancelar"), "the formula bar shows the cell as written: {d:?}");
    assert!(!any("Cancel"), "{d:?}");
}

#[test]
fn menus_and_bar_in_english() {
    let _en = InEnglish::set();
    let mut b = Bench::new();
    b.open("a.csv", "1;2\n3;4\n".as_bytes());
    b.action(Action::Menus(menus::Go::Top(0)));
    let d = take_drawn();
    for s in ["File", "Save As…", "Print…", "Export as PDF…", "Close", "Ctrl+Shift+S"] {
        assert!(d.iter().any(|x| x == s), "{s} not drawn: {d:?}");
    }
    assert!(!d.iter().any(|x| x == "Guardar como…"), "{d:?}");
}

#[test]
fn spanish_stays_the_same() {
    let mut b = Bench::new();
    b.open("a.csv", "1;2\n".as_bytes());
    b.action(Action::Menus(menus::Go::Top(0)));
    let d = take_drawn();
    assert!(d.iter().any(|x| x == "Guardar como…"), "{d:?}");
    assert!(d.iter().any(|x| x == "Ctrl+Mayús+S"), "{d:?}");
}

/// The tooltip of a formula and the Function Wizard explain each function in the interface
/// language, whatever the locale the names follow.
#[test]
fn function_help_in_the_interface_language() {
    let _back = InEnglish::set();
    for (l, help, argument) in [
        (Lang::En, "Rounds to the specified number", "num_digits"),
        (Lang::Fr, "Arrondit au nombre", "nb_décimales"),
        (Lang::De, "Rundet auf die angegebene", "Dezimalstellen"),
        (Lang::It, "Arrotonda al numero", "num_decimali"),
        (Lang::Pt, "Arredonda para o número", "núm_casas_decimais"),
        (Lang::PtBr, "Arredonda para o número", "núm_casas_decimais"),
        (Lang::Ca, "Arrodoneix als decimals", "núm_decimals"),
        (Lang::Es, "Redondea a los decimales", "núm_decimales"),
    ] {
        set_global(l);
        let mut b = Bench::new();
        b.action(Action::New);
        for c in "=ROUND(".chars() {
            b.app.key(Key::Char(c.to_ascii_lowercase()), Mods::default(), Some(&c.to_string()));
        }
        take_drawn();
        b.paint();
        let d = take_drawn();
        assert!(d.iter().any(|x| x.starts_with(help)), "{l:?} tooltip: {d:?}");
        for c in "1;2)".chars() {
            b.app.key(Key::Char(c.to_ascii_lowercase()), Mods::default(), Some(&c.to_string()));
        }
        b.app.open_function_wizard();
        b.paint();
        let d = take_drawn();
        assert!(d.iter().any(|x| x.starts_with(help)) && d.iter().any(|x| x == argument), "{l:?} wizard: {d:?}");
    }
}
