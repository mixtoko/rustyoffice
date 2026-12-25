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
        (Lang::Gl, "Arredonda ás cifras", "núm_decimais"),
        (Lang::Eu, "Adierazitako digitu kopurura", "digitu_kopurua"),
        (Lang::Nl, "Rondt af op het opgegeven", "aantal-decimalen"),
        (Lang::Pl, "Zaokrągla do podanej liczby", "liczba_cyfr"),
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

/// Names that are also texts of the interface, in its dialogs: they stay as somebody wrote them.
#[test]
fn names_of_the_document_are_not_translated() {
    use super::dialog::{Act, Open};
    let _en = InEnglish::set();
    let mut b = Bench::new();
    b.action(Action::New);
    let cells = [["Fecha", "Cantidad"], ["uno", "2"], ["dos", "3"]];
    let cells = (0..).zip(cells).flat_map(|(r, l)| (0..).zip(l).map(move |(c, t)| (r, c, t.to_string()))).collect();
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, cells)).unwrap();
    b.app.edit(|e, v| e.rename(&mut v.workbook, 0, "Guardar")).unwrap();
    b.paint();
    for (o, name, translated) in [
        (Action::Dialog(Act::Open(Open::Sort)), "Fecha", "Date"),
        (Action::Dialog(Act::Open(Open::Duplicates)), "Cantidad", "Quantity"),
        (Action::Dialog(Act::Open(Open::Standard(u32::MAX))), "Fecha", "Date"),
        (Action::Dialog(Act::Open(Open::MoveSheet(0))), "Guardar", "Save"),
        (Action::Data(data::DataAction::Subtotals), "Fecha", "Date"),
    ] {
        b.app.make(o);
        b.paint();
        take_drawn();
        b.paint();
        let d = take_drawn();
        // The tab, the button to save and the formula bar are painted behind.
        let behind = |s: &str| if s == "Guardar" || s == "Save" || s == "Fecha" { 1 } else { 0 };
        let times = |s: &str| d.iter().filter(|x| *x == s).count();
        assert!(times(name) > behind(name), "{name} is not in {o:?}: {d:?}");
        assert!(times(translated) <= behind(translated), "{translated} in {o:?}: {d:?}");
        b.app.dialog = None;
        b.app.data.panel = None;
    }
    // Chosen in those dialogs, nothing of the mark goes to the file or to the names of the sheets.
    b.app.make(Action::Dialog(Act::Open(Open::Sort)));
    b.app.dialog_action(Act::Accept);
    b.app.make(Action::Dialog(Act::Open(Open::MoveSheet(0))));
    b.app.dialog_action(Act::Accept);
    b.app.make(Action::Dialog(Act::Open(Open::Standard(u32::MAX))));
    b.app.dialog.as_mut().unwrap().set(60, "2");
    b.app.dialog_action(Act::Accept);
    b.app.make(Action::Data(data::DataAction::Subtotals));
    b.app.make(Action::Data(data::DataAction::Accept));
    assert!(b.app.dialog.is_none() && b.app.data.panel.is_none());
    let file = b.app.tabs[0].bytes().unwrap();
    let View::Sheet(v) = &b.app.tabs[0].view else { panic!() };
    assert!(v.workbook.sheets.len() == 2 && v.workbook.sheets.iter().all(|h| h.name.starts_with("Guardar")));
    let mut p = ooxml::Package::from_bytes(file).unwrap();
    let parts: Vec<String> = p.names().map(String::from).collect();
    for n in parts {
        let text = String::from_utf8_lossy(&p.part(&n).unwrap()).into_owned();
        assert!(!text.contains('\u{2060}'), "{n}");
    }
    // One that is no text of the interface has no mark, nor has it in Spanish.
    assert_eq!(crate::lang::own("Mi capa"), "Mi capa");
    assert_eq!(crate::lang::tr(&crate::lang::own("Fecha")), "Fecha");
    set_global(Lang::Es);
    assert_eq!(crate::lang::own("Fecha"), "Fecha");
}

