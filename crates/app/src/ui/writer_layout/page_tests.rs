//! The page dialog, page borders, watermark and odd and even headers, from the interface.
use super::super::tests::Bench;
use super::dialog::Value;
use super::*;

fn bench() -> Bench {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    for c in "Hola".chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.paint();
    b
}
fn vw(b: &mut Bench) -> &mut WordView {
    match b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) {
        Some(View::Word(v)) => v,
        _ => panic!("no es un documento"),
    }
}
fn set(b: &mut Bench, i: usize, v: &str) {
    if let Some((_, Value::Text(c) | Value::Length(c, ..))) = b.app.writer_layout.dialog.as_mut().unwrap().fields.get_mut(i) {
        *c = TextField::new(v);
    }
}
fn choose(b: &mut Bench, i: usize, k: usize) {
    if let Some((_, Value::Choose(x, _))) = b.app.writer_layout.dialog.as_mut().unwrap().fields.get_mut(i) {
        *x = k;
    }
}
fn accept(b: &mut Bench) {
    b.app.writer_layout_cmd(Am::Accept);
    b.paint();
    let e = b.app.writer_layout.dialog.as_ref().and_then(|d| d.error.clone());
    assert!(b.app.writer_layout.dialog.is_none(), "{e:?}");
}

#[test]
fn page_format_from_dialog() {
    let mut b = bench();
    assert!(b.app.layout_page_options().iter().any(|o| o.order == Some(Action::WriterLayout(Am::PageFormat))));
    b.app.writer_layout_cmd(Am::PageFormat);
    assert!(b.app.writer_layout.dialog.is_some());
    b.paint();
    // A5 lying down, roman numbers from 5, centred.
    choose(&mut b, 0, 2);
    choose(&mut b, 3, 1);
    set(&mut b, 4, "1,5");
    choose(&mut b, 10, 1);
    set(&mut b, 11, "5");
    choose(&mut b, 12, 1);
    accept(&mut b);
    let s = vw(&mut b).section().cloned().unwrap();
    assert!((s.width - 595.3).abs() < 1. && (s.height - 419.55).abs() < 1., "{} x {}", s.width, s.height);
    assert!((s.margin[0] - 42.52).abs() < 0.1);
    assert_eq!((s.page_num_format.as_str(), s.page_num_start, s.vertical), ("lowerRoman", Some(5), document::Vertical::Center));
    assert!(vw(&mut b).pages[0].width > vw(&mut b).pages[0].height);
    // Bad numbers keep the dialog open with the reason.
    b.app.writer_layout_cmd(Am::PageFormat);
    set(&mut b, 1, "abc");
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()));
    b.app.writer_layout_cmd(Am::Cancel);
}

#[test]
fn borders_watermark_and_even_pages() {
    let mut b = bench();
    b.app.writer_layout_cmd(Am::PageBorders);
    b.paint();
    accept(&mut b);
    assert!(vw(&mut b).section().unwrap().borders.iter().all(Option::is_some));
    b.app.writer_layout_cmd(Am::Watermark);
    b.paint();
    set(&mut b, 0, "COPIA");
    accept(&mut b);
    let m = vw(&mut b).editor().unwrap().current_watermark().unwrap();
    assert_eq!((m.text.as_str(), m.diagonal), ("COPIA", true));
    assert!(vw(&mut b).pages[0].commands.iter().any(|o| matches!(o, Command::Text { rotation, .. } if *rotation == 45.)));
    // Empty text takes it away.
    b.app.writer_layout_cmd(Am::Watermark);
    set(&mut b, 0, "");
    accept(&mut b);
    assert!(vw(&mut b).editor().unwrap().current_watermark().is_none());
    b.app.writer_layout_cmd(Am::EvenOdd);
    assert!(vw(&mut b).document().unwrap().even_and_odd_headers);
    // «Página X de Y» goes in with two live fields.
    b.app.writer_layout_cmd(Am::PageXOfY);
    let t = vw(&mut b).document().unwrap().sections[0].blocks.iter().find_map(|x| if let document::Block::Paragraph(p) = x { Some(p.chunks.iter().filter(|t| matches!(t.content, document::RunContent::PageNum | document::RunContent::PageCount)).count()) } else { None });
    assert_eq!(t, Some(2));
    // Undone, it takes nothing of what was typed before.
    b.app.word_cmd(Action::Undo);
    b.app.edit_word(|e, s| e.write(s, "antes ", &[]));
    let before = vw(&mut b).with_editor(|e| e.logical(e.start().p)).unwrap();
    b.app.writer_layout_cmd(Am::PageXOfY);
    b.app.word_cmd(Action::Undo);
    assert!(before.contains("antes "));
    assert_eq!(vw(&mut b).with_editor(|e| e.logical(e.start().p)).unwrap(), before);
}

