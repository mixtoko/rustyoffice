//! The text of a shape that is turned, from the interface.
use super::super::tests::Bench;
use super::tools_tests::{bench, vw};
use super::*;
use document::edit::{NewShape, ShapeKind, TextPos};

/// A line of text and, below, a box turned those degrees with its own.
fn turned(text: &str, degrees: f32) -> (Bench, ObjectView) {
    let mut b = bench("Body");
    let f = NewShape { kind: ShapeKind::TextBox, fill: None, shape_outline: Some((1., 0)), text: text.into(), width: 160., height: 60., x: Some(200.), y: 120. };
    b.app.edit_word(|e, _| {
        let s = e.start();
        e.insert_shape((s, s), &f)
    });
    b.paint();
    let v = vw(&mut b);
    let o = v.pages[0].objects[0].bbox;
    let c = v.to_screen(0, o);
    let o = v.object_at_point(c[0] + c[2] / 2., c[1] + c[3] / 2.).unwrap();
    b.app.edit_word(|e, s| e.turn_object(s, o.id, degrees));
    b.paint();
    let o = vw(&mut b).object_now(o).unwrap();
    assert_eq!(o.turn, degrees);
    (b, o)
}
/// The paragraph of the box, and its first text on the page.
fn inside(b: &mut Bench) -> (u32, layout::PageText) {
    let v = vw(b);
    let t = v.pages[0].texts.iter().find(|t| v.editor().unwrap().box_of(t.source.p) != 0).unwrap().clone();
    (t.source.p, t)
}
/// Where a point of the page is in the window.
fn on_screen(b: &mut Bench, (x, y): (f32, f32)) -> (f32, f32) {
    let c = vw(b).to_screen(0, [x, y, 0., 0.]);
    (c[0], c[1])
}

/// Each letter is found where it is seen, and nowhere else.
#[test]
fn letters_are_found_where_they_are_seen() {
    for degrees in [30., 90., 200.] {
        let (mut b, _) = turned("hipopotamo", degrees);
        let (p, t) = inside(&mut b);
        assert_eq!(t.angle.degrees(), degrees);
        for i in [0, 3, 7] {
            let (x0, x1) = (t.shape.x_of(i) * t.size, t.shape.x_of(i + 1) * t.size);
            let at = on_screen(&mut b, t.at(x0 + (x1 - x0) * 0.2));
            let v = vw(&mut b);
            assert!(v.over_text(at.0, at.1));
            v.press(at.0, at.1, false, 1);
            assert_eq!(v.cursor_pos(), Some(TextPos { p, i: i as u32 }), "{degrees} {i}");
        }
        // Where it would be if it were level there is nothing of it.
        let level = on_screen(&mut b, (t.x + 1., t.y + t.h / 2.));
        assert!(!vw(&mut b).over_text(level.0, level.1));
    }
}
/// A press and a release there, with what is painted after.
fn click(b: &mut Bench, at: (f32, f32), times: u32) {
    b.app.move_to(at.0, at.1);
    b.app.press(at.0, at.1, Mods::default(), times);
    b.app.release(at.0, at.1);
    b.paint();
}
fn put_cursor(b: &mut Bench, p: u32, i: u32) {
    let d = TextPos { p, i };
    vw(b).cursor_at(d);
    b.paint();
}
fn bytes(b: &mut Bench) -> Vec<u8> {
    vw(b).with_editor_mut(|e| e.bytes().unwrap()).unwrap()
}
/// The degrees of the text of the box and of its frame.
fn seen(b: &mut Bench) -> (f32, f32) {
    (inside(b).1.angle.degrees(), vw(b).pages[0].objects[0].turn)
}

