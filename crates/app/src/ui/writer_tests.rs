//! Tests for what RustyWriter adds to the interface.
use super::writer::Extra;
use super::tests::Bench;
use super::*;

fn doc(text: &str) -> Bench {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    for c in text.chars() {
        let t = c.to_string();
        let k = if c == '\n' { Key::Enter } else { Key::Char(c.to_lowercase().next().unwrap()) };
        b.app.key(k, Mods::default(), Some(&t));
    }
    b.paint();
    b
}
fn ed(b: &Bench) -> &document::edit::Editor {
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    v.editor().unwrap()
}
fn key(b: &mut Bench, k: Key, ctrl: bool, shift: bool) {
    b.app.key(k, Mods { ctrl, shift, alt: false }, None);
    b.paint();
}
fn select_back(b: &mut Bench, n: usize) {
    for _ in 0..n {
        key(b, Key::Left, false, true);
    }
}
fn write(b: &mut Bench, s: &str) {
    for c in s.chars() {
        let t = c.to_string();
        b.app.key(Key::Char(c.to_lowercase().next().unwrap()), Mods::default(), Some(&t));
    }
    b.paint();
}

#[test]
fn what_is_not_recorded_is_said_once() {
    let mut b = doc("a");
    let start = ed(&b).start();
    let Some(View::Word(v)) = b.app.tabs.get_mut(0).map(|p| &mut p.view) else { panic!() };
    v.go_to_pos((start, start));
    b.app.edit_word(|e, s| {
        let shape = document::edit::NewShape { kind: document::edit::ShapeKind::TextBox, fill: None, shape_outline: None, text: String::new(), width: 40., height: 30., x: Some(200.), y: 0. };
        e.insert_shape(s, &shape)
    });
    let say = |b: &mut Bench| b.app.tabs[0].note.take();
    // How the text goes round a shape.
    let change = |b: &mut Bench| {
        b.app.edit_word(|e, s| {
            let id = (0..3).find_map(|i| e.object_at(document::edit::TextPos { p: s.0.p, i })).unwrap();
            e.wrap(s, id, document::edit::Wrapper::TopAndBottom)
        })
    };
    say(&mut b);
    change(&mut b);
    assert_eq!(say(&mut b), None);
    b.app.make(Action::Undo);
    b.app.make(Action::Writer(Extra::Track));
    say(&mut b);
    change(&mut b);
    assert!(say(&mut b).is_some());
    b.app.make(Action::Undo);
    say(&mut b);
    change(&mut b);
    assert_eq!(say(&mut b), None);
}
/// Sent to be reviewed with nothing else changed, it was not saved.
#[test]
fn turning_the_tracking_on_is_saved() {
    let mut b = doc("Hola");
    let tmp = testdir::TempDir::new("tracking");
    let path = tmp.join("a.docx");
    std::fs::write(&path, b.app.tabs[0].bytes().unwrap()).unwrap();
    for on in [true, false] {
        let mut b = Bench::new();
        b.app.open(path.clone());
        b.wait();
        b.app.make(Action::Writer(Extra::Track));
        assert!(b.app.unsaved());
        b.app.make(Action::Writer(Extra::Track));
        assert!(!b.app.unsaved());
        b.app.make(Action::Writer(Extra::Track));
        b.app.make(Action::Save);
        assert!(!b.app.unsaved());
        let mut c = Bench::new();
        c.app.open(path.clone());
        c.wait();
        c.app.prepare_word().unwrap();
        assert!(ed(&c).doc.track_changes == on && !c.app.unsaved());
    }
}
#[test]
fn track_changes_with_shortcut_and_accept_all() {
    let mut b = doc("Hola mundo");
    key(&mut b, Key::Char('c'), true, true);
    assert!(ed(&b).doc.track_changes);
    write(&mut b, " nuevo");
    key(&mut b, Key::Backspace, false, false);
    assert!(ed(&b).doc.has_changes);
    // The count does not include deleted text.
    let Some(View::Word(v)) = b.app.tabs.get_mut(0).map(|p| &mut p.view) else { panic!() };
    assert_eq!(v.word_count().as_deref(), Some("3 palabras, 15 caracteres"));
    b.app.make(Action::Writer(Extra::DecideAll(false)));
    assert!(!ed(&b).doc.has_changes);
    let mut t = vec![];
    document::paragraphs(&ed(&b).doc.sections[0].blocks, &mut |p| t.push(p.text()));
    assert_eq!(t, ["Hola mundo"]);
    b.app.make(Action::Undo);
    assert!(ed(&b).doc.has_changes);
}

