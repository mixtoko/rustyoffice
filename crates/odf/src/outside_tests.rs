//! What a document only names goes from a format to the other, and back, as it was.
use crate::sheets::tests::ods;
use crate::text::tests::odt;
use crate::Converted;
use ooxml::Package;

const WEB: &str = "https://example.invalid/a%20b.png?x=1&amp;y=2";
const PARTS: [&str; 2] = ["content.xml", "styles.xml"];

fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap_or_default()).unwrap()
}
/// The addresses that an ODF names, but for the links of its text.
fn named(b: &[u8]) -> Vec<String> {
    let all = PARTS.map(|n| part(b, n)).concat();
    let mut v: Vec<String> = all.split("xlink:href=\"").skip(1).filter_map(|x| Some(x.split_once('"')?.0.to_string())).collect();
    v.sort();
    v
}
/// The external relationships of a part, and how each one is named in it.
fn external(b: &[u8], part_name: &str) -> Vec<(String, String)> {
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    let x = part(b, part_name);
    let mut v: Vec<(String, String)> = q.relationships(part_name).into_iter().filter(|r| r.1.external).map(|(id, r)| {
        let how = ["r:link", "r:embed"].into_iter().filter(|k| x.contains(&format!("{k}=\"{id}\""))).collect::<Vec<_>>().join(" ");
        (r.target, how)
    }).collect();
    v.sort();
    v
}
fn clean(c: &Converted) {
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    let mut q = Package::from_bytes(c.bytes.clone()).unwrap();
    let names: Vec<String> = q.names().map(String::from).collect();
    for n in names {
        assert!(!q.part(&n).unwrap().windows(12).any(|w| w == b"pHYs\0\0\x03\xe8\0\0\x03\xe8"), "{n}");
    }
}
fn frame(href: &str, more: &str) -> String {
    format!(r#"<draw:frame draw:style-name="cut" draw:name="Foto" text:anchor-type="as-char" svg:width="4cm" svg:height="3cm"{more}><draw:image xlink:href="{href}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/><svg:desc>Un gato</svg:desc></draw:frame>"#)
}
const CUT: &str = r#"<style:style style:name="cut" style:family="graphic"><style:graphic-properties fo:clip="rect(0.5cm, 1cm, 0.25cm, 0.75cm)"/></style:style>"#;

#[test]
fn of_a_text() {
    let body = format!("<text:p>{}{}{}{}</text:p>", frame(WEB, ""), frame("../photos/b.png", ""), frame("file:///srv/c.jpg", ""), frame("Pictures/a.png", "").replace("cut", "whole"));
    let docx = crate::text::to_docx(&odt("", CUT, &body, "")).unwrap();
    clean(&docx);
    let word = |t: &str| (t.to_string(), "r:link".to_string());
    assert_eq!(external(&docx.bytes, "word/document.xml"), [word("file:///srv/c.jpg"), word("https://example.invalid/a%20b.png?x=1&y=2"), word("photos/b.png")]);
    let x = part(&docx.bytes, "word/document.xml");
    assert_eq!((x.matches("descr=\"Un gato\"").count(), x.matches("name=\"Foto\"").count(), x.matches("<a:srcRect l=\"750\" t=\"500\" r=\"1000\" b=\"250\"/>").count()), (8, 8, 3), "{x}");
    let back = crate::text::from_docx(&docx.bytes).unwrap();
    clean(&back);
    let v = named(&back.bytes);
    assert!(v.len() == 4 && v[1].starts_with("Pictures/imagen"), "{v:?}");
    assert_eq!([&v[0], &v[2], &v[3]], ["../photos/b.png", "file:///srv/c.jpg", WEB]);
    let x = part(&back.bytes, "content.xml");
    assert!(x.matches("<svg:desc>Un gato</svg:desc>").count() == 4 && x.contains("rect(14.17pt, 28.35pt, 7.09pt, 21.26pt)"), "{x}");
    assert_eq!(part(&back.bytes, "META-INF/manifest.xml").matches("Pictures/").count(), 1);
}
/// Bullets, the background of the page and the filling of a shape.
#[test]
fn behind_and_before() {
    let image = |n: &str| format!(r#"xlink:href="https://example.invalid/{n}.png" xlink:type="simple""#);
    let autos = format!(r#"<text:list-style style:name="L"><text:list-level-style-image text:level="1" {}><style:list-level-properties fo:width="0.3cm" fo:height="0.3cm"/></text:list-level-style-image></text:list-style><style:style style:name="f" style:family="graphic"><style:graphic-properties draw:fill="bitmap" draw:fill-image-name="far"/></style:style>"#, image("bullet"));
    let body = r#"<text:list text:style-name="L"><text:list-item><text:p>uno</text:p></text:list-item></text:list><text:p><draw:rect draw:style-name="f" text:anchor-type="as-char" svg:width="3cm" svg:height="2cm"/></text:p>"#;
    let b = odt(&format!(r#"<draw:fill-image draw:name="far" {}/>"#, image("shape")), &autos, body, "");
    let docx = crate::text::to_docx(&b).unwrap();
    let back = crate::text::from_docx(&docx.bytes).unwrap();
    assert_eq!(named(&back.bytes), ["https://example.invalid/bullet.png", "https://example.invalid/shape.png"]);
}
/// A picture that is not there does not take the place of another, nor is it forgotten.
#[test]
fn one_that_is_missing() {
    let body = format!("<text:p>{}{}</text:p>", frame("Pictures/imagen2.png", ""), frame("Pictures/a.png", ""));
    let docx = crate::text::to_docx(&odt("", "", &body, "")).unwrap();
    assert_eq!(external(&docx.bytes, "word/document.xml")[0].0, "Pictures/imagen2.png#missing");
    assert!(Package::from_bytes(docx.bytes.clone()).unwrap().linked_names().is_empty());
    let back = crate::text::from_docx(&docx.bytes).unwrap();
    assert_eq!(named(&back.bytes), ["Pictures/imagen2.png", "Pictures/missing-imagen2.png"]);
}
#[test]
fn of_a_sheet() {
    let at = r#" table:end-cell-address="Hoja1.C5" table:end-x="0cm" table:end-y="0cm""#;
    let body = format!(r#"<table:table table:name="Hoja1"><table:table-row><table:table-cell>{}{}<text:p>a</text:p></table:table-cell></table:table-row></table:table>"#, frame(WEB, at), frame("../photos/b.png", at));
    let xlsx = crate::sheets::to_xlsx(&ods(CUT, &body, "", "")).unwrap();
    clean(&xlsx);
    assert_eq!(external(&xlsx.bytes, "xl/drawings/drawing1.xml").iter().map(|e| &*e.1).collect::<Vec<_>>(), ["r:link", "r:link"]);
    let l = crate::sheets::tests::workbook(&xlsx.bytes);
    let labels: Vec<String> = l.sheets[0].objects.iter().map(|o| match &o.content {
        spreadsheet::Content::Image(p) => p.outside.as_deref().unwrap_or("").to_string(),
        _ => panic!(),
    }).collect();
    assert_eq!(labels, ["Imagen enlazada: https://example.invalid/a%20b.png?x=1&y=2", "Imagen enlazada: photos/b.png"]);
    assert_eq!(l.sheets[0].warnings, [ooxml::outside::UNSEEN]);
    let back = crate::sheets::from_xlsx(&xlsx.bytes).unwrap();
    clean(&back);
    assert_eq!(named(&back.bytes), ["../photos/b.png", WEB]);
    let x = part(&back.bytes, "content.xml");
    assert!(x.contains("Un gato") && x.contains("rect(0.5"), "{x}");
}
/// A picture and a video of a slide.
#[test]
fn of_a_slide() {
    let plugin = r#"<draw:frame svg:x="1cm" svg:y="9cm" svg:width="4cm" svg:height="3cm"><draw:plugin xlink:href="../clips/v.mp4" xlink:type="simple" draw:mime-type="application/vnd.sun.star.media"/><draw:image xlink:href="Pictures/a.png"/></draw:frame>"#;
    let b = odt("", CUT, "", r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/>"#);
    let mut q = Package::from_bytes(b).unwrap();
    q.set("mimetype", b"application/vnd.oasis.opendocument.presentation".to_vec());
    let x = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
    let picture = frame(WEB, r#" svg:x="1cm" svg:y="1cm""#);
    q.set("content.xml", x.replace("<office:text>", &format!(r#"<office:presentation><draw:page draw:name="p" draw:master-page-name="Standard">{picture}{plugin}</draw:page>"#)).replace("</office:text>", "</office:presentation>").into_bytes());
    let pptx = crate::slides::to_pptx(&q.write().unwrap()).unwrap();
    clean(&pptx);
    let rels = external(&pptx.bytes, "ppt/slides/slide1.xml");
    assert_eq!(rels.iter().map(|r| (&*r.0, &*r.1)).collect::<Vec<_>>(), [("clips/v.mp4", "r:link"), ("clips/v.mp4", "r:link"), ("https://example.invalid/a%20b.png?x=1&y=2", "r:link")]);
    let back = crate::slides::from_pptx(&pptx.bytes).unwrap();
    clean(&back);
    let v = named(&back.bytes);
    assert!(v.contains(&WEB.to_string()) && v.contains(&"../clips/v.mp4".to_string()), "{v:?}");
    assert!(part(&back.bytes, "content.xml").contains("rect(0.5"));
}
/// It is not one of ours that a file may bring, and out of a conversion there are none.
#[test]
fn only_in_a_conversion() {
    assert!(super::of_odf(WEB).is_none() && !super::is(b"\x89PNG\r\n\x1a\n"));
    for h in ["", "#a", "data:image/png;base64,AAAA", "a\u{1}b"] {
        assert!(super::of_ooxml(h).is_none());
    }
    for (odf, office) in [("https://e.invalid/a.png", "https://e.invalid/a.png"), ("../a.png", "a.png"), ("../../a.png", "../a.png"), ("/srv/a.png", "/srv/a.png")] {
        assert_eq!(super::to_odf(office), odf);
    }
    assert_eq!(super::to_odf("C:\\a b.png"), "file:///C:/a%20b.png");
    let b = crate::text::to_rtf(&crate::text::to_docx(&odt("", "", &format!("<text:p>{}</text:p>", frame(WEB, "")), "")).unwrap().bytes, &mut |_, _| None).unwrap();
    assert_eq!(b.warnings, ["Alguna imagen no se pudo guardar en RTF."]);
}
/// A flat one is not a folder, and what is beside it is there.
#[test]
fn of_a_flat_one() {
    let q = odt("", "", &format!("<text:p>{}{}{}</text:p>", frame(WEB, ""), frame("photos/b.png", ""), frame("../c.png", "")), "");
    let x = part(&q, "content.xml").replace("office:document-content", "office:document");
    let docx = crate::text::to_docx(x.as_bytes()).unwrap();
    let to: Vec<String> = external(&docx.bytes, "word/document.xml").into_iter().map(|r| r.0).collect();
    assert_eq!(to, ["../c.png", "https://example.invalid/a%20b.png?x=1&y=2", "photos/b.png"]);
}
/// Many different ones take their time, and no more.
#[test]
fn many_addresses() {
    let t = testdir::CpuTimer::start();
    let long = "a".repeat(4000);
    let body: String = (0..20_000).map(|i| format!("<draw:frame text:anchor-type=\"as-char\"><draw:image xlink:href=\"../{long}{i}\"/></draw:frame>")).collect();
    let c = crate::text::to_docx(&odt("", "", &format!("<text:p>{body}</text:p>"), "")).unwrap();
    assert!(part(&c.bytes, "word/_rels/document.xml.rels").matches("External").count() > 1000);
    crate::text::from_docx(&c.bytes).unwrap();
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
}
/// What cannot be said there is told.
#[test]
fn what_is_lost_is_said() {
    let object = r#"<text:p><draw:frame text:anchor-type="as-char" svg:width="4cm" svg:height="3cm"><draw:object xlink:href="../book.ods"/><draw:image xlink:href="Pictures/a.png"/></draw:frame></text:p>"#;
    let docx = crate::text::to_docx(&odt("", "", object, "")).unwrap();
    assert!(docx.warnings.iter().any(|w| w == super::OBJECT), "{:?}", docx.warnings);
    let behind = r#"<style:style style:name="P" style:family="paragraph"><style:paragraph-properties><style:background-image xlink:href="Pictures/a.png"/></style:paragraph-properties></style:style>"#;
    let docx = crate::text::to_docx(&odt("", behind, "<text:p text:style-name=\"P\">a</text:p>", "")).unwrap();
    assert_eq!(docx.warnings, ["Las imágenes de fondo de párrafos y tablas no se ven, pero se conservan al guardar en ODT."]);
    // One that is not in the file.
    let docx = crate::text::to_docx(&odt("", &behind.replace("a.png", "none.png"), "<text:p text:style-name=\"P\">a</text:p>", "")).unwrap();
    assert_eq!(docx.warnings, ["Las imágenes de fondo de párrafos, tablas y cuadros no se ven, y se pierden al guardar."]);
    // One inside and outside: the picture stays.
    let docx = crate::text::to_docx(&odt("", "", &format!("<text:p>{}</text:p>", frame("Pictures/a.png", "")), "")).unwrap();
    let mut q = Package::from_bytes(docx.bytes).unwrap();
    let id = ooxml::parts::add_relationship(&mut q, "word/document.xml", "", "image").unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    q.set("word/document.xml", x.replacen(" r:embed=", &format!(" r:link=\"{id}\" r:embed="), 1).into_bytes());
    let back = crate::text::from_docx(&q.write().unwrap()).unwrap();
    assert_eq!((back.warnings, named(&back.bytes)), (vec![super::BOTH.to_string()], vec!["Pictures/imagen1.png".to_string()]));
}
