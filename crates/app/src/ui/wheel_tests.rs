use super::*;
use crate::ui::tests::Bench;

const A: Place = ("a", 0);
const B: Place = ("b", 0);

/// Steps of a gesture, one every 8 ms from `at` on.
fn turns(w: &mut Wheel, from: Instant, at: &mut u64, v: &[f64]) -> i32 {
    v.iter().map(|d| {
        *at += 8;
        w.turn_at(A, *d, from + Duration::from_millis(*at))
    }).sum()
}

#[test]
fn a_notch_is_what_it_was() {
    let (mut w, t) = (Wheel::default(), Instant::now());
    for per in [1, 2, 3, 8] {
        assert_eq!([60., -60., 60., 60., 180.].map(|d| w.rows_at(A, d, per, t)), [1, -1, 1, 1, 3].map(|n| n * per as i64));
    }
    assert_eq!([60., 60., -60., -120., 60.].map(|d| w.turn_at(A, d, t)), [1, 1, -1, -1, 1]);
    assert_eq!([w.zoom(-60.), w.zoom(60.)], [Some(Zoom::Step(1)), Some(Zoom::Step(-1))]);
    // Those that the system speeds up count one by one.
    w.notches = true;
    assert_eq!([6., 6., -600.].map(|d| w.rows_at(A, d, 3, t)), [3, 3, -3]);
    assert_eq!([6., 6., -600.].map(|d| w.turn_at(A, d, t)), [1, 1, -1]);
    assert_eq!((w.pixels(6.), w.pixels(-600.), w.pixels(0.)), (60., -60., 0.));
}
#[test]
fn small_steps_add_up() {
    let (mut w, t) = (Wheel::default(), Instant::now());
    let sum = |w: &mut Wheel, d: f64, n: usize| (0..n).map(|_| w.rows_at(A, d, 3, t)).sum::<i64>();
    assert_eq!(sum(&mut w, 2., 9), 0);
    assert_eq!(sum(&mut w, 2., 21), 3);
    // Parts of a notch are the notch, however they are rounded.
    for parts in [3, 7, 8, 30] {
        w = Wheel::default();
        assert_eq!(sum(&mut w, (1. / parts as f32) as f64 * 60., parts), 3, "{parts}");
    }
    // The other way, elsewhere and later there is nothing left over.
    assert_eq!([w.rows_at(A, 19., 3, t), w.rows_at(A, -19., 3, t), w.rows_at(A, 19., 3, t)], [0; 3]);
    assert_eq!([w.rows_at(B, 19., 3, t), w.rows_at(A, 19., 3, t)], [0; 2]);
    assert_eq!([w.rows_at(A, 19., 3, t + PAUSE), w.rows_at(A, 1., 3, t + PAUSE)], [0, 1]);
    // What does not move does nothing, and neither does what is no number.
    assert_eq!([0., -0., f64::NAN, f64::INFINITY].map(|d| w.rows_at(A, d, 3, t)), [0; 4]);
    assert!(w.rows_at(A, 1e300, 3, t) > 0);
}
#[test]
fn a_gesture_turns_one_page() {
    let (mut w, t, mut at) = (Wheel::default(), Instant::now(), 0);
    let swipe: Vec<f64> = [2., 5., 12., 25., 40.5, 55., 70., 64.].into_iter().chain((0..90).map(|i| 60.5 * 0.94f64.powi(i))).collect();
    assert_eq!(turns(&mut w, t, &mut at, &swipe), 1);
    // Another while the first one stops, and another after it.
    assert_eq!(turns(&mut w, t, &mut at, &swipe), 1);
    at += 500;
    assert_eq!(turns(&mut w, t, &mut at, &swipe), 1);
    // Back, at once.
    assert_eq!(turns(&mut w, t, &mut at, &swipe.iter().map(|d| -d).collect::<Vec<_>>()), -1);
    // A touch by mistake, none; and uneven steps are still one.
    at += 500;
    assert_eq!(turns(&mut w, t, &mut at, &[2.; 6]), 0);
    at += 500;
    let uneven: Vec<f64> = (0..60).map(|i| if i % 2 == 0 { 25. } else { 6. }).collect();
    assert_eq!(turns(&mut w, t, &mut at, &uneven), 1);
}
#[test]
fn slides_and_zoom_with_a_touchpad() {
    let mut b = Bench::presentation();
    for _ in 0..5 {
        b.app.make(Action::Impress(crate::ui::impress::Op::New(1)));
    }
    b.app.slides().unwrap().go_to(0).unwrap();
    b.paint();
    let c = b.app.slides().unwrap().position.canvas;
    b.app.move_to(c[0] + c[2] / 2., c[1] + c[3] / 2.);
    let now = |b: &mut Bench| b.app.slides().unwrap().current;
    for _ in 0..3 {
        b.app.wheel(0., 2., Mods::default());
    }
    assert_eq!(now(&mut b), 0);
    for _ in 0..60 {
        b.app.wheel(0., 9., Mods::default());
    }
    assert_eq!(now(&mut b), 1);
    // Sideways is no slide, and a mouse goes one by one.
    b.app.wheel(50., 45., Mods::default());
    b.app.wheel(50., 0., Mods::default());
    assert_eq!(now(&mut b), 1);
    for _ in 0..2 {
        b.app.wheel(0., 60., Mods::default());
    }
    assert_eq!(now(&mut b), 3);
    let ctrl = Mods { ctrl: true, ..Default::default() };
    let fit = b.app.zoom_now().unwrap();
    for _ in 0..3 {
        b.app.wheel(0., -2., ctrl);
    }
    let z = b.app.zoom_now().unwrap() / fit;
    assert!(z > 1.01 && z < 1.03, "{z}");
    // A little at a time comes to the same.
    for _ in 0..60 {
        b.app.wheel(0., 0.1, ctrl);
    }
    assert!((b.app.zoom_now().unwrap() / fit - 1.).abs() < 0.005);
    for _ in 0..200 {
        b.app.wheel(0., -50., ctrl);
    }
    assert_eq!(b.app.zoom_now(), Some(4.));
}
#[test]
fn the_sorter_has_its_own_size() {
    let mut b = Bench::presentation();
    for _ in 0..30 {
        b.app.make(Action::Impress(crate::ui::impress::Op::New(1)));
    }
    b.app.make(Action::Impress(crate::ui::impress::Op::Mode(1)));
    b.paint();
    let grid = |b: &mut Bench| b.app.slides().unwrap().extra.grid;
    let (before, zoom) = (grid(&mut b), b.app.zoom_now());
    let [x, y, w, h] = before.area;
    let at = (x + w * 0.4, y + h / 2.);
    b.app.move_to(at.0, at.1);
    let ctrl = Mods { ctrl: true, ..Default::default() };
    b.app.wheel(0., 60., ctrl);
    b.paint();
    assert_eq!(grid(&mut b).n, before.n + 1);
    for _ in 0..3 {
        b.app.wheel(0., -20., ctrl);
    }
    assert_eq!(grid(&mut b).n, before.n);
    for _ in 0..40 {
        b.app.wheel(0., 60., ctrl);
        b.paint();
    }
    let small = grid(&mut b);
    assert!(small.cw >= 90. && small.cw < 110. && small.scroll_off >= 0., "{small:?}");
    for _ in 0..40 {
        b.app.wheel(0., -60., ctrl);
        b.paint();
    }
    assert!(grid(&mut b).n <= 2);
    // The usual one again, and the slide itself was not touched.
    b.app.make(Action::Zoom(0));
    b.paint();
    assert_eq!((grid(&mut b).n, b.app.zoom_now()), (before.n, zoom));
}
#[test]
fn the_tabs_of_the_sheets_move() {
    let mut b = Bench::new();
    b.app.make(Action::New);
    for _ in 0..30 {
        b.app.make(Action::NewSheet);
    }
    b.paint();
    let seen = |b: &Bench| b.app.areas.iter().filter_map(|a| if let Action::Sheet(i) = a.1 { Some(i) } else { None }).collect::<Vec<_>>();
    let c = b.app.areas.iter().find(|a| a.1 == Action::Sheet(2)).unwrap().0;
    b.app.move_to(c[0] + 5., c[1] + 5.);
    let y = b.app.sheet_view().unwrap().bar(true).0;
    for _ in 0..3 {
        b.app.wheel(0., 60., Mods::default());
    }
    b.paint();
    assert_eq!(seen(&b)[0], 3);
    // To the last ones and no further, and back.
    b.app.wheel(0., 6000., Mods::default());
    b.paint();
    let v = seen(&b);
    assert!(v.len() > 3 && v.contains(&30), "{v:?}");
    b.app.wheel(-60., 0., Mods::default());
    b.paint();
    assert_eq!(seen(&b)[0], v[0] - 1);
    assert_eq!(b.app.sheet_view().unwrap().bar(true).0, y);
}
#[test]
fn long_notes_move() {
    let mut b = Bench::presentation();
    b.paint();
    let n = b.app.slides().unwrap().position.notes;
    b.click(n[0] + 30., n[1] + 15.);
    b.paint();
    b.app.paste(&"uno dos tres ".repeat(400));
    b.paint();
    let down = |b: &mut Bench| b.app.slides().unwrap().extra.notes_sight.down;
    let end = down(&mut b);
    assert!(end > 100.);
    b.app.move_to(n[0] + 30., n[1] + 15.);
    // Typing, the wheel takes the cursor out of sight and it stays so until it moves.
    b.app.wheel(0., -1e4, Mods::default());
    b.paint();
    b.paint();
    assert_eq!(down(&mut b), 0.);
    b.app.key(Key::Char('x'), Mods::default(), Some("x"));
    b.paint();
    assert_eq!(down(&mut b), end);
    b.app.key(Key::Esc, Mods::default(), None);
    b.app.wheel(0., -30., Mods::default());
    b.paint();
    assert_eq!(down(&mut b), end - 30.);
    // A click puts the cursor where it is seen, and nothing jumps.
    b.click(n[0] + 30., n[1] + 40.);
    b.paint();
    let k = b.app.slides().unwrap().notes_field.as_ref().unwrap().cur;
    assert!(k > 1000 && down(&mut b) == end - 30., "{k}");
    // Another slide starts from the top.
    b.app.key(Key::Esc, Mods::default(), None);
    b.app.make(Action::Impress(crate::ui::impress::Op::New(1)));
    b.paint();
    assert_eq!(down(&mut b), 0.);
}
