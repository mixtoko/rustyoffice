use super::*;
use crate::ui::dialog::Act;
use crate::ui::impress::{Op, OpX};
use crate::ui::tests::Bench;
use presentation::anim::options::{Options, Repeat};
use presentation::animation::{Effect, Start};

/// A slide with a red shape and a blue one beside it, seen from above.
fn deck(prepare: impl FnOnce(&mut Editor, u32, u32)) -> (Bench, u32, u32) {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.prepare_slides().unwrap();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    let red = e.insert_shape(0, 0, [100., 100., 200., 200.]).unwrap();
    e.set_color(0, &[red], false, Some(0xFF0000)).unwrap();
    let blue = e.insert_shape(0, 0, [400., 100., 200., 200.]).unwrap();
    e.set_color(0, &[blue], false, Some(0x0000FF)).unwrap();
    prepare(e, red, blue);
    b.paint();
    (b, red, blue)
}
fn see(b: &mut Bench, ids: &[u32]) {
    b.app.slides().unwrap().sel = ids.to_vec();
    b.app.make(Action::Impress(Op::Extra(OpX::SeeEffects)));
    b.paint();
}
/// How much there is of a colour in the middle of the slide in view.
fn count(b: &mut Bench, color: u32) -> usize {
    b.paint();
    let c = b.app.slides().unwrap().position.canvas;
    (c[1] as usize..(c[1] + c[3]) as usize).flat_map(|y| (c[0] as usize..(c[0] + c[2]) as usize).map(move |x| (x, y))).filter(|p| b.pixel(p.0, p.1) & 0xFFFFFF == color).count()
}
fn wait(b: &mut Bench, ms: u64) {
    b.app.glance.as_mut().unwrap().advance(ms);
}

