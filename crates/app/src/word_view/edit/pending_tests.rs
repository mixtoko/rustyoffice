//! Typing in a long document, with the pages further down laid out in another thread: whenever it
//! arrives, the pages, the cursor and the saved file are those of laying out everything each time.
use super::*;
use std::sync::mpsc;

fn long() -> Vec<u8> {
    let mut t = String::from("# Title\n\n");
    for i in 0..1800 {
        t += &match i % 23 {
            5 => format!("- item {i}\n- another\n\n"),
            9 => format!("## Part {i}\n\n"),
            _ => format!("Paragraph {i} {}\n\n", "some words that fill lines ".repeat(i % 11)),
        };
    }
    document::plain::to_docx(t.as_bytes(), document::plain::Format::Markdown).unwrap().0
}
fn view(b: &[u8], f: &mut Fonts) -> WordView {
    let mut v = WordView::fresh(vec![]);
    v.area = [0., 0., 900., 700.];
    v.set_editor(Editor::new(b.to_vec()).unwrap(), f);
    v
}
fn shown(p: &[layout::Page]) -> Vec<String> {
    p.iter().map(|g| g.texts.iter().map(|t| format!("{} {} {} {:?} {}|", t.x, t.y, t.w, t.source, t.shape.text)).collect()).collect()
}
/// A paragraph with text on that page.
fn place(v: &WordView, page: usize) -> TextPos {
    let t = v.pages[page].texts.iter().find(|t| t.source.p != 0 && t.shape.text.len() > 3).unwrap();
    TextPos { p: t.source.p, i: t.source.begin + 2 }
}

#[test]
fn typing_with_the_rest_on_its_way() {
    let b = long();
    let mut f = Fonts::default();
    let (mut v, mut w) = (view(&b, &mut f), view(&b, &mut f));
    assert!(v.pages.len() > 60, "{}", v.pages.len());
    let (tx, rx) = mpsc::channel();
    v.wake_with(|| move || tx.send(()).unwrap_or_default());
    let mut waited = 0;
    for (k, page) in [30, v.pages.len() - 2].into_iter().enumerate() {
        let s = place(&w, page);
        for v in [&mut v, &mut w] {
            v.finish_layout();
            v.set_sel((s, s));
        }
        // e: Enter; b: Backspace; z and y: undo and redo; l: a list, which touches everything.
        for (i, c) in "eeexbbeezyzxblexzz".chars().enumerate() {
            for v in [&mut v, &mut w] {
                match c {
                    'e' => v.edit(&mut f, |e, s| e.split(s)).unwrap(),
                    'b' => v.edit(&mut f, |e, s| if s.0 == s.1 { e.delete_forward(s.1, -1, false) } else { e.delete(s) }).unwrap(),
                    'z' | 'y' => _ = v.undo(&mut f, c == 'y'),
                    'l' => v.edit(&mut f, |e, s| e.paragraphs_with(s, &document::edit::ParaFormat::List(Some(false)))).unwrap(),
                    _ => v.write(&mut f, "x").unwrap(),
                }
            }
            waited += v.in_background() as usize;
            let place = format!("page {page}, step {i} ({c})");
            assert_eq!(v.selection().ok(), w.selection().ok(), "{place}");
            // Where the cursor is it already looks as it will.
            if c != 'l' && v.editing.as_ref().unwrap().checkpoints.stale().is_none_or(|n| n > 0) {
                assert!(v.cursor() == w.cursor(), "{place}: {:?} {:?}", v.cursor(), w.cursor());
            }
            // Sometimes it arrives before the next key.
            if (i + k) % 5 == 0 && v.in_background() {
                rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap();
                while rx.try_recv().is_ok() {}
                v.receive_background(&mut f);
            }
            if (i + k) % 7 == 0 {
                v.finish_layout();
            }
            if !v.in_background() {
                assert_eq!(v.pages.len(), w.pages.len(), "{place}");
                assert!(shown(&v.pages) == shown(&w.pages), "{place}");
                assert!(v.cursor() == w.cursor(), "{place}");
            }
        }
        v.finish_layout();
        assert!(shown(&v.pages) == shown(&w.pages));
    }
    assert!(waited > 8, "{waited}");
    // Saving does not need the pages.
    v.edit(&mut f, |e, s| e.split(s)).unwrap();
    w.edit(&mut f, |e, s| e.split(s)).unwrap();
    assert!(v.bytes().unwrap() == w.bytes().unwrap());
}

