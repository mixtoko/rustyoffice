use super::*;
use crate::ui::tests::Bench;
use presentation::anim::options::{Options, Repeat};
use presentation::animation::Effect;
use presentation::edit::Editor;

const W: usize = 320;
const H: usize = 180;

/// The show of a deck whose first slide has a red shape with the text «uno dos» and, over it, a
/// blue one.
fn show(prepare: impl FnOnce(&mut Editor, u32, u32)) -> Bench {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.prepare_slides().unwrap();
    let v = b.app.slides().unwrap();
    let e = v.editor.as_mut().unwrap();
    let red = e.insert_shape(0, 0, [100., 100., 200., 200.]).unwrap();
    e.set_color(0, &[red], false, Some(0xFF0000)).unwrap();
    let z = e.text_end(0, 0);
    e.write(0, red, 0, z, z, "uno dos", &[]).unwrap();
    let blue = e.insert_shape(0, 0, [250., 100., 100., 200.]).unwrap();
    e.set_color(0, &[blue], false, Some(0x0000FF)).unwrap();
    prepare(e, red, blue);
    b.paint();
    b.app.key(Key::F5, Mods { ctrl: false, shift: false, alt: false }, Some(""));
    b
}
fn frame(b: &mut Bench) -> Vec<u32> {
    let mut px = vec![0u32; W * H];
    b.app.paint_show(&mut Canvas::new(&mut px, W, H), W, H, 1.);
    px
}
fn next(b: &mut Bench) {
    b.app.key(Key::Right, Mods { ctrl: false, shift: false, alt: false }, Some(""));
    frame(b);
}
fn scene(b: &Bench) -> &Scene {
    match b.app.show.as_ref().and_then(|p| p.step.as_ref()).map(|s| &s.run) {
        Some(Run::Effects { scene: Some(s), .. }) => s,
        _ => panic!("nothing is playing"),
    }
}
fn at(s: &Scene, ms: f32) -> Vec<u32> {
    let mut px = vec![0u32; W * H];
    s.draw(&mut Canvas::new(&mut px, W, H), ms);
    px
}
fn count(px: &[u32], red: bool) -> usize {
    px.iter().filter(|p| if red { **p & 0xFFFFFF == 0xFF0000 } else { **p & 0xFFFFFF == 0x0000FF }).count()
}

/// A slide with effects fills the screen like one without them: at 1366×768 it left a column.
#[test]
fn no_edge_of_the_background() {
    for effect in [false, true] {
        let mut b = show(|e, red, _| {
            if effect {
                e.set_effect(0, &[red], Some((Effect::Fade, false))).unwrap();
            }
        });
        let (w, h) = (1366, 768);
        let mut px = vec![0u32; w * h];
        b.app.paint_show(&mut Canvas::new(&mut px, w, h), w, h, 1.);
        assert!((0..h).all(|y| px[y * w + w - 1] & 0xFFFFFF == 0xFFFFFF), "{effect}");
        assert!(px[(h - 1) * w..].iter().all(|p| p & 0xFFFFFF == 0xFFFFFF), "{effect}");
    }
}
#[test]
fn letters_come_in_one_by_one() {
    let b = show(|e, red, _| {
        e.set_effect(0, &[red], Some((Effect::Fade, false))).unwrap();
        e.set_animation_options(0, 0, &Options { text: TextBy::Letter, gap: 50, ..Options::default() }).unwrap();
    });
    let mut b = b;
    next(&mut b);
    let s = scene(&b);
    let Some(Layer::Moving(a)) = s.layers.first() else { panic!() };
    // Six letters; the shape itself comes in with the first.
    assert_eq!(a.n, 6);
    assert!(a.pieces.len() >= 6);
    // The last one waits for the five before.
    assert!((s.length - (500. + 5. * 250.)).abs() < 1., "{}", s.length);
    let ink = |ms: f32| at(s, ms).iter().filter(|p| **p & 0xFFFFFF != 0xFFFFFF).count();
    assert!(ink(0.) < ink(400.));
    let end = at(s, f32::INFINITY);
    drop(b.app.show.as_mut().unwrap().step.take());
    // It ends exactly where the slide at rest is.
    let rest = frame(&mut b);
    let far = end.iter().zip(&rest).filter(|(a, b)| (0..3).any(|k| ((**a >> (8 * k) & 255) as i32 - (**b >> (8 * k) & 255) as i32).abs() > 24)).count();
    assert!(far < W * H / 200, "{far}");
}

