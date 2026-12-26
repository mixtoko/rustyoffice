//! Whole cells, paragraphs, objects and the rest of the everyday tools, from the interface.
use super::super::tests::Bench;
use super::tools::Tool;
use super::tools_tests::{accept, bench, set, texts, vw};
use super::*;
use document::edit::{Depth, TablePart};

fn run(b: &mut Bench, t: Tool) {
    b.app.writer_layout_cmd(Am::Tool(t));
    b.paint();
}
fn write(b: &mut Bench, s: &str) {
    for c in s.chars() {
        let k = if c == '\n' { Key::Enter } else { Key::Char(c) };
        b.app.key(k, Mods::default(), (c != '\n').then(|| c.to_string()).as_deref());
    }
    b.paint();
}
/// A 3 × 3 table with a letter in each cell, and the cursor in the last one.
fn table() -> Bench {
    let mut b = bench("");
    b.app.make(Action::Table(3, 3));
    for (i, c) in "abcdefghi".chars().enumerate() {
        if i > 0 {
            b.app.key(Key::Tab, Mods::default(), None);
        }
        write(&mut b, &c.to_string());
    }
    b
}
fn letters(b: &mut Bench) -> String {
    texts(b).concat()
}

/// A paragraph that begins in Hebrew runs from right to left, and the next ones like it; one that
/// has something written stays as it was.
#[test]
fn hebrew_runs_from_right_to_left() {
    let mut b = bench("");
    write(&mut b, "a \u{5e9}\n\u{5e9}\u{5dc}.\nword");
    let mut rtl = vec![];
    for s in &vw(&mut b).document().unwrap().sections {
        document::paragraphs(&s.blocks, &mut |p| rtl.push(p.prop.rtl));
    }
    assert_eq!(rtl, [false, true, true]);
}

#[test]
fn whole_cells() {
    let mut b = table();
    run(&mut b, Tool::Select(TablePart::Column));
    assert_eq!(vw(&mut b).copy(), "c\nf\ni");
    assert_eq!(vw(&mut b).word_count().as_deref(), Some("3 palabras y 3 caracteres elegidos, de 9 palabras"));
    // Only what was chosen gets the format, and only that is erased.
    b.app.make(Action::Bold);
    let bold = |b: &mut Bench| {
        let mut s = String::new();
        document::paragraphs(&vw(b).document().unwrap().sections[0].blocks, &mut |p| p.chunks.iter().filter(|c| c.prop.bold).for_each(|_| s += &p.text()));
        s
    };
    assert_eq!(bold(&mut b), "cfi");
    b.app.key(Key::Delete, Mods::default(), None);
    assert_eq!(letters(&mut b), "abdegh");
    b.app.make(Action::Undo);
    run(&mut b, Tool::Select(TablePart::Row));
    assert_eq!(vw(&mut b).copy(), "g\th\ti");
    run(&mut b, Tool::Select(TablePart::Table));
    assert_eq!(vw(&mut b).copy(), "a\tb\tc\nd\te\tf\ng\th\ti");
}

#[test]
fn a_drag_over_a_column_marks_it_alone() {
    let mut b = table();
    let at = |b: &mut Bench, c: &str| {
        let v = vw(b);
        let t = v.pages[0].texts.iter().find(|t| &*t.shape.text == c).unwrap();
        let r = v.to_screen(0, [t.x, t.y, t.w, t.h]);
        (r[0] + 1., r[1] + r[3] / 2.)
    };
    let (from, to, out) = (at(&mut b, "b"), at(&mut b, "h"), at(&mut b, "d"));
    b.app.press(from.0, from.1, Mods::default(), 1);
    b.app.move_to(to.0, to.1);
    b.app.release(to.0, to.1);
    let v = vw(&mut b);
    assert_eq!(v.copy(), "b\ne\nh");
    assert!(v.in_selection(from.0, from.1) && !v.in_selection(out.0, out.1));
}

#[test]
fn rows_and_columns_at_once() {
    let mut b = table();
    run(&mut b, Tool::InsertMany);
    set(&mut b, 1, "x");
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().unwrap().error.is_some());
    set(&mut b, 1, "4");
    accept(&mut b);
    assert_eq!(texts(&mut b).len(), 7 * 3 + 1);
    let widths = |b: &mut Bench| {
        let p = vw(b).cursor_pos().unwrap().p;
        vw(b).table_measures(p).unwrap().0
    };
    let before = widths(&mut b);
    run(&mut b, Tool::FitColumns);
    let after = widths(&mut b);
    assert!(after.iter().zip(&before).all(|(a, b)| a < b), "{after:?} {before:?}");
    // Its text still fits in one line.
    let v = vw(&mut b);
    assert_eq!(v.pages[0].texts.iter().filter(|t| "abcdefghi".contains(&*t.shape.text) && !t.shape.text.is_empty()).count(), 9);
}

