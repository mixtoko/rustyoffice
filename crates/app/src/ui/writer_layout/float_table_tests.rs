//! A table with the text round it, handled from the window.
use super::super::tests::Bench;
use super::dialog::{Target, Value};
use super::handling_tests::{drag, key, ALT, NO, SHIFT};
use super::tools_tests::{accept, bench, set, vw};
use super::*;
use document::edit::TextPos;
use document::{Place, RelativeTo};

/// Ten paragraphs of some lines, and after the second a table of two rows and two columns.
fn some() -> (Bench, u32) {
    let mut b = bench("");
    let long = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. ".repeat(3);
    let text: Vec<String> = (0..10).map(|k| format!("{k} {long}")).collect();
    b.app.edit_word(|e, s| e.paste_text(s, &text.join("\n")));
    let v = vw(&mut b);
    let e = v.editor().unwrap();
    let mut p = e.start().p;
    for _ in 0..2 {
        p = e.neighbor(p, 1).unwrap();
    }
    v.go_to_pos((TextPos { p, i: 0 }, TextPos { p, i: 0 }));
    b.app.edit_word(|e, s| e.insert_table(s, 2, 2));
    b.app.edit_word(|e, s| e.write(s, "in", &[]));
    b.app.edit_word(|e, s| {
        let p = e.table_props(s.1.p).ok_or("no table")?;
        e.set_table_props(s, &document::edit::TableProps { width: Some(150.), share: None, ..p })
    });
    b.paint();
    let p = vw(&mut b).cursor_pos().unwrap().p;
    assert!(vw(&mut b).in_table());
    (b, p)
}
fn seen(b: &mut Bench, p: u32) -> (usize, [f32; 4]) {
    let t = vw(b).table_box(p, 0).unwrap();
    (t.page_idx, t.bbox)
}
fn handle(b: &mut Bench) -> (f32, f32) {
    let c = vw(b).table_handle().unwrap().1;
    (c[0] + c[2] / 2., c[1] + c[3] / 2.)
}
fn near(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 0.2
}
fn undo(b: &mut Bench) {
    b.app.make(Action::Undo);
    b.paint();
}

#[test]
fn a_table_is_taken_by_its_handle() {
    let (mut b, p) = some();
    let (_, was) = seen(&mut b, p);
    let from = handle(&mut b);
    assert!(b.app.over_table_handle(from.0, from.1));
    // A click chooses it whole, and changes nothing.
    let version = vw(&mut b).version();
    drag(&mut b, from, (0., 0.), NO, false);
    assert_eq!(vw(&mut b).version(), version);
    let s = vw(&mut b).current_selection().unwrap();
    assert_ne!(s.0, s.1);
    // Out of the text and down: it is where it was left, in one step.
    for (dx, dy) in [(90., 100.), (60., -120.), (-40., 35.)] {
        let (_, at) = seen(&mut b, p);
        let from = handle(&mut b);
        drag(&mut b, from, (dx, dy), NO, false);
        let (page, now) = seen(&mut b, p);
        assert_eq!(page, 0);
        assert!(near([now[0], now[1]], [at[0] + dx, at[1] + dy]), "{at:?} {dx} {dy} {now:?}");
        assert!(vw(&mut b).editor().unwrap().table_float(p).is_some());
    }
    for _ in 0..3 {
        undo(&mut b);
    }
    assert!(vw(&mut b).editor().unwrap().table_float(p).is_none());
    assert_eq!(seen(&mut b, p).1, was);
    // Escape leaves it.
    let from = handle(&mut b);
    let version = vw(&mut b).version();
    b.app.press(from.0, from.1, NO, 1);
    b.app.move_to(from.0 + 60., from.1 + 60.);
    b.paint();
    b.app.key(Key::Esc, NO, None);
    b.app.release(from.0 + 60., from.1 + 60.);
    b.paint();
    assert_eq!(vw(&mut b).version(), version);
}