#[test]
fn what_repeats_until_the_end_of_the_slide_goes_on_and_lets_clicks_through() {
    let mut b = show(|e, red, blue| {
        e.set_effect(0, &[red], Some((Effect::Rotate, false))).unwrap();
        e.set_animation_options(0, 0, &Options { repeat: Repeat::UntilSlideEnd, ..Options::default() }).unwrap();
        e.set_effect(0, &[blue], Some((Effect::Fade, false))).unwrap();
        e.set_animation_timing(0, 0, 0, Some(20_000)).unwrap();
    });
    next(&mut b);
    assert!(scene(&b).endless && b.app.animating());
    b.app.advance_step(23_000);
    frame(&mut b);
    assert!(b.app.animating(), "it keeps turning");
    assert!(!b.app.show.as_ref().unwrap().busy(), "and the next click is free");
    next(&mut b);
    assert_eq!(b.app.show.as_ref().unwrap().click, 2);
    // The one that goes on is still in the scene, begun before it.
    let s = scene(&b);
    assert_eq!(s.plays.len(), 2);
    assert!(s.plays[0].since < -20_000.);
}

#[test]
fn a_black_screen_hides_what_is_moving() {
    let mut b = show(|e, red, _| {
        e.set_effect(0, &[red], Some((Effect::Rotate, false))).unwrap();
        e.set_animation_options(0, 0, &Options { repeat: Repeat::UntilSlideEnd, ..Options::default() }).unwrap();
    });
    next(&mut b);
    b.app.advance_step(23_000);
    let press = |b: &mut Bench| {
        b.app.key(Key::Char('b'), Mods::default(), Some("b"));
        frame(b)
    };
    assert!(press(&mut b).iter().all(|p| p & 0xFFFFFF == 0));
    assert!(!b.app.animating(), "nothing to paint meanwhile");
    assert!(press(&mut b).iter().any(|p| p & 0xFFFFFF == 0xFFFFFF));
    assert!(b.app.animating(), "it goes on turning");
}

#[test]
fn nothing_is_asked_for_once_it_stops() {
    let mut b = show(|e, red, _| {
        e.set_effect(0, &[red], Some((Effect::Wipe(Direction::Left), false))).unwrap();
        e.set_animation_timing(0, 0, 0, Some(60_000)).unwrap();
    });
    assert!(!b.app.animating());
    next(&mut b);
    assert!(b.app.animating());
    b.app.advance_step(60_000);
    frame(&mut b);
    assert!(!b.app.animating());
}

#[test]
fn what_is_over_a_moving_shape_stays_over_it() {
    let mut b = show(|e, red, _| e.set_effect(0, &[red], Some((Effect::FlyIn(Direction::Left), false))).unwrap());
    let before = count(&frame(&mut b), false);
    next(&mut b);
    let s = scene(&b);
    assert!(matches!(s.layers[..], [Layer::Moving(_), Layer::Still(..)]));
    for ms in [0., 200., 400., 1e6] {
        assert_eq!(count(&at(s, ms), false), before, "at {ms}");
    }
    assert!(count(&at(s, 0.), true) == 0 && count(&at(s, 1e6), true) > 0);
}

#[test]
fn rewinding_leaves_things_as_they_were() {
    let mut b = show(|e, red, _| {
        e.set_effect(0, &[red], Some((Effect::MotionPath(0, 300), false))).unwrap();
        e.set_animation_options(0, 0, &Options { rewind: true, smooth_start: true, smooth_end: true, ..Options::default() }).unwrap();
        e.set_animation_timing(0, 0, 0, Some(60_000)).unwrap();
    });
    let before = frame(&mut b);
    next(&mut b);
    assert!(at(scene(&b), 36_000.) != before);
    b.app.advance_step(60_000);
    assert!(frame(&mut b) == before);
}

