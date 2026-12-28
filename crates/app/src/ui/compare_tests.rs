//! Compare and combine from the menu to the page.
use super::compare::Message;
use super::tests::Bench;
use super::writer::Extra;
use super::*;
use document::compare::Task;
use document::edit::Editor;

fn docx(lines: &[&str]) -> Editor {
    let mut e = Editor::blank();
    let mut s = (e.start(), e.start());
    for (i, l) in lines.iter().enumerate() {
        if i > 0 {
            s = e.split(s).unwrap();
        }
        s = e.write(s, l, &[]).unwrap();
    }
    e
}
fn text(b: &Bench) -> Vec<String> {
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    let mut t = vec![];
    document::paragraphs(&v.editor().unwrap().doc.sections[0].blocks, &mut |p| t.push(p.text()));
    t
}
fn choose(b: &mut Bench, task: Task, path: &Path) {
    b.app.make(Action::Writer(Extra::ReviewMenu));
    let Some(WindowCommand::Compare { id, task, .. }) = b.app.make(Action::Writer(Extra::Compare(task))) else { panic!("asks for a file") };
    b.app.handle_event(Event::Compare(Message::Chosen(id, task, path.to_path_buf())));
    b.wait();
}

#[test]
fn compare_with_other_formats() {
    let dir = testdir::TempDir::new("compare");
    std::fs::create_dir_all(&*dir).unwrap();
    let old = docx(&["Primera línea", "Se va", "Tercera línea"]).bytes().unwrap();
    let new = docx(&["Primera línea nueva", "Tercera línea"]).bytes().unwrap();
    let odt = odf::text::from_docx(&old).unwrap().bytes;
    let rtf = "{\\rtf1\\ansi Primera l\\'ednea\\par Se va\\par Tercera l\\'ednea\\par}".as_bytes().to_vec();
    for (name, data) in [("v.docx", old.clone()), ("v.odt", odt), ("v.rtf", rtf)] {
        let r = dir.join(name);
        std::fs::write(&r, data).unwrap();
        let mut b = Bench::new();
        b.open("new.docx", &new);
        // The file of the tab must still be there to edit it.
        let own = dir.join("new.docx");
        std::fs::write(&own, &new).unwrap();
        b.app.open(own);
        b.wait();
        choose(&mut b, Task::Compare, &r);
        let note = b.app.tabs[b.app.current].note.clone().unwrap_or_default();
        assert!(note.contains("Inserciones: 1") && note.contains("Eliminaciones: 1"), "{name}: {note}");
        b.app.make(Action::Writer(Extra::DecideAll(false)));
        assert_eq!(text(&b), ["Primera línea", "Se va", "Tercera línea"], "{name}");
        b.app.make(Action::Undo);
        b.app.make(Action::Writer(Extra::DecideAll(true)));
        assert_eq!(text(&b), ["Primera línea nueva", "Tercera línea"], "{name}");
        b.app.make(Action::Undo);
        b.app.make(Action::Undo);
        assert_eq!(text(&b), ["Primera línea nueva", "Tercera línea"], "{name}");
        assert!(!b.app.tabs[b.app.current].is_modified());
    }
    // Not a text document, or not there: it is said, and nothing changes.
    for (name, data) in [("no.csv", Some("a;b")), ("roto.docx", Some("\u{1}\u{2}\u{3}")), ("falta.docx", None)] {
        let r = dir.join(name);
        if let Some(d) = data {
            std::fs::write(&r, d).unwrap();
        }
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        choose(&mut b, Task::Compare, &r);
        assert!(b.app.tabs[0].note.as_deref().unwrap_or("").contains("No se ha podido comparar"), "{name}: {:?}", b.app.tabs[0].note);
        assert!(!b.app.tabs[0].is_modified());
    }
}
#[test]
fn combine_a_review() {
    let dir = testdir::TempDir::new("combine");
    std::fs::create_dir_all(&*dir).unwrap();
    let mut copy = docx(&["Hola mundo"]);
    copy.author = "Eva".into();
    copy.doc.track_changes = true;
    let end = copy.final_();
    copy.write((end, end), " feliz", &[]).unwrap();
    let r = dir.join("review.docx");
    std::fs::write(&r, copy.bytes().unwrap()).unwrap();
    let own = dir.join("own.docx");
    std::fs::write(&own, docx(&["Hola mundo"]).bytes().unwrap()).unwrap();
    let mut b = Bench::new();
    b.app.open(own);
    b.wait();
    choose(&mut b, Task::Combine, &r);
    assert_eq!(text(&b), ["Hola mundo feliz"]);
    b.app.make(Action::Writer(Extra::DecideAll(false)));
    assert_eq!(text(&b), ["Hola mundo"]);
}
#[test]
fn an_odt_keeps_the_text_of_the_changes() {
    let q = |v: &[&str]| ooxml::Package::from_bytes(docx(v).bytes().unwrap()).unwrap();
    let mut e = Editor::new(docx(&["Uno", "Dos nuevo", "Añadido", "Fin"]).bytes().unwrap()).unwrap();
    let s = e.snapshot();
    let c = document::compare::run(s, q(&["Uno", "Dos viejo", "Fin", "Quitado"]), Task::Compare).unwrap();
    let sel = (e.start(), e.start());
    e.apply_patch(sel, c).unwrap();
    let odt = odf::text::from_docx(&e.bytes().unwrap()).unwrap().bytes;
    let back = odf::text::to_docx(&odt).unwrap().bytes;
    for (accept, want) in [(true, vec!["Uno", "Dos nuevo", "Añadido", "Fin"]), (false, vec!["Uno", "Dos viejo", "Fin", "Quitado"])] {
        let mut e = Editor::new(back.clone()).unwrap();
        let sel = (e.start(), e.start());
        e.resolve_all_changes(sel, accept).unwrap();
        let mut t = vec![];
        document::paragraphs(&e.doc.sections[0].blocks, &mut |p| t.push(p.text()));
        t.retain(|x| !x.is_empty());
        assert_eq!(t, want);
    }
}
#[test]
fn insert_a_document() {
    let dir = testdir::TempDir::new("insert-document");
    std::fs::create_dir_all(&*dir).unwrap();
    let r = dir.join("piece.odt");
    std::fs::write(&r, odf::text::from_docx(&docx(&["Dos", "Tres"]).bytes().unwrap()).unwrap().bytes).unwrap();
    let mut b = Bench::new();
    let own = dir.join("new.docx");
    std::fs::write(&own, docx(&["Uno"]).bytes().unwrap()).unwrap();
    b.app.open(own);
    b.wait();
    let _ = b.app.in_word(|v, _| {
        let s = document::edit::TextPos { i: 3, ..v.editor().unwrap().start() };
        v.go_to_pos((s, s));
        Ok(())
    });
    let Some(WindowCommand::Compare { id, task, .. }) = b.app.make(Action::WriterLayout(writer_layout::Am::InsertDocument)) else { panic!("asks for a file") };
    b.app.handle_event(Event::Compare(Message::Chosen(id, task, r)));
    b.wait();
    assert_eq!(text(&b), ["Uno", "Dos", "Tres"]);
    b.app.make(Action::Undo);
    assert_eq!(text(&b), ["Uno"]);
}