#[test]
fn comment_reply_and_delete_with_dialog() {
    let mut b = doc("Hola mundo");
    select_back(&mut b, 5);
    b.app.make(Action::Writer(Extra::Comment));
    assert!(b.app.writer.dialog.is_some());
    b.app.paste("Revisar");
    key(&mut b, Key::Enter, false, true);
    write(&mut b, "esto");
    key(&mut b, Key::Enter, false, false);
    assert!(b.app.writer.dialog.is_none());
    assert_eq!(ed(&b).doc.comments.len(), 1);
    assert_eq!(ed(&b).doc.comments[0].text, "Revisar\nesto");
    // It shows in the margin, and clicking it opens its menu.
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    assert_eq!(v.balloons().len(), 1);
    let z = b.app.areas.iter().find(|z| z.1 == Action::Writer(Extra::Balloon(0))).map(|z| z.0).expect("comentario en el margen");
    b.app.right_click(z[0] + 5., z[1] + 5.);
    assert!(b.app.menu.take().is_some());
    b.app.press(z[0] + 5., z[1] + 5., Mods::default(), 1);
    assert!(b.app.menu.is_some());
    b.app.make(Action::Writer(Extra::Reply(0)));
    write(&mut b, "Hecho");
    key(&mut b, Key::Enter, false, false);
    assert_eq!(ed(&b).doc.comments.len(), 2);
    assert_eq!(ed(&b).doc.comments[1].parent, Some(0));
    b.app.make(Action::Writer(Extra::Resolve(0)));
    assert!(ed(&b).doc.comments[0].resolved);
    b.app.make(Action::Writer(Extra::DeleteComment(0)));
    assert!(ed(&b).doc.comments.is_empty());
}

#[test]
fn link_paragraph_and_characters() {
    let mut b = doc("Ver la web");
    select_back(&mut b, 3);
    b.app.make(Action::Writer(Extra::Link));
    b.paint();
    b.app.paste("ejemplo.org");
    key(&mut b, Key::Enter, false, false);
    let s = ed(&b).start();
    let s = document::edit::TextPos { i: 8, ..s };
    assert_eq!(ed(&b).link_at(s).as_deref(), Some("https://ejemplo.org"));
    // Paragraph: indentation and alignment.
    b.app.make(Action::Writer(Extra::Paragraph));
    {
        use crate::ui::dialog::{paragraph as pa, Act};
        b.paint();
        b.app.dialog.as_mut().unwrap().set(pa::LEFT, "1,5");
        for a in [Act::Choose(pa::ALIGN, 1), Act::Toggle(pa::KEEP_NEXT), Act::Button(pa::ALL), Act::Toggle(pa::SIDE), Act::Toggle(pa::CAP), Act::Accept] {
            b.app.make(Action::Dialog(a));
            b.paint();
        }
        assert!(b.app.dialog.is_none());
        // Everything together, drop cap included, is one step.
        assert_eq!(ed(&b).doc.sections[0].blocks.len(), 2);
        b.key(Key::Char('z'), true);
        assert_eq!(ed(&b).doc.sections[0].blocks.len(), 1);
        b.key(Key::Char('y'), true);
        let at = ed(&b).start();
        let s = (at, at);
        b.app.edit_word(|e, _| e.set_drop_cap(s, None));
    }
    let Some(document::Block::Paragraph(p)) = ed(&b).doc.sections[0].blocks.first() else { panic!() };
    assert!((p.prop.left - 42.52).abs() < 0.1, "{}", p.prop.left);
    assert_eq!(p.prop.align, document::Align::Center);
    assert!(p.prop.keep_next && p.prop.borders[0].is_none() && p.prop.borders[1..].iter().all(Option::is_some));
    // Special characters: search by name and click.
    key(&mut b, Key::End, true, false);
    b.app.make(Action::Writer(Extra::SpecialChars));
    write(&mut b, "euro");
    key(&mut b, Key::Enter, false, false);
    key(&mut b, Key::Esc, false, false);
    assert!(b.app.writer.dialog.is_none() && b.app.herr.special_chars.is_none());
    let mut t = vec![];
    document::paragraphs(&ed(&b).doc.sections[0].blocks, &mut |p| t.push(p.text()));
    assert_eq!(t, ["Ver la web€"]);
}

