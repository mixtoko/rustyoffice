//! An RTF that is opened, saved as RTF and opened again, as whoever goes on working in one does.

fn docx(rtf: &[u8]) -> Vec<u8> {
    binary::rtf::to_docx(rtf).unwrap().bytes
}
fn rtf(docx: &[u8]) -> Vec<u8> {
    odf::text::to_rtf(docx, &mut |_, _| None).unwrap().bytes
}
fn docx_of(body: &str) -> Vec<u8> {
    let mut q = ooxml::Package::from_bytes(document::edit::Editor::blank().bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap();
    let (a, b) = (x.find("<w:body>").unwrap() + 8, x.rfind("<w:sectPr").unwrap());
    q.set("word/document.xml", format!("{}{body}{}", &x[..a], &x[b..]).into_bytes());
    q.write().unwrap()
}
/// The words of each line, as the document is seen.
fn said(docx: &[u8]) -> Vec<String> {
    let d = document::Document::from_package(&mut ooxml::Package::from_bytes(docx.to_vec()).unwrap()).unwrap();
    let t = document::plain::from_document(&d, document::plain::Format::Text, None, "").0;
    String::from_utf8_lossy(&t).split_whitespace().map(str::to_string).collect()
}
/// The paragraph styles it has.
fn styles(rtf: &[u8]) -> usize {
    String::from_utf8_lossy(rtf).lines().filter(|l| l.starts_with("{\\s")).count()
}

#[test]
fn saving_an_rtf_again_leaves_it_as_it_was() {
    let mut bad = vec![];
    for s in interop::writer::samples() {
        let first = rtf(&s.ooxml);
        let one = docx(&first);
        let last = rtf(&one);
        if !odf::text::same_text(&one, &docx(&last)) {
            bad.push(format!("{}: the text is another", s.name));
        }
        if styles(&first) != styles(&last) {
            bad.push(format!("{}: {} styles are now {}", s.name, styles(&first), styles(&last)));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The tables with the text around come back to the same place, time after time.
#[test]
fn tables_stay_in_their_place() {
    let first = binary::doc::to_docx(include_bytes!("../../binary/tests/fixtures/placed.doc")).unwrap().bytes;
    // In twips: the points are not exact.
    let twips = |p: document::Place| if let document::Place::Offset(v) = p { document::Place::Offset((v * 20.).round()) } else { p };
    let places = |docx: &[u8]| -> Vec<_> {
        let mut q = ooxml::Package::from_bytes(docx.to_vec()).unwrap();
        let part = q.primary().unwrap();
        let x = q.xml(&part).unwrap();
        let d = document::Document::read(&mut q, &part, &x, &mut Default::default()).unwrap();
        d.sections[0].blocks.iter().filter_map(|b| if let document::Block::Table(t) = b { Some(t.float.as_deref().map(|f| ((f.h.0, twips(f.h.1)), (f.v.0, twips(f.v.1)), f.distance, f.overlap))) } else { None }).collect()
    };
    let was = places(&first);
    assert_eq!(was.iter().filter(|f| f.is_some()).count(), 3);
    let one = docx(&rtf(&first));
    assert_eq!(places(&one), was);
    assert_eq!(places(&docx(&rtf(&one))), was);
}

/// The letters of a drop cap are a paragraph of their own in Word: what follows them is not always
/// the text they are of.
#[test]
fn the_letters_of_a_drop_cap_go_only_with_their_text() {
    let cap = |t: &str| format!("<w:p><w:pPr><w:keepNext/><w:framePr w:dropCap=\"drop\" w:lines=\"3\" w:hSpace=\"80\" w:wrap=\"around\" w:vAnchor=\"text\" w:hAnchor=\"text\"/></w:pPr><w:r><w:rPr><w:sz w:val=\"100\"/></w:rPr><w:t xml:space=\"preserve\">{t}</w:t></w:r></w:p>");
    let p = |t: &str| format!("<w:p><w:r><w:t xml:space=\"preserve\">{t}</w:t></w:r></w:p>");
    let ends = |x: String| x.replace("<w:p><w:r>", "<w:p><w:pPr><w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/></w:sectPr></w:pPr><w:r>");
    let bodies = [
        ("one", cap("O") + &p("nce")),
        ("two caps", cap("3") + &cap("B") + &p("A") + &p("last")),
        ("three caps", cap("a") + &cap("bc") + &cap("d") + &p("e") + &p("last")),
        ("cap and empty", cap("a") + &p("") + &p("south")),
        ("cap then empty cap", cap("a") + &cap("") + &p("south")),
        ("empty cap then cap", cap("") + &cap("a") + &p("south")),
        ("empty cap", cap("") + &p("south") + &p("x")),
        ("cap at the end", p("x") + &cap("a")),
        ("cap and table", cap("a") + &format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr><w:tc><w:tcPr/>{}</w:tc></w:tr></w:tbl>", p("cell")) + &p("last")),
        ("caps in a cell", format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr><w:tc><w:tcPr/>{}</w:tc></w:tr></w:tbl>", cap("a") + &p("south")) + &p("last")),
        ("cap and section end", cap("a") + &ends(p("south")) + &p("last")),
        ("cap with spaces", cap("a ") + &p("south") + &p("last")),
        ("cap and page break", cap("a") + "<w:p><w:r><w:br w:type=\"page\"/><w:t>south</w:t></w:r></w:p>" + &p("last")),
        ("page break in cap", cap("a").replace("</w:r></w:p>", "<w:br w:type=\"page\"/></w:r></w:p>") + &p("south") + &p("last")),
        ("cap and break before", cap("a") + &p("south").replace("<w:p>", "<w:p><w:pPr><w:pageBreakBefore/></w:pPr>") + &p("last")),
    ];
    let mut bad = vec![];
    for (name, body) in bodies {
        let first = docx_of(&body);
        for (how, again) in [("rtf", docx(&rtf(&first))), ("odt", odf::text::to_docx(&odf::text::from_docx(&first).unwrap().bytes).unwrap().bytes)] {
            let (a, b) = (said(&first), said(&again));
            if a != b {
                bad.push(format!("{name}, {how}: {a:?} is now {b:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// A chapter whose style numbers it has one number, with its first letter big or without: the letter is a
/// paragraph of its own in Word, and with a number too it would count twice.
#[test]
fn a_drop_cap_in_a_numbered_heading_does_not_count_twice() {
    use document::edit::{chapter_library, DropCapSettings, Editor, ParaFormat};
    let marks = |b: &[u8]| -> Vec<(String, String)> {
        let d = document::Document::from_package(&mut ooxml::Package::from_bytes(b.to_vec()).unwrap()).unwrap();
        d.sections.iter().flat_map(|s| &s.blocks).filter_map(|b| if let document::Block::Paragraph(p) = b { Some((p.mark.as_ref().map(|m| m.text.to_string()).unwrap_or_default(), p.text())) } else { None }).collect()
    };
    let mut e = Editor::blank();
    let mut s = (e.start(), e.start());
    for t in ["Once", "Twice", "Thrice"] {
        s = e.write(s, t, &[]).unwrap();
        s = e.split(s).unwrap();
    }
    let h = e.styles().into_iter().find(|s| s.1 == "Título 1" || s.1 == "heading 1").unwrap().0;
    s = (e.start(), s.1);
    let s = e.paragraphs_with(s, &ParaFormat::Style(h)).unwrap();
    e.set_chapters(s, Some(&chapter_library("")[0])).unwrap();
    let s = (e.start(), e.start());
    e.set_drop_cap(s, Some(DropCapSettings { lines: 3, letters: 1, distance: 4. })).unwrap();
    let b = e.bytes().unwrap();
    let right = [("", "O"), ("1", "nce"), ("2", "Twice"), ("3", "Thrice"), ("4", "")].map(|(m, t)| (m.to_string(), t.to_string()));
    let odt = odf::text::from_docx(&b).unwrap().bytes;
    for (how, b) in [("docx", b.clone()), ("rtf", docx(&rtf(&b))), ("odt", odf::text::to_docx(&odt).unwrap().bytes)] {
        assert_eq!(marks(&b), right, "{how}");
    }
}

/// A field that is locked is still so, and the one inside another has its own.
#[test]
fn locked_fields_stay_locked() {
    let field = |i: &str, lock: &str| format!("<w:r><w:fldChar w:fldCharType=\"begin\"{lock}/></w:r><w:r><w:instrText> {i} </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>7</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
    let lock = " w:fldLock=\"1\"";
    let body = format!("<w:p>{}{}{}{}</w:p>", field("DATE \\@ &quot;d/M/yyyy&quot;", lock), field("PAGE", ""), field("AUTHOR", lock), field("TITLE", ""));
    let first = rtf(&docx_of(&body));
    let read = |b: Vec<u8>| {
        let x = String::from_utf8(ooxml::Package::from_bytes(b).unwrap().part("word/document.xml").unwrap().to_vec()).unwrap();
        x.split("w:fldCharType=\"begin\"").skip(1).map(|f| (f.starts_with(lock), f.split("<w:instrText").nth(1).unwrap().split_once('>').unwrap().1.split_whitespace().next().unwrap().to_string())).collect::<Vec<_>>()
    };
    let all = [(true, "DATE"), (false, "PAGE"), (true, "AUTHOR"), (false, "TITLE")].map(|(l, n)| (l, n.to_string()));
    assert_eq!(read(docx(&first)), all, "{}", String::from_utf8_lossy(&first));
    let inside = br"{\rtf1{\field\fldlock{\*\fldinst { IF {\field{\*\fldinst { PAGE }}{\fldrslt 1}} = 1 a b }}{\fldrslt a}}{\field{\*\fldinst { TITLE }}{\fldrslt t}}\par}";
    let x = read(docx(inside));
    assert!(x.iter().filter(|f| f.0).count() == 1 && x.iter().all(|f| f.0 == (f.1 == "IF")), "{x:?}");
}