/// Waits for what is being laid out. What was before the last change may come first.
fn receive(v: &mut WordView, rx: &mpsc::Receiver<()>, f: &mut Fonts) {
    loop {
        rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap();
        if v.receive_background(f) {
            return;
        }
    }
}

/// Ctrl+End and Ctrl+Home right after a change: they do not wait for the other thread, the text of
/// that end is there, and what is typed then goes where it has to.
#[test]
fn the_ends_do_not_wait_for_the_rest() {
    let b = long();
    let mut f = Fonts::default();
    let (mut v, mut w) = (view(&b, &mut f), view(&b, &mut f));
    let (tx, rx) = mpsc::channel();
    v.wake_with(|| move || tx.send(()).unwrap_or_default());
    let n = v.pages.len();
    let mut waited = 0;
    for (k, page) in [3, n / 2, 3, n / 2, n / 3, 3].into_iter().enumerate() {
        let s = place(&w, page);
        let (extend, type_at_once, first) = (k % 2 == 1, k >= 2, k == 4);
        for v in [&mut v, &mut w] {
            v.finish_layout();
            v.set_sel((s, s));
            // Enough to move the pages after it.
            for _ in 0..4 {
                v.edit(&mut f, |e, s| e.split(s)).unwrap();
            }
            v.prepare_edge(&mut f, first, extend);
            v.move_cursor(if first { Key::Home } else { Key::End }, extend, true);
        }
        waited += v.in_background() as usize;
        assert_eq!(v.selection().ok(), w.selection().ok(), "{k}");
        // What is seen there is the end of the text, whole.
        let last = |v: &WordView| {
            let g = &v.pages[v.sel.unwrap().1.page_idx];
            g.texts.iter().map(|t| t.shape.text.to_string()).collect::<String>()
        };
        let (a, c) = (last(&v), last(&w));
        assert!(!a.trim().is_empty() && (a.contains("Paragraph 1799") == c.contains("Paragraph 1799")), "{k}: {a}");
        if type_at_once {
            for v in [&mut v, &mut w] {
                v.write(&mut f, "end").unwrap();
            }
            assert_eq!(v.selection().ok(), w.selection().ok(), "{k}");
        }
        if v.in_background() && !type_at_once {
            let height = v.end_height().unwrap() - v.y;
            receive(&mut v, &rx, &mut f);
            let now = v.end_height().unwrap() - v.y;
            assert!(now >= 0. && now <= v.area[3] as f64 && (now - height).abs() < v.area[3] as f64, "{k}: {height} {now}");
        }
        v.finish_layout();
        while rx.try_recv().is_ok() {}
        assert!(shown(&v.pages) == shown(&w.pages), "{k}");
        assert_eq!(v.selection().ok(), w.selection().ok(), "{k}");
    }
    assert!(waited >= 4, "{waited}");
    assert!(v.bytes().unwrap() == w.bytes().unwrap());
}

/// Several selections get their format at once and are still there, on their letters, when the
/// pages from the other thread arrive.
#[test]
fn several_selections_with_the_rest_on_its_way() {
    let b = long();
    let mut f = Fonts::default();
    let (mut v, mut w) = (view(&b, &mut f), view(&b, &mut f));
    let (tx, rx) = mpsc::channel();
    v.wake_with(|| move || tx.send(()).unwrap_or_default());
    let word = |p: TextPos| (p, TextPos { i: p.i + 5, ..p });
    let (one, last) = (word(place(&w, 3)), word(place(&w, w.pages.len() - 3)));
    let size = [document::edit::CharFormat::Size(30.)];
    for v in [&mut v, &mut w] {
        v.set_sel(last);
        v.keep_ranges(vec![one]);
        assert_eq!(v.more_texts(), [one]);
        v.edit_background(&mut f, |e, s| e.format_value(s, &size)).unwrap();
        assert_eq!((v.selection().ok(), v.more_texts()), (Some(last), vec![one]));
    }
    assert!(v.in_background() && !w.in_background());
    rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap();
    assert!(v.receive_background(&mut f));
    assert_eq!((v.selection().ok(), v.more_texts()), (Some(last), vec![one]));
    assert!(shown(&v.pages) == shown(&w.pages));
    assert!(v.bytes().unwrap() == w.bytes().unwrap());
}

