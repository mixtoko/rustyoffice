//! Drop caps, line numbering, hyphenation, more fields and the thesaurus, from the interface.
use super::super::tests::Bench;
use super::dialog::Value;
use super::*;
use document::ruby::RubyAlign;

fn bench(text: &str) -> Bench {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    for c in text.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.paint();
    b
}
fn vw(b: &mut Bench) -> &mut WordView {
    match b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) {
        Some(View::Word(v)) => v,
        _ => panic!("no es un documento"),
    }
}
fn set(b: &mut Bench, i: usize, v: &str) {
    if let Some((_, Value::Text(c) | Value::Length(c, ..))) = b.app.writer_layout.dialog.as_mut().unwrap().fields.get_mut(i) {
        *c = TextField::new(v);
    }
}
fn accept(b: &mut Bench) {
    b.app.writer_layout_cmd(Am::Accept);
    b.paint();
    let e = b.app.writer_layout.dialog.as_ref().and_then(|d| d.error.clone());
    assert!(b.app.writer_layout.dialog.is_none(), "{e:?}");
}
fn texts(b: &mut Bench) -> Vec<String> {
    let mut v = vec![];
    for s in &vw(b).editor().unwrap().doc.sections {
        document::paragraphs(&s.blocks, &mut |p| v.push(p.text()));
    }
    v
}

#[test]
fn drop_cap_from_the_dialog() {
    let mut b = bench("Erase una vez");
    assert!(b.app.writer_insert_menu().iter().any(|o| o.order == Some(Action::WriterLayout(Am::DropCap))));
    b.app.writer_layout_cmd(Am::DropCap);
    assert!(b.app.writer_layout.dialog.is_some());
    b.paint();
    set(&mut b, 1, "2");
    accept(&mut b);
    assert_eq!(texts(&mut b), ["E", "rase una vez"]);
    // The dialog shows what there is, and takes it away.
    b.app.writer_layout_cmd(Am::DropCap);
    assert_eq!(b.app.writer_layout.dialog.as_ref().unwrap().text(1), "2");
    if let Some((_, Value::Check(x))) = b.app.writer_layout.dialog.as_mut().unwrap().fields.get_mut(0) {
        *x = false;
    }
    accept(&mut b);
    assert_eq!(texts(&mut b), ["Erase una vez"]);
    // Out of range: the dialog stays with the reason.
    b.app.writer_layout_cmd(Am::DropCap);
    for lines in ["40", "2,5"] {
        set(&mut b, 1, lines);
        b.app.writer_layout_cmd(Am::Accept);
        assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()), "{lines}");
    }
}

#[test]
fn a_phonetic_guide_from_the_dialog() {
    let mut b = bench("z 東京");
    let guides = |b: &mut Bench| {
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let mut o = vec![];
        document::all_paragraphs(v.document().unwrap(), &mut |p| o.extend(p.chunks.iter().filter_map(|c| c.prop.ruby.as_ref().map(|r| (r.text.clone(), r.align, r.prop.size)))));
        o
    };
    assert!(b.app.writer_insert_menu().iter().any(|o| o.order == Some(Action::WriterLayout(Am::Ruby))));
    b.app.writer_layout_cmd(Am::Ruby);
    b.paint();
    set(&mut b, 0, "とう");
    if let Some((_, Value::Check(x))) = b.app.writer_layout.dialog.as_mut().unwrap().fields.get_mut(1) {
        *x = true;
    }
    // One is missing: the dialog stays with the reason.
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()));
    set(&mut b, 0, "とう きょう");
    set(&mut b, 3, "7");
    accept(&mut b);
    assert_eq!(guides(&mut b), [("とう".to_string(), RubyAlign::Center, 7.), ("きょう".to_string(), RubyAlign::Center, 7.)]);
    // It shows the one there is, and takes it away.
    b.app.writer_layout_cmd(Am::Ruby);
    let d = b.app.writer_layout.dialog.as_mut().unwrap();
    assert_eq!((d.text(3).as_str(), d.fields.len()), ("7", 5));
    if let Some((_, Value::Check(x))) = d.fields.get_mut(4) {
        *x = true;
    }
    accept(&mut b);
    assert!(guides(&mut b).is_empty());
}

