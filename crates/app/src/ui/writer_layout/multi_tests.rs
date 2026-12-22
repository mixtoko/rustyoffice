//! Several selections at once with the mouse: Ctrl adds one, Alt takes a block of lines.
use super::super::tests::Bench;
use super::tools_tests::{bench, texts, vw};
use super::*;
use document::edit::TextPos;

const CTRL: Mods = Mods { ctrl: true, shift: false, alt: false };
const ALT: Mods = Mods { ctrl: false, shift: false, alt: true };

/// Three paragraphs.
fn three() -> Bench {
    let mut b = bench("");
    b.app.edit_word(|e, s| e.paste_text(s, "uno dos tres\ncuatro cinco\nseis"));
    b.paint();
    b
}
fn point(b: &mut Bench, p: usize, i: u32) -> (f32, f32) {
    let v = vw(b);
    let id = {
        let e = v.editor().unwrap();
        (0..p).fold(e.start().p, |q, _| e.neighbor(q, 1).unwrap())
    };
    v.screen_point(TextPos { p: id, i })
}
fn sweep(b: &mut Bench, from: (usize, u32), to: (usize, u32), m: Mods) {
    let (a, z) = (point(b, from.0, from.1), point(b, to.0, to.1));
    b.app.move_to(a.0, a.1);
    b.app.press(a.0, a.1, m, 1);
    b.app.move_to((a.0 + z.0) / 2., (a.1 + z.1) / 2.);
    b.app.move_to(z.0, z.1);
    b.app.release(z.0, z.1);
    b.paint();
}
fn bold(b: &mut Bench) -> Vec<String> {
    let e = vw(b).editor().unwrap();
    let mut o = vec![];
    let mut q = Some(e.start().p);
    while let Some(p) = q {
        o.extend(e.paragraph(p).unwrap().chunks.iter().filter(|t| t.prop.bold).filter_map(|t| if let document::RunContent::Text(x) = &t.content { Some(x.clone()) } else { None }));
        q = e.neighbor(p, 1);
    }
    o
}

#[test]
fn ctrl_adds_selections() {
    let mut b = three();
    sweep(&mut b, (0, 0), (0, 3), Mods::default());
    sweep(&mut b, (1, 7), (1, 12), CTRL);
    sweep(&mut b, (0, 8), (0, 12), CTRL);
    assert_eq!(vw(&mut b).copy(), "uno\ntres\ncinco");
    assert!(vw(&mut b).word_count().is_some_and(|s| s.contains('3')));
    // The format keeps them, and is one step.
    b.app.key(Key::Char('b'), CTRL, Some("b"));
    b.paint();
    assert_eq!(bold(&mut b), ["uno", "tres", "cinco"]);
    assert_eq!(vw(&mut b).copy(), "uno\ntres\ncinco");
    // A click with Ctrl over one of them takes it away.
    let p = point(&mut b, 1, 9);
    b.app.press(p.0, p.1, CTRL, 1);
    b.app.release(p.0, p.1);
    assert_eq!(vw(&mut b).copy(), "uno\ntres");
    let Some(WindowCommand::Copy(s)) = b.app.make(Action::Cut) else { panic!("copies") };
    assert_eq!(s, "uno\ntres");
    assert_eq!(texts(&mut b), [" dos ", "cuatro cinco", "seis"]);
    b.app.key(Key::Char('z'), CTRL, Some("z"));
    b.paint();
    assert_eq!(texts(&mut b), ["uno dos tres", "cuatro cinco", "seis"]);
    // Pasted as paragraphs.
    let end = {
        let e = vw(&mut b).editor().unwrap();
        TextPos { p: e.start().p, i: 12 }
    };
    vw(&mut b).go_to_pos((end, end));
    b.app.paste("uno\ntres");
    b.paint();
    assert_eq!(texts(&mut b), ["uno dos tresuno", "tres", "cuatro cinco", "seis"]);
}

#[test]
fn any_other_click_or_key_leaves_one() {
    let mut b = three();
    sweep(&mut b, (0, 0), (0, 3), Mods::default());
    sweep(&mut b, (1, 7), (1, 12), CTRL);
    assert!(vw(&mut b).has_ranges());
    b.app.key(Key::Right, Mods::default(), None);
    assert!(!vw(&mut b).has_ranges() && vw(&mut b).copy().is_empty());
    sweep(&mut b, (0, 0), (0, 3), Mods::default());
    sweep(&mut b, (1, 7), (1, 12), CTRL);
    // Typing goes over all of them, where the first one was.
    b.app.key(Key::Char('X'), Mods::default(), Some("X"));
    b.paint();
    assert_eq!(texts(&mut b), ["X dos tres", "cuatro ", "seis"]);
    b.app.key(Key::Char('z'), CTRL, Some("z"));
    b.paint();
    assert_eq!(texts(&mut b), ["uno dos tres", "cuatro cinco", "seis"]);
}

#[test]
fn alt_takes_a_block() {
    let mut b = three();
    sweep(&mut b, (0, 0), (2, 3), ALT);
    let v = vw(&mut b).copy();
    let lines: Vec<&str> = v.lines().collect();
    assert!(lines.len() == 3 && lines[2] == "sei" && "uno dos tres".starts_with(lines[0]) && "cuatro cinco".starts_with(lines[1]), "{lines:?}");
    assert!(lines.iter().all(|l| (2..=4).contains(&l.chars().count())), "{lines:?}");
    // Backwards it is the same block.
    sweep(&mut b, (2, 3), (0, 0), ALT);
    assert_eq!(vw(&mut b).copy(), v);
    b.app.key(Key::Delete, Mods::default(), None);
    b.paint();
    let t = texts(&mut b);
    assert_eq!(t, [&"uno dos tres"[lines[0].len()..], &"cuatro cinco"[lines[1].len()..], "s"]);
}