#[test]
fn tab_stops_with_leader_from_dialog() {
    use crate::ui::dialog::{paragraph as pa, Act};
    let mut b = bench();
    b.app.writer_layout_cmd(Am::TabStops);
    b.paint();
    let act = |b: &mut Bench, a: Act| {
        b.app.make(Action::Dialog(a));
        b.paint();
    };
    let tabs = |b: &mut Bench| {
        let v = vw(b);
        let s = v.current_selection().unwrap();
        v.editor().unwrap().paragraph(s.1.p).unwrap().prop.tabs.clone()
    };
    let type_in = |b: &mut Bench, s: &str| b.app.dialog.as_mut().unwrap().set(pa::STOP, s);
    type_in(&mut b, "3");
    act(&mut b, Act::Button(pa::ADD));
    // The second one is not put with the button: accepting is enough.
    type_in(&mut b, "12,5");
    act(&mut b, Act::Choose(pa::KIND, 2));
    act(&mut b, Act::Choose(pa::LEADER, 1));
    act(&mut b, Act::Accept);
    assert!(b.app.dialog.is_none());
    let t = tabs(&mut b);
    assert_eq!(t.len(), 2);
    assert!((t[1].pos - 12.5 * 28.3465).abs() < 0.5 && t[1].kind == document::Align::Right && t[1].leader == Some('.'), "{t:?}");
    // One undo takes both away, and one redo brings them back.
    b.key(Key::Char('z'), true);
    assert!(tabs(&mut b).is_empty());
    b.key(Key::Char('y'), true);
    // A wrong position keeps the dialog open.
    b.app.writer_layout_cmd(Am::TabStops);
    b.paint();
    type_in(&mut b, "abc");
    act(&mut b, Act::Accept);
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
    act(&mut b, Act::Button(pa::CLEAR));
    act(&mut b, Act::Accept);
    assert!(b.app.dialog.is_none() && tabs(&mut b).is_empty());
}

#[test]
fn restart_numbering_from_menu() {
    let mut b = bench();
    assert!(!b.app.writer_context().iter().any(|o| o.order == Some(Action::WriterLayout(Am::RestartList))));
    b.app.edit_word(|e, s| e.paragraphs_with(s, &document::edit::ParaFormat::List(Some(true))));
    b.app.key(Key::Enter, Mods::default(), None);
    for c in "dos".chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.paint();
    let mark = |b: &mut Bench| {
        let v = vw(b);
        let s = v.current_selection().unwrap();
        v.editor().unwrap().paragraph(s.1.p).unwrap().mark.as_ref().map(|m| m.text.clone()).unwrap_or_default()
    };
    assert_eq!(mark(&mut b), "2.");
    assert!(b.app.writer_context().iter().any(|o| o.order == Some(Action::WriterLayout(Am::RestartList))));
    b.app.writer_layout_cmd(Am::RestartList);
    assert_eq!(mark(&mut b), "1.");
    b.app.writer_layout_cmd(Am::StartList);
    set(&mut b, 0, "x");
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()));
    set(&mut b, 0, "4");
    accept(&mut b);
    assert_eq!(mark(&mut b), "4.");
    b.app.writer_layout_cmd(Am::ContinueList);
    assert_eq!(mark(&mut b), "2.");
}

