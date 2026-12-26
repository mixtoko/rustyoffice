//! Documents inside a document.
use crate::edit::*;
use crate::index_tests::part;
use crate::*;

const R: &str = "xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";

/// A document with these parts inside, one after another, between two paragraphs.
fn holding(body: &str, parts: &[(&str, &str, Vec<u8>)]) -> Vec<u8> {
    let mut e = Editor::blank();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    let at = x.find("<w:body>").unwrap() + 8;
    let end = x.rfind("<w:sectPr").unwrap();
    let body = format!("{}{body}{}", &x[..at], &x[end..]);
    q.set("word/document.xml", if body.contains("xmlns:r=") { body } else { body.replacen("<w:document ", &format!("<w:document {R} "), 1) }.into_bytes());
    let rels = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap()).unwrap();
    let types = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
    let (mut new, mut said) = (String::new(), String::new());
    for (i, (name, kind, b)) in parts.iter().enumerate() {
        new += &format!("<Relationship Id=\"alt{i}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/aFChunk\" Target=\"{name}\"/>");
        said += &format!("<Override PartName=\"/word/{name}\" ContentType=\"{kind}\"/>");
        q.set(&format!("word/{name}"), b.clone());
    }
    q.set("word/_rels/document.xml.rels", rels.replace("</Relationships>", &format!("{new}</Relationships>")).into_bytes());
    q.set("[Content_Types].xml", types.replace("</Types>", &format!("{said}</Types>")).into_bytes());
    q.write().unwrap()
}
fn alt(i: usize) -> String {
    format!("<w:altChunk r:id=\"alt{i}\"/>")
}
fn p(t: &str) -> String {
    format!("<w:p><w:r><w:t xml:space=\"preserve\">{t}</w:t></w:r></w:p>")
}
fn texts(d: &Document) -> Vec<String> {
    let mut v = vec![];
    all_paragraphs(d, &mut |p| v.push(p.text()));
    v
}
fn open(b: &[u8]) -> Document {
    Document::from_package(&mut ooxml::Package::from_bytes(b.to_vec()).unwrap()).unwrap()
}

const PAGE: &[u8] = b"<html><head><title>no</title></head><body><h1>Title</h1><p>one <b>two</b></p><ul><li>item</li></ul><table><tr><td>cell</td></tr></table></body></html>";

#[test]
fn they_are_seen_in_their_place_and_stay_as_they_were() {
    let mail = b"MIME-Version: 1.0\r\nContent-Type: multipart/related;\r\n boundary=\"=_x\"\r\n\r\n--=_x\r\nContent-Type: image/png\r\n\r\nzz\r\n--=_x\r\nContent-Type: text/html; charset=\"utf-8\"\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n<html><p>caf=C3=A9 lon=\r\ng</p></html>\r\n--=_x--";
    let b = holding(&format!("{}{}{}{}{}", p("before"), alt(0), alt(1), alt(2), p("after")), &[("a.html", "text/html", PAGE.to_vec()), ("b.txt", "text/plain", b"plain\r\nlines".to_vec()), ("c.mht", "message/rfc822", mail.to_vec())]);
    let d = open(&b);
    let v = texts(&d);
    let seen: Vec<&str> = v.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    assert_eq!(seen, ["before", "Title", "one two", "item", "cell", "plain", "lines", "caf\u{e9} long", "after"]);
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
    // Only what is of the document is written in, and saving keeps the others.
    let mut own = vec![];
    let mut e = Editor::new(b).unwrap();
    all_paragraphs(&e.doc, &mut |p| {
        if p.id != 0 {
            own.push(p.text());
        }
        assert!(p.id != 0 || p.fonts.iter().all(|f| f.id == 0 && f.form == 0));
    });
    assert_eq!(own, ["before", "after"]);
    let at = TextPos { i: 6, ..e.start() };
    e.write((at, at), "!", &[]).unwrap();
    e.split((TextPos { i: 7, ..at }, TextPos { i: 7, ..at })).unwrap();
    assert_eq!(texts(&e.doc).iter().filter(|s| !s.is_empty()).count(), v.iter().filter(|s| !s.is_empty()).count(), "{:?}", texts(&e.doc));
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("<w:altChunk r:id=\"alt0\"/>") && x.contains("before!"), "{x}");
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    assert_eq!(q.part("word/a.html").unwrap(), PAGE);
    // Deleted with what is around it, it goes from the file too; undone, it is back.
    let s = (e.start(), e.final_());
    e.delete(s).unwrap();
    assert!(!part(&mut e, "word/document.xml").contains("altChunk") && !ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap().exists("word/a.html"));
    e.undo(false).unwrap();
    assert!(e.doc.alt_chunks && ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap().exists("word/a.html"));
}

