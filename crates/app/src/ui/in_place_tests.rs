use super::super::dialog::{Act, Open};
use super::super::tests::Bench;
use super::*;

fn types(b: &mut Bench, s: &str) {
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
}
/// A sheet with a chart that has three titles, chosen.
fn sheet(rtl: bool) -> (Bench, ChartPlace) {
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.app.paste("a\t1\nb\t2\n");
    b.app.edit(|e, v| {
        let k = e.insert_chart(&mut v.workbook, 0, ::spreadsheet::Range::read("A1:B2").unwrap(), 0)?;
        let mut g = v.workbook.refreshed_chart(v.workbook.sheets[0].chart(k).unwrap(), 0);
        (g.title, g.x.title, g.y.title) = (Some("Head".into()), Some("Across".into()), Some("Up".into()));
        e.set_chart(&mut v.workbook, 0, k, &g)?;
        if rtl { e.right_to_left(&mut v.workbook, 0, true) } else { Ok(()) }
    })
    .unwrap();
    b.app.sheet_view().unwrap().selected = Some(0);
    b.paint();
    (b, ChartPlace::Sheet { sheet: 0, object: 0, member: None })
}
/// The middle of a title in the window.
fn middle(b: &mut Bench, place: ChartPlace, which: Which) -> (f32, f32) {
    let (c, unit) = b.app.chart_on_screen(place).unwrap();
    let g = b.app.chart_of(place).unwrap();
    let v = render::charts::titles(&g, (c[2], c[3]), unit, &mut b.app.fonts);
    let [x, y, w, h] = v.iter().find(|t| t.which == which).unwrap().area;
    (c[0] + x + w / 2., c[1] + y + h / 2.)
}
fn double(b: &mut Bench, (x, y): (f32, f32)) {
    b.click(x, y);
    b.app.press(x, y, Mods::default(), 2);
    b.app.release(x, y);
    b.paint();
}
fn all(b: &mut Bench) {
    b.app.key(Key::Char('a'), Mods { ctrl: true, ..Default::default() }, None);
}

#[test]
fn the_titles_of_a_chart_of_a_sheet() {
    for rtl in [false, true] {
        let (mut b, place) = sheet(rtl);
        for which in [Which::Chart, Which::X, Which::Y] {
            let at = middle(&mut b, place, which);
            double(&mut b, at);
            assert!(b.app.dialog.is_none() && b.app.in_place.is_some(), "{which:?} {rtl}");
            let before = which.text(&b.app.chart_of(place).unwrap()).to_string();
            all(&mut b);
            types(&mut b, "New");
            b.paint();
            b.key(Key::Enter, false);
            assert!(b.app.in_place.is_none());
            assert_eq!(which.text(&b.app.chart_of(place).unwrap()), "New");
            // One step.
            b.app.make(Action::Undo);
            assert_eq!(which.text(&b.app.chart_of(place).unwrap()), before);
            b.paint();
            b.app.sheet_view().unwrap().selected = Some(0);
        }
        // Out of them, its dialog.
        let c = b.app.chart_on_screen(place).unwrap().0;
        double(&mut b, (c[0] + c[2] / 2., c[1] + c[3] / 2.));
        assert!(b.app.dialog.is_some() && b.app.in_place.is_none());
    }
}

#[test]
fn it_is_left_with_whatever_is_done_elsewhere() {
    let (mut b, place) = sheet(false);
    let head = |b: &mut Bench| Which::Chart.text(&b.app.chart_of(place).unwrap()).to_string();
    let at = middle(&mut b, place, Which::Chart);
    // Several lines, and another click.
    double(&mut b, at);
    b.key(Key::End, false);
    b.app.key(Key::Enter, Mods { shift: true, ..Default::default() }, None);
    types(&mut b, "two");
    b.paint();
    b.click(b.app.content[0] + 200., b.app.content[1] + b.app.content[3] - 40.);
    assert_eq!((head(&mut b).as_str(), b.app.in_place.is_none()), ("Head\ntwo", true));
    b.app.make(Action::Undo);
    // Nothing changed, no step.
    let version = |b: &mut Bench| b.app.tabs[0].editor.as_ref().unwrap().version();
    let was = version(&mut b);
    b.app.sheet_view().unwrap().selected = Some(0);
    b.paint();
    double(&mut b, at);
    b.key(Key::Esc, false);
    assert_eq!((version(&mut b), b.app.in_place.is_none()), (was, true));
    // What is copied and pasted in it is only text.
    double(&mut b, at);
    all(&mut b);
    b.app.paste("x\ty\n");
    assert_eq!(b.app.in_place.as_ref().unwrap().field.text, "x y");
    // An order leaves it; without text there is no title.
    all(&mut b);
    b.key(Key::Delete, false);
    b.app.make(Action::NewSheet);
    let g = b.app.chart_of(place).unwrap();
    assert!(g.title.is_none() && g.no_title);
}

