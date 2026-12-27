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

/// The list of styles is there from the first moment, before anything is clicked in the text.
#[test]
fn the_styles_of_a_text_just_opened() {
    let mut e = ::document::edit::Editor::blank();
    let mut b = Bench::new();
    b.open("estilos.docx", &e.bytes().unwrap());
    b.action(Action::StylesMenu);
    let Some(bar::List::Options(v)) = b.app.menu.as_ref().map(|m| &m.what) else { panic!() };
    assert!(v.iter().filter(|c| matches!(c.order, Some(Action::Style(_)))).count() > 5);
}

/// The document comes with its styles: undone, the list does not keep what is gone.
#[test]
fn styles_brought_and_undone() {
    let mut b = Bench::new();
    b.app.new_document();
    b.wait();
    let n = |b: &Bench| if let Some(View::Word(v)) = b.app.view() { v.styles().len() } else { 0 };
    b.app.make(Action::Style(0));
    let before = n(&b);
    b.app.edit_word(|e, s| e.new_style(s, "Mío", false).map(|r| r.0));
    if let View::Word(v) = &mut b.app.tabs[0].view {
        v.refresh_styles();
    }
    assert_eq!(n(&b), before + 1);
    b.app.make(Action::Undo);
    assert_eq!(n(&b), before);
}

/// With a menu or the list of a field open, a shortcut does what it does without it.
#[test]
fn a_shortcut_with_a_menu_open() {
    let mut e = ::document::edit::Editor::blank();
    e.write((e.start(), e.start()), "Hola", &[]).unwrap();
    let mut b = Bench::new();
    b.open("atajos.docx", &e.bytes().unwrap());
    b.action(Action::StylesMenu);
    assert!(b.app.menu.is_some());
    b.key(Key::Char('a'), false);
    assert!(b.app.menu.is_some());
    b.key(Key::Char('a'), true);
    assert!(b.app.menu.is_none());
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    assert_eq!(v.selection_excerpt(false).is_some_and(|x| x.html().contains("Hola")), true);
}