/// Somebody else's document, with a thread and a resolved comment, compared with an earlier version.
#[test]
fn comparing_keeps_the_comments() {
    let dir = testdir::TempDir::new("compare-comments");
    std::fs::create_dir_all(&*dir).unwrap();
    let mut e = docx(&["El plazo es de veinte días", "El precio es cerrado"]);
    let first = e.start().p;
    let second = e.neighbor(first, 1).unwrap();
    let on = |p, a, b| (document::edit::TextPos { p, i: a }, document::edit::TextPos { p, i: b });
    e.set_comment(on(first, 3, 8), "¿Desde cuándo?").unwrap();
    e.reply(on(first, 0, 0), 0, "Desde la firma").unwrap();
    e.set_comment(on(second, 3, 9), "Confirmado").unwrap();
    let last = e.doc.comments.iter().position(|c| c.text == "Confirmado").unwrap();
    e.resolve_comment(on(first, 0, 0), last, true).unwrap();
    let old = dir.join("old.docx");
    std::fs::write(&old, docx(&["El plazo es de treinta días", "El precio es cerrado"]).bytes().unwrap()).unwrap();
    let own = dir.join("own.docx");
    std::fs::write(&own, e.bytes().unwrap()).unwrap();
    let mut b = Bench::new();
    b.app.open(own);
    b.wait();
    choose(&mut b, Task::Compare, &old);
    assert_eq!(text(&b)[0].matches("treinta").count(), 1);
    b.app.make(Action::Writer(Extra::DecideAll(true)));
    assert_eq!(text(&b), ["El plazo es de veinte días", "El precio es cerrado"]);
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    let c: Vec<_> = v.editor().unwrap().doc.comments.iter().map(|c| (c.text.clone(), c.parent, c.resolved)).collect();
    assert_eq!(c, e.doc.comments.iter().map(|c| (c.text.clone(), c.parent, c.resolved)).collect::<Vec<_>>());
}

/// A document whose text is all of another program: it is seen, saved in other formats, and made its own.
#[test]
fn what_is_inside_becomes_text() {
    let _ = document::alt_chunk::RTF.set(|b| binary::rtf::to_docx(b).ok().map(|c| c.bytes));
    let dir = testdir::TempDir::new("alt-chunks");
    let mut q = ooxml::Package::from_bytes(docx(&["Uno"]).bytes().unwrap()).unwrap();
    let mut change = |part: &str, f: &dyn Fn(String) -> String| {
        let x = String::from_utf8(q.part(part).unwrap()).unwrap();
        q.set(part, f(x).into_bytes());
    };
    change("word/document.xml", &|x| x.replace("</w:p>", "</w:p><w:altChunk xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:id=\"a\"/>"));
    change("word/_rels/document.xml.rels", &|x| x.replace("</Relationships>", "<Relationship Id=\"a\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/aFChunk\" Target=\"a.rtf\"/></Relationships>"));
    change("[Content_Types].xml", &|x| x.replace("</Types>", "<Default Extension=\"rtf\" ContentType=\"application/rtf\"/></Types>"));
    q.set("word/a.rtf", b"{\\rtf1 {\\b Dos}\\par Tres}".to_vec());
    let own = dir.join("own.docx");
    std::fs::write(&own, q.write().unwrap()).unwrap();
    // In a format that has no such thing, it is text.
    let odt = crate::formats::for_saving(&dir.join("own.odt"), &own, std::fs::read(&own).unwrap()).unwrap().0;
    let content = String::from_utf8(ooxml::Package::from_bytes(odt).unwrap().part("content.xml").unwrap()).unwrap();
    assert!(content.contains("Dos") && content.contains("Tres"), "{content}");
    let mut b = Bench::new();
    b.app.open(own);
    b.wait();
    b.paint();
    b.app.make(Action::WriterLayout(writer_layout::Am::Dissolve));
    let v: Vec<String> = text(&b).into_iter().filter(|s| !s.is_empty()).collect();
    assert_eq!(v, ["Uno", "Dos", "Tres"]);
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    assert!(!v.document().unwrap().alt_chunks);
    b.app.make(Action::Undo);
    assert!(b.app.vw_layout().unwrap().document().unwrap().alt_chunks);
}
