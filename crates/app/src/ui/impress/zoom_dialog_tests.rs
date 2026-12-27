use super::super::deck::{deck, DeckCmd};
use super::*;
use crate::ui::tests::Bench;

fn four() -> Bench {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.with_slides(|v, _| (0..3).try_for_each(|_| v.editor.as_mut().unwrap().new_slide(Some(0), 0).map(|_| ())));
    b.paint();
    b
}
fn accept(b: &mut Bench, range: &str) -> Option<String> {
    b.app.dialog.as_mut().unwrap().fields.insert(RANGE, crate::text_field::TextField::new(range));
    b.app.make(Action::Dialog(Act::Accept));
    b.app.dialog.as_ref().and_then(|d| d.note.clone())
}
#[test]
fn put_from_the_dialog_and_made_again() {
    let mut b = four();
    b.app.make(deck(DeckCmd::Zoom));
    b.paint();
    for bad in ["", "1", "9"] {
        assert!(accept(&mut b, bad).is_some(), "{bad}");
    }
    b.app.make(Action::Dialog(Act::Toggle(BACK)));
    assert!(accept(&mut b, "3, 4").is_none() && b.app.dialog.is_none());
    let v = b.app.slides().unwrap();
    assert_eq!(v.sel.len(), 2);
    let e = v.editor.as_mut().unwrap();
    assert_eq!(e.zooms(0).iter().map(|z| (z.slides.clone(), z.back)).collect::<Vec<_>>(), [(2..3, false), (3..4, false)]);
    let pictures = |b: &mut Bench| -> Vec<Vec<u8>> {
        let page = b.app.slides().unwrap().editor.as_mut().unwrap().draw(0, &mut Fonts::default()).unwrap().0;
        page.commands.iter().filter_map(|c| if let Command::Image { data, .. } = c { Some(data.to_vec()) } else { None }).collect()
    };
    let was = pictures(&mut b);
    b.app.with_slides(|v, _| {
        let e = v.editor.as_mut().unwrap();
        let id = e.insert_shape(3, 0, [0., 0., 300., 300.])?;
        e.set_color(3, &[id], false, Some(0xFF0000))
    });
    b.app.make(deck(DeckCmd::RenewZooms));
    let now = pictures(&mut b);
    assert!(was.len() == 2 && now.len() == 2 && was[0] == now[0] && was[1] != now[1]);
}
#[test]
fn one_slide_has_nowhere_to_go() {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.make(deck(DeckCmd::Zoom));
    assert!(b.app.dialog.is_none() && b.app.tabs[0].note.is_some());
}
