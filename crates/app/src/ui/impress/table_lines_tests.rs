use super::*;
use crate::ui::impress::at_hand::{at_hand, AtHand};
use crate::ui::impress::objects::{obj, OpO};
use crate::ui::tests::Bench;

fn bench() -> (Bench, u32) {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    let v = b.app.slides().unwrap();
    let id = v.editor.as_mut().unwrap().insert_table(0, 3, 3).unwrap();
    v.sel = vec![id];
    b.paint();
    (b, id)
}
fn cell(b: &mut Bench, id: u32, r: usize, c: usize) -> [f32; 4] {
    b.paint();
    b.app.slides().unwrap().shape(id).unwrap().cells.iter().find(|x| (x.row, x.col) == (r, c)).unwrap().bbox
}
fn columns(b: &mut Bench, id: u32) -> Vec<f32> {
    (0..3).map(|c| cell(b, id, 0, c)[2].round()).collect()
}
/// A place of the slide on the screen.
fn on(b: &mut Bench, x: f32, y: f32) -> (f32, f32) {
    b.app.slides().unwrap().to_screen(None, (x, y))
}
fn drag(b: &mut Bench, from: (f32, f32), to: (f32, f32)) {
    b.app.move_to(from.0, from.1);
    b.app.press(from.0, from.1, Mods::default(), 1);
    b.app.move_to(to.0, to.1);
    b.paint();
    b.app.release(to.0, to.1);
    b.paint();
}

#[test]
fn a_line_is_dragged() {
    let (mut b, id) = bench();
    let was = columns(&mut b, id);
    // Also while writing in one of its cells.
    for writing in [false, true] {
        if writing {
            let c = cell(&mut b, id, 1, 1);
            let p = on(&mut b, c[0] + 40., c[1] + c[3] / 2.);
            b.click(p.0, p.1);
            assert!(b.app.slides().unwrap().text.is_some());
        }
        let c = cell(&mut b, id, 1, 0);
        let (p, q) = (on(&mut b, c[0] + c[2], c[1] + c[3] / 2.), on(&mut b, c[0] + c[2] + 50., c[1] + 3.));
        assert_eq!(b.app.slides().unwrap().cursor(p.0, p.1), Cursor::ColResize);
        drag(&mut b, p, q);
        let now = columns(&mut b, id);
        assert!((now[0] - was[0] - 50.).abs() <= 2. && now[1..] == was[1..], "{was:?} {now:?}");
        // The table is wider and begins where it did.
        assert!((cell(&mut b, id, 0, 2)[0] - c[0] - now[0] - now[1]).abs() < 2.);
        assert_eq!(cell(&mut b, id, 0, 0)[0], c[0]);
        b.app.make(Action::Undo);
        assert_eq!(columns(&mut b, id), was, "one step");
    }
    // A row, and as far as it can go.
    let c = cell(&mut b, id, 1, 1);
    let (p, q) = (on(&mut b, c[0] + 30., c[1] + c[3]), on(&mut b, c[0] + 30., c[1] + c[3] + 40.));
    assert_eq!(b.app.slides().unwrap().cursor(p.0, p.1), Cursor::RowResize);
    drag(&mut b, p, q);
    assert!((cell(&mut b, id, 1, 1)[3] - c[3] - 40.).abs() <= 1.5);
    let c = cell(&mut b, id, 0, 1);
    let (p, q) = (on(&mut b, c[0] + c[2], c[1] + 4.), on(&mut b, c[0] - 200., c[1] + 4.));
    drag(&mut b, p, q);
    assert!((cell(&mut b, id, 0, 1)[2] - LEAST_LINE).abs() < 0.1);
    // Esc lets it go.
    let c = cell(&mut b, id, 0, 0);
    let p = on(&mut b, c[0] + c[2], c[1] + 4.);
    b.app.press(p.0, p.1, Mods::default(), 1);
    b.app.move_to(p.0 + 60., p.1);
    b.key(Key::Esc, false);
    b.app.release(p.0 + 60., p.1);
    assert_eq!(cell(&mut b, id, 0, 0), c);
}
#[test]
fn a_double_click_fits_the_text() {
    let (mut b, id) = bench();
    let c = cell(&mut b, id, 0, 0);
    let p = on(&mut b, c[0] + 40., c[1] + c[3] / 2.);
    b.click(p.0, p.1);
    b.type_text("a few words");
    let p = on(&mut b, c[0] + c[2], c[1] + c[3] / 2.);
    b.app.press(p.0, p.1, Mods::default(), 1);
    b.app.release(p.0, p.1);
    b.app.press(p.0, p.1, Mods::default(), 2);
    b.app.release(p.0, p.1);
    let now = cell(&mut b, id, 0, 0);
    assert!(now[2] < c[2] - 40. && now[2] > 60. && now[3] == c[3], "{c:?} {now:?}");
}
#[test]
fn with_numbers() {
    let (mut b, id) = bench();
    let was = columns(&mut b, id);
    assert!(b.app.at_hand_text(AtHand::LineSize(false)).contains(&cm(was[0])[..2]), "{}", b.app.at_hand_text(AtHand::LineSize(false)));
    // With nothing written in, all of them.
    b.app.make(at_hand(AtHand::LineSize(false)));
    b.app.dialog.as_mut().unwrap().set(WIDTH, "3");
    b.key(Key::Enter, false);
    let three = 3. * measures::CM;
    assert!(b.app.dialog.is_none() && (0..3).all(|c| (cell(&mut b, id, 0, c)[2] - three).abs() < 0.1));
    // In a cell, its column and its row.
    let c = cell(&mut b, id, 1, 1);
    let p = on(&mut b, c[0] + 40., c[1] + c[3] / 2.);
    b.click(p.0, p.1);
    b.app.make(obj(OpO::LineSize(true)));
    let d = b.app.dialog.as_mut().unwrap();
    assert_eq!(d.text(WIDTH), "3");
    d.set(HEIGHT, "4");
    b.key(Key::Enter, false);
    assert!((cell(&mut b, id, 1, 0)[3] - 4. * measures::CM).abs() < 0.1);
    assert!((cell(&mut b, id, 0, 0)[3] - c[3]).abs() < 0.1);
    // Too small is said, and nothing changes.
    b.app.make(obj(OpO::LineSize(false)));
    b.app.dialog.as_mut().unwrap().set(WIDTH, "0,01");
    b.key(Key::Enter, false);
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
}
