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
        self.app.make(Action::All);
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
    // Without a cursor, space and the arrows only move the page; letters are typed where the text begins.
    b.typed(" ");
    b.key(Key::Down, false);
    assert!(!b.app.tabs[0].is_modified() && !b.vw().with_cursor());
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
    b.app.export(d.0.join("c.pdf"));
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
