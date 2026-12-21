//! Plain text, Markdown, web pages and values separated by tabs: opened, edited and saved in place.
use super::tests::Bench;
use super::*;

/// Opens a file, types at the start of its text and saves it. Returns the note of the tab.
fn type_and_save(dir: &Path, name: &str, content: &[u8]) -> (Bench, PathBuf, String) {
    let p = dir.join(name);
    std::fs::write(&p, content).unwrap();
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    assert!(matches!(b.app.view(), Some(View::Word(_))), "{name}");
    let c = b.app.content;
    b.click(c[0] + c[2] / 2., c[1] + 200.);
    b.app.key(Key::Home, Mods { ctrl: true, ..Default::default() }, None);
    b.app.key(Key::Char('x'), Mods::default(), Some("Hi "));
    b.paint();
    assert!(b.app.tabs[0].is_modified(), "{:?}", b.app.tabs[0].note);
    b.app.make(Action::Save);
    assert!(!b.app.tabs[0].is_modified(), "{:?}", b.app.tabs[0].note);
    assert_eq!(b.app.tabs[0].path, p);
    let note = b.app.tabs[0].note.clone().unwrap_or_default();
    (b, p, note)
}

#[test]
fn text_files_are_saved_in_place() {
    let dir = testdir::TempDir::new("plain");
    let (_, p, note) = type_and_save(&dir, "a.txt", b"uno\r\ndos \xF1\r\n");
    assert_eq!(std::fs::read(&p).unwrap(), b"Hi uno\r\ndos \xF1\r\n");
    assert_eq!(note, "Guardado");
    let (mut b, p, _) = type_and_save(&dir, "a.md", b"# One\n\n- a\n- **b**\n");
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "# Hi One\n\n- a\n- **b**\n");
    // Save As proposes the same format, and it can also go to DOCX.
    let id = b.app.tabs[0].id;
    let Some(WindowCommand::SaveAs { name, .. }) = b.app.make(Action::SaveAs) else { panic!() };
    assert_eq!(name, "a.md");
    let docx = dir.join("a.docx");
    b.app.handle_event(Event::Save(id, Some(docx.clone())));
    assert!(document::Document::open(&docx).is_ok() && b.app.tabs[0].path == docx);
    // Another plain format is a copy: the document goes on where it was.
    b.app.handle_event(Event::Save(id, Some(dir.join("b.md"))));
    assert_eq!(std::fs::read_to_string(dir.join("b.md")).unwrap(), "# Hi One\n\n- a\n- **b**\n");
    assert!(b.app.tabs[0].path == docx);
    let (_, p, note) = type_and_save(&dir, "a.html", b"<html><head><title>t</title></head><body><p id=\"x\">One</p></body></html>");
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "<html><head><title>t</title></head><body>\n<p>Hi One</p>\n</body></html>");
    assert!(note.contains("identificadores"), "{note}");
}

#[test]
fn a_deleted_text_file_is_written_again_as_text() {
    let dir = testdir::TempDir::new("plain-gone");
    let (mut b, p, _) = type_and_save(&dir, "a.txt", b"one\n");
    b.app.key(Key::Char('x'), Mods::default(), Some("x"));
    std::fs::remove_file(&p).unwrap();
    b.app.make(Action::Save);
    b.app.reply(Action::Overwrite);
    assert_eq!(std::fs::read(&p).unwrap(), b"Hi xone\n", "{:?}", b.app.tabs[0].note);
}

#[test]
fn a_document_with_the_name_of_a_text() {
    let dir = testdir::TempDir::new("plain-other");
    let p = dir.join("a.txt");
    std::fs::write(&p, document::edit::Editor::blank().bytes().unwrap()).unwrap();
    assert_eq!(crate::formats::plain(&p), None);
    assert_eq!(class(&p), Class::Word);
}

#[test]
fn values_separated_by_tabs() {
    let dir = testdir::TempDir::new("tabs");
    let p = dir.join("a.tab");
    std::fs::write(&p, "a, b\tc;d\n1\t2\n").unwrap();
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    let Some(View::Sheet(v)) = b.app.view() else { panic!() };
    assert_eq!(v.workbook.visible(&v.workbook.sheets[0], 0, 1), "c;d");
    b.app.key(Key::Char('9'), Mods::default(), Some("9"));
    b.app.key(Key::Enter, Mods::default(), None);
    b.app.make(Action::Save);
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "9\tc;d\n1\t2\n", "{:?}", b.app.tabs[0].note);
    // To another kind of file, a copy with the separator of its name.
    let id = b.app.tabs[0].id;
    b.app.handle_event(Event::Save(id, Some(dir.join("b.csv"))));
    let csv = std::fs::read_to_string(dir.join("b.csv")).unwrap();
    assert!(!csv.contains('\t') && csv.contains("9"), "{csv}");
    assert_eq!(b.app.tabs[0].path, p);
}
