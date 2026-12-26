//! Index, hyphenation options, table formulas and frames, from the interface.
use super::super::tests::Bench;
use super::dialog::Value;
use super::*;

pub(super) fn bench(text: &str) -> Bench {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    for c in text.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.paint();
    b
}
pub(super) fn vw(b: &mut Bench) -> &mut WordView {
    match b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) {
        Some(View::Word(v)) => v,
        _ => panic!("no es un documento"),
    }
}
pub(super) fn set(b: &mut Bench, i: usize, v: &str) {
    if let Some((_, Value::Text(c) | Value::Length(c, ..))) = b.app.writer_layout.dialog.as_mut().unwrap().fields.get_mut(i) {
        *c = TextField::new(v);
    }
}
pub(super) fn accept(b: &mut Bench) {
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.is_none(), "{:?}", b.app.writer_layout.dialog.as_ref().and_then(|d| d.error.clone()));
    b.paint();
}
pub(super) fn texts(b: &mut Bench) -> Vec<String> {
    let mut t = vec![];
    if let Some(e) = vw(b).editor() {
        let mut q = Some(e.start().p);
        while let Some(x) = q {
            t.push(e.paragraph(x).unwrap().text());
            q = e.neighbor(x, 1);
        }
    }
    t
}

#[test]
fn index_entry_and_index_from_menu() {
    let mut b = bench("Hola");
    assert!(b.app.writer_insert_menu().iter().any(|o| o.order == Some(Action::WriterLayout(Am::ReferencesMenu))));
    b.app.writer_layout_cmd(Am::ReferencesMenu);
    assert!(b.app.menu.as_ref().is_some_and(|m| matches!(&m.what, bar::List::Options(v) if v.iter().any(|o| o.order == Some(Action::WriterLayout(Am::IndexEntry))))));
    b.app.writer_layout_cmd(Am::IndexEntry);
    // An entry needs its text.
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()));
    set(&mut b, 0, "saludo");
    accept(&mut b);
    b.app.writer_layout_cmd(Am::AlphabeticalIndex);
    accept(&mut b);
    let t = texts(&mut b);
    assert_eq!(t, ["Índice alfabético", "S", "saludo, 1", "Hola"]);
    // Again: it is updated, not repeated.
    b.app.writer_layout_cmd(Am::AlphabeticalIndex);
    accept(&mut b);
    assert_eq!(texts(&mut b).len(), 4);
}

#[test]
fn hyphenation_options_and_special_characters() {
    let mut b = bench("Ca");
    let ctrl = Mods { ctrl: true, ..Default::default() };
    b.app.key(Key::Char('-'), ctrl, Some("-"));
    b.app.key(Key::Char('s'), Mods::default(), Some("s"));
    b.app.key(Key::Char('-'), Mods { ctrl: true, shift: true, ..Default::default() }, Some("_"));
    b.app.key(Key::Char(' '), Mods { ctrl: true, shift: true, ..Default::default() }, Some(" "));
    b.app.key(Key::Char('a'), Mods::default(), Some("a"));
    assert_eq!(texts(&mut b), ["Ca\u{AD}s\u{2011}\u{A0}a"]);
    assert!(b.app.typography_tools(&|_, s| s.to_string()).iter().any(|o| o.order == Some(Action::WriterLayout(Am::HyphenOptions))));
    b.app.writer_layout_cmd(Am::HyphenOptions);
    set(&mut b, 0, "9");
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()));
    set(&mut b, 0, "0,5");
    set(&mut b, 1, "2");
    accept(&mut b);
    let o = vw(&mut b).document().unwrap().hyphen_options;
    assert_eq!((o.limit, o.no_caps), (2, false));
    assert!((o.zone - 0.5 * 72. / 2.54).abs() < 0.1, "{}", o.zone);
}

#[test]
fn table_formula_properties_and_styles_from_menu() {
    let mut b = bench("");
    // Outside a table the formula says where to go.
    b.app.writer_layout_cmd(Am::TableFormula);
    assert!(b.app.writer_layout.dialog.is_none());
    b.app.make(Action::Table(3, 2));
    b.paint();
    assert!(App::layout_table_options().iter().any(|o| o.order == Some(Action::WriterLayout(Am::TableFormula))));
    // B1 and B2: 4 and 6; the cursor goes from A1 with Tab.
    for k in ["\t", "4", "\t", "\t", "6", "\t", "\t"] {
        let key = if k == "\t" { Key::Tab } else { Key::Char(k.chars().next().unwrap()) };
        b.app.key(key, Mods::default(), (k != "\t").then_some(k));
    }
    b.app.writer_layout_cmd(Am::TableFormula);
    set(&mut b, 0, "=SUM(");
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()));
    set(&mut b, 0, "=SUM(ABOVE)");
    accept(&mut b);
    assert!(texts(&mut b).contains(&"10".to_string()), "{:?}", texts(&mut b));
    // Table properties: centred with a header row.
    b.app.writer_layout_cmd(Am::TableProps);
    if let Some((_, Value::Choose(k, _))) = b.app.writer_layout.dialog.as_mut().unwrap().fields.get_mut(1) {
        *k = 1;
    }
    set(&mut b, 0, "60 %");
    set(&mut b, 3, "2");
    accept(&mut b);
    let s = vw(&mut b).current_selection().unwrap();
    let p = vw(&mut b).editor().unwrap().table_props(s.1.p).unwrap();
    assert!(p.header == 2 && p.share == Some(0.6) && p.align == document::Align::Center);
    // Widths that cannot be typed are not touched for having opened the dialog.
    let odd = document::edit::TableProps { share: Some(5104. / 5000.), ..p };
    b.app.edit_word(|e, s| e.set_table_props(s, &odd));
    b.app.writer_layout_cmd(Am::TableProps);
    set(&mut b, 3, "1");
    accept(&mut b);
    let s = vw(&mut b).current_selection().unwrap();
    let p = vw(&mut b).editor().unwrap().table_props(s.1.p).unwrap();
    assert_eq!((p.header, p.share), (1, Some(5104. / 5000.)));
    b.app.writer_layout_cmd(Am::SplitTable);
    b.paint();
    let tables = vw(&mut b).document().unwrap().sections[0].blocks.iter().filter(|x| matches!(x, document::Block::Table(_))).count();
    assert_eq!(tables, 2);
}

