//! Writing in the shapes of a text, on its page.
use super::super::tests::Bench;
use super::tools_tests::{bench, vw};
use super::*;
use document::edit::{NewGraphic, NewShape, ShapeKind, TextPos};

fn click(b: &mut Bench, at: (f32, f32), times: u32) {
    for n in 1..=times {
        b.app.move_to(at.0, at.1);
        b.app.press(at.0, at.1, Mods::default(), n);
        b.app.release(at.0, at.1);
        b.paint();
    }
}
fn key(b: &mut Bench, k: Key) {
    b.app.key(k, Mods::default(), None);
    b.paint();
}
fn types(b: &mut Bench, s: &str) {
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.paint();
}
fn bytes(b: &mut Bench) -> Vec<u8> {
    vw(b).with_editor_mut(|e| e.bytes().unwrap()).unwrap()
}
fn undo(b: &mut Bench) {
    b.app.make(Action::Undo);
    b.paint();
}
/// The middle of the only object, in the window.
fn middle(b: &mut Bench) -> (f32, f32) {
    let c = vw(b).object_places()[0];
    (c[0] + c[2] / 2., c[1] + c[3] / 2.)
}
fn text(b: &mut Bench) -> Option<String> {
    let v = vw(b);
    let o = v.pages[0].objects[0].clone();
    v.editor().and_then(|e| e.shape_text(e.object_at(TextPos { p: o.source.p, i: o.source.begin })?))
}
fn with_shape(text: &str) -> Bench {
    let mut b = bench("Body");
    let f = NewShape { kind: ShapeKind::Rectangle, fill: None, shape_outline: Some((1., 0)), text: text.into(), width: 160., height: 80., x: Some(100.), y: 60. };
    b.app.edit_word(|e, _| {
        let s = e.start();
        e.insert_shape((s, s), &f)
    });
    b.paint();
    b
}
fn wsp(x: u32, more: &str) -> String {
    format!("<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x=\"{}\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"1270000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></wps:spPr>{more}<wps:bodyPr anchor=\"ctr\"/></wps:wsp>", x * 12_700)
}
fn with_drawing(inside: &str, width: i64) -> Bench {
    let mut b = bench("Body");
    let graphic = format!("<a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\">{inside}</a:graphicData></a:graphic>");
    b.app.edit_word(|e, s| e.insert_graphic(s, &NewGraphic { graphic: &graphic, size: (width, 1_270_000), name: "", description: None, pictures: vec![], charts: vec![], names: "" }));
    b.paint();
    b
}

/// The height of the only object, and whether its text does not fit in it.
fn height(b: &mut Bench) -> (f32, bool) {
    let o = vw(b).pages[0].objects[0];
    (o.bbox[3], o.spills)
}

#[test]
fn a_new_text_box_grows_and_one_that_does_not_says_so() {
    let mut b = bench("Body");
    let f = NewShape { kind: ShapeKind::TextBox, fill: None, shape_outline: Some((1., 0)), text: "a".into(), width: 160., height: 40., x: Some(100.), y: 60. };
    b.app.edit_word(|e, _| {
        let s = e.start();
        e.insert_shape((s, s), &f)
    });
    b.paint();
    assert_eq!(height(&mut b), (40., false));
    let at = middle(&mut b);
    click(&mut b, at, 2);
    for _ in 0..5 {
        key(&mut b, Key::Enter);
        types(&mut b, "x");
    }
    let (tall, spills) = height(&mut b);
    assert!(tall > 80. && !spills && b.app.tabs[b.app.current].note.is_none(), "{tall}");
    // Of a fixed height, by its dialog.
    key(&mut b, Key::Esc);
    assert!(b.app.object_selected());
    let box_of = |b: &mut Bench, on: bool| {
        b.app.object_cmd(Am::Size);
        let d = b.app.writer_layout.dialog.as_mut().unwrap();
        let k = d.fields.iter().position(|f| f.0 == super::objects::FITS_TEXT).unwrap();
        assert!(matches!(d.fields[k].1, super::dialog::Value::Check(was) if was != on));
        d.fields[k].1 = super::dialog::Value::Check(on);
        super::tools_tests::accept(b);
        b.paint();
    };
    box_of(&mut b, false);
    assert_eq!(height(&mut b), (40., true));
    b.app.write_in_chosen(None);
    types(&mut b, "z");
    assert!(b.app.tabs[b.app.current].note.as_ref().is_some_and(|n| n.contains('«') || n.contains('“')));
    key(&mut b, Key::Esc);
    box_of(&mut b, true);
    assert_eq!(height(&mut b), (tall, false));
    undo(&mut b);
    assert_eq!(height(&mut b), (40., true));
}

