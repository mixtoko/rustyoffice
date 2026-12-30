use super::*;

/// `n` paragraphs with that field in the document, and as many in a header.
fn many(n: usize, instr: &str) -> Editor {
    let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    let part = q.primary().unwrap();
    let x = String::from_utf8(q.part(&part).unwrap().to_vec()).unwrap();
    let (a, b) = (x.find("<w:body>").unwrap() + 8, x.find("<w:sectPr").unwrap());
    let p = format!("<w:p><w:fldSimple w:instr=\" {instr} \"><w:r><w:t>OLD</w:t></w:r></w:fldSimple></w:p>").repeat(n);
    let ns = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
    let kind = "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml";
    let id = ooxml::parts::add_part(&mut q, &part, "word/header1.xml", format!("<w:hdr {ns}>{p}</w:hdr>").into_bytes(), "header", kind).unwrap();
    let k = b + x[b..].find('>').unwrap() + 1;
    let section = format!("<w:sectPr {ns}><w:headerReference w:type=\"default\" r:id=\"{id}\"/>{}", if x[b..k].ends_with("/>") { "</w:sectPr>" } else { "" });
    q.set(&part, format!("{}{p}{section}{}", &x[..a], &x[k..]).into_bytes());
    Editor::new(q.write().unwrap()).unwrap()
}

/// Looking for each one in each part took half a minute here.
#[test]
fn many_of_them_take_as_long_as_the_document_is() {
    let n = 20_000;
    let mut e = many(n, "TITLE");
    e.doc.field_data.title = "New".into();
    let t = testdir::CpuTimer::start();
    let parts = e.with_data_fields();
    assert_eq!(parts.len(), 2);
    for (_, x) in &parts {
        assert_eq!(x.write().windows(3).filter(|w| *w == b"New").count(), n);
    }
    drop(parts);
    let saved = t.elapsed();
    let s = (e.start(), e.start());
    assert_eq!(e.update_data_fields(s).unwrap().1, 2 * n);
    assert_eq!(e.update_data_fields(s).unwrap().1, 0);
    let all = t.elapsed();
    println!("saved {saved:?}, all {all:?}");
    assert!(all.as_secs() < 6, "{saved:?} {all:?}");
}
/// What has nothing to say is not written again each time.
#[test]
fn a_document_with_no_title_is_not_out_of_date() {
    let mut e = many(3, "TITLE");
    assert!(e.with_data_fields().is_empty());
    e.doc.field_data.title = "New".into();
    assert_eq!(e.with_data_fields().len(), 2);
    e.doc.field_data.title = "OLD".into();
    assert!(e.with_data_fields().is_empty());
}
/// The pages of each section, once somebody says how many they are: those of a note are the ones of
/// its mark, and what is not known here, or is locked, stays.
#[test]
fn the_pages_of_each_section_are_saved() {
    let mut q = ooxml::Package::from_bytes(many(1, "SECTIONPAGES \\* roman").bytes().unwrap()).unwrap();
    let part = q.primary().unwrap();
    let x = String::from_utf8(q.part(&part).unwrap().to_vec()).unwrap();
    let a = x.find("<w:body>").unwrap() + 8;
    let f = |i: &str, more: &str, was: &str| format!("<w:p><w:fldSimple w:instr=\"{i}\"{more}><w:r><w:t>{was}</w:t></w:r></w:fldSimple></w:p>");
    let first = f("SECTIONPAGES", "", "W1") + &f("SECTIONPAGES \\* CardText", "", "W2") + &f("SECTIONPAGES", " w:fldLock=\"1\"", "W3").replace("</w:p>", &f("SECTIONPAGES", "", "W4")[5..]) + "<w:p><w:pPr><w:sectPr/></w:pPr></w:p>";
    q.set(&part, format!("{}{first}{}", &x[..a], &x[a..]).into_bytes());
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    // Not known yet: what the file says.
    assert!(e.with_data_fields().is_empty());
    e.lend_section_pages(vec![12, 4]);
    for b in [e.bytes().unwrap(), e.held().unwrap().held_bytes().unwrap()] {
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let body = String::from_utf8(q.part(&part).unwrap().to_vec()).unwrap();
        assert!([">W2<", ">W3<", ">iv<"].iter().all(|t| body.contains(t)) && body.matches(">12<").count() == 2 && !body.contains("W1") && !body.contains("OLD"), "{body}");
        let head = String::from_utf8(q.part("word/header1.xml").unwrap().to_vec()).unwrap();
        assert!(head.contains(">iv<"), "{head}");
    }
    e.lend_section_pages(vec![]);
    let s = (e.start(), e.start());
    assert_eq!(e.update_data_fields(s).unwrap().1, 0);
    e.lend_section_pages(vec![2, 3]);
    assert_eq!(e.update_data_fields(s).unwrap().1, 4);
    assert_eq!(e.update_data_fields(s).unwrap().1, 0);
}
