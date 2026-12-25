use super::*;
use crate::animation::Effect;
use crate::ClickAction;

/// Slides with a title and a line, each different.
fn deck(n: usize) -> Editor {
    let mut e = Editor::blank();
    for k in 1..n {
        e.new_slide(Some(k - 1), 1).unwrap();
    }
    for k in 0..n {
        let v = e.draw(k, &mut Fonts::default()).unwrap().1;
        for (s, t) in v.iter().zip([format!("Slide {}", ["one", "two", "three", "four", "five", "six", "seven"][k % 7]), format!("about {} and {}", ["bread", "wine", "olives", "rice", "salt", "figs", "eggs"][k % 7], k)]) {
            e.write(k, s.id, s.text.as_ref().unwrap().body, BodyPos::default(), BodyPos::default(), &t, &[]).unwrap();
        }
    }
    again(&mut e)
}
fn again(e: &mut Editor) -> Editor {
    Editor::new(e.bytes().unwrap()).unwrap()
}
fn body(e: &mut Editor, k: usize) -> (u32, u32) {
    let v = e.draw(k, &mut Fonts::default()).unwrap().1;
    (v[1].id, v[1].text.as_ref().unwrap().body)
}
fn say(e: &mut Editor, k: usize, s: &str) {
    let (id, b) = body(e, k);
    e.write(k, id, b, BodyPos::default(), BodyPos::default(), s, &[]).unwrap();
}
fn titles(e: &mut Editor) -> String {
    (0..e.num()).map(|k| e.title(k).trim_start_matches("Slide ").to_string()).collect::<Vec<_>>().join(" ")
}
fn diff(a: &mut Editor, b: &mut Editor) -> Comparison {
    a.compare(b, &|| false).unwrap()
}
/// The rows, in short: `=2>3 text` is slide 2 here and 3 there.
fn short(c: &Comparison) -> Vec<String> {
    let n = |x: Option<usize>| x.map_or("-".into(), |k| k.to_string());
    let what = |x: &Changes| [(x.text, " text"), (x.look, " look"), (x.notes, " notes"), (x.motion, " motion"), (x.comments, " comments"), (x.hidden, " hidden"), (x.layout, " layout")].iter().filter(|w| w.0).map(|w| w.1).collect::<String>();
    c.rows.iter().map(|r| format!("{}>{}{}{}", n(r.here), n(r.there), if r.moved { " moved" } else { "" }, what(&r.changes))).collect()
}

#[test]
fn the_same_presentation_has_no_differences() {
    let mut a = deck(5);
    let mut b = again(&mut a);
    let c = diff(&mut a, &mut b);
    assert!(c.rows.is_empty() && c.same == 5 && !c.design, "{c:?}");
    // Nor after writing something and taking it away, in more pieces.
    say(&mut b, 2, "x");
    let (id, t) = body(&mut b, 2);
    b.delete_text(2, id, t, BodyPos::default(), BodyPos { p: 0, i: 1 }).unwrap();
    assert!(diff(&mut a, &mut b).rows.is_empty());
}

#[test]
fn what_was_added_removed_moved_and_changed() {
    let mut a = deck(6);
    let mut b = again(&mut a);
    say(&mut b, 1, "More ");
    b.set_notes(2, "Say hello").unwrap();
    b.move_slides(&[5], 0).unwrap();
    b.delete_slide(4).unwrap();
    b.new_slide(Some(4), 1).unwrap();
    // six one two* three(notes) five new
    let mut b = again(&mut b);
    let c = diff(&mut a, &mut b);
    assert_eq!(short(&c), ["5>0 moved", "1>2 text", "2>3 notes", "3>-", "->5"]);
    assert_eq!(c.same, 2);
    // The other way round.
    assert_eq!(short(&diff(&mut b, &mut a)), ["2>1 text", "3>2 notes", "->3", "5>-", "0>5 moved"]);
    // Each kind of change.
    let mut b = again(&mut a);
    let (id, _) = body(&mut b, 0);
    b.set_effect(0, &[id], Some((Effect::Fade, false))).unwrap();
    b.hide(1, true).unwrap();
    b.set_color(2, &[id], false, Some(0x336699)).unwrap();
    b.insert_shape(3, 0, [10., 10., 50., 50.]).unwrap();
    assert_eq!(short(&diff(&mut a, &mut b)), ["0>0 motion", "1>1 hidden", "2>2 look", "3>3 look"]);
}

