use crate::edit::*;
use crate::typography::{LineNumbers, LineRestart};
use crate::*;
use ooxml::Package;

pub(crate) fn with(body: &str) -> Editor {
    let mut q = crate::blank::template();
    q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    Editor::new(q.write().unwrap()).unwrap()
}
pub(crate) fn part(e: &mut Editor, name: &str) -> String {
    let b = e.bytes().unwrap();
    String::from_utf8(Package::from_bytes(b).unwrap().part(name).unwrap().to_vec()).unwrap()
}
fn texts(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    for s in &e.doc.sections {
        paragraphs(&s.blocks, &mut |p| v.push(p.logical()));
    }
    v
}
fn nth(e: &Editor, n: usize) -> TextPos {
    let mut s = e.start();
    for _ in 0..n {
        s.p = e.neighbor(s.p, 1).unwrap();
    }
    s
}
fn p(s: &str) -> String {
    format!("<w:p><w:r><w:rPr><w:sz w:val=\"24\"/></w:rPr><w:t xml:space=\"preserve\">{s}</w:t></w:r></w:p>")
}

/// After the letter of a drop cap, a picture, an equation or a field would be in its frame, where nobody sees them.
#[test]
fn what_is_put_after_a_drop_cap_goes_with_the_text() {
    use crate::edit::NewField;
    type Put = fn(&mut Editor, Selection);
    let ways: [Put; 4] = [
        |e, s| _ = e.insert_merge_field(s, "Name").unwrap(),
        |e, s| _ = e.insert_picture(s, b"x".to_vec(), None, "png", 20, 10).unwrap(),
        |e, s| _ = e.insert_equation(s, &vec![equations::Elem::Text("x".into(), Default::default())]).unwrap(),
        |e, s| _ = e.insert_field(s, NewField::Pages, 1, 7).unwrap(),
    ];
    for (k, put) in ways.into_iter().enumerate() {
        let mut e = with(&(p("Antes") + &p("Erase una vez")));
        let s = nth(&e, 1);
        e.set_drop_cap((s, s), Some(DropCapSettings { lines: 3, letters: 1, distance: 6. })).unwrap();
        let end = TextPos { i: 1, ..nth(&e, 1) };
        put(&mut e, (end, end));
        let of = |e: &Editor, n: usize| e.paragraph(nth(e, n).p).unwrap().chunks.len();
        assert_eq!((texts(&e)[1].as_str(), of(&e, 1), of(&e, 2)), ("E", 1, 2), "{k}");
        e.undo(false).unwrap();
        assert_eq!(texts(&e), ["Antes", "E", "rase una vez"], "{k}");
    }
}

#[test]
fn drop_cap_made_changed_and_removed() {
    let mut e = with(&(p("Antes") + &p("Erase una vez un rey") + &p("Después")));
    let s = TextPos { i: 3, ..nth(&e, 1) };
    let s = e.set_drop_cap((s, s), Some(DropCapSettings { lines: 3, letters: 1, distance: 6. })).unwrap();
    assert_eq!(texts(&e), ["Antes", "E", "rase una vez un rey", "Después"]);
    // The cursor stays on the same letter.
    assert_eq!((s.1.p, s.1.i), (nth(&e, 2).p, 2));
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("w:dropCap=\"drop\"") && x.contains("w:lines=\"3\"") && x.contains("w:hSpace=\"120\""), "{x}");
    let frame = nth(&e, 1).p;
    let d = e.paragraph(frame).unwrap().prop.drop_cap.unwrap();
    assert_eq!(d.lines, 3);
    assert_eq!(e.drop_cap_frame(nth(&e, 2).p), Some(frame));
    assert_eq!(e.drop_cap_at(nth(&e, 2).p), Some(DropCapSettings { lines: 3, letters: 1, distance: 6. }));
    // Two letters, from the frame itself.
    let s = e.set_drop_cap((nth(&e, 1), nth(&e, 1)), Some(DropCapSettings { lines: 2, letters: 2, distance: 0. })).unwrap();
    assert_eq!(texts(&e), ["Antes", "Er", "ase una vez un rey", "Después"]);
    assert_eq!(e.drop_cap_at(s.1.p).map(|d| (d.lines, d.letters)), Some((2, 2)));
    // Away: the letters go back with the paragraph's format.
    e.set_drop_cap((nth(&e, 2), nth(&e, 2)), None).unwrap();
    assert_eq!(texts(&e), ["Antes", "Erase una vez un rey", "Después"]);
    assert!(e.paragraph(nth(&e, 1).p).unwrap().chunks.iter().all(|t| t.prop.size == 12.));
    assert!(!part(&mut e, "word/document.xml").contains("dropCap"));
    // Undo brings everything back, step by step.
    e.undo(false).unwrap();
    assert_eq!(texts(&e)[1], "Er");
    e.undo(false).unwrap();
    e.undo(false).unwrap();
    assert_eq!(texts(&e), ["Antes", "Erase una vez un rey", "Después"]);
}

