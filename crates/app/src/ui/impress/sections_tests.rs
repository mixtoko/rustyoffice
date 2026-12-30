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
    b.app.section_click(x, y, Mods::default(), 2);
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
/// Four sections of two slides, the last one opened.
fn four() -> Bench {
    let mut b = Bench::presentation();
    for _ in 0..7 {
        b.press_key(Key::Char('m'), true, false);
    }
    for (i, name) in [(2, "Two"), (4, "Three"), (6, "Four")] {
        b.app.slides().unwrap().go_to(i).unwrap();
        b.app.make(section(SectionCmd::Add));
        named(&mut b, name);
    }
    b.app.slides().unwrap().go_to(0).unwrap();
    b.paint();
    b
}
#[test]
fn a_folded_section_is_only_its_heading() {
    let mut b = four();
    let v = b.app.slides().unwrap();
    let s = v.position;
    let (x, y4) = (s.panel[0] + 60., v.mini_y(4));
    let head = |b: &mut Bench, i: usize| {
        let v = b.app.slides().unwrap();
        s.panel[1] + v.mini_y(i) - 12. - v.scroll_off
    };
    let y = head(&mut b, 2);
    b.click(s.panel[0] + 15., y);
    b.paint();
    let v = b.app.slides().unwrap();
    // Not picked, and the next ones go up where its slides were.
    assert_eq!((v.picked(), v.closed(3), v.closed(4)), (vec![0], Some(2..4), None));
    assert!((v.mini_y(4) - (y4 - 2. * s.step)).abs() < 0.1);
    let at = s.panel[1] + v.mini_y(4) - v.scroll_off + 5.;
    assert_eq!((v.thumb_at(x, at), v.thumb_at(x, at - 40.), v.head_at(x, at - 40.)), (Some(4), None, Some(2)));
    // It stays so when it moves, and when a change is undone.
    b.app.slides().unwrap().go_to(2).unwrap();
    b.app.make(section(SectionCmd::Move(true)));
    b.paint();
    assert_eq!(b.app.slides().unwrap().closed(0), Some(0..2));
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(b.app.slides().unwrap().closed(2), Some(2..4));
    b.app.make(section(SectionCmd::FoldAll(true)));
    b.paint();
    assert_eq!(b.app.slides().unwrap().extra.folds.closed.len(), 4);
    b.app.make(section(SectionCmd::Fold));
    b.paint();
    assert_eq!(b.app.slides().unwrap().extra.folds.closed, [0..2, 4..6, 6..8]);
    b.app.make(section(SectionCmd::FoldAll(false)));
    b.paint();
    assert!(b.app.slides().unwrap().extra.folds.closed.is_empty());
}
#[test]
fn a_section_is_dragged_whole() {
    let mut b = four();
    let shows = |b: &mut Bench| (0..8).map(|i| b.app.slides().unwrap().show(i)).collect::<Vec<_>>();
    let was = shows(&mut b);
    b.app.make(section(SectionCmd::FoldAll(true)));
    b.paint();
    let v = b.app.slides().unwrap();
    v.scroll_off = 0.;
    let (s, y) = (v.position, [0, 2, 4, 6].map(|i| v.mini_y(i) - 12.));
    let x = s.panel[0] + 60.;
    b.drags((x, s.panel[1] + y[2]), (x, s.panel[1] + y[0] - 6.));
    b.paint();
    assert_eq!(heads(&mut b).into_iter().map(|h| h.1).collect::<Vec<_>>()[0], "Three");
    assert_eq!(shows(&mut b), [4, 5, 0, 1, 2, 3, 6, 7].map(|i: usize| was[i]));
    assert_eq!(b.app.slides().unwrap().picked(), [0, 1]);
    b.app.make(Action::Undo);
    // In the sorter, to the end.
    b.app.make(section(SectionCmd::FoldAll(false)));
    b.app.make(Action::Impress(Op::Mode(1)));
    b.paint();
    let v = b.app.slides().unwrap();
    v.extra.grid.scroll_off = 0.;
    b.paint();
    let g = b.app.slides().unwrap().extra.grid;
    let find = |b: &mut Bench, i: usize| (0..4000).map(|k| g.y0 + k as f32).find(|y| b.app.slides().unwrap().grid_head_at(g.x0 + 60., *y) == Some(i)).unwrap() + 5.;
    let y = find(&mut b, 2);
    b.app.move_to(g.x0 + 60., y);
    b.app.press(g.x0 + 60., y, Mods::default(), 1);
    b.app.move_to(g.x0 + 60., y + 30.);
    b.paint();
    assert!(matches!(b.app.slides().unwrap().gesture, Gesture::Section { i: 2, moved: true, .. }));
    b.app.slides().unwrap().gesture = Gesture::Section { i: 2, a: 8, moved: true };
    b.app.release(g.x0 + 60., y + 30.);
    assert_eq!(shows(&mut b), [0, 1, 4, 5, 6, 7, 2, 3].map(|i: usize| was[i]));
}
#[test]
fn the_sorter_shows_the_sections() {
    let mut b = four();
    b.app.make(Action::Impress(Op::Mode(1)));
    b.paint();
    let g = b.app.slides().unwrap().extra.grid;
    // Each slide where it is painted, and nothing else there.
    let v = b.app.slides().unwrap();
    let mut seen = vec![];
    let mut y = g.y0 - 10.;
    while y < g.area[1] + g.area[3] {
        for c in 0..g.n {
            let x = g.x0 + (c as f32 + 0.5) * g.cw;
            seen.extend(v.grid_head_at(x, y).map(|i| (true, i)).into_iter().chain(v.grid_thumb_at(x, y).map(|i| (false, i))));
        }
        y += 3.;
    }
    seen.dedup();
    let firsts: Vec<_> = seen.iter().filter(|s| s.0).map(|s| s.1).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    assert!(firsts.starts_with(&[0, 2]), "{firsts:?}");
    // Folded, its slides are not there and the arrows go past them.
    let at = (0..4000).map(|k| g.y0 + k as f32).find(|y| v.grid_head_at(g.x0 + 60., *y) == Some(2)).unwrap();
    b.click(g.x0 + 8., at + 5.);
    b.paint();
    let v = b.app.slides().unwrap();
    assert_eq!((v.closed(2), v.current), (Some(2..4), 0));
    let after = (at as usize..at as usize + 200).find_map(|y| v.grid_thumb_at(g.x0 + g.cw / 2., y as f32));
    assert_eq!(after, Some(4));
    b.key(Key::Right, false);
    b.key(Key::Right, false);
    assert_eq!(b.app.slides().unwrap().current, 4);
    b.key(Key::Up, false);
    assert_eq!(b.app.slides().unwrap().current, 0);
    b.key(Key::Down, false);
    assert_eq!(b.app.slides().unwrap().current, 4);
}
/// In the panel and in the sorter, one or several, hidden or not and with folded sections: those that are dragged go
/// together to the gap that is shown, the rest keep their order, each section stays in one piece, and undoing it leaves
/// all as it was.
#[test]
fn slides_go_where_the_drag_says() {
    let mut b = four();
    for i in [1, 4] {
        b.app.slides().unwrap().go_to(i).unwrap();
        b.app.make(Action::Impress(Op::Hide));
    }
    let mut seed = 7u64;
    let mut dice = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    type State = (Vec<(u64, bool)>, Vec<(usize, String)>);
    let state = |b: &mut Bench| -> State {
        let h = heads(b);
        let v = b.app.slides().unwrap();
        ((0..8).map(|i| (v.show(i), v.hidden(i))).collect(), h)
    };
    let mut moved = 0;
    for round in 0..160 {
        let sorter = round % 2 == 1;
        b.app.make(Action::Impress(Op::Mode(u8::from(sorter))));
        if round % 10 < 2 {
            b.app.make(section(SectionCmd::FoldAll(round % 20 < 2)));
        }
        b.paint();
        let was = state(&mut b);
        let v = b.app.slides().unwrap();
        (v.scroll_off, v.extra.grid.scroll_off) = (0., 0.);
        b.paint();
        let v = b.app.slides().unwrap();
        let (r, g) = (v.position.panel, v.extra.grid);
        let area = if sorter { g.area } else { r };
        let mut thumbs: std::collections::BTreeMap<usize, (f32, f32)> = Default::default();
        for y in (0..area[3] as i32).step_by(9) {
            for x in (0..area[2] as i32).step_by(if sorter { 15 } else { 60 }) {
                let p = (area[0] + x as f32 + 5., area[1] + y as f32);
                if let Some(i) = if sorter { v.grid_thumb_at(p.0, p.1) } else { v.thumb_at(p.0, p.1) } {
                    thumbs.insert(i, p);
                }
            }
        }
        let seen: Vec<usize> = thumbs.keys().copied().collect();
        if seen.is_empty() {
            continue;
        }
        let mut picked = vec![];
        for k in 0..1 + dice(3) {
            let i = seen[dice(seen.len())];
            let p = thumbs[&i];
            b.app.press(p.0, p.1, Mods { ctrl: k > 0, ..Default::default() }, 1);
            b.app.release(p.0, p.1);
            picked = b.app.slides().unwrap().picked();
        }
        let from = picked[dice(picked.len())];
        let Some(p) = thumbs.get(&from).copied() else { continue };
        let to = (area[0] + dice(area[2] as usize) as f32, area[1] + 25. + dice(area[3] as usize - 50) as f32);
        b.app.move_to(p.0, p.1);
        b.app.press(p.0, p.1, Mods::default(), 1);
        b.app.move_to((p.0 + to.0) / 2., (p.1 + to.1) / 2.);
        b.app.move_to(to.0, to.1);
        b.paint();
        let Gesture::Mini { de, a, moved: true } = b.app.slides().unwrap().gesture else { continue };
        if de != from {
            // The click had scrolled the panel.
            b.app.key(Key::Esc, Mods::default(), None);
            b.app.release(to.0, to.1);
            continue;
        }
        b.app.release(to.0, to.1);
        let now = state(&mut b);
        let mut order: Vec<usize> = (0..a).filter(|i| !picked.contains(i)).collect();
        order.extend(&picked);
        order.extend((a..8).filter(|i| !picked.contains(i)));
        assert_eq!(now.0, order.iter().map(|i| was.0[*i]).collect::<Vec<_>>(), "round {round}: {picked:?} to {a}, sorter {sorter}");
        let v = b.app.slides().unwrap();
        assert_eq!(v.show(v.current), was.0[from].0, "round {round}: {picked:?} by {from} to {a}");
        let mut names: Vec<&String> = now.1.iter().map(|h| &h.1).collect();
        let n = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), n, "round {round}: {:?}", now.1);
        if now != was {
            moved += 1;
            b.app.make(Action::Undo);
            assert_eq!(state(&mut b), was, "round {round} undone: {picked:?} to {a}");
            b.app.make(Action::Redo);
            assert_eq!(state(&mut b), now, "round {round} done again");
        }
    }
    assert!(moved > 40, "{moved}");
}
