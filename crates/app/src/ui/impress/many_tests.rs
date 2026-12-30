//! What is done to many shapes at once leaves each one as doing it to a few.
use super::*;
use crate::ui::dialog::Act;
use crate::ui::tests::Bench;

thread_local! {
    /// Shapes laid out by themselves, each of which goes over all of the slide.
    pub(super) static ALONE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn slides(b: &mut Bench) -> &mut SlidesView {
    let i = b.app.current;
    match &mut b.app.tabs[i].view {
        View::Slides(v) => v,
        _ => panic!("not slides"),
    }
}

#[test]
fn many_text_boxes_grow_with_their_letters() {
    let mut e = Editor::blank();
    for k in 0..24 {
        let id = e.insert_text_box(0, [20. + (k % 6) as f32 * 110., 20. + (k / 6) as f32 * 90., 100., 30.]).unwrap();
        let text = "Some words that need more lines when they are bigger. ".repeat(1 + k % 3);
        e.write(0, id, 0, BodyPos::default(), BodyPos::default(), &text, &[]).unwrap();
    }
    let file = e.bytes().unwrap();
    // The size of all of them together, and of a few each time.
    let make = |some: usize| {
        let mut b = Bench::new();
        b.open("t.pptx", &file);
        b.app.prepare_slides().unwrap();
        b.paint();
        let all: Vec<u32> = slides(&mut b).shapes().iter().filter(|s| s.placeholder.is_none()).map(|s| s.id).collect();
        assert_eq!(all.len(), 24);
        for _ in 0..3 {
            for part in all.chunks(some) {
                slides(&mut b).sel = part.to_vec();
                b.app.make(Action::Size(1));
                b.paint();
            }
        }
        let v = slides(&mut b);
        let boxes: Vec<_> = v.shapes().iter().map(|s| (s.id, s.bbox)).collect();
        let steps = v.editor.as_ref().unwrap().undo_steps();
        let mut q = ooxml::Package::from_bytes(v.bytes().unwrap()).unwrap();
        (boxes, String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap(), steps)
    };
    let n = ALONE.get();
    let together = make(24);
    assert_eq!(ALONE.get(), n);
    let few = make(4);
    assert!(ALONE.get() > n);
    assert!(together.0.iter().skip(2).any(|s| s.1[3] > 60.), "{:?}", together.0);
    assert_eq!(together.0, few.0);
    assert_eq!(together.1, few.1);
    assert_eq!((together.2, few.2), (3, 18));
}

#[test]
fn groups_are_undone_beside_what_is_not_one() {
    let mut e = Editor::blank();
    let v: Vec<(u32, [f32; 4])> = (0..5).map(|k| [20. + k as f32 * 60., 20., 40., 40.]).map(|c| (e.insert_shape(0, 0, c).unwrap(), c)).collect();
    e.group_shapes(0, &v[..2]).unwrap();
    e.group_shapes(0, &v[2..4]).unwrap();
    let mut b = Bench::new();
    b.open("t.pptx", &e.bytes().unwrap());
    b.app.prepare_slides().unwrap();
    b.paint();
    let v = slides(&mut b);
    let all: Vec<u32> = v.shapes().iter().filter(|s| s.placeholder.is_none()).map(|s| s.id).collect();
    assert_eq!(all.len(), 3);
    v.sel = all;
    let steps = v.editor.as_ref().unwrap().undo_steps();
    b.app.make(Action::Impress(Op::Ungroup));
    b.paint();
    let v = slides(&mut b);
    assert_eq!((v.sel.len(), v.editor.as_ref().unwrap().undo_steps()), (5, steps + 1));
}

/// The title of a new presentation has no place of its own: mirroring it did nothing.
#[test]
fn one_in_the_place_of_its_layout_is_mirrored() {
    for across in [true, false] {
        let mut b = Bench::new();
        b.open("t.pptx", &Editor::blank().bytes().unwrap());
        b.app.prepare_slides().unwrap();
        b.paint();
        let title = slides(&mut b).shapes()[0].id;
        let place = slides(&mut b).shapes()[0].bbox;
        slides(&mut b).sel = vec![title];
        b.app.make(Action::Impress(Op::Drawing(OpD::Flip(across))));
        let (now, _, h, v) = slides(&mut b).editor.as_mut().unwrap().site_of(0, title).expect("its own place");
        assert_eq!((h, v), (across, !across));
        assert!((0..4).all(|k| (now[k] - place[k]).abs() < 0.1), "{now:?} {place:?}");
    }
}

/// The first slide after changing a text box and a shape written on its colour: those of each part at once.
fn dressed(parts: &[&[usize]], open: Action, change: &dyn Fn(&mut Bench)) -> String {
    let mut e = Editor::blank();
    let v = [e.insert_text_box(0, [20., 20., 100., 30.]).unwrap(), e.insert_shape(0, 0, [140., 20., 100., 60.]).unwrap()];
    for id in v {
        e.write(0, id, 0, BodyPos::default(), BodyPos::default(), "words", &[]).unwrap();
    }
    let mut b = Bench::new();
    b.open("t.pptx", &e.bytes().unwrap());
    b.app.prepare_slides().unwrap();
    b.paint();
    let all: Vec<u32> = slides(&mut b).shapes().iter().filter(|s| s.placeholder.is_none()).map(|s| s.id).collect();
    assert_eq!(all.len(), 2);
    for part in parts {
        slides(&mut b).sel = part.iter().map(|k| all[*k]).collect();
        b.paint();
        b.app.make(open);
        b.paint();
        assert!(b.app.dialog.is_some(), "{part:?} {all:?} {:?}", b.app.tabs[0].note);
        change(&mut b);
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
    }
    let mut q = ooxml::Package::from_bytes(slides(&mut b).bytes().unwrap()).unwrap();
    String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap().to_vec()).unwrap()
}
/// All at once is as one by one, whichever is the first. What it leaves.
fn as_one_by_one(open: Action, change: &dyn Fn(&mut Bench)) -> String {
    let one_by_one = dressed(&[&[0], &[1]], open, change);
    assert_eq!(dressed(&[&[0, 1]], open, change), one_by_one);
    assert_eq!(dressed(&[&[1, 0]], open, change), one_by_one);
    one_by_one
}