/// The first click only lays out what can be seen.
#[test]
fn a_click_does_not_wait_for_the_rest() {
    let b = long();
    let mut f = Fonts::default();
    let whole = view(&b, &mut f);
    for page in [0, 6, 60] {
        let mut v = WordView::fresh(layout::layout(&Editor::new(b.clone()).unwrap().doc, &mut f));
        v.area = whole.area;
        v.scroll_to(true, v.top(page));
        let y = v.y;
        v.press(450., 350., false, 1);
        let at = v.sel;
        let (tx, rx) = mpsc::channel();
        v.set_editor_here(Editor::new(b.clone()).unwrap(), &mut f, move || tx.send(()).unwrap_or_default());
        // Far from the beginning it is all done at once.
        assert_eq!(v.in_background(), page < 24, "{page}");
        assert!(v.sel == at && at.is_some() && v.y == y, "{page}");
        let s = v.selection().unwrap();
        // Selecting further than what is ready.
        for _ in 0..40 {
            v.drag(450., 9000.);
        }
        assert!(v.selection().unwrap().1.p > s.1.p && v.selection().unwrap().0 == s.0, "{page}");
        if v.in_background() {
            receive(&mut v, &rx, &mut f);
        }
        assert!(shown(&v.pages) == shown(&whole.pages), "{page}");
    }
}

/// Enter, Backspace and letters in a note, in a cell and in a paragraph with a note only read and
/// lay out what they touch: the pages and the word count are those of doing it all again.
#[test]
fn typing_in_notes_and_cells() {
    let mut f = Fonts::default();
    let mut v = view(&long(), &mut f);
    let mut places = vec![];
    for page in [2, 9] {
        let s = place(&v, page);
        let at = TextPos { p: s.p, i: 0 };
        v.edit(&mut f, |e, _| e.insert_table((at, at), 2, 2)).unwrap();
        v.finish_layout();
        let cell = v.selection().unwrap().1;
        v.edit(&mut f, |e, _| e.write((cell, cell), "in the cell", &[])).unwrap();
        v.edit(&mut f, |e, _| e.insert_note((s, s), false)).unwrap();
        v.finish_layout();
        v.edit(&mut f, |e, s| e.write(s, "the text of the note", &[])).unwrap();
        let note = v.selection().unwrap().1;
        places.extend([TextPos { i: 3, ..cell }, TextPos { i: 5, ..note }, note, s]);
    }
    v.finish_layout();
    for at in places {
        v.set_sel((at, at));
        for (i, c) in "xexbbezyzxzzeeexbb".chars().enumerate() {
            match c {
                'e' => v.edit(&mut f, |e, s| e.split(s)).unwrap(),
                'b' => v.edit(&mut f, |e, s| e.delete_forward(s.1, -1, false)).unwrap(),
                'z' | 'y' => _ = v.undo(&mut f, c == 'y'),
                _ => v.write(&mut f, "x").unwrap(),
            }
            let count = v.word_count();
            v.finish_layout();
            let e = &mut v.editing.as_mut().unwrap().ed;
            let place = format!("{at:?}, step {i} ({c})");
            assert!(shown(&layout::layout_editable(&e.doc, &mut f).0) == shown(&v.pages), "{place}");
            v.count = Default::default();
            assert!(count == v.word_count(), "{place}");
        }
    }
}

