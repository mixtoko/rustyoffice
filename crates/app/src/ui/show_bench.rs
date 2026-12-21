//! Cost of a frame of the slide show, by hand:
//! `cargo test --release -p app show_frame_cost -- --ignored --nocapture`.
use crate::ui::tests::Bench;
use super::*;
use presentation::animation::Effect;
use presentation::transition::Direction;

const W: usize = 2560;
const H: usize = 1440;

/// A slide with thirty shapes with text, one of them big and animated.
fn deck(effects: &[(Effect, bool)]) -> Bench {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.prepare_slides().unwrap();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    for k in 0..30 {
        e.insert_shape(0, k % 5, [20. + (k % 6) as f32 * 110., 20. + (k / 6) as f32 * 90., 90., 70.]).unwrap();
    }
    for (ef, out) in effects {
        let id = e.insert_shape(0, 0, [150., 100., 420., 240.]).unwrap();
        e.set_effect(0, &[id], Some((*ef, *out))).unwrap();
    }
    b.paint();
    b
}
/// First frame and mean of the others, in milliseconds, of the first click.
fn cost(mut b: Bench) -> (f64, f64) {
    b.app.key(Key::F5, Mods { ctrl: false, shift: false, alt: false }, Some(""));
    let mut px = vec![0u32; W * H];
    let mut l = Canvas::new(&mut px, W, H);
    b.app.paint_show(&mut l, W, H, 1.);
    b.app.key(Key::Right, Mods { ctrl: false, shift: false, alt: false }, Some(""));
    let mut t = vec![];
    while b.app.animating() && t.len() < 400 {
        let mut l = Canvas::new(&mut px, W, H);
        let t0 = Instant::now();
        b.app.paint_show(&mut l, W, H, 1.);
        t.push(t0.elapsed().as_secs_f64() * 1000.);
    }
    // The last one draws the slide at rest.
    let last = t.pop().unwrap_or(0.);
    let first = t.first().copied().unwrap_or(0.);
    let n = t.len().max(2) - 1;
    println!("   rest frame {last:.2} ms, {} frames", t.len());
    (first, t.iter().skip(1).sum::<f64>() / n as f64)
}

#[test]
#[ignore]
fn show_frame_cost() {
    for (n, e) in [
        ("fade", Effect::Fade),
        ("fly in", Effect::FlyIn(Direction::Down)),
        ("wipe", Effect::Wipe(Direction::Left)),
        ("zoom", Effect::Zoom),
        ("pulse", Effect::Pulse),
        ("spin", Effect::Rotate),
        ("path", Effect::MotionPath(250, 0)),
    ] {
        let (a, m) = cost(deck(&[(e, false)]));
        println!("{n}: first {a:.2} ms, mean {m:.2} ms");
    }
}
