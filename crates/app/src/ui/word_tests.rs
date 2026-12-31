use super::tests::Bench;
use super::*;

impl Bench {
    fn doc() -> Bench {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b
    }
    fn vw(&self) -> &WordView {
        let Some(View::Word(v)) = self.app.view() else { panic!("no es un documento") };
        v
    }
    fn typed(&mut self, s: &str) {
        for c in s.chars() {
            let t = c.to_string();
            let k = match c {
                '\n' => Key::Enter,
                '\t' => Key::Tab,
                c => Key::Char(c.to_lowercase().next().unwrap()),
            };
            self.app.key(k, Mods::default(), Some(&t));
        }
        self.paint();
    }
    fn key_with(&mut self, k: Key, ctrl: bool, shift: bool) -> Option<WindowCommand> {
        let r = self.app.key(k, Mods { ctrl, shift, alt: false }, None);
        self.paint();
        r
    }
    fn text(&mut self) -> String {
        // In a table, first its cell and then the table.
        (0..3).for_each(|_| drop(self.app.make(Action::All)));
        self.vw().copy()
    }
    fn saved(&mut self) -> document::Document {
        let b = self.app.tabs[self.app.current].bytes().unwrap();
        let tmp = testdir::TempDir::new("word-saved");
        let p = tmp.join("saved.docx");
        std::fs::write(&p, b).unwrap();
        let d = document::Document::open(&p).unwrap();
        std::fs::remove_file(p).unwrap();
        d
    }
}

#[test]
fn type_move_and_delete() {
    let mut b = Bench::doc();
    assert!(!b.app.tabs[0].is_modified());
    b.typed("Hola mundo\nSegunda línea");
    assert!(b.app.title().starts_with('•'));
    b.key_with(Key::Up, false, false);
    b.key_with(Key::Home, false, false);
    b.typed("¡");
    b.key_with(Key::End, false, false);
    b.typed("!");
    assert_eq!(b.text(), "¡Hola mundo!\nSegunda línea");
    b.key_with(Key::Home, true, false);
    b.key_with(Key::Right, true, false);
    b.key_with(Key::Right, false, false);
    b.key_with(Key::Delete, true, false);
    assert_eq!(b.text(), "¡Hmundo!\nSegunda línea");
    b.key_with(Key::Char('z'), true, false);
    assert_eq!(b.text(), "¡Hola mundo!\nSegunda línea");
    // With Shift it selects, and whatever is typed replaces it.
    b.key_with(Key::Home, true, false);
    b.key_with(Key::End, false, true);
    b.typed("X");
    assert_eq!(b.text(), "X\nSegunda línea");
    b.key_with(Key::End, true, false);
    b.key_with(Key::Left, true, true);
    let Some(WindowCommand::Copy(s)) = b.key_with(Key::Char('x'), true, false) else { panic!() };
    assert_eq!(s, "línea");
    b.key_with(Key::Home, true, false);
    b.app.paste(&s);
    assert_eq!(b.text(), "líneaX\nSegunda ");
}

