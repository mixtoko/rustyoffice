use super::super::{from_docx, to_docx, tests_roundtrip};

const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
const BODY: &str = "<w:p><w:r><w:t>a</w:t></w:r><w:r><w:footnoteReference w:id=\"2\"/></w:r></w:p>";

/// A document with a footnote and an endnote, and these special ones.
fn with(foot: &str, end: &str) -> Vec<u8> {
    let mut q = ooxml::Package::from_bytes(tests_roundtrip::docx(BODY, "", "", "", "")).unwrap();
    let rels = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap()).unwrap();
    let base = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let more: String = ["footnotes", "endnotes"].iter().map(|k| format!("<Relationship Id=\"{k}\" Type=\"{base}/{k}\" Target=\"{k}.xml\"/>")).collect();
    q.set("word/_rels/document.xml.rels", rels.replace("</Relationships>", &(more + "</Relationships>")).into_bytes());
    q.set("word/footnotes.xml", format!("<w:footnotes {NS}>{foot}<w:footnote w:id=\"2\"><w:p><w:r><w:t>note</w:t></w:r></w:p></w:footnote></w:footnotes>").into_bytes());
    q.set("word/endnotes.xml", format!("<w:endnotes {NS}>{end}</w:endnotes>").into_bytes());
    q.write().unwrap()
}
fn part(b: &[u8], n: &str) -> String {
    ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).map(|b| String::from_utf8(b.to_vec()).unwrap()).unwrap_or_default()
}
fn special(of: &str, kind: &str, id: i32, x: &str) -> String {
    format!("<w:{of} w:type=\"{kind}\" w:id=\"{id}\"><w:p>{x}</w:p></w:{of}>")
}

#[test]
fn their_own_texts_go_through_an_odt() {
    let text = "<w:pPr><w:pBdr><w:top w:val=\"single\" w:sz=\"4\" w:space=\"1\" w:color=\"FF0000\"/></w:pBdr><w:jc w:val=\"center\"/></w:pPr><w:r><w:rPr><w:b/><w:color w:val=\"00AA00\"/></w:rPr><w:t>Notes &amp; more</w:t></w:r>";
    let foot = special("footnote", "separator", -1, text)
        + &special("footnote", "continuationSeparator", 0, "<w:r><w:continuationSeparator/></w:r><w:hyperlink><w:r><w:t>goes on</w:t></w:r></w:hyperlink>")
        + &special("footnote", "continuationNotice", 1, "<w:r><w:t>see the next page</w:t></w:r>");
    let end = special("endnote", "separator", -1, "") + &special("endnote", "continuationSeparator", 0, "<w:r><w:continuationSeparator/></w:r>");
    let b = with(&foot, &end);
    let odt = from_docx(&b).unwrap();
    assert_eq!(odt.warnings, [super::KEPT]);
    let mut now = to_docx(&odt.bytes).unwrap().bytes;
    // And again, as it goes when an ODT is opened and saved.
    for _ in 0..2 {
        let x = part(&now, "word/footnotes.xml");
        for s in ["w:id=\"-1\"><w:p><w:pPr><w:pBdr><w:top w:val=\"single\" w:sz=\"4\" w:space=\"1\" w:color=\"FF0000\"/></w:pBdr><w:jc w:val=\"center\"/></w:pPr><w:r><w:rPr><w:b/><w:color w:val=\"00AA00\"/></w:rPr><w:t xml:space=\"preserve\">Notes &amp; more</w:t></w:r></w:p>", "<w:continuationSeparator/></w:r><w:r><w:t xml:space=\"preserve\">goes on<", "w:type=\"continuationNotice\" w:id=\"2\"><w:p><w:r><w:t xml:space=\"preserve\">see the next page<"] {
            assert!(x.contains(s), "without {s}: {x}");
        }
        assert_eq!(x.matches("w:id=\"2\"").count(), 1, "{x}");
        assert!(part(&now, "word/settings.xml").contains("<w:footnote w:id=\"-1\"/><w:footnote w:id=\"0\"/><w:footnote w:id=\"2\"/></w:footnotePr>"));
        // The line that was taken away does not come back.
        assert!(part(&now, "word/endnotes.xml").contains("w:id=\"-1\"><w:p></w:p></w:endnote>"));
        now = to_docx(&from_docx(&now).unwrap().bytes).unwrap().bytes;
    }
}

#[test]
fn the_usual_ones_say_nothing() {
    let spaced = |r: &str| format!("<w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr>{r}");
    let of = |k: &str| special(k, "separator", -1, &spaced("<w:r><w:separator/></w:r>")) + &special(k, "continuationSeparator", 0, &spaced("<w:r><w:continuationSeparator/></w:r>")) + &special(k, "continuationNotice", 1, &spaced(""));
    let odt = from_docx(&with(&of("footnote"), &of("endnote"))).unwrap();
    assert!(odt.warnings.is_empty(), "{:?}", odt.warnings);
    assert!(!part(&odt.bytes, "settings.xml").contains(super::ITEM));
}

#[test]
fn what_does_not_go_is_said() {
    let drawn = special("footnote", "separator", -1, "<w:r><w:pict/></w:r>");
    assert_eq!(from_docx(&with(&drawn, "")).unwrap().warnings, [super::PICTURES]);
    let long = special("endnote", "separator", -1, &format!("<w:r><w:t>{}</w:t></w:r>", "x".repeat(super::MAX)));
    assert_eq!(from_docx(&with("", &long)).unwrap().warnings, [super::TOO_LONG]);
}

/// Only what a separator can have is taken of an ODT.
#[test]
fn what_an_odt_brings_is_not_trusted() {
    let read = |x: &str| {
        let s = super::xml_escape(x).to_string();
        super::Separators::from_odt(&|_| Some(s.clone())).docx(false, "", 9)
    };
    for x in ["<w:footnote w:type=\"separator\"><w:tbl/><w:p><w:pPr><w:sectPr/><w:jc r:id=\"a\" w:val=\"left\"/><w:numPr/></w:pPr><w:t>loose</w:t><w:r><w:instrText>X</w:instrText><w:drawing/><w:t>&lt;b></w:t></w:r></w:p></w:footnote>", "<w:footnote", "<w:footnote w:type=\"separator\"/>", "<!DOCTYPE a>"] {
        let o = read(x);
        assert!(!["instrText", "drawing", "sectPr", "numPr", "tbl", "loose", "r:id", "<b"].iter().any(|k| o.contains(k)), "{o}");
        ooxml::xml::Node::read(format!("<x>{o}</x>").as_bytes()).unwrap();
    }
}
