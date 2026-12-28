use super::super::tests::Bench;
use super::*;
use ::spreadsheet::shapes::Shape;
use document::edit::{NewShape, ShapeKind, Wrapper};

fn run(b: &mut Bench, p: Pane) {
    b.app.make(pane(p));
    b.paint();
}
/// Three boxes one over the other.
fn sheet() -> Bench {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    b.paint();
    b.app.edit(|e, v| {
        for t in ["A", "B", "C"] {
            e.insert_shape(&mut v.workbook, 0, [100., 40., 80., 40.], &Shape { text: t.to_string(), ..Shape::new("rect") })?;
        }
        Ok::<_, String>(())
    });
    b.paint();
    b
}
fn document() -> Bench {
    let mut b = Bench::new();
    b.app.new_document();
    b.wait();
    b.paint();
    b.app.key(Key::Char('x'), Mods::default(), Some("x"));
    for t in ["A", "B", "C"] {
        b.app.edit_word(|e, s| e.insert_shape(s, &NewShape { kind: ShapeKind::TextBox, fill: Some(0xFFCC00), shape_outline: None, text: t.into(), width: 80., height: 50., x: Some(100.), y: 40. }));
    }
    b.paint();
    b
}
fn list(b: &mut Bench) -> String {
    b.app.listed_here().iter().map(|x| format!("{}{}", x.what.text, if x.what.hidden { "-" } else { "" })).collect::<Vec<_>>().join(" ")
}
fn id(b: &mut Bench, text: &str) -> u32 {
    b.app.listed_here().iter().find(|x| x.what.text == text).unwrap().what.id
}
fn seen(b: &mut Bench) -> String {
    match b.app.view() {
        Some(View::Word(v)) => v.pages.iter().flat_map(|p| &p.texts).map(|t| t.shape.text.to_string()).collect::<Vec<_>>().join(" "),
        Some(View::Sheet(v)) => v.sheet().unwrap().objects.iter().filter(|o| !o.hidden).map(|o| if let ::spreadsheet::Content::Shape(s) = &o.content { s.text.clone() } else { "?".into() }).collect::<Vec<_>>().join(" "),
        _ => panic!("nothing"),
    }
}