/// Bold put off before Enter is off in the next line, and one more Ctrl+Z only takes the line.
#[test]
fn letters_asked_for_before_enter() {
    let mut b = Bench::doc();
    b.action(Action::Bold);
    b.typed("Aviso");
    b.action(Action::Bold);
    b.typed("\nnormal");
    b.action(Action::Italic);
    b.typed("\n");
    assert!(b.vw().appearance().italic);
    b.app.key(Key::Char('z'), Mods { ctrl: true, ..Default::default() }, None);
    b.typed("\ncorriente");
    let d = b.saved();
    let mut v = vec![];
    document::paragraphs(&d.sections[0].blocks, &mut |p| v.push((p.logical(), p.chunks[0].prop.bold, p.chunks[0].prop.italic)));
    assert_eq!(v, [("Aviso".to_string(), true, false), ("normal".into(), false, false), ("corriente".into(), false, false)]);
}
#[test]
fn format_and_lists() {
    let mut b = Bench::doc();
    b.action(Action::Bold);
    b.typed("Fuerte");
    b.action(Action::Bold);
    b.typed(" normal\n");
    b.action(Action::ListText(true));
    b.typed("uno\ndos\n\tnivel");
    let a = b.vw().appearance();
    assert_eq!((a.list, a.bold), (2, false));
    let d = b.saved();
    let mut v = vec![];
    document::paragraphs(&d.sections[0].blocks, &mut |p| v.push((p.mark.as_ref().map(|m| m.text.clone()).unwrap_or_default(), p.logical(), p.chunks[0].prop.bold)));
    assert_eq!(v[0], (String::new(), "Fuerte normal".into(), true));
    assert_eq!(v[1..].iter().map(|x| format!("{}{}", x.0, x.1)).collect::<Vec<_>>(), ["1.uno", "2.dos", "a.nivel"]);
    // The heading style appears in the menu even if the document does not have it.
    b.key_with(Key::Home, true, false);
    b.action(Action::StylesMenu);
    b.action(Action::Style(1));
    assert_eq!(b.vw().appearance().paragraph.as_deref(), Some("Título 1"));
    assert_eq!(b.vw().appearance().size, 18.);
    b.action(Action::HAlign(1));
    assert_eq!(b.vw().appearance().align, 1);
    b.action(Action::Undo);
    b.action(Action::Undo);
    assert_eq!(b.vw().appearance().size, 11.);
}