#[test]
fn paragraphs_moved_and_sorted() {
    let mut b = bench("");
    write(&mut b, "zeta\nalfa\nbeta");
    let up = Mods { ctrl: true, alt: true, ..Default::default() };
    b.app.key(Key::Up, up, None);
    assert_eq!(texts(&mut b), ["zeta", "beta", "alfa"].map(|s| s.to_string()));
    b.app.key(Key::Down, up, None);
    b.app.make(Action::All);
    run(&mut b, Tool::SortText);
    b.paint();
    b.app.make(Action::Dialog(crate::ui::dialog::Act::Accept));
    assert!(b.app.dialog.is_none());
    assert_eq!(texts(&mut b), ["alfa", "beta", "zeta"].map(|s| s.to_string()));
    b.app.make(Action::Undo);
    assert_eq!(texts(&mut b)[0], "zeta");
    b.app.make(Action::All);
    run(&mut b, Tool::Spacing(true));
    let p = vw(&mut b).document().unwrap().sections[0].blocks.len();
    assert_eq!(p, 3);
}

fn correcting() -> Bench {
    let mut b = bench("");
    b.app.spell.autocorrect = true;
    b
}
#[test]
fn lists_and_lines_while_typing() {
    let mut b = correcting();
    write(&mut b, "- pan");
    assert_eq!(texts(&mut b), ["pan"]);
    assert!(vw(&mut b).in_list());
    // One step takes the list away and leaves what was typed.
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    assert_eq!(texts(&mut b), ["- "]);
    let mut b = correcting();
    write(&mut b, "1. uno\n");
    assert!(vw(&mut b).in_list());
    let mut b = correcting();
    write(&mut b, "---\nhola");
    assert_eq!(texts(&mut b), ["", "hola"]);
    let mut b = correcting();
    b.app.spell.auto.rules.lists = false;
    write(&mut b, "- pan");
    assert!(!vw(&mut b).in_list());
}

#[test]
fn language_of_a_text() {
    let mut b = bench("good morning");
    let lang = |b: &mut Bench| vw(b).document().map(|d| match &d.sections[0].blocks[0] {
        document::Block::Paragraph(p) => p.chunks[0].prop.lang,
        _ => 0,
    }).unwrap();
    run(&mut b, Tool::Language(1));
    assert_eq!(lang(&mut b), document::lang::NO_PROOFING);
    run(&mut b, Tool::LanguageMenu);
    let order = match &b.app.menu.as_ref().unwrap().what {
        bar::List::Options(v) => v.iter().find(|o| o.text.contains("Reino Unido")).unwrap().order,
        _ => None,
    };
    b.app.make(order.unwrap());
    assert_eq!(document::lang::name(lang(&mut b)).as_deref(), Some("en-GB"));
    // An empty paragraph after it says the one it will be written in.
    b.app.menu = None;
    b.app.key(Key::End, Mods::default(), None);
    write(&mut b, "\n");
    let v = vw(&mut b);
    let (at, e) = (v.cursor_pos().unwrap(), v.editor().unwrap());
    assert!(e.paragraph(at.p).unwrap().chunks.is_empty());
    assert_eq!(e.language_at(at).as_deref(), Some("en-GB"));
}

#[test]
fn page_and_words() {
    let mut b = bench("uno dos");
    b.app.make(Action::PageBreak);
    write(&mut b, "tres");
    run(&mut b, Tool::GoToPage);
    set(&mut b, 0, "9");
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().unwrap().error.is_some());
    set(&mut b, 0, "1");
    accept(&mut b);
    assert_eq!(vw(&mut b).page_here(), 0);
    let s = vw(&mut b).statistics().unwrap();
    assert_eq!((s.all[0], s.all[2], s.pages, s.chosen), (3, 10, 2, None));
    run(&mut b, Tool::WordCount);
    assert!(b.app.dialog.is_some());
}