#[test]
fn sounds_are_asked_for_once_when_their_effect_begins() {
    let wav = || {
        let mut w = b"RIFF\x64\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x40\0\0\0".to_vec();
        w.extend([128; 64]);
        w
    };
    let mut b = show(|e, red, _| {
        e.set_effect(0, &[red], Some((Effect::Fade, false))).unwrap();
        e.set_animation_timing(0, 0, 60, Some(100)).unwrap();
        e.set_animation_sound(0, 0, Some((wav(), "a.wav".into()))).unwrap();
        e.set_transition_sound(&[0], Some((wav(), "b.wav".into()))).unwrap();
    });
    let asked = |b: &Bench| b.app.show.as_ref().unwrap().sound.asked;
    frame(&mut b);
    let begin = asked(&b);
    assert_eq!(begin, 1, "the slide's own");
    next(&mut b);
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(40));
        frame(&mut b);
    }
    assert_eq!(asked(&b), begin + 1);
}

#[test]
fn every_effect_of_the_catalogue_plays_and_ends_at_rest() {
    use presentation::anim::presets as p;
    let mut all: Vec<(Effect, bool)> = vec![];
    for x in p::IN_OUTS {
        all.extend([(p::first_choice(p::in_out(x.0, 0)), false), (p::first_choice(p::in_out(x.0, 0)), true)]);
    }
    all.extend(p::EMPHASES.iter().map(|x| (p::first_choice(p::emphasis(x.0, 0)), false)));
    all.extend(p::COLOURS.iter().map(|x| (Effect::Color(x.0, 0x00FF00), false)));
    all.extend(p::PATHS.iter().map(|x| (Effect::Path(x.0), false)));
    for (x, output) in all {
        let mut b = show(|e, red, _| e.set_effect(0, &[red], Some((x, output))).unwrap());
        let start = frame(&mut b);
        next(&mut b);
        if b.app.show.as_ref().unwrap().step.is_none() {
            // Those that happen at once.
            assert!(matches!(x, Effect::Appear | Effect::Emphasis(9, _)) && frame(&mut b) != start, "{x:?}");
            continue;
        }
        let s = scene(&b);
        assert!(s.length > 0. && !s.endless, "{x:?}");
        let last = at(s, 1e9);
        let moves = [0.1f32, 0.3, 0.5, 0.7, 0.9].iter().any(|k| at(s, s.length * k) != start);
        assert!(moves, "{x:?} {output} shows something");
        b.app.show.as_mut().unwrap().step = None;
        let rest = frame(&mut b);
        let far = last.iter().zip(&rest).filter(|(a, b)| (0..3).any(|k| ((**a >> (8 * k) & 255) as i32 - (**b >> (8 * k) & 255) as i32).abs() > 60)).count();
        assert!(far < W * H / 100, "{x:?} {output}: {far} pixels jump at the end");
    }
}

/// Those of the letters: thicker, underlined or in another colour, in two pictures made once.
#[test]
fn the_look_of_the_letters_changes() {
    let play = |x: Effect| {
        let mut b = show(|e, red, _| e.set_effect(0, &[red], Some((x, false))).unwrap());
        let start = frame(&mut b);
        next(&mut b);
        (b, start)
    };
    // What is not red nor blue nor the paper is letters.
    let ink = |px: &[u32]| px.iter().filter(|p| !matches!(**p & 0xFFFFFF, 0xFF0000 | 0x0000FF | 0xFFFFFF | 0)).count();
    // Bold for a moment, and as it was.
    let (b, start) = play(Effect::Emphasis(10, 0));
    let s = scene(&b);
    let was = at(s, 0.);
    assert!([500., 1500., 1e9].iter().all(|ms| at(s, *ms) == was));
    assert!(ink(&at(s, 1100.)) > ink(&was));
    drop(start);
    // Letter by letter, 25 ms or more apart, and it stays.
    for x in [Effect::Emphasis(15, 0), Effect::Emphasis(18, 0), Effect::Color(16, 0x00FF00)] {
        let (mut b, start) = play(x);
        let s = scene(&b);
        let was = at(s, 0.);
        let differ = |ms: f32| at(s, ms).iter().zip(&was).filter(|(a, b)| a != b).count();
        let (some, all) = (differ(30.), differ(1e9));
        assert!(some < all, "{x:?}: {some} {all}");
        assert_eq!(count(&at(s, 1e9), false), count(&was, false), "{x:?}: only the letters");
        b.app.show.as_mut().unwrap().step = None;
        assert_ne!(frame(&mut b), start, "{x:?} stays");
    }
}

