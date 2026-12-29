use super::*;
use crate::ClickAction;

/// Slides 0 to 3, named by their notes; slide 1 leads to slide 2.
fn deck() -> (Editor, u32) {
    let mut e = Editor::blank();
    for i in 1..4 {
        e.new_slide(Some(i - 1), 1).unwrap();
    }
    (0..4).for_each(|i| e.set_notes(i, &format!("n{i}")).unwrap());
    let s = e.insert_shape(1, 0, [10., 10., 50., 50.]).unwrap();
    e.set_click_action(1, &[s], Some(&ClickAction::Slide(2))).unwrap();
    (e, s)
}
fn notes(e: &mut Editor) -> Vec<String> {
    (0..e.num()).map(|i| e.notes(i)).collect()
}
/// Where slide `i` leads, by its notes, once saved and opened again.
fn leads(e: &mut Editor, i: usize) -> Option<String> {
    let mut e = Editor::new(e.bytes().unwrap()).unwrap();
    let ids: Vec<u32> = e.draw(i, &mut render::Fonts::default()).unwrap().1.iter().map(|f| f.id).collect();
    let k = ids.iter().find_map(|s| match e.click_action(i, *s) {
        Some(ClickAction::Slide(k)) => Some(k),
        _ => None,
    })?;
    Some(e.notes(k))
}

#[test]
fn a_slide_cut_and_pasted_keeps_its_links() {
    let (mut e, _) = deck();
    let b = e.copy_slides(&[1]).unwrap();
    e.delete_slides(&[1]).unwrap();
    assert_eq!(e.paste_slides(&b, 3, true).unwrap(), [3]);
    assert_eq!(notes(&mut e), ["n0", "n2", "n3", "n1"]);
    assert_eq!(leads(&mut e, 3).as_deref(), Some("n2"));
    // Once more: a copy, of the same.
    assert_eq!(e.paste_slides(&b, 0, true).unwrap(), [0]);
    assert_eq!(notes(&mut e), ["n1", "n0", "n2", "n3", "n1"]);
    assert_eq!((leads(&mut e, 0).as_deref(), leads(&mut e, 4).as_deref()), (Some("n2"), Some("n2")));
    assert!(e.undo(false) && e.undo(false));
    assert_eq!(notes(&mut e), ["n0", "n2", "n3"]);
    assert!(e.undo(false));
    assert_eq!(leads(&mut e, 1).as_deref(), Some("n2"));
}
#[test]
fn the_links_to_a_slide_cut_and_pasted_still_lead_to_it() {
    let (mut e, _) = deck();
    let b = e.copy_slides(&[2]).unwrap();
    e.delete_slides(&[2]).unwrap();
    // It is saved in between.
    e.bytes().unwrap();
    e.paste_slides(&b, 0, false).unwrap();
    assert_eq!(notes(&mut e), ["n2", "n0", "n1", "n3"]);
    assert_eq!(leads(&mut e, 2).as_deref(), Some("n2"));
}
#[test]
fn copies_lead_to_the_copies() {
    let (mut e, _) = deck();
    e.set_notes(2, "same").unwrap();
    let b = e.copy_slides(&[1, 2]).unwrap();
    e.paste_slides(&b, 4, true).unwrap();
    e.set_notes(5, "copy").unwrap();
    assert_eq!((leads(&mut e, 1).as_deref(), leads(&mut e, 4).as_deref()), (Some("same"), Some("copy")));
}
#[test]
fn what_changed_after_copying_is_not_pasted() {
    let (mut e, s) = deck();
    let b = e.copy_slides(&[1]).unwrap();
    e.set_click_action(1, &[s], Some(&ClickAction::Slide(0))).unwrap();
    e.bytes().unwrap();
    e.delete_slides(&[1]).unwrap();
    e.paste_slides(&b, 1, true).unwrap();
    assert_eq!(leads(&mut e, 1).as_deref(), Some("n2"));
}
#[test]
fn slides_pasted_after_the_design_changes() {
    let (mut e, _) = deck();
    let b = e.copy_slides(&[1]).unwrap();
    e.apply_design(&mut Editor::blank(), None).unwrap();
    e.paste_slides(&b, 4, true).unwrap();
    assert_eq!(notes(&mut e), ["n0", "n1", "n2", "n3", "n1"]);
    Editor::new(e.bytes().unwrap()).unwrap();
    // And in another presentation.
    let mut o = Editor::blank();
    assert_eq!(o.paste_slides(&b, 1, true).unwrap(), [1]);
    assert_eq!(o.notes(1), "n1");
}
/// A slide made in between is not the one that was cut, whatever the name of its part.
#[test]
fn a_new_slide_does_not_take_the_links_of_the_one_cut() {
    for saved in [false, true] {
        let (mut e, _) = deck();
        let b = e.copy_slides(&[2]).unwrap();
        e.delete_slides(&[2]).unwrap();
        if saved {
            e.bytes().unwrap();
        }
        e.new_slide(Some(2), 1).unwrap();
        e.set_notes(3, "new").unwrap();
        assert_ne!(leads(&mut e, 1).as_deref(), Some("new"), "{saved}");
        e.paste_slides(&b, 0, true).unwrap();
        assert_eq!(notes(&mut e), ["n2", "n0", "n1", "n3", "new"]);
        assert_eq!(leads(&mut e, 2).as_deref(), Some("n2"), "{saved}");
    }
}
#[test]
fn a_slide_that_leads_to_one_that_is_gone_can_be_pasted() {
    let (mut e, _) = deck();
    let b = e.copy_slides(&[1]).unwrap();
    e.delete_slides(&[1, 2]).unwrap();
    e.paste_slides(&b, 1, true).unwrap();
    assert_eq!(notes(&mut e), ["n0", "n1", "n3"]);
    assert_eq!(leads(&mut e, 1), None);
}