/// Bold on everything, undoing it and moving by pages only wait for what is seen and the ends of what
/// is chosen; the rest arrives after, and is that of laying out everything.
#[test]
fn everything_chosen_with_the_rest_on_its_way() {
    let b = long();
    let mut f = Fonts::default();
    let (mut v, mut w) = (view(&b, &mut f), view(&b, &mut f));
    v.wake_with(|| || ());
    let bold = [document::edit::CharFormat::Size(15.)];
    for y in [0., 9000.] {
        for v in [&mut v, &mut w] {
            v.all();
            v.scroll_to(true, y);
        }
        for c in "fzyzyf".chars() {
            for v in [&mut v, &mut w] {
                match c {
                    'f' => v.format_values(&mut f, &bold).unwrap(),
                    _ => _ = v.undo(&mut f, c == 'y'),
                }
            }
            assert!(v.in_background(), "{y} {c}");
            assert_eq!(v.selection().ok(), w.selection().ok(), "{y} {c}");
            let count = v.word_count();
            assert_eq!(count, w.word_count());
            w.count = Default::default();
            assert_eq!(count, w.word_count());
            if c != 'y' {
                v.finish_layout();
                assert!(shown(&v.pages) == shown(&w.pages), "{y} {c}");
                assert_eq!(v.selection().ok(), w.selection().ok(), "{y} {c}");
                // The end of what is chosen is still seen.
                let seen = |v: &WordView| v.end_height().is_some_and(|h| (v.y..v.y + 700.).contains(&h));
                assert!(seen(&v) && seen(&w), "{y} {c}: {} {}", v.y, w.y);
            }
        }
    }
    // After Enter at the beginning the next page is ready, and the last ones are not.
    let s = place(&w, 0);
    for v in [&mut v, &mut w] {
        v.scroll_to(true, 0.);
        v.set_sel((s, s));
        v.edit(&mut f, |e, s| e.split(s)).unwrap();
    }
    assert!(v.in_background() && v.next_pages_ready());
    for v in [&mut v, &mut w] {
        v.move_cursor(Key::PageDown, false, false);
    }
    assert_eq!(v.selection().ok(), w.selection().ok());
    v.scroll_to(true, v.top(50));
    assert!(!v.next_pages_ready());
    v.finish_layout();
    assert!(v.next_pages_ready());
}

/// Typing where what was chosen ended, before the rest arrives.
#[test]
fn typing_after_undoing_everything() {
    let b = long();
    let mut f = Fonts::default();
    let bold = [document::edit::CharFormat::Bold(true)];
    for steps in ["fzyz>x", "f>x", "fz>x", "fz<xe", "fzy>exb"] {
        let (mut v, mut w) = (view(&b, &mut f), view(&b, &mut f));
        v.wake_with(|| || ());
        for v in [&mut v, &mut w] {
            v.all();
        }
        for (i, c) in steps.chars().enumerate() {
            for v in [&mut v, &mut w] {
                match c {
                    'f' => v.format_values(&mut f, &bold).unwrap(),
                    'z' | 'y' => _ = v.undo(&mut f, c == 'y'),
                    '>' | '<' => _ = v.move_cursor(if c == '>' { Key::Right } else { Key::Left }, false, false),
                    'e' => v.edit(&mut f, |e, s| e.split(s)).unwrap(),
                    'b' => v.edit(&mut f, |e, s| e.delete_forward(s.1, -1, false)).unwrap(),
                    _ => v.write(&mut f, "x").unwrap(),
                }
            }
            assert_eq!(v.selection().ok(), w.selection().ok(), "{steps} {i}");
        }
        v.finish_layout();
        assert!(shown(&v.pages) == shown(&w.pages), "{steps}");
    }
}