#[test]
fn a_document_brings_its_look_and_its_notes() {
    let mut other = Editor::blank();
    let s = (other.start(), other.start());
    let s = other.write(s, "inside", &[]).unwrap();
    other.insert_note(s, false).unwrap();
    let first = (TextPos { i: 0, ..s.0 }, TextPos { i: 3, ..s.0 });
    other.format_value(first, &[CharFormat::Size(31.)]).unwrap();
    let mut host = Editor::blank();
    let s = host.write((host.start(), host.start()), "host", &[]).unwrap();
    host.insert_note(s, false).unwrap();
    let body = part(&mut host, "word/document.xml");
    let own = body[body.find("<w:body>").unwrap() + 8..body.rfind("<w:sectPr").unwrap()].to_string();
    // The notes of both go on in order.
    let mut q = ooxml::Package::from_bytes(holding(&format!("{}{own}", alt(0)), &[("x.docx", "application/vnd.openxmlformats-officedocument.wordprocessingml.document", other.bytes().unwrap())])).unwrap();
    let mut from = ooxml::Package::from_bytes(host.bytes().unwrap()).unwrap();
    for n in ["word/footnotes.xml", "word/styles.xml", "[Content_Types].xml"] {
        q.set(n, from.part(n).unwrap());
    }
    let rel = "<Relationship Id=\"n\" Type=\"x/footnotes\" Target=\"footnotes.xml\"/></Relationships>";
    let rels = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap()).unwrap();
    q.set("word/_rels/document.xml.rels", rels.replace("</Relationships>", rel).into_bytes());
    let d = open(&q.write().unwrap());
    let mut notes = vec![];
    let mut big = false;
    all_paragraphs(&d, &mut |p| {
        for c in &p.chunks {
            big |= c.prop.size == 31.;
            if let RunContent::Note(i) = c.content {
                notes.push(d.notes[i].mark.clone());
            }
        }
    });
    assert!(big);
    assert_eq!(notes, ["1", "2"]);
}

#[test]
fn one_inside_another_ends_somewhere() {
    // Five, one inside another: those that are too deep are not seen, and it is said.
    let mut b = holding(&p("deep"), &[]);
    for i in 0..5 {
        b = holding(&format!("{}{}", p(&format!("level {i}")), alt(0)), &[("x.docx", "application/x", b)]);
    }
    let d = open(&b);
    let v: Vec<String> = texts(&d).into_iter().filter(|s| !s.is_empty()).collect();
    assert_eq!(v, ["level 4", "level 3", "level 2", "level 1"]);
    assert_eq!(d.warnings, ["contenido incrustado no visible"]);
    // The same one, many times in each of them.
    let one = |b: Vec<u8>| holding(&alt(0).repeat(150), &[("x.docx", "application/x", b)]);
    let t = testdir::CpuTimer::start();
    assert!(open(&one(one(one(holding(&p("x"), &[]))))).sections.len() == 1);
    assert!(t.elapsed().as_secs() < 20);
    // Damaged, unknown, empty, of nobody or from outside.
    let bad: [(&str, &str, Vec<u8>); 6] = [("a", "text/html", vec![]), ("b", "x", b"PK\x03\x04zz".to_vec()), ("c", "message/rfc822", b"Content-Type: multipart/x; boundary=\"\"\n\n--".to_vec()), ("d", "x", vec![0; 90]), ("e", "text/html", b"<".to_vec()), ("f", "application/rtf", b"{\\rtf".to_vec())];
    let body: String = (0..8).map(alt).collect();
    assert!(open(&holding(&body, &bad)).sections[0].blocks.iter().all(|b| matches!(b, Block::Paragraph(p) if p.chunks.is_empty())));
    let away = String::from_utf8(ooxml::Package::from_bytes(holding(&alt(0), &[("a", "x", vec![])])).unwrap().part("word/_rels/document.xml.rels").unwrap()).unwrap().replace("Target=\"a\"", "Target=\"file:///etc/hostname\" TargetMode=\"External\"");
    let mut q = ooxml::Package::from_bytes(holding(&alt(0), &[("a", "x", vec![])])).unwrap();
    q.set("word/_rels/document.xml.rels", away.into_bytes());
    assert_eq!(open(&q.write().unwrap()).warnings, ["contenido incrustado no visible"]);
}

