use super::super::super::dialog::Act;
use super::super::stroke::DrawCmd;
use super::*;
use crate::ui::tests::Bench;

const SIZE: u8 = 11;
const SCOPE: u8 = 15;

/// A drawing of three A4 landscape pages.
fn drawing() -> Bench {
    let mut b = Bench::new();
    b.app.new_drawing();
    b.app.prepare_slides().unwrap();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    e.new_slide(Some(0), 0).unwrap();
    e.new_slide(Some(0), 0).unwrap();
    b.paint();
    b
}
fn widths(b: &mut Bench) -> Vec<i32> {
    let v = b.app.slides().unwrap();
    (0..v.num()).map(|i| v.size_of(i).0.round() as i32).collect()
}
fn dialog(b: &mut Bench, choices: &[(u8, u32)]) {
    b.app.make(Action::Impress(Op::Drawing(OpD::Tool(DrawCmd::PageDialog))));
    b.paint();
    for (id, k) in choices {
        b.app.make(Action::Dialog(Act::Choose(*id, *k as _)));
        b.paint();
    }
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
    b.paint();
}

#[test]
fn the_dialog_changes_this_page_or_all() {
    let mut b = drawing();
    b.app.slides().unwrap().current = 1;
    let k = b.app.slides().unwrap().position.k;
    dialog(&mut b, &[(SIZE, 3)]);
    assert_eq!(widths(&mut b), [842, 1191, 842]);
    // The page in view is fitted by its own size.
    assert!(b.app.slides().unwrap().position.k < k * 0.75);
    // Nothing changed in the dialog: nothing changes in the pages, even with all chosen by mistake.
    dialog(&mut b, &[]);
    assert_eq!(widths(&mut b), [842, 1191, 842]);
    dialog(&mut b, &[(SCOPE, 1)]);
    assert_eq!(widths(&mut b), [1191; 3]);
    b.app.make(Action::Undo);
    assert_eq!(widths(&mut b), [842, 1191, 842]);
    b.app.make(Action::Undo);
    assert_eq!(widths(&mut b), [842; 3]);
}

#[test]
fn letters_choose_in_a_list() {
    let mut b = drawing();
    b.app.make(Action::Impress(Op::Drawing(OpD::Tool(DrawCmd::PageDialog))));
    b.paint();
    b.app.dialog.as_mut().unwrap().focus = SIZE;
    for c in ["A", "3"] {
        b.app.key(Key::Char(c.to_lowercase().chars().next().unwrap()), Mods::default(), Some(c));
        b.paint();
    }
    // In the next list what was typed in this one does not count.
    b.key(Key::Tab, false);
    b.app.key(Key::Char('v'), Mods::default(), Some("v"));
    b.key(Key::Enter, false);
    assert_eq!(widths(&mut b), [842, 842, 842]);
    assert_eq!(b.app.slides().unwrap().size_of(0).1.round() as i32, 1191);
}

#[test]
fn thumbnails_are_alike_in_height_and_exports_are_not() {
    let mut b = drawing();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    e.set_page_size(&[1], 400., 800.).unwrap();
    b.paint();
    let v = b.app.slides().unwrap();
    let (mw, mh) = v.position.mini;
    assert!((mh / mw - TALLEST).abs() < 0.01, "{mw} {mh}");
    let show = v.show(1);
    let m = v.thumbnails.get(&show).unwrap();
    assert!((m.h as f32 / m.w as f32 - 2.).abs() < 0.05, "{} {}", m.w, m.h);
    // The second cell is the second page.
    let (p, step) = (v.position.panel, v.position.step);
    b.click(p[0] + 28. + mw / 2., p[1] + 10. + step * 1.5 - 10.);
    assert_eq!(b.app.slides().unwrap().current, 1);
    let Bench { app, .. } = &mut b;
    let mut f = Fonts::default();
    let pages = app.slides().unwrap().every(false, &mut f);
    assert_eq!(pages.iter().map(|p| (p.width.round() as i32, p.height.round() as i32)).collect::<Vec<_>>(), [(842, 595), (400, 800), (842, 595)]);
    // The show and its strokes too.
    b.app.make(Action::Present);
    b.paint();
    if let Some(s) = b.app.show.as_mut() {
        s.i = 1;
    }
    assert_eq!(b.app.show_size(), Some((400., 800.)));
}

#[test]
fn a_page_goes_in_the_middle_of_its_cell() {
    assert_eq!(within([10., 10., 100., 50.], (200., 100.)), [10., 10., 100., 50.]);
    assert_eq!(within([10., 10., 100., 50.], (100., 100.)), [35., 10., 50., 50.]);
    assert_eq!(within([0., 0., 100., 100.], (200., 100.)), [0., 25., 100., 50.]);
}