#[test]
fn nothing_in_common_and_empty_slides() {
    let mut a = deck(3);
    let mut b = Editor::blank();
    b.new_slide(Some(0), 6).unwrap();
    let c = diff(&mut a, &mut b);
    assert_eq!((c.rows.len(), c.same), (5, 0), "{:?}", short(&c));
    // All of it comes, and what there was goes.
    a.bring(&mut b, &c, &[0, 1, 2, 3, 4], true).unwrap();
    assert_eq!(a.num(), 2);
    assert!(diff(&mut a, &mut b).rows.is_empty());
    // Many equal ones are not told apart, and none is moved.
    let mut b = again(&mut a);
    b.duplicate_slides(&[0, 1]).unwrap();
    let c = diff(&mut a, &mut b);
    assert!(c.rows.len() == 2 && c.rows.iter().all(|r| r.here.is_none()), "{:?}", short(&c));
    assert!(a.compare(&mut b, &|| true).is_err());
}

#[test]
fn what_is_chosen_comes_in_one_step() {
    let mut a = deck(6);
    let mut b = again(&mut a);
    say(&mut b, 1, "More ");
    b.move_slides(&[5], 0).unwrap();
    b.delete_slide(4).unwrap();
    b.new_slide(Some(4), 1).unwrap();
    let mut b = again(&mut b);
    let c = diff(&mut a, &mut b);
    assert_eq!(short(&c), ["5>0 moved", "1>2 text", "3>-", "->5"]);
    let before = titles(&mut a);
    for (chosen, want) in [
        (vec![], "one two three four five six"),
        (vec![0], "six one two three four five"),
        (vec![1], "one two three four five six"),
        (vec![2], "one two three five six"),
        (vec![3], "one two three four five  six"),
        (vec![0, 1, 2, 3], "six one two three five "),
    ] {
        let at = a.bring(&mut b, &c, &chosen, true).unwrap();
        assert_eq!(titles(&mut a), want, "{chosen:?}");
        assert_eq!(at.len(), chosen.iter().filter(|k| **k != 2).count());
        // Saved and read, only the rest is different.
        let mut s = again(&mut a);
        assert_eq!(titles(&mut s), want);
        assert_eq!(diff(&mut s, &mut b).rows.len(), 4 - chosen.len(), "{chosen:?}: {:?}", short(&diff(&mut s, &mut b)));
        if !chosen.is_empty() {
            a.undo(false);
            assert_eq!(titles(&mut a), before);
            a.undo(true);
            assert_eq!(titles(&mut a), want);
            a.undo(false);
        }
    }
    // It is not the one that was compared any more.
    a.delete_slides(&[4, 5]).unwrap();
    assert!(a.bring(&mut b, &c, &[0], true).is_err());
}