#[test]
fn pictures_and_objects() {
    let d = testdir::TempDir::new("everyday");
    let file = |n: &str, w: u32, h: u32| {
        let p = d.join(n);
        let mut im = image::RgbImage::from_pixel(w, h, image::Rgb([0, 0, 255]));
        im.put_pixel(0, 0, image::Rgb([255, 0, 0]));
        im.save(&p).unwrap();
        p
    };
    let (one, two) = (file("one.png", 40, 20), file("two.png", 20, 40));
    let mut b = bench("");
    let tab = b.app.tabs[0].id;
    b.app.set_image(tab, one);
    b.paint();
    // It is chosen when it has been put.
    assert!(b.app.object_selected() && b.app.picture_chosen());
    let pick = |b: &mut Bench| {
        let r = vw(b).pages[0].objects[0].bbox;
        let r = vw(b).to_screen(0, r);
        assert!(b.app.object_menu(r[0] + r[2] / 2., r[1] + r[3] / 2.));
        r
    };
    let r = pick(&mut b);
    // The file chosen takes the place of the picture; the next one goes in as another.
    assert_eq!(b.app.writer_layout_cmd(Am::Tool(Tool::ReplacePicture)), Some(WindowCommand::Image(tab)));
    b.app.set_image(tab, two);
    b.paint();
    assert_eq!(vw(&mut b).pages[0].objects.len(), 1);
    let n = pick(&mut b);
    assert!((n[2] - r[2]).abs() < 1. && n[3] > r[3] * 3., "{r:?} {n:?}");
    run(&mut b, Tool::Flip(false));
    pick(&mut b);
    let Some(WindowCommand::SaveAs { purpose, name, .. }) = b.app.writer_layout_cmd(Am::Tool(Tool::SavePicture)) else { panic!("no name is asked for") };
    assert!(name.ends_with(".png"));
    let out = d.join("out.png");
    b.app.handle_event(purpose.answer(tab, Some(out.clone())));
    let im = image::open(&out).unwrap().into_rgb8();
    assert_eq!((im.dimensions(), im.get_pixel(19, 0).0, im.get_pixel(0, 0).0), ((20, 40), [255, 0, 0], [0, 0, 255]));
    // In the line there is no order.
    let has = |b: &Bench, a: Tool| matches!(&b.app.menu.as_ref().unwrap().what, bar::List::Options(v) if v.iter().any(|o| o.order == Some(Action::WriterLayout(Am::Tool(a)))));
    pick(&mut b);
    assert!(has(&b, Tool::Flip(true)) && !has(&b, Tool::OrderMenu));
    b.app.writer_layout_cmd(Am::Wrap(1));
    b.paint();
    pick(&mut b);
    assert!(has(&b, Tool::OrderMenu));
    run(&mut b, Tool::Order(Depth::Front));
}

/// Two clicks on a picture open its properties; one only chooses it.
#[test]
fn two_clicks_on_a_picture() {
    let d = testdir::TempDir::new("two_clicks");
    let one = d.join("one.png");
    image::RgbImage::from_pixel(40, 20, image::Rgb([0, 0, 255])).save(&one).unwrap();
    let mut b = bench("");
    let tab = b.app.tabs[0].id;
    b.app.set_image(tab, one);
    b.paint();
    let r = vw(&mut b).object_places()[0];
    for n in 1..=2 {
        b.app.press(r[0] + r[2] / 2., r[1] + r[3] / 2., Mods::default(), n);
        b.app.release(r[0] + r[2] / 2., r[1] + r[3] / 2.);
        b.paint();
        assert_eq!((b.app.object_selected(), b.app.dialog.is_some()), (true, n == 2));
    }
}

#[test]
fn comments_and_changes() {
    let mut b = bench("uno dos tres");
    let s = vw(&mut b).editor().unwrap().start();
    b.app.edit_word(|e, _| e.set_comment((s, document::edit::TextPos { i: 3, ..s }), "nota"));
    b.paint();
    assert_eq!(vw(&mut b).balloons().len(), 1);
    run(&mut b, Tool::HideComments);
    assert!(vw(&mut b).balloons().is_empty());
    run(&mut b, Tool::HideComments);
    assert_eq!(vw(&mut b).balloons().len(), 1);
    let e = document::edit::TextPos { i: 8, ..s };
    b.app.edit_word(|x, _| x.set_comment((e, document::edit::TextPos { i: 12, ..s }), "otra"));
    for (forward, at) in [(true, 0), (true, 8), (true, 0), (false, 8), (false, 0)] {
        run(&mut b, Tool::NextComment(forward));
        assert_eq!(vw(&mut b).cursor_pos().unwrap().i, at);
    }
    run(&mut b, Tool::DeleteComments);
    assert!(vw(&mut b).document().unwrap().comments.is_empty());
    b.app.make(Action::Writer(crate::ui::writer::Extra::Track));
    for at in [7, 3] {
        b.app.edit_word(|e, _| e.write((document::edit::TextPos { i: at, ..s }, document::edit::TextPos { i: at, ..s }), "X", &[]));
    }
    vw(&mut b).go_to_pos((document::edit::TextPos { i: 4, ..s }, document::edit::TextPos { i: 4, ..s }));
    run(&mut b, Tool::DecideNext(true));
    let v = vw(&mut b);
    assert!(v.cursor_pos().unwrap().i >= 8, "{:?}", v.cursor_pos());
}

/// Away from the changes, deciding only shows the next one.
#[test]
fn a_change_is_seen_before_it_is_decided() {
    use crate::ui::writer::Extra;
    let mut b = bench("uno dos tres");
    let at = |b: &mut Bench, i| document::edit::TextPos { i, ..vw(b).editor().unwrap().start() };
    b.app.make(Action::Writer(Extra::Track));
    let (p, q) = (at(&mut b, 4), at(&mut b, 7));
    b.app.edit_word(|e, _| e.delete((p, q)));
    b.paint();
    vw(&mut b).go_to_pos((p, q));
    assert!(!vw(&mut b).word_count().unwrap().contains("elegidos"));
    for go in [Action::Writer(Extra::Decide(true)), Action::WriterLayout(Am::Tool(Tool::DecideNext(true)))] {
        let start = at(&mut b, 0);
        vw(&mut b).go_to_pos((start, start));
        b.app.make(go.clone());
        assert_eq!(texts(&mut b), ["uno dos tres"], "{go:?}");
        assert_eq!(vw(&mut b).current_selection().unwrap(), (p, q), "{go:?}");
    }
    b.app.make(Action::Writer(Extra::Decide(true)));
    assert_eq!(texts(&mut b), ["uno  tres"]);
}