#[test]
fn tables_image_and_replace() {
    let mut b = Bench::doc();
    b.typed("antes\n");
    b.action(Action::InsertMenu);
    b.action(Action::TableMenu);
    b.action(Action::Table(2, 2));
    b.typed("a\tb\tc\td\te");
    assert_eq!(b.text(), "antes\na\tb\nc\td\ne\t\n");
    b.key_with(Key::Home, true, false);
    b.key_with(Key::Down, false, false);
    b.key_with(Key::Down, false, false);
    b.typed("!");
    assert!(b.vw().in_table() && b.text().contains("!"));
    let mut png = vec![];
    image::RgbImage::from_pixel(8, 4, image::Rgb([9, 9, 9])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let tmp = testdir::TempDir::new("word-image");
    let r = tmp.join("image.png");
    std::fs::write(&r, png).unwrap();
    b.key_with(Key::End, true, false);
    let Some(WindowCommand::Image(id)) = b.app.make(Action::Image) else { panic!() };
    b.app.handle_event(Event::Image(id, r.clone()));
    b.typed("pie antes");
    std::fs::remove_file(r).unwrap();
    let mut im = 0;
    document::paragraphs(&b.saved().sections[0].blocks, &mut |p| im += p.chunks.iter().filter(|t| matches!(t.content, document::RunContent::Object(_))).count());
    assert_eq!(im, 1);
    b.key_with(Key::Char('h'), true, false);
    b.typed("antes\tluego");
    b.action(Action::Replace(false));
    assert_eq!(b.vw().matches.len(), 1);
    b.action(Action::Replace(true));
    let t = b.text();
    assert!(t.starts_with("luego\n") && t.ends_with("pie luego"), "{t:?}");
}

/// After replacing everything or looking for a word, what is typed goes where it is seen.
#[test]
fn a_search_leaves_a_cursor() {
    let mut b = Bench::doc();
    b.typed("one two one\nlast one");
    b.key_with(Key::Char('h'), true, false);
    b.typed("one\tfour");
    b.action(Action::Replace(true));
    b.key(Key::Esc, false);
    b.typed("X");
    let t = b.text();
    assert!(t.starts_with("four two four\n") && t.contains('X'), "{t:?}");
    b.key_with(Key::Char('f'), true, false);
    b.typed("two");
    b.key(Key::Enter, false);
    b.key(Key::Esc, false);
    b.typed("Y");
    assert!(b.text().starts_with("four Y four\n"), "{:?}", b.text());
    // Also without going on to the next one: it was already in sight.
    b.key_with(Key::Home, true, false);
    b.key_with(Key::Char('f'), true, false);
    b.typed("last");
    b.key(Key::Esc, false);
    b.typed("Z");
    assert!(b.text().contains("Z four"), "{:?}", b.text());
}

/// The arrows and the page keys go from page to page, not through the footers and the notes.
#[test]
fn arrows_stay_in_their_text() {
    for page_key in [false, true] {
        let mut b = Bench::doc();
        b.typed("one\ntwo");
        b.action(Action::Writer(writer::Extra::Note(false)));
        b.typed("note");
        b.key(Key::Esc, false);
        b.action(Action::PageBreak);
        b.typed("three");
        b.action(Action::OpenHeaderFooter(true));
        b.app.dialog_action(dialog::Act::Accept);
        assert!(b.app.dialog.is_none());
        b.key_with(Key::Home, true, false);
        for _ in 0..2 {
            b.key_with(if page_key { Key::PageDown } else { Key::Down }, false, false);
        }
        b.typed("X");
        assert!(b.text().contains("Xthree"), "{:?}", b.text());
        b.key_with(Key::Up, false, false);
        let v = b.vw();
        assert!(v.editor().unwrap().in_body(v.current_selection().unwrap().1.p));
    }
}

#[test]
fn edit_an_open_one_and_save_it() {
    let data = document::edit::Editor::blank().bytes().unwrap();
    let tmp = testdir::TempDir::new("word-open");
    let p = tmp.join("open.docx");
    std::fs::write(&p, &data).unwrap();
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    // The cursor is at the start, although there is no editor until it is needed.
    assert!(b.vw().waits() && !b.vw().is_editing());
    b.key(Key::Down, false);
    assert!(!b.app.tabs[0].is_modified() && b.vw().with_cursor());
    b.key(Key::End, true);
    b.typed("no");
    assert!(b.app.tabs[0].is_modified());
    b.key(Key::Char('z'), true);
    assert!(!b.app.tabs[0].is_modified());
    let c = b.app.content;
    b.click(c[0] + c[2] / 2., c[1] + 200.);
    b.typed("Sí, guardado");
    assert!(b.app.tabs[0].is_modified());
    b.key_with(Key::Char('s'), true, false);
    assert!(!b.app.tabs[0].is_modified(), "{:?}", b.app.tabs[0].note);
    assert_eq!(document::Document::open(&p).unwrap().sections.len(), 1);
    let mut f = document::edit::Editor::new(std::fs::read(&p).unwrap()).unwrap();
    assert_eq!(f.logical(f.start().p), "Sí, guardado");
    f.bytes().unwrap();
    // Closing with changes asks first.
    b.typed("!");
    b.key_with(Key::Char('w'), true, false);
    assert!(b.app.prompt.is_some());
    std::fs::remove_file(p).unwrap();
}
#[test]
fn exports_to_pdf() {
    let dir = testdir::TempDir::new("word-pdf");
    std::fs::create_dir_all(&dir).unwrap();
    let mut b = Bench::doc();
    b.typed("Hola");
    b.app.make(Action::New);
    b.paint();
    // An empty workbook is one blank page, as in LibreOffice.
    for i in 0..2 {
        b.app.current = i;
        let id = b.app.tabs[i].id;
        assert!(matches!(b.app.choose_pdf(), Some(WindowCommand::SaveAs { pdf: true, .. })));
        let path = dir.join(format!("{i}.pdf"));
        b.app.handle_event(Event::Save(id, Some(path.clone())));
        let t = std::time::Instant::now();
        while b.app.tabs[i].conversion.is_some() {
            assert!(t.elapsed().as_secs() < 20);
            b.wait_event();
        }
        assert!(std::fs::read(&path).is_ok_and(|x| x.starts_with(b"%PDF-")), "{:?}", b.app.tabs[i].note);
    }
    assert!(b.app.tabs[0].is_modified(), "exportar no es guardar");
    std::fs::remove_dir_all(&dir).unwrap();
}
fn docx(t: &str) -> Vec<u8> {
    let mut e = document::edit::Editor::blank();
    let i = e.start();
    e.write((i, i), t, &[]).unwrap();
    e.bytes().unwrap()
}
struct Folder(PathBuf);
impl Folder {
    fn fresh(n: &str) -> Folder {
        let d = testdir::shared_file(&format!("word-{n}"));
        std::fs::create_dir_all(&d).unwrap();
        Folder(d)
    }
    fn file_with(&self, n: &str, b: &[u8]) -> PathBuf {
        let r = self.0.join(n);
        std::fs::write(&r, b).unwrap();
        r
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
impl Bench {
    fn opened(&mut self, r: &Path) {
        self.app.open(r.to_path_buf());
        self.wait();
        let c = self.app.content;
        self.click(c[0] + c[2] / 2., c[1] + 200.);
    }
}
#[test]
fn prompt_belongs_to_its_tab() {
    let d = Folder::fresh("pregunta");
    let (pa, pb) = (d.file_with("a.docx", &docx("AAA")), d.file_with("b.docx", &docx("BBB")));
    let mut b = Bench::new();
    for r in [&pa, &pb] {
        b.opened(r);
        b.typed("x");
    }
    b.app.request_close(0);
    b.app.handle_event(Event::Open(vec![pb]));
    assert_eq!(b.app.current, 1);
    b.paint();
    b.action(Action::DontSave(After::Close));
    assert_eq!(b.app.tabs.iter().map(|p| (p.title.as_str(), p.is_modified())).collect::<Vec<_>>(), [("b.docx", true)]);
}
#[test]
fn reload_without_losing_typed_text() {
    let d = Folder::fresh("recarga");
    let r = d.file_with("r.docx", &docx("uno"));
    let mut b = Bench::new();
    b.opened(&r);
    d.file_with("r.docx", &docx("dos, de otro programa"));
    b.app.check();
    assert!(b.app.is_loading());
    b.typed("x");
    assert!(!b.app.tabs[0].is_modified() && b.app.tabs[0].note.as_ref().unwrap().contains("Espera"));
    b.wait();
    assert!(b.text().contains("dos, de otro"));
    // The new version cannot be read: it is not overwritten without asking.
    let c = b.app.content;
    b.click(c[0] + c[2] / 2., c[1] + 200.);
    d.file_with("r.docx", b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1 con clave");
    b.app.check();
    b.wait();
    b.app.check();
    assert!(!b.app.is_loading(), "no se reintenta sin parar");
    b.typed("x");
    assert!(b.app.tabs[0].is_modified(), "{:?}", b.app.tabs[0].note);
    b.key_with(Key::Char('s'), true, false);
    assert!(b.app.prompt.as_ref().unwrap().text.contains("Otro programa"));
    assert!(std::fs::read(&r).unwrap().ends_with(b"con clave"));
}
#[test]
fn pdf_and_reload() {
    let d = Folder::fresh("pdf-recarga");
    let r = d.file_with("c.docx", &docx("uno"));
    let mut b = Bench::new();
    b.opened(&r);
    b.app.export(d.0.join("c.pdf"), true);
    b.app.make(Action::Shared(shared::Cmd::File(shared::files::Op::Reload)));
    assert!(b.app.is_loading() && b.app.tabs[0].conversion.is_none());
    b.wait();
    // A name without an extension is a PDF name, not a Word one.
    b.app.make(Action::ExportPdf);
    let Some(WindowCommand::SaveAs { id, .. }) = b.key_with(Key::Enter, false, false) else { panic!() };
    b.app.handle_event(Event::Save(id, Some(d.0.join("salida"))));
    assert_eq!(b.app.tabs[0].path, r);
    assert!(b.app.tabs[0].conversion.is_some() && !d.0.join("salida.docx").exists());
}
#[test]
fn half_typed_cell_is_not_lost() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.typed("=SUMA(");
    assert_eq!(b.app.quit(), None);
    b.app.request_close(0);
    assert!(b.app.tabs.len() == 1 && b.app.is_editing());
    b.app.make(Action::NewDocument);
    assert_eq!(b.app.quit(), None);
    assert!(b.app.is_editing(), "vuelve a la celda");
}
/// An ODT with deleted text that cannot be read is seen and not changed: saving it would lose that text.
#[test]
fn a_text_not_read_whole_is_not_edited() {
    let d = testdir::TempDir::new("unread");
    let path = d.join("a.odt");
    let mut e = document::edit::Editor::blank();
    let s = e.start();
    e.write((s, s), "seen", &[]).unwrap();
    let mut q = ooxml::Package::from_bytes(odf::text::from_docx(&e.bytes().unwrap()).unwrap().bytes).unwrap();
    let x = String::from_utf8(q.part("content.xml").unwrap().to_vec()).unwrap();
    let change = |k: usize| format!("<text:change text:change-id=\"c{k}\"/>");
    let regions: String = (0..12).map(|k| format!("<text:changed-region text:id=\"c{k}\"><text:deletion><text:list><text:list-item><text:p>x{}</text:p></text:list-item></text:list></text:deletion></text:changed-region>", change(k + 1))).collect();
    let x = x.replacen("seen", &format!("seen{}", change(0)), 1).replacen("<office:text>", &format!("<office:text><text:tracked-changes>{regions}</text:tracked-changes>"), 1);
    assert!(x.contains("c11"));
    q.set("content.xml", x.into_bytes());
    std::fs::write(&path, q.write().unwrap()).unwrap();
    let before = std::fs::read(&path).unwrap();
    let mut b = Bench::new();
    b.opened(&path);
    assert!(b.app.tabs[0].warnings.iter().any(|a| a == odf::text::UNREAD), "{:?}", b.app.tabs[0].warnings);
    assert!(b.app.load_word().is_err());
    b.app.make(Action::Save);
    assert_eq!(std::fs::read(&path).unwrap(), before);
}
/// 0.4.3 left the wrapped pictures without a prefix that other programs need.
#[test]
fn saving_mends_a_damaged_document_that_has_not_changed() {
    let d = testdir::TempDir::new("mend");
    let path = d.join("a.docx");
    let mut e = document::edit::Editor::blank();
    let s = e.start();
    e.write((s, s), "I&D", &[]).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap();
    q.set("word/document.xml", x.replace("I&amp;D", "I&D").into_bytes());
    std::fs::write(&path, q.write().unwrap()).unwrap();
    let damaged = std::fs::read(&path).unwrap();
    let mut b = Bench::new();
    b.opened(&path);
    assert_eq!(b.app.tabs[0].warnings, [document::edit::DAMAGED]);
    // Not without the password, if it asks for one.
    b.app.tabs[0].modify.locked = true;
    b.app.make(Action::Save);
    assert_eq!(b.app.tabs[0].note.as_deref(), Some("No hay cambios que guardar"));
    assert_eq!(std::fs::read(&path).unwrap(), damaged);
    b.app.tabs[0].modify.locked = false;
    b.app.make(Action::Save);
    assert!(b.app.tabs[0].warnings.is_empty());
    let saved = std::fs::read(&path).unwrap();
    testdir::package::check("mended", &saved);
    assert_eq!(b.app.tabs[0].note.as_deref(), Some("Guardado"));
    // Once is enough.
    b.app.make(Action::Save);
    assert_eq!(b.app.tabs[0].note.as_deref(), Some("No hay cambios que guardar"));
    assert_eq!(std::fs::read(&path).unwrap(), saved);
}

/// Opens a document with this body, painted once.
fn opened_with(d: &testdir::TempDir, body: &str) -> Bench {
    let mut q = ooxml::Package::from_bytes(document::edit::Editor::blank().bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap();
    let (a, z) = (x.find("<w:body>").unwrap() + 8, x.find("<w:sectPr").unwrap());
    q.set("word/document.xml", format!("{}{body}{}", &x[..a], &x[z..]).into_bytes());
    let path = d.join("opening.docx");
    std::fs::write(&path, q.write().unwrap()).unwrap();
    let mut b = Bench::new();
    b.app.open(path.clone());
    b.wait();
    b
}
fn long(n: usize) -> String {
    (0..n).map(|i| format!("<w:p><w:r><w:t>Line {i}</w:t></w:r></w:p>")).collect()
}

#[test]
fn a_document_just_opened_has_its_cursor_at_the_start() {
    let d = testdir::TempDir::new("word-cursor");
    let first = "<w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val=\"40\"/></w:rPr><w:t>Big title</w:t></w:r></w:p>";
    let body = format!("{first}{}", long(200));
    let mut b = opened_with(&d, &body);
    // The bar says how that paragraph is, the same as once there is an editor.
    let before = b.vw().appearance();
    assert_eq!((before.size, before.bold, before.align, before.paragraph.as_deref()), (20., true, 1, Some("Normal")));
    assert!(b.vw().waits() && !b.vw().is_editing());
    b.key(Key::Right, false);
    assert!(b.vw().is_editing() && !b.vw().waits());
    let after = b.vw().appearance();
    assert_eq!((after.size, after.bold, after.align, &after.paragraph, &after.font), (20., true, 1, &before.paragraph, &before.font));
    let s = b.vw().current_selection().unwrap();
    assert_eq!((s.0 == s.1, s.1.i), (true, 1));
    // Selecting, and to the end, as the first key.
    let mut b = opened_with(&d, &body);
    b.key_with(Key::Right, true, true);
    assert_eq!(b.vw().copy(), "Big ");
    let mut b = opened_with(&d, &body);
    b.key(Key::End, true);
    b.typed("!");
    assert!(b.text().ends_with("Line 199!"));
    // A page down takes the cursor with it.
    let mut b = opened_with(&d, &body);
    b.key(Key::PageDown, false);
    let s = b.vw().current_selection().unwrap().1;
    assert!(b.vw().editor().unwrap().logical(s.p).starts_with("Line"));
    // What is typed first goes there, a space too.
    let mut b = opened_with(&d, &body);
    b.typed(" a");
    assert!(b.text().starts_with(" aBig title"));
    let mut b = opened_with(&d, &body);
    b.key(Key::Delete, false);
    assert!(b.text().starts_with("ig title"));
    // Coming back to a tab does not move its cursor.
    b.key(Key::Right, false);
    let s = b.vw().current_selection();
    b.app.new_document();
    b.app.make(Action::Tab(0));
    assert_eq!(b.vw().current_selection(), s);
    // In a long one only its first pages are laid out for that key.
    for k in [Key::Down, Key::PageDown] {
        let mut b = opened_with(&d, &long(4000));
        b.key(k, false);
        let s = b.vw().current_selection().unwrap().1;
        let line = b.vw().editor().unwrap().logical(s.p);
        assert!(line == "Line 1" || k == Key::PageDown && line.len() == 7, "{line}");
    }
    let mut b = opened_with(&d, &long(4000));
    b.key(Key::End, true);
    let s = b.vw().current_selection().unwrap().1;
    assert_eq!(b.vw().editor().unwrap().logical(s.p), "Line 3999");
}

#[test]
fn the_first_key_after_scrolling_away() {
    let d = testdir::TempDir::new("word-cursor-away");
    // A long one too, which lays out only its first pages for that key.
    for n in [200, 4000] {
        let away = |page: usize| {
            let mut b = opened_with(&d, &long(n));
            if let Some(View::Word(v)) = b.app.tabs.get_mut(0).map(|p| &mut p.view) {
                v.go_to_page(page);
            }
            b.paint();
            assert!(b.vw().bar(true).0 > 1000.);
            b
        };
        // What changes the text does it where the cursor was shown, and there goes the view.
        for (k, first) in [(Key::Char(' '), " Line 0"), (Key::Char('x'), "xLine 0"), (Key::Delete, "ine 0"), (Key::Backspace, "Line 0"), (Key::Tab, "\tLine 0"), (Key::Enter, "")] {
            let mut b = away(3);
            let t = if let Key::Char(c) = k { Some(c.to_string()) } else { None };
            b.app.key(k, Mods::default(), t.as_deref());
            b.paint();
            let e = b.vw().editor().unwrap();
            assert_eq!(e.logical(e.start().p), first, "{k:?} {n}");
            assert!(b.vw().bar(true).0 < 100., "{k:?} {n}: {}", b.vw().bar(true).0);
        }
        // What moves goes on from the first line in sight, which stays there.
        for k in [Key::Down, Key::Right, Key::Up] {
            let mut b = away(3);
            let y = b.vw().bar(true).0;
            b.app.key(k, Mods::default(), None);
            b.paint();
            let s = b.vw().current_selection().unwrap().1;
            let line: usize = b.vw().editor().unwrap().logical(s.p)[5..].parse().unwrap();
            assert!(line > 60 && line < 200, "{k:?}: {line}");
            // The line above is in the page before, past the margins of both.
            assert!((b.vw().bar(true).0 - y).abs() < if k == Key::Up { 250. } else { 60. }, "{k:?}: {y} {}", b.vw().bar(true).0);
        }
    }
}

#[test]
fn the_first_click_after_scrolling_away_is_where_it_was_made() {
    let d = testdir::TempDir::new("word-click-away");
    for n in [200, 4000] {
        // Once, twice (the word) and with the right button.
        for how in 0..3 {
            let mut b = opened_with(&d, &long(n));
            b.app.wheel(0., 2500., Mods::default());
            b.paint();
            let v = b.vw();
            let y = v.bar(true).0;
            assert!(y > 1000. && v.waits());
            // The number of a line in the middle of what is seen.
            let middle = b.app.content[1] + b.app.content[3] / 2.;
            let (at, line) = (0..v.pages.len())
                .flat_map(|i| v.pages[i].texts.iter().filter(|t| t.shape.text.parse::<u32>().is_ok()).map(move |t| (i, t)))
                .map(|(i, t)| ((v.origin(i).0 + (t.x + 4.) * v.k(), v.origin(i).1 + (t.y + t.h / 2.) * v.k()), format!("Line {}", t.shape.text)))
                .min_by(|a, b| (a.0 .1 - middle).abs().total_cmp(&(b.0 .1 - middle).abs()))
                .unwrap();
            if how == 2 {
                b.app.right_click(at.0, at.1);
            } else {
                b.app.press(at.0, at.1, Mods::default(), how + 1);
                b.app.release(at.0, at.1);
            }
            b.paint();
            let v = b.vw();
            assert!((v.bar(true).0 - y).abs() < 1., "{how} {n}: {y} {}", v.bar(true).0);
            let s = v.current_selection().unwrap();
            assert_eq!((v.editor().unwrap().logical(s.1.p), s.0 == s.1), (line, how != 1), "{how} {n}");
        }
    }
}

#[test]
fn the_cursor_of_a_document_that_begins_with_something_else() {
    let d = testdir::TempDir::new("word-cursor-other");
    let at = |b: &Bench| b.vw().current_selection().unwrap().1;
    // An empty paragraph, a table, an index, a break.
    let cell = |t: &str| format!("<w:tc><w:tcPr><w:tcW w:w=\"3000\" w:type=\"dxa\"/></w:tcPr><w:p><w:r><w:t>{t}</w:t></w:r></w:p></w:tc>");
    let table = format!("<w:tbl><w:tblGrid><w:gridCol w:w=\"3000\"/><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr>{}{}</w:tr></w:tbl>", cell("One"), cell("Two"));
    let index = "<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val=\"Table of Contents\"/></w:docPartObj></w:sdtPr><w:sdtContent><w:p><w:r><w:t>Contents</w:t></w:r></w:p></w:sdtContent></w:sdt>";
    let brk = "<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>";
    for start in ["<w:p/>", &table, index, brk, "<w:p><w:r><w:tab/><w:t>Tab</w:t></w:r></w:p>"] {
        let mut b = opened_with(&d, &format!("{start}{}", long(3)));
        assert!(b.vw().waits(), "{start}");
        b.key(Key::Home, false);
        let s = at(&b);
        assert_eq!(s, b.vw().editor().unwrap().start(), "{start}");
        b.key(Key::Down, false);
        assert_ne!(at(&b), s, "{start}");
    }
    // In the first cell.
    let mut b = opened_with(&d, &format!("{table}{}", long(1)));
    b.typed("x");
    assert!(b.text().starts_with("xOne\tTwo"), "{}", b.text());
}

#[test]
fn a_document_only_to_read_scrolls_with_the_keys() {
    let d = testdir::TempDir::new("word-cursor-read");
    let mut b = opened_with(&d, &long(200));
    b.app.tabs[0].modify.locked = true;
    b.paint();
    assert!(!b.vw().waits());
    for k in [Key::Down, Key::PageDown, Key::Char(' ')] {
        let y = b.vw().bar(true).0;
        b.key(k, false);
        assert!(b.vw().bar(true).0 > y && !b.vw().with_cursor() && !b.vw().is_editing());
    }
    // One that says it cannot be changed.
    let mut q = ooxml::Package::from_bytes(std::fs::read(d.join("opening.docx")).unwrap()).unwrap();
    let rels = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap().to_vec()).unwrap();
    let rel = "<Relationship Id=\"rIdS\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings\" Target=\"settings.xml\"/></Relationships>";
    q.set("word/_rels/document.xml.rels", rels.replace("</Relationships>", rel).into_bytes());
    q.set("word/settings.xml", b"<w:settings xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:documentProtection w:edit=\"readOnly\" w:enforcement=\"1\"/></w:settings>".to_vec());
    let path = d.join("protected.docx");
    std::fs::write(&path, q.write().unwrap()).unwrap();
    let mut b = Bench::new();
    b.app.open(path.clone());
    b.wait();
    assert!(!b.vw().waits());
    b.key(Key::Down, false);
    assert!(b.vw().bar(true).0 > 0. && !b.vw().is_editing());
}

/// A document that records its changes says so from the first moment, before anything is typed.
#[test]
fn recording_is_known_on_opening() {
    let d = Folder::fresh("recorded");
    for on in [true, false] {
        let mut e = document::edit::Editor::blank();
        e.doc.track_changes = on;
        let s = (e.start(), e.start());
        e.write(s, "x", &[]).unwrap();
        let r = d.file_with("r.docx", &e.bytes().unwrap());
        let mut b = Bench::new();
        b.app.open(r);
        b.wait();
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        assert!(!v.is_editing() && v.tracks() == on);
    }
}

/// Typed in a field that takes its value from the data of the document, it stops doing it: that is said.
#[test]
fn a_field_that_stops_taking_its_value_is_said() {
    let sdt = |more: &str| format!("<w:p><w:sdt><w:sdtPr><w:alias w:val=\"T\"/>{more}</w:sdtPr><w:sdtContent><w:r><w:t>viejo</w:t></w:r></w:sdtContent></w:sdt></w:p>");
    let d = testdir::TempDir::new("word-bound");
    for (more, told) in [("<w:text/>", false), ("<w:dataBinding w:xpath=\"/a\" w:storeItemID=\"{00000000-0000-0000-0000-000000000001}\"/><w:text/>", true)] {
        let mut b = opened_with(&d, &format!("{}<w:p/>", sdt(more)));
        b.key_with(Key::Home, true, false);
        b.key_with(Key::Right, false, false);
        b.typed("xy");
        let note = b.app.tabs[b.app.current].note.clone().unwrap_or_default();
        assert!(b.text().contains("vxyiejo"), "{}", b.text());
        assert_eq!(note.contains("tomaba su valor"), told, "{note}");
        // Undone, it takes it again.
        b.app.make(Action::Undo);
        assert_eq!(b.app.tabs[b.app.current].note, None);
    }
}
