//! ODT documents opened, edited and saved as ODT or DOCX.
use super::tests::Bench;
use super::*;

fn odt(text: &str) -> Vec<u8> {
    let mut e = document::edit::Editor::blank();
    let s = e.start();
    e.write((s, s), text, &[]).unwrap();
    odf::text::from_docx(&e.bytes().unwrap()).unwrap().bytes
}
fn odt_text(p: &Path) -> String {
    let docx = odf::text::to_docx(&std::fs::read(p).unwrap()).unwrap().bytes;
    let f = document::edit::Editor::new(docx).unwrap();
    f.logical(f.start().p)
}

#[test]
fn opens_edits_and_saves_an_odt() {
    let dir = testdir::TempDir::new("odt");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("carta.odt");
    std::fs::write(&p, odt("Hola")).unwrap();
    assert_eq!(class(&p), Class::Word);
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    assert!(matches!(b.app.view(), Some(View::Word(_))));
    let c = b.app.content;
    b.click(c[0] + c[2] / 2., c[1] + 200.);
    b.app.key(Key::End, Mods::default(), None);
    b.app.key(Key::Char('x'), Mods::default(), Some(" y adiós"));
    b.paint();
    assert!(b.app.tabs[0].is_modified());
    // Saving writes ODT to the same file, and F5 reads it again.
    b.app.make(Action::Save);
    assert!(!b.app.tabs[0].is_modified(), "{:?}", b.app.tabs[0].note);
    assert_eq!(odf::kind(&std::fs::read(&p).unwrap()), Some(odf::Kind::Text));
    assert_eq!(odt_text(&p), "Hola y adiós");
    b.app.key(Key::F5, Mods::default(), None);
    b.wait();
    assert!(matches!(b.app.view(), Some(View::Word(_))));
    // Save As proposes .odt and lets you choose .docx.
    let id = b.app.tabs[0].id;
    let Some(WindowCommand::SaveAs { name, .. }) = b.app.make(Action::SaveAs) else { panic!() };
    assert_eq!(name, "carta.odt");
    let docx = dir.join("carta.docx");
    b.app.handle_event(Event::Save(id, Some(docx.clone())));
    let d = document::Document::open(&docx).unwrap();
    assert_eq!(d.sections[0].blocks.len(), 1);
    assert!(b.app.tabs[0].path == docx);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn broken_odt_opens_externally() {
    let mut b = Bench::new();
    let mut q = ooxml::Package::new(&[]);
    q.set("mimetype", b"application/vnd.oasis.opendocument.text".to_vec());
    q.set("content.xml", b"<roto".to_vec());
    b.open("roto.odt", &q.write().unwrap());
    assert!(matches!(b.app.view(), Some(View::Foreign(_))));
}

/// A template and the copy that LibreOffice opens are files for others: nothing in them that is not seen.
#[test]
fn templates_and_copies_do_not_have_charts_as_they_were() {
    use crate::formats::macro_tests::{has, with_chart};
    let dir = testdir::TempDir::new("chart-template");
    for (k, ext) in [(odf::Kind::Text, "odt"), (odf::Kind::Sheet, "ods"), (odf::Kind::Presentation, "odp")] {
        let p = dir.join(format!("a.{ext}"));
        std::fs::write(&p, with_chart(k)).unwrap();
        let mut b = Bench::new();
        b.app.open(p);
        b.wait();
        let (template, ..) = b.app.template_of(0).unwrap();
        let p = &mut b.app.tabs[0];
        assert!(has(&p.bytes().unwrap(), "SECRET"), "{ext}");
        for x in [template, p.bytes_for_others().unwrap()] {
            assert!(has(&x, "Sales") && !has(&x, "SECRET"), "{ext}");
        }
    }
}
