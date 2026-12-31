//! The styles of a text are shown in the language of the interface and saved with their own name.
use super::super::tests::Bench;
use super::tools_tests::{accept, bench, vw};
use super::*;
use crate::lang::{in_language, set_global, style_name, take_drawn, Lang};

/// Back to Spanish for the rest of the thread even if the test fails.
struct Back;
impl Drop for Back {
    fn drop(&mut self) {
        set_global(Lang::Es);
    }
}
fn choose(b: &mut Bench, shown: &str) {
    let v = vw(b).styles();
    let i = v.iter().position(|s| s == shown).unwrap_or_else(|| panic!("no {shown} in {v:?}"));
    b.app.make(Action::Style(i as u16));
    b.paint();
}
fn current(b: &mut Bench) -> String {
    vw(b).appearance().paragraph.unwrap()
}

#[test]
fn every_name_in_every_language() {
    use Lang::*;
    let mut keys: std::collections::BTreeSet<String> = document::edit::shown_names().filter(|s| !s.starts_with("Título ") || s.ends_with(|c: char| !c.is_ascii_digit())).map(String::from).collect();
    keys.extend(["Título {}".into(), "Índice {}".into(), "Índice alfabético {}".into()]);
    for l in [En, De, Fr, It, Pt, PtBr, Ca, Gl, Eu, Nl, Pl] {
        let t = |k: &str| in_language(l, k).to_string();
        let same = keys.iter().filter(|k| t(k) == **k && t(&format!("estilo::{k}")) == format!("estilo::{k}")).count();
        // Many are spelled the same in the languages nearest to Spanish.
        assert!(same <= if matches!(l, Pt | PtBr | Ca | Gl) { 25 } else { 2 }, "{l:?}: {:?}", keys.iter().filter(|k| t(k) == **k).collect::<Vec<_>>());
    }
}

#[test]
fn shown_in_the_language_and_saved_as_they_were() {
    let _back = Back;
    let d = testdir::TempDir::new("style-names");
    for ext in ["docx", "odt"] {
        for (from, one, to, other) in [(Lang::En, "Heading 1", Lang::Es, "Título 1"), (Lang::Es, "Título 1", Lang::En, "Heading 1"), (Lang::De, "Überschrift 1", Lang::Fr, "Titre 1")] {
            set_global(from);
            let mut b = bench("Uno");
            choose(&mut b, one);
            assert_eq!(current(&mut b), one);
            let p = d.join(format!("{one}.{ext}"));
            b.app.convert_to(&p).unwrap();
            let bytes = std::fs::read(&p).unwrap();
            let docx = if ext == "odt" { odf::text::to_docx(&bytes).unwrap().bytes } else { bytes };
            let mut q = ooxml::Package::from_bytes(docx).unwrap();
            let styles = String::from_utf8(q.part("word/styles.xml").unwrap()).unwrap();
            assert!(styles.contains("\"heading 1\""), "{ext} {from:?}: {styles}");
            set_global(to);
            let mut b = Bench::new();
            b.app.open(p);
            b.wait();
            b.app.prepare_word().unwrap();
            assert_eq!(current(&mut b), other, "{ext}");
            // The heading is still one, for the contents too.
            b.app.edit_word(|e, s| e.insert_toc(s, &|_| Some(1)));
            assert!(super::tools_tests::texts(&mut b).iter().filter(|t| t.contains("Uno")).count() == 2, "{:?}", super::tools_tests::texts(&mut b));
        }
    }
}

/// One that is made without asking for it (a list) has its name at once, and not its key.
#[test]
fn a_style_just_made_has_its_name() {
    let _back = Back;
    let mut b = bench("One");
    b.app.edit_word(|e, s| e.paragraphs_with(s, &document::edit::ParaFormat::List(Some(false))));
    assert_eq!(current(&mut b), "Párrafo de lista");
    set_global(Lang::En);
    let mut b = bench("One");
    b.app.edit_word(|e, s| e.paragraphs_with(s, &document::edit::ParaFormat::List(Some(true))));
    assert_eq!(current(&mut b), "List Paragraph");
}

#[test]
fn a_style_of_the_user_is_shown_as_it_is() {
    let _back = Back;
    let mut b = bench("Uno");
    b.app.edit_word(|e, s| e.new_style(s, "Tabla", false).map(|r| r.0));
    vw(&mut b).refresh_styles();
    set_global(Lang::En);
    assert_eq!(current(&mut b), "Tabla");
    assert_eq!(style_name("Tabla", false), "Table");
    take_drawn();
    b.app.toggle_styles();
    b.paint();
    b.action(Action::StylesMenu);
    let drawn = take_drawn();
    assert!(drawn.iter().any(|s| s == "Tabla") && drawn.iter().any(|s| s == "Heading 1") && !drawn.iter().any(|s| s == "Título 1"), "{drawn:?}");
}

#[test]
fn the_name_only_changes_if_it_is_written() {
    let _back = Back;
    set_global(Lang::En);
    let mut b = bench("Uno");
    choose(&mut b, "Heading 1");
    b.app.toggle_styles();
    let i = b.app.style_names().iter().position(|s| s.0 == "Heading 1").unwrap();
    b.app.writer_layout_cmd(Am::Modify(i as u16));
    accept(&mut b);
    set_global(Lang::Es);
    vw(&mut b).refresh_styles();
    assert_eq!(current(&mut b), "Título 1");
}