/// A table or an index does not go between a drop cap and the rest of its paragraph, which is one for who reads it.
#[test]
fn nothing_goes_in_after_a_drop_cap() {
    let mut e = with(&(p("Antes") + &p("Erase una vez un rey") + &p("Después")));
    let s = nth(&e, 1);
    e.set_drop_cap((s, s), Some(DropCapSettings { lines: 3, letters: 1, distance: 6. })).unwrap();
    let (cap, rest) = (nth(&e, 1), nth(&e, 2));
    for at in [cap, TextPos { i: 1, ..cap }, rest, TextPos { i: 4, ..rest }] {
        for table in [true, false] {
            let r = if table { e.insert_table((at, at), 1, 1) } else { e.insert_bibliography((at, at), "Fuentes") };
            r.unwrap();
            let v = texts(&e);
            let k = v.iter().position(|t| t == "E").unwrap();
            assert_eq!(v[k + 1], "rase una vez un rey", "{at:?} {v:?}");
            // An index goes before the paragraph; a table, only at its start.
            assert_eq!(k > 1, !table || at == cap, "{at:?} {v:?}");
            assert_eq!(e.drop_cap_frame(rest.p), Some(cap.p));
            while texts(&e).len() > 4 {
                e.undo(false).unwrap();
            }
        }
    }
}

#[test]
fn hyphenation_switches() {
    let mut e = with(&(p("uno") + &p("dos")));
    assert!(!e.doc.hyphenation);
    let s = (nth(&e, 0), nth(&e, 0));
    e.set_hyphenation(s, true).unwrap();
    assert!(e.doc.hyphenation);
    let x = part(&mut e, "word/settings.xml");
    assert!(x.contains("autoHyphenation"));
    e.set_paragraph_hyphenation((nth(&e, 1), nth(&e, 1)), false).unwrap();
    assert!(e.paragraph(nth(&e, 1).p).unwrap().prop.no_hyphenation);
    assert!(!e.paragraph(nth(&e, 0).p).unwrap().prop.no_hyphenation);
    e.set_paragraph_hyphenation((nth(&e, 1), nth(&e, 1)), true).unwrap();
    assert!(!e.paragraph(nth(&e, 1).p).unwrap().prop.no_hyphenation);
    e.set_hyphenation(s, false).unwrap();
    assert!(!e.doc.hyphenation && !part(&mut e, "word/settings.xml").contains("autoHyphenation"));
}

#[test]
fn line_numbers_in_the_section() {
    let mut e = with(&(p("uno") + &p("dos")));
    let s = (nth(&e, 0), nth(&e, 0));
    let l = LineNumbers { count_by: 5, start: 1, distance: 0., restart: LineRestart::Continuous };
    e.set_line_numbers(s, Some(l)).unwrap();
    assert_eq!(e.doc.sections[0].line_numbers, Some(l));
    assert!(part(&mut e, "word/document.xml").contains("<w:lnNumType w:countBy=\"5\" w:restart=\"continuous\"/>"));
    e.set_paragraph_line_numbers((nth(&e, 1), nth(&e, 1)), false).unwrap();
    assert!(e.paragraph(nth(&e, 1).p).unwrap().prop.no_line_numbers);
    e.set_line_numbers(s, None).unwrap();
    assert_eq!(e.doc.sections[0].line_numbers, None);
}