#[test]
fn in_a_document_and_in_a_slide() {
    for slides in [false, true] {
        let mut b = Bench::new();
        if slides { b.app.new_presentation() } else { _ = b.app.make(Action::NewDocument) }
        b.paint();
        b.app.make(Action::Dialog(Act::Open(Open::NewChart)));
        b.app.dialog_action(Act::Accept);
        b.paint();
        if let Some(View::Word(v)) = b.app.view() {
            let c = v.to_screen(0, v.pages[0].objects[0].bbox);
            b.click(c[0] + c[2] / 2., c[1] + 60.);
        }
        let place = b.app.chart_place().unwrap();
        let mut g = b.app.chart_of(place).unwrap();
        (g.title, g.y.title) = (Some("Head".into()), Some("Up".into()));
        assert!(b.app.put_chart(place, &g, None));
        b.paint();
        for which in [Which::Chart, Which::Y] {
            let at = middle(&mut b, place, which);
            double(&mut b, at);
            assert!(b.app.dialog.is_none() && b.app.in_place.is_some(), "{which:?} {slides}");
            all(&mut b);
            types(&mut b, "Año");
            b.paint();
            b.key(Key::Enter, false);
            assert_eq!(which.text(&b.app.chart_of(place).unwrap()), "Año");
            b.app.make(Action::Undo);
            assert_ne!(which.text(&b.app.chart_of(place).unwrap()), "Año");
            b.paint();
            assert!(b.app.chosen_chart());
        }
    }
}

#[test]
fn a_note_in_view_is_written_inside() {
    for rtl in [false, true] {
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.app.edit(|e, v| {
            e.set_comment(&mut v.workbook, 0, (3, 2), Some("one note with words enough for two lines".into()))?;
            e.show_comment(&mut v.workbook, 0, (3, 2), true)?;
            if rtl { e.right_to_left(&mut v.workbook, 0, true) } else { Ok(()) }
        })
        .unwrap();
        b.paint();
        let [(r, cell)] = b.app.pinned[..] else { panic!("{}", b.app.pinned.len()) };
        assert_eq!(cell, (3, 2));
        assert!(r[0] >= b.app.content[0], "{r:?}");
        double(&mut b, (r[0] + 20., r[1] + 12.));
        assert!(b.app.in_place.as_ref().is_some_and(|p| p.seen.as_ref().unwrap().lines.len() == 2 && p.field.cur < 8), "{rtl}");
        // Down goes to the piece below, and the end is that of the text.
        b.key(Key::Down, false);
        assert!(b.app.in_place.as_ref().unwrap().field.cur > 20);
        b.key(Key::End, false);
        b.key(Key::Enter, false);
        types(&mut b, "more");
        b.paint();
        b.key(Key::Esc, false);
        let note = |b: &mut Bench| b.app.sheet_view().unwrap().workbook.sheets[0].comments.get(&(3, 2)).cloned();
        assert_eq!(note(&mut b).as_deref(), Some("one note with words enough for two lines\nmore"));
        b.app.make(Action::Undo);
        assert_eq!(note(&mut b).as_deref(), Some("one note with words enough for two lines"));
        // From the menu too, when it is seen.
        b.app.sheet_view().unwrap().choose(::spreadsheet::Range::single(3, 2));
        b.paint();
        b.app.dialog_action(Act::Open(Open::Note));
        assert!(b.app.dialog.is_none() && b.app.in_place.is_some());
    }
}

#[test]
fn a_text_in_pieces() {
    let mut f = render::Fonts::default();
    let face = f.find("Carlito", false, false);
    let mut cut = |s: &str, w: f32| wrapped(s, w, &mut |l| f.shape_line(&face, l, None)).into_iter().map(|(a, b)| s[a..b].to_string()).collect::<Vec<_>>();
    assert_eq!(cut("", 5.), [""]);
    assert_eq!(cut("a\n\nb", 5.), ["a", "", "b"]);
    assert_eq!(cut("some words here", 5.), ["some words ", "here"]);
    assert_eq!(cut("wwwwwwwwww", 3.).concat(), "wwwwwwwwww");
    assert!(cut("wwwwwwwwww", 3.).len() > 2);
}

fn says(b: &Bench) -> (String, usize) {
    b.app.in_place.as_ref().map(|p| (p.field.text.clone(), p.field.cur)).unwrap()
}
/// A note in view that is being written.
fn note(text: &str) -> Bench {
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.app.edit(|e, v| {
        e.set_comment(&mut v.workbook, 0, (3, 2), Some(text.into()))?;
        e.show_comment(&mut v.workbook, 0, (3, 2), true)
    })
    .unwrap();
    b.paint();
    assert!(b.app.write_note(0, (3, 2), None));
    b.paint();
    b
}

