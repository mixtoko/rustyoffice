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
                v.receive_background();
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
    assert!(v.receive_background());
    assert_eq!((v.selection().ok(), v.more_texts()), (Some(last), vec![one]));
    assert!(shown(&v.pages) == shown(&w.pages));
    assert!(v.bytes().unwrap() == w.bytes().unwrap());
}