#[test]
fn line_numbering_and_hyphenation_from_tools() {
    let mut b = bench("Hola");
    let mark = |on: bool, s: &str| format!("{}{s}", if on { "✓ " } else { "" });
    let tools = b.app.typography_tools(&mark);
    assert!(tools.iter().any(|o| o.order == Some(Action::WriterLayout(Am::Hyphenation))));
    b.app.writer_layout_cmd(Am::Hyphenation);
    b.paint();
    assert!(vw(&mut b).document().unwrap().hyphenation);
    b.app.writer_layout_cmd(Am::LineNumbering);
    set(&mut b, 1, "5");
    accept(&mut b);
    let l = vw(&mut b).section().unwrap().line_numbers.unwrap();
    assert_eq!(l.count_by, 5);
    let tools = b.app.typography_tools(&mark);
    assert!(tools.iter().any(|o| o.order == Some(Action::WriterLayout(Am::ParagraphLineNumbers))));
    b.app.writer_layout_cmd(Am::ParagraphLineNumbers);
    b.app.writer_layout_cmd(Am::ParagraphHyphenation);
    let v = vw(&mut b);
    let s = v.current_selection().unwrap();
    let p = v.editor().unwrap().paragraph(s.1.p).unwrap().prop.clone();
    assert!(p.no_line_numbers && p.no_hyphenation);
}

#[test]
fn more_fields_from_insert() {
    let mut b = bench("Archivo: ");
    b.app.writer_op(super::super::writer::Extra::TextField(3 + 4));
    b.paint();
    let v = vw(&mut b);
    let s = v.current_selection().unwrap();
    let p = v.editor().unwrap().paragraph(s.1.p).unwrap();
    assert!(p.chunks.iter().any(|t| matches!(&t.content, document::RunContent::Field(f) if matches!(f.kind, document::fields::LiveField::FileName { .. }))));
}

/// The fields about the file say what it is called now, and what its properties say.
#[test]
fn fields_follow_the_name_and_the_properties() {
    let mut b = bench("");
    b.app.insert_more_field(document::edit::FieldKind::FileName);
    b.app.insert_more_field(document::edit::FieldKind::Title);
    let shown = |b: &mut Bench| {
        let d = vw(b).document().unwrap();
        let mut s = vec![];
        document::all_paragraphs(d, &mut |p| s.extend(p.chunks.iter().filter_map(|t| if let document::RunContent::Field(f) = &t.content { Some(f.value(&d.field_data, "es-ES")) } else { None })));
        s
    };
    let title = b.app.tabs[b.app.current].title.clone();
    assert!(!title.is_empty());
    assert_eq!(shown(&mut b)[0], title);
    let i = b.app.current;
    b.app.tabs[i].path = "/tmp/carta.docx".into();
    b.app.tabs[i].props = Some(Box::new((ooxml::properties::Properties { title: "Informe".into(), ..Default::default() }, true)));
    App::tell_word(&mut b.app.tabs[i], &mut b.app.fonts);
    assert_eq!(shown(&mut b), ["carta.docx", "Informe"]);
    // Undoing something else does not go back to the old ones.
    b.app.edit_word(|e, s| e.write(s, "x", &[]));
    b.app.word_cmd(Action::Undo);
    assert_eq!(shown(&mut b), ["carta.docx", "Informe"]);
}

/// After a field the cursor is where what it shows ends, and not after its first letter.
#[test]
fn the_cursor_goes_after_the_whole_field() {
    let mut b = bench("");
    b.app.insert_more_field(document::edit::FieldKind::FileName);
    b.paint();
    let x = |b: &mut Bench| vw(b).cursor().unwrap().1[0];
    let end = x(&mut b);
    b.app.key(Key::Left, Mods::default(), None);
    let start = x(&mut b);
    let long: f32 = vw(&mut b).pages[0].texts.iter().filter(|t| t.source.fixed).map(|t| t.length()).sum();
    assert!(long > 30. && (end - start - long).abs() < 1., "{start} {end} {long}");
    for k in [Key::Right, Key::Home, Key::End] {
        b.app.key(k, Mods::default(), None);
    }
    assert_eq!(x(&mut b), end);
}

