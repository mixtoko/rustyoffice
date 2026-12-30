//! Saving a text document as RTF, and what an RTF and an ODT need to know of its pages.
use crate::ui::clip_io::paint_png;

/// What each `SECTIONPAGES` of a DOCX has to say in each section, if there is any: what it has saved is
/// of when it was written, and of a single section if they share the header it is in. It is laid out.
fn said_in_sections(docx: &[u8]) -> Option<impl Fn(usize, &str) -> Option<String>> {
    let mut q = ooxml::Package::from_bytes(docx.to_vec()).ok()?;
    let main = q.primary().ok()?;
    let parts: Vec<String> = q.relationships(&main).values().filter(|r| !r.external && matches!(r.kind.as_str(), "header" | "footer" | "footnotes" | "endnotes")).map(|r| r.target.clone()).collect();
    if !std::iter::once(main).chain(parts).any(|p| q.part(&p).is_ok_and(|x| names_it(&x))) {
        return None;
    }
    let d = document::Document::from_package(&mut q).ok()?;
    let v = layout::section_pages(&d, &layout::layout(&d, &mut render::Fonts::default()));
    Some(move |i: usize, instr: &str| document::fields::section_pages(instr, *v.get(i)?))
}
/// Whether some instruction in the XML has that field. It may be cut in several pieces.
fn names_it(x: &[u8]) -> bool {
    let mut all = vec![];
    for i in memchr::memmem::find_iter(x, b"instr") {
        let r = &x[i + 5..];
        let r = match r.strip_prefix(b"=\"") {
            Some(r) => &r[..memchr::memchr(b'"', r).unwrap_or(0)],
            None => {
                let Some(k) = memchr::memchr(b'>', r) else { continue };
                let r = &r[k + 1..];
                &r[..memchr::memchr(b'<', r).unwrap_or(0)]
            }
        };
        all.extend(r.iter().map(u8::to_ascii_uppercase));
    }
    memchr::memmem::find(&all, b"SECTIONPAGES").is_some()
}
/// A DOCX as ODT, with the pages that each section has.
pub fn to_odt(docx: &[u8]) -> odf::ConvResult {
    odf::text::from_docx_counted(docx, said_in_sections(docx).as_ref().map(|f| f as _))
}
/// A DOCX as RTF, and what does not go in it.
pub fn from_docx(docx: &[u8]) -> odf::ConvResult {
    let mut fonts = render::Fonts::default();
    let mut paint = |c: &ooxml::chart::Chart, (w, h): (f32, f32)| {
        let commands = render::charts::draw(c, 0., 0., w, h, &mut fonts);
        paint_png(&commands, [0., 0., w, h], 72.)
    };
    let mut unseen = vec![];
    let docx = &crate::embedded::painted(docx.to_vec(), &mut unseen);
    let own = document::alt_chunk::dissolved(docx);
    let docx = own.as_ref().unwrap_or(docx);
    let said = said_in_sections(docx);
    let mut c = odf::text::to_rtf_checked(docx, &mut paint, Some(|b| binary::rtf::to_docx(b).ok().map(|x| x.bytes)), said.as_ref().map(|f| f as _))?;
    c.warnings.extend(unseen);
    Ok(c)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ooxml::Package;

    /// Three sections of 3, 1 and 2 pages that share their header; in the text of the second, one that is
    /// locked and one that is not.
    pub(crate) fn three() -> Vec<u8> {
        let mut q = Package::from_bytes(document::edit::Editor::blank().bytes().unwrap()).unwrap();
        let part = q.primary().unwrap();
        let x = String::from_utf8(q.part(&part).unwrap().to_vec()).unwrap();
        let ns = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
        let kind = "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml";
        let field = |more: &str, was: &str| format!("<w:r><w:fldChar w:fldCharType=\"begin\"{more}/></w:r><w:r><w:instrText> SECTION</w:instrText></w:r><w:r><w:instrText>PAGES </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>{was}</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
        let head = format!("<w:hdr {ns}><w:p><w:r><w:t xml:space=\"preserve\">whole </w:t></w:r>{}</w:p></w:hdr>", field("", "99"));
        let id = ooxml::parts::add_part(&mut q, &part, "word/header1.xml", head.into_bytes(), "header", kind).unwrap();
        let page = |t: &str| format!("<w:p><w:pPr><w:pageBreakBefore/></w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>");
        let size = "<w:pgSz w:w=\"8000\" w:h=\"8000\"/><w:pgMar w:top=\"1400\" w:right=\"900\" w:bottom=\"900\" w:left=\"900\" w:header=\"500\" w:footer=\"500\" w:gutter=\"0\"/>";
        let ends = |s: String| format!("<w:p><w:pPr>{s}</w:pPr></w:p>");
        let body = page("one") + &page("two") + &page("three") + &ends(format!("<w:sectPr {ns}><w:headerReference w:type=\"default\" r:id=\"{id}\"/>{size}</w:sectPr>"))
            + &format!("<w:p>{}{}</w:p>", field("", "98"), field(" w:fldLock=\"1\"", "97")) + &ends(format!("<w:sectPr>{size}</w:sectPr>"))
            + &page("five") + &page("six") + &format!("<w:sectPr>{size}</w:sectPr>");
        let a = x.find("<w:body>").unwrap() + 8;
        q.set(&part, format!("{}{body}</w:body></w:document>", &x[..a]).into_bytes());
        q.write().unwrap()
    }
    fn heads(docx: &[u8]) -> Vec<String> {
        let d = document::Document::from_package(&mut Package::from_bytes(docx.to_vec()).unwrap()).unwrap();
        layout::layout(&d, &mut render::Fonts::default()).iter().map(|g| g.text().split_whitespace().skip_while(|w| *w != "whole").nth(1).unwrap_or_default().to_string()).collect()
    }

    /// A DOCX has one result for the header that all of them share: in the others each section has its own.
    #[test]
    fn each_section_takes_its_pages_to_other_formats() {
        let docx = three();
        let right = ["3", "3", "3", "1", "2", "2"];
        assert_eq!(heads(&docx), right);
        let d = testdir::TempDir::new("section-pages");
        let (own, to) = (d.join("a.docx"), d.join("a.odt"));
        let (odt, lost) = crate::formats::for_saving(&to, &own, docx.clone()).unwrap();
        assert!(lost.is_empty(), "{lost:?}");
        let mut q = Package::from_bytes(odt.clone()).unwrap();
        let all = ["styles.xml", "content.xml"].map(|p| String::from_utf8(q.part(p).unwrap().to_vec()).unwrap()).concat();
        // Each section in its pages, and the one that is locked as it was.
        assert!(!all.contains(">99<") && !all.contains(">98<") && all.contains(">97<"), "{all}");
        let back = odf::text::to_docx(&odt).unwrap().bytes;
        assert_eq!(heads(&back), right);
        let rtf = from_docx(&docx).unwrap().bytes;
        let said: Vec<String> = String::from_utf8_lossy(&rtf).split("fldrslt").skip(1).map(|t| t[..t.find('}').unwrap()].rsplit(' ').next().unwrap().to_string()).collect();
        assert_eq!(said, ["3", "1", "1", "97", "2"]);
        assert_eq!(heads(&binary::rtf::to_docx(&rtf).unwrap().bytes), right);
        // Without the field nothing is laid out.
        assert!(said_in_sections(&document::edit::Editor::blank().bytes().unwrap()).is_none());
    }
}
