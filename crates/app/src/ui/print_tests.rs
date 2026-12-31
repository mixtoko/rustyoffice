//! Print and export-to-PDF dialogs. Nothing ever reaches a real printer: `lp` and `lpstat` are fakes.
use super::super::printer::tests::fake_programs;
use super::super::tests::Bench;
use super::*;
use std::time::{Duration, Instant};

fn dir(n: &str) -> PathBuf {
    let d = testdir::shared_file(&format!("print-{n}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
/// Opens a file that stays on disk (the PDF dialog reads it again for the headings).
fn open(b: &mut Bench, path: &Path) {
    b.app.open(path.to_path_buf());
    b.wait();
}
/// Handles events until `ready` holds.
fn until(b: &mut Bench, ready: impl Fn(&App) -> bool) {
    let t = Instant::now();
    while !ready(&b.app) {
        assert!(t.elapsed() < Duration::from_secs(30), "no llega");
        b.wait_event();
        b.paint();
    }
}
fn dialog(b: &Bench) -> &Dialog {
    b.app.imp.dialog.as_deref().expect("diálogo abierto")
}
fn key(b: &mut Bench, k: Key, shift: bool, text: Option<&str>) -> Option<WindowCommand> {
    let r = b.app.key(k, Mods { shift, ..Default::default() }, text);
    b.paint();
    r
}
fn typed(b: &mut Bench, s: &str) {
    for c in s.chars() {
        key(b, Key::Char(c), false, Some(&c.to_string()));
    }
}
fn go_to(b: &mut Bench, f: Row) {
    let d = b.app.imp.dialog.as_mut().unwrap();
    d.focus_row(f);
    assert!(d.rows[d.focus] == f);
}
/// PDF string text as it is written (`<FEFF…>`).
fn hex(s: &str) -> String {
    s.encode_utf16().map(|u| format!("{u:04X}")).collect()
}
fn pdf_pages(b: &[u8]) -> usize {
    String::from_utf8_lossy(b).matches("/Type/Page/").count()
}
/// Workbook with `n` sheets of 120 rows each.
fn workbook(n: usize) -> Vec<u8> {
    const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let rels = |v: Vec<(String, String)>| {
        let s: String = v.iter().enumerate().map(|(i, (t, d))| format!(r#"<Relationship Id="r{i}" Type="{R}/{t}" Target="{d}"/>"#)).collect();
        format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{s}</Relationships>"#)
    };
    let sheets: String = (0..n).map(|i| format!(r#"<sheet name="Hoja{}" sheetId="{}" r:id="r{i}"/>"#, i + 1, i + 1)).collect();
    let rows: String = (1..=120).map(|f| format!(r#"<row r="{f}"><c r="A{f}"><v>{f}</v></c><c r="B{f}"><v>{}</v></c></row>"#, f * 2)).collect();
    let sheet = format!(r#"<worksheet xmlns="{M}"><sheetData>{rows}</sheetData></worksheet>"#);
    let mut parts = vec![
        ("_rels/.rels".to_string(), rels(vec![("officeDocument".into(), "xl/workbook.xml".into())])),
        ("xl/workbook.xml".into(), format!(r#"<workbook xmlns="{M}" xmlns:r="{R}"><sheets>{sheets}</sheets></workbook>"#)),
        ("xl/_rels/workbook.xml.rels".into(), rels((0..n).map(|i| ("worksheet".to_string(), format!("worksheets/s{i}.xml"))).collect())),
    ];
    parts.extend((0..n).map(|i| (format!("xl/worksheets/s{i}.xml"), sheet.clone())));
    let v: Vec<(&str, &str)> = parts.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    ooxml::Package::new(&v).write().unwrap()
}

#[test]
fn prints_with_chosen_options() {
    let d = dir("folio");
    let r = d.join("t.docx");
    std::fs::write(&r, super::super::outline::tests::docx()).unwrap();
    let (cups, prog) = fake_programs("folio-lp", "Vieja\\nLaser\\n", "Laser");
    let mut b = Bench::new();
    b.app.imp.programs = prog;
    open(&mut b, &r);
    let total = match b.app.view() {
        Some(View::Word(v)) => v.pages.len(),
        _ => panic!(),
    };
    assert_eq!(total, 2);
    assert!(b.key(Key::Char('p'), true).is_none());
    // The first sheet is seen large. With both in sight, on a busy machine the second one may come later.
    until(&mut b, |a| a.imp.dialog.as_ref().is_some_and(|d| d.finished.len() == 1));
    press(&mut b, Action::PrintDialog(Press::Many));
    until(&mut b, |a| a.imp.dialog.as_ref().is_some_and(|d| d.printers.is_some() && d.finished.len() >= 2));
    // The default printer comes first, and the preview has one sheet per page.
    assert_eq!(dialog(&b).printers.as_ref().unwrap().list[0].name, "Laser");
    assert_eq!((dialog(&b).paper_sheets(), dialog(&b).finished.len()), (2, 2));
    // Three copies, not collated, page 2 only, short edge, two per sheet.
    go_to(&mut b, Row::Copies);
    typed(&mut b, "3 ");
    go_to(&mut b, Row::Pages);
    typed(&mut b, "2");
    assert_eq!(dialog(&b).scope, Scope::PageRange);
    go_to(&mut b, Row::Sides);
    key(&mut b, Key::Right, false, None);
    key(&mut b, Key::Right, false, None);
    go_to(&mut b, Row::PerSheet);
    key(&mut b, Key::Right, false, None);
    assert_eq!(dialog(&b).paper_sheets(), 1);
    assert!(key(&mut b, Key::Enter, false, None).is_none());
    assert!(b.app.imp.dialog.is_none());
    until(&mut b, |a| a.tabs[0].conversion.is_none());
    assert_eq!(b.app.tabs[0].note.as_deref(), Some("Enviado a Laser (trabajo Laser-42)"));
    let requested = std::fs::read_to_string(cups.join("pedidos.txt")).unwrap();
    let lp: Vec<&str> = requested.lines().filter(|l| !l.starts_with("lpstat")).collect();
    assert_eq!(&lp[..13], ["-d", "Laser", "-n", "3", "-t", "t.docx", "-o", "collate=false", "-o", "sides=two-sided-short-edge", "-o", "media=A4", "--"]);
    // Only the chosen page is in the PDF, already placed on its landscape sheet, and the temporary copy is gone.
    let pdf = std::fs::read(cups.join("ultimo.pdf")).unwrap();
    assert_eq!(pdf_pages(&pdf), 1);
    assert!(String::from_utf8_lossy(&pdf).contains("/MediaBox[0 0 841.9 595.3]"));
    assert!(!Path::new(lp[lp.len() - 2]).exists());
    let _ = std::fs::remove_dir_all(cups);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn no_printers_says_so_and_bad_range_does_not_close() {
    let (cups, prog) = fake_programs("vacio", "", "");
    let mut b = Bench::new();
    b.app.imp.programs = prog;
    b.app.make(Action::NewDocument);
    b.app.make(Action::Print);
    until(&mut b, |a| a.imp.dialog.as_ref().is_some_and(|d| d.printers.is_some()));
    // The main button offers the PDF viewer, and there is no separate one.
    assert!(b.app.areas.iter().all(|z| z.1 != Action::PrintDialog(Press::Visor)));
    go_to(&mut b, Row::Pages);
    typed(&mut b, "7");
    assert!(dialog(&b).error.as_deref().unwrap().contains("entre 1 y 1"));
    assert!(key(&mut b, Key::Enter, false, None).is_none());
    assert!(b.app.imp.dialog.is_some() && b.app.tabs[0].conversion.is_none());
    key(&mut b, Key::Backspace, false, None);
    typed(&mut b, "1");
    assert!(dialog(&b).error.is_none());
    key(&mut b, Key::Esc, false, None);
    assert!(b.app.imp.dialog.is_none());
    let _ = std::fs::remove_dir_all(cups);
}

#[test]
fn exports_with_bookmarks_metadata_and_pages() {
    let d = dir("pdf");
    let r = d.join("t.docx");
    std::fs::write(&r, super::super::outline::tests::docx()).unwrap();
    let mut b = Bench::new();
    open(&mut b, &r);
    b.app.make(Action::ExportPdf);
    until(&mut b, |a| a.imp.dialog.as_ref().is_some_and(|d| d.outline.is_some()));
    assert_eq!(dialog(&b).outline.as_ref().unwrap().titles.len(), 3);
    go_to(&mut b, Row::Author);
    typed(&mut b, "Ana");
    go_to(&mut b, Row::Images);
    key(&mut b, Key::Right, false, None);
    let Some(WindowCommand::SaveAs { id, pdf: true, .. }) = key(&mut b, Key::Enter, false, None) else { panic!("pide el archivo") };
    let output = d.join("t.pdf");
    b.app.handle_event(Event::Save(id, Some(output.clone())));
    until(&mut b, |a| a.tabs[0].conversion.is_none());
    let pdf = std::fs::read(&output).unwrap();
    let t = String::from_utf8_lossy(&pdf);
    assert!(t.contains("/Outlines") && t.contains(&hex("Primero")) && t.contains(&hex("En tabla")));
    assert!(t.contains(&format!("/Author <FEFF{}>", hex("Ana"))));
    assert_eq!(pdf_pages(&pdf), 2);
    // The options are remembered; now only page 2 and no bookmarks.
    b.app.make(Action::ExportPdf);
    assert_eq!(dialog(&b).quality, 1);
    go_to(&mut b, Row::Bookmarks);
    key(&mut b, Key::Char(' '), false, Some(" "));
    go_to(&mut b, Row::Pages);
    typed(&mut b, "2");
    let Some(WindowCommand::SaveAs { id, .. }) = key(&mut b, Key::Enter, false, None) else { panic!() };
    b.app.handle_event(Event::Save(id, Some(output.clone())));
    until(&mut b, |a| a.tabs[0].conversion.is_none());
    let pdf = std::fs::read(&output).unwrap();
    assert_eq!(pdf_pages(&pdf), 1);
    assert!(!String::from_utf8_lossy(&pdf).contains("/Outlines"));
    // Without bookmarks, the index links still jump to their heading.
    b.app.make(Action::ExportPdf);
    b.app.imp.dialog.as_mut().unwrap().scope = Scope::All;
    let Some(WindowCommand::SaveAs { id, .. }) = key(&mut b, Key::Enter, false, None) else { panic!() };
    b.app.handle_event(Event::Save(id, Some(output.clone())));
    until(&mut b, |a| a.tabs[0].conversion.is_none());
    let t = String::from_utf8_lossy(&std::fs::read(&output).unwrap()).into_owned();
    assert!(!t.contains("/Outlines") && t.contains("/Dest["), "salto interno sin marcadores");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn workbook_sheets_as_bookmarks_and_selection() {
    let d = dir("abaco");
    let r = d.join("l.xlsx");
    std::fs::write(&r, workbook(3)).unwrap();
    let mut b = Bench::new();
    open(&mut b, &r);
    // PDF: the whole book by default, one bookmark per sheet.
    b.app.make(Action::ExportPdf);
    assert_eq!(dialog(&b).what, 2);
    let Some(WindowCommand::SaveAs { id, .. }) = key(&mut b, Key::Enter, false, None) else { panic!() };
    let output = d.join("l.pdf");
    b.app.handle_event(Event::Save(id, Some(output.clone())));
    until(&mut b, |a| a.tabs[0].conversion.is_none());
    let t = String::from_utf8_lossy(&std::fs::read(&output).unwrap()).into_owned();
    let names: Vec<String> = match b.app.view() {
        Some(View::Sheet(v)) => v.workbook.sheets.iter().map(|h| h.name.clone()).collect(),
        _ => panic!(),
    };
    assert_eq!(names.len(), 3);
    assert!(names.iter().all(|n| t.contains(&hex(n))), "{names:?}");
    // A sheet that says what is printed of it goes out alone.
    b.app.edit(|e, v| e.set_print_area(&mut v.workbook, 0, ::spreadsheet::Range::read("A1:B9")));
    b.app.make(Action::ExportPdf);
    assert_eq!(dialog(&b).what, 0);
    key(&mut b, Key::Esc, false, None);
    b.app.sheet_undo(false);
    // Printing a selection: the preview has fewer pages than the whole sheet.
    let (cups, prog) = fake_programs("abaco-lp", "Laser\\n", "Laser");
    b.app.imp.programs = prog;
    b.app.make(Action::Print);
    until(&mut b, |a| a.imp.dialog.as_ref().is_some_and(|d| d.font.is_some()));
    let sheet = dialog(&b).font.as_ref().unwrap().len();
    key(&mut b, Key::Esc, false, None);
    if let View::Sheet(v) = &mut b.app.tabs[0].view {
        v.choose(::spreadsheet::Range { f0: 0, c0: 0, f1: 3, c1: 0 });
    }
    b.app.make(Action::Print);
    // The selection is there to be asked for, and the whole sheet is what is printed.
    assert_eq!(dialog(&b).what, 0);
    let row = dialog(&b).rows.iter().position(|x| *x == Row::What).unwrap() as u8;
    press(&mut b, Action::PrintDialog(Press::Choice(row, 1)));
    assert_eq!(dialog(&b).what, 1);
    until(&mut b, |a| a.imp.dialog.as_ref().is_some_and(|d| d.font.is_some()));
    assert!(sheet > 1 && dialog(&b).font.as_ref().unwrap().len() == 1);
    key(&mut b, Key::Esc, false, None);
    let _ = std::fs::remove_dir_all(cups);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn slides_with_notes_and_handouts() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    let id = b.app.tabs[0].id;
    let page_idx = |i: u32| {
        let mut p = Page { width: 720., height: 405., ..Default::default() };
        p.commands.push(Command::Rect { x: 0., y: 0., w: 720., h: 405., color: i });
        p
    };
    let p = presentation::Presentation { scale: Default::default(), margins: Default::default(), pages: (0..7).map(page_idx).collect(), hidden_items: vec![false; 7], notes: (0..7).map(|i| format!("Nota {i}").as_str().into()).collect(), notes_page: Default::default(), sections: vec![], comments: vec![], warnings: vec![], transitions: vec![], advances: vec![], unfilled: vec![], clips: vec![], says: Default::default() };
    b.app.handle_event(Event::Slides(id, p));
    b.paint();
    let (cups, prog) = fake_programs("laminas-lp", "Laser\\n", "Laser");
    b.app.imp.programs = prog;
    b.app.make(Action::Print);
    until(&mut b, |a| a.imp.dialog.as_ref().is_some_and(|d| d.printers.is_some()));
    assert!(dialog(&b).landscape, "las diapositivas salen apaisadas");
    assert!(matches!(b.app.view(), Some(View::Slides(_))));
    assert_eq!(dialog(&b).notes[3], "Nota 3");
    go_to(&mut b, Row::Content);
    key(&mut b, Key::Right, false, None);
    assert_eq!(dialog(&b).paper_sheets(), 7);
    for _ in 0..5 {
        key(&mut b, Key::Right, false, None);
    }
    assert_eq!(dialog(&b).content, Content::Booklet(6));
    assert!(!dialog(&b).landscape, "los folletos van en vertical");
    assert_eq!(dialog(&b).paper_sheets(), 2);
    key(&mut b, Key::Enter, false, None);
    until(&mut b, |a| a.tabs[0].conversion.is_none());
    let pdf = std::fs::read(cups.join("ultimo.pdf")).unwrap();
    assert_eq!(pdf_pages(&pdf), 2);
    let _ = std::fs::remove_dir_all(cups);
}

/// What the slides do in full screen follows them, also when some are left out.
#[test]
fn slides_come_in_as_in_the_show() {
    use presentation::transition::{Direction, Kind, Transition};
    let d = dir("pdf-transitions");
    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    for k in 0..3 {
        e.new_slide(Some(k), 1).unwrap();
    }
    e.set_transition(2, Transition { kind: Kind::Push, dir: Direction::Down, ms: 700 }).unwrap();
    e.set_advance(&[3], Some(4000)).unwrap();
    e.hide(1, true).unwrap();
    b.paint();
    let export = |b: &mut Bench, name: &str| {
        let Some(WindowCommand::SaveAs { id, .. }) = key(b, Key::Enter, false, None) else { panic!("asks for the file") };
        let out = d.join(name);
        b.app.handle_event(Event::Save(id, Some(out.clone())));
        until(b, |a| a.tabs[0].conversion.is_none());
        String::from_utf8_lossy(&std::fs::read(&out).unwrap()).into_owned()
    };
    b.app.make(Action::ExportPdf);
    let t = export(&mut b, "a.pdf");
    let pages: Vec<&str> = t.split("<</Type/Page/").skip(1).collect();
    assert_eq!(pages.len(), 3);
    assert!(!pages[0].contains("/Trans<<"));
    assert!(pages[1].starts_with("Trans<</Type/Trans/D 0.7/S/Push/Di 270>>") || pages[1].starts_with("Trans<</Type/Trans/D .7/S/Push/Di 270>>"), "{}", &pages[1][..80]);
    assert!(pages[2].starts_with("Dur 4/"), "{}", &pages[2][..80]);
    // Left out if that is chosen, and remembered.
    b.app.make(Action::ExportPdf);
    go_to(&mut b, Row::Transitions);
    key(&mut b, Key::Char(' '), false, Some(" "));
    let t = export(&mut b, "b.pdf");
    assert!(!t.contains("/Trans<<") && !t.contains("/Dur"));
    b.app.make(Action::ExportPdf);
    assert!(!dialog(&b).transitions);
    let _ = std::fs::remove_dir_all(d);
}

/// Opened and exported, with nothing edited; and the comments on their own do nothing.
#[test]
fn the_timings_of_a_file_just_opened_are_exported() {
    let d = dir("pdf-timings");
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    let id = b.app.tabs[0].id;
    let read = crate::formats::read_again(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../odf/tests/fixtures/slides.pptx"))).unwrap();
    let p = presentation::read(&mut ooxml::Package::from_bytes(read).unwrap(), &mut render::Fonts::default(), &mut |_| {}).unwrap();
    b.app.handle_event(Event::Slides(id, p));
    b.paint();
    let v = b.app.slides().unwrap();
    assert!(v.editor.is_none());
    let shown = v.shown();
    let shows = extras::shows(v, &shown);
    assert!(shows.iter().any(|s| s.after == Some(3.)), "{shows:?}");
    b.app.make(Action::ExportPdf);
    let Some(WindowCommand::SaveAs { id, .. }) = key(&mut b, Key::Enter, false, None) else { panic!("asks for the file") };
    let out = d.join("a.pdf");
    b.app.handle_event(Event::Save(id, Some(out.clone())));
    until(&mut b, |a| a.tabs[0].conversion.is_none());
    assert!(String::from_utf8_lossy(&std::fs::read(&out).unwrap()).contains("/Dur 3/"));
    let _ = std::fs::remove_dir_all(d);
}

/// What leads to another slide leads to its page, also in a file just opened, and to none that is left out.
#[test]
fn links_between_slides_go_to_the_pdf() {
    use presentation::ClickAction as Leads;
    let d = dir("pdf-slide-links");
    let mut e = presentation::edit::Editor::blank();
    for _ in 0..3 {
        e.duplicate(0).unwrap();
    }
    let next = presentation::JUMPS.iter().position(|j| j.0 == "nextslide").unwrap();
    for (i, to) in [(0, Leads::Slide(3)), (0, Leads::Slide(1)), (2, Leads::Jump(next)), (3, Leads::Jump(next))] {
        let id = e.insert_shape(i, 0, [100., 100., 50., 50.]).unwrap();
        e.set_click_action(i, &[id], Some(&to)).unwrap();
    }
    e.hide(1, true).unwrap();
    let r = d.join("a.pptx");
    std::fs::write(&r, e.bytes().unwrap()).unwrap();
    let mut b = Bench::new();
    open(&mut b, &r);
    let leads = |out: &Path| String::from_utf8_lossy(&std::fs::read(out).unwrap()).matches("/Dest[").count();
    let out = d.join("a.pdf");
    b.app.export(out.clone(), true);
    until(&mut b, |a| a.tabs[0].conversion.is_none());
    assert_eq!((pdf_pages(&std::fs::read(&out).unwrap()), leads(&out)), (3, 2));
    // From the dialog, with the hidden one and without bookmarks.
    b.app.make(Action::ExportPdf);
    go_to(&mut b, Row::Hidden);
    let row = dialog(&b).rows.iter().position(|x| *x == Row::Hidden).unwrap() as u8;
    press(&mut b, Action::PrintDialog(Press::Toggle(row)));
    b.app.imp.dialog.as_mut().unwrap().bookmarks = false;
    let Some(WindowCommand::SaveAs { id, .. }) = key(&mut b, Key::Enter, false, None) else { panic!() };
    b.app.handle_event(Event::Save(id, Some(out.clone())));
    until(&mut b, |a| a.tabs[0].conversion.is_none());
    assert_eq!((pdf_pages(&std::fs::read(&out).unwrap()), leads(&out)), (4, 3));
    let _ = std::fs::remove_dir_all(d);
}

/// A PDF that is opened and saved again and again has its comments where they were.
#[test]
fn the_comments_of_a_pdf_stay_where_they_are() {
    let d = dir("pdf-notes");
    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    e.add_comment(0, "Ana", "Arriba", (0., 0.)).unwrap();
    e.add_comment(0, "Ana", "Falta la fuente", (50.3, 60.7)).unwrap();
    b.paint();
    let save = |b: &mut Bench, k: usize| {
        let out = d.join(format!("{k}.pdf"));
        b.app.make(Action::ExportPdf);
        b.app.imp.dialog.as_mut().unwrap().comments = Comments::Notes;
        let Some(WindowCommand::SaveAs { id, pdf: true, .. }) = key(b, Key::Enter, false, None) else { panic!("pide el archivo") };
        b.app.handle_event(Event::Save(id, Some(out.clone())));
        until(b, |a| a.tabs[a.current].conversion.is_none());
        let t = String::from_utf8_lossy(&std::fs::read(&out).unwrap()).into_owned();
        let at: Vec<[f32; 2]> = t.split("/Subtype/Text").skip(1).map(|s| {
            let r = s.split("/Rect[").nth(1).unwrap().split(']').next().unwrap();
            let v: Vec<f32> = r.split(' ').map(|x| x.parse().unwrap()).collect();
            [v[0], v[3]]
        }).collect();
        (out, at)
    };
    let (mut last, first) = save(&mut b, 0);
    assert!(first.len() == 2 && first[0][0] == 0. && (first[1][0] - 50.3).abs() < 0.2, "{first:?}");
    for k in 1..5 {
        open(&mut b, &last);
        b.app.prepare_slides().unwrap();
        let (out, at) = save(&mut b, k);
        last = out;
        assert!(at.len() == 2 && at.iter().flatten().zip(first.iter().flatten()).all(|(a, b)| (a - b).abs() < 0.2), "{k}: {at:?} {first:?}");
    }
    let _ = std::fs::remove_dir_all(d);
}

/// The comments of the slides as notes, a watermark, and how the PDF opens.
#[test]
fn slides_with_comments_and_a_first_view() {
    let d = dir("pdf-view");
    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    e.new_slide(Some(0), 1).unwrap();
    e.add_comment(1, "Ana", "Falta la fuente", (50., 60.)).unwrap();
    e.set_notes(1, "Saludar antes").unwrap();
    b.paint();
    b.app.make(Action::ExportPdf);
    go_to(&mut b, Row::Comments);
    key(&mut b, Key::Right, false, None);
    assert_eq!(dialog(&b).comments, Comments::Notes);
    go_to(&mut b, Row::Watermark);
    typed(&mut b, "Borrador");
    go_to(&mut b, Row::OpenAt);
    b.app.imp.dialog.as_mut().unwrap().open_at = TextField::new("3");
    assert!(key(&mut b, Key::Enter, false, None).is_none() && dialog(&b).error.is_some());
    b.app.imp.dialog.as_mut().unwrap().open_at = TextField::new("2");
    go_to(&mut b, Row::Zoom);
    key(&mut b, Key::Right, false, None);
    for r in [Row::NoTools, Row::Speech] {
        go_to(&mut b, r);
        key(&mut b, Key::Char(' '), false, Some(" "));
    }
    go_to(&mut b, Row::ShowIt);
    key(&mut b, Key::Char(' '), false, Some(" "));
    let Some(WindowCommand::SaveAs { id, .. }) = key(&mut b, Key::Enter, false, None) else { panic!("asks for the file") };
    let out = d.join("a.pdf");
    let asked = crate::outside::ASKED.load(Relaxed);
    // Another tab is making its own at the same time.
    b.app.imp.show_it.push(u64::MAX);
    b.app.handle_event(Event::Save(id, Some(out.clone())));
    until(&mut b, |a| a.tabs[0].conversion.is_none());
    assert!(crate::outside::ASKED.load(Relaxed) > asked && b.app.imp.show_it == [u64::MAX]);
    let t = String::from_utf8_lossy(&std::fs::read(&out).unwrap()).into_owned();
    assert!(t.contains(&format!("/T <FEFF{}>", hex("Ana"))) && t.contains(&hex("Falta la fuente")) && t.contains(&hex("Saludar antes")) && t.contains("/HideToolbar true") && !t.contains("/HideMenubar") && t.contains("/V25<<") && t.contains("/Fit]"));
    // What the view was is remembered; the page and the watermark are of each document.
    b.app.make(Action::ExportPdf);
    let d2 = dialog(&b);
    assert_eq!((d2.zoom, d2.show_it, d2.open_at.text.as_str(), d2.watermark.text.as_str()), (1, true, "1", ""));
    let _ = std::fs::remove_dir_all(d);
}

/// Hidden slides are not exported nor printed, as in LibreOffice; their notes neither.
#[test]
fn hidden_slides_are_left_out_of_the_pdf() {
    let d = dir("hidden-slides");
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    let id = b.app.tabs[0].id;
    let page = |i: u32| {
        let mut p = Page { width: 720., height: 405., ..Default::default() };
        p.commands.push(Command::Rect { x: 0., y: 0., w: 720., h: 405., color: i });
        p
    };
    let hidden = vec![false, true, false, false, true];
    let p = presentation::Presentation { scale: Default::default(), margins: Default::default(), pages: (0..5).map(page).collect(), hidden_items: hidden, notes: (0..5).map(|i| format!("Nota {i}").as_str().into()).collect(), notes_page: Default::default(), sections: vec![], comments: vec![], warnings: vec![], transitions: vec![], advances: vec![], unfilled: vec![], clips: vec![], says: Default::default() };
    b.app.handle_event(Event::Slides(id, p));
    b.paint();
    let out = d.join("a.pdf");
    b.app.export(out.clone(), true);
    until(&mut b, |a| a.tabs[0].conversion.is_none());
    assert_eq!(pdf_pages(&std::fs::read(&out).unwrap()), 3);
    let Some(t) = b.app.basic_job(Target::File(out)) else { panic!() };
    assert_eq!(*t.notes, ["Nota 0", "Nota 2", "Nota 3"]);
    // Asked for, they go too; printing always starts without them.
    b.app.make(Action::ExportPdf);
    go_to(&mut b, Row::Hidden);
    let row = dialog(&b).rows.iter().position(|x| *x == Row::Hidden).unwrap() as u8;
    press(&mut b, Action::PrintDialog(Press::Toggle(row)));
    assert_eq!((dialog(&b).font.as_ref().unwrap().len(), dialog(&b).notes[1].text.as_str()), (5, "Nota 1"));
    assert!(dialog(&b).kept() == Kept::read(&dialog(&b).kept().text()) && dialog(&b).kept().hidden);
    key(&mut b, Key::Esc, false, None);
    b.app.make(Action::ExportPdf);
    assert!(dialog(&b).hidden, "remembered");
    key(&mut b, Key::Esc, false, None);
    b.app.make(Action::Print);
    assert_eq!((dialog(&b).hidden, dialog(&b).font.as_ref().unwrap().len()), (false, 3));
    // The range has the numbers the slides show.
    let d2 = b.app.imp.dialog.as_mut().unwrap();
    d2.scope = Scope::PageRange;
    d2.page_range = TextField::new("2-4");
    assert_eq!(d2.chosen().unwrap(), [1, 2]);
    d2.page_range = TextField::new("2");
    assert!(d2.chosen().is_err());
    // What is wrong is said of slides, and not of pages.
    for t in ["9", "x", "0"] {
        d2.page_range = TextField::new(t);
        let e = d2.chosen().unwrap_err();
        assert!(e.contains("diapositiva") && !e.contains("página"), "{e}");
    }
    d2.scope = Scope::All;
    let row = dialog(&b).rows.iter().position(|x| *x == Row::Hidden).unwrap() as u8;
    press(&mut b, Action::PrintDialog(Press::Toggle(row)));
    assert_eq!(dialog(&b).paper_sheets(), 5);
    key(&mut b, Key::Esc, false, None);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn slides_are_printed_with_their_name_and_the_time() {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    e.new_slide(Some(0), 1).unwrap();
    e.poner_nombre_pagina(0, "Portada del informe").unwrap();
    b.paint();
    b.app.make(Action::ExportPdf);
    assert!(!dialog(&b).rows.contains(&Row::Caption), "only when printing");
    key(&mut b, Key::Esc, false, None);
    b.app.make(Action::Print);
    let before = dialog(&b).font.as_ref().unwrap().size(0).unwrap();
    let row = dialog(&b).rows.iter().position(|x| *x == Row::Caption).unwrap() as u8;
    press(&mut b, Action::PrintDialog(Press::Toggle(row)));
    let pages = dialog(&b).font.clone().unwrap();
    let after = pages.size(0).unwrap();
    assert!(after.0 == before.0 && after.1 > before.1 && after.1 < before.1 * 1.1);
    let under = |i: usize| -> Vec<String> {
        pages.page(i).unwrap().commands.iter().filter_map(|c| match c {
            Command::Text { x, y, size, shape, .. } if *y > before.1 => {
                assert!(*x >= 0. && x + shape.width * size <= after.0 && *y < after.1);
                Some(shape.text.to_string())
            }
            _ => None,
        }).collect()
    };
    let (first, second) = (under(0), under(1));
    assert!(first.len() == 2 && first[1] == "Portada del informe" && first[0].contains(':'), "{first:?}");
    assert!(second.len() == 2 && second[1].contains('2'), "{second:?}");
    // The slides themselves are as they were.
    press(&mut b, Action::PrintDialog(Press::Toggle(row)));
    assert_eq!(dialog(&b).font.as_ref().unwrap().size(0).unwrap(), before);
    key(&mut b, Key::Esc, false, None);
    // A drawing keeps its scale.
    b.app.new_drawing();
    b.paint();
    b.app.make(Action::Print);
    assert!(!dialog(&b).rows.contains(&Row::Caption));
    key(&mut b, Key::Esc, false, None);
}

/// Presses the area of an action, as with the mouse.
fn press(b: &mut Bench, a: Action) {
    b.app.make(a);
    b.paint();
}
#[test]
fn the_paper_is_laid_out_here_and_the_preview_shows_it() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    let id = b.app.tabs[0].id;
    let page = |i: u32| {
        let mut p = Page { width: 720., height: 405., ..Default::default() };
        p.commands.push(Command::Rect { x: 0., y: 0., w: 720., h: 405., color: 0xFF0000 + i });
        p
    };
    let p = presentation::Presentation { scale: Default::default(), margins: Default::default(), pages: (0..7).map(page).collect(), hidden_items: vec![false; 7], notes: vec![Default::default(); 7], notes_page: Default::default(), sections: vec![], comments: vec![], warnings: vec![], transitions: vec![], advances: vec![], unfilled: vec![], clips: vec![], says: Default::default() };
    b.app.handle_event(Event::Slides(id, p));
    b.paint();
    let (cups, prog) = fake_programs("folleto-lp", "Laser\\n", "Laser");
    b.app.imp.programs = prog;
    b.app.make(Action::Print);
    until(&mut b, |a| a.imp.dialog.as_ref().is_some_and(|d| d.printers.is_some()));
    // The outline, from the list of the row.
    let row = |b: &Bench, f: Row| dialog(b).rows.iter().position(|x| *x == f).unwrap() as u8;
    let content = row(&b, Row::Content);
    press(&mut b, Action::PrintDialog(Press::RowMenu(content)));
    let choice = Action::PrintDialog(Press::Choice(content, CONTENTS.len() as u8 - 1));
    assert!(b.app.menu.is_some() && b.app.areas.iter().any(|z| z.1 == choice));
    b.app.menu = None;
    press(&mut b, choice);
    assert_eq!((dialog(&b).content, dialog(&b).paper_sheets()), (Content::Outline, 1));
    press(&mut b, Action::PrintDialog(Press::Choice(content, 0)));
    // Odd and even.
    let subset = row(&b, Row::Subset);
    press(&mut b, Action::PrintDialog(Press::Choice(subset, 2)));
    assert_eq!(dialog(&b).paper_sheets(), 3);
    press(&mut b, Action::PrintDialog(Press::Choice(subset, 0)));
    // A brochure in greys: eight pages on two sheets, folded by the short edge.
    let per = row(&b, Row::PerSheet);
    press(&mut b, Action::PrintDialog(Press::Choice(per, PER_SHEET.len() as u8)));
    let grey = row(&b, Row::Grey);
    press(&mut b, Action::PrintDialog(Press::Choice(grey, 1)));
    assert_eq!((dialog(&b).paper_sheets(), dialog(&b).faces), (4, Sides::ShortEdge));
    // In black and white nothing is grey.
    press(&mut b, Action::PrintDialog(Press::Choice(grey, 2)));
    let plan = dialog(&b).plan.clone().unwrap();
    let page = plan.sheets.compose(&plan.sides[0], &plan.source, &mut Fonts::default());
    let two = |c: u32| c == 0 || c == 0xFFFFFF;
    let odd: Vec<_> = page.commands.iter().filter(|c| matches!(c, Command::Text { color, .. } | Command::Rect { color, .. } | Command::Line { color, .. } if !two(*color))).collect();
    assert!(plan.sheets.ink && odd.is_empty(), "{odd:?}");
    assert!(!page.commands.is_empty());
    press(&mut b, Action::PrintDialog(Press::Choice(grey, 1)));
    let plan = dialog(&b).plan.clone().unwrap();
    assert_eq!(plan.sheets.papers(plan.sides.len()), 2);
    press(&mut b, Action::PrintDialog(Press::Many));
    until(&mut b, |a| a.imp.dialog.as_ref().is_some_and(|d| d.finished.len() >= 2));
    key(&mut b, Key::Enter, false, None);
    until(&mut b, |a| a.tabs[0].conversion.is_none());
    let pdf = std::fs::read(cups.join("ultimo.pdf")).unwrap();
    assert_eq!(pdf_pages(&pdf), 4);
    let requested = std::fs::read_to_string(cups.join("pedidos.txt")).unwrap();
    assert!(requested.contains("sides=two-sided-short-edge") && requested.contains("print-color-mode=monochrome"));
    let _ = std::fs::remove_dir_all(cups);
}

#[test]
fn passwords_and_archive() {
    let d = dir("clave");
    let r = d.join("t.docx");
    std::fs::write(&r, super::super::outline::tests::docx()).unwrap();
    let mut b = Bench::new();
    open(&mut b, &r);
    b.app.make(Action::ExportPdf);
    go_to(&mut b, Row::OpenKey);
    typed(&mut b, "secreta");
    // Never in what a screen reader is told.
    b.app.access_tree();
    assert!(!format!("{:?}", b.app.access_tree()).contains("secreta"));
    // It has to be repeated, and the dialog goes where it is missing.
    assert!(key(&mut b, Key::Enter, false, None).is_none());
    assert!(dialog(&b).error.is_some() && dialog(&b).rows[dialog(&b).focus] == Row::OpenAgain);
    typed(&mut b, "secreta");
    assert!(dialog(&b).error.is_none());
    // PDF/A cannot be encrypted.
    b.app.imp.dialog.as_mut().unwrap().archive = true;
    assert!(key(&mut b, Key::Enter, false, None).is_none() && dialog(&b).error.is_some());
    b.app.imp.dialog.as_mut().unwrap().archive = false;
    let output = d.join("t.pdf");
    let save = |b: &mut Bench| {
        let Some(WindowCommand::SaveAs { id, .. }) = key(b, Key::Enter, false, None) else { panic!("pide el archivo") };
        b.app.handle_event(Event::Save(id, Some(output.clone())));
        until(b, |a| a.tabs[0].conversion.is_none());
        String::from_utf8_lossy(&std::fs::read(&output).unwrap()).into_owned()
    };
    let t = save(&mut b);
    assert!(t.contains("/Encrypt") && t.contains("/AESV3") && !t.contains(&hex("Primero")));
    // The next time there is no password.
    b.app.make(Action::ExportPdf);
    assert!(dialog(&b).keys.iter().all(|k| k.text.is_empty()));
    assert!(!dialog(&b).kept().text().contains("secreta"));
    b.app.imp.dialog.as_mut().unwrap().archive = true;
    let t = save(&mut b);
    assert!(!t.contains("/Encrypt") && t.contains("/OutputIntents"));
    b.app.make(Action::ExportPdf);
    assert!(dialog(&b).archive, "se recuerda");
    let _ = std::fs::remove_dir_all(d);
}
#[test]
fn what_is_remembered_survives_anything() {
    let k = Kept { quality: 1, dpi: 75, bookmarks: false, links: false, comments: Comments::Margin, archive: true, may: [1, 0, 1, 0], tagged: true, hidden: true, view: [3, 8, 4], full_screen: true, window: [true, true, false], speech: true, show_it: true, transitions: false };
    assert_eq!(Kept::read(&k.text()), k);
    for s in ["", "9 9 9 9 9 9 9 9 9 9 9", "x -1 99999999999999", "é"] {
        assert_eq!(Kept::read(s), Kept::default(), "{s}");
    }
}

#[test]
fn the_tray_is_offered_and_sent() {
    let (cups, prog) = fake_programs("bandeja", "Vieja\\nLaser\\n", "Laser");
    let mut b = Bench::new();
    b.app.imp.programs = prog;
    b.app.make(Action::NewDocument);
    b.app.make(Action::Print);
    until(&mut b, |a| a.imp.dialog.as_ref().is_some_and(|d| !d.trays.is_empty()));
    go_to(&mut b, Row::Tray);
    assert_eq!(dialog(&b).options(Row::Tray).unwrap(), (vec!["Automática".to_string(), "Upper".into(), "Manual".into()], 0));
    key(&mut b, Key::Right, false, None);
    // Another printer has its own, or none; and back.
    go_to(&mut b, Row::Printer);
    key(&mut b, Key::Right, false, None);
    assert!(!dialog(&b).rows.contains(&Row::Tray) && dialog(&b).tray == 0);
    key(&mut b, Key::Right, false, None);
    until(&mut b, |a| a.imp.dialog.as_ref().is_some_and(|d| !d.trays.is_empty()));
    assert!(dialog(&b).row() == Row::Printer, "the focus stays");
    go_to(&mut b, Row::Tray);
    key(&mut b, Key::Right, false, None);
    key(&mut b, Key::Right, false, None);
    key(&mut b, Key::Enter, false, None);
    until(&mut b, |a| a.tabs[0].conversion.is_none());
    let requested = std::fs::read_to_string(cups.join("pedidos.txt")).unwrap();
    assert!(requested.contains("InputSlot=Manual"), "{requested}");
    let _ = std::fs::remove_dir_all(cups);
}
#[test]
fn a_job_the_printer_refuses_is_left_for_the_viewer() {
    let (cups, mut prog) = fake_programs("rechazo", "Laser\\n", "Laser");
    std::fs::write(cups.join("lp"), "#!/bin/sh\necho 'lp: The printer is not accepting jobs' >&2\nexit 1\n").unwrap();
    let page = Page { width: 595.3, height: 841.9, ..Default::default() };
    let mut send = |viewer: bool, protected: bool| {
        prog.viewer = Some(viewer);
        let e = Submission { printer: "Laser".into(), copies: 1, interleaved: true, faces: Sides::OneCell, paper: Paper::A4, tray: None, grey: false, title: "x".into() };
        let job = Job {
            origin: Origin::Pages(Arc::new(vec![page.clone()]), vec![]),
            choice: Choice::All,
            odd: None,
            content: Content::Pages,
            notes: Arc::default(),
            notes_page: Default::default(),
            topics: Arc::default(),
            marks: Marks::Nothing,
            comments: Comments::No,
            bookmarks: false,
            op: pdf::Options::with_title("x"),
            sheets: None,
            target: Target::Printer(e, prog.clone()),
            protected,
            redacted: None, sign: None, show_it: false,
            speech: false,
        };
        super::super::paper::compose(job, "x.docx", &AtomicBool::new(false))
    };
    assert!(send(false, false).is_err_and(|e| e.contains("not accepting")));
    let Ok((pdf, false, Sent::Refused(why))) = send(true, false) else { panic!("al visor") };
    assert!(why.contains("not accepting"));
    assert_eq!(pdf_pages(&std::fs::read(&pdf).unwrap()), 1);
    let _ = [std::fs::remove_file(&pdf).is_ok(), std::fs::remove_dir(pdf.parent().unwrap()).is_ok()];
    // That of a protected document is marked from the start, and goes if its tab did.
    let Ok(r) = send(true, true) else { panic!() };
    let folder = r.0.parent().unwrap().to_path_buf();
    assert!(crate::encrypted::is_protected_copy(&folder) && r.0.exists());
    let mut b = Bench::new();
    assert!(b.app.handle_event(Event::Printer(Warning::Printed(u64::MAX, Ok(r)))).is_none());
    assert!(!folder.exists());
    let _ = std::fs::remove_dir_all(cups);
}

#[test]
fn closing_waits_for_the_printer() {
    use super::super::file::After;
    let mut b = Bench::new();
    let sent = || Ok((PathBuf::new(), false, Sent::Printer("Laser".into(), "1".into())));
    let start = |b: &mut Bench| {
        let stop = Arc::new(AtomicBool::new(false));
        let p = &mut b.app.tabs[b.app.current];
        (p.conversion, p.printing) = (Some(stop.clone()), true);
        (p.id, stop)
    };
    let ends = |b: &mut Bench, id, r| b.app.handle_event(Event::Printer(Warning::Printed(id, r)));
    b.app.make(Action::NewDocument);
    // Closing the tab asks, and does nothing if the answer is no.
    let (id, stop) = start(&mut b);
    assert!(b.app.unsaved());
    b.app.make(Action::CloseCurrent);
    b.paint();
    assert_eq!((b.app.tabs.len(), b.app.prompt.as_ref().unwrap().buttons.len()), (1, 3));
    b.app.key(Key::Esc, Mods::default(), None);
    assert!(b.app.prompt.is_none() && ends(&mut b, id, sent()).is_none());
    assert!(b.app.tabs.len() == 1 && !b.app.unsaved() && !stop.load(Relaxed));
    // Reading it again would lose track of the job.
    let (id, stop) = start(&mut b);
    b.app.tabs[0].path = "/x.docx".into();
    b.app.reload();
    assert!(b.app.tabs[0].id == id && !stop.load(Relaxed));
    // Waiting: it closes when it has come out, and if it fails it stays to say so.
    b.app.make(Action::CloseCurrent);
    assert!(b.app.reply(Action::PrintEnd(After::Close, false)).is_none());
    assert!(!stop.load(Relaxed) && b.app.tabs.len() == 1);
    ends(&mut b, id, Err("no".into()));
    assert!(b.app.tabs.len() == 1 && b.app.tabs[0].note.as_deref().unwrap().contains("no"));
    let (id, _) = start(&mut b);
    b.app.make(Action::CloseCurrent);
    b.app.reply(Action::PrintEnd(After::Close, false));
    ends(&mut b, id, sent());
    assert!(b.app.tabs.is_empty());
    // Quitting waits for every job.
    b.app.make(Action::NewDocument);
    let (one, _) = start(&mut b);
    b.app.make(Action::NewDocument);
    let (two, _) = start(&mut b);
    assert!(b.app.quit().is_none());
    assert!(b.app.reply(Action::PrintEnd(After::Quit, false)).is_none());
    assert!(ends(&mut b, two, sent()).is_none());
    assert_eq!(ends(&mut b, one, sent()), Some(WindowCommand::Quit));
    // Or stops them first, and then waits for them to have stopped.
    let (id, stop) = start(&mut b);
    assert!(b.app.quit().is_none());
    assert!(b.app.reply(Action::PrintEnd(After::Quit, true)).is_none() && stop.load(Relaxed));
    assert_eq!(ends(&mut b, id, Err("cancelado".into())), Some(WindowCommand::Quit));
    // Closing them all is the same.
    let (id, _) = start(&mut b);
    b.app.close_all();
    b.app.reply(Action::PrintEnd(After::CloseAll, false));
    assert_eq!(b.app.tabs.len(), 2);
    ends(&mut b, id, sent());
    assert!(b.app.tabs.is_empty());
    b.app.make(Action::NewDocument);
    // It ended while the question was there.
    let (id, _) = start(&mut b);
    assert!(b.app.quit().is_none());
    ends(&mut b, id, sent());
    assert_eq!(b.app.reply(Action::PrintEnd(After::Quit, false)), Some(WindowCommand::Quit));
}

/// Timing on a real-sized file: `RUSTYOFFICE_MEASURE=doc.docx cargo test -p app measure_export -- --ignored --nocapture`.
#[test]
#[ignore]
fn measure_export() {
    let Some(r) = std::env::var_os("RUSTYOFFICE_MEASURE").map(PathBuf::from) else { return };
    let mut b = Bench::new();
    open(&mut b, &r);
    for (options, tagged) in [(false, false), (true, false), (false, true)] {
        let t = Instant::now();
        b.app.make(Action::ExportPdf);
        b.app.imp.dialog.as_mut().unwrap().tagged = tagged;
        if options {
            until(&mut b, |a| a.imp.dialog.as_ref().is_some_and(|d| d.outline.is_some()));
            go_to(&mut b, Row::Author);
            typed(&mut b, "Ana");
        } else {
            go_to(&mut b, Row::Bookmarks);
            key(&mut b, Key::Char(' '), false, Some(" "));
            go_to(&mut b, Row::Links);
            key(&mut b, Key::Char(' '), false, Some(" "));
        }

        let outline = t.elapsed();
        let Some(WindowCommand::SaveAs { id, .. }) = key(&mut b, Key::Enter, false, None) else { panic!() };
        let tmp = testdir::TempDir::new("print-measure");
        let output = tmp.join("measure.pdf");
        let t = Instant::now();
        b.app.handle_event(Event::Save(id, Some(output.clone())));
        until(&mut b, |a| a.tabs[0].conversion.is_none());
        let n = std::fs::metadata(&output).map(|m| m.len()).unwrap_or(0);
        eprintln!("opciones={options} etiquetas={tagged}: esquema {outline:?}, exportar {:?}, {n} bytes, marcadores {}", t.elapsed(), String::from_utf8_lossy(&std::fs::read(&output).unwrap()).matches("/Title").count());
        let _ = std::fs::remove_file(output);
        // The next pass starts from the default options.
        b.app.imp.remembered = None;
    }
}

/// A text document with a text field, a check box and a list.
fn form_docx() -> Vec<u8> {
    let ns = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"";
    let sdt = |pr: &str, t: &str| format!("<w:sdt><w:sdtPr>{pr}</w:sdtPr><w:sdtContent><w:r><w:t>{t}</w:t></w:r></w:sdtContent></w:sdt>");
    let body = format!(
        "<w:p><w:pPr><w:pStyle w:val=\"Heading1\"/><w:outlineLvl w:val=\"0\"/></w:pPr><w:r><w:t>Solicitud</w:t></w:r></w:p><w:p><w:r><w:t>Nombre: </w:t></w:r>{}</w:p><w:p><w:r><w:t>Acepto </w:t></w:r>{}</w:p><w:p>{}</w:p>",
        sdt("<w:alias w:val=\"nombre\"/><w:text/>", "Ana"),
        sdt("<w14:checkbox><w14:checked w14:val=\"0\"/></w14:checkbox>", "☐"),
        sdt("<w:alias w:val=\"color\"/><w:dropDownList><w:listItem w:displayText=\"Rojo\" w:value=\"1\"/><w:listItem w:displayText=\"Azul\" w:value=\"2\"/></w:dropDownList>", "Rojo"),
    );
    let mut q = document::blank::template();
    q.set("word/document.xml", format!("<w:document {ns}><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    q.write().unwrap()
}

#[test]
fn form_fields_and_tags() {
    let d = dir("formulario");
    let r = d.join("f.docx");
    std::fs::write(&r, form_docx()).unwrap();
    let mut b = Bench::new();
    open(&mut b, &r);
    b.app.make(Action::ExportPdf);
    // The fields are found by reading the file, and the option comes on by itself.
    until(&mut b, |a| a.imp.dialog.as_ref().is_some_and(|d| d.panes[0].1.contains(&Row::Forms)));
    assert!(dialog(&b).forms && !dialog(&b).tagged);
    go_to(&mut b, Row::Tagged);
    key(&mut b, Key::Char(' '), false, Some(" "));
    assert!(dialog(&b).tagged);
    let output = d.join("f.pdf");
    // It has no title: that is asked about before making it for everybody.
    assert!(key(&mut b, Key::Enter, false, None).is_none());
    let anyway = b.app.prompt.take().expect("warns").buttons[1].1.clone();
    let Some(WindowCommand::SaveAs { id, .. }) = b.app.make(anyway) else { panic!("pide el archivo") };
    b.app.handle_event(Event::Save(id, Some(output.clone())));
    until(&mut b, |a| a.tabs[0].conversion.is_none());
    let t = String::from_utf8_lossy(&std::fs::read(&output).unwrap()).into_owned();
    assert!(t.contains("/AcroForm") && t.contains("/FT/Tx") && t.contains("/FT/Btn") && t.contains("/FT/Ch"), "campos");
    assert!(t.contains("/StructTreeRoot") && t.contains("/S/H1") && t.matches("/S/Form").count() == 3, "etiquetas");
    // Remembered: tags yes; the form option is the document's.
    b.app.make(Action::ExportPdf);
    assert!(dialog(&b).tagged);
    key(&mut b, Key::Esc, false, None);
    let _ = std::fs::remove_dir_all(d);
}

/// They are found in the other formats of a text too, just opened.
#[test]
fn the_form_fields_of_an_odt_go_to_its_pdf() {
    let d = dir("formulario-odt");
    let first = d.join("f.docx");
    std::fs::write(&first, form_docx()).unwrap();
    let mut b = Bench::new();
    open(&mut b, &first);
    for name in ["f.odt", "f.fodt", "plain.odt"] {
        let r = d.join(name);
        if name == "plain.odt" {
            b = Bench::new();
            b.app.new_document();
        }
        // A flat file is only read: it is made from the parts of the other one.
        if name == "f.fodt" {
            let mut q = ooxml::Package::open(&d.join("f.odt")).unwrap();
            let c = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
            let flat = c.replace("office:document-content", "office:document").replacen("<office:document ", "<office:document office:mimetype=\"application/vnd.oasis.opendocument.text\" ", 1);
            std::fs::write(&r, flat).unwrap();
        } else {
            b.app.convert_to(&r).unwrap();
        }
        let mut o = Bench::new();
        open(&mut o, &r);
        o.app.make(Action::ExportPdf);
        if name == "plain.odt" {
            assert!(!super::extras::file_has_forms(&r) && !dialog(&o).forms);
            continue;
        }
        until(&mut o, |a| a.imp.dialog.as_ref().is_some_and(|d| d.panes[0].1.contains(&Row::Forms)));
        let output = d.join("f.pdf");
        let Some(WindowCommand::SaveAs { id, .. }) = key(&mut o, Key::Enter, false, None) else { panic!("asks for the file") };
        o.app.handle_event(Event::Save(id, Some(output.clone())));
        until(&mut o, |a| a.tabs[0].conversion.is_none());
        let t = String::from_utf8_lossy(&std::fs::read(&output).unwrap()).into_owned();
        let fields = |t: &str| ["/FT/Tx", "/FT/Btn", "/FT/Ch"].map(|k| t.matches(k).count());
        assert!(t.contains("/AcroForm") && !fields(&t).contains(&0), "{name}");
        // From the command line, the same ones.
        crate::convert(&r, &output, false).unwrap();
        assert_eq!(fields(&String::from_utf8_lossy(&std::fs::read(&output).unwrap())), fields(&t), "{name}");
    }
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn text_document_as_epub() {
    let d = dir("epub");
    let r = d.join("f.docx");
    std::fs::write(&r, form_docx()).unwrap();
    let mut b = Bench::new();
    open(&mut b, &r);
    let out = d.join("f.epub");
    assert!(b.app.convert_to(&out).unwrap().is_empty());
    let bytes = std::fs::read(&out).unwrap();
    assert_eq!(&bytes[30..58], b"mimetypeapplication/epub+zip");
    let mut q = ooxml::Package::open(&out).unwrap();
    let c = String::from_utf8(q.part("EPUB/chapter0001.xhtml").unwrap()).unwrap();
    assert!(c.contains("<h1") && c.contains("Solicitud") && c.contains("Ana"), "{c}");
    assert!(q.part("EPUB/nav.xhtml").is_ok() && q.part("EPUB/package.opf").is_ok());
    // The document stays the one it was.
    assert_eq!(b.app.tabs[0].path, r);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_wide_sheet_is_fitted_from_the_dialog() {
    let (cups, prog) = fake_programs("ancha", "", "");
    let mut b = Bench::new();
    b.app.imp.programs = prog;
    b.app.make(Action::New);
    let cells = (0..30).flat_map(|c| (0..70).map(move |f| (f, c, "1234".to_string()))).collect();
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, cells)).unwrap();
    b.app.make(Action::Print);
    let pages = |b: &mut Bench| {
        until(b, |a| a.imp.dialog.as_ref().is_some_and(|d| d.font.is_some()));
        dialog(b).paper_sheets()
    };
    let all = pages(&mut b);
    assert!(all > 4, "{all}");
    // Sideways, the cells are shared out again and not only turned.
    go_to(&mut b, Row::Orientation);
    key(&mut b, Key::Right, false, None);
    let sideways = pages(&mut b);
    assert!(dialog(&b).landscape && !dialog(&b).paper_layout().forced, "{sideways}");
    go_to(&mut b, Row::Fit);
    key(&mut b, Key::Right, false, None);
    assert!(pages(&mut b) < sideways);
    key(&mut b, Key::Right, false, None);
    assert_eq!(pages(&mut b), 1);
    // Only for this time.
    key(&mut b, Key::Esc, false, None);
    let v = b.app.sheet_view().unwrap();
    let p = &v.workbook.sheets[0].print;
    assert!(p.fit.is_none() && p.paper.0 < p.paper.1);
    let _ = std::fs::remove_dir_all(cups);
}

/// The whole workbook showed the scale of its first sheet.
#[test]
fn the_scale_of_each_sheet() {
    let d = dir("escalas");
    let r = d.join("l.xlsx");
    let mut q = ooxml::Package::from_bytes(workbook(2)).unwrap();
    let s = String::from_utf8(q.part("xl/worksheets/s1.xml").unwrap()).unwrap().replace("</worksheet>", r#"<pageSetup scale="50"/></worksheet>"#);
    q.set("xl/worksheets/s1.xml", s.into_bytes());
    std::fs::write(&r, q.write().unwrap()).unwrap();
    let (cups, prog) = fake_programs("escalas-lp", "", "");
    let mut b = Bench::new();
    open(&mut b, &r);
    b.app.imp.programs = prog;
    b.app.make(Action::Print);
    let scale = |b: &mut Bench, what: u8| {
        b.app.imp.dialog.as_mut().unwrap().what = what;
        let (v, i) = dialog(b).options(Row::Fit).unwrap();
        v[i].clone()
    };
    assert_eq!(scale(&mut b, 0), "Tamaño real");
    assert_eq!(scale(&mut b, 2), "La de cada hoja");
    // One for all of them.
    b.app.imp.dialog.as_mut().unwrap().lay_out(Row::Fit, 1);
    assert_eq!(scale(&mut b, 2), "Ajustar las columnas a una página");
    let _ = (std::fs::remove_dir_all(cups), std::fs::remove_dir_all(d));
}

#[test]
fn a_drawing_on_several_sheets() {
    let mut b = Bench::new();
    b.app.new_drawing();
    b.paint();
    let (cups, prog) = fake_programs("poster-lp", "Laser\\n", "Laser");
    b.app.imp.programs = prog;
    b.app.make(Action::Print);
    until(&mut b, |a| a.imp.dialog.as_ref().is_some_and(|d| d.printers.is_some()));
    assert_eq!(dialog(&b).paper_sheets(), 1);
    go_to(&mut b, Row::PerSheet);
    key(&mut b, Key::Right, false, None);
    go_to(&mut b, Row::Poster);
    assert!(!dialog(&b).rows.contains(&Row::Overlap));
    key(&mut b, Key::Right, false, None);
    key(&mut b, Key::Right, false, None);
    // Two across and two down, with the row of the overlap just below.
    let d = dialog(&b);
    assert_eq!((d.poster.map(|p| (p.wide, p.marks)), d.per_sheet, d.paper_sheets(), d.row()), (Some((2, true)), 1, 4, Row::Poster));
    b.paint();
    key(&mut b, Key::Down, false, None);
    assert_eq!(dialog(&b).row(), Row::Overlap);
    key(&mut b, Key::Char(' '), false, Some(" "));
    key(&mut b, Key::Right, false, None);
    assert_eq!(dialog(&b).poster.map(|p| (p.overlap, p.marks)), Some((15, false)));
    b.paint();
    key(&mut b, Key::Enter, false, None);
    until(&mut b, |a| a.tabs[0].conversion.is_none());
    assert_eq!(pdf_pages(&std::fs::read(cups.join("ultimo.pdf")).unwrap()), 4);
    // Several pages per sheet take it away.
    b.app.make(Action::Print);
    go_to(&mut b, Row::Poster);
    key(&mut b, Key::Right, false, None);
    go_to(&mut b, Row::PerSheet);
    key(&mut b, Key::Right, false, None);
    assert!(dialog(&b).poster.is_none() && !dialog(&b).rows.contains(&Row::Overlap));
    key(&mut b, Key::Esc, false, None);
    let _ = std::fs::remove_dir_all(cups);
}

/// Texts and slides have a scale too, that goes away with several pages on a sheet.
#[test]
fn a_page_at_a_scale() {
    for make in [App::new_document as fn(&mut App), App::new_presentation, App::new_drawing, App::new_workbook] {
        let mut b = Bench::new();
        make(&mut b.app);
        b.key(Key::Char('a'), false);
        b.paint();
        let (cups, prog) = fake_programs("scale-lp", "Laser\\n", "Laser");
        b.app.imp.programs = prog;
        b.app.make(Action::Print);
        let d = b.app.imp.dialog.as_mut().unwrap();
        let sheet = d.class == Class::Sheet;
        let (all, now) = d.options(Row::Fit).unwrap();
        assert!(now == 0 && all.iter().any(|s| s == "141 %"), "{all:?}");
        let at = all.iter().position(|s| s == "50 %").unwrap();
        assert!(d.set(Row::Fit, at));
        assert_eq!(d.options(Row::Fit).unwrap().1, at);
        assert_eq!(d.paper_layout().scale, if sheet { 0 } else { 50 });
        d.set(Row::PerSheet, 1);
        assert_eq!(d.options(Row::Fit).unwrap().1, if sheet { at } else { 0 });
        d.set(Row::Fit, 1);
        assert_eq!(d.per_sheet, if sheet { 2 } else { 1 });
        let _ = std::fs::remove_dir_all(cups);
    }
}

/// Going fast through the sheets, the thread does not paint those that nobody sees any more.
#[test]
fn the_sheets_gone_by_are_not_painted() {
    let seen = Seen::default();
    seen.set(4, 9);
    assert_eq!((0..12).filter(|i| seen.has(*i)).collect::<Vec<_>>(), [4, 5, 6, 7, 8, 9]);
    let d = dir("gone-by");
    let r = d.join("t.docx");
    std::fs::write(&r, super::super::outline::tests::docx()).unwrap();
    let (_, prog) = fake_programs("gone-by-lp", "Laser\\n", "Laser");
    let mut b = Bench::new();
    b.app.imp.programs = prog;
    open(&mut b, &r);
    b.app.make(Action::Print);
    until(&mut b, |a| a.imp.dialog.as_ref().is_some_and(|d| d.finished.len() == 1));
    // What was asked for and is not in view is forgotten, to ask for it again when it is.
    let d = b.app.imp.dialog.as_mut().unwrap();
    d.requested.insert((40, (10, 10)));
    d.show(0, 0);
    assert!(d.requested.iter().all(|x| x.0 == 0));
}

#[test]
fn the_preview_can_be_read_and_every_option_reached() {
    let d = dir("reading");
    let r = d.join("t.docx");
    std::fs::write(&r, super::super::outline::tests::docx()).unwrap();
    let (cups, prog) = fake_programs("reading-lp", "Laser\\n", "Laser");
    let mut b = Bench::new();
    b.app.imp.programs = prog;
    open(&mut b, &r);
    b.app.make(Action::Print);
    until(&mut b, |a| a.imp.dialog.as_ref().is_some_and(|d| d.printers.is_some() && d.finished.len() == 1));
    // One sheet, larger than the small ones, and the others with the keyboard, the wheel or the buttons.
    let [x, y, w, h] = dialog(&b).seen;
    assert!(h > SIDE * 2., "{h}");
    key(&mut b, Key::PageDown, false, None);
    key(&mut b, Key::PageDown, false, None);
    assert_eq!(dialog(&b).sheet, 1, "there are two");
    b.app.move_to(x + w / 2., y + h / 2.);
    b.app.wheel(0., -100., Mods::default());
    assert_eq!(dialog(&b).sheet, 0);
    b.paint();
    // From near, around the point that was clicked, and whole again.
    b.app.move_to(x + w * 0.25, y + h * 0.75);
    press(&mut b, Action::PrintDialog(Press::Nearer));
    b.paint();
    let near = dialog(&b).near.unwrap();
    assert!((near.0 - 0.25).abs() < 0.05 && (near.1 - 0.75).abs() < 0.05, "{near:?}");
    assert!(dialog(&b).seen[3] > h * 1.4);
    press(&mut b, Action::PrintDialog(Press::Nearer));
    b.paint();
    assert_eq!(dialog(&b).seen[3], h);
    // From the small ones to one.
    press(&mut b, Action::PrintDialog(Press::Many));
    b.paint();
    press(&mut b, Action::PrintDialog(Press::Sheet(1)));
    assert_eq!((dialog(&b).many, dialog(&b).sheet), (false, 1));
    // Not all the options fit in a low window: the wheel brings the last one, and the keyboard its own.
    let low = |b: &mut Bench| b.app.paint(&mut vec![0; 900 * 420], 900, 420, 1.);
    low(&mut b);
    let there = |b: &Bench, f: Row| {
        let i = dialog(b).rows.iter().position(|x| *x == f).unwrap() as u8;
        b.app.areas.iter().any(|z| matches!(z.1, Action::PrintDialog(Press::Choice(k, _) | Press::Toggle(k) | Press::Step(k, _)) if k == i))
    };
    assert!(there(&b, Row::Copies) && !there(&b, Row::Grey));
    b.app.move_to(80., 200.);
    for _ in 0..20 {
        b.app.wheel(0., 50., Mods::default());
    }
    low(&mut b);
    assert!(!there(&b, Row::Copies) && there(&b, Row::Grey));
    go_to(&mut b, Row::Copies);
    low(&mut b);
    assert!(there(&b, Row::Copies));
    let _ = std::fs::remove_dir_all(cups);
    let _ = std::fs::remove_dir_all(d);
}