#[test]
fn live_fields_read_and_inserted() {
    let date = "<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText> DATE \\@ \"yyyy\" </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>1999</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>";
    let simple = "<w:p><w:fldSimple w:instr=\" FILENAME \"><w:r><w:t>viejo.docx</w:t></w:r></w:fldSimple></w:p>";
    let mut e = with(&format!("{date}{simple}"));
    let field = |e: &Editor, n: usize| {
        e.paragraph(nth(e, n).p).unwrap().chunks.iter().find_map(|t| if let RunContent::Field(f) = &t.content { Some((**f).clone()) } else { None })
    };
    let f = field(&e, 0).unwrap();
    assert_eq!(f.cached, "1999");
    let year = f.value(&e.doc.field_data, "es");
    assert!(year.len() == 4 && year != "1999", "{year}");
    assert_eq!(field(&e, 1).unwrap().value(&e.doc.field_data, "es"), "viejo.docx");
    e.doc.field_data.path = Some("/tmp/nuevo.docx".into());
    assert_eq!(field(&e, 1).unwrap().value(&e.doc.field_data, "es"), "nuevo.docx");
    // A field counts as one character, as page numbers do.
    assert_eq!(e.logical(nth(&e, 0).p), "\u{1}");
    let s = (nth(&e, 1), nth(&e, 1));
    e.insert_field_of_kind(s, FieldKind::Time, 1, 1).unwrap();
    assert!(part(&mut e, "word/document.xml").contains("TIME \\@ &quot;H:mm&quot;") || part(&mut e, "word/document.xml").contains("TIME \\@ \"H:mm\""));
    // The path is kept when the document is read again.
    assert_eq!(e.doc.field_data.path.as_deref(), Some("/tmp/nuevo.docx"));
    assert!(matches!(field(&e, 1).unwrap().kind, crate::fields::LiveField::Date { time: true, .. }));
}

#[test]
fn word_under_the_cursor() {
    let e = with(&p("Hola, mundo bonito"));
    let s = TextPos { i: 8, ..nth(&e, 0) };
    let ((a, b), w) = e.word_at(s).unwrap();
    assert_eq!((a.i, b.i, w.as_str()), (6, 11, "mundo"));
    assert_eq!(e.word_at(TextPos { i: 0, ..s }).unwrap().1, "Hola");
    assert!(e.word_at(TextPos { i: 4, ..s }).is_some_and(|x| x.1 == "Hola"));
    assert!(e.word_at(TextPos { i: 5, ..s }).is_none());
}

/// A 1x1 PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

#[test]
fn picture_watermark_in_every_header() {
    let mut e = with(&p("Texto"));
    let s = (nth(&e, 0), nth(&e, 0));
    assert_eq!(e.picture_watermark(), None);
    e.set_picture_watermark(s, Some(PictureWatermark { bytes: PNG.to_vec(), ext: "png", width: 200, height: 100, washout: true })).unwrap();
    assert_eq!(e.picture_watermark(), Some(true));
    let b = e.bytes().unwrap();
    let q = Package::from_bytes(b.clone()).unwrap();
    let header = q.names().find(|n| (n.contains("header") || n.contains("encabezado")) && n.ends_with(".xml") && !n.contains("_rels")).map(String::from).unwrap();
    let mut q = q;
    let x = String::from_utf8(q.part(&header).unwrap().to_vec()).unwrap();
    assert!(x.contains("WordPictureWatermark1") && x.contains("gain=\"19661f\"") && x.contains("z-index:-"), "{x}");
    // Read again from the file: the same.
    let d = Document::from_package(&mut Package::from_bytes(b).unwrap()).unwrap();
    let mut found = false;
    for z in d.sections[0].headers.iter().flatten() {
        paragraphs(z, &mut |p| found |= p.chunks.iter().any(|t| matches!(&t.content, RunContent::Object(o) if matches!(o.drawing, Drawing::Washout(_)))));
    }
    assert!(found);
    // A text watermark takes its place, and None takes everything away.
    let m = Watermark { text: "BORRADOR".into(), font: "Carlito".into(), color: 0xC0C0C0, opacity: 0.5, diagonal: true };
    e.watermark(s, Some(&m)).unwrap();
    assert_eq!(e.picture_watermark(), None);
    e.set_picture_watermark(s, Some(PictureWatermark { bytes: PNG.to_vec(), ext: "png", width: 10, height: 10, washout: false })).unwrap();
    assert_eq!(e.picture_watermark(), Some(false));
    assert!(e.current_watermark().is_none());
    e.set_picture_watermark(s, None).unwrap();
    assert_eq!(e.picture_watermark(), None);
    e.undo(false).unwrap();
    assert_eq!(e.picture_watermark(), Some(false));
}

