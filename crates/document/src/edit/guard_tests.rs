//! What each protection lets through.
use super::*;
use ooxml::protection::Allows;

const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";

fn protected(body: &str, attrs: &str) -> Editor {
    let mut q = crate::blank::template();
    let r = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap()).unwrap();
    q.set("word/document.xml", format!("<w:document {NS}><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    q.set("word/settings.xml", format!("<w:settings {NS}><w:zoom w:percent=\"100\"/><w:documentProtection {attrs}/><w:defaultTabStop w:val=\"708\"/></w:settings>").into_bytes());
    if !r.contains("settings.xml") {
        q.set("word/_rels/document.xml.rels", r.replace("</Relationships>", "<Relationship Id=\"rId9\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings\" Target=\"settings.xml\"/></Relationships>").into_bytes());
    }
    Editor::from_package(q).unwrap()
}
const BODY: &str = "<w:p><w:r><w:t>uno dos tres</w:t></w:r></w:p><w:p><w:del w:id=\"7\" w:author=\"Ana\"><w:r><w:delText>quita</w:delText></w:r></w:del><w:r><w:t>fin</w:t></w:r></w:p>";
fn text(e: &Editor) -> String {
    e.paragraph(e.start().p).unwrap().text()
}
fn settings(e: &mut Editor) -> String {
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    String::from_utf8(q.part("word/settings.xml").unwrap()).unwrap()
}

/// A change that says that it is not tracked.
fn untracked(e: &mut Editor, s: Selection) -> R<Selection> {
    e.step(s, false, |e| {
        e.not_recorded();
        Ok(s)
    })
}

#[test]
fn read_only_lets_nothing_through() {
    let mut e = protected(BODY, "w:edit=\"readOnly\" w:enforcement=\"1\"");
    let s = (e.start(), e.start());
    assert!(e.write(s, "x", &[]).is_err() && e.set_comment(s, "nota").is_err() && e.resolve_all_changes(s, true).is_err());
    assert!(e.set_hyphenation(s, true).is_err() && e.section_break(s).is_err() && e.delete(s).is_err());
    assert_eq!((text(&e).as_str(), e.is_modified()), ("uno dos tres", false));
    // It is saved as it was.
    assert!(settings(&mut e).contains("w:edit=\"readOnly\""));
    e.unprotect(s, "").unwrap();
    assert!(e.is_modified() && e.protection().is_none() && e.undo(false).is_none());
    e.write(s, "x", &[]).unwrap();
    assert!(!settings(&mut e).contains("documentProtection"));
    assert_eq!(text(&e), "xuno dos tres");
}

#[test]
fn only_comments() {
    let mut e = protected(BODY, "w:edit=\"comments\" w:enforcement=\"1\"");
    let p = e.start().p;
    let s = (TextPos { p, i: 0 }, TextPos { p, i: 3 });
    assert!(e.write(s, "x", &[]).is_err());
    e.set_comment(s, "nota").unwrap();
    e.reply(s, 0, "otra").unwrap();
    e.edit_comment(s, 0, "nota 2").unwrap();
    assert_eq!((e.doc.comments.len(), text(&e).as_str()), (2, "uno dos tres"));
    assert!(e.write(s, "x", &[]).is_err());
    e.undo(false).unwrap();
    assert_eq!(e.doc.comments[0].text, "nota");
    assert_eq!(Editor::new(e.bytes().unwrap()).unwrap().doc.comments.len(), 2);
}

#[test]
fn only_tracked_changes() {
    let mut e = protected(BODY, "w:edit=\"trackedChanges\" w:enforcement=\"1\"");
    assert!(e.doc.track_changes && e.tracking_is_fixed() && !e.is_modified());
    let s = (e.start(), e.start());
    let d = e.write(s, "x", &[]).unwrap();
    assert_eq!(e.list_changes().len(), 2);
    for r in [e.decide(d, true), e.resolve_all_changes(d, false)] {
        assert!(r.unwrap_err().contains("aceptar"));
    }
    let v = e.list_changes();
    assert!(e.resolve_changes(d, &v, true).is_err());
    e.set_comment(d, "nota").unwrap();
    // What is not tracked, and the ones told before are still told.
    let n = e.version();
    assert!(untracked(&mut e, d).unwrap_err().contains("registra"));
    assert_eq!(e.version(), n);
    e.unprotect(d, "").unwrap();
    untracked(&mut e, d).unwrap();
    e.resolve_all_changes(d, true).unwrap();
    assert_eq!(text(&e), "xuno dos tres");
}