/// What is typed in a header or a footer is seen at once where the cursor is and gets to the other
/// pages later, without laying them out again unless it takes more room.
#[test]
fn typing_in_a_header_with_the_rest_on_its_way() {
    use document::edit::HeaderText;
    let mut e = Editor::new(long()).unwrap();
    let s = (e.start(), e.start());
    e.set_header_text(s, false, &HeaderText { zones: ["Report".into(), String::new(), "\u{E000}".into()], more: false }).unwrap();
    e.set_header_text(s, true, &HeaderText { zones: ["Page \u{E000} of \u{E001}".into(), String::new(), String::new()], more: false }).unwrap();
    let b = e.bytes().unwrap();
    let mut f = Fonts::default();
    let (mut v, mut w) = (view(&b, &mut f), view(&b, &mut f));
    let (tx, rx) = mpsc::channel();
    v.wake_with(|| move || tx.send(()).unwrap_or_default());
    let story = |v: &WordView, footer: bool| {
        let s = &v.document().unwrap().sections[0];
        let Some(document::Block::Paragraph(p)) = (if footer { &s.footers } else { &s.headers })[0].as_ref().unwrap().first() else { unreachable!() };
        p.id
    };
    let body = place(&w, 1);
    let (mut alone, mut later) = (0, 0);
    // L: a long text, that takes more lines; B: something in the body; w: what was left arrives.
    for footer in [false, true] {
        for (i, c) in "xxwxzyzwBxbBxLxxwbzzxBxLzx".chars().enumerate() {
            for v in [&mut v, &mut w] {
                let p = if c == 'B' { body.p } else { story(v, footer) };
                let at = TextPos { p, i: 1 };
                v.set_sel((at, at));
                match c {
                    'b' => v.edit(&mut f, |e, s| e.delete_forward(s.1, -1, false)).unwrap(),
                    'z' | 'y' => _ = v.undo(&mut f, c == 'y'),
                    'L' => v.write(&mut f, &"many words ".repeat(90)).unwrap(),
                    'B' => v.edit(&mut f, |e, s| e.split(s)).unwrap(),
                    'w' => {}
                    _ => v.write(&mut f, "x").unwrap(),
                }
            }
            let place = format!("footer {footer}, step {i} ({c})");
            let b = &v.editing.as_ref().unwrap().background;
            alone += (b.heads.is_some() && b.job.is_none()) as usize;
            later += b.job.is_some() as usize;
            assert_eq!(v.selection().ok(), w.selection().ok(), "{place}");
            assert_eq!(v.word_count(), w.word_count(), "{place}");
            // What is seen is right, but for how many pages there are.
            if !footer && v.editing.as_ref().unwrap().background.job.is_none() {
                let here = v.page_at(v.y);
                assert!(shown(&v.pages[here..here + 1]) == shown(&w.pages[here..here + 1]), "{place}");
            }
            if c == 'w' {
                while v.in_background() {
                    rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap();
                    v.receive_background(&mut f);
                }
            }
            if i % 5 == 4 {
                v.finish_layout();
            }
            if !v.in_background() {
                assert!(shown(&v.pages) == shown(&w.pages), "{place}");
            }
        }
        v.finish_with(Some(&mut f));
        assert!(shown(&v.pages) == shown(&w.pages) && !v.in_background());
        let e = &w.editing.as_ref().unwrap().ed;
        assert!(shown(&layout::layout_editable(&e.doc, &mut f).0) == shown(&w.pages));
    }
    assert!(alone > 12 && later > 4, "{alone} {later}");
    assert!(v.bytes().unwrap() == w.bytes().unwrap());
}

/// A paragraph of the text on that page, and not of its header.
fn body(v: &WordView, page: usize) -> TextPos {
    let e = &v.editing.as_ref().unwrap().ed;
    let t = v.pages[page].texts.iter().find(|t| t.source.p != 0 && !e.in_story(t.source.p) && t.shape.text.len() > 3).unwrap();
    TextPos { p: t.source.p, i: t.source.begin + 2 }
}

