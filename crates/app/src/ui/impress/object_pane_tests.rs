use super::super::objects::obj;
use super::*;
use crate::ui::tests::Bench;

fn run(b: &mut Bench, c: ObjectCmd) {
    b.app.make(object(c));
    b.paint();
}
/// A blank slide with that many squares, one next to the other.
fn squares(n: u32) -> (Bench, Vec<u32>) {
    let mut b = Bench::new();
    b.app.new_drawing();
    b.paint();
    let mut ids = vec![];
    b.app.with_slides(|v, _| {
        for k in 0..n {
            ids.push(v.editor.as_mut().unwrap().insert_shape(v.current, 0, [50. + 100. * k as f32, 50., 80., 60.])?);
        }
        Ok(())
    });
    b.paint();
    (b, ids)
}
fn choose(b: &mut Bench, ids: &[u32]) {
    let v = b.app.slides().unwrap();
    v.leave_text();
    v.sel = ids.to_vec();
    b.paint();
}
fn seen(b: &mut Bench) -> Vec<u32> {
    b.app.slides().unwrap().shapes().iter().map(|f| f.id).collect()
}

#[test]
fn the_list_chooses_hides_and_orders() {
    let (mut b, ids) = squares(3);
    let wide = b.app.content[2];
    run(&mut b, ObjectCmd::Pane);
    assert_eq!(b.app.content[2], wide - PANEL_WIDTH);
    assert_eq!(b.app.listed().iter().map(|x| x.id).collect::<Vec<_>>(), [ids[2], ids[1], ids[0]]);
    run(&mut b, ObjectCmd::Pick(ids[0]));
    assert_eq!(b.app.slides().unwrap().sel, [ids[0]]);
    b.app.mods.ctrl = true;
    run(&mut b, ObjectCmd::Pick(ids[2]));
    assert_eq!(b.app.slides().unwrap().sel, [ids[0], ids[2]]);
    run(&mut b, ObjectCmd::Pick(ids[0]));
    b.app.mods.ctrl = false;
    assert_eq!(b.app.slides().unwrap().sel, [ids[2]]);
    // Hidden, it is only in the list, and one step brings it back.
    run(&mut b, ObjectCmd::Eye(ids[2]));
    assert_eq!(seen(&mut b), ids[..2]);
    assert!(b.app.slides().unwrap().sel.is_empty() && b.app.listed()[0].hidden);
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(seen(&mut b), ids);
    run(&mut b, ObjectCmd::All(false));
    assert!(seen(&mut b).is_empty());
    run(&mut b, ObjectCmd::All(true));
    assert_eq!(seen(&mut b), ids);
    // Nothing to do is not a step.
    let before = b.app.slides().unwrap().editor.as_ref().unwrap().version(0);
    run(&mut b, ObjectCmd::All(true));
    assert_eq!(b.app.slides().unwrap().editor.as_ref().unwrap().version(0), before);
    // The wheel does not go past the end, and the panel goes away.
    b.app.mouse = (b.app.content[0] + b.app.content[2] + 60., 300.);
    assert!(b.app.objects_wheel(400.));
    b.paint();
    run(&mut b, ObjectCmd::Pane);
    assert_eq!(b.app.content[2], wide);
}
#[test]
fn a_picture_of_them_in_their_place() {
    let (mut b, ids) = squares(3);
    b.app.with_slides(|v, _| v.editor.as_mut().unwrap().write(0, ids[0], 0, Default::default(), Default::default(), "Said by it", &[]).map(|_| ()));
    choose(&mut b, &ids[..2]);
    run(&mut b, ObjectCmd::ToPicture);
    let v = b.app.slides().unwrap();
    let s = v.shapes();
    // Under the one that was over them.
    assert!(s.len() == 2 && s[1].id == ids[2] && v.sel == [s[0].id]);
    let [x, y, w, h] = s[0].bbox;
    assert!((x + w / 2. - 140.).abs() < 1. && (y + h / 2. - 80.).abs() < 1. && w > 180. && w < 200., "{:?}", s[0].bbox);
    let id = s[0].id;
    assert_eq!(v.editor.as_mut().unwrap().labels(0, id).unwrap()[2], "Said by it");
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(seen(&mut b), ids);
}
#[test]
fn texts_in_one_and_another_shape() {
    let (mut b, ids) = squares(2);
    choose(&mut b, &ids);
    run(&mut b, ObjectCmd::ChangeShape);
    let d = b.app.dialog.as_mut().unwrap();
    d.set(shape_search::SEARCH, crate::lang::tr("Corazón"));
    b.paint();
    b.app.dialog_action(crate::ui::dialog::Act::Accept);
    b.paint();
    assert!(b.app.dialog.is_none());
    assert_eq!(seen(&mut b), ids, "they are the same ones");
    run(&mut b, ObjectCmd::JoinTexts);
    assert_eq!(seen(&mut b).len(), 1);
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(seen(&mut b), ids);
}
#[test]
fn the_animation_of_one_in_others() {
    let (mut b, ids) = squares(3);
    choose(&mut b, &ids[..1]);
    run(&mut b, ObjectCmd::CopyAnimation);
    choose(&mut b, &ids[1..]);
    let before = b.app.slides().unwrap().editor.as_ref().unwrap().version(0);
    run(&mut b, ObjectCmd::PasteAnimation);
    assert_eq!(b.app.slides().unwrap().editor.as_ref().unwrap().version(0), before, "there is nothing to paste");
    choose(&mut b, &ids[..1]);
    b.app.make(Action::Impress(Op::Effect(1, false)));
    run(&mut b, ObjectCmd::CopyAnimation);
    choose(&mut b, &ids[1..]);
    run(&mut b, ObjectCmd::PasteAnimation);
    let of = |b: &mut Bench| b.app.slides().unwrap().visible_effects().iter().map(|x| x.0).collect::<Vec<_>>();
    assert_eq!(of(&mut b), ids);
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(of(&mut b).len(), 1);
}
#[test]
fn its_shortcut_and_no_changes_by_looking() {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.make(obj(objects::OpO::Object(ObjectCmd::Pane)));
    b.paint();
    assert!(!b.app.listed().is_empty());
    assert!(!b.app.slides().unwrap().editor.as_ref().unwrap().can().0, "nothing to undo");
    // Its key, with nothing chosen and while writing.
    let alt = Mods { alt: true, ..Default::default() };
    b.app.key(Key::F10, alt, None);
    b.paint();
    assert!(!b.app.has_object_pane());
    let v = b.app.slides().unwrap();
    let f = v.shapes().iter().find(|f| f.text.is_some()).unwrap();
    let (id, [x, y, w, h]) = (f.id, f.bbox);
    let (x, y) = v.to_screen(None, (x + w / 2., y + h / 2.));
    for _ in 0..2 {
        b.click(x, y);
        b.paint();
    }
    assert!(b.app.slides().unwrap().text.as_ref().is_some_and(|t| t.shape == id), "it is being written");
    for on in [true, false] {
        b.app.key(Key::F10, alt, None);
        b.paint();
        assert_eq!(b.app.has_object_pane(), on);
    }
}
/// A long text that was made smaller to fit does so again in another outline, and with another text before it.
#[test]
fn what_is_joined_or_has_another_outline_fits_again() {
    for change in [true, false] {
        let mut b = Bench::new();
        b.open("t.pptx", &presentation::edit::Editor::blank().bytes().unwrap());
        b.app.prepare_slides().unwrap();
        b.paint();
        let ids = seen(&mut b);
        b.app.with_slides(|v, f| {
            for (id, text) in ids.iter().zip(["The title".to_string(), vec!["Several words for a line of the text"; if change { 5 } else { 20 }].join("\n")]) {
                let s = v.shapes().iter().find(|s| s.id == *id).unwrap().text.as_ref().unwrap().body;
                let e = v.editor.as_mut().unwrap();
                e.write(0, *id, s, Default::default(), Default::default(), &text, &[])?;
                e.refit(0, *id, f)?;
            }
            Ok(())
        });
        b.paint();
        if change {
            choose(&mut b, &ids[1..]);
            run(&mut b, ObjectCmd::ChangeShape);
            b.app.dialog.as_mut().unwrap().set(shape_search::SEARCH, crate::lang::tr("Elipse"));
            b.paint();
            b.app.dialog_action(crate::ui::dialog::Act::Accept);
        } else {
            choose(&mut b, &ids);
            run(&mut b, ObjectCmd::JoinTexts);
        }
        b.paint();
        let t = b.app.slides().unwrap().shapes().last().unwrap().text.clone().unwrap();
        assert!(t.height <= t.bbox[3] + 0.5 && t.scale < 1., "{change}: {} {:?} {}", t.height, t.bbox, t.scale);
        b.app.make(Action::Undo);
        b.paint();
        assert_eq!(seen(&mut b), ids);
    }
}