#[test]
fn text_box_position_and_side() {
    let mut b = bench("Texto");
    // A text box from Insert > Text box, which is wrapped around.
    b.app.writer_layout_cmd(Am::Draw(0));
    b.key(Key::Enter, false);
    b.app.key(Key::Char('n'), Mods::default(), Some("nota"));
    b.key(Key::Esc, false);
    let id = {
        let e = vw(&mut b).editor().unwrap();
        let p = e.start().p;
        (0..10).find_map(|i| e.object_at(document::edit::TextPos { p, i })).expect("el cuadro")
    };
    // Its position: against the page across, the paragraph down, text only after it.
    let tab = b.app.layout_tab();
    let d = |fields| super::dialog::Dialog::new("Posición", super::dialog::Target::FramePosition(id), fields, tab);
    let fields = vec![
        ("Horizontal: desde", Value::Choose(0, vec!["Página".into(), "Margen".into(), "Columna".into()])),
        ("Distancia horizontal (cm)", Value::Text(TextField::new("3"))),
        ("Vertical: desde", Value::Choose(2, vec!["Página".into(), "Margen".into(), "Párrafo".into()])),
        ("Distancia vertical (cm)", Value::Text(TextField::new("0"))),
        ("El texto va", Value::Choose(2, vec![])),
        ("Separación por arriba (cm)", Value::Text(TextField::new("0"))),
        ("Separación por abajo (cm)", Value::Text(TextField::new("0,5"))),
        ("Separación por la izquierda (cm)", Value::Text(TextField::new("1"))),
        ("Separación por la derecha (cm)", Value::Text(TextField::new("2"))),
    ];
    b.app.writer_layout.dialog = Some(d(fields));
    set(&mut b, 3, "x");
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()));
    set(&mut b, 3, "1");
    accept(&mut b);
    let f = vw(&mut b).editor().unwrap().frame_position(id).unwrap();
    assert_eq!((f.h.0, f.v.0, f.side), (document::RelativeTo::Page, document::RelativeTo::Text, document::WrapSide::Right));
    assert!(matches!(f.h.1, document::Place::Offset(x) if (x - 3. * CM).abs() < 0.1));
    assert!(f.distance.iter().zip([0., 2., 0.5, 1.]).all(|(a, b)| (a - b * CM).abs() < 0.1), "{f:?}");
    // The link of the whole box: its place is one that can be clicked.
    b.app.writer_layout.dialog = Some(super::dialog::Dialog::new("Enlace", super::dialog::Target::ObjectLink(id), vec![("Dirección", Value::Text(TextField::new("")))], tab));
    set(&mut b, 0, "nada");
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()));
    set(&mut b, 0, "example.com");
    accept(&mut b);
    let v = vw(&mut b);
    let (l, o) = (&v.pages[0].links, &v.pages[0].objects);
    assert!(l.iter().any(|l| &*l.target == "https://example.com" && l.bbox == o[0].bbox), "{:?}", l.len());
}

/// Typed in a cell and left with Tab, with an arrow or by saving: with the option on, a number goes to the right.
#[test]
fn numbers_are_recognized_on_leaving_a_cell() {
    let mut b = bench("");
    b.app.edit_word(|e, s| e.insert_table(s, 2, 2));
    b.paint();
    let aligns = |b: &Bench| {
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        v.with_editor(|e| {
            let mut o = vec![];
            document::all_paragraphs(&e.doc, &mut |p| if e.in_cell(p.id) { o.push((p.logical().to_string(), p.prop.align == document::Align::Right)) });
            o
        })
        .unwrap()
    };
    let typed = |b: &mut Bench, t: &str| t.chars().for_each(|c| drop(b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()))));
    let own = |t: &str, r: bool| (t.to_string(), r);
    typed(&mut b, "12");
    b.app.key(Key::Tab, Mods::default(), None);
    assert_eq!(aligns(&b)[0], own("12", false));
    assert_eq!(b.app.recognizes_numbers(), Some(false));
    b.app.writer_layout_cmd(Am::TableNumbers);
    assert_eq!(b.app.recognizes_numbers(), Some(true));
    typed(&mut b, "34");
    assert!(!aligns(&b)[1].1);
    b.app.key(Key::Tab, Mods::default(), None);
    assert_eq!(aligns(&b)[1], own("34", true));
    typed(&mut b, "dos");
    b.app.key(Key::Tab, Mods::default(), None);
    typed(&mut b, "56");
    b.app.number_left(true);
    assert_eq!(aligns(&b)[2..], [own("dos", false), own("56", true)]);
    // One step back is what was typed.
    b.app.key(Key::Char('z'), Mods { ctrl: true, ..Default::default() }, None);
    assert_eq!(aligns(&b)[3], own("56", false));
}
