//! RustyCalc with the English locale: what is typed and shown follows it.
use super::tests::Bench;
use super::*;
use crate::lang::{set_global, take_drawn, Lang};
use super::common::Op;
use ::ooxml::regional::{set_for_thread, Regional};

/// English interface and en-US engine on this thread, back to Spanish even if the test fails.
struct InEnglish;
impl InEnglish {
    fn set() -> InEnglish {
        set_global(Lang::En);
        set_for_thread(Some(Regional::EnUs));
        InEnglish
    }
}
impl Drop for InEnglish {
    fn drop(&mut self) {
        set_global(Lang::Es);
        set_for_thread(None);
    }
}

fn write(b: &mut Bench, s: &str) {
    for c in s.chars() {
        let t = c.to_string();
        b.app.key(Key::Char(c.to_lowercase().next().unwrap()), Mods::default(), Some(&t));
    }
    b.paint();
}
fn enter(b: &mut Bench, s: &str) {
    write(b, s);
    b.key(Key::Enter, false);
}
fn value(b: &Bench, a1: &str) -> String {
    let Some(View::Sheet(v)) = b.app.view() else { panic!("no es una hoja") };
    let (f, c) = ::spreadsheet::cell_ref(a1).unwrap();
    v.workbook.visible(&v.sheet().unwrap(), f, c)
}
fn go_to(b: &mut Bench, a1: &str) {
    b.paint();
    let Some(View::Sheet(v)) = b.app.view() else { panic!("no es una hoja") };
    let c = v.bbox(::spreadsheet::Range::read(a1).unwrap());
    b.click(c[0] + c[2] / 2., c[1] + c[3] / 2.);
}
fn text(b: &Bench) -> String {
    b.app.tabs[0].cell.as_ref().map(|c| c.field.text.clone()).unwrap_or_default()
}

#[test]
fn typed_and_shown_in_english() {
    let _en = InEnglish::set();
    let mut b = Bench::new();
    b.action(Action::New);
    for s in ["1,234.5", "2.5", "12/31/2026", "50%", "$1,200", "true"] {
        enter(&mut b, s);
    }
    assert_eq!((value(&b, "A1"), value(&b, "A2"), value(&b, "A3"), value(&b, "A4"), value(&b, "A5"), value(&b, "A6")), ("1,234.50".into(), "2.5".into(), "12/31/2026".into(), "50%".into(), "$1,200".into(), "TRUE".into()));
    // Function list, completion and syntax with English names and `,`.
    go_to(&mut b, "B1");
    write(&mut b, "=su");
    assert_eq!(b.app.suggested()[..2], ["SUM", "SUMIF"]);
    take_drawn();
    b.paint();
    let d = take_drawn();
    assert!(d.iter().any(|x| x == "SUM") && d.iter().any(|x| x == "Adds all the numbers."), "{d:?}");
    b.key(Key::Tab, false);
    write(&mut b, "a1,");
    assert_eq!(text(&b), "=SUM(a1,");
    take_drawn();
    b.paint();
    let d = take_drawn();
    assert!(d.iter().any(|x| x == "Adds all the numbers."), "the syntax of SUM is shown: {d:?}");
    write(&mut b, "a2)*1.5");
    b.key(Key::Enter, false);
    assert_eq!(value(&b, "B1"), "1855.5");
    // An error in the formula says so in English.
    go_to(&mut b, "C1");
    enter(&mut b, "=suma(1)");
    take_drawn();
    b.paint();
    let d = take_drawn();
    assert!(d.iter().any(|x| x.contains("there is no function called SUMA")), "{d:?}");
    b.key(Key::Esc, false);
    // Ctrl+; writes today as the locale writes dates.
    go_to(&mut b, "D1");
    b.key(Key::Char(';'), true);
    let today = ooxml::format::format_value(::spreadsheet::eval::today(false).floor(), "m/d/yyyy", false).text;
    assert_eq!(value(&b, "D1"), today);
    // The currency button and the quick formats use the locale's currency and dates.
    go_to(&mut b, "A1");
    b.action(Action::Format(3));
    assert_eq!(value(&b, "A1"), "$1,234.50");
    assert_eq!((super::sheet::format_label(1), super::sheet::format_label(3), super::sheet::format_label(6)), ("Number  1,234.50".into(), "Currency  $1,234.50".into(), "Date  12/17/2026".into()));
}

/// Preferences change the locale: the same cells and formulas are drawn the other way.
#[test]
fn preferences_change_settings() {
    let _en = InEnglish::set();
    let mut b = Bench::new();
    b.action(Action::New);
    for s in ["1,234.5", "=SUM(A1,1.5)"] {
        enter(&mut b, s);
    }
    b.app.make(Action::Common(Op::Preferences));
    b.paint();
    b.action(Action::Common(Op::MenuRegional));
    let bar::List::Options(v) = &b.app.menu.as_ref().expect("list of locales").what else { panic!() };
    assert_eq!(v.len(), Regional::ALL.len() + 1);
    b.action(Action::Common(Op::Regional(1)));
    b.action(Action::Common(Op::PrefsAccept));
    assert_eq!(::ooxml::regional::selected(), Regional::EsEs);
    assert_eq!((value(&b, "A1"), value(&b, "A2")), ("1.234,50".into(), "1.236,00".into()));
    go_to(&mut b, "A2");
    let Some(View::Sheet(v)) = b.app.view() else { panic!() };
    assert_eq!(v.workbook.editable(&v.sheet().unwrap(), 1, 0), "=SUMA(A1;1,5)");
}