#[test]
fn their_text_becomes_that_of_the_document() {
    let inner = holding(&format!("{}{}", p("outer"), alt(0)), &[("p.html", "text/html", PAGE.to_vec())]);
    let b = holding(&format!("{}{}<w:tbl><w:tr><w:tc>{}{}</w:tc></w:tr></w:tbl>{}", alt(0), alt(1), alt(2), p(""), alt(3)), &[("a.docx", "x", inner), ("b.bin", "x", vec![1; 9]), ("c.txt", "text/plain", b"in a cell".to_vec()), ("d.html", "text/html", PAGE.to_vec())]);
    // It has nothing else to write in: a paragraph after them.
    let mut e = Editor::new(b.clone()).unwrap();
    let seen: Vec<String> = texts(&e.doc).into_iter().filter(|s| !s.is_empty()).collect();
    let at = (e.start(), e.start());
    let (s, n) = e.dissolve_chunks(at).unwrap();
    assert_eq!(n, 3);
    assert!(e.exists(s.0));
    let now: Vec<String> = texts(&e.doc).into_iter().filter(|s| !s.is_empty()).collect();
    assert_eq!(now, seen);
    assert_eq!(seen.iter().filter(|s| *s == "Title").count(), 2, "{seen:?}");
    let out = e.bytes().unwrap();
    let mut q = ooxml::Package::from_bytes(out).unwrap();
    // What is not understood stays, and what is no longer used goes.
    assert!(q.exists("word/b.bin") && !q.exists("word/a.docx") && !q.exists("word/c.txt"));
    assert_eq!(String::from_utf8(q.part("word/document.xml").unwrap()).unwrap().matches("altChunk").count(), 1);
    let mut all = true;
    all_paragraphs(&e.doc, &mut |p| all &= p.id != 0);
    assert!(all);
    e.undo(false).unwrap();
    assert_eq!(texts(&e.doc).into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>(), seen);
    assert_eq!(crate::alt_chunk::dissolved(&holding(&p("x"), &[])), None);
    assert!(texts(&open(&crate::alt_chunk::dissolved(&b).unwrap())).contains(&"in a cell".to_string()));
}

/// How many paragraphs with text are seen, and what is said.
fn seen(b: &[u8]) -> (usize, Vec<String>) {
    let d = open(b);
    (texts(&d).iter().filter(|s| !s.is_empty()).count(), d.warnings)
}