/// The red shape and the blue one in a group, with another red one between them that is animated.
fn grouped(prepare: impl FnOnce(&mut Editor, u32, u32)) -> Bench {
    show(|e, red, blue| {
        let (a, b, c) = ([100., 100., 200., 200.], [150., 150., 170., 100.], [250., 100., 100., 200.]);
        e.set_color(0, &[red], false, Some(0x00FF00)).unwrap();
        let mid = e.insert_shape(0, 0, b).unwrap();
        e.set_color(0, &[mid], false, Some(0xFF0000)).unwrap();
        e.stack(0, &[mid, blue]).unwrap();
        let g = e.group_shapes(0, &[(red, a), (mid, b), (blue, c)]).unwrap();
        prepare(e, g, mid);
    })
}

#[test]
fn a_shape_of_a_group_moves_among_the_others() {
    let mut b = grouped(|e, g, mid| {
        e.enter_group(0, g).unwrap();
        e.set_effect(0, &[mid], Some((Effect::Fade, false))).unwrap();
        // The show does not need the group to be left.
    });
    let before = frame(&mut b);
    let blue = count(&before, false);
    assert!(count(&before, true) == 0 && blue > 0);
    next(&mut b);
    let s = scene(&b);
    assert!(matches!(s.layers[..], [Layer::Moving(_), Layer::Still(..)]), "{}", s.layers.len());
    let end = at(s, 1e6);
    assert!(count(&end, true) > 0 && count(&end, false) == blue, "over the green one and under the blue one");
    b.app.advance_step(60_000);
    assert_eq!(count(&frame(&mut b), false), blue);
}

#[test]
fn a_group_takes_its_shapes_with_it() {
    let mut b = grouped(|e, g, mid| {
        e.set_effect(0, &[g], Some((Effect::MotionPath(300, 0), false))).unwrap();
        e.enter_group(0, g).unwrap();
        e.set_effect(0, &[mid], Some((Effect::Fade, true))).unwrap();
        e.leave_groups();
    });
    let before = frame(&mut b);
    let reds = |px: &[u32]| {
        let v: Vec<usize> = (0..px.len()).filter(|i| px[*i] & 0xFFFFFF == 0xFF0000).map(|i| i % W).collect();
        (v.iter().min().copied(), v.len())
    };
    let (from, n) = reds(&before);
    next(&mut b);
    // The group goes as a whole: its shape is still part of it.
    assert_eq!(scene(&b).layers.len(), 1);
    b.app.advance_step(60_000);
    let (to, m) = reds(&frame(&mut b));
    assert!(to.unwrap().abs_diff(from.unwrap() + W * 3 / 10) <= 1 && m.abs_diff(n) < n / 10 + 20, "{from:?} {to:?} {n} {m}");
    next(&mut b);
    // It goes out where the group is now.
    let first = at(scene(&b), 0.);
    assert!(reds(&first).0.unwrap().abs_diff(to.unwrap()) <= 1);
    b.app.advance_step(60_000);
    assert_eq!(reds(&frame(&mut b)).1, 0);
}

#[test]
fn shapes_are_dimmed_or_hidden_after_their_effect() {
    use presentation::anim::options::After;
    let mut b = show(|e, red, blue| {
        for (k, (id, effect, after)) in [
            (red, Effect::Fade, After { dim: Some(0x00FF00), next: true }),
            (blue, Effect::Pulse, After { dim: None, next: false }),
            (red, Effect::Rotate, After { dim: None, next: true }),
            (blue, Effect::Appear, After { dim: None, next: true }),
        ]
        .into_iter()
        .enumerate()
        {
            // An entrance would take the place of the emphasis of the same shape.
            e.set_effect(0, &[id], Some((effect, false))).unwrap();
            e.set_animation_options(0, k, &Options { after: Some(after), ..Options::default() }).unwrap();
        }
    });
    let green = |px: &[u32]| px.iter().filter(|p| **p & 0xFFFFFF == 0x00FF00).count();
    let finish = |b: &mut Bench| {
        b.app.advance_step(60_000);
        frame(b)
    };
    next(&mut b);
    let px = finish(&mut b);
    assert!(count(&px, true) > 500 && green(&px) == 0, "it keeps its colour until the next click");
    // The next click dims it at once, while the other one still moves.
    next(&mut b);
    let px = at(scene(&b), 1.);
    assert!(green(&px) > 500 && count(&px, true) == 0);
    let px = finish(&mut b);
    assert!(green(&px) > 500 && count(&px, false) == 0, "hidden as soon as it ends");
    // Dimmed while it turns, and gone with the next click.
    next(&mut b);
    assert!(green(&at(scene(&b), 100.)) > 300);
    assert!(green(&finish(&mut b)) > 300);
    // What appears takes no time, so there is nothing to wait for.
    next(&mut b);
    let px = frame(&mut b);
    assert!(green(&px) == 0 && count(&px, false) > 500);
    // Going back leaves each thing as it was.
    b.app.key(Key::Left, Mods::default(), Some(""));
    let px = frame(&mut b);
    assert!(green(&px) > 300 && count(&px, false) == 0);
}

