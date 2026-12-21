use super::*;
use crate::ClickAction;
use render::Fonts;

const PNG: [u8; 67] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0D, 0x0A, 0x2D, 0xB4, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82];

fn other() -> Editor {
    let mut o = Editor::blank();
    o.new_slide(Some(0), 1).unwrap();
    o.insert_image(1, PNG.to_vec(), "png", 40, 30).unwrap();
    let s = o.insert_shape(1, 0, [10., 10., 50., 50.]).unwrap();
    o.set_click_action(1, &[s], Some(&ClickAction::Slide(0))).unwrap();
    o.set_notes(1, "a note").unwrap();
    o.set_theme(2).unwrap();
    o.duplicate(0).unwrap();
    o
}
fn masters(e: &mut Editor, c: Class) -> Vec<String> {
    e.ensure_masters();
    e.masters().iter().filter(|m| m.class == c).map(|m| m.name.clone()).collect()
}
/// Every relationship of the file leads to something, and every part is typed.
fn sound(b: &[u8]) -> Vec<String> {
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    let names: Vec<String> = q.names().map(String::from).collect();
    let types = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
    for n in names.iter().filter(|n| !n.ends_with(".rels") && !n.ends_with('/')) {
        for r in q.relationships(n).values() {
            assert!(r.external || q.exists(&r.target), "{n} -> {}", r.target);
        }
    }
    for s in types.split("PartName=\"/").skip(1).filter_map(|s| s.split('"').next()) {
        assert!(q.exists(s), "typed and missing: {s}");
    }
    names
}

#[test]
fn slides_come_with_their_design() {
    let mut e = Editor::blank();
    let mut o = other();
    assert_eq!(e.import_slides(&mut o, &[2, 0], 1, true).unwrap(), [1, 2]);
    assert_eq!((e.num(), masters(&mut e, Class::Master).len(), masters(&mut e, Class::Theme).len()), (3, 2, 2));
    assert_eq!(e.notes(1), "a note");
    assert_eq!(e.layouts().len(), 12);
    let (p, v) = e.draw(1, &mut Fonts::default()).unwrap();
    assert!(v.len() >= 3 && !p.commands.is_empty());
    // The link follows the slide that came too.
    let id = v.iter().find(|f| f.bbox == [10., 10., 50., 50.]).unwrap().id;
    assert_eq!(e.click_action(1, id), Some(ClickAction::Slide(2)));
    let b = e.bytes().unwrap();
    sound(&b);
    let mut r = Editor::new(b).unwrap();
    assert_eq!((r.num(), masters(&mut r, Class::Master).len(), r.notes(1)), (3, 2, "a note".to_string()));
    // Once more: the design is there already.
    e.import_slides(&mut o, &[0], 3, true).unwrap();
    assert_eq!(masters(&mut e, Class::Master).len(), 2);
    // One step each; without them, the file has nothing of theirs.
    assert!(e.undo(false) && e.undo(false));
    assert_eq!((e.num(), masters(&mut e, Class::Master).len(), e.layouts().len()), (1, 1, 6));
    let names = sound(&e.bytes().unwrap());
    assert_eq!(names.iter().filter(|n| n.to_lowercase().contains("slidemasters/slidemaster") && !n.contains("_rels")).count(), 1);
    assert!(e.undo(true));
    assert_eq!((e.num(), masters(&mut e, Class::Master).len()), (3, 2));
    e.draw(1, &mut Fonts::default()).unwrap();
    sound(&e.bytes().unwrap());
}
#[test]
fn slides_take_the_design_here() {
    let mut e = Editor::blank();
    let mut o = other();
    o.poner_tamano(480., 540.).unwrap();
    e.import_slides(&mut o, &[2], 0, false).unwrap();
    assert_eq!((e.num(), masters(&mut e, Class::Master).len()), (2, 1));
    assert_eq!(e.layout_of(0), Some(1));
    // Kept its shape, in the middle of the wider page; its link has nowhere to go.
    let (w, _) = e.sizes();
    let v = e.draw(0, &mut Fonts::default()).unwrap().1;
    assert!(v.iter().any(|f| (f.bbox[0] - ((w - 480.) / 2. + 10.)).abs() < 0.1 && (f.bbox[2] - 50.).abs() < 0.1), "{:?}", v.iter().map(|f| f.bbox).collect::<Vec<_>>());
    let b = e.bytes().unwrap();
    sound(&b);
    assert!(e.import_slides(&mut o, &[99], 0, false).is_err());
}
#[test]
fn slides_travel_as_bytes() {
    let mut o = other();
    let b = o.slides_bytes(&[2]).unwrap();
    let mut c = Editor::new(b).unwrap();
    assert_eq!((c.num(), masters(&mut c, Class::Master).len(), c.notes(0)), (1, 1, "a note".to_string()));
    // Back where they came from, the design is the same.
    o.import_slides(&mut c, &[0], 3, true).unwrap();
    assert_eq!((o.num(), masters(&mut o, Class::Master).len()), (4, 1));
}
#[test]
fn masters_are_added_named_and_deleted() {
    let mut e = Editor::blank();
    e.ensure_masters();
    let m = e.copy_master(MASTER).unwrap();
    assert_eq!((masters(&mut e, Class::Master).len(), masters(&mut e, Class::Layout).len()), (2, 12));
    e.rename_master(m, " Mine ").unwrap();
    assert_eq!(masters(&mut e, Class::Master)[1], "Mine");
    assert!(e.undo(false));
    assert_ne!(masters(&mut e, Class::Master)[1], "Mine");
    assert!(e.undo(true));
    // Changing the copy leaves the first one as it was.
    e.set_background(m, Background::Color(0x112233)).unwrap();
    assert!(!e.has_background(MASTER) || e.background_color(MASTER) != Some(0x112233));
    // A slide with a layout of the new master: it cannot be deleted.
    let k = e.layouts().len() - 5;
    let i = e.new_slide(Some(0), k).unwrap();
    assert!(e.delete_master(m).is_err());
    let b = e.bytes().unwrap();
    sound(&b);
    let mut r = Editor::new(b).unwrap();
    assert_eq!(masters(&mut r, Class::Master)[1], "Mine");
    e.delete_slide(i).unwrap();
    e.delete_master(m).unwrap();
    assert_eq!((masters(&mut e, Class::Master).len(), e.layouts().len()), (1, 6));
    sound(&e.bytes().unwrap());
    assert!(e.delete_master(MASTER).is_err(), "one has to stay");
    // Layouts too.
    let l = e.copy_master(MASTER + 2).unwrap();
    e.rename_master(l, "Own layout").unwrap();
    assert!(e.layouts().contains(&"Own layout".to_string()));
    sound(&e.bytes().unwrap());
    e.delete_master(l).unwrap();
    assert_eq!(e.layouts().len(), 6);
    // And one from nothing.
    let n = e.new_master(false).unwrap();
    assert_eq!(e.masters()[n - MASTER].class, Class::Master);
    let mut r = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!(masters(&mut r, Class::Master).len(), 2);
    while e.undo(false) {}
    assert_eq!((masters(&mut e, Class::Master).len(), e.is_modified()), (1, false));
}
