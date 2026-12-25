use super::*;
use crate::ui::tests::Bench;

/// Three slides open, and another version in a file: one more at the start, without the last one.
fn two(d: &testdir::TempDir) -> (Bench, PathBuf) {
    std::fs::create_dir_all(d.path()).unwrap();
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.prepare_slides().unwrap();
    b.app.make(Action::Impress(Op::New(1)));
    b.app.make(Action::Impress(Op::New(1)));
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    for k in 0..3 {
        let v = e.draw(k, &mut Fonts::default()).unwrap().1;
        e.write(k, v[0].id, v[0].text.as_ref().unwrap().body, BodyPos::default(), BodyPos::default(), ["First", "Second", "Third"][k], &[]).unwrap();
    }
    let mut o = Editor::new(e.bytes().unwrap()).unwrap();
    o.delete_slide(2).unwrap();
    o.new_slide(None, 1).unwrap();
    o.set_notes(1, "Hello").unwrap();
    let path = d.path().join("other.pptx");
    std::fs::write(&path, o.bytes().unwrap()).unwrap();
    b.paint();
    (b, path)
}
fn compare(b: &mut Bench, path: &Path) {
    let id = b.app.tabs[b.app.current].id;
    b.app.slides_files(id, FilesFor::Versus, vec![path.to_path_buf()]);
    b.wait_for(|e| matches!(e, Event::Versus(_)));
}
fn titles(b: &mut Bench) -> Vec<String> {
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    (0..e.num()).map(|i| e.title(i)).collect()
}
fn note(b: &Bench) -> String {
    b.app.tabs[b.app.current].note.clone().unwrap_or_default()
}

#[test]
fn from_the_menu_to_the_slides_that_are_chosen() {
    let d = testdir::TempDir::new("versus");
    let (mut b, path) = two(&d);
    assert!(matches!(b.app.make(super::super::deck::deck(DeckCmd::Versus)), Some(WindowCommand::Files(_, FilesFor::Versus))));
    compare(&mut b, &path);
    b.paint();
    let list = |b: &Bench| {
        let d = b.app.dialog.as_ref().unwrap();
        d.content().rows(d).into_iter().flatten().find_map(|c| if let Control::List { options, .. } = c { Some(options) } else { None }).unwrap()
    };
    let l = list(&b);
    assert_eq!(l.len(), 3, "{l:?}");
    assert!(l[0].contains("→ 1.") && l[0].contains("Solo está en la otra") && l[1].contains("1 → 2. First — Cambiada: notas") && l[2].contains("3. Third — Solo está aquí"), "{l:?}");
    // How it looks in both, or in the one that has it.
    let seen = |b: &mut Bench| {
        b.paint();
        let d = b.app.dialog.as_ref().unwrap();
        let mut v = vec![];
        for c in d.content().rows(d).into_iter().flatten() {
            if let Control::Column(_, r) = c {
                v.extend(r.into_iter().flatten().filter_map(|c| if let Control::Picture { png, .. } = c { Some(png.is_some()) } else { None }));
            }
        }
        v
    };
    assert_eq!(seen(&mut b), [false, true]);
    b.app.dialog_action(Act::Choose(LIST, 1));
    assert_eq!(seen(&mut b), [true, true]);
    b.app.dialog_action(Act::Choose(LIST, 2));
    assert_eq!(seen(&mut b), [true, false]);
    // Nothing chosen: it says so and stays.
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.as_ref().unwrap().note.is_some());
    b.app.dialog_action(Act::Toggle(BRING));
    assert!(list(&b)[2].starts_with('✓'));
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    assert_eq!(titles(&mut b), ["First", "Second"]);
    b.app.make(Action::Undo);
    assert_eq!(titles(&mut b), ["First", "Second", "Third"]);
    // All of it, in one step.
    compare(&mut b, &path);
    b.app.dialog_action(Act::Button(ALL));
    b.app.dialog_action(Act::Accept);
    assert_eq!(titles(&mut b), ["", "First", "Second"]);
    compare(&mut b, &path);
    assert!(b.app.dialog.is_none() && note(&b).contains("iguales"), "{}", note(&b));
    b.app.make(Action::Undo);
    assert_eq!(titles(&mut b), ["First", "Second", "Third"]);
    b.app.make(Action::Redo);
    assert_eq!(titles(&mut b), ["", "First", "Second"]);
}