/// The headers that come later may have more pieces than those they replace, before the text of their
/// pages: what is selected there is still what it was.
#[test]
fn headers_that_arrive_leave_the_selection() {
    use document::edit::HeaderText;
    let mut e = Editor::new(long()).unwrap();
    let s = (e.start(), e.start());
    e.set_header_text(s, false, &HeaderText { zones: ["Report".into(), String::new(), "\u{E000}".into()], more: false }).unwrap();
    let b = e.bytes().unwrap();
    let mut f = Fonts::default();
    let mut v = view(&b, &mut f);
    v.wake_with(|| || ());
    let Some(document::Block::Paragraph(p)) = v.document().unwrap().sections[0].headers[0].as_ref().unwrap().first() else { unreachable!() };
    let at = TextPos { p: p.id, i: 3 };
    let far = v.pages.len() - 3;
    let (a, z) = (body(&v, far), body(&v, far + 1));
    for at_end in [false, true] {
        let pieces = v.pages[far].texts.len();
        // Half of a word, with another look.
        v.set_sel((TextPos { i: at_end as _, ..at }, at));
        v.format_values(&mut f, &[document::edit::CharFormat::Bold(!at_end)]).unwrap();
        assert!(v.editing.as_ref().unwrap().background.heads.is_some());
        v.set_sel((a, z));
        if at_end {
            v.finish_with(Some(&mut f));
        } else {
            while v.in_background() {
                v.receive_background(&mut f);
            }
        }
        assert_ne!(v.pages[far].texts.len(), pieces);
        assert_eq!(v.selection().ok(), Some((a, z)), "{at_end}");
    }
}

/// Pages go away while the headers of the rest are on their way: none is left with the one from before.
#[test]
fn headers_that_arrive_to_fewer_pages() {
    use document::edit::HeaderText;
    let mut t = String::new();
    for i in 0..90 {
        t += &format!("# Part {i}\n\nParagraph {i}\n\n");
    }
    let mut e = Editor::new(document::plain::to_docx(t.as_bytes(), document::plain::Format::Markdown).unwrap().0).unwrap();
    let s = (e.start(), e.start());
    e.set_header_text(s, false, &HeaderText { zones: ["Report".into(), String::new(), String::new()], more: false }).unwrap();
    // Every part begins on its own page.
    let mut heads = vec![];
    e.doc.sections[0].blocks.iter().for_each(|b| if let document::Block::Paragraph(p) = b { if p.text().starts_with("Part ") { heads.push(p.id) } });
    for p in heads {
        let at = TextPos { p, i: 0 };
        e.write((at, at), "\u{c}", &[]).unwrap();
    }
    // From the sixth on they are of another section, whose pages are numbered from 1 again: what goes
    // before does not lay them out again.
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    let k = x.rfind("<w:sectPr").unwrap();
    let (text, sect) = (&x[..k], &x[k..k + x[k..].find("</w:sectPr>").unwrap() + 11]);
    let cut = text[..text.find("Part 5<").unwrap()].rfind("<w:p>").unwrap();
    let margin = sect.find("<w:pgMar").unwrap();
    let margin = margin + sect[margin..].find("/>").unwrap() + 2;
    let x = format!("{}<w:p><w:pPr>{sect}</w:pPr></w:p>{}{}<w:pgNumType w:start=\"1\"/>{}</w:body></w:document>", &text[..cut], &text[cut..], &sect[..margin], &sect[margin..]);
    q.set("word/document.xml", x.into_bytes());
    let b = q.write().unwrap();
    let mut f = Fonts::default();
    let (mut v, mut w) = (view(&b, &mut f), view(&b, &mut f));
    v.wake_with(|| || ());
    assert!(v.pages.len() >= 90, "{}", v.pages.len());
    let Some(document::Block::Paragraph(p)) = v.document().unwrap().sections[0].headers[0].as_ref().unwrap().first() else { unreachable!() };
    let (head, body) = (TextPos { p: p.id, i: 3 }, body(&v, 2));
    let start = TextPos { i: 0, ..body };
    for v in [&mut v, &mut w] {
        v.set_sel((head, head));
        v.write(&mut f, "x").unwrap();
    }
    v.receive_background(&mut f);
    assert!(v.editing.as_ref().unwrap().background.heads.is_some_and(|n| n > 0 && n < v.pages.len()));
    let n = v.pages.len();
    for v in [&mut v, &mut w] {
        // The breaks before it, one after another.
        for _ in 0..2 {
            v.set_sel((start, start));
            v.edit(&mut f, |e, s| e.delete_forward(s.1, 1, false)).unwrap();
        }
    }
    assert!(w.pages.len() < n, "{} {n}", w.pages.len());
    v.finish_with(Some(&mut f));
    assert!(shown(&v.pages) == shown(&w.pages));
}

