use super::super::super::tests::Bench;
use super::*;
use ::image::{Rgba, RgbaImage};

fn png() -> Vec<u8> {
    render::image_write::png_of(&RgbaImage::from_fn(60, 30, |x, _| Rgba(if x < 30 { [0, 0, 200, 255] } else { [200, 0, 0, 255] })).into()).unwrap()
}
/// The colour at the left and at the right of the picture.
fn seen(b: &[u8]) -> [[u8; 4]; 2] {
    let im = render::image_read::decode(b).unwrap().into_rgba8();
    [im.get_pixel(5, 15).0, im.get_pixel(55, 15).0]
}
const AS_IT_WAS: [[u8; 4]; 2] = [[0, 0, 200, 255], [200, 0, 0, 255]];
const NEGATIVE: [[u8; 4]; 2] = [[255, 255, 55, 255], [55, 255, 255, 255]];

fn to_negative(b: &mut Bench) {
    b.app.make(Action::Shared(Cmd::Filter));
    b.paint();
    assert!(b.app.dialog.is_some(), "{:?}", b.app.tabs[0].note);
    b.app.dialog_action(Act::Choose(WHICH, 4));
    let d = b.app.dialog.as_mut().unwrap();
    d.set(MUCH, "0");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_some(), "nothing of it is no effect");
    b.app.dialog.as_mut().unwrap().set(MUCH, "100 %");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none() && b.app.shared.board.is_none());
    b.paint();
}

#[test]
fn a_picture_of_a_slide() {
    let mut b = Bench::new();
    b.app.new_presentation();
    let v = b.app.slides().unwrap();
    let id = v.editor.as_mut().unwrap().insert_image(0, png(), "png", 60, 30).unwrap();
    v.sel = vec![id];
    b.paint();
    let data = |b: &mut Bench| b.app.slides().unwrap().editor.as_mut().unwrap().image_data(0, id).unwrap().0;
    to_negative(&mut b);
    assert_eq!(seen(&data(&mut b)), NEGATIVE);
    b.app.make(Action::Undo);
    assert_eq!(seen(&data(&mut b)), AS_IT_WAS);
}
#[test]
fn a_picture_of_a_text_keeps_its_box_and_its_crop() {
    let mut b = Bench::new();
    b.app.new_document();
    b.paint();
    b.type_text("x");
    let mut id = None;
    b.app.edit_word(|e, s| {
        let s = e.insert_picture(s, png(), None, "png", 60, 30)?;
        id = e.object_at(document::edit::TextPos { p: s.1.p, i: s.1.i - 1 });
        Ok(s)
    });
    let id = id.unwrap();
    b.app.choose_object(id);
    b.paint();
    let info = |b: &mut Bench| b.app.vw_layout().unwrap().with_editor(|e| e.object_info(id)).flatten().unwrap();
    let data = |b: &mut Bench| b.app.vw_layout().unwrap().with_editor_mut(|e| e.image_data(id)).flatten().unwrap().0;
    let old = info(&mut b);
    to_negative(&mut b);
    assert_eq!(seen(&data(&mut b)), NEGATIVE);
    let new = info(&mut b);
    assert_eq!((new.width, new.height, new.clip), (old.width, old.height, old.clip));
    b.app.make(Action::Undo);
    assert_eq!(seen(&data(&mut b)), AS_IT_WAS);
}
#[test]
fn a_picture_of_a_sheet_keeps_its_box_and_its_crop() {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.paint();
    b.app.edit(|e, v| {
        let k = e.insert_picture(&mut v.workbook, 0, (1, 1), png(), None, "png", (60, 30))?;
        let ::spreadsheet::Content::Image(mut p) = v.workbook.sheets[0].objects[k].content.clone() else { panic!() };
        p.crop = [0.25, 0., 0., 0.];
        e.set_picture(&mut v.workbook, 0, k, &p)
    });
    b.app.choose_picture(0);
    b.paint();
    let look = |b: &mut Bench| {
        let h = b.app.sheet_view().unwrap().workbook.sheets[0].clone();
        let ::spreadsheet::Content::Image(p) = &h.objects[0].content else { panic!() };
        (seen(&p.data), p.crop, ::spreadsheet::objects::bbox(&h, &h.objects[0].anchor))
    };
    let old = look(&mut b);
    assert_eq!(old.0, AS_IT_WAS);
    to_negative(&mut b);
    assert_eq!(look(&mut b), (NEGATIVE, old.1, old.2));
    assert_eq!(b.app.sheet_view().unwrap().selected, Some(0));
    b.app.make(Action::Undo);
    assert_eq!(look(&mut b), old);
}
