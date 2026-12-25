use super::super::super::tests::Bench;
use super::*;

fn read() -> Bench {
    let mut b = super::super::panes::tests::long(300);
    b.action(order(ReadOp::Toggle));
    b.paint();
    b
}
fn pages(b: &Bench) -> (usize, usize) {
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    v.pages_read()
}

#[test]
fn turns_pages_and_changes_nothing() {
    let mut b = read();
    assert!(b.app.is_reading() && b.app.content[1] == 0.);
    assert!(!b.app.areas.iter().any(|z| z.1 == Action::FileMenu));
    let first = pages(&b);
    b.key(Key::Right, false);
    assert!(pages(&b).0 > first.1 - 1 && pages(&b) != first);
    b.key(Key::Left, false);
    assert_eq!(pages(&b), first);
    b.action(order(ReadOp::Turn(false)));
    assert_ne!(pages(&b), first);
    b.key(Key::Home, false);
    b.app.wheel(0., 60., Mods::default());
    assert_ne!(pages(&b), first);
    let version = |b: &Bench| matches!(b.app.view(), Some(View::Word(v)) if v.is_modified()).then(|| b.app.tabs[0].is_modified());
    let (before, text) = (version(&b), |b: &Bench| match b.app.view() {
        Some(View::Word(v)) => v.pages.iter().map(|p| p.texts.len()).sum::<usize>(),
        _ => 0,
    });
    let n = text(&b);
    b.app.key(Key::Char('x'), Mods::default(), Some("x"));
    b.key(Key::Delete, false);
    b.key(Key::Char('b'), true);
    b.key(Key::Char('v'), true);
    b.app.paste("nuevo");
    b.click(300., 200.);
    b.app.right_click(300., 200.);
    assert!(b.app.menu.take().is_some());
    b.app.make(Action::Bold);
    b.app.make(Action::PageBreak);
    assert_eq!((text(&b), version(&b)), (n, before));
    b.key(Key::Esc, false);
    assert!(!b.app.is_reading() && b.app.content[1] > 0.);
    b.app.key(Key::Char('x'), Mods::default(), Some("x"));
    assert!(b.app.tabs[0].is_modified());
}
#[test]
fn looks_for_text_and_copies() {
    let mut b = read();
    b.key(Key::Char('f'), true);
    for c in "número 250".chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.paint();
    b.key(Key::Enter, false);
    b.paint();
    assert!(pages(&b).1 > 4, "{:?}", pages(&b));
    b.key(Key::Esc, false);
    assert!(b.app.is_reading(), "it closes the search");
    assert_eq!(b.key(Key::Char('c'), true), Some(WindowCommand::Copy("número 250".into())));
}
#[test]
fn a_split_window_comes_back() {
    let mut b = super::super::panes::tests::long(300);
    b.action(Action::Shared(Cmd::Split));
    let zoom = b.app.zoom_now();
    b.action(order(ReadOp::Toggle));
    b.paint();
    assert!(b.app.other_pane().is_none());
    b.action(order(ReadOp::Wide));
    b.paint();
    b.key(Key::Esc, false);
    b.paint();
    assert!(b.app.other_pane().is_some() && b.app.zoom_now() == zoom);
}
