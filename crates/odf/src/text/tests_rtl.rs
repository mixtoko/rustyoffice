//! Right-to-left paragraphs and tables, and complex-script formatting, both ways.
use super::tests::{odt, well_formed};
use super::*;
use document::Block as B;

fn rtl_odt() -> Vec<u8> {
    let autos = r#"<style:style style:name="P1" style:family="paragraph"><style:paragraph-properties style:writing-mode="rl-tb" fo:text-align="start"/><style:text-properties style:font-name-complex="Noto Sans Arabic" style:font-size-complex="14pt" style:font-weight-complex="bold" style:language-complex="ar" style:country-complex="SA"/></style:style><style:style style:name="Tab1" style:family="table"><style:table-properties style:width="10cm" table:align="margins" style:writing-mode="rl-tb"/></style:style>"#;
    let body = r#"<text:p text:style-name="P1">مرحبا بالعالم</text:p><table:table table:style-name="Tab1"><table:table-column table:number-columns-repeated="2"/><table:table-row><table:table-cell><text:p>א</text:p></table:table-cell><table:table-cell><text:p>ב</text:p></table:table-cell></table:table-row></table:table>"#;
    odt("", autos, body, r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/>"#)
}

#[test]
fn rtl_odt_to_docx_and_back() {
    let docx = to_docx(&rtl_odt()).unwrap().bytes;
    well_formed(&docx);
    let mut q = ooxml::Package::from_bytes(docx.clone()).unwrap();
    let xml = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    assert!(xml.contains("<w:bidi/>") || xml.contains("<w:bidi w:val=\"1\"/>"), "{xml}");
    assert!(xml.contains("<w:bidiVisual/>"), "{xml}");
    let styles = String::from_utf8(q.part("word/styles.xml").unwrap()).unwrap() + &xml;
    assert!(styles.contains("w:cs=\"Noto Sans Arabic\""));
    assert!(styles.contains("<w:szCs w:val=\"28\"/>"));
    assert!(styles.contains("w:bidi=\"ar-SA\""));
    // As the document model reads it.
    let part = q.primary().unwrap();
    let n = q.xml(&part).unwrap();
    let d = document::Document::read(&mut q, &part, &n, &mut Default::default()).unwrap();
    let mut rtl = vec![];
    document::paragraphs(&d.sections[0].blocks, &mut |p| rtl.push((p.text(), p.prop.rtl, p.chunks.first().map(|c| (c.prop.cs_size, c.prop.cs_bold)))));
    assert_eq!(rtl[0].0, "مرحبا بالعالم");
    assert!(rtl[0].1);
    assert_eq!(rtl[0].2, Some((Some(14.), Some(true))));
    assert!(d.sections[0].blocks.iter().any(|b| matches!(b, B::Table(t) if t.rows[0].rtl)));
    // And back to ODT.
    let odt2 = from_docx(&docx).unwrap().bytes;
    well_formed(&odt2);
    let mut q = ooxml::Package::from_bytes(odt2).unwrap();
    let content = String::from_utf8(q.part("content.xml").unwrap()).unwrap() + &String::from_utf8(q.part("styles.xml").unwrap()).unwrap();
    assert!(content.matches("style:writing-mode=\"rl-tb\"").count() >= 2, "{content}");
    assert!(content.contains("style:font-size-complex=\"14pt\""));
    assert!(content.contains("style:language-complex=\"ar\""));
}