#[test]
fn style_from_the_selection() {
    let mut b = bench("uno");
    b.app.make(Action::Keys(crate::ui::keys::Do::Heading(1)));
    b.app.make(Action::All);
    b.app.make(Action::SetSize(400));
    b.app.toggle_styles();
    b.paint();
    assert!(b.app.areas.iter().any(|z| z.1 == Action::WriterLayout(Am::Tool(Tool::UpdateStyle))));
    run(&mut b, Tool::UpdateStyle);
    let end = vw(&mut b).editor().unwrap().final_();
    vw(&mut b).go_to_pos((end, end));
    b.app.key(Key::Enter, Mods::default(), None);
    write(&mut b, "dos");
    b.app.make(Action::Keys(crate::ui::keys::Do::Heading(1)));
    let mut sizes = vec![];
    document::paragraphs(&vw(&mut b).document().unwrap().sections[0].blocks, &mut |p| sizes.extend(p.chunks.first().map(|c| c.prop.size)));
    assert_eq!(sizes, [40., 40.]);
}

/// In a long document, whose other pages are laid out later, the view went to one of them.
#[test]
fn typing_in_a_header_stays_on_its_page() {
    let mut b = bench("uno");
    for _ in 0..50 {
        b.app.key(Key::Enter, Mods { ctrl: true, ..Default::default() }, None);
        b.app.key(Key::Char('a'), Mods::default(), Some("a"));
    }
    b.paint();
    let words = |b: &mut Bench, page: usize| {
        for c in "La casa ".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
            assert_eq!(vw(b).cursor_page(), page + 1, "{c}");
        }
        b.app.key(Key::Backspace, Mods::default(), None);
        b.app.make(Action::Undo);
        b.paint();
        assert_eq!(vw(b).cursor_page(), page + 1);
    };
    // The header and the footer: made on the first page, and written on one in the middle.
    for page in [0, 20] {
        for y in [20., 825.] {
            vw(&mut b).cursor_to_page(page);
            let from = vw(&mut b).current_selection();
            let r = vw(&mut b).to_screen(page, [300., y, 0., 0.]);
            vw(&mut b).shift(0., r[1] as f64 - 300.);
            b.paint();
            let r = vw(&mut b).to_screen(page, [300., y, 0., 0.]);
            for times in [1, 2] {
                b.app.press(r[0], r[1], Mods::default(), times);
                b.app.release(r[0], r[1]);
            }
            b.paint();
            assert!(vw(&mut b).editing_story(), "{page} {y}");
            words(&mut b, page);
            b.app.key(Key::Esc, Mods::default(), None);
            b.paint();
            assert!(!vw(&mut b).editing_story());
            assert_eq!(vw(&mut b).cursor_page(), page + 1);
            assert_eq!(vw(&mut b).current_selection().map(|s| s.1.p), from.map(|s| s.1.p));
        }
    }
    // And a footnote.
    vw(&mut b).cursor_to_page(20);
    b.app.make(Action::Writer(crate::ui::writer::Extra::Note(false)));
    words(&mut b, 20);
}

/// Going to the beginning left the header of the first page out of view.
#[test]
fn the_beginning_shows_the_top_of_the_page() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    for _ in 0..90 {
        b.app.key(Key::Char('a'), Mods::default(), Some("a"));
        b.app.key(Key::Enter, Mods::default(), None);
    }
    b.paint();
    let top = |b: &mut Bench| vw(b).to_screen(0, [0., 0., 0., 0.])[1];
    vw(&mut b).go_to_page(1);
    b.paint();
    let far = top(&mut b);
    b.app.key(Key::Home, Mods { ctrl: true, ..Default::default() }, None);
    b.paint();
    let home = top(&mut b);
    vw(&mut b).scroll_to(true, 0.);
    b.paint();
    assert!(far < home && home == top(&mut b), "{far} {home}");
}

