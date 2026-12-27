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
#[test]
fn of_sections_and_a_summary() {
    let mut b = four();
    // There are none yet: it is said where they come from.
    b.app.make(deck(DeckCmd::SectionZoom));
    assert!(b.app.dialog.is_none() && b.app.tabs[0].note.is_some());
    b.app.make(deck(DeckCmd::SummaryZoom));
    b.paint();
    assert!(accept(&mut b, "").is_some());
    assert!(accept(&mut b, "1, 3").is_none() && b.app.dialog.is_none());
    let v = b.app.slides().unwrap();
    assert_eq!((v.current, v.num()), (0, 5));
    let e = v.editor.as_mut().unwrap();
    assert_eq!(e.sections().iter().map(|s| s.0).collect::<Vec<_>>(), [0, 1, 3]);
    assert_eq!(e.zooms(0).iter().map(|z| z.slides.clone()).collect::<Vec<_>>(), [1..3, 3..5]);
    let summary = e.zooms(0)[0].shape;
    // The second time, those there are come marked.
    b.app.make(deck(DeckCmd::SummaryZoom));
    b.paint();
    assert_eq!(b.app.dialog.as_ref().unwrap().text(RANGE), "1-2, 4");
    b.app.dialog = None;
    // The third section, by its number.
    b.app.make(deck(DeckCmd::SectionZoom));
    b.paint();
    assert!(accept(&mut b, "4").is_some() && accept(&mut b, "3").is_none());
    let v = b.app.slides().unwrap();
    let new = v.sel[0];
    b.paint();
    let v = b.app.slides().unwrap();
    let z = v.editor.as_mut().unwrap().zooms(0).into_iter().find(|z| z.shape == new).unwrap();
    assert_eq!((z.slides, z.back), (3..5, true));
    // What a screen reader says of it, and of the summary.
    let said = v.access_slide().shape.unwrap().name;
    assert!(said.starts_with(ooxml::word("Zoom de sección")), "{said}");
    v.sel = vec![summary];
    let said = v.access_slide().shape.unwrap().name;
    assert!(said.starts_with(ooxml::word("Zoom de resumen")), "{said}");
    v.sel = vec![new];
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    assert_eq!(b.app.slides().unwrap().num(), 4);
}
/// From the field, the arrows go along the pictures and what is typed stays.
#[test]
fn the_arrows_mark_nothing() {
    let mut b = four();
    b.app.make(deck(DeckCmd::Zoom));
    b.paint();
    b.type_text("2, 4");
    for k in [Key::Down, Key::PageDown, Key::Up] {
        b.key(k, false);
        b.paint();
        assert_eq!(b.app.dialog.as_ref().unwrap().text(RANGE), "2, 4", "{k:?}");
    }
}
