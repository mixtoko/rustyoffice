//! Phonetic guides, from one format to another.
use super::tests::{odt, well_formed};
use super::tests_roundtrip::docx;
use super::*;

fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap()).unwrap()
}
fn guide(align: &str, over: &str, base: &str) -> String {
    format!("<w:r><w:ruby><w:rubyPr><w:rubyAlign w:val=\"{align}\"/><w:hps w:val=\"10\"/><w:hpsRaise w:val=\"18\"/><w:hpsBaseText w:val=\"21\"/><w:lid w:val=\"ja-JP\"/></w:rubyPr><w:rt><w:r><w:t>{over}</w:t></w:r></w:rt><w:rubyBase>{base}</w:rubyBase></w:ruby></w:r>")
}
fn t(s: &str) -> String {
    format!("<w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r>")
}

#[test]
fn a_docx_to_odt_and_back() {
    let link = format!("<w:hyperlink r:id=\"l\">{}</w:hyperlink>", guide("left", "li", &t("nk")));
    let gone = guide("center", "go", &format!("<w:del w:id=\"5\" w:author=\"A\" w:date=\"2026-01-02T03:04:05Z\"><w:r><w:delText>ne</w:delText></w:r></w:del>"));
    let b = docx(&format!("<w:p>{}{}{link}{gone}{}{}</w:p>", t("a "), guide("distributeSpace", "と&amp;", &t("東京")), guide("right", " ", &t("x")), t(" z")), "", "", "", "");
    let o = from_docx(&b).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    well_formed(&o.bytes);
    let x = part(&o.bytes, "content.xml");
    assert!(x.contains("<text:ruby-base>東京</text:ruby-base><text:ruby-text text:style-name=\"Ruby1\">と&amp;</text:ruby-text></text:ruby>"), "{x}");
    assert!(x.contains("style:ruby-align=\"distribute-space\"") && x.matches("<text:ruby ").count() == 3, "{x}");
    let s = part(&o.bytes, "styles.xml");
    assert!(s.matches("style:name=\"Ruby").count() == 1 && s.contains("fo:font-size=\"5pt\""), "{s}");
    let back = to_docx(&o.bytes).unwrap().bytes;
    well_formed(&back);
    let x = part(&back, "word/document.xml");
    for a in ["distributeSpace", "left", "center"] {
        assert!(x.contains(&format!("<w:rubyAlign w:val=\"{a}\"/><w:hps w:val=\"10\"/>")), "{a}: {x}");
    }
    assert!(x.contains("<w:rubyBase><w:r><w:t xml:space=\"preserve\">東京</w:t></w:r></w:rubyBase>") && x.contains(">x z<") && x.contains("<w:delText xml:space=\"preserve\">ne"), "{x}");
    // The second time it has the same styles.
    let again = from_docx(&back).unwrap().bytes;
    assert_eq!(part(&again, "styles.xml").matches("style:name=\"Ruby").count(), 1);
    // And in RTF.
    let r = String::from_utf8(to_rtf(&b, &mut |_, _| None).unwrap().bytes).unwrap();
    assert!(r.contains("EQ \\\\* jc2 \\\\* hps10 \\\\o\\\\ad(\\\\s\\\\up 9("), "{r}");
}

#[test]
fn one_of_an_odt() {
    let auto = r#"<style:style style:name="R1" style:family="ruby"><style:ruby-properties style:ruby-align="center" style:ruby-position="below"/></style:style><style:style style:name="T1" style:family="text"><style:text-properties fo:font-size="20pt"/></style:style>"#;
    let body = r#"<text:p>a <text:ruby text:style-name="R1"><text:ruby-base><text:span text:style-name="T1">ba</text:span>se</text:ruby-base><text:ruby-text>ru</text:ruby-text></text:ruby> <text:ruby><text:ruby-base><text:a xlink:href="https://a.org/">li</text:a>nk</text:ruby-base><text:ruby-text>x</text:ruby-text></text:ruby> <text:ruby><text:ruby-base><text:a xlink:href="https://a.org/">whole</text:a></text:ruby-base><text:ruby-text>y</text:ruby-text></text:ruby></text:p>"#;
    let c = to_docx(&odt("", auto, body, "")).unwrap();
    assert_eq!(c.warnings.len(), 1, "{:?}", c.warnings);
    well_formed(&c.bytes);
    let x = part(&c.bytes, "word/document.xml");
    assert!(x.contains("<w:rubyAlign w:val=\"center\"/><w:hps w:val=\"20\"/><w:hpsRaise w:val=\"40\"/><w:hpsBaseText w:val=\"40\"/>"), "{x}");
    // A link cannot be a part of it, and may be around it.
    assert!(x.matches("<w:ruby>").count() == 2 && x.contains("<w:rubyAlign w:val=\"left\"/>") && x.contains(">nk <") && x.contains(">li<"), "{x}");
}

#[test]
fn a_change_of_a_part_of_it() {
    let who = "w:author=\"A\" w:date=\"2026-01-02T03:04:05Z\"";
    let base = format!("{}<w:del w:id=\"5\" {who}><w:r><w:delText>gone</w:delText></w:r></w:del><w:ins w:id=\"6\" {who}>{}</w:ins>", t("ba"), t("new"));
    let b = docx(&format!("<w:p>{}</w:p>", guide("center", "ru", &base)), "", "", "", "");
    let back = to_docx(&from_docx(&b).unwrap().bytes).unwrap().bytes;
    well_formed(&back);
    let x = part(&back, "word/document.xml");
    let inside = x.split_once("<w:rubyBase>").and_then(|x| x.1.split_once("</w:rubyBase>")).unwrap().0;
    for (tag, text) in [("w:del", "gone"), ("w:ins", "new")] {
        let y = inside.split_once(&format!("<{tag} ")).and_then(|y| y.1.split_once(&format!("</{tag}>"))).unwrap_or_else(|| panic!("{tag}: {x}")).0;
        assert!(y.contains(&format!(">{text}<")), "{tag}: {x}");
    }
}
