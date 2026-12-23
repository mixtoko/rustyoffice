//! What somebody finds who uses for the first time what is seldom used.
use super::tests::Bench;
use super::*;
use ::document::edit::forms::FormKind;

/// A checkbox names a font of Japanese that hardly anybody has: it is no reason for a warning,
/// unless there is Japanese written with it.
#[test]
fn a_checkbox_does_not_warn_about_its_font() {
    for japanese in [false, true] {
        let mut e = ::document::edit::Editor::blank();
        let s = e.insert_form((e.start(), e.start()), "", &FormKind::Check(false)).unwrap();
        e.write(s, if japanese { " 日本" } else { " Acepto" }, &[]).unwrap();
        let mut b = Bench::new();
        b.open("casilla.docx", &e.bytes().unwrap());
        let said = b.app.tabs[0].warnings.iter().any(|w| w.contains("MS Gothic"));
        let mut f = Fonts::default();
        f.find("MS Gothic", false, false);
        assert_eq!(said, japanese && !f.substituted.is_empty(), "{japanese} {:?}", b.app.tabs[0].warnings);
    }
}