#[test]
fn an_effect_is_seen_where_it_is() {
    let (mut b, red, blue) = deck(|e, red, blue| {
        e.set_effect(0, &[red], Some((Effect::Appear, false))).unwrap();
        e.set_effect(0, &[blue], Some((Effect::Fade, false))).unwrap();
    });
    b.app.slides().unwrap().sel.clear();
    let (r, u) = (count(&mut b, 0xFF0000), count(&mut b, 0x0000FF));
    assert!(r > 100 && u > 100);
    // What appears is not there for a moment, nor is what comes after it.
    see(&mut b, &[red]);
    assert!(b.app.animating() && b.app.show.is_none());
    assert_eq!((count(&mut b, 0xFF0000), count(&mut b, 0x0000FF)), (0, 0));
    wait(&mut b, 700);
    assert!(count(&mut b, 0xFF0000).abs_diff(r) < r / 20, "of its size and in its place");
    assert_eq!(count(&mut b, 0x0000FF), 0);
    // It ends by itself, and the slide is as it was.
    wait(&mut b, 700);
    b.paint();
    assert!(b.app.glance.is_none() && !b.app.animating());
    b.app.slides().unwrap().sel.clear();
    assert_eq!((count(&mut b, 0xFF0000), count(&mut b, 0x0000FF)), (r, u));
    // The other one, over what the click before leaves.
    see(&mut b, &[blue]);
    assert!(count(&mut b, 0xFF0000) > r * 9 / 10);
    assert_eq!(count(&mut b, 0x0000FF), 0);
}
/// Without anything picked, all of them in their order; a key or a click ends it and does no more.
#[test]
fn all_of_them_and_a_key_to_stop() {
    let (mut b, red, _) = deck(|e, red, blue| {
        e.set_effect(0, &[red], Some((Effect::Appear, false))).unwrap();
        e.set_effect(0, &[blue], Some((Effect::Fade, false))).unwrap();
    });
    let nodes: Vec<u32> = b.app.slides().unwrap().editor.as_mut().unwrap().animation_list(0).iter().map(|x| x.node).collect();
    see(&mut b, &[]);
    assert_eq!(b.app.glance.as_ref().unwrap().playing(), Some(nodes[0]));
    wait(&mut b, 5000);
    b.paint();
    assert_eq!(b.app.glance.as_ref().unwrap().playing(), Some(nodes[1]));
    wait(&mut b, 5000);
    b.paint();
    assert!(b.app.glance.is_none());
    see(&mut b, &[red]);
    b.app.key(Key::Delete, Mods::default(), None);
    assert!(b.app.glance.is_none());
    let shapes = |b: &mut Bench| b.app.slides().unwrap().editor.as_mut().unwrap().draw(0, &mut Fonts::default()).unwrap().1.len();
    let n = shapes(&mut b);
    see(&mut b, &[red]);
    let c = b.app.slides().unwrap().position.canvas;
    b.app.press(c[0] + 3., c[1] + 3., Mods::default(), 1);
    assert!(b.app.glance.is_none());
    b.app.release(c[0] + 3., c[1] + 3.);
    assert_eq!((b.app.slides().unwrap().sel.clone(), shapes(&mut b)), (vec![red], n));
    // One that is changed meanwhile, or another slide: it is over.
    see(&mut b, &[red]);
    b.app.slides().unwrap().editor.as_mut().unwrap().set_color(0, &[red], false, Some(0x00FF00)).unwrap();
    b.paint();
    assert!(b.app.glance.is_none());
}
/// Those of the same click that go before are over, also when they are what brings the shape.
#[test]
fn after_others_of_its_click() {
    let (mut b, _, blue) = deck(|e, red, _| {
        e.set_effect(0, &[red], Some((Effect::Fade, false))).unwrap();
        e.set_effect(0, &[red], Some((Effect::Rotate, false))).unwrap();
        e.set_animation_start(0, 1, Start::AfterPrevious).unwrap();
        // One that never ends is seen once.
        e.set_animation_options(0, 1, &Options { repeat: Repeat::UntilSlideEnd, ..Options::default() }).unwrap();
    });
    let list = b.app.slides().unwrap().editor.as_mut().unwrap().animation_list(0);
    assert_eq!(list.len(), 2);
    b.app.glance_at(vec![list[1].node]);
    assert!(count(&mut b, 0xFF0000) > 100);
    wait(&mut b, 60_000);
    b.paint();
    assert!(b.app.glance.is_none());
    // A shape without effects says so.
    see(&mut b, &[blue]);
    assert!(b.app.glance.is_none() && b.app.tabs[b.app.current].note.is_some());
}
/// From the pane, that steps aside while it is seen.
#[test]
fn from_the_pane() {
    let (mut b, red, _) = deck(|e, red, _| e.set_effect(0, &[red], Some((Effect::Fade, false))).unwrap());
    b.app.slides().unwrap().sel = vec![red];
    b.app.make(Action::Impress(Op::Extra(OpX::AnimationPane)));
    b.paint();
    let see = b.app.areas.iter().find(|a| a.1 == Action::Dialog(Act::Button(28))).expect("its button").0;
    b.app.press(see[0] + 5., see[1] + 5., Mods::default(), 1);
    b.app.release(see[0] + 5., see[1] + 5.);
    b.paint();
    assert!(b.app.glance.is_some() && b.app.dialog.is_some());
    assert!(!b.app.areas.iter().any(|a| matches!(a.1, Action::Dialog(Act::Button(28)))));
    b.app.key(Key::Esc, Mods::default(), None);
    b.paint();
    assert!(b.app.glance.is_none() && b.app.dialog.is_some());
    assert!(b.app.areas.iter().any(|a| matches!(a.1, Action::Dialog(Act::Button(28)))));
}
/// Zoomed in, only what is in sight is painted, and nothing out of the slide's place.
#[test]
fn zoomed_in_and_with_another_size() {
    let (mut b, red, _) = deck(|e, red, _| e.set_effect(0, &[red], Some((Effect::Fade, false))).unwrap());
    see(&mut b, &[red]);
    wait(&mut b, 500);
    let before = b.app.glance.as_ref().unwrap().now.as_ref().unwrap().scene.elapsed();
    let mut px = vec![0; 1300 * 700];
    b.app.paint(&mut px, 1300, 700, 1.);
    let n = b.app.glance.as_ref().unwrap().now.as_ref().unwrap();
    assert!(n.scene.elapsed() >= before, "it goes on from where it was");
    assert!(n.scene.base.w <= 1300);
    let far = TextPos { canvas: [100., 100., 200., 100.], ox: -500., oy: -900., k: 4., ..Default::default() };
    let ((x, y), f) = seen(&far, (960., 540.), 1.5).unwrap();
    assert_eq!((x, y, f.screen), (150, 150, (300, 150)));
    assert_eq!(f.at, (-900., -1500.));
    assert!(seen(&TextPos { ox: 5000., ..far }, (960., 540.), 1.).is_none());
}
/// Taken out of sight while it plays, it does not go on for ever.
#[test]
fn it_ends_if_the_slide_is_out_of_sight() {
    let (mut b, red, _) = deck(|e, red, _| e.set_effect(0, &[red], Some((Effect::Fade, false))).unwrap());
    see(&mut b, &[red]);
    let mut g = b.app.glance.take().unwrap();
    let v = b.app.slides().unwrap();
    let at = std::mem::replace(&mut v.position.ox, 50_000.);
    g.paint(v, &mut Canvas::new(&mut [0; 100], 10, 10), &mut Painter::default(), 1.);
    v.position.ox = at;
    b.app.glance = Some(g);
    assert!(b.app.animating());
    b.app.glance_goes_on();
    assert!(b.app.glance.is_none() && !b.app.animating());
}