#[test]
fn notes_toc_and_bookmarks() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.app.make(Action::Style(1));
    write(&mut b, "Capítulo");
    key(&mut b, Key::Enter, false, false);
    write(&mut b, "Texto");
    b.app.make(Action::Writer(Extra::Note(false)));
    write(&mut b, "Cita");
    assert_eq!(ed(&b).doc.notes.len(), 1);
    // To the start of the note, and then to that of the text.
    key(&mut b, Key::Home, true, false);
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    assert!(!ed(&b).in_body(v.current_selection().unwrap().1.p));
    key(&mut b, Key::Home, true, false);
    for a in [super::writer_layout::Am::Contents, super::writer_layout::Am::Accept] {
        b.app.make(Action::WriterLayout(a));
    }
    assert!(ed(&b).has_toc());
    b.paint();
    // Its links say where they go, and not the name of a bookmark that nobody has put.
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    let d = v.pages.iter().flat_map(|p| &p.links).map(|l| l.target.to_string()).find(|d| d.starts_with("#_Toc")).unwrap();
    assert!(b.app.place_name(&d).unwrap().contains("Capítulo") && b.app.place_name("https://example.org").is_none());
    // Inserting the table of contents is undone in one step.
    b.app.make(Action::Undo);
    assert!(!ed(&b).has_toc());
    key(&mut b, Key::End, true, false);
    b.app.make(Action::Writer(Extra::Bookmarks));
    write(&mut b, "aqui");
    key(&mut b, Key::Enter, false, false);
    assert_eq!(ed(&b).bookmarks().len(), 1);
}

#[test]
fn find_whole_words_and_paste_html() {
    let mut b = doc("casa casas Casa");
    b.app.make(Action::Find);
    write(&mut b, "casa");
    let n = |b: &Bench| match b.app.view() {
        Some(View::Word(v)) => v.matches.len(),
        _ => 0,
    };
    assert_eq!(n(&b), 3);
    b.app.make(Action::Herr(super::tools::Hr::Choice(1)));
    assert_eq!(n(&b), 2);
    b.app.make(Action::Herr(super::tools::Hr::Choice(0)));
    assert_eq!(n(&b), 1);
    key(&mut b, Key::Esc, false, false);
    key(&mut b, Key::End, true, false);
    b.app.paste_with(" x", Some("<p>uno <b>dos</b></p><ul><li>tres</li></ul>".into()));
    let mut t = vec![];
    document::paragraphs(&ed(&b).doc.sections[0].blocks, &mut |p| t.push(p.text()));
    assert_eq!(t, ["casa casas Casauno dos", "tres"]);
    // Copying from a document also produces HTML.
    key(&mut b, Key::Home, true, false);
    key(&mut b, Key::End, false, true);
    b.app.make(Action::Copy);
    let o = crate::clip::Offer::new(String::new(), b.app.take_extra());
    assert!(o.html().is_some_and(|h| h.contains("<b>dos</b>")));
}

/// A word is found, copied and replaced though its first letter is a drop cap.
#[test]
fn a_search_finds_a_word_with_a_drop_cap() {
    let mut b = doc("Había una vez");
    b.app.edit_word(|e, s| e.set_drop_cap(s, Some(document::edit::DropCapSettings { lines: 3, letters: 1, distance: 6. })));
    let Some(View::Word(v)) = b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) else { panic!() };
    v.find("había");
    assert_eq!(v.matches.iter().map(|m| m.1.len()).collect::<Vec<_>>(), [2]);
    v.next(0);
    assert_eq!(v.copy(), "Había");
    let mut f = Fonts::default();
    assert_eq!(v.replace(&mut f, "había", "Hubo", &Default::default(), false), Ok(1));
    v.find("Hubo una");
    assert_eq!(v.matches.len(), 1);
}

