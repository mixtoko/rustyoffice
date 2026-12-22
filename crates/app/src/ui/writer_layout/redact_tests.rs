//! A document with the same name everywhere one can be: once it is redacted, no part of the PDF has it.
use super::super::tests::Bench;
use super::redact_ui::RedactOp;
use super::redact_ui::tests::{pdf_of, said};
use super::tools_tests::{accept, bench, set, vw};
use super::*;

const NAME: &str = "Quintanilla";

/// A photo whose camera wrote the name in it, and with more after its end.
fn photo() -> Vec<u8> {
    let mut b = vec![];
    image::RgbImage::from_fn(16, 16, |x, _| image::Rgb(if x < 8 { [250, 0, 0] } else { [0, 0, 250] })).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Jpeg).unwrap();
    let exif = format!("Exif\0\0{NAME}");
    let mut o = vec![0xFF, 0xD8, 0xFF, 0xE1, 0, exif.len() as u8 + 2];
    o.extend(exif.as_bytes());
    o.extend(&b[2..]);
    o.extend(NAME.as_bytes());
    o
}
fn everywhere() -> Vec<u8> {
    let mut q = document::blank::template();
    let w = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
    let p = |s: &str| format!("<w:p><w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r></w:p>");
    // The photo, cropped to its right half, and a drawing that says it with each piece on its own.
    let one = |id: &str, crop: &str| format!(
        r#"<w:p><w:r><w:drawing><wp:inline xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><wp:extent cx="900000" cy="900000"/><wp:docPr id="7" name="{NAME}" descr="Foto de {NAME}" title="{NAME}"/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="7" name="{NAME}.jpg"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{id}"/>{crop}<a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="900000" cy="900000"/></a:xfrm><a:prstGeom prst="rect"/></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#
    );
    let picture = one("rIdPhoto", r#"<a:srcRect l="50000"/>"#) + &one("rIdDrawing", "");
    let shape = format!(
        r##"<w:p><w:r><w:pict xmlns:v="urn:schemas-microsoft-com:vml"><v:shape style="width:200pt;height:40pt" alt="{NAME}"><v:textbox><w:txbxContent>{}</w:txbxContent></v:textbox></v:shape></w:pict></w:r></w:p>"##,
        p(&format!("Cuadro de {NAME}"))
    );
    let body = format!(
        r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/><w:outlineLvl w:val="0"/></w:pPr><w:bookmarkStart w:id="1" w:name="{NAME}"/><w:r><w:t>Caso de {NAME}</w:t></w:r><w:bookmarkEnd w:id="1"/></w:p>
        <w:p><w:commentRangeStart w:id="0"/><w:r><w:t xml:space="preserve">Texto a la vista </w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r><w:r><w:t>Quinta</w:t><w:softHyphen/></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>nilla</w:t></w:r></w:p>
        <w:p><w:del w:id="2" w:author="{NAME}"><w:r><w:delText>Borrado {NAME}</w:delText></w:r></w:del><w:ins w:id="3" w:author="{NAME}"><w:r><w:t>Nuevo {NAME}</w:t></w:r></w:ins><w:r><w:rPr><w:vanish/></w:rPr><w:t>oculto {NAME}</w:t></w:r></w:p>
        <w:p><w:hyperlink r:id="rIdWeb" w:tooltip="{NAME}"><w:r><w:t>enlace</w:t></w:r></w:hyperlink><w:hyperlink w:anchor="{NAME}"><w:r><w:t>interno</w:t></w:r></w:hyperlink><w:r><w:footnoteReference w:id="2"/></w:r></w:p>
        <w:p><w:sdt><w:sdtPr><w:alias w:val="{NAME}"/><w:tag w:val="{NAME}"/><w:text/></w:sdtPr><w:sdtContent><w:r><w:t>{NAME}</w:t></w:r></w:sdtContent></w:sdt></w:p>
        <w:tbl><w:tblPr><w:tblCaption w:val="{NAME}"/><w:tblDescription w:val="{NAME}"/></w:tblPr><w:tr><w:tc>{}</w:tc></w:tr></w:tbl>{picture}{shape}
        <w:sectPr><w:headerReference w:type="default" r:id="rIdHead"/><w:footerReference w:type="default" r:id="rIdFoot"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1400" w:bottom="1400" w:left="1400" w:right="1400" w:header="700" w:footer="700" w:gutter="0"/></w:sectPr>"#,
        p(&format!("Celda {NAME}"))
    );
    let set = |q: &mut ooxml::Package, n: &str, s: String| q.set(n, s.into_bytes());
    set(&mut q, "word/document.xml", format!("<w:document {w}><w:body>{body}</w:body></w:document>"));
    set(&mut q, "word/header1.xml", format!("<w:hdr {w}>{}</w:hdr>", p(&format!("Cabecera {NAME}"))));
    set(&mut q, "word/footer1.xml", format!("<w:ftr {w}>{}</w:ftr>", p(&format!("Pie {NAME}"))));
    set(&mut q, "word/footnotes.xml", format!("<w:footnotes {w}><w:footnote w:id=\"2\">{}</w:footnote></w:footnotes>", p(&format!("Nota {NAME}"))));
    set(&mut q, "word/comments.xml", format!("<w:comments {w}><w:comment w:id=\"0\" w:author=\"{NAME}\" w:initials=\"Q\">{}</w:comment></w:comments>", p(&format!("Comentario {NAME}"))));
    q.set("word/media/photo.jpg", photo());
    set(&mut q, "word/media/drawing.svg", format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="90" height="90"><title>{NAME}</title><text x="5" y="20">Quinta</text><text x="45" y="20">nilla</text></svg>"#));
    q.set("docProps/thumbnail.jpeg", photo());
    set(&mut q, "docProps/core.xml", format!(r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Caso {NAME}</dc:title><dc:creator>{NAME}</dc:creator><dc:subject>{NAME}</dc:subject><cp:keywords>{NAME}</cp:keywords></cp:coreProperties>"#));
    let base = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let mut rels = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap()).unwrap();
    let mut more = String::new();
    for (id, kind, to) in [("rIdHead", "header", "header1.xml"), ("rIdFoot", "footer", "footer1.xml"), ("rIdNotes", "footnotes", "footnotes.xml"), ("rIdSaid", "comments", "comments.xml"), ("rIdPhoto", "image", "media/photo.jpg"), ("rIdDrawing", "image", "media/drawing.svg")] {
        more += &format!(r#"<Relationship Id="{id}" Type="{base}/{kind}" Target="{to}"/>"#);
    }
    more += &format!(r#"<Relationship Id="rIdWeb" Type="{base}/hyperlink" Target="https://a.es/{NAME}" TargetMode="External"/>"#);
    rels = rels.replace("</Relationships>", &format!("{more}</Relationships>"));
    set(&mut q, "word/_rels/document.xml.rels", rels);
    let mut types = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
    let kind = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let mut more = String::from(r#"<Default Extension="jpg" ContentType="image/jpeg"/><Default Extension="svg" ContentType="image/svg+xml"/><Default Extension="jpeg" ContentType="image/jpeg"/>"#);
    for (part, k) in [("header1", "header"), ("footer1", "footer"), ("footnotes", "footnotes"), ("comments", "comments")] {
        if !types.contains(&format!("/word/{part}.xml")) {
            more += &format!(r#"<Override PartName="/word/{part}.xml" ContentType="{kind}.{k}+xml"/>"#);
        }
    }
    types = types.replace("</Types>", &format!("{more}</Types>"));
    set(&mut q, "[Content_Types].xml", types);
    q.write().unwrap()
}
fn open_it() -> Bench {
    let mut b = bench("");
    let i = b.app.current;
    let App { tabs, fonts, .. } = &mut b.app;
    let Some(View::Word(v)) = tabs.get_mut(i).map(|p| &mut p.view) else { panic!("a document") };
    v.set_editor(document::edit::Editor::new(everywhere()).unwrap(), fonts);
    b.app.tabs[i].title = format!("{NAME}.docx");
    let words = || NAME.to_string();
    b.app.tabs[i].props = Some(Box::new((ooxml::properties::Properties { title: words(), author: words(), words: words(), ..Default::default() }, false)));
    b.paint();
    b
}

#[test]
fn it_is_in_no_part_of_the_pdf() {
    let mut b = open_it();
    // It was read, so that not finding it later means something. Hidden text is not even read.
    let read = format!("{:?}", vw(&mut b).document().unwrap());
    for s in ["Cabecera", "Pie Quin", "Nota Quin", "Comentario", "Borrado", "Nuevo", "Cuadro", "Celda", "Foto de", "a.es/Quin"] {
        assert!(read.contains(s), "{s} is not read");
    }
    b.app.writer_layout_cmd(Am::Redact(RedactOp::All));
    set(&mut b, 0, NAME);
    accept(&mut b);
    let (pdf, name) = pdf_of(&mut b);
    let s = said(&pdf);
    for seen in ["Cabecera", "Pie", "Nota", "Texto a la vista", "Nuevo", "Cuadro", "Celda", "enlace"] {
        assert!(s.contains(seen), "{seen} is still there");
    }
    let s = s.to_lowercase();
    for w in ["quintanilla", "quinta", "nilla", "comentario", "borrado", "oculto"] {
        assert!(!s.contains(w), "{w}: {:?}", s.find(w).map(|i| s.get(i.saturating_sub(60)..i + 60)));
    }
    assert!(!name.to_lowercase().contains("quinta"));
    // Of the photo, only the half that is seen.
    let mut photos = 0;
    let mut at = 0;
    while let Some(i) = pdf[at..].windows(4).position(|w| w == [0xFF, 0xD8, 0xFF, 0xE0]).map(|i| i + at) {
        let im = render::image_read::decode(&pdf[i..]).expect("a JPEG").into_rgb8();
        assert!(im.width() == 8 && im.pixels().all(|p| p[0] < 100 && p[2] > 100));
        (photos, at) = (photos + 1, i + 4);
    }
    assert_eq!(photos, 1);
    // Neither as it is written nor in UTF-16, in a file read as it is: a picture goes without inflating.
    let low = pdf.to_ascii_lowercase();
    let wide: Vec<u8> = "quintanilla".bytes().flat_map(|c| [0, c]).collect();
    assert!(![b"quintanilla".as_slice(), &wide].iter().any(|w| low.windows(w.len()).any(|x| x == *w)));
}