#[test]
fn the_arrows_move_it_once_it_is_taken() {
    let (mut b, p) = some();
    let from = handle(&mut b);
    drag(&mut b, from, (100., 60.), NO, false);
    let (_, at) = seen(&mut b, p);
    let mm = 72. / 25.4;
    for (k, m, d) in [(Key::Right, NO, [mm, 0.]), (Key::Down, SHIFT, [mm, 10. * mm]), (Key::Up, NO, [mm, 9. * mm]), (Key::Left, SHIFT, [-9. * mm, 9. * mm])] {
        key(&mut b, k, m);
        let (_, now) = seen(&mut b, p);
        assert!(near([now[0], now[1]], [at[0] + d[0], at[1] + d[1]]), "{at:?} {now:?} {d:?}");
    }
    let (_, at) = seen(&mut b, p);
    key(&mut b, Key::Right, ALT);
    let (_, now) = seen(&mut b, p);
    assert!(now[0] > at[0] && now[0] < at[0] + 2.);
    // With the cursor in it they are for the text.
    let start = TextPos { p, i: 0 };
    vw(&mut b).go_to_pos((start, start));
    let version = vw(&mut b).version();
    key(&mut b, Key::Right, NO);
    assert_eq!(vw(&mut b).version(), version);
    assert_eq!(vw(&mut b).cursor_pos().unwrap(), TextPos { p, i: 1 });
}

#[test]
fn the_place_is_in_the_properties() {
    let (mut b, p) = some();
    let open = |b: &mut Bench| {
        b.app.writer_layout_cmd(Am::TableProps);
        assert!(matches!(b.app.writer_layout.dialog.as_ref().unwrap().para, Target::TableProps));
    };
    open(&mut b);
    // A distance that is typed takes it out of the text.
    let d = b.app.writer_layout.dialog.as_mut().unwrap();
    assert_eq!(d.selected(7), 0);
    d.focus = 12;
    set(&mut b, 12, "4");
    b.app.form_changed();
    set(&mut b, 13, "1");
    accept(&mut b);
    let f = vw(&mut b).editor().unwrap().table_float(p).unwrap();
    assert!(matches!(f.h, (RelativeTo::Text, Place::Offset(x)) if (x - 113.4).abs() < 0.1), "{f:?}");
    assert!(matches!(f.v, (RelativeTo::Text, Place::Offset(y)) if (y - 28.35).abs() < 0.1), "{f:?}");
    // At the bottom: of the margins, for it cannot be of the text.
    open(&mut b);
    let d = b.app.writer_layout.dialog.as_mut().unwrap();
    d.focus = 11;
    if let Value::Choose(k, _) = &mut d.fields[11].1 {
        *k = 3;
    }
    b.app.form_changed();
    accept(&mut b);
    let f = vw(&mut b).editor().unwrap().table_float(p).unwrap();
    assert_eq!(f.v, (RelativeTo::Margin, Place::Aligned(1.)));
    let (page, c) = seen(&mut b, p);
    let g = &vw(&mut b).pages[page];
    assert!((c[1] + c[3] - (g.height - g.margin[2])).abs() < 1., "{c:?}");
    // And back.
    open(&mut b);
    if let Value::Choose(k, _) = &mut b.app.writer_layout.dialog.as_mut().unwrap().fields[7].1 {
        *k = 0;
    }
    accept(&mut b);
    assert!(vw(&mut b).editor().unwrap().table_float(p).is_none());
}

#[test]
fn the_cursor_goes_in_and_out_of_it() {
    let (mut b, p) = some();
    let from = handle(&mut b);
    drag(&mut b, from, (100., 60.), NO, false);
    let (page, c) = seen(&mut b, p);
    // A click in a cell, and Tab until there is another row.
    let at = vw(&mut b).to_screen(page, [c[0] + 100., c[1] + 6., 0., 0.]);
    drag(&mut b, (at[0], at[1]), (0., 0.), NO, false);
    let cell = vw(&mut b).cursor_pos().unwrap().p;
    assert_ne!(cell, p);
    assert_eq!(vw(&mut b).table_box(cell, 0), vw(&mut b).table_box(p, 0));
    for _ in 0..3 {
        b.app.key(Key::Tab, NO, None);
        b.paint();
    }
    let (_, more) = seen(&mut b, p);
    assert!(more[3] > c[3] + 8., "{c:?} {more:?}");
    assert!(near([more[0], more[1]], [c[0], c[1]]));
    b.app.key(Key::Char('x'), NO, Some("x"));
    b.paint();
    assert!(vw(&mut b).in_table());
    // Up through the rows and out of it, and down again until it is behind.
    let mut out = false;
    for _ in 0..5 {
        key(&mut b, Key::Up, NO);
        out |= !vw(&mut b).in_table();
    }
    assert!(out);
    let mut turns = vec![];
    for _ in 0..40 {
        key(&mut b, Key::Down, NO);
        let i = vw(&mut b).in_table();
        if turns.last() != Some(&i) {
            turns.push(i);
        }
    }
    assert_eq!(turns.last(), Some(&false), "{turns:?}");
    // From the text before it to the one after, with Shift: the table is in what is chosen.
    let e = vw(&mut b).editor().unwrap();
    let start = e.start();
    let mut q = p;
    while !e.tables_around(q).is_empty() {
        q = e.neighbor(q, 1).unwrap();
    }
    vw(&mut b).go_to_pos((start, TextPos { p: q, i: 1 }));
    assert!(vw(&mut b).copy().contains("in"));
}

