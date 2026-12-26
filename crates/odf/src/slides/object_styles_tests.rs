use super::*;
use super::super::Zip;
use std::io::{Read as _, Write as _};

const NS: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\"";
const STYLES: &str = "<style:style style:name=\"standard\" style:family=\"graphic\"><style:graphic-properties draw:stroke=\"none\" draw:fill=\"solid\" draw:fill-color=\"#eeeeee\"/><style:text-properties fo:font-size=\"18pt\"/></style:style>\
<style:style style:name=\"Aviso_20_rojo\" style:display-name=\"Aviso rojo\" style:family=\"graphic\" style:parent-style-name=\"standard\"><style:graphic-properties draw:stroke=\"solid\" svg:stroke-width=\"0.1cm\" svg:stroke-color=\"#000080\" draw:fill=\"solid\" draw:fill-color=\"#ff0000\" draw:opacity=\"50%\" draw:shadow=\"visible\" draw:shadow-offset-x=\"0.2cm\" draw:shadow-offset-y=\"0.2cm\" draw:shadow-color=\"#808080\"/><style:text-properties fo:font-size=\"24pt\" fo:font-weight=\"bold\" fo:color=\"#ffffff\"/></style:style>\
<style:style style:name=\"hijo\" style:family=\"graphic\" style:parent-style-name=\"Aviso_20_rojo\"><style:graphic-properties draw:fill-color=\"#00ff00\"/></style:style>\
<style:style style:name=\"sin_20_usar\" style:display-name=\"sin usar\" style:family=\"graphic\" style:parent-style-name=\"standard\"/>";
const AUTO: &str = "<style:style style:name=\"gr1\" style:family=\"graphic\" style:parent-style-name=\"Aviso_20_rojo\"><style:graphic-properties draw:textarea-vertical-align=\"middle\"/></style:style>\
<style:style style:name=\"gr2\" style:family=\"graphic\" style:parent-style-name=\"Aviso_20_rojo\"><style:graphic-properties draw:fill-color=\"#0000ff\" draw:shadow=\"hidden\"/></style:style>\
<style:style style:name=\"gr3\" style:family=\"graphic\" style:parent-style-name=\"hijo\"/><style:style style:name=\"T1\" style:family=\"text\"><style:text-properties fo:font-weight=\"normal\"/></style:style>";
const PAGE: &str = "<draw:page draw:name=\"p\" draw:master-page-name=\"M\">\
<draw:rect draw:name=\"a\" draw:style-name=\"gr1\" svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"4cm\" svg:height=\"2cm\"><text:p>uno <text:span text:style-name=\"T1\">dos</text:span></text:p></draw:rect>\
<draw:rect draw:name=\"b\" draw:style-name=\"gr2\" svg:x=\"6cm\" svg:y=\"1cm\" svg:width=\"4cm\" svg:height=\"2cm\"><text:p>tres</text:p></draw:rect>\
<draw:rect draw:name=\"c\" draw:style-name=\"gr3\" svg:x=\"11cm\" svg:y=\"1cm\" svg:width=\"4cm\" svg:height=\"2cm\"><text:p>cuatro</text:p></draw:rect>\
<draw:rect draw:name=\"d\" draw:style-name=\"standard\" svg:x=\"1cm\" svg:y=\"5cm\" svg:width=\"4cm\" svg:height=\"2cm\"/></draw:page>";
fn odg(styles: &str, auto: &str, page: &str) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let o = zip::write::SimpleFileOptions::default();
    let head = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>";
    let master = "<office:automatic-styles><style:page-layout style:name=\"PM\"><style:page-layout-properties fo:page-width=\"21cm\" fo:page-height=\"15cm\"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name=\"M\" style:page-layout-name=\"PM\"/></office:master-styles>";
    for (n, b) in [
        ("mimetype", "application/vnd.oasis.opendocument.graphics".to_string()),
        ("content.xml", format!("{head}<office:document-content {NS}><office:automatic-styles>{auto}</office:automatic-styles><office:body><office:drawing>{page}</office:drawing></office:body></office:document-content>")),
        ("styles.xml", format!("{head}<office:document-styles {NS}><office:styles>{styles}</office:styles>{master}</office:document-styles>")),
    ] {
        w.start_file(n, o).unwrap();
        w.write_all(b.as_bytes()).unwrap();
    }
    w.finish().unwrap().into_inner()
}
fn part(b: &[u8], n: &str) -> String {
    let mut s = String::new();
    zip::ZipArchive::new(std::io::Cursor::new(b)).unwrap().by_name(n).unwrap().read_to_string(&mut s).unwrap();
    s
}
fn read(b: &[u8]) -> Pres {
    super::super::read_odp::read(&mut Zip::from_bytes(b).unwrap()).unwrap()
}
fn named(p: &Pres) -> Vec<(String, Option<String>)> {
    p.object_styles.iter().map(|s| (s.name.clone(), s.parent.clone())).collect()
}
fn of<'a>(p: &'a Pres, n: &str) -> &'a Shape {
    p.slides[0].shapes.iter().find(|f| f.name == n).unwrap()
}
fn style(f: &Shape) -> Option<&str> {
    super::super::extras::get(&f.extras, super::super::extras::STYLE)
}
/// What the page has, that is not to change on the way.
fn seen(p: &Pres) -> Vec<String> {
    p.slides[0].shapes.iter().map(|f| {
        let runs: Vec<_> = f.text.iter().flat_map(|t| &t.paragraphs).flat_map(|p| &p.runs).filter_map(|r| if let Run::Text(s, c) = r { Some((s.clone(), c.size, c.bold.unwrap_or(false), c.color.map(|c| c.rgb))) } else { None }).collect();
        let shadow = f.look.shadow.as_ref().map(|s| (s.dx, s.dy, s.color.rgb));
        format!("{} {:?} {:?} {shadow:?} {runs:?} {:?}", f.name, f.fill, f.line.as_ref().map(|l| (l.color, l.width)), style(f))
    }).collect()
}
fn there_and_back(b: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let pptx = super::super::to_pptx(b).unwrap().bytes;
    let odg = super::super::from_pptx_drawing(&pptx).unwrap().bytes;
    (pptx, odg)
}