/// Where there are no drop caps their letters are not a paragraph: `Había` was `H` and `abía`.
#[test]
fn drop_caps_in_books_and_text() {
    let mut e = Editor::blank();
    let s = (e.start(), e.start());
    let s = e.write(s, "Había una vez", &[]).unwrap();
    e.set_drop_cap(s, Some(DropCapSettings { lines: 3, letters: 1, distance: 6. })).unwrap();
    let as_text = |f| String::from_utf8(crate::plain::from_document(&e.doc, f, None, "x").0).unwrap();
    assert!(as_text(crate::plain::Format::Text).starts_with("Había una vez"));
    assert!(as_text(crate::plain::Format::Markdown).starts_with("Había una vez"));
    assert!(as_text(crate::plain::Format::Html).contains("Había una vez"));
    assert!(crate::export::text(&e.doc).0.starts_with("Había una vez"));
    assert!(crate::export::page(&e.doc, "x").0.contains("Había una vez"));
    let book = crate::epub::write(&e.doc, &Default::default()).unwrap();
    let mut q = ooxml::Package::from_bytes(book).unwrap();
    assert!(String::from_utf8_lossy(&q.part("EPUB/chapter0001.xhtml").unwrap()).contains(">Había una vez</p>"));
}

/// The letters of a drop cap and the text beside them are read as one text when replacing.
#[test]
fn a_word_with_a_drop_cap_is_replaced() {
    let with = |text: &str, letters: u8| {
        let mut e = Editor::blank();
        let s = (e.start(), e.start());
        let s = e.write(s, text, &[]).unwrap();
        let s = e.set_drop_cap(s, Some(DropCapSettings { lines: 3, letters, distance: 6. })).unwrap();
        (e, s)
    };
    let read = |e: &Editor| [0, 1].map(|k| e.paragraph(nth(e, k).p).unwrap().text());
    for (text, letters, what, by, n, cap, rest) in [
        ("Había una vez, había", 1, "había", "Tenía", 2, "T", "enía una vez, Tenía"),
        ("Había una vez", 1, "una", "otra", 1, "H", "abía otra vez"),
        ("Había una vez", 1, "H", "S", 1, "S", "abía una vez"),
        ("Había una vez", 2, "Había", "O", 1, "O", " una vez"),
        ("Había una vez", 1, "Había", "", 1, "u", "na vez"),
        ("Había una vez", 1, "H", "", 1, "a", "bía una vez"),
        ("Había una vez", 1, "casa", "x", 0, "H", "abía una vez"),
    ] {
        let (mut e, s) = with(text, letters);
        assert_eq!(e.replace(what, by, None, s).unwrap().0, n, "{what}");
        assert_eq!(read(&e), [cap, rest], "{what} -> {by}");
        if n > 0 {
            e.undo(false).unwrap();
        }
        assert_eq!(read(&e).concat(), text);
    }
    // One at a time: the cursor is after what was put.
    let (mut e, s) = with("Había una vez, había", 1);
    let (n, s) = e.replace("había", "Tenía", Some(nth(&e, 0)), s).unwrap();
    assert_eq!((n, read(&e)), (1, ["T".into(), "enía una vez, había".into()]));
    assert_eq!(s.1, document_pos(&e, 1, "enía".len()));
    // The match at the letter is not one of the text after it.
    assert_eq!(e.replace("tenía", "x", Some(nth(&e, 1)), s).unwrap().0, 0);
    // Only in what is selected, all of the match or nothing.
    assert!(e.look_within(&[(document_pos(&e, 1, 0), document_pos(&e, 1, 40.min(read(&e)[1].len())))]));
    assert_eq!(e.replace("tenía", "x", None, s).unwrap().0, 0);
}
fn document_pos(e: &Editor, k: usize, i: usize) -> crate::edit::TextPos {
    crate::edit::TextPos { i: i as u32, ..nth(e, k) }
}