#[test]
fn a_text_without_a_box_is_dimmed_in_its_letters() {
    let mut f = render::Fonts::default();
    let face = f.find("Carlito", false, false);
    let text = Command::Text { x: 0., y: 20., size: 10., color: 0, shape: f.shape_text(&face, "uno"), rotation: 0. };
    let back = Command::Rect { x: 0., y: 0., w: 9., h: 9., color: 1 };
    let dim = [(play::Part::Most, Recolor::To(7))];
    let of = |c: &Command| match c {
        Command::Text { color, .. } | Command::Rect { color, .. } | Command::Line { color, .. } => *color,
        _ => panic!(),
    };
    assert_eq!(colours(&[text.clone()], &dim).iter().map(of).collect::<Vec<_>>(), [7]);
    assert_eq!(colours(&[back, text], &dim).iter().map(of).collect::<Vec<_>>(), [7, 0]);
    let line = Command::Line { x0: 0., y0: 0., x1: 9., y1: 9., thickness: 1., color: 3, dash: render::Dash::Solid };
    assert_eq!(colours(&[line], &dim).iter().map(of).collect::<Vec<_>>(), [7]);
}

/// Thousands of effects with the previous one on the same shape: neither hung nor out of memory.
#[test]
fn many_effects_on_one_shape_do_not_hang() {
    for different in [false, true] {
        let mut b = show(|e, red, _| e.set_effect(0, &[red], Some((Effect::Fade, false))).unwrap());
        next(&mut b);
        let step = b.app.show.as_ref().unwrap().step.as_ref().unwrap();
        let Run::Effects { plays, .. } = &step.run else { panic!() };
        let one = plays[0].clone();
        let plays: Vec<Playing> = (0..20_000).map(|k| Playing { since: if different { k as f32 } else { 0. }, ..one.clone() }).collect();
        let anim = b.app.show.as_ref().unwrap().anim.as_ref().unwrap();
        let t = testdir::CpuTimer::start();
        let s = Scene::build(anim, 0, plays, vec![], W, H, &mut Painter::default());
        at(&s, 250.);
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    }
}
/// Nor do many shapes with hundreds of effects each.
#[test]
fn many_effects_on_many_shapes_do_not_hang() {
    let mut shapes = vec![];
    let mut b = show(|e, _, _| {
        shapes = (0..100).map(|k| e.insert_shape(0, 0, [k as f32, 20., 30., 30.]).unwrap()).collect();
        e.set_effect(0, &shapes, Some((Effect::Fade, false))).unwrap();
    });
    next(&mut b);
    let step = b.app.show.as_ref().unwrap().step.as_ref().unwrap();
    let Run::Effects { plays, .. } = &step.run else { panic!() };
    assert_eq!(plays.len(), shapes.len());
    // Just under what one shape alone could take.
    let plays: Vec<Playing> = plays.iter().flat_map(|p| (0..270).map(move |k| Playing { since: k as f32, ..p.clone() })).collect();
    let anim = b.app.show.as_ref().unwrap().anim.as_ref().unwrap();
    let t = testdir::CpuTimer::start();
    let s = Scene::build(anim, 0, plays, vec![], W, H, &mut Painter::default());
    at(&s, 250.);
    println!("{:?}", t.elapsed());
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
}