#[test]
fn what_cannot_be_compared_is_said() {
    let d = testdir::TempDir::new("versus-bad");
    let (mut b, path) = two(&d);
    std::fs::write(d.path().join("bad.pptx"), b"nothing").unwrap();
    compare(&mut b, &d.path().join("bad.pptx"));
    assert!(b.app.dialog.is_none() && note(&b).contains("bad.pptx"), "{}", note(&b));
    let id = b.app.tabs[b.app.current].id;
    let m = Message { tab: id, num: 0, name: String::new(), r: Err(String::new()) };
    assert_eq!(Event::Versus(Box::new(m)).tab(), Some(id));
    // Changed while it was being read.
    let id = b.app.tabs[b.app.current].id;
    b.app.slides_files(id, FilesFor::Versus, vec![path]);
    b.app.make(Action::Impress(Op::New(1)));
    b.wait_for(|e| matches!(e, Event::Versus(_)));
    b.app.dialog_action(Act::Button(ALL));
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.as_ref().unwrap().note.is_some());
    assert_eq!(titles(&mut b).len(), 4);
}

/// The space key and a double click mark the line of the list, which keeps the keyboard.
#[test]
fn lines_are_marked_from_the_list() {
    let d = testdir::TempDir::new("versus-marks");
    let (mut b, path) = two(&d);
    compare(&mut b, &path);
    b.paint();
    let marks = |b: &Bench| {
        let d = b.app.dialog.as_ref().unwrap();
        let l = d.content().rows(d).into_iter().flatten().find_map(|c| if let Control::List { options, .. } = c { Some(options) } else { None }).unwrap();
        l.iter().map(|t| t.starts_with('✓')).collect::<Vec<_>>()
    };
    let space = |b: &mut Bench| b.app.key(Key::Char(' '), Mods::default(), Some(" "));
    space(&mut b);
    b.key(Key::Down, false);
    b.key(Key::Down, false);
    space(&mut b);
    b.paint();
    assert_eq!((marks(&b), b.app.dialog.as_ref().unwrap().focus), (vec![true, false, true], LIST));
    let at = b.app.areas.iter().find(|z| z.1 == Action::Dialog(Act::Choose(LIST, 0))).unwrap().0;
    for times in [1, 2] {
        b.app.press(at[0] + 9., at[1] + 9., Mods::default(), times);
        b.app.release(at[0] + 9., at[1] + 9.);
        b.paint();
    }
    assert_eq!(marks(&b), [false, false, true]);
}
/// All four sides, also with the mouse on it, which is where it is after pressing it.
#[test]
fn the_button_with_the_keyboard_is_framed_under_the_mouse() {
    let d = testdir::TempDir::new("versus-frame");
    let (mut b, path) = two(&d);
    compare(&mut b, &path);
    b.paint();
    b.app.dialog.as_mut().unwrap().focus = ALL;
    let [x, y, w, h] = b.app.areas.iter().find(|z| z.1 == Action::Dialog(Act::Button(ALL))).unwrap().0;
    for mouse in [(1., 1.), (x + 5., y + 5.)] {
        b.app.mouse = mouse;
        b.paint();
        let accent = b.app.theme().accent;
        let on = |x: f32, y: f32| (-1..=1).any(|d| [(d, 0), (0, d)].iter().any(|k| b.pixel((x.round() as i32 + k.0) as usize, (y.round() as i32 + k.1) as usize) & 0xFFFFFF == accent));
        let (cx, cy) = (x + w / 2., y + h / 2.);
        assert_eq!([on(cx, y), on(cx, y + h), on(x, cy), on(x + w, cy)], [true; 4], "{mouse:?}");
    }
}