/// Replaced with the changes tracked, they can be accepted and rejected: in the letter, from the
/// letter to the text, and taking the next letter.
#[test]
fn replacing_past_a_drop_cap_is_tracked() {
    for (what, by, now) in [("H", "S", "Sabía una vez"), ("Había", "Tenía", "Tenía una vez"), ("había", "O", "O una vez"), ("Había", "", "una vez"), ("Había una vez", "", ""), ("una", "otra", "Había otra vez")] {
        for one in [false, true] {
            for (accept, end) in [(true, now), (false, "Había una vez")] {
                let mut e = Editor::blank();
                let s = (e.start(), e.start());
                let s = e.write(s, "Había una vez", &[]).unwrap();
                let s = e.set_drop_cap(s, Some(DropCapSettings { lines: 3, letters: 1, distance: 6. })).unwrap();
                e.doc.track_changes = true;
                let only = if what == "una" { document_pos(&e, 1, 6) } else { nth(&e, 0) };
                assert_eq!(e.replace(what, by, one.then_some(only), s).unwrap().0, 1, "{what}");
                let s = (e.start(), e.start());
                e.resolve_all_changes(s, accept).unwrap();
                assert_eq!(texts(&e).concat(), end, "{what} -> {by}, accept {accept}");
                if !end.is_empty() {
                    assert!(e.drop_cap_at(nth(&e, 1).p).is_some_and(|c| c.letters == 1), "{what}");
                }
            }
        }
    }
}

/// With nothing left of the paragraph, there is no letter either.
#[test]
fn a_drop_cap_goes_with_all_its_text() {
    let mut e = Editor::blank();
    let s = (e.start(), e.start());
    let s = e.write(s, "Había", &[]).unwrap();
    let s = e.set_drop_cap(s, Some(DropCapSettings { lines: 3, letters: 1, distance: 6. })).unwrap();
    let (_, s) = e.replace("Había", "", Some(nth(&e, 0)), s).unwrap();
    assert_eq!(texts(&e), [""]);
    assert!(e.drop_cap_at(s.1.p).is_none() && e.write(s, "x", &[]).is_ok());
    e.undo(false);
    e.undo(false);
    assert_eq!(texts(&e).concat(), "Había");
}

/// Tables with text around them: what Word takes when it is not said, and older documents.
#[test]
fn tables_with_a_place_of_their_own() {
    use crate::typography::TableFloat;
    let read = |pr: &str| {
        let e = with(&format!("<w:tbl><w:tblPr>{pr}</w:tblPr><w:tblGrid><w:gridCol w:w=\"1500\"/></w:tblGrid><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl><w:p/>"));
        assert!(e.doc.warnings.is_empty(), "{:?}", e.doc.warnings);
        let Block::Table(t) = &e.doc.sections[0].blocks[0] else { panic!() };
        t.float.as_deref().cloned()
    };
    assert_eq!(read("<w:tblW w:w=\"0\" w:type=\"auto\"/>"), None);
    // The place is that of its text before Word 2013: this document does not say it is newer.
    let of = |h, v, distance, overlap| Some(TableFloat { h, v, distance, overlap });
    let shift = match read("<w:tblpPr/>").unwrap().h {
        (RelativeTo::Text, Place::Offset(x)) => x,
        h => panic!("{h:?}"),
    };
    assert_eq!(read("<w:tblpPr w:tblpX=\"400\" w:tblpY=\"-200\"/>"), of((RelativeTo::Text, Place::Offset(20. + shift)), (RelativeTo::Margin, Place::Offset(-10.)), [0.; 4], true));
    let all = "<w:tblpPr w:leftFromText=\"20\" w:rightFromText=\"40\" w:topFromText=\"60\" w:bottomFromText=\"-80\" w:vertAnchor=\"page\" w:horzAnchor=\"margin\" w:tblpXSpec=\"center\" w:tblpYSpec=\"bottom\"/><w:tblOverlap w:val=\"never\"/>";
    assert_eq!(read(all), of((RelativeTo::Margin, Place::Aligned(0.5)), (RelativeTo::Page, Place::Aligned(1.)), [3., 2., 0., 1.], false));
    assert_eq!(read("<w:tblpPr w:vertAnchor=\"text\" w:tblpX=\"NaN\" w:tblpY=\"99999999\" w:tblpYSpec=\"center\"/>").unwrap().v, (RelativeTo::Text, Place::Offset(0.)));
}