/// Notes put, written in, undone and put again with the rest on its way: the cursor goes to the note,
/// though it is far away, without waiting for the pages between, and everything ends as if it had waited.
#[test]
fn notes_do_not_wait_for_the_rest() {
    let mut f = Fonts::default();
    let mut e = Editor::new(long()).unwrap();
    let all: Vec<u32> = e.doc.sections[0].blocks.iter().filter_map(|b| if let document::Block::Paragraph(p) = b { Some(p.id) } else { None }).collect();
    for (i, p) in all.iter().step_by(45).enumerate() {
        let c = TextPos { p: *p, i: 0 };
        let s = e.insert_note((c, c), i % 4 != 0).unwrap();
        e.write(s, &"what the note says ".repeat(30), &[]).unwrap();
    }
    let b = e.bytes().unwrap();
    let (mut v, mut w) = (view(&b, &mut f), view(&b, &mut f));
    let (tx, rx) = mpsc::channel();
    v.wake_with(|| move || tx.send(()).unwrap_or_default());
    let mut waited = 0;
    for (k, end) in [true, true, false, true].into_iter().enumerate() {
        let s = place(&w, [30, 12, 20, 40][k]);
        for v in [&mut v, &mut w] {
            v.finish_layout();
            v.set_sel((s, s));
            v.edit(&mut f, |e, s| e.insert_note(s, end)).unwrap();
        }
        waited += v.in_background() as usize;
        for c in "xxzyxe".chars() {
            assert_eq!(v.selection().ok(), w.selection().ok(), "{k} {c}");
            for v in [&mut v, &mut w] {
                match c {
                    'z' | 'y' => _ = v.undo(&mut f, c == 'y'),
                    'e' => v.edit(&mut f, |e, s| e.split(s)).unwrap(),
                    _ => v.write(&mut f, "x").unwrap(),
                }
            }
            if !v.in_background() {
                assert!(shown(&v.pages) == shown(&w.pages), "{k} {c}");
            }
        }
        if k % 2 == 0 && v.in_background() {
            receive(&mut v, &rx, &mut f);
        }
        v.finish_layout();
        while rx.try_recv().is_ok() {}
        assert!(shown(&v.pages) == shown(&w.pages), "{k}");
        assert!(v.cursor() == w.cursor(), "{k}");
    }
    assert!(waited > 2, "{waited}");
    assert!(v.bytes().unwrap() == w.bytes().unwrap());
}

/// A change of the whole document that also changes the text where the cursor is, out of sight: the cursor
/// is in that text as it is now, and the arrows and what is typed go where they have to.
#[test]
fn the_cursor_out_of_sight_goes_on_in_its_text() {
    let b = long();
    let mut f = Fonts::default();
    for (accept, keys) in [(false, "<x"), (false, ">x"), (false, "S<"), (false, "bx"), (true, "<x"), (false, "x")] {
        let (mut v, mut w) = (view(&b, &mut f), view(&b, &mut f));
        v.wake_with(|| || ());
        let s = place(&w, w.pages.len() - 5);
        for v in [&mut v, &mut w] {
            v.set_sel((s, s));
            v.editing.as_mut().unwrap().ed.doc.track_changes = true;
            v.write(&mut f, "aüñç漢字").unwrap();
            v.editing.as_mut().unwrap().ed.doc.track_changes = false;
            v.finish_layout();
            v.move_cursor(Key::Left, false, false);
            v.scroll_to(true, 0.);
            v.edit_background(&mut f, |e, s| e.resolve_all_changes(s, accept)).unwrap();
            for c in keys.chars() {
                match c {
                    '<' | '>' | 'S' => _ = v.move_cursor(if c == '>' { Key::Right } else { Key::Left }, c == 'S', false),
                    'b' => v.edit(&mut f, |e, s| e.delete_forward(s.1, -1, false)).unwrap(),
                    _ => v.write(&mut f, "x").unwrap(),
                }
            }
        }
        v.finish_layout();
        assert_eq!(v.selection().ok(), w.selection().ok(), "{accept} {keys}");
        assert!(shown(&v.pages) == shown(&w.pages), "{accept} {keys}");
    }
}