#[test]
fn leaving_the_header_goes_back_to_the_text() {
    let mut b = bench("cuerpo");
    let mut n = 0;
    // With Escape, with its button and with a click on the page.
    let mut round = |b: &mut Bench, out: &dyn Fn(&mut Bench)| {
        let r = vw(b).to_screen(0, [300., 20., 0., 0.]);
        b.app.writer_double_click(r[0], r[1]);
        b.paint();
        assert!(vw(b).editing_story());
        write(b, "h");
        out(b);
        b.paint();
        assert!(!vw(b).editing_story());
        n += 1;
        write(b, "x");
        let v = vw(b);
        let s = v.current_selection().unwrap();
        let e = v.editor().unwrap();
        assert!(e.in_body(s.1.p), "{n}");
    };
    round(&mut b, &|b| {
        b.app.key(Key::Esc, Mods::default(), None);
    });
    round(&mut b, &|b| {
        b.app.writer_op(super::super::writer::Extra::ExitHeaderFooter);
    });
    round(&mut b, &|b| {
        let r = vw(b).to_screen(0, [300., 250., 0., 0.]);
        b.app.press(r[0], r[1], Mods::default(), 1);
        b.app.release(r[0], r[1]);
    });
}
#[test]
fn escape_goes_from_a_note_to_its_mark() {
    let mut b = bench("cuerpo");
    b.app.key(Key::End, Mods { ctrl: true, ..Default::default() }, None);
    b.app.make(Action::Writer(super::super::writer::Extra::Note(false)));
    write(&mut b, "Fuente");
    b.app.key(Key::Esc, Mods::default(), None);
    write(&mut b, " sigue");
    let v = vw(&mut b);
    let e = v.editor().unwrap();
    let s = v.current_selection().unwrap().1;
    assert!(e.in_body(s.p) && e.paragraph(s.p).unwrap().text().ends_with(" sigue"));
}
#[test]
fn the_cursor_and_its_page_follow_a_page_break() {
    let mut b = bench("");
    write(&mut b, "Portada");
    b.app.key(Key::Enter, Mods { ctrl: true, ..Default::default() }, None);
    b.paint();
    assert_eq!((vw(&mut b).cursor_page(), vw(&mut b).shown_page()), (2, 1));
    // The style of the title does not reach the cover.
    b.app.make(Action::Style(1));
    write(&mut b, "Uno");
    let styles: Vec<_> = {
        let v = vw(&mut b);
        let mut r = vec![];
        document::paragraphs(&v.document().unwrap().sections[0].blocks, &mut |p| r.push((p.text(), p.prop.outline)));
        r
    };
    assert_eq!(styles, [("Portada".to_string(), None), ("Uno".to_string(), Some(0))]);
}
#[test]
fn a_pasted_heading_shows_its_style_by_name() {
    let mut b = bench("");
    b.app.paste_with("x", Some("<h2>Tema</h2><p>Texto</p>".into()));
    b.app.key(Key::Home, Mods { ctrl: true, ..Default::default() }, None);
    b.paint();
    assert_eq!(vw(&mut b).appearance().paragraph.as_deref(), Some("Título 2"));
}

/// After the break a paragraph ends with, the cursor is on the page where typing goes.
#[test]
fn the_cursor_after_a_final_page_break() {
    let mut b = bench("uno");
    b.app.edit_word(|e, s| {
        let end = document::edit::TextPos { p: s.1.p, i: 3 };
        e.write((end, end), "\u{c}", &[])
    });
    let v = vw(&mut b);
    assert_eq!(v.pages.len(), 2);
    let p = v.cursor_pos().unwrap().p;
    let at = document::edit::TextPos { p, i: 4 };
    v.go_to_pos((at, at));
    assert_eq!(v.cursor_point().unwrap().0, v.pages[1].margin[3]);
    b.key(Key::Home, false);
    b.key(Key::End, false);
    assert_eq!(vw(&mut b).cursor_pos().unwrap().i, 3);
}

/// Accepting the footer as it opens puts the number of the page.
#[test]
fn an_empty_footer_offers_the_page_number() {
    let mut b = bench("");
    b.app.make(Action::OpenHeaderFooter(true));
    b.paint();
    b.key(Key::Tab, false);
    let ctrl = Mods { ctrl: true, ..Default::default() };
    b.app.key(Key::Enter, ctrl, None);
    let shown = |b: &mut Bench| texts(b).join("|");
    let of = |b: &mut Bench, footer| {
        let v = vw(b);
        let p = v.editor().unwrap().start().p;
        v.editor().unwrap().header_text(p, footer).zones
    };
    assert_eq!(of(&mut b, true), ["", "\u{E000}", ""].map(String::from), "{}", shown(&mut b));
    // Two lines in the header, in different zones.
    b.app.make(Action::OpenHeaderFooter(false));
    b.paint();
    write(&mut b, "Uno\nDos");
    b.key(Key::Tab, false);
    b.key(Key::Tab, false);
    write(&mut b, "&[página]");
    b.app.key(Key::Enter, ctrl, None);
    assert_eq!(of(&mut b, false), ["Uno\nDos", "", "\u{E000}"].map(String::from));
    // Accepting it as it opens changes nothing.
    let v = vw(&mut b).version();
    b.app.make(Action::OpenHeaderFooter(false));
    b.paint();
    b.app.key(Key::Enter, ctrl, None);
    assert_eq!(vw(&mut b).version(), v);
}

