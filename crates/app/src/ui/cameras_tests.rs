use super::super::dialog::{Act, Open};
use super::super::tests::Bench;
use super::*;

fn book() -> Bench {
    crate::sheet_view::cameras::paint_for_others();
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    b.paint();
    b.app.edit(|e, v| {
        e.write(&mut v.workbook, 0, vec![(0, 0, "Alfa".into()), (1, 1, "2".into())])?;
        e.add_sheet(&mut v.workbook, 0)
    });
    b.app.sheet_view().unwrap().choose(Range { f0: 0, c0: 0, f1: 1, c1: 1 });
    b.paint();
    b
}
/// What each one shows, of the sheet on screen.
fn seen(b: &mut Bench) -> Vec<(String, Option<u32>)> {
    let h = b.app.sheet_view().unwrap().sheet().unwrap();
    h.objects.iter().filter_map(|o| if let Content::Image(p) = &o.content { Some((p.camera.as_ref()?.source.clone(), p.frame.as_ref().and_then(|s| s.border))) } else { None }).collect()
}
fn chosen(b: &mut Bench) -> (usize, Range) {
    let v = b.app.sheet_view().unwrap();
    (v.idx, v.selection().unwrap().0)
}

#[test]
fn inserted_and_changed() {
    let mut b = book();
    b.app.make(Action::Dialog(Act::Open(Open::Camera)));
    b.paint();
    assert!(b.app.dialog.as_ref().unwrap().text(1).ends_with("!$A$1:$B$2"));
    assert_eq!(b.app.dialog.as_ref().unwrap().text(2), "D1");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    assert_eq!(seen(&mut b), [("$A$1:$B$2".to_string(), None)]);
    assert_eq!(b.app.sheet_view().unwrap().selected, Some(0));
    b.paint();
    // Its cells and its border, in one step.
    b.app.make(Action::Dialog(Act::Open(Open::Picture)));
    b.paint();
    let d = b.app.dialog.as_mut().expect("the dialog");
    d.set(13, "A1:C3");
    d.set(5, "10");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none(), "{:?}", b.app.tabs[0].note);
    assert_eq!(seen(&mut b), [("$A$1:$C$3".to_string(), None)]);
    b.app.make(Action::Undo);
    assert_eq!(seen(&mut b), [("$A$1:$B$2".to_string(), None)]);
    // What is not a range is said, and nothing changes.
    b.app.sheet_view().unwrap().selected = Some(0);
    b.app.make(Action::Dialog(Act::Open(Open::Picture)));
    b.app.dialog.as_mut().unwrap().set(13, "nada de eso");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_some());
    assert_eq!(seen(&mut b), [("$A$1:$B$2".to_string(), None)]);
}

#[test]
fn a_border_for_a_picture() {
    let mut b = book();
    b.app.edit(|e, v| e.insert_camera(&mut v.workbook, 0, (0, 3), "A1:B2"));
    let (i, k) = (0, 0);
    let mut p = ::spreadsheet::edit::Editor::picture(&b.app.sheet_view().unwrap().workbook, i, k).unwrap().clone();
    p.frame = Some(::spreadsheet::shapes::Shape { border: Some(0xFF0000), fill: None, width: 2., ..::spreadsheet::shapes::Shape::new("rect") }.into());
    b.app.edit(|e, v| e.set_picture(&mut v.workbook, i, k, &p));
    assert_eq!(seen(&mut b)[0].1, Some(0xFF0000));
    let l = b.app.sheet_view().unwrap().workbook.clone();
    let x = b.app.tabs[b.app.current].editor.as_mut().unwrap().bytes(&l).unwrap();
    let l = ::spreadsheet::Workbook::from_package(&mut ooxml::Package::from_bytes(x).unwrap(), &mut |_| {}).unwrap();
    let Content::Image(q) = &l.sheets[0].objects[0].content else { panic!() };
    let f = q.frame.as_ref().unwrap();
    assert_eq!((f.border, f.width, f.fill), (Some(0xFF0000), 2., None));
}

#[test]
fn pasted_and_followed() {
    let mut b = book();
    b.app.make(Action::Copy);
    b.app.sheet_view().unwrap().go_to_sheet(1);
    b.paint();
    b.app.sheet_view().unwrap().choose(Range::single(3, 3));
    b.app.make(Action::Dialog(Act::Open(Open::PasteCamera)));
    assert_eq!(seen(&mut b).len(), 1);
    assert!(seen(&mut b)[0].0.ends_with("!$A$1:$B$2"));
    // From the dialog, the last of the list.
    let (c, of) = b.app.internal.as_ref().map(|c| (c.1.clone(), c.2)).unwrap();
    b.app.sheet_view().unwrap().choose(Range::single(20, 3));
    b.app.open_paste_special(c, of);
    b.paint();
    b.app.dialog_action(Act::Choose(10, 9));
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    assert_eq!(seen(&mut b).len(), 2);
    // A double click goes to its cells.
    b.paint();
    let v = b.app.sheet_view().unwrap();
    let [x, y, ..] = v.object_box(0).unwrap();
    b.app.press(x + 20., y + 20., Mods::default(), 1);
    b.app.release(x + 20., y + 20.);
    b.app.press(x + 20., y + 20., Mods::default(), 2);
    b.app.release(x + 20., y + 20.);
    assert_eq!(chosen(&mut b), (0, Range { f0: 0, c0: 0, f1: 1, c1: 1 }));
    // Without anything copied, it says so.
    b.app.internal = None;
    b.app.make(Action::Dialog(Act::Open(Open::PasteCamera)));
    assert!(seen(&mut b).is_empty());
}