/// What led to a slide leads to the one that takes its place, and it stays in its shows.
#[test]
fn links_shows_and_sections_follow_the_new_slide() {
    let mut a = deck(4);
    let (id, _) = body(&mut a, 0);
    a.set_click_action(0, &[id], Some(&ClickAction::Slide(2))).unwrap();
    a.add_section(2, "Last", "First").unwrap();
    a.set_show_settings(&ShowSettings { custom: vec![CustomShow { name: "Short".into(), slides: vec![2, 0] }], ..Default::default() }).unwrap();
    let mut a = again(&mut a);
    let mut b = again(&mut a);
    say(&mut b, 2, "More ");
    let (id, _) = body(&mut b, 2);
    // And this one, to another that does not come.
    b.set_click_action(2, &[id], Some(&ClickAction::Slide(1))).unwrap();
    let c = diff(&mut a, &mut b);
    assert_eq!(short(&c).len(), 1);
    a.bring(&mut b, &c, &[0], true).unwrap();
    for e in [&mut again(&mut a), &mut a] {
        let to = |e: &mut Editor, i: usize| {
            let p = e.draw(i, &mut Fonts::default()).unwrap().0;
            p.links.iter().filter_map(|l| e.action_of(&l.target)).collect::<Vec<_>>()
        };
        assert_eq!(to(e, 0), [ClickAction::Slide(2)]);
        assert_eq!(to(e, 2), [ClickAction::Slide(1)]);
        assert_eq!(e.show_settings().custom[0].slides, [2, 0]);
        assert_eq!((e.section_name(2), e.section_of(2)), (Some("Last"), 2..4));
        assert!(diff(e, &mut b).rows.is_empty());
    }
}

#[test]
fn another_design_is_said_once() {
    let mut a = deck(3);
    let mut b = again(&mut a);
    b.set_background(MASTER, Background::Color(0x203040)).unwrap();
    let mut b = again(&mut b);
    let c = diff(&mut a, &mut b);
    assert!(c.design && c.rows.is_empty(), "{:?}", short(&c));
}

#[test]
fn long_presentations_do_not_take_long() {
    let mut a = deck(300);
    let mut b = again(&mut a);
    b.move_slides(&[250], 3).unwrap();
    let t = testdir::CpuTimer::start();
    let c = diff(&mut a, &mut b);
    assert!(t.elapsed().as_secs_f32() < 10.);
    assert!(c.same == 299 && c.rows.len() == 1 && c.rows[0].moved, "{:?}", short(&c));
}

/// Slides of 400 words out of `all`, no two of the same presentation alike.
fn prints(n: usize, all: u64, from: u64) -> Vec<Print> {
    (0..n as u64)
        .map(|k| {
            let k = k + from;
            let mut words: Vec<u64> = if all == 0 { (0..400).map(|w| hash(&(k, w))).collect() } else { (0..400).map(|w| hash(&((w * 7919 + k * (w % 13 + 1)) % all))).collect() };
            words.sort_unstable();
            Print { sid: k as u32, title: format!("{k}"), words, text: k, look: 0, notes: 0, motion: 0, comments: 0, hidden: false, layout: String::new(), design: 0 }
        })
        .collect()
}
#[test]
#[ignore = "a measure"]
fn time_of_the_most_slides() {
    for all in [0, 400, 1000, 20_000] {
        let (a, b) = (prints(5000, all, 0), prints(5000, all, 1_000_000));
        let t = testdir::CpuTimer::start();
        let n = pair(&a, &b, &|| false).unwrap().len();
        eprintln!("{all}: {n} pairs, {:.1} s", t.elapsed().as_secs_f32());
    }
}

#[test]
fn words_are_counted_the_same_at_once() {
    let mut v: Vec<Print> = [0, 30, 400, 1000].iter().flat_map(|all| prints(6, *all, 5)).collect();
    v[3].words.clear();
    let mut free = vec![true; v.len()];
    free[7] = false;
    let index = Index::of(&v, &free);
    let mut n = vec![9; v.len()];
    for a in &v {
        index.common(&a.words, &mut n);
        for (j, b) in v.iter().enumerate() {
            assert_eq!(part(n[j] as usize, &a.words, &b.words), if free[j] { a.alike(b) } else { 0. });
        }
    }
}
#[test]
fn it_can_be_stopped_while_pairing() {
    let (a, b) = (prints(20, 0, 0), prints(20, 1000, 100));
    let n = std::cell::Cell::new(0);
    let stop = || n.replace(n.get() + 1) == 30;
    assert_eq!(pair(&a, &b, &stop).unwrap_err(), "cancelado");
}
