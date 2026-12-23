//! Blank document.
use ooxml::Package;

/// The settings of a new document. Those of the mail merge, the changes or the notes go in them too.
pub fn settings() -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:settings xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:compat>{}</w:compat></w:settings>", ooxml::WORD_NOW)
}
pub fn template() -> Package {
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const P: &str = "http://schemas.openxmlformats.org/package/2006";
    const M: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
    const T: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    // The colours of the table styles are those of a theme: without it each program has its own.
    let theme = ooxml::theme::Theme::default();
    let (w, h) = ooxml::paper::usual_twips();
    // The margins of Word where paper is measured in inches.
    let side = if ooxml::paper::is_letter() { 1440 } else { 1701 };
    let top = if ooxml::paper::is_letter() { 1440 } else { 1417 };
    let edge = if ooxml::paper::is_letter() { 720 } else { 708 };
    Package::new(&[
        ("[Content_Types].xml", &format!("{X}<Types xmlns=\"{P}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"{T}.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"{T}.styles+xml\"/><Override PartName=\"/word/settings.xml\" ContentType=\"{T}.settings+xml\"/><Override PartName=\"/word/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/></Types>")),
        ("_rels/.rels", &format!("{X}<Relationships xmlns=\"{P}/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/officeDocument\" Target=\"word/document.xml\"/></Relationships>")),
        ("word/_rels/document.xml.rels", &format!("{X}<Relationships xmlns=\"{P}/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId2\" Type=\"{R}/settings\" Target=\"settings.xml\"/><Relationship Id=\"rId3\" Type=\"{R}/theme\" Target=\"theme/theme1.xml\"/></Relationships>")),
        ("word/theme/theme1.xml", &ooxml::theme::xml("Office", &theme.colors, &theme.major, &theme.minor)),
        ("word/document.xml", &format!("{X}<w:document xmlns:w=\"{M}\" xmlns:r=\"{R}\"><w:body><w:p/><w:sectPr><w:pgSz w:w=\"{w}\" w:h=\"{h}\"/><w:pgMar w:top=\"{top}\" w:right=\"{side}\" w:bottom=\"{top}\" w:left=\"{side}\" w:header=\"{edge}\" w:footer=\"{edge}\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>")),
        ("word/settings.xml", &settings()),
        ("word/styles.xml", &ooxml::in_text_language(format!("{X}<w:styles xmlns:w=\"{M}\"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:eastAsia=\"Calibri\" w:cs=\"Calibri\"/><w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/><w:lang w:val=\"es-ES\" w:eastAsia=\"en-US\" w:bidi=\"ar-SA\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"160\" w:line=\"259\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style></w:styles>"))),
    ])
}

#[cfg(test)]
mod tests {
    use crate::edit::Editor;
    use crate::plain::{to_docx, Format};

    /// What is added later goes in the settings that a new document already has.
    #[test]
    fn new_documents_are_of_the_word_of_now() {
        let mut docs = vec![super::template().write().unwrap()];
        docs.extend([(Format::Text, "Hola"), (Format::Markdown, "# Hola"), (Format::Html, "<p>Hola</p>")].map(|(f, t)| to_docx(t.as_bytes(), f).unwrap().0));
        for b in docs {
            let mut e = Editor::new(b).unwrap();
            assert!(e.doc.shrink_spaces);
            e.doc.track_changes = true;
            let s = (e.start(), e.start());
            e.page_color(s, Some(0xFFEECC)).unwrap();
            e.insert_note(s, true).unwrap();
            let b = e.bytes().unwrap();
            testdir::package::check("new", &b);
            let mut q = ooxml::Package::from_bytes(b).unwrap();
            let part = q.primary().unwrap();
            let all: Vec<String> = q.relationships(&part).into_values().filter(|r| r.kind == "settings").map(|r| r.target.clone()).collect();
            assert_eq!(all, ["word/settings.xml"]);
            assert_eq!(q.names().filter(|n| n.contains("settings")).count(), 1);
            let x = q.xml(&all[0]).unwrap();
            let names: Vec<&str> = x.children.iter().map(|c| c.name.rsplit(':').next().unwrap()).collect();
            assert_eq!(names, ["displayBackgroundShape", "trackRevisions", "compat"]);
            // One saved before, without settings, is still what it was.
            let mut old = super::template();
            let rels = String::from_utf8(old.part("word/_rels/document.xml.rels").unwrap()).unwrap();
            old.set("word/_rels/document.xml.rels", rels.replace("/settings\"", "/other\"").into_bytes());
            assert!(!Editor::from_package(old).unwrap().doc.shrink_spaces);
        }
    }
}