#[test]
fn chooses_hides_orders_and_names() {
    for (new, writer) in [(sheet as fn() -> Bench, false), (document, true)] {
        let mut b = new();
        let wide = b.app.content[2];
        run(&mut b, Pane::Toggle);
        assert_eq!(b.app.content[2], wide - PANEL_WIDTH);
        assert_eq!(list(&mut b), "C B A");
        // The one under all the others.
        let a = id(&mut b, "A");
        run(&mut b, Pane::Pick(a));
        assert_eq!(b.app.chosen_listed(), [a]);
        run(&mut b, Pane::Step(true));
        assert_eq!(list(&mut b), "C A B", "{writer}");
        b.app.make(Action::Undo);
        b.paint();
        assert_eq!(list(&mut b), "C B A");
        // Hidden, it is only in the list, and it can still be chosen, moved and named there.
        let a = id(&mut b, "A");
        run(&mut b, Pane::Eye(a));
        assert_eq!(list(&mut b), "C B A-");
        assert!(!seen(&mut b).contains('A') && seen(&mut b).contains('B'));
        let a = id(&mut b, "A");
        run(&mut b, Pane::Pick(a));
        run(&mut b, Pane::Rename);
        for c in "nuevo".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.app.key(Key::Enter, Mods::default(), None);
        b.paint();
        assert!(b.app.dialog.is_none());
        let a = id(&mut b, "A");
        assert!(b.app.listed_here().iter().any(|x| x.what.id == a && x.what.name.contains("nuevo") && x.what.hidden));
        b.app.make(Action::Undo);
        b.app.make(Action::Undo);
        b.paint();
        assert_eq!(list(&mut b), "C B A");
        run(&mut b, Pane::All(false));
        assert_eq!(list(&mut b), "C- B- A-");
        assert!(!seen(&mut b).contains('C'));
        let was = b.app.pasted_at();
        run(&mut b, Pane::All(false));
        assert_eq!(b.app.pasted_at(), was);
        run(&mut b, Pane::All(true));
        assert_eq!(list(&mut b), "C B A");
        b.app.mouse = (b.app.content[0] + b.app.content[2] + 60., 300.);
        assert!(b.app.objects_pane_wheel(400.));
        b.paint();
        run(&mut b, Pane::Toggle);
        assert_eq!(b.app.content[2], wide);
    }
}
#[test]
fn what_is_in_the_line_stays() {
    let mut b = document();
    run(&mut b, Pane::Toggle);
    let c = id(&mut b, "C");
    b.app.edit_word(|e, s| e.wrap(s, c, Wrapper::Inline));
    b.paint();
    run(&mut b, Pane::Eye(c));
    assert!(!list(&mut b).contains("C-"));
    run(&mut b, Pane::All(false));
    assert!(list(&mut b).contains("C ") || list(&mut b).ends_with('C'), "{}", list(&mut b));
    assert_eq!(list(&mut b).matches('-').count(), 2);
}
#[test]
fn nothing_to_list() {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    run(&mut b, Pane::Toggle);
    for p in [Pane::Pick(3), Pane::Eye(9), Pane::All(true), Pane::Step(false), Pane::Rename, Pane::Nothing] {
        run(&mut b, p);
    }
    assert!(b.app.listed_here().is_empty() && b.app.dialog.is_none());
}
/// What is hidden is still so in the four formats, and is not on paper.
#[test]
fn hidden_in_the_files() {
    let mut b = document();
    b.app.object_pane = true;
    run(&mut b, Pane::All(false));
    let x = b.app.tabs[0].bytes().unwrap();
    testdir::package::check("hidden", &x);
    let odt = odf::text::from_docx(&x).unwrap().bytes;
    for x in [x, odf::text::to_docx(&odt).unwrap().bytes] {
        let e = document::edit::Editor::new(x).unwrap();
        let mut ids = vec![];
        document::paragraphs(&e.doc.sections[0].blocks, &mut |p| ids.extend(e.hidden_in(p.id)));
        assert_eq!(ids.len(), 3);
        let l = e.objects_listed(&ids);
        assert_eq!(l.iter().map(|o| format!("{}{}", o.what.text, o.what.hidden)).collect::<Vec<_>>(), ["Ctrue", "Btrue", "Atrue"]);
        let pages = layout::layout(&e.doc, &mut Fonts::default());
        assert!(!pages[0].text().contains('B') && pages[0].objects.is_empty());
    }
    let mut b = sheet();
    b.app.object_pane = true;
    let k = id(&mut b, "B");
    run(&mut b, Pane::Eye(k));
    let x = b.app.tabs[0].bytes().unwrap();
    testdir::package::check("hidden", &x);
    let ods = odf::sheets::from_xlsx(&x).unwrap().bytes;
    for x in [x, odf::sheets::to_xlsx(&ods).unwrap().bytes] {
        let l = ::spreadsheet::Workbook::from_package(&mut ooxml::Package::from_bytes(x).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(l.sheets[0].objects.iter().map(|o| o.hidden).collect::<Vec<_>>(), [false, true, false]);
    }
}
/// Every kind of object says that it is hidden when it goes through ODT.
#[test]
fn hidden_whatever_it_is() {
    let mut e = document::edit::Editor::blank();
    let s = (e.start(), e.start());
    for (kind, text) in [(ShapeKind::Ellipse, "uno"), (ShapeKind::Line, ""), (ShapeKind::TextBox, "dos"), (ShapeKind::Preset("star5"), ""), (ShapeKind::Rectangle, "g1"), (ShapeKind::Rounded, "g2")] {
        e.insert_shape(s, &NewShape { kind, fill: Some(0xFFCC00), shape_outline: Some((1., 0x112233)), text: text.into(), width: 80., height: 50., x: Some(100.), y: 40. }).unwrap();
    }
    let png = crate::ui::clip_io::paint_png(&[], [0., 0., 30., 20.], 72.).unwrap();
    let before = drawings(&e);
    e.insert_image(s, png, "png", 30, 20).unwrap();
    let picture = *drawings(&e).iter().find(|x| !before.contains(x)).unwrap();
    e.wrap(s, picture, Wrapper::Square).unwrap();
    let of = |e: &document::edit::Editor, t: &str| e.objects_listed(&drawings(e)).iter().find(|x| x.what.text == t).unwrap().what.id;
    let pair = [(of(&e, "g1"), [100., 40., 80., 50.]), (of(&e, "g2"), [150., 90., 80., 50.])];
    e.group_objects(s, &pair, s.0.p, 0.).unwrap();
    let ids = drawings(&e);
    assert_eq!(ids.len(), 6);
    e.hide_objects(s, &ids, true).unwrap();
    let mut x = e.bytes().unwrap();
    // LibreOffice shows some of them, and it is said.
    assert!(odf::text::from_docx(&x).unwrap().warnings.iter().any(|w| w.contains("LibreOffice los enseña")));
    // RTF has a word for it too.
    let rtf = odf::text::to_rtf(&x, &mut |_, _| None).unwrap().bytes;
    let r = document::edit::Editor::new(binary::rtf::to_docx(&rtf).unwrap().bytes).unwrap();
    let l = r.objects_listed(&drawings(&r));
    assert!(l.len() == 6 && l.iter().all(|o| o.what.hidden), "{:?}", l.iter().map(|o| (o.what.kind, o.what.hidden)).collect::<Vec<_>>());
    for _ in 0..2 {
        x = odf::text::to_docx(&odf::text::from_docx(&x).unwrap().bytes).unwrap().bytes;
        let e = document::edit::Editor::new(x.clone()).unwrap();
        let ids = drawings(&e);
        let l = e.objects_listed(&ids);
        assert!(l.len() == 6 && l.iter().all(|o| o.what.hidden), "{:?}", l.iter().map(|o| (o.what.kind, o.what.hidden, o.floats)).collect::<Vec<_>>());
    }
}
/// The drawings of the body, hidden or not.
fn drawings(e: &document::edit::Editor) -> Vec<u32> {
    let mut v: Vec<u32> = layout::layout(&e.doc, &mut Fonts::default()).iter().flat_map(|p| &p.objects).filter_map(|o| e.object_at(document::edit::TextPos { p: o.source.p, i: o.source.begin })).collect();
    document::paragraphs(&e.doc.sections[0].blocks, &mut |p| v.extend(e.hidden_in(p.id)));
    v
}
