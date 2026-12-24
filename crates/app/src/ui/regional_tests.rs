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
    // Further down than what this window shows.
    let Some(super::common::Dialog::Preferences(p)) = &mut b.app.common.dialog else { panic!() };
    p.scroll = 1e4;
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

/// Where paper is Letter, what is new is in Letter: in the file, in ODF and in what is printed.
#[test]
fn new_ones_on_the_paper_of_the_country() {
    let letter = (612., 792.);
    for (r, size) in [(Regional::EnUs, letter), (Regional::EnCa, letter), (Regional::EsMx, letter), (Regional::EnGb, (595.3, 841.9)), (Regional::EsEs, (595.3, 841.9))] {
        set_for_thread(Some(r));
        let near = |(w, h): (f32, f32)| (w - size.0).abs() < 0.2 && (h - size.1).abs() < 0.2;
        // Through ODT and back.
        let doc = crate::formats::blank(odf::Kind::Text).unwrap();
        let again = odf::text::to_docx(&odf::text::from_docx(&doc).unwrap().bytes).unwrap().bytes;
        for d in [doc, again] {
            let d = document::Document::from_package(&mut ooxml::Package::from_bytes(d).unwrap()).unwrap();
            assert!(near((d.sections[0].width, d.sections[0].height)), "{r:?}: {} {}", d.sections[0].width, d.sections[0].height);
        }
        let book = crate::formats::blank(odf::Kind::Sheet).unwrap();
        let again = odf::sheets::to_xlsx(&odf::sheets::from_xlsx(&book).unwrap().bytes).unwrap().bytes;
        // A country with another paper keeps the one it was made with.
        set_for_thread(Some(if size == letter { Regional::EsEs } else { Regional::EnUs }));
        for b in [book, again] {
            let l = ::spreadsheet::Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
            assert!(near(l.sheets[0].print.paper), "{r:?}");
        }
    }
    set_for_thread(None);
}
/// Decimals with the sign of the locale, and typed with either.
#[test]
fn lengths_and_numbers_of_the_dialogs() {
    use crate::settings::Units;
    let _en = InEnglish::set();
    assert_eq!((Units::of(Regional::EnUs), Units::of(Regional::EnCa), Units::of(Regional::EsMx), Units::of(Regional::DeDe)), (Units::Inches, Units::Cm, Units::Cm, Units::Cm));
    assert_eq!((measures::show_in(36., Units::Inches), measures::show_in(36., Units::Cm)), ("0.5".into(), "1.27".into()));
    // Both signs, whatever the locale.
    for s in ["0.5", "0,5", "0.5 in", "0,5\""] {
        assert_eq!(measures::read_in(s, Units::Inches), Some(36.), "{s}");
    }
    set_for_thread(Some(Regional::DeDe));
    assert_eq!((measures::show_in(36., Units::Inches), measures::read_in("0.5", Units::Inches)), ("0,5".into(), Some(36.)));
}
/// The units follow the regional settings until others are chosen.
#[test]
fn units_follow_the_regional_settings() {
    use crate::settings::Units;
    let mut b = Bench::new();
    b.app.make(Action::Common(Op::Preferences));
    b.paint();
    let units = |b: &Bench| match &b.app.common.dialog {
        Some(super::common::Dialog::Preferences(p)) => p.units,
        _ => panic!(),
    };
    let us = 1 + Regional::ALL.iter().position(|r| *r == Regional::EnUs).unwrap() as u8;
    assert_eq!(units(&b), Units::Cm);
    b.app.make(Action::Common(Op::Regional(us)));
    assert_eq!(units(&b), Units::Inches);
    b.app.make(Action::Common(Op::PrefUnits(1)));
    b.app.make(Action::Common(Op::Regional(0)));
    assert_eq!(units(&b), Units::Mm);
    b.key(Key::Esc, false);
}