#[test]
fn without_synonyms_a_dictionary_is_offered() {
    let mut b = bench("Mi casa");
    b.app.offer_synonyms("casa".into(), Some("xx-QQ".into()), |_| panic!("there are some"));
    assert!(b.app.prompt.as_ref().unwrap().buttons.iter().any(|x| x.1 == Action::Spell(crate::ui::spelling::Oo::Dictionaries)));
}
#[test]
fn thesaurus_replaces_the_word() {
    let dir = testdir::TempDir::new("thesaurus");
    std::fs::create_dir_all(&dir).unwrap();
    let (idx, dat) = ::spellcheck::thesaurus::write_files(&dir, "th_xx", &[("casa", &[("(sust.)", &["hogar", "vivienda"])])]).unwrap();
    for lang in ["es-ES", "es", &::spellcheck::hyphen::default_language()] {
        ::spellcheck::thesaurus::install(lang, ::spellcheck::thesaurus::Thesaurus::open(&idx, &dat).unwrap());
    }
    let mut b = bench("Mi Casa");
    b.app.key(Key::F7, Mods { ctrl: true, ..Default::default() }, None);
    let note = b.app.tabs.get(b.app.current).and_then(|p| p.note.clone());
    let d = b.app.writer_layout.dialog.as_ref().unwrap_or_else(|| panic!("{note:?}"));
    assert!(matches!(&d.fields[1].1, Value::Choose(0, v) if v == &["Hogar", "Vivienda"]), "{:?}", d.text(0));
    if let Some((_, Value::Choose(x, _))) = b.app.writer_layout.dialog.as_mut().unwrap().fields.get_mut(1) {
        *x = 1;
    }
    accept(&mut b);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(texts(&mut b), ["Mi Vivienda"]);
}

/// The right button on a word has its first synonyms, and one of them replaces it.
#[test]
fn synonyms_in_the_menu_of_the_right_button() {
    let dir = testdir::TempDir::new("thesaurus-menu");
    std::fs::create_dir_all(&dir).unwrap();
    let many = ["alfa", "beta", "gamma", "delta", "épsilon", "dseta"];
    let (idx, dat) = ::spellcheck::thesaurus::write_files(&dir, "th_xx", &[("farol", &[("(sust.)", &many)])]).unwrap();
    // The other tests of this process put theirs for the usual languages.
    let install = || ::spellcheck::thesaurus::install("eu-ES", ::spellcheck::thesaurus::Thesaurus::open(&idx, &dat).unwrap());
    install();
    let mut b = bench("Farol nada");
    b.app.key(Key::Char('a'), Mods { ctrl: true, ..Default::default() }, None);
    b.app.edit_word(|e, s| e.format_value(s, &[document::edit::CharFormat::Language("eu-ES".into())]));
    let entries = |b: &mut Bench, home: bool| {
        b.app.key(if home { Key::Home } else { Key::End }, Mods::default(), None);
        b.app.synonym_entries().into_iter().filter(|x| x.order.is_some()).map(|x| x.text).collect::<Vec<_>>()
    };
    assert_eq!(entries(&mut b, false), ["Sinónimos…"]);
    assert_eq!(entries(&mut b, true), ["Alfa", "Beta", "Gamma", "Delta", "Épsilon", "Más sinónimos…"]);
    b.app.make(Action::WriterLayout(Am::Synonym(1)));
    assert_eq!(texts(&mut b), ["Beta nada"]);
    b.app.make(Action::Undo);
    assert_eq!(texts(&mut b), ["Farol nada"]);
    // Of several words chosen, none.
    b.app.key(Key::Char('a'), Mods { ctrl: true, ..Default::default() }, None);
    assert_eq!(b.app.synonym_entries().len(), 1);
}

#[test]
fn picture_watermark_from_the_page_menu() {
    const PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15,
        0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00,
        0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let tmp = testdir::TempDir::new("watermark");
    let path = tmp.join("watermark.png");
    std::fs::write(&path, PNG).unwrap();
    let mut b = bench("Hola");
    assert!(b.app.layout_page_options().iter().any(|o| o.order == Some(Action::WriterLayout(Am::PictureWatermark))));
    b.app.writer_layout_cmd(Am::PictureWatermark);
    b.paint();
    // Without a file, it asks for one.
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()));
    set(&mut b, 0, &path.to_string_lossy());
    accept(&mut b);
    let _ = std::fs::remove_file(&path);
    assert_eq!(vw(&mut b).editor().unwrap().picture_watermark(), Some(true));
    b.app.writer_layout_cmd(Am::PictureWatermark);
    if let Some((_, Value::Check(x))) = b.app.writer_layout.dialog.as_mut().unwrap().fields.get_mut(2) {
        *x = true;
    }
    accept(&mut b);
    assert_eq!(vw(&mut b).editor().unwrap().picture_watermark(), None);
}
