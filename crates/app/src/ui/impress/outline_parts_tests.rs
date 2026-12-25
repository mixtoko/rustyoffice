use super::*;
use crate::ui::tests::Bench;

fn all(b: &mut Bench) -> Vec<Lines> {
    let v = b.app.slides().unwrap();
    let n = v.num();
    let e = v.editor.as_mut().unwrap();
    (0..n).map(|k| e.outline(k)).map(|o| (o.title.unwrap_or_default(), o.body.unwrap_or_default())).collect()
}
fn slides(v: &[(&str, &[(u8, &str)])]) -> Vec<Lines> {
    v.iter().map(|(t, l)| (t.to_string(), l.iter().map(|(n, s)| (*n, s.to_string())).collect())).collect()
}
fn bench() -> Bench {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.make(Action::Impress(Op::Mode(3)));
    b.paint();
    b
}
fn press(b: &mut Bench, k: Key, ctrl: bool, shift: bool) -> Option<WindowCommand> {
    let r = b.app.key(k, Mods { ctrl, shift, ..Default::default() }, None);
    b.paint();
    r
}

#[test]
fn outlines_written_as_text() {
    let v = |s: &str| pieces_of(s).into_iter().map(|(d, t)| format!("{d}{t}")).collect::<Vec<_>>().join("|");
    assert_eq!(v("Uno\n\ta\n\t\tb\r\n\r\nDos\n"), "0Uno|1a|2b|0Dos");
    assert_eq!(v("\t\tUno\n\t\t\t\ta"), "0Uno|2a");
    assert_eq!(v("Uno\n- a\n  - b\n- c\nDos\n• d"), "0Uno|1a|2b|1c|0Dos|1d");
    assert_eq!(v("Uno\n    a\n        b\n    c"), "0Uno|1a|2b|1c");
    assert_eq!(v("* a\n* b"), "0a|0b");
    assert_eq!(v("# Uno\ntexto\n- a\n## Sub\n- b\n# Dos"), "0Uno|1texto|2a|1Sub|2b|0Dos");
    // A title over everything is a slide, and not the only one.
    assert_eq!(v("# Curso\n## Uno\n- a\n## Dos"), "0Curso|0Uno|1a|0Dos");
    assert_eq!(v("-5 grados\n#hashtag\n \n"), "0-5 grados|0#hashtag");
    assert_eq!(v(""), "");
}

#[test]
fn an_outline_pasted_makes_slides() {
    let mut b = bench();
    b.app.paste_slides("Curso\nUno\n\ta\n\t\tb\nDos\n\tc", false);
    b.paint();
    let whole = slides(&[("Curso", &[]), ("Uno", &[(0, "a"), (1, "b")]), ("Dos", &[(0, "c")])]);
    assert_eq!(all(&mut b), whole);
    let v = b.app.slides().unwrap();
    assert!(v.shapes().iter().all(|f| f.placeholder.is_some()), "no loose text box");
    // The cursor is after what was pasted; typing goes on there.
    b.app.key(Key::Char('d'), Mods::default(), Some("d"));
    assert_eq!(all(&mut b)[2].1, [(0, "cd".to_string())]);
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    assert_eq!(all(&mut b), slides(&[("", &[])]), "one step");
    b.app.make(Action::Redo);
    assert_eq!(all(&mut b), whole);
}

