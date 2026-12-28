//! The show with what chains of edits leave: it goes on, back and elsewhere at random, and it always
//! shows what is there; when it ends, the presentation is as it was.
use super::*;
use crate::ui::impress::SlidesView;
use crate::ui::tests::Bench;
use presentation::animation::{Effect, Start};
use presentation::edit::Editor;

#[allow(dead_code)]
#[path = "../../../interop/tests/random/deck.rs"]
mod deck;

const W: usize = 160;
const H: usize = 90;
const NONE: Mods = Mods { ctrl: false, shift: false, alt: false };

fn bench(e: Editor) -> Bench {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    *b.app.slides().unwrap() = SlidesView::fresh(e);
    b.paint();
    b
}
/// Slides with `ways` of a shape each, that come in as they say.
fn come_in(ways: &[&[Start]]) -> Bench {
    let mut e = Editor::blank();
    for (i, ways) in ways.iter().enumerate() {
        if i > 0 {
            e.new_slide(Some(i - 1), 5).unwrap();
        }
        for (k, s) in ways.iter().enumerate() {
            let id = e.insert_shape(i, 0, [100. + 150. * k as f32, 100., 100., 100.]).unwrap();
            e.set_effect(i, &[id], Some((Effect::Fade, false))).unwrap();
            e.set_animation_start(i, k, *s).unwrap();
        }
    }
    bench(e)
}
fn frame(b: &mut Bench) -> Vec<u32> {
    let mut px = vec![0u32; W * H];
    b.app.paint_show(&mut Canvas::new(&mut px, W, H), W, H, 1.);
    px
}
/// Paints until nothing that ends is halfway.
fn settle(b: &mut Bench) -> Vec<u32> {
    for _ in 0..20 {
        frame(b);
        match b.app.show.as_ref().and_then(|p| p.step.as_ref()).map(|s| &s.run) {
            Some(Run::Effects { scene: Some(s), .. }) if s.endless && s.settled() => break,
            Some(_) if b.app.show.as_ref().is_some_and(|p| p.screen.is_none()) => b.app.advance_step(600_000),
            Some(_) => break,
            None => break,
        }
    }
    frame(b)
}
fn key(b: &mut Bench, k: Key) {
    b.app.key(k, NONE, Some(""));
}
fn at(b: &Bench) -> (usize, usize) {
    b.app.show.as_ref().map_or((99, 99), |p| (p.order.get(p.i).copied().unwrap_or(98), p.click))
}

#[test]
fn back_on_the_first_slide_does_not_go_on() {
    let mut b = come_in(&[&[Start::Click, Start::Click]]);
    key(&mut b, Key::F5);
    settle(&mut b);
    key(&mut b, Key::Left);
    settle(&mut b);
    assert_eq!(at(&b), (0, 0));
}

#[test]
fn what_starts_by_itself_does_so_each_time_the_slide_comes() {
    let mut b = come_in(&[&[Start::WithPrevious, Start::Click], &[]]);
    key(&mut b, Key::F5);
    settle(&mut b);
    assert_eq!(at(&b), (0, 1));
    key(&mut b, Key::Home);
    settle(&mut b);
    assert_eq!(at(&b), (0, 1), "the same slide again");
    // But not when one goes back over it: it could not be left.
    for k in [Key::Right, Key::Right, Key::Left, Key::Left, Key::Left] {
        key(&mut b, k);
        settle(&mut b);
    }
    assert_eq!(at(&b), (0, 0));
}

#[test]
fn a_hidden_slide_is_shown_from_it_and_one_goes_back_from_it() {
    let mut b = come_in(&[&[], &[Start::WithPrevious], &[], &[]]);
    b.app.slides().unwrap().editor.as_mut().unwrap().hide(1, true).unwrap();
    b.app.slides().unwrap().go_to(1).unwrap();
    b.paint();
    b.app.key(Key::F5, Mods { shift: true, ..NONE }, Some(""));
    settle(&mut b);
    assert_eq!(at(&b), (1, 1), "the one in view");
    key(&mut b, Key::Esc);
    // Jumping back to one that was not in the show: the last one viewed is the one left.
    key(&mut b, Key::F5);
    for k in [Key::Right, Key::Right, Key::Char('2'), Key::Enter] {
        settle(&mut b);
        key(&mut b, k);
    }
    settle(&mut b);
    assert_eq!((at(&b), b.app.show.as_ref().unwrap().extra.last), ((1, 1), Some(3)));
}

