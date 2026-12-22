use super::*;
use crate::ui::tests::Bench;

fn show() -> Bench {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    b.app.slides().unwrap().editor.as_mut().unwrap().new_slide(Some(0), 6).unwrap();
    b.paint();
    b.app.make(Action::Present);
    b.paint();
    b.paint();
    b
}
fn drag(b: &mut Bench, v: &[(f32, f32)]) {
    b.app.move_to(v[0].0, v[0].1);
    b.app.press(v[0].0, v[0].1, Mods::default(), 1);
    for p in &v[1..] {
        assert!(b.app.move_to(p.0, p.1).0);
    }
    b.paint();
    b.app.release(v[v.len() - 1].0, v[v.len() - 1].1);
    b.paint();
}
fn at(b: &Bench, x: usize, y: usize) -> u32 {
    b.pixel(x, y) & 0xFFFFFF
}
fn strokes(b: &Bench, k: usize) -> usize {
    b.app.show.as_ref().unwrap().extra.ink.on(k).len()
}

#[test]
fn draws_erases_and_keeps() {
    let mut b = show();
    let place = |b: &Bench| b.app.show.as_ref().unwrap().i;
    let clean = at(&b, 300, 300);
    b.key(Key::Char('p'), true);
    // With a pen in the hand the pointer stays, and nothing asks to be woken up for it.
    b.app.show.as_mut().unwrap().moved_at = Instant::now() - CURSOR_IDLE * 2;
    assert!(!b.app.show_cursor_hidden() && b.app.show_next_tick().is_none());
    drag(&mut b, &[(200., 300.), (300., 300.), (400., 300.)]);
    assert_eq!((place(&b), strokes(&b, 0)), (0, 1));
    assert_eq!(at(&b, 300, 300), COLORS[0].1);
    // Blue, thick, and a highlighter that lets see what is under it.
    b.app.show_cmd(ShowCmd::Pen(PenCmd::Color(1)));
    b.app.show_cmd(ShowCmd::Pen(PenCmd::Width(2)));
    drag(&mut b, &[(200., 340.), (400., 340.)]);
    assert_eq!(at(&b, 300, 340), COLORS[1].1);
    b.key(Key::Char('i'), true);
    drag(&mut b, &[(200., 400.), (400., 400.)]);
    let c = at(&b, 300, 400);
    assert!(c != COLORS[3].1 && c != clean);
    b.key(Key::Char('z'), true);
    assert_eq!((at(&b, 300, 400), strokes(&b, 0)), (clean, 2));
    // Esc leaves the pen before the show; then a click goes on.
    b.key(Key::Esc, false);
    assert!(b.app.show.is_some());
    b.app.show_click(300., 300.);
    b.paint();
    assert_eq!(place(&b), 1);
    b.key(Key::Char('p'), true);
    drag(&mut b, &[(100., 100.), (120., 130.)]);
    b.key(Key::Char('e'), false);
    assert_eq!(strokes(&b, 1), 0);
    drag(&mut b, &[(100., 100.), (120., 130.)]);
    b.key(Key::Esc, false);
    b.key(Key::Esc, false);
    assert!(b.app.show.is_none() && b.app.dialog.is_some());
    let n = |b: &mut Bench, k| b.app.slides().unwrap().editor.as_mut().unwrap().draw(k, &mut Fonts::default()).unwrap().1.len();
    let before = (n(&mut b, 0), n(&mut b, 1));
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
    assert_eq!((n(&mut b, 0), n(&mut b, 1)), (before.0 + 2, before.1 + 1));
    b.app.make(Action::Undo);
    assert_eq!((n(&mut b, 0), n(&mut b, 1)), before);
}

#[test]
fn draws_on_the_console() {
    let mut b = show();
    b.app.show_cmd(ShowCmd::Console);
    b.paint();
    b.app.show_cmd(ShowCmd::Pen(PenCmd::Tool(Tool::Pen)));
    b.paint();
    let c = b.app.show.as_ref().unwrap().console.slide;
    let (x, y) = (c[0] + c[2] / 4., c[1] + c[3] / 2.);
    drag(&mut b, &[(x, y), (x + 40., y)]);
    let p = b.app.show.as_ref().unwrap().extra.ink.on(0)[0].points.clone();
    let (w, h) = b.app.show_view().unwrap().sizes();
    assert!((p[0].0 - w / 4.).abs() < 1. && (p[0].1 - h / 2.).abs() < 1., "{p:?}");
    assert_eq!(at(&b, x as usize + 20, y as usize), COLORS[0].1);
    // Outside the slide the buttons work as always.
    b.app.press(4., 4., Mods::default(), 1);
    assert!(!b.app.show.as_ref().unwrap().extra.ink.busy());
}