/// The picture that a list has as its sign, in VML or in DrawingML, as tall as its letters.
#[test]
fn picture_bullets() {
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let read = |bullet: &str, png: &[u8]| {
        let mut q = crate::blank::template();
        let item = "<w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr><w:r><w:rPr><w:sz w:val=\"24\"/></w:rPr><w:t>uno</w:t></w:r></w:p>";
        q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{item}<w:sectPr/></w:body></w:document>").into_bytes());
        q.set("word/numbering.xml", format!("<w:numbering xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:r=\"{R}\"><w:numPicBullet w:numPicBulletId=\"4\">{bullet}</w:numPicBullet><w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"\u{f0b7}\"/><w:lvlPicBulletId w:val=\"4\"/></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num></w:numbering>").into_bytes());
        q.set("word/_rels/numbering.xml.rels", format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"p\" Type=\"{R}/image\" Target=\"media/b.png\"/></Relationships>").into_bytes());
        q.set("word/media/b.png", png.to_vec());
        let rels = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap().to_vec()).unwrap();
        if !rels.contains("numbering.xml") {
            q.set("word/_rels/document.xml.rels", rels.replace("</Relationships>", &format!("<Relationship Id=\"rIdN\" Type=\"{R}/numbering\" Target=\"numbering.xml\"/></Relationships>")).into_bytes());
        }
        let e = Editor::new(q.write().unwrap()).unwrap();
        let m = e.paragraph(e.start().p).unwrap().mark.clone().unwrap();
        assert_eq!(m.text, "•");
        m.picture.map(|o| o.width / o.height)
    };
    let vml = |style: &str| format!("<w:pict><v:shape style=\"{style}\"><v:imagedata r:id=\"p\"/></v:shape></w:pict>");
    assert_eq!(read(&vml("width:18pt;height:9pt"), PNG), Some(2.));
    assert_eq!(read("<w:drawing><wp:inline><wp:extent cx=\"5000\" cy=\"10000\"/><a:graphic><a:blip r:embed=\"p\"/></a:graphic></wp:inline></w:drawing>", PNG), Some(0.5));
    // Without a size, or with one that makes no sense, it is a square.
    for s in ["", "width:9000000pt;height:1pt", "width:0;height:0"] {
        assert_eq!(read(&vml(s), PNG), Some(1.), "{s}");
    }
    // What is not there or is no picture leaves the sign of the text.
    assert_eq!(read(&vml("").replace("\"p\"", "\"x\""), PNG), None);
    assert_eq!(read(&vml(""), b"nothing"), None);
}

/// A name as long as a book is not that of a font: said in each run, a file of a few KB took gigabytes when
/// it was saved as a web page. What the file has stays there.
#[test]
fn a_font_with_an_endless_name() {
    let long = "&amp;".repeat(100_000);
    for (name, seen) in [("Lato", true), (long.as_str(), false)] {
        let mut q = crate::blank::template();
        let w = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
        let of = |id: &str, f: &str| format!("<w:style w:type=\"character\" w:styleId=\"{id}\"><w:name w:val=\"{id}\"/><w:rPr><w:rFonts w:ascii=\"{f}\" w:cs=\"{f}\"/></w:rPr></w:style>");
        q.set("word/styles.xml", format!("<w:styles {w}>{}{}</w:styles>", of("A", name), of("B", "Arial")).into_bytes());
        let line = "<w:p><w:r><w:rPr><w:rStyle w:val=\"B\"/></w:rPr><w:t>one </w:t></w:r><w:r><w:rPr><w:rStyle w:val=\"A\"/></w:rPr><w:t>b</w:t></w:r></w:p>";
        q.set("word/document.xml", format!("<w:document {w}><w:body>{}</w:body></w:document>", line.repeat(200)).into_bytes());
        let mut e = Editor::new(q.write().unwrap()).unwrap();
        let page = String::from_utf8(crate::plain::from_document(&e.doc, crate::plain::Format::Html, None, "x").0).unwrap();
        assert!(page.len() < 40_000, "{}", page.len());
        assert_eq!(page.contains("'Lato'"), seen);
        let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
        assert!(String::from_utf8(q.part("word/styles.xml").unwrap().to_vec()).unwrap().contains(name));
    }
}