#[test]
fn a_trigger_can_be_clicked_again_and_only_when_it_is_seen() {
    let mut e = Editor::blank();
    e.new_slide(Some(0), 5).unwrap();
    let button = e.insert_shape(1, 0, [100., 100., 100., 100.]).unwrap();
    let answer = e.insert_shape(1, 0, [400., 100., 100., 100.]).unwrap();
    e.set_effect(1, &[answer], Some((Effect::Fade, false))).unwrap();
    e.set_animation_trigger(1, 0, Some(button)).unwrap();
    e.new_slide(Some(1), 5).unwrap();
    let mut b = bench(e);
    key(&mut b, Key::F5);
    key(&mut b, Key::Right);
    settle(&mut b);
    let (w, h) = b.app.slides().unwrap().size_of(1);
    let s = (W as f32 / w).min(H as f32 / h);
    let (x, y) = (150. * s, 150. * s);
    b.app.show_click(x, y);
    // Halfway through its effect and after it: neither goes on to the next slide.
    frame(&mut b);
    b.app.show_click(x, y);
    settle(&mut b);
    b.app.show_click(x, y);
    settle(&mut b);
    assert_eq!(at(&b), (1, 3));
    // One that has gone is not there to be clicked.
    b.app.end_show();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    e.set_effect(1, &[button], Some((Effect::Fade, true))).unwrap();
    b.app.slides().unwrap().go_to(1).unwrap();
    b.app.key(Key::F5, Mods { shift: true, ..NONE }, Some(""));
    settle(&mut b);
    key(&mut b, Key::Right);
    settle(&mut b);
    assert_eq!(at(&b), (1, 1));
    b.app.show_click(x, y);
    assert_eq!(at(&b), (2, 0));
}

/// The click of the trigger and that of the slide leave the show after as many clicks.
#[test]
fn a_trigger_after_going_back_shows_its_own() {
    let mut e = Editor::blank();
    let v: Vec<u32> = [100., 300., 500.].iter().map(|x| e.insert_shape(0, 0, [*x, 100., 100., 100.]).unwrap()).collect();
    for id in &v[1..] {
        e.set_effect(0, &[*id], Some((Effect::Appear, false))).unwrap();
    }
    e.set_animation_trigger(0, 1, Some(v[0])).unwrap();
    let mut b = bench(e);
    key(&mut b, Key::F5);
    settle(&mut b);
    key(&mut b, Key::Right);
    let other = settle(&mut b);
    key(&mut b, Key::Left);
    let (w, h) = b.app.slides().unwrap().size_of(0);
    let s = (W as f32 / w).min(H as f32 / h);
    b.app.show_click(150. * s, 150. * s);
    assert_eq!(at(&b), (0, 1));
    assert!(settle(&mut b) != other);
}

