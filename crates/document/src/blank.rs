//! Blank document.
use ooxml::Package;

pub fn template() -> Package {
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const P: &str = "http://schemas.openxmlformats.org/package/2006";
    const M: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
    const T: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let (w, h) = ooxml::paper::usual_twips();
    // The margins of Word where paper is measured in inches.
    let side = if ooxml::paper::is_letter() { 1440 } else { 1701 };
    let top = if ooxml::paper::is_letter() { 1440 } else { 1417 };
    let edge = if ooxml::paper::is_letter() { 720 } else { 708 };
    Package::new(&[
        ("[Content_Types].xml", &format!("{X}<Types xmlns=\"{P}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"{T}.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"{T}.styles+xml\"/></Types>")),
        ("_rels/.rels", &format!("{X}<Relationships xmlns=\"{P}/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/officeDocument\" Target=\"word/document.xml\"/></Relationships>")),
        ("word/_rels/document.xml.rels", &format!("{X}<Relationships xmlns=\"{P}/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/styles\" Target=\"styles.xml\"/></Relationships>")),
        ("word/document.xml", &format!("{X}<w:document xmlns:w=\"{M}\" xmlns:r=\"{R}\"><w:body><w:p/><w:sectPr><w:pgSz w:w=\"{w}\" w:h=\"{h}\"/><w:pgMar w:top=\"{top}\" w:right=\"{side}\" w:bottom=\"{top}\" w:left=\"{side}\" w:header=\"{edge}\" w:footer=\"{edge}\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>")),
        ("word/styles.xml", &ooxml::in_text_language(format!("{X}<w:styles xmlns:w=\"{M}\"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:eastAsia=\"Calibri\" w:cs=\"Calibri\"/><w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/><w:lang w:val=\"es-ES\" w:eastAsia=\"en-US\" w:bidi=\"ar-SA\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"160\" w:line=\"259\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style></w:styles>"))),
    ])
}