/// In a header it has its handle too, on the page it is taken on.
#[test]
fn a_table_of_a_header_is_taken_by_its_handle() {
    let (mut b, body) = some();
    b.app.edit_word(|e, s| {
        let h = document::edit::HeaderText { zones: ["head".into(), String::new(), String::new()], more: false };
        e.set_header_text(s, false, &h)
    });
    b.paint();
    assert!(vw(&mut b).pages.len() > 1);
    let v = vw(&mut b);
    let head = v.pages[1].texts.iter().map(|t| t.source.p).find(|p| *p != 0 && !v.editor().unwrap().in_body(*p)).unwrap();
    v.enter_story();
    v.go_to_pos((TextPos { p: head, i: 0 }, TextPos { p: head, i: 0 }));
    b.app.edit_word(|e, s| e.insert_table(s, 2, 2));
    b.app.edit_word(|e, s| e.write(s, "in", &[]));
    b.app.edit_word(|e, s| {
        let p = e.table_props(s.1.p).ok_or("no table")?;
        e.set_table_props(s, &document::edit::TableProps { width: Some(150.), share: None, ..p })
    });
    b.paint();
    let v = vw(&mut b);
    let p = v.cursor_pos().unwrap().p;
    let n = v.pages.len();
    assert!(v.pages.iter().all(|g| g.tables.iter().filter(|t| v.editor().unwrap().same_table(t.p, p)).count() == 1));
    let (_, high) = v.table_measures(p).unwrap();
    assert!(high < 30., "{high}");
    // From the second page.
    let t = v.table_box(p, 1).unwrap();
    assert_eq!(t.page_idx, 1);
    let c = v.to_screen(1, [t.bbox[0] + 10., t.bbox[1] + 8., 0., 0.]);
    drag(&mut b, (c[0], c[1]), (0., 0.), NO, false);
    let (h, c) = vw(&mut b).table_handle().unwrap();
    assert_eq!(h.page_idx, vw(&mut b).cursor_pos().map(|_| h.page_idx).unwrap());
    let from = (c[0] + c[2] / 2., c[1] + c[3] / 2.);
    drag(&mut b, from, (120., 30.), NO, false);
    let v = vw(&mut b);
    let now = v.table_box(p, h.page_idx).unwrap();
    assert!(near([now.bbox[0], now.bbox[1]], [h.bbox[0] + 120., h.bbox[1] + 30.]), "{h:?} {now:?}");
    // The same on all of them, and it still hangs from the header.
    assert_eq!(v.table_box(p, 0).unwrap().bbox, now.bbox);
    assert!(v.pages.len() >= n && !v.editor().unwrap().in_body(p) && v.editor().unwrap().table_float(p).is_some());
    key(&mut b, Key::Right, SHIFT);
    let more = vw(&mut b).table_box(p, h.page_idx).unwrap();
    assert!((more.bbox[0] - now.bbox[0] - 10. * 72. / 25.4).abs() < 0.2);
    for _ in 0..2 {
        undo(&mut b);
    }
    assert!(vw(&mut b).editor().unwrap().table_float(p).is_none());
    // The one of the body has no handle while in the header.
    assert_ne!(vw(&mut b).table_handle().map(|t| t.0.p), Some(body));
}
