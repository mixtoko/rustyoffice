//! A search goes from the cursor on, and the first Enter goes to the first result there is from it.
use super::tests::Bench;
use super::*;
use ooxml::text_edit::BodyPos;

fn type_in(b: &mut Bench, t: &str) {
    for c in t.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        b.paint();
    }
}
fn enter(b: &mut Bench) -> usize {
    b.key(Key::Enter, false);
    b.paint();
    b.app.match_count().1
}

#[test]
fn in_a_text() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.app.edit_word(|e, s| e.paste_text(s, &"sun one sun two\nsun three\n".repeat(60)));
    b.paint();
    b.key(Key::Home, true);
    b.key(Key::Char('f'), true);
    type_in(&mut b, "sun");
    assert_eq!(b.app.match_count(), (180, 0));
    assert_eq!(enter(&mut b), 0);
    assert_eq!(enter(&mut b), 1);
    b.app.key(Key::Enter, Mods { shift: true, ..Default::default() }, None);
    assert_eq!(b.app.match_count().1, 0);
    b.key(Key::Esc, false);
    // It is the first one that is selected.
    type_in(&mut b, "X");
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    let mut t = vec![];
    document::paragraphs(&v.editor().unwrap().doc.sections[0].blocks, &mut |p| t.push(p.logical()));
    assert_eq!(t[0], "X one sun two");
    // From the middle of a page: neither the top of it nor what is in view.
    (0..5).for_each(|_| drop(b.key(Key::Down, false)));
    b.key(Key::Home, false);
    b.key(Key::Char('f'), true);
    b.key(Key::Char('a'), true);
    type_in(&mut b, "sun");
    // Without that of the first line: 1 in it, 1 in the second, and so on.
    assert_eq!(b.app.match_count(), (179, 7));
    assert_eq!(enter(&mut b), 7);
    // The same word selected: the next one is another.
    b.key(Key::Esc, false);
    b.key(Key::Char('f'), true);
    assert_eq!(b.app.match_count(), (179, 7));
    assert_eq!(enter(&mut b), 8);
}

/// The search begins in the note or the header where the cursor is, goes on from there and gets back to it.
#[test]
fn in_a_note_and_in_a_header() {
    let of_match = |b: &mut Bench| {
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let (i, h) = &v.matches[v.which];
        v.pages[*i].texts[h[0].0].source.p
    };
    for what in ["note", "header", "footer"] {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.app.edit_word(|e, s| e.paste_text(s, &"sun body\n".repeat(120)));
        b.paint();
        b.key(Key::Home, true);
        b.paint();
        b.app.make(match what {
            "note" => Action::Writer(super::writer::Extra::Note(false)),
            _ => super::ribbon::parts::part(super::ribbon::parts::Part::Edge(what == "footer")),
        });
        b.paint();
        type_in(&mut b, "moon sun here");
        b.key(Key::Home, false);
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let here = v.current_selection().unwrap().1.p;
        b.key(Key::Char('f'), true);
        type_in(&mut b, "sun");
        enter(&mut b);
        assert_eq!(of_match(&mut b), here, "{what}: {:?}", b.app.match_count());
        let (n, first) = b.app.match_count();
        let mut seen: std::collections::HashSet<usize> = [first].into();
        for _ in 1..n {
            seen.insert(enter(&mut b));
        }
        assert_eq!((seen.len(), enter(&mut b)), (n, first), "{what}");
    }
}

/// In one that has just been opened, there is no editor until it is needed.
#[test]
fn the_ribbon_tells_how_what_was_found_is() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.app.edit_word(|e, s| e.paste_text(s, "plain\nsought"));
    let i = b.app.current;
    let data = b.app.tabs[i].bytes().unwrap();
    let folder = testdir::TempDir::new("found-ribbon");
    let p = folder.join("open.docx");
    std::fs::write(&p, &data).unwrap();
    for enter_too in [false, true] {
        let mut b = Bench::new();
        b.app.open(p.clone());
        b.wait();
        b.paint();
        b.key(Key::Char('f'), true);
        type_in(&mut b, "sought");
        if enter_too {
            enter(&mut b);
        }
        b.key(Key::Esc, false);
        b.paint();
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let a = v.appearance();
        assert!(a.paragraph.is_some_and(|p| !p.is_empty()) && !a.font.is_empty() && a.size > 0., "{enter_too}");
        assert!(!b.app.tabs[0].is_modified());
    }
}

#[test]
fn in_a_sheet() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.app.paste("sand\nsun\nsand\nsand\nsun\nsun\n");
    b.paint();
    b.app.sheet_view().unwrap().go_to_cell(2, 0);
    b.key(Key::Char('f'), true);
    // The first letter is found before the word: this is not looked for from there.
    type_in(&mut b, "s");
    assert_eq!(b.app.match_count(), (6, 2));
    type_in(&mut b, "un");
    let cell = |b: &mut Bench| b.app.sheet_view().unwrap().current_hit();
    let at = |f| Some(crate::sheet_view::hits::Hit::Cell(0, f, 0));
    assert_eq!((b.app.match_count(), cell(&mut b)), ((3, 1), at(4)));
    // Back to a shorter one, it is again the first from the cursor.
    b.key(Key::Backspace, false);
    b.key(Key::Backspace, false);
    assert_eq!(cell(&mut b), at(2));
    type_in(&mut b, "un");
    assert_eq!((enter(&mut b), cell(&mut b)), (1, at(4)));
    assert_eq!((enter(&mut b), cell(&mut b)), (2, at(5)));
    assert_eq!((enter(&mut b), cell(&mut b)), (0, at(1)));
}

#[test]
fn in_slides() {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    let v = b.app.slides().unwrap();
    let e = v.editor.as_mut().unwrap();
    let mut boxes = vec![];
    for k in 0..3 {
        let id = e.insert_text_box(0, [20., 20. + 100. * k as f32, 300., 60.]).unwrap();
        let (body, _) = e.write(0, id, 0, BodyPos::default(), BodyPos::default(), "sand sun sand sun", &[]).unwrap();
        boxes.push((id, body));
    }
    b.paint();
    // In the second box, behind its first word.
    let place = BodyPos { p: 0, i: 6 };
    b.app.slides().unwrap().write_cell(boxes[1].0, boxes[1].1, place);
    b.paint();
    b.key(Key::Char('f'), true);
    type_in(&mut b, "s");
    type_in(&mut b, "un");
    assert_eq!(b.app.match_count(), (6, 3));
    assert_eq!(enter(&mut b), 3);
    let t = b.app.slides().unwrap().text.clone().unwrap();
    assert_eq!((t.shape, t.range()), (boxes[1].0, (BodyPos { p: 0, i: 14 }, BodyPos { p: 0, i: 17 })));
    assert_eq!(enter(&mut b), 4);
    b.key(Key::Esc, false);
    // With a shape selected, from its text on.
    let v = b.app.slides().unwrap();
    v.leave_text();
    v.sel = vec![boxes[2].0];
    b.key(Key::Char('f'), true);
    b.key(Key::Char('a'), true);
    type_in(&mut b, "sun");
    assert_eq!(b.app.match_count(), (6, 4));
}