#[test]
fn a_password_is_asked_for_and_never_passed_over() {
    let mut e = protected("<w:p><w:r><w:t>uno</w:t></w:r></w:p>", "w:edit=\"none\"");
    let s = (e.start(), e.start());
    e.write(s, "a", &[]).unwrap();
    e.protect(s, Allows::Nothing, "Llave 1").unwrap();
    // Undoing does not lift it.
    assert!(e.undo(false).is_none() && e.protect(s, Allows::Comments, "").is_err() && e.write(s, "b", &[]).is_err());
    let x = settings(&mut e);
    let at = |t: &str| x.find(t).unwrap_or_else(|| panic!("{t}: {x}"));
    assert!(at("w:zoom") < at("w:documentProtection") && at("w:documentProtection") < at("w:defaultTabStop") && x.contains("w:cryptAlgorithmSid=\"14\"") && !x.contains("Llave"));
    let mut e = Editor::new(e.bytes().unwrap()).unwrap();
    let s = (e.start(), e.start());
    assert!(e.protection().unwrap().has_password());
    assert!(e.unprotect(s, "").is_err() && e.unprotect(s, "llave 1").is_err() && e.write(s, "b", &[]).is_err());
    e.unprotect(s, "Llave 1").unwrap();
    e.write(s, "b", &[]).unwrap();
    // One that cannot be checked stays.
    let mut e = protected(BODY, "w:edit=\"readOnly\" w:enforcement=\"1\" w:hash=\"AAAA\" w:cryptAlgorithmSid=\"77\"");
    assert!(e.unprotect(s, "").unwrap_err().contains("tipo") && e.protection().is_some());
}

#[test]
fn a_form_is_protected_like_the_rest() {
    let mut e = protected("<w:p><w:sdt><w:sdtPr><w:text/></w:sdtPr><w:sdtContent><w:r><w:t>uno</w:t></w:r></w:sdtContent></w:sdt></w:p>", "w:edit=\"readOnly\" w:enforcement=\"1\"");
    let s = (e.start(), e.start());
    // The fields are as the rest of the text.
    assert!(e.write((TextPos { i: 1, ..s.0 }, TextPos { i: 1, ..s.0 }), "x", &[]).is_err());
    e.unprotect(s, "").unwrap();
    e.protect(s, Allows::Forms, "").unwrap();
    assert!(e.forms_only());
    e.write((TextPos { i: 1, ..s.0 }, TextPos { i: 1, ..s.0 }), "x", &[]).unwrap();
    assert_eq!(text(&e), "uxno");
}

/// What is moved away is struck out, as what is deleted, though its text has the name of any other.
#[test]
fn moved_text_is_seen_struck() {
    let e = protected("<w:p><w:r><w:t>a</w:t></w:r><w:moveFrom w:id=\"1\" w:author=\"A\"><w:r><w:t>b</w:t></w:r></w:moveFrom><w:moveTo w:id=\"2\" w:author=\"A\"><w:r><w:t>c</w:t></w:r></w:moveTo></w:p>", "");
    let p = e.paragraph(e.start().p).unwrap();
    let v: Vec<_> = p.chunks.iter().map(|r| (matches!(&r.content, RunContent::Text(t) if &**t == "b"), r.prop.change.as_ref().map(|c| c.kind))).collect();
    assert!(v.iter().any(|x| x.0 && x.1 == Some(crate::RevisionKind::Deleted)), "{v:?}");
}

/// A place that is no longer between two letters does not stop anything, whichever the way and by words too.
#[test]
fn from_the_middle_of_a_letter() {
    let t = "a\u{fc}b \u{6f22}\u{5b57} \u{1f642}";
    for i in 0..=t.len() {
        for (d, word) in [(1, false), (-1, false), (1, true), (-1, true)] {
            assert!(t.is_char_boundary(skip(t, i, d, word)), "{i} {d} {word}");
        }
    }
    assert_eq!((skip(t, 2, 1, false), skip(t, 2, -1, false)), (3, 0));
}