#[test]
fn an_opened_document_has_its_cursor_at_the_start() {
    let d = std::env::temp_dir().join(format!("rustyoffice-cursor-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let r = d.join("c.docx");
    std::fs::write(&r, vw(&mut bench("Hola")).with_editor_mut(|e| e.bytes()).unwrap().unwrap()).unwrap();
    let mut b = Bench::new();
    b.app.open(r.clone());
    b.wait();
    // Nothing has been clicked: the menu of the page needs to know its section.
    b.app.make(Action::FileMenu);
    b.app.make(Action::PageMenu);
    assert!(matches!(&b.app.menu, Some(bar::Menu { what: bar::List::Options(v), .. }) if v.len() > 10));
    b.app.menu = None;
    assert_eq!(vw(&mut b).editor().unwrap().author, crate::settings::user_name());
    vw(&mut b).sign_as(" Eva ");
    vw(&mut b).sign_as("");
    assert_eq!(vw(&mut b).editor().unwrap().author, "Eva");
    // And what is typed goes to the start.
    write(&mut b, "a");
    assert_eq!(letters(&mut b), "aHola");
    let _ = std::fs::remove_dir_all(&d);
}

/// Undoing a page break shows what was seen before it, not the line of the cursor at an edge.
#[test]
fn undoing_a_page_break_shows_the_same() {
    let mut b = bench("");
    for _ in 0..60 {
        write(&mut b, "line");
        b.key(Key::Enter, false);
    }
    for _ in 0..14 {
        b.key(Key::Up, false);
    }
    // Far from the edge and near it: the line may still be seen after the break.
    for up in [0, 8, 8] {
        for _ in 0..up {
            b.key(Key::Up, false);
        }
        b.paint();
        let was = vw(&mut b).bar(true).0;
        b.app.make(Action::PageBreak);
        b.paint();
        assert!(up > 0 || vw(&mut b).bar(true).0 > was);
        b.app.make(Action::Undo);
        b.paint();
        assert_eq!(vw(&mut b).bar(true).0, was, "{up}");
    }
}

#[test]
fn page_down_leaves_a_page_with_little_text() {
    let mut b = bench("uno");
    let ctrl = Mods { ctrl: true, ..Default::default() };
    for t in ["dos", "tres"] {
        b.app.key(Key::Enter, ctrl, None);
        write(&mut b, t);
    }
    b.app.key(Key::Home, ctrl, None);
    let ids: Vec<u32> = vw(&mut b).pages.iter().map(|g| g.texts[0].source.p).collect();
    let mut pages = vec![];
    for k in [Key::PageDown, Key::PageDown, Key::PageDown, Key::PageUp, Key::PageUp, Key::PageUp] {
        b.key(k, false);
        let p = vw(&mut b).cursor_pos().unwrap().p;
        pages.push(ids.iter().position(|i| *i == p).unwrap());
    }
    assert_eq!(pages, [1, 2, 2, 1, 0, 0]);
}

#[test]
fn a_page_format_accepted_as_it_was_changes_nothing() {
    let mut b = bench("uno");
    let v = vw(&mut b).version();
    b.app.writer_layout_cmd(Am::PageFormat);
    accept(&mut b);
    assert_eq!(vw(&mut b).version(), v);
    b.app.writer_layout_cmd(Am::PageFormat);
    set(&mut b, 4, "3");
    accept(&mut b);
    let m = vw(&mut b).document().unwrap().sections[0].margin;
    assert!((m[0] - 85.05).abs() < 0.1 && m[1] == 85.05, "{m:?}");
}

#[test]
fn the_cursor_after_a_column_break_is_in_the_next_column() {
    let mut b = bench("uno");
    b.app.edit_word(|e, s| e.columns(s, 3));
    for column in 1..3 {
        b.app.edit_word(|e, s| e.column_break(s));
        let s = vw(&mut b).document().unwrap().sections[0].clone();
        let w = (s.width - s.margin[1] - s.margin[3] - 2. * s.column_gap) / 3.;
        let x = vw(&mut b).cursor_point().unwrap().0;
        assert!((x - s.margin[3] - column as f32 * (w + s.column_gap)).abs() < 1., "{x}");
        write(&mut b, "a");
        assert!((vw(&mut b).cursor_point().unwrap().0 - x).abs() < 12.);
    }
}

fn menu_orders(b: &Bench) -> Vec<Action> {
    match &b.app.menu.as_ref().expect("a menu").what {
        bar::List::Options(v) => v.iter().filter_map(|o| o.order.clone()).collect(),
        _ => vec![],
    }
}

#[test]
fn columns_and_the_index_of_what_is_selected() {
    let mut b = bench("");
    for (i, t) in ["title", "one", "two", "end"].into_iter().enumerate() {
        if i > 0 {
            b.app.key(Key::Enter, Mods::default(), None);
        }
        write(&mut b, t);
    }
    let shift = Mods { shift: true, ..Default::default() };
    // «one» and «two», from the end of the last.
    b.app.key(Key::Up, Mods::default(), None);
    b.app.key(Key::End, Mods::default(), None);
    b.app.key(Key::Up, shift, None);
    b.app.key(Key::Home, shift, None);
    let v = vw(&mut b).version();
    b.app.writer_layout_cmd(Am::Columns(2));
    b.paint();
    let columns = |b: &mut Bench| vw(b).document().unwrap().sections.iter().map(|s| s.columns).collect::<Vec<_>>();
    assert_eq!(columns(&mut b), [1, 2, 1]);
    // Side by side, below the title and above the end.
    let place = |b: &mut Bench, s: &str| vw(b).pages[0].texts.iter().find(|t| &*t.shape.text == s).map(|t| (t.x, t.y)).unwrap();
    let (title, one, two, end) = (place(&mut b, "title"), place(&mut b, "one"), place(&mut b, "two"), place(&mut b, "end"));
    assert!(one.0 == title.0 && two.0 > one.0 + 100. && (one.1 - two.1).abs() < 1. && title.1 < one.1 && one.1 < end.1, "{title:?} {one:?} {two:?} {end:?}");
    b.app.make(Action::Undo);
    assert_eq!((columns(&mut b), vw(&mut b).version()), (vec![1], v));
    // The index takes the place of the word selected.
    b.app.key(Key::Home, Mods::default(), None);
    b.app.key(Key::End, shift, None);
    b.app.writer_layout_cmd(Am::AlphabeticalIndex);
    accept(&mut b);
    let t = texts(&mut b);
    assert!(t.contains(&"Índice alfabético".to_string()) && t.iter().filter(|t| matches!(&***t, "title" | "one" | "two" | "end")).count() == 3, "{t:?}");
    b.app.make(Action::Undo);
    assert_eq!(texts(&mut b), ["title", "one", "two", "end"]);
}

#[test]
fn a_caption_from_the_menu_of_a_picture_or_a_table() {
    let d = testdir::TempDir::new("caption-menu");
    let p = d.join("one.png");
    image::RgbImage::from_pixel(40, 20, image::Rgb([0, 0, 255])).save(&p).unwrap();
    for in_table in [false, true] {
        let mut b = bench("");
        if in_table {
            b.app.make(Action::Table(2, 2));
        }
        let tab = b.app.tabs[0].id;
        b.app.set_image(tab, p.clone());
        b.paint();
        let r = vw(&mut b).pages[0].objects[0].bbox;
        let r = vw(&mut b).to_screen(0, r);
        assert!(b.app.object_menu(r[0] + r[2] / 2., r[1] + r[3] / 2.));
        assert!(menu_orders(&b).contains(&Action::WriterLayout(Am::Legend)));
        let before = texts(&mut b);
        b.app.writer_layout_cmd(Am::Legend);
        set(&mut b, 1, "blue");
        accept(&mut b);
        let t = texts(&mut b);
        // Right after the picture, in its cell too.
        assert!(t.len() == before.len() + 1 && t[1].ends_with(" 1: blue") && t[1].starts_with(crate::lang::tr("Ilustración")), "{t:?}");
        let e = vw(&mut b).editor().unwrap();
        let caption = e.neighbor(e.start().p, 1).unwrap();
        assert_eq!(e.in_table(caption), in_table);
        // And what is typed goes on in it, with the picture no longer chosen.
        assert!(b.app.refreshed_selection().is_none());
        b.app.key(Key::Char('s'), Mods::default(), Some("s"));
        assert!(texts(&mut b)[1].ends_with(" 1: blues"));
        b.app.make(Action::Undo);
        b.app.make(Action::Undo);
        assert_eq!(texts(&mut b), before);
    }
    // That of a table goes above it.
    let mut b = bench("");
    b.app.make(Action::Table(2, 2));
    b.paint();
    assert!(crate::ui::word::table_options().iter().any(|o| o.order == Some(Action::WriterLayout(Am::Legend))));
    b.app.writer_layout_cmd(Am::Legend);
    set(&mut b, 1, "data");
    accept(&mut b);
    let t = texts(&mut b);
    assert!(t[0].starts_with(crate::lang::tr("Tabla")) && t[0].ends_with(": data"), "{t:?}");
}

#[test]
fn any_colour_behind_a_cell() {
    let mut b = bench("");
    b.app.writer_layout_cmd(Am::ShadeMenu);
    assert!(b.app.picker.open.is_none(), "outside a table");
    b.app.make(Action::Table(2, 2));
    b.paint();
    b.app.writer_layout_cmd(Am::ShadeMenu);
    b.paint();
    for c in "#12AB34".chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.app.key(Key::Enter, Mods::default(), None);
    let fill = |b: &mut Bench| {
        let v = vw(b);
        let p = v.cursor_pos().unwrap().p;
        v.editor().unwrap().cell_text(p).unwrap().fill
    };
    assert_eq!(fill(&mut b), Some(0x12AB34));
    // Again: it starts from the one it has.
    b.app.writer_layout_cmd(Am::ShadeMenu);
    assert!(b.app.picker.open.as_ref().unwrap().field.text.to_uppercase().contains("12AB34"));
    b.app.make(Action::WriterLayout(Am::Shade(None)));
    assert_eq!(fill(&mut b), None);
}

#[test]
fn what_the_menu_does_with_a_link() {
    use crate::ui::writer::Extra;
    let mut b = bench("go");
    b.app.edit_word(|e, s| e.set_link(s, "https://example.org/a?b=1", "there"));
    b.paint();
    let orders: Vec<Action> = b.app.writer_context().into_iter().filter_map(|o| o.order).collect();
    for x in [Extra::Link, Extra::OpenLink, Extra::CopyLink, Extra::RemoveLink] {
        assert!(orders.contains(&Action::Writer(x)), "{x:?}");
    }
    assert_eq!(b.app.make(Action::Writer(Extra::CopyLink)), Some(WindowCommand::Copy("https://example.org/a?b=1".into())));
    assert_eq!(b.app.make(Action::Writer(Extra::OpenLink)), Some(WindowCommand::OpenExternal("https://example.org/a?b=1".into())));
    b.app.edit_word(|e, s| e.set_link(s, "ana@example.org", ""));
    assert_eq!(b.app.make(Action::Writer(Extra::CopyLink)), Some(WindowCommand::Copy("ana@example.org".into())));
    b.app.make(Action::Writer(Extra::RemoveLink));
    assert!(!b.app.writer_context().iter().any(|o| o.order == Some(Action::Writer(Extra::CopyLink))));
}

/// The first arrow chose the option there already was.
#[test]
fn the_arrows_of_a_list_start_at_the_one_there_is() {
    let mut b = bench("");
    let option = |s: &str| bar::op(s, "", Action::Undo);
    let mut first = |v: Vec<bar::Choice>, k: Key| {
        b.app.open_menu(10., 10., v);
        b.app.menu_key(k);
        let w = b.app.menu.as_ref().unwrap().which;
        b.app.menu = None;
        w
    };
    let no = bar::NO_MARK;
    let list = || vec![option(&format!("{no}a")), option("✓ b"), option(&format!("{no}c"))];
    assert_eq!((first(list(), Key::Down), first(list(), Key::Up)), (Some(2), Some(0)));
    // A menu of commands, or with several things on, is not a list to choose one from.
    assert_eq!(first(vec![option("a"), option("✓ b"), option("c")], Key::Down), Some(0));
    assert_eq!(first(vec![option(&format!("{no}a")), option("✓ b"), option("✓ c")], Key::Down), Some(0));
}

#[test]
fn paragraphs_sorted_by_their_parts() {
    use crate::ui::dialog::Act;
    let mut b = bench("");
    write(&mut b, "b;2\na;2\nc;1");
    b.app.make(Action::All);
    run(&mut b, Tool::SortText);
    b.paint();
    // What is between the parts is guessed. The second part, and then all of it.
    b.app.make(Action::Dialog(Act::Choose(100, 2)));
    b.app.make(Action::Dialog(Act::Choose(102, 1)));
    b.app.make(Action::Dialog(Act::Choose(103, 1)));
    b.paint();
    b.app.make(Action::Dialog(Act::Accept));
    assert_eq!(texts(&mut b), ["c;1", "b;2", "a;2"].map(|s| s.to_string()));
}

/// The numbers of the pages, by themselves: a paper that counts from the page it is at.
#[test]
fn page_numbers_start_where_they_are_told() {
    let mut b = bench("uno");
    b.app.writer_layout_cmd(Am::PageNumbers);
    set(&mut b, 1, "5");
    accept(&mut b);
    assert_eq!(vw(&mut b).document().unwrap().sections[0].page_num_start, Some(5));
    // Empty, it goes on from the one before.
    b.app.writer_layout_cmd(Am::PageNumbers);
    set(&mut b, 1, "");
    accept(&mut b);
    assert_eq!(vw(&mut b).document().unwrap().sections[0].page_num_start, None);
}

/// A picture put in a cell stays chosen, and Tab goes to the next cell, not to another object.
#[test]
fn tab_from_a_picture_goes_to_the_next_cell() {
    let d = testdir::TempDir::new("cell-picture");
    let p = d.join("one.png");
    image::RgbImage::from_pixel(40, 20, image::Rgb([0, 0, 255])).save(&p).unwrap();
    let mut b = bench("");
    b.app.make(Action::Table(1, 2));
    let tab = b.app.tabs[0].id;
    b.app.set_image(tab, p.clone());
    b.paint();
    assert!(b.app.object_selected());
    b.app.key(Key::Tab, Mods::default(), None);
    write(&mut b, "x");
    assert!(!b.app.object_selected());
    let t = texts(&mut b);
    assert!(t.iter().any(|t| t == "x"), "{t:?}");
}