/// The text goes before the header and the footer, whether or not it is being edited yet.
#[test]
fn a_search_finds_the_text_before_the_header() {
    let mut b = doc("Acta de mayo");
    for footer in [false, true] {
        b.app.edit_word(|e, s| e.set_header_text(s, footer, &document::edit::HeaderText { zones: ["Reunión de mayo".into(), String::new(), String::new()], more: false }));
    }
    let find = |v: &mut WordView| {
        v.find("mayo");
        let y = |k: usize| v.matches[k].1.first().map(|q| v.laid_out_pages()[0].texts[q.0].y).unwrap();
        assert_eq!((v.matches.len(), v.which), (3, 0));
        [y(0), y(1), y(2)]
    };
    let Some(View::Word(v)) = b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) else { panic!() };
    let editing = find(v);
    assert!(editing[1] < editing[0] && editing[0] < editing[2], "{editing:?}");
    assert_eq!(find(&mut WordView::fresh(v.laid_out_pages().to_vec())), editing);
}

/// The line from a commented text to its comment goes below what floats over the text.
#[test]
fn the_line_of_a_comment_goes_below_floating_objects() {
    let mut b = doc("Hola mundo");
    select_back(&mut b, 5);
    b.app.make(Action::Writer(Extra::Comment));
    b.app.paste("Revisar");
    key(&mut b, Key::Enter, false, false);
    b.paint();
    let k = {
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        v.zoom_real()
    };
    // Painted with the page: a box in front of the text hides its part of the line.
    let Some(View::Word(v)) = b.app.tabs.first_mut().map(|t| &mut t.view) else { panic!() };
    let g = &v.pages[0];
    let (y, x) = (g.balloons[0].y + g.balloons[0].h, g.balloons[0].x + 60.);
    assert_eq!(g.below, g.commands.len());
    v.pages[0].commands.push(render::Command::Rect { x, y: y - 20., w: 100., h: 40., color: 0xFFFFFF });
    let (w, h) = (900, 600);
    let mut px = vec![0u32; w * h];
    b.app.paint(&mut px, w, h, 1.);
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    let (ox, oy) = v.origin(0);
    let line = layout::author_color(&v.pages[0].balloons[0].data.author);
    let near = |p: u32| (0..3).all(|i| (p >> (8 * i) & 255).abs_diff(line >> (8 * i) & 255) < 90);
    let seen = |a: f32, z: f32| {
        ((ox + a * k) as usize..(ox + z * k) as usize).any(|col| ((oy + y * k) as usize - 1..=(oy + y * k) as usize + 1).any(|py| near(px[py * w + col] & 0xFFFFFF)))
    };
    assert!(!seen(x + 2., x + 98.), "over the box");
    assert!(seen(x + 104., x + 200.), "beside it");
}

#[test]
fn right_to_left_paragraph_and_arrows_that_go_where_they_point() {
    let mut b = doc("שלום עולם");
    let x = |b: &Bench| {
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        v.cursor_screen().unwrap().0
    };
    b.app.make(Action::WriterLayout(super::writer_layout::Am::Direction(true)));
    b.paint();
    let mut p = vec![];
    document::paragraphs(&ed(&b).doc.sections[0].blocks, &mut |q| p.push(q.prop.rtl));
    assert_eq!(p, [true]);
    // At the end of the text, which is its left edge.
    let end = x(&b);
    key(&mut b, Key::Right, false, false);
    let back = x(&b);
    assert!(back > end, "{back} {end}");
    key(&mut b, Key::Left, false, false);
    assert!((x(&b) - end).abs() < 0.5);
    key(&mut b, Key::Home, false, false);
    assert!(x(&b) > back, "the start is on the right");
    // Ctrl+Shift+A puts it back.
    key(&mut b, Key::Char('a'), true, true);
    let mut p = vec![];
    document::paragraphs(&ed(&b).doc.sections[0].blocks, &mut |q| p.push(q.prop.rtl));
    assert_eq!(p, [false]);
}