/// Letters that are faded or hollow say their colour: each shape says its own.
#[test]
fn letters_of_several_shapes_are_faded_in_their_colours() {
    use crate::ui::dialog::{letters, Open};
    let open = Action::Dialog(Act::Open(Open::Letters));
    let x = as_one_by_one(open, &|b| b.app.dialog.as_mut().unwrap().set(letters::SEEN_THROUGH, "40"));
    assert!(x.contains("<a:alpha val=\"60000\"/>"), "{x}");
}
#[test]
fn letters_of_several_shapes_are_hollow_in_their_colours() {
    use crate::ui::dialog::{letters, Open};
    let open = Action::Dialog(Act::Open(Open::Letters));
    let x = as_one_by_one(open, &|b| b.app.dialog_action(Act::Toggle(letters::OUTLINE)));
    let hollow = x.split("<a:r><a:rPr").skip(1).filter(|r| r.split("</a:rPr>").next().unwrap().contains("<a:ln")).count();
    assert_eq!(hollow, 2, "{x}");
}

/// A bullet that stops being as the text begins as it was: with the colour of the text of its shape.
#[test]
fn bullets_of_several_shapes_have_the_colour_of_their_text() {
    let x = as_one_by_one(super::objects::obj(super::objects::OpO::Paragraph), &|b| {
        b.app.dialog_action(Act::Choose(super::paragraph::LIST, 1));
        b.app.dialog_action(Act::Toggle(super::paragraph::AS_TEXT));
    });
    assert_eq!(x.matches("<a:buClr>").count(), 2, "{x}");
}

/// A picture cannot lean: the shape beside it does, and it is said.
#[test]
fn those_that_can_lean_do_it() {
    let mut e = Editor::blank();
    e.insert_shape(0, 0, [140., 120., 100., 60.]).unwrap();
    let mut b = Bench::new();
    let png = crate::clip::encode_png(&image::RgbaImage::from_pixel(4, 3, image::Rgba([1, 2, 3, 255]))).unwrap();
    e.insert_image(0, png, "png", 100, 50).unwrap();
    b.open("t.pptx", &e.bytes().unwrap());
    b.app.prepare_slides().unwrap();
    b.paint();
    let [id, p] = slides(&mut b).shapes().iter().filter(|s| s.placeholder.is_none()).map(|s| s.id).collect::<Vec<_>>()[..] else { panic!("not two") };
    let wide = |b: &mut Bench, id: u32| slides(b).shape(id).unwrap().bbox[2];
    let was = (wide(&mut b, id), wide(&mut b, p));
    slides(&mut b).sel = vec![p, id];
    b.app.make(super::curve_edit::curve(super::curve_edit::CurveCmd::Slant));
    b.app.dialog.as_mut().unwrap().set(super::shape_tools::ACROSS, "45");
    b.app.dialog_action(Act::Accept);
    b.paint();
    assert!(wide(&mut b, id) > was.0 + 50. && wide(&mut b, p) == was.1);
    assert!(b.app.tabs[0].note.is_some());
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(wide(&mut b, id), was.0);
}

/// Typing in the title is seen at once where the slide says what it is called.
#[test]
fn a_field_with_the_title_follows_what_is_typed() {
    let mut e = Editor::blank();
    let title = e.draw(0, &mut Fonts::default()).unwrap().1.remove(0);
    let id = e.insert_text_box(0, [100., 400., 600., 50.]).unwrap();
    let zero = BodyPos::default();
    e.insert_field(0, id, 0, zero, zero, presentation::edit::TextField::Title, &[]).unwrap();
    let mut b = Bench::new();
    b.open("t.pptx", &e.bytes().unwrap());
    b.app.prepare_slides().unwrap();
    b.paint();
    slides(&mut b).sel = vec![title.id];
    for t in ["H", "ello"] {
        b.type_text(t);
        b.paint();
    }
    assert_eq!(slides(&mut b).sheet.as_ref().unwrap().page.text().matches("Hello").count(), 2);
}