#[test]
fn all_of_them_have_one_allowance() {
    let many = |s: &str, n: usize| s.repeat(n).into_bytes();
    let docx = holding(&p("ab").repeat(5_000), &[]);
    let kinds: [(&str, &str, Vec<u8>, usize); 3] = [
        ("a.docx", "application/x", docx.clone(), 5_000),
        ("a.txt", "text/plain", many("ab\n", 5_000), 5_000),
        ("a.html", "text/html", [b"<html>".to_vec(), many("<p>ab</p>", 5_000)].concat(), 5_000),
    ];
    let t = testdir::CpuTimer::start();
    for (name, kind, b, each) in kinds {
        // Once it is seen whole; the same one many times, only while there is room, and it is said.
        let file = |n: usize| holding(&format!("{}{}{}", p("first"), alt(0).repeat(n), p("last")), &[(name, kind, b.clone())]);
        assert_eq!(seen(&file(1)), (each + 2, vec![]), "{name}");
        let b = file(150);
        let (n, warnings) = seen(&b);
        assert!(n > each && n < each * 12 && (n - 2) % each == 0, "{name}: {n}");
        assert_eq!(warnings, ["contenido incrustado no visible"]);
        // Saved with a change, all of them are there as they came.
        let mut e = Editor::new(b.clone()).unwrap();
        let at = e.start();
        e.write((at, at), "x", &[]).unwrap();
        assert_eq!(part(&mut e, "word/document.xml").matches("<w:altChunk").count(), 150);
        let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
        assert_eq!(q.part(&format!("word/{name}")).unwrap(), ooxml::Package::from_bytes(b.clone()).unwrap().part(&format!("word/{name}")).unwrap());
        // As its text, what does not fit stays too.
        let mut q = ooxml::Package::from_bytes(crate::alt_chunk::dissolved(&b).unwrap()).unwrap();
        let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
        let (put, left) = (x.matches(">ab<").count(), x.matches("<w:altChunk").count());
        assert!(put >= each && put % each == 0 && left > 100 && put / each + left == 150, "{name}: {put} {left}");
        assert!(x.contains(">first<") && x.contains(">last<"));
    }
    // One inside another spends the same, and so does what is not its text.
    let mut b = docx;
    for _ in 0..2 {
        b = holding(&alt(0).repeat(20), &[("a.docx", "application/x", b)]);
    }
    assert!(seen(&b).0 <= 60_000 && seen(&b).1.len() == 1);
    let mut q = ooxml::Package::from_bytes(holding(&p("ab"), &[])).unwrap();
    q.set("word/styles.xml", [b"<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">".to_vec(), vec![b' '; 3 << 20], b"</w:styles>".to_vec()].concat());
    let b = holding(&alt(0).repeat(150), &[("a.docx", "application/x", q.write().unwrap())]);
    assert_eq!(seen(&b), (2, vec!["contenido incrustado no visible".to_string()]));
    assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
}
#[test]
fn many_small_ones_become_the_text_in_one_reading() {
    let b = holding(&p("own").repeat(3_000), &[]);
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    let own = &x[x.find("<w:body>").unwrap() + 8..x.rfind("<w:sectPr").unwrap()];
    let b = holding(&format!("{own}{}", alt(0).repeat(200)), &[("a.docx", "application/x", holding(&p("ab"), &[]))]);
    let t = testdir::CpuTimer::start();
    let mut e = Editor::new(b).unwrap();
    let at = e.start();
    assert_eq!(e.dissolve_chunks((at, at)).unwrap().1, 200);
    assert_eq!(texts(&e.doc).iter().filter(|s| *s == "ab").count(), 200);
    assert!(t.elapsed().as_secs() < 30, "{:?}", t.elapsed());
    // And in one step.
    e.undo(false).unwrap();
    assert_eq!(part(&mut e, "word/document.xml").matches("<w:altChunk").count(), 200);
}

#[test]
fn what_one_has_inside_is_not_lost() {
    // One with a note, too big to be seen, leaves nothing of it.
    let mut e = Editor::blank();
    let at = e.start();
    e.insert_note((at, at), false).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    q.set("word/document.xml", x.replacen("<w:sectPr", &(alt(0) + "<w:sectPr"), 1).replacen("<w:document ", &format!("<w:document {} ", if x.contains("xmlns:r=") { "" } else { R }), 1).into_bytes());
    let rels = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap()).unwrap();
    q.set("word/_rels/document.xml.rels", rels.replace("</Relationships>", "<Relationship Id=\"alt0\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/aFChunk\" Target=\"big.docx\"/></Relationships>").into_bytes());
    q.set("word/big.docx", holding(&"<w:p/>".repeat(150_000), &[]));
    let noted = q.write().unwrap();
    assert_eq!(open(&noted).notes.len(), 1);
    let d = open(&holding(&(p("own") + &alt(0)), &[("n.docx", "application/x", noted)]));
    assert_eq!((texts(&d).iter().filter(|s| !s.is_empty()).count(), d.notes.len(), d.warnings.len()), (1, 0, 1));
    // With another inside that nobody understands it stays as it is, but for who would not see any of it.
    let one = holding(&(p("text") + &alt(0)), &[("x.bin", "application/x", vec![1; 9])]);
    let b = holding(&(p("own") + &alt(0) + &alt(1)), &[("a.docx", "application/x", one.clone()), ("a.txt", "text/plain", b"plain".to_vec())]);
    let mut e = Editor::new(b.clone()).unwrap();
    let at = e.start();
    assert_eq!(e.dissolve_chunks((at, at)).unwrap().1, 1);
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("\"alt0\"") && !x.contains("\"alt1\"") && x.contains(">plain<"), "{x}");
    assert_eq!(ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap().part("word/a.docx").unwrap(), one);
    let mut q = ooxml::Package::from_bytes(crate::alt_chunk::dissolved(&b).unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    assert!(x.contains(">text<") && x.contains(">plain<") && !x.contains("altChunk"), "{x}");
}