#[test]
fn they_come_and_go() {
    let first = odg(STYLES, AUTO, PAGE);
    let p = read(&first);
    let expected = [("Aviso rojo", None), ("hijo", Some("Aviso rojo")), ("sin usar", None)].map(|(a, b): (&str, Option<&str>)| (a.to_string(), b.map(String::from)));
    assert_eq!(named(&p), expected);
    assert_eq!(["a", "b", "c", "d"].map(|n| style(of(&p, n))), [Some("Aviso rojo"), Some("Aviso rojo"), Some("hijo"), None]);
    let (_, b) = there_and_back(&first);
    let q = read(&b);
    assert_eq!(named(&q), expected);
    assert_eq!(seen(&q), seen(&p));
    // What a shape takes from its style is not written in it.
    let (content, styles) = (part(&b, "content.xml"), part(&b, "styles.xml"));
    assert!(!content.contains("#ff0000") && !content.contains("#00ff00") && !content.contains("24pt"), "{content}");
    assert_eq!(content.matches("style:parent-style-name=\"Aviso_20_rojo\"").count(), 2, "{content}");
    assert!(content.contains("draw:shadow=\"hidden\"") && content.contains("#0000ff"));
    assert!(styles.contains("style:name=\"Aviso_20_rojo\" style:display-name=\"Aviso rojo\" style:family=\"graphic\" style:parent-style-name=\"standard\""), "{styles}");
    assert_eq!(styles.matches("#ffffff").count(), part(&there_and_back(&odg("", "", PAGE)).1, "styles.xml").matches("#ffffff").count() + 1, "the child does not say it: {styles}");
    // So another program that changes the style changes the shapes.
    let changed = styles.replace("#ff0000", "#123456").replace("24pt", "11pt");
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&b[..])).unwrap();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let (n, mut d) = (f.name().unwrap().to_string(), vec![]);
        f.read_to_end(&mut d).unwrap();
        w.start_file(n.as_str(), zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(if n == "styles.xml" { changed.as_bytes() } else { &d }).unwrap();
    }
    let r = read(&w.finish().unwrap().into_inner());
    assert!(matches!(of(&r, "a").fill, Some(Fill::Solid(c)) if c.rgb == 0x123456));
    assert!(matches!(of(&r, "b").fill, Some(Fill::Solid(c)) if c.rgb == 0x0000FF));
    assert!(matches!(of(&r, "c").fill, Some(Fill::Solid(c)) if c.rgb == 0x00FF00));
    let size = |n: &str| of(&r, n).text.as_ref().unwrap().paragraphs[0].runs.iter().find_map(|r| if let Run::Text(_, c) = r { c.size } else { None });
    assert_eq!(["a", "b", "c"].map(size), [Some(11.); 3]);
}
/// Names that are not good as they are, a style that comes from itself and one with a picture.
#[test]
fn strange_ones() {
    let one = |id: &str, name: &str, parent: &str| format!("<style:style style:name=\"{id}\" style:display-name=\"{name}\" style:family=\"graphic\" style:parent-style-name=\"{parent}\"><style:graphic-properties draw:fill=\"solid\" draw:fill-color=\"#ff0000\"/></style:style>");
    let all = [one("a", "a b", "b"), one("b", "a_20_b", "a"), one("c", "gr1", "nada"), one("d", "&lt;&amp;&quot;", "standard"), one("e", "a b", "standard"), one("f", "1 日本", "f")].concat();
    let page = PAGE.replace("gr1", "a").replace("gr2", "c").replace("gr3", "d");
    let first = odg(&all, "", &page);
    let p = read(&first);
    let (_, b) = there_and_back(&first);
    let q = read(&b);
    assert_eq!(named(&q).iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["a b", "a_20_b", "gr1", "<&\"", "1 日本"]);
    // What the first one leaves unsaid is written the first time.
    assert_eq!(seen(&read(&there_and_back(&b).1)), seen(&q));
    assert_eq!(["a", "b", "c"].map(|n| (style(of(&q, n)).map(String::from), of(&q, n).fill.clone())), ["a", "b", "c"].map(|n| (style(of(&p, n)).map(String::from), of(&p, n).fill.clone())));
    assert_eq!(style(of(&q, "b")), Some("gr1"));
    let styles = part(&b, "styles.xml");
    let mut ids: Vec<&str> = styles.split("<style:style style:name=\"").skip(1).map(|s| s.split_once('"').unwrap().0).collect();
    let n = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), n, "{ids:?}");
}
/// What goes after a shape with a style is not of it.
#[test]
fn the_notes_say_their_letters() {
    let first = odg(STYLES, AUTO, PAGE);
    let pptx = super::super::to_pptx(&first).unwrap().bytes;
    let mut p = super::super::tests::pptx_model(&pptx);
    p.slides[0].notes = p.slides[0].shapes[0].text.as_ref().unwrap().paragraphs.clone();
    let b = super::super::write_odp::write(&p, &mut Zip::from_bytes(&pptx).unwrap(), false).unwrap();
    assert!(part(&b, "content.xml").contains("fo:font-size=\"24pt\""));
}
#[test]
fn without_styles_nothing_is_said() {
    let (pptx, b) = there_and_back(&odg("", "", "<draw:page draw:name=\"p\" draw:master-page-name=\"M\"/>"));
    assert!(!part(&pptx, "ppt/presentation.xml").contains(URI));
    assert_eq!(part(&b, "styles.xml").matches("style:family=\"graphic\"").count(), 2);
}