#[test]
fn chosen_lines_are_copied_cut_and_typed_over() {
    let mut b = bench();
    b.app.paste_slides("Uno\nDos\n\ta\n\tbcd efg\nTres\n\tz", false);
    b.paint();
    b.app.make(Action::All);
    assert_eq!(b.app.make(Action::Copy), Some(WindowCommand::Copy("Uno\nDos\n\ta\n\tbcd efg\nTres\n\tz".into())));
    // From "a" to the title "Tres", with the keyboard.
    b.app.slides().unwrap().extra.outline.go((2, 0), false);
    press(&mut b, Key::Down, false, true);
    press(&mut b, Key::Down, false, true);
    press(&mut b, Key::End, false, true);
    let Some(WindowCommand::Copy(s)) = b.app.make(Action::Cut) else { panic!("cut") };
    assert_eq!(s, "\ta\n\tbcd efg\nTres");
    assert_eq!(all(&mut b), slides(&[("Uno", &[]), ("Dos", &[(0, ""), (0, "z")])]));
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(all(&mut b)[2], ("Tres".to_string(), vec![(0, "z".to_string())]));
    // A word taken away with Ctrl, and another one typed over.
    b.app.slides().unwrap().extra.outline.go((3, 7), false);
    press(&mut b, Key::Backspace, true, false);
    assert_eq!(all(&mut b)[1].1[1].1, "bcd ");
    press(&mut b, Key::Home, false, true);
    b.app.key(Key::Char('x'), Mods::default(), Some("x"));
    assert_eq!(all(&mut b)[1].1[1].1, "x");
    // Several lines change of level at once.
    press(&mut b, Key::Up, false, true);
    press(&mut b, Key::Tab, false, false);
    assert_eq!(all(&mut b)[1].1, [(1, "a".to_string()), (1, "x".to_string())]);
    press(&mut b, Key::Tab, false, true);
    assert_eq!(all(&mut b)[1].1, [(0, "a".to_string()), (0, "x".to_string())]);
    // A piece of a line goes inside another one; whole lines, before it.
    b.app.slides().unwrap().extra.outline.go((0, 1), false);
    b.app.paste_slides(" m ", false);
    assert_eq!(all(&mut b)[0].0, "U m no");
    b.app.slides().unwrap().extra.outline.go((1, 0), false);
    b.app.paste_slides("Antes\n\tq\n", false);
    assert_eq!(all(&mut b)[1..3], slides(&[("Antes", &[(0, "q")]), ("Dos", &[(0, "a"), (0, "x")])]));
}

#[test]
fn an_outline_pasted_in_a_text_goes_after_its_slide() {
    let mut b = bench();
    b.app.paste_slides("Uno\n\ta\n\tb\nDos", false);
    b.paint();
    // At the end of the first line of "Uno".
    b.app.slides().unwrap().extra.outline.go((1, 1), false);
    b.app.paste_slides("X\n\tx\nY\n\ty\n", false);
    b.paint();
    assert_eq!(all(&mut b), slides(&[("Uno", &[(0, "a"), (0, "b")]), ("X", &[(0, "x")]), ("Y", &[(0, "y")]), ("Dos", &[])]));
    b.app.key(Key::Char('z'), Mods::default(), Some("z"));
    assert_eq!(all(&mut b)[2].1[0].1, "yz");
    // A list is more points of the slide, under the one of the cursor.
    b.app.slides().unwrap().extra.outline.go((1, 1), false);
    b.app.paste_slides("\n- c\n  - d\n- e", false);
    assert_eq!(all(&mut b)[0].1, [(0, "ac".to_string()), (1, "d".into()), (0, "e".into()), (0, "b".into())]);
}

#[test]
fn an_outline_from_a_file() {
    let dir = testdir::TempDir::new("outline-file");
    let path = dir.path().join("clase.txt");
    std::fs::write(&path, "Curso\nUno\n\ta\nDos\n").unwrap();
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.open_import(&path);
    assert!(b.app.dialog.is_none());
    assert_eq!(all(&mut b), slides(&[("Curso", &[]), ("Uno", &[(0, "a")]), ("Dos", &[])]), "the empty slide it began with is gone");
    // In one that has something, after the slide in view.
    b.app.slides().unwrap().current = 1;
    b.app.open_import(&path);
    assert_eq!(all(&mut b).iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["Curso", "Uno", "Curso", "Uno", "Dos", "Dos"]);
    b.app.make(Action::Undo);
    assert_eq!(all(&mut b).len(), 3);
}