#[test]
fn caption_and_table_of_figures_from_menu() {
    let mut b = bench();
    b.app.writer_layout_cmd(Am::Legend);
    choose(&mut b, 0, 1);
    set(&mut b, 1, "Ventas");
    accept(&mut b);
    // The only label there is comes chosen.
    b.app.writer_layout_cmd(Am::FiguresIndex);
    accept(&mut b);
    let mut t = vec![];
    if let Some(e) = vw(&mut b).editor() {
        let mut q = Some(e.start().p);
        while let Some(x) = q {
            t.push(e.paragraph(x).unwrap().text());
            q = e.neighbor(x, 1);
        }
    }
    assert!(t.iter().any(|x| x == "Tabla 1: Ventas"), "{t:?}");
    assert!(t.iter().any(|x| x == "Tabla 1: Ventas\t1"), "{t:?}");
    assert!(t.iter().any(|x| x == "Índice de tablas"), "{t:?}");
}

/// A label of one's own stays in the list, and the next caption is written as the last one.
#[test]
fn captions_of_ones_own() {
    let mut b = bench();
    b.app.writer_layout_cmd(Am::Legend);
    set(&mut b, 1, "Costa");
    set(&mut b, 3, "Mapa 2");
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().unwrap().error.is_some(), "the number is not of the label");
    set(&mut b, 3, "Mapa");
    set(&mut b, 5, " - ");
    choose(&mut b, 4, 4);
    choose(&mut b, 6, 1);
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().unwrap().error.is_some(), "no numbered headings");
    choose(&mut b, 6, 0);
    accept(&mut b);
    b.app.writer_layout_cmd(Am::Legend);
    choose(&mut b, 0, 4);
    set(&mut b, 1, "Sierra");
    b.paint();
    accept(&mut b);
    let mut t = vec![];
    document::paragraphs(&vw(&mut b).editor().unwrap().doc.sections[0].blocks, &mut |p| t.push(p.text()));
    t.retain(|x| x.starts_with("Mapa"));
    assert_eq!(t, ["Mapa I - Costa", "Mapa II - Sierra"]);
}

/// Every measure is shown in the unit in use and can be typed in any; the rest does not move.
#[test]
fn measures_in_any_unit() {
    use crate::settings::Units;
    let mut b = bench();
    let before = vw(&mut b).section().cloned().unwrap();
    for u in Units::ALL {
        let _unit = measures::pretend(u);
        b.app.writer_layout_cmd(Am::PageFormat);
        b.paint();
        accept(&mut b);
        let s = vw(&mut b).section().cloned().unwrap();
        assert_eq!((s.width, s.height, s.margin, s.header_dist), (before.width, before.height, before.margin, before.header_dist));
    }
    let _unit = measures::pretend(Units::Mm);
    b.app.writer_layout_cmd(Am::PageFormat);
    let d = b.app.writer_layout.dialog.as_ref().unwrap();
    assert!((d.text(1).replace(',', ".").parse::<f32>().unwrap() - 210.).abs() < 0.1, "{}", d.text(1));
    set(&mut b, 4, "15");
    set(&mut b, 5, "0,5\"");
    set(&mut b, 6, "2 cm");
    set(&mut b, 7, "36pt");
    accept(&mut b);
    let s = vw(&mut b).section().cloned().unwrap();
    // Top, right, bottom, left.
    for (a, z) in s.margin.into_iter().zip([1.5 * CM, 36., 36., 2. * CM]) {
        assert!((a - z).abs() < 0.1, "{:?}", s.margin);
    }
    assert_eq!((s.width, s.header_dist), (before.width, before.header_dist));
}