#[test]
fn shows_at_random() {
    let seeds = std::env::var("SHOW_SEEDS").ok().and_then(|s| s.split_once("..").map(|(a, b)| a.parse().unwrap()..b.parse().unwrap())).unwrap_or(0..24u64);
    let mut bad = vec![];
    for seed in seeds {
        // Its slides may say the time: what was drawn before the minute changed is not what there is
        // after it. Only then is it tried again.
        let minute = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() / 60;
        let mut r;
        loop {
            let began = minute();
            r = std::panic::catch_unwind(|| one(seed));
            if matches!(r, Ok(Ok(()))) || began == minute() {
                break;
            }
        }
        match r {
            Ok(Ok(())) => {}
            Ok(Err(s)) => bad.push(format!("{seed}: {s}")),
            Err(p) => bad.push(format!("{seed}: panic {:?}", p.downcast_ref::<String>().cloned().or(p.downcast_ref::<&str>().map(|s| s.to_string())))),
        }
    }
    assert!(bad.is_empty(), "{} faults\n{}", bad.len(), bad.join("\n"));
}
fn one(seed: u64) -> Result<(), String> {
    let mut nothing = vec![];
    let e = deck::made(seed, false, &|_| false, &mut nothing);
    let other = deck::made(seed + 7000, false, &|_| false, &mut nothing);
    let mut w = deck::Desk::new(e, other, false);
    for k in 0..15 {
        w.step(seed, k);
    }
    let mut b = bench(w.e);
    let v = b.app.slides().unwrap();
    let before = v.bytes()?;
    let n = v.num();
    let mut d = deck::Dice::new(seed, 77);
    v.go_to(d.roll(n))?;
    let from = b.app.slides().unwrap().current;
    let here = d.roll(2) == 0;
    b.app.key(Key::F5, Mods { shift: here, ..NONE }, Some(""));
    if b.app.show.is_none() {
        let v = b.app.slides().unwrap();
        return if (0..n).all(|i| v.hidden(i)) && !here { Ok(()) } else { Err("it does not begin".into()) };
    }
    if here && at(&b).0 != from {
        return Err(format!("from {from} it begins at {:?}", at(&b)));
    }
    let mut did = vec![];
    for _ in 0..30 {
        let was = at(&b);
        let what = d.roll(12);
        did.push(what);
        match what {
            0..=3 => key(&mut b, Key::Right),
            4 | 5 => key(&mut b, Key::Left),
            6 => key(&mut b, Key::Home),
            7 => {
                key(&mut b, Key::Char(char::from(b'1' + d.roll(n.min(9)) as u8)));
                key(&mut b, Key::Enter);
            }
            8 => key(&mut b, Key::Char('b')),
            _ => {
                b.app.show_click(d.roll(W) as f32, d.roll(H) as f32);
            }
        }
        let Some(p) = b.app.show.as_ref() else { break };
        if p.i > p.order.len() {
            return Err(format!("{did:?}: at {} of {}", p.i, p.order.len()));
        }
        if matches!(what, 4 | 5) && p.order.get(p.i).is_some_and(|k| *k == was.0) && p.click > was.1 {
            return Err(format!("{did:?}: back went from {was:?} to {:?}", at(&b)));
        }
        // Sometimes with a click before the last one has been drawn or has ended.
        match d.roll(4) {
            0 => continue,
            1 => {
                frame(&mut b);
                continue;
            }
            _ => {}
        }
        let seen = settle(&mut b);
        let Some(p) = b.app.show.as_mut() else { break };
        let (k, click) = (p.order.get(p.i).copied(), p.click);
        if p.step.is_some() || p.screen.is_some() {
            continue;
        }
        let fired: Vec<usize> = p.fired.iter().filter(|f| Some(f.0) == k).map(|f| f.2).collect();
        if fired.iter().any(|f| *f >= click) {
            return Err(format!("{did:?}: played {fired:?} and it is at {click}"));
        }
        // What is seen is what there is, drawn again from nothing.
        (p.frame, p.anim) = (None, None);
        if frame(&mut b) != seen {
            return Err(format!("{did:?}: at {k:?} {click} something else is seen"));
        }
        if let Some(k) = k {
            let steps = b.app.show_steps(k);
            if click > steps {
                return Err(format!("{did:?}: {click} clicks of {steps}"));
            }
        }
    }
    let last = b.app.show.as_ref().and_then(|p| p.order.get(p.i).copied());
    b.app.end_show();
    b.paint();
    let v = b.app.slides().ok_or("no slides")?;
    if last.is_some_and(|k| k != v.current) {
        return Err(format!("{did:?}: it ends at {last:?} and the editor is at {}", v.current));
    }
    if v.bytes()? != before {
        return Err(format!("{did:?}: the presentation is another"));
    }
    Ok(())
}