/// Several keys can come before it is drawn again.
#[test]
fn keys_in_a_row_without_drawing() {
    for k in [Key::End, Key::Home, Key::Up, Key::Down] {
        let mut b = note("ñññ\nñññ");
        all(&mut b);
        b.app.key(Key::Backspace, Mods::default(), None);
        b.app.key(k, Mods::default(), None);
        assert_eq!(says(&b), (String::new(), 0));
        let mut b = note("ñññ\nñññ");
        b.app.key(Key::Char('a'), Mods { ctrl: true, ..Default::default() }, None);
        b.app.key(Key::Home, Mods::default(), None);
        types(&mut b, "a");
        b.app.key(k, Mods::default(), None);
        types(&mut b, "z");
        b.app.key(Key::Down, Mods::default(), None);
        b.app.key(Key::Up, Mods { shift: true, ..Default::default() }, None);
        let (x, y) = (b.app.in_place.as_ref().unwrap().seen.as_ref().unwrap().area[0] + 30., b.app.in_place.as_ref().unwrap().seen.as_ref().unwrap().area[1] + 30.);
        b.app.press(x, y, Mods::default(), 1);
        b.app.key(Key::Delete, Mods::default(), None);
        b.app.move_to(x + 40., y);
        b.app.release(x, y);
        b.paint();
    }
    let mut b = note("ñññ\nñññ");
    b.app.key(Key::Home, Mods { ctrl: true, ..Default::default() }, None);
    b.app.in_place.as_mut().unwrap().field.set(0, false);
    types(&mut b, "a");
    b.app.key(Key::Down, Mods::default(), None);
    types(&mut b, "z");
    let t = says(&b).0;
    assert!(t.starts_with("añññ\n") && t.contains('z'), "{t}");
}
#[test]
fn undone_and_redone_by_steps() {
    let ctrl = Mods { ctrl: true, ..Default::default() };
    let mut b = note("one");
    let z = |b: &mut Bench| b.app.key(Key::Char('z'), ctrl, None);
    let y = |b: &mut Bench| b.app.key(Key::Char('y'), ctrl, None);
    b.app.key(Key::End, Mods::default(), None);
    types(&mut b, " two");
    b.app.key(Key::Enter, Mods::default(), None);
    types(&mut b, "three");
    b.app.paste(" pasted");
    all(&mut b);
    b.app.key(Key::Delete, Mods::default(), None);
    let steps = ["", "one two\nthree pasted", "one two\nthree", "one two\n", "one two", "one"];
    for (k, s) in steps.iter().enumerate() {
        assert_eq!(says(&b).0, *s, "{k}");
        if k < 5 {
            z(&mut b);
        }
    }
    // There is nothing else: it goes on being written, and the note as it was.
    z(&mut b);
    assert_eq!(says(&b).0, "one");
    for s in steps.iter().rev().skip(1) {
        y(&mut b);
        assert_eq!(says(&b).0, *s);
    }
    // From the menu it is the same, and another change leaves nothing to do again.
    b.app.make(Action::Undo);
    assert_eq!(says(&b).0, "one two\nthree pasted");
    b.app.make(Action::Redo);
    assert_eq!(says(&b).0, "");
    b.app.make(Action::Undo);
    types(&mut b, "!");
    y(&mut b);
    assert_eq!(says(&b).0, "one two\nthree pasted!");
    b.app.key(Key::Esc, Mods::default(), None);
    let now = |b: &mut Bench| b.app.sheet_view().unwrap().workbook.sheets[0].comments.get(&(3, 2)).cloned();
    assert_eq!(now(&mut b).as_deref(), Some("one two\nthree pasted!"));
    z(&mut b);
    assert_eq!(now(&mut b).as_deref(), Some("one"));
}
#[test]
fn the_titles_of_a_protected_sheet_are_not_written() {
    let (mut b, place) = sheet(false);
    b.app.edit(|e, v| e.protect_sheet(&mut v.workbook, 0, "", Default::default())).unwrap();
    b.app.tabs[0].note = None;
    b.paint();
    let at = middle(&mut b, place, Which::Chart);
    double(&mut b, at);
    assert!(b.app.in_place.is_none() && b.app.dialog.is_none());
    assert_eq!(b.app.tabs[0].note.as_deref(), Some("La hoja está protegida"));
}
/// It has changed, or it is not there: what was written cannot be put, and it is said.
#[test]
fn what_cannot_be_put_is_said() {
    let mut b = note("one");
    types(&mut b, " two");
    b.app.edit(|e, v| e.set_comment(&mut v.workbook, 0, (3, 2), Some("other".into()))).unwrap();
    b.app.tabs[0].note = None;
    b.app.key(Key::Esc, Mods::default(), None);
    assert!(b.app.tabs[0].note.as_ref().is_some_and(|n| n.contains("one two")), "{:?}", b.app.tabs[0].note);
    let (mut b, place) = sheet(false);
    let at = middle(&mut b, place, Which::Chart);
    double(&mut b, at);
    types(&mut b, "New");
    b.app.edit(|e, v| e.remove_items(&mut v.workbook, 0, &[::spreadsheet::objects_many::Item::Object(0)])).unwrap();
    b.app.tabs[0].note = None;
    b.app.key(Key::Enter, Mods::default(), None);
    assert!(b.app.tabs[0].note.as_ref().is_some_and(|n| n.contains("New")), "{:?}", b.app.tabs[0].note);
}