/// The shape is straight while it is written in, and turned when it is left; nothing of it is a change.
#[test]
fn it_is_straight_while_it_is_written_in() {
    let (mut b, o) = turned("hipopotamo", 30.);
    let (p, _) = inside(&mut b);
    let out = vw(&mut b).editor().unwrap().start().p;
    let (version, saved) = (vw(&mut b).version(), bytes(&mut b));
    let before = format!("{:?}", vw(&mut b).pages);
    put_cursor(&mut b, p, 3);
    assert_eq!(seen(&mut b), (0., 0.));
    assert_eq!(vw(&mut b).cursor_pos(), Some(TextPos { p, i: 3 }));
    // The cursor is on the level letters.
    let t = inside(&mut b).1;
    assert!(t.x > o.bbox[0] && t.x < o.bbox[0] + 20. && t.y < o.bbox[1] + 20.);
    let at = (t.x + t.shape.x_of(3) * t.size, t.y);
    let c = vw(&mut b).cursor_box().unwrap();
    assert!((c[0] - at.0).abs() < 2. && (c[1] - at.1).abs() < 3., "{c:?} {at:?}");
    assert!(vw(&mut b).version() == version && bytes(&mut b) == saved);
    // What is written, with another paragraph, stays straight.
    b.app.edit_word(|e, s| e.write(s, "x", &[]));
    b.app.edit_word(|e, s| e.split(s));
    b.app.edit_word(|e, s| e.write(s, "y", &[]));
    b.paint();
    assert_eq!(seen(&mut b), (0., 0.));
    // Left, it is as it would be read.
    put_cursor(&mut b, out, 0);
    assert_eq!(seen(&mut b), (30., 30.));
    let v = vw(&mut b);
    assert!(v.pages[0].texts.iter().filter(|t| t.angle.degrees() == 30.).count() >= 2);
    let fresh = layout::layout_editable(&v.editor().unwrap().doc, &mut Fonts::default()).0;
    assert_eq!(format!("{:?}", v.pages), format!("{fresh:?}"));
    for _ in 0..3 {
        b.app.edit_word(|e, s| Ok(e.undo(false).unwrap_or(s)));
    }
    put_cursor(&mut b, out, 0);
    assert_eq!(format!("{:?}", vw(&mut b).pages), before);
    // Chosen, it is turned, to turn it more.
    put_cursor(&mut b, p, 3);
    let id = o.id;
    b.app.choose_object(id);
    b.paint();
    assert_eq!(seen(&mut b), (30., 30.));
}
/// A double click takes the word under the mouse, though the shape has moved from there.
#[test]
fn a_double_click_takes_the_word_that_was_seen() {
    let (mut b, _) = turned("hipopotamo", 90.);
    let (p, t) = inside(&mut b);
    let at = on_screen(&mut b, t.at(t.w / 2.));
    let v = vw(&mut b);
    v.press(at.0, at.1, false, 1);
    b.paint();
    assert_eq!(seen(&mut b), (0., 0.));
    let v = vw(&mut b);
    v.press(at.0, at.1, false, 2);
    assert_eq!(v.copy().trim(), "hipopotamo");
    // With the window: outside, the shape is left.
    let body = vw(&mut b).pages[0].texts.iter().find(|t| &*t.shape.text == "Body").unwrap().clone();
    let out = on_screen(&mut b, (body.x + 5., body.y + body.h / 2.));
    click(&mut b, out, 1);
    assert_ne!(vw(&mut b).cursor_pos().unwrap().p, p);
    assert_eq!(seen(&mut b), (90., 90.));
}
/// What is found in it stays marked where it is, and what is printed is turned.
#[test]
fn found_and_printed() {
    let (mut b, _) = turned("hipopotamo", 30.);
    let (p, _) = inside(&mut b);
    put_cursor(&mut b, p, 0);
    vw(&mut b).as_printed(&mut Fonts::default());
    assert_eq!(seen(&mut b), (30., 30.));
    let turned = format!("{:?}", vw(&mut b).pages);
    b.paint();
    assert_eq!(seen(&mut b), (0., 0.));
    let job = b.app.basic_job(paper::Target::File("a.pdf".into())).unwrap();
    let paper::Origin::Pages(pages, _) = &job.origin else { panic!() };
    assert_eq!(format!("{:?}", pages.ready().unwrap()), turned);
}
/// A box that was drawn higher than its text is written with that height, or other programs shrink it to the
/// text; once the text fills it, it is one that grows. Here it always is.
#[test]
fn a_drawn_box_is_saved_as_high_as_it_is_seen() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.app.prepare_word().unwrap();
    let f = NewShape { kind: ShapeKind::TextBox, fill: None, shape_outline: None, text: "uno".into(), width: 120., height: 60., x: Some(0.), y: 0. };
    b.app.edit_word(|e, s| e.insert_shape(s, &f));
    b.paint();
    let xml = |b: &mut Bench| String::from_utf8(vw(b).document_bytes()).unwrap();
    let fit = |x: &str| (x.contains("<a:noAutofit"), x.contains("<a:spAutoFit"));
    let x = xml(&mut b);
    assert!(fit(&x) == (true, false), "{x}");
    // The mark is not an empty extension, that Word does not take as valid.
    assert!(x.contains(&format!("<a:ext uri=\"{0}\"><ro:grows xmlns:ro=\"{0}\"/></a:ext>", ooxml::GROWS)), "{x}");
    let grows = |b: &mut Bench| {
        let v = vw(b);
        let e = v.editor().unwrap();
        let o = v.pages[0].objects[0].source;
        e.object_info(e.object_at(TextPos { p: o.p, i: o.begin }).unwrap()).unwrap().grows
    };
    assert_eq!(grows(&mut b), Some(true));
    // Opened again it goes on growing.
    let file = vw(&mut b).bytes().unwrap();
    let mut b = Bench::new();
    b.open("box.docx", &file);
    b.app.prepare_word().unwrap();
    b.paint();
    assert_eq!(grows(&mut b), Some(true));
    let p = vw(&mut b).pages[0].texts.iter().find(|t| &*t.shape.text == "uno").unwrap().source.p;
    b.app.edit_word(|e, _| {
        let s = TextPos { p, i: 0 };
        e.write((s, s), "uno\ndos\ntres\ncuatro\ncinco\nseis\n", &[])
    });
    b.paint();
    assert!(vw(&mut b).pages[0].objects[0].bbox[3] > 70.);
    let x = xml(&mut b);
    assert!(fit(&x) == (false, true), "{x}");
}