/// The form is painted and used like the other dialogs: drop-downs, Tab in the order that is seen,
/// and the sides of the page follow the paper that is chosen, and the other way round.
#[test]
fn the_page_dialog_by_hand() {
    use super::super::dialog::Act;
    let mut b = bench();
    b.app.writer_layout_cmd(Am::PageFormat);
    b.paint();
    let state = |b: &Bench| {
        let d = b.app.writer_layout.dialog.as_ref().unwrap();
        (d.selected(0), d.selected(3), d.text(1), d.text(2), d.focus)
    };
    assert_eq!(state(&b), (0, 0, "21".into(), "29,7".into(), 0));
    // A5 from its list, which opens with the space bar; then lying down.
    b.key(Key::Char(' '), false);
    assert!(b.app.menu.is_some());
    b.paint();
    b.action(Action::Dialog(Act::Choose(0, 2)));
    assert_eq!(state(&b), (2, 0, "14,8".into(), "21".into(), 0));
    b.key(Key::Tab, false);
    b.key(Key::Right, false);
    assert_eq!(state(&b), (2, 1, "21".into(), "14,8".into(), 3));
    // A width that is of no paper, typed after a click in its field.
    let c = b.app.areas.iter().find(|z| z.1 == Action::TextField(FieldId::Dialog(1))).unwrap().0;
    b.click(c[0] + 20., c[1] + 10.);
    b.app.key(Key::Char('a'), Mods { ctrl: true, ..Default::default() }, None);
    for s in "10".chars() {
        b.app.key(Key::Char(s), Mods::default(), Some(&s.to_string()));
    }
    let papers = ooxml::paper::PAPERS.len();
    assert_eq!(state(&b), (papers, 0, "10".into(), "14,8".into(), 1));
    accept(&mut b);
    let s = vw(&mut b).section().cloned().unwrap();
    assert!((s.width - 10. * CM).abs() < 0.1 && (s.height - 419.55).abs() < 0.1, "{} x {}", s.width, s.height);
    // Every field has its place, once.
    b.app.writer_layout_cmd(Am::PageFormat);
    let mut seen: Vec<usize> = (0..19).map(|_| { let f = state(&b).4; b.key(Key::Tab, false); f }).collect();
    assert_eq!(state(&b).4, 0);
    seen.sort();
    // And Cancel and Accept.
    assert_eq!(seen, (0..17).chain([254, 255]).collect::<Vec<_>>());
}
/// What is saved of the pages of each section is what is seen, without any order for it; and bringing
/// the fields up to date takes it to the text, a step that can be undone.
#[test]
fn the_pages_of_each_section_are_saved_as_they_are_seen() {
    let d = testdir::TempDir::new("section-pages-ui");
    let path = d.join("a.docx");
    std::fs::write(&path, crate::rtf::tests::three()).unwrap();
    let mut b = Bench::new();
    b.app.open(path);
    b.wait();
    b.app.edit_word(|_, s| Ok(s));
    let v = vw(&mut b);
    v.finish_layout();
    assert_eq!(v.section_pages(), [3, 1, 2]);
    let said = |b: Vec<u8>| {
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        ["word/header1.xml", "word/document.xml"].map(|p| String::from_utf8(q.part(p).unwrap().to_vec()).unwrap())
    };
    let check = |x: [String; 2], head: &str, body: &str| assert!(x[0].contains(&format!(">{head}<")) && x[1].contains(&format!(">{body}<")) && x[1].contains(">97<"), "{x:?}");
    check(said(v.bytes().unwrap()), "3", "1");
    check(said(v.held_bytes().unwrap()), "3", "1");
    check(said(v.held().unwrap().bytes().unwrap()), "3", "1");
    // One more page in the first section.
    b.app.edit_word(|e, s| e.page_break(s));
    b.paint();
    vw(&mut b).finish_layout();
    assert_eq!(vw(&mut b).section_pages()[0], 4);
    check(said(vw(&mut b).bytes().unwrap()), "4", "1");
    b.app.writer_layout_cmd(Am::UpdateAll);
    b.paint();
    check(said(vw(&mut b).bytes().unwrap()), "4", "1");
}
