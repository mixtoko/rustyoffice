use super::*;
use crate::ui::dialog::Act;
use crate::ui::picker;
use crate::ui::tests::Bench;
use super::super::object_pane::{object, ObjectCmd};

fn drop_to(to: DropTo) -> Action {
    object(ObjectCmd::Dropper(to))
}

/// Two squares, the first one of a colour of its own, the second chosen.
fn two(make: fn(&mut App)) -> (Bench, Vec<u32>) {
    let mut b = Bench::new();
    make(&mut b.app);
    b.paint();
    let mut ids = vec![];
    b.app.with_slides(|v, _| {
        let e = v.editor.as_mut().unwrap();
        for k in 0..2 {
            ids.push(e.insert_shape(v.current, 0, [50. + 100. * k as f32, 50., 80., 60.])?);
        }
        e.set_color(v.current, &ids[..1], false, Some(0x12AB34))
    });
    b.app.slides().unwrap().sel = vec![ids[1]];
    b.paint();
    (b, ids)
}
fn at(b: &mut Bench, p: (f32, f32)) -> (f32, f32) {
    b.app.slides().unwrap().to_screen(None, p)
}
fn xml(b: &mut Bench) -> String {
    let bytes = b.app.slides().unwrap().editor.as_mut().unwrap().bytes().unwrap();
    String::from_utf8(ooxml::Package::from_bytes(bytes).unwrap().part("ppt/slides/slide1.xml").unwrap().to_vec()).unwrap()
}

#[test]
fn takes_a_colour_for_area_and_outline() {
    for make in [App::new_drawing as fn(&mut App), App::new_presentation] {
        let (mut b, ids) = two(make);
        b.app.make(drop_to(DropTo::Fill));
        let (x, y) = at(&mut b, (90., 80.));
        assert_eq!(b.app.move_to(x, y), (true, Cursor::Crosshair));
        b.paint();
        // What it would take is seen beside the mouse.
        assert_eq!(b.pixel(x as usize + 40, y as usize + 35) & 0xFFFFFF, 0x12AB34);
        b.click(x, y);
        b.paint();
        assert!(b.app.dropper.is_none());
        assert_eq!(b.app.slides().unwrap().sel, ids[1..]);
        assert_eq!(xml(&mut b).matches("12AB34").count(), 2);
        assert_eq!(b.app.picker_recent()[0], 0x12AB34);
        // One step to undo it.
        b.app.make(Action::Undo);
        assert_eq!(xml(&mut b).matches("12AB34").count(), 1);
        b.app.slides().unwrap().sel = vec![ids[1]];
        b.app.make(drop_to(DropTo::Outline));
        b.click(x, y);
        let s = xml(&mut b);
        let line = &s[s.rfind("<a:ln>").or(s.rfind("<a:ln ")).unwrap()..];
        assert!(line.contains("12AB34") && s.matches("12AB34").count() == 2, "{line}");
    }
}
#[test]
fn letters_being_written_keep_what_was_chosen() {
    let (mut b, ids) = two(App::new_drawing);
    b.app.with_slides(|v, _| v.editor.as_mut().unwrap().write(0, ids[1], 0, Default::default(), Default::default(), "one two", &[]).map(|_| ()));
    let v = b.app.slides().unwrap();
    v.write_to(ids[1], None, BodyPos { p: 0, i: 3 });
    v.text.as_mut().unwrap().anchor = BodyPos { p: 0, i: 0 };
    v.text.as_mut().unwrap().cur = BodyPos { p: 0, i: 3 };
    b.paint();
    b.action(Action::MenuColor(false));
    b.paint();
    assert!(b.app.picker.open.is_some());
    assert!(b.app.areas.iter().any(|z| z.1 == Action::Picker(picker::Op::Dropper)));
    b.app.make(Action::Picker(picker::Op::Dropper));
    let (x, y) = at(&mut b, (90., 80.));
    b.click(x, y);
    b.paint();
    assert!(b.app.slides().unwrap().text.is_some());
    let s = xml(&mut b);
    let (one, two) = (s.find(">one<").unwrap(), s.find("> two<").unwrap());
    let c = s.rfind("12AB34").unwrap();
    assert!(c < one && one < two && s.matches("12AB34").count() == 2, "{s}");
}
#[test]
fn given_up_nothing_changes() {
    let (mut b, _) = two(App::new_drawing);
    let before = xml(&mut b);
    b.app.make(drop_to(DropTo::Fill));
    b.key(Key::Esc, false);
    assert!(b.app.dropper.is_none());
    b.app.make(drop_to(DropTo::Fill));
    b.click(3., 300.);
    assert!(b.app.dropper.is_none());
    assert_eq!(xml(&mut b), before);
    b.app.slides().unwrap().sel.clear();
    b.app.make(drop_to(DropTo::Fill));
    assert!(b.app.dropper.is_none(), "for nothing");
}
#[test]
fn a_dialog_waits_for_it() {
    let (mut b, _) = two(App::new_drawing);
    b.app.make(Action::Impress(Op::Drawing(OpD::Tool(DrawCmd::LineDialog))));
    b.paint();
    let i = b.app.areas.iter().find_map(|z| if let Action::Dialog(Act::Palette(i)) = z.1 { Some(i) } else { None }).unwrap();
    for take in [false, true] {
        b.app.make(Action::Dialog(Act::Palette(i)));
        b.paint();
        b.app.make(Action::Picker(picker::Op::Dropper));
        b.paint();
        assert!(b.app.dialog.is_none() && b.app.dropper.is_some());
        let (x, y) = at(&mut b, (90., 80.));
        b.app.move_to(x, y);
        if take {
            b.key(Key::Enter, false);
        } else {
            b.key(Key::Esc, false);
        }
        assert!(b.app.dialog.is_some() && b.app.dropper.is_none());
    }
    b.app.make(Action::Dialog(Act::Accept));
    assert_eq!(xml(&mut b).matches("12AB34").count(), 2);
}
