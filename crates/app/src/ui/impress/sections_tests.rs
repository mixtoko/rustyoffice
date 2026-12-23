use super::*;
use crate::ui::tests::Bench;

fn heads(b: &mut Bench) -> Vec<(usize, String)> {
    b.paint();
    b.app.slides().unwrap().extra.heads.clone()
}
fn named(b: &mut Bench, name: &str) {
    b.app.dialog.as_mut().unwrap().set(NAME, name);
    b.app.dialog_action(crate::ui::dialog::Act::Accept);
}
fn are(b: &mut Bench, v: &[usize]) {
    assert_eq!(heads(b).iter().map(|h| h.0).collect::<Vec<_>>(), v);
}

#[test]
fn sections_have_a_heading_in_the_panel() {
    let mut b = Bench::presentation();
    for _ in 0..3 {
        b.press_key(Key::Char('m'), true, false);
    }
    b.app.slides().unwrap().go_to(2).unwrap();
    b.app.make(section(SectionCmd::Add));
    named(&mut b, "Second");
    let h = heads(&mut b);
    assert_eq!((h.len(), h[0].0, &h[1]), (2, 0, &(2, "Second".to_string())));
    // Each thumbnail is found where it is painted, and the heading over it.
    let s = b.app.slides().unwrap().position;
    let x = s.panel[0] + 60.;
    let v = b.app.slides().unwrap();
    v.scroll_off = 0.;
    for i in 0..4 {
        let y = s.panel[1] + v.mini_y(i);
        assert_eq!((v.thumb_at(x, y + 1.), v.thumb_at(x, y + s.mini.1), v.head_at(x, y + 5.)), (Some(i), Some(i), None));
        assert_eq!(v.head_at(x, y - 10.), [0, 2].contains(&i).then_some(i));
        assert_eq!(v.thumb_at(x, y - 10.), None);
    }
    // A click on the heading picks its slides, and a double one asks for the name.
    let y = s.panel[1] + v.mini_y(2) - 12. - v.scroll_off;
    b.click(x, y);
    assert_eq!(b.app.slides().unwrap().picked(), [2, 3]);
    b.app.section_click(x, y, 2);
    named(&mut b, "Other");
    assert_eq!(heads(&mut b)[1].1, "Other");
    // Up and down, with its slides.
    let was = b.app.slides().unwrap().show(2);
    b.app.make(section(SectionCmd::Move(true)));
    assert_eq!(heads(&mut b)[0].1, "Other");
    assert_eq!(b.app.slides().unwrap().show(0), was);
    are(&mut b, &[0, 2]);
    // The slides of the menu are those of the section.
    b.app.make(section(SectionCmd::Delete));
    are(&mut b, &[0]);
    assert_eq!(b.app.slides().unwrap().num(), 2);
    b.app.make(section(SectionCmd::Remove));
    are(&mut b, &[]);
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    are(&mut b, &[0, 2]);
    // Not in the masters.
    b.app.make(Action::Impress(Op::Mode(2)));
    are(&mut b, &[]);
}
#[test]
fn a_slide_dragged_to_the_edge_stays_in_the_nearest_section() {
    let mut b = Bench::presentation();
    for _ in 0..3 {
        b.press_key(Key::Char('m'), true, false);
    }
    b.app.slides().unwrap().go_to(2).unwrap();
    b.app.make(section(SectionCmd::Add));
    named(&mut b, "Second");
    b.paint();
    let v = b.app.slides().unwrap();
    v.scroll_off = 0.;
    let (s, tops) = (v.position, [v.mini_y(0), v.mini_y(1), v.mini_y(2)]);
    let x = s.panel[0] + 60.;
    b.drags((x, s.panel[1] + tops[0] + 20.), (x, s.panel[1] + tops[2] + 4.));
    // The last of the first section: nothing changes of section.
    are(&mut b, &[0, 2]);
    assert_eq!(b.app.slides().unwrap().current, 1);
}