#[test]
fn a_double_click_puts_the_cursor_and_esc_goes_back() {
    let mut b = with_shape("hipopotamo");
    let (saved, at) = (bytes(&mut b), middle(&mut b));
    click(&mut b, at, 1);
    assert!(b.app.object_selected());
    click(&mut b, at, 2);
    assert!(!b.app.object_selected() && !b.app.layout_dialog_open());
    let p = vw(&mut b).cursor_pos().unwrap();
    assert!(p.i > 2 && p.i < 8, "{p:?}");
    types(&mut b, "XY");
    let t = text(&mut b).unwrap();
    assert_eq!((t.len(), t.replace("XY", "").as_str()), (12, "hipopotamo"));
    // Another click in it goes on there, also far from its letters, and two take the word.
    click(&mut b, (at.0 - 40., at.1 + 20.), 1);
    assert!(!b.app.object_selected());
    assert_eq!(vw(&mut b).cursor_pos().unwrap().p, p.p);
    click(&mut b, at, 2);
    assert_eq!(vw(&mut b).copy(), t);
    key(&mut b, Key::Esc);
    assert!(b.app.object_selected());
    key(&mut b, Key::Esc);
    assert!(!b.app.object_selected());
    assert_ne!(vw(&mut b).cursor_pos().unwrap().p, p.p);
    undo(&mut b);
    assert!(bytes(&mut b) == saved);
}
#[test]
fn the_keys_go_in_too() {
    for how in ["enter", "f2", "typing"] {
        let mut b = with_shape("uno");
        let at = middle(&mut b);
        click(&mut b, at, 1);
        match how {
            "enter" => key(&mut b, Key::Enter),
            "f2" => key(&mut b, Key::F2),
            _ => {}
        }
        types(&mut b, "é");
        key(&mut b, Key::Enter);
        types(&mut b, "dos");
        assert_eq!(text(&mut b).as_deref(), Some("unoé\ndos"), "{how}");
        // A click out of it is for the rest.
        click(&mut b, (at.0, at.1 + 120.), 1);
        assert!(!b.app.object_selected());
        assert_eq!(vw(&mut b).shape_written_in(), None);
    }
}
#[test]
fn a_shape_without_text_gets_it_with_the_first_letter() {
    let mut b = with_drawing(&wsp(0, ""), 1_270_000);
    let (saved, at, version) = (bytes(&mut b), middle(&mut b), vw(&mut b).version());
    click(&mut b, at, 2);
    assert!(vw(&mut b).in_hollow_shape() && !b.app.layout_dialog_open());
    // The cursor is seen in the middle of the shape.
    let (page, c) = vw(&mut b).cursor().unwrap();
    let c = vw(&mut b).to_screen(page, c);
    assert!((c[0] - at.0).abs() < 1. && (c[1] + c[3] / 2. - at.1).abs() < 1., "{c:?} {at:?}");
    for k in [Key::Left, Key::Down, Key::End, Key::Backspace, Key::Delete] {
        key(&mut b, k);
        assert!(vw(&mut b).in_hollow_shape(), "{k:?}");
    }
    click(&mut b, at, 1);
    assert!(vw(&mut b).in_hollow_shape());
    // Bold waits for the letters.
    b.app.make(Action::Bold);
    assert!(vw(&mut b).appearance().bold);
    key(&mut b, Key::Esc);
    assert!(b.app.object_selected());
    assert!(vw(&mut b).version() == version && bytes(&mut b) == saved);
    key(&mut b, Key::Enter);
    b.app.make(Action::Bold);
    types(&mut b, "h");
    assert!(vw(&mut b).appearance().bold && vw(&mut b).shape_written_in().is_some());
    undo(&mut b);
    // All the letters go at once.
    click(&mut b, at, 2);
    types(&mut b, "hola");
    assert_eq!(text(&mut b).as_deref(), Some("hola"));
    undo(&mut b);
    assert_eq!(text(&mut b), None);
    assert!(vw(&mut b).version() == version && bytes(&mut b) == saved);
}
#[test]
fn it_can_be_pasted_in_and_aligned() {
    let mut b = with_drawing(&wsp(0, ""), 1_270_000);
    let at = middle(&mut b);
    click(&mut b, at, 2);
    b.app.paste("a\nb");
    b.paint();
    assert_eq!(text(&mut b).as_deref(), Some("a\nb"));
    undo(&mut b);
    click(&mut b, at, 2);
    b.app.make(Action::HAlign(2));
    b.paint();
    assert_eq!(vw(&mut b).appearance().align, 2);
    types(&mut b, "z");
    assert_eq!((text(&mut b).as_deref(), vw(&mut b).appearance().align), (Some("z"), 2));
}
#[test]
fn the_shape_of_a_group_that_is_under_the_mouse() {
    let one = "<wps:txbx><w:txbxContent><w:p><w:r><w:t>one</w:t></w:r></w:p></w:txbxContent></wps:txbx>";
    let g = format!("<wpg:wgp xmlns:wpg=\"http://schemas.microsoft.com/office/word/2010/wordprocessingGroup\"><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"2540000\" cy=\"1270000\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"2540000\" cy=\"1270000\"/></a:xfrm></wpg:grpSpPr>{}{}</wpg:wgp>", wsp(0, one), wsp(100, ""));
    let mut b = with_drawing(&g, 2_540_000);
    let c = vw(&mut b).object_places()[0];
    let y = c[1] + c[3] / 2.;
    let (left, right) = ((c[0] + c[2] / 4., y), (c[0] + c[2] * 0.75, y));
    click(&mut b, right, 2);
    assert!(vw(&mut b).in_hollow_shape());
    types(&mut b, "two");
    let p = vw(&mut b).cursor_pos().unwrap().p;
    // From one to the other with a click.
    click(&mut b, left, 1);
    assert!(!b.app.object_selected());
    let q = vw(&mut b).cursor_pos().unwrap().p;
    assert_ne!(p, q);
    let e = vw(&mut b).editor().unwrap();
    assert_eq!((e.paragraph(p).unwrap().text(), e.paragraph(q).unwrap().text()), ("two".into(), "one".into()));
    key(&mut b, Key::Esc);
    assert!(b.app.object_selected());
}
/// The text behind a shape does not take its clicks, and the arrows do not leave it.
#[test]
fn what_is_behind_is_not_touched() {
    let mut b = bench(&"behind ".repeat(150));
    let f = NewShape { kind: ShapeKind::Rectangle, fill: Some(0xFFFFFF), shape_outline: None, text: "in".into(), width: 200., height: 120., x: Some(100.), y: 10. };
    b.app.edit_word(|e, _| {
        let s = e.start();
        e.insert_shape((s, s), &f)
    });
    b.paint();
    let at = middle(&mut b);
    click(&mut b, at, 2);
    let p = vw(&mut b).cursor_pos().unwrap().p;
    click(&mut b, (at.0 - 50., at.1 + 40.), 1);
    assert_eq!(vw(&mut b).cursor_pos().unwrap().p, p);
    for (k, ctrl) in [(Key::Up, false), (Key::Down, false), (Key::Home, false), (Key::End, true), (Key::Home, true), (Key::Left, false)] {
        b.app.key(k, Mods { ctrl, ..Mods::default() }, None);
        assert_eq!(vw(&mut b).cursor_pos().unwrap().p, p, "{k:?}");
    }
    b.app.make(Action::All);
    assert_eq!(vw(&mut b).copy().trim(), "in");
}
/// A shape that is turned is straight as soon as it has a letter.
#[test]
fn turned_without_text() {
    let turned = wsp(0, "").replace("<a:xfrm>", "<a:xfrm rot=\"1800000\">");
    let mut b = with_drawing(&turned, 1_270_000);
    let at = middle(&mut b);
    click(&mut b, at, 2);
    assert!(vw(&mut b).in_hollow_shape());
    types(&mut b, "x");
    assert_eq!(vw(&mut b).pages[0].objects[0].turn, 0.);
    key(&mut b, Key::Esc);
    assert_eq!(vw(&mut b).pages[0].objects[0].turn, 30.);
    assert_eq!(text(&mut b).as_deref(), Some("x"));
}
