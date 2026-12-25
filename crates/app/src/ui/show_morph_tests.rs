use super::*;
use crate::ui::tests::Bench;
use presentation::animation::Effect;
use presentation::edit::Background;

const RED: u32 = 0xE02020;
const BLUE: u32 = 0x2040E0;
/// Two slides with a square: red on the left, and blue, larger and on the right in the second one, that
/// comes in with Morph. Each one has the tree id of its square.
fn deck(by: By) -> (Bench, [u32; 2]) {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.prepare_slides().unwrap();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    e.new_slide(Some(0), 6).unwrap();
    e.delete_slide(0).unwrap();
    let id = e.insert_shape(0, 0, [100., 100., 100., 100.]).unwrap();
    e.set_color(0, &[id], false, Some(RED)).unwrap();
    e.set_color(0, &[id], true, None).unwrap();
    e.duplicate(0).unwrap();
    let other = e.draw(1, &mut Fonts::default()).unwrap().1.last().unwrap().id;
    e.set_boxes(1, &[(other, [500., 100., 200., 200.])]).unwrap();
    e.set_color(1, &[other], false, Some(BLUE)).unwrap();
    e.set_transition(1, Transition { kind: Kind::Morph(by), dir: Direction::Left, ms: 60_000 }).unwrap();
    (b, [id, other])
}
/// The box of what is neither white nor black.
fn seen(px: &[u32], w: usize) -> Option<[usize; 4]> {
    let mut r: Option<[usize; 4]> = None;
    for (i, _) in px.iter().enumerate().filter(|(_, p)| { let c = [0, 8, 16].map(|s| **p >> s & 255); c.iter().max().unwrap() - c.iter().min().unwrap() > 60 }) {
        let (x, y) = (i % w, i / w);
        r = Some(r.map_or([x, y, x, y], |r| [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)]));
    }
    r
}
/// What the show paints on a screen of one pixel for each point of the slide.
fn shot(b: &mut Bench) -> Vec<u32> {
    let mut px = vec![0; 960 * 540];
    b.app.paint(&mut px, 960, 540, 1.);
    px
}
fn is_morph(b: &Bench) -> bool {
    matches!(b.app.show.as_ref().unwrap().step.as_ref().map(|s| &s.run), Some(Run::Transition { morph: Some(_), .. }))
}
fn near(a: Option<[usize; 4]>, b: [usize; 4]) {
    let a = a.expect("something is seen");
    assert!(a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3), "{a:?} {b:?}");
}

#[test]
fn what_is_on_both_slides_goes_to_its_place() {
    let (mut b, _) = deck(By::Object);
    b.app.present(false);
    near(seen(&shot(&mut b), 960), [100, 100, 200, 200]);
    b.app.move_show(1);
    near(seen(&shot(&mut b), 960), [100, 100, 200, 200]);
    assert!(is_morph(&b));
    b.app.advance_step(30_000);
    near(seen(&shot(&mut b), 960), [300, 100, 450, 250]);
    // Back in the middle: the slide before, whole; and forward again it begins again.
    b.app.move_show(-1);
    near(seen(&shot(&mut b), 960), [100, 100, 200, 200]);
    assert!(b.app.show.as_ref().unwrap().step.is_none());
    b.app.move_show(1);
    near(seen(&shot(&mut b), 960), [100, 100, 200, 200]);
    // Another click in the middle ends it, and here the show.
    b.app.advance_step(30_000);
    b.app.go_to_show_slide(1);
    near(seen(&shot(&mut b), 960), [500, 100, 700, 300]);
    // To its end by itself.
    b.app.go_to_show_slide(0);
    b.app.move_show(1);
    shot(&mut b);
    b.app.advance_step(60_000);
    near(seen(&shot(&mut b), 960), [500, 100, 700, 300]);
    assert!(b.app.show.as_ref().unwrap().step.is_none());
}
#[test]
fn it_goes_from_how_the_clicks_left_it() {
    let (mut b, [id, other]) = deck(By::Object);
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    // The first one goes away with a click, and in the second one it is there from the beginning.
    e.set_effect(0, &[id], Some((Effect::Fade, true))).unwrap();
    b.app.present(false);
    shot(&mut b);
    while b.app.show.as_ref().unwrap().i == 0 {
        b.app.move_show(1);
        shot(&mut b);
    }
    assert!(is_morph(&b));
    b.app.advance_step(30_000);
    // It comes in its place.
    near(seen(&shot(&mut b), 960), [500, 100, 700, 300]);
    b.app.key(Key::Esc, Mods::default(), None);
    // One that comes with a click is not seen until then.
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    e.set_effect(0, &[id], None).unwrap();
    e.set_effect(1, &[other], Some((Effect::Fade, false))).unwrap();
    b.app.go_to_show_slide(0);
    b.app.present(false);
    b.app.go_to_show_slide(0);
    b.app.move_show(1);
    shot(&mut b);
    b.app.advance_step(59_000);
    assert_eq!(seen(&shot(&mut b), 960), None);
}
#[test]
fn a_preview_and_another_background() {
    let (mut b, _) = deck(By::Letter);
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    e.set_background(1, Background::Color(0x000000)).unwrap();
    b.app.slides().unwrap().go_to(1).unwrap();
    b.app.start_preview();
    let px = shot(&mut b);
    near(seen(&px, 960), [100, 100, 200, 200]);
    assert_eq!(px[0], 0xFFFFFF);
    b.app.advance_step(30_000);
    let px = shot(&mut b);
    near(seen(&px, 960), [300, 100, 450, 250]);
    assert!((0x70..0x90).contains(&(px[0] & 255)), "{:x}", px[0]);
}