/// Those of a pivot table, of its slicers and of its charts, also in German, where «Cantidad» is a text of
/// the interface.
#[test]
fn fields_of_a_pivot_table_are_not_translated() {
    use super::data::{DataAction, Panel};
    use super::dialog::{Act, Control};
    let _back = InEnglish::set();
    set_global(Lang::De);
    let mut b = Bench::new();
    b.action(Action::New);
    let cells = [["Fecha", "Cantidad"], ["Guardar", "2"], ["Cancelar", "3"]];
    let cells = (0..).zip(cells).flat_map(|(r, l)| (0..).zip(l).map(move |(c, t)| (r, c, t.to_string()))).collect();
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, cells)).unwrap();
    let foreign = ["Datum", "Anzahl", "Menge", "Speichern", "Abbrechen"].map(|s| [s.to_string(), format!("✓ {s}"), format!("    {s}"), format!("{s} ▾")]).concat();
    // How many of them the window has on its own.
    b.paint();
    take_drawn();
    b.paint();
    let own = take_drawn();
    let count = |d: &[String], s: &str| d.iter().filter(|x| *x == s).count();
    let look = |b: &mut Bench, here: &[&str], buttons: &[&str]| {
        b.paint();
        take_drawn();
        b.paint();
        let d = take_drawn();
        for s in here {
            assert!(d.iter().any(|x| x.trim_start_matches(['✓', ' ']) == *s), "{s} is not there: {d:?}");
        }
        for s in &foreign {
            assert!(count(&d, s) <= count(&own, s) + buttons.contains(&&**s) as usize, "{s}: {d:?}");
        }
    };
    b.action(Action::Data(DataAction::Pivot));
    look(&mut b, &["Fecha", "Cantidad"], &["Abbrechen"]);
    b.app.make(Action::Data(DataAction::DToggle(0)));
    b.app.make(Action::Data(DataAction::DToggle(1)));
    look(&mut b, &["Fecha", "Cantidad"], &["Abbrechen"]);
    b.app.make(Action::Data(DataAction::DItem(Some(0))));
    look(&mut b, &["Fecha", "Guardar", "Cancelar"], &["Abbrechen"]);
    b.app.make(Action::Data(DataAction::DItem(Some(0))));
    b.app.make(Action::Data(DataAction::DBack));
    look(&mut b, &["Fecha (gefiltert)"], &["Abbrechen"]);
    assert!(matches!(&b.app.data.panel, Some(Panel::Pivot(_))));
    b.action(Action::Data(DataAction::Accept));
    assert!(b.app.data.panel.is_none());
    b.paint();
    let options = |b: &Bench| -> Vec<String> {
        let d = b.app.dialog.as_ref().expect("a dialog");
        fn all(v: Vec<Vec<Control>>, o: &mut Vec<String>) {
            for c in v.into_iter().flatten() {
                match c {
                    Control::List { options, .. } | Control::Dropdown { options, .. } => o.extend(options),
                    Control::Column(_, v) => all(v, o),
                    _ => {}
                }
            }
        }
        let mut o = vec![];
        all(d.content().rows(d), &mut o);
        o.iter().map(|s| crate::lang::tr(s).trim_start_matches(['✓', ' ']).to_string()).collect()
    };
    b.app.open_slicers(false);
    let o = options(&b);
    assert!(o.iter().any(|s| s == "Fecha") && o.iter().any(|s| s == "Cantidad"), "{o:?}");
    look(&mut b, &["Fecha", "Cantidad"], &["Abbrechen"]);
    b.app.dialog_action(Act::Cancel);
    b.app.open_pivot_design();
    let o = options(&b);
    assert!(o.iter().any(|s| s == "Fecha") && !o.iter().any(|s| s == "Datum"), "{o:?}");
    b.app.dialog_action(Act::Cancel);
    // The buttons of its chart, and the filter of a column.
    b.app.make(Action::Data(DataAction::Advised));
    if b.app.dialog.is_some() {
        b.app.dialog_action(Act::Accept);
    }
    look(&mut b, &[], &[]);
}
