//! Pictures behind paragraphs, tables and cells go through a DOCX and back.
use super::tests::{odt, well_formed, PNG};
use super::*;
use document::edit::Editor;

fn image(more: &str) -> String {
    format!(r#"<style:background-image xlink:href="Pictures/a.png" xlink:type="simple" xlink:actuate="onLoad" {more}/>"#)
}
/// One behind a named style, a paragraph, a table and a cell.
fn sample() -> Vec<u8> {
    let named = format!(r#"<style:style style:name="Boxed" style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties>{}</style:paragraph-properties></style:style>"#, image(r#"style:repeat="stretch""#));
    let autos = format!(
        r##"<style:style style:name="P1" style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties fo:background-color="#ffff00">{}</style:paragraph-properties></style:style>
<style:style style:name="T" style:family="table"><style:table-properties style:width="8cm" table:align="left">{}</style:table-properties></style:style>
<style:style style:name="T.A" style:family="table-column"><style:table-column-properties style:column-width="8cm"/></style:style>
<style:style style:name="T.A1" style:family="table-cell"><style:table-cell-properties fo:padding="0.1cm">{}</style:table-cell-properties></style:style>"##,
        image(r#"style:position="top left" style:repeat="no-repeat" draw:opacity="40%""#),
        image(r#"style:position="center""#),
        image(r#"style:repeat="repeat""#),
    );
    let body = r#"<text:p text:style-name="Boxed">one</text:p><text:p text:style-name="P1">two</text:p><table:table table:name="T" table:style-name="T"><table:table-column table:style-name="T.A"/><table:table-row><table:table-cell table:style-name="T.A1" office:value-type="string"><text:p>three</text:p></table:table-cell></table:table-row></table:table><text:p>four</text:p>"#;
    odt(&named, &autos, body, "")
}
/// The elements it has in each part, and whether the picture of each is there.
fn images(b: &[u8]) -> [Vec<String>; 2] {
    let mut q = ooxml::Package::from_bytes(b.to_vec()).unwrap();
    ["styles.xml", "content.xml"].map(|n| {
        let x = String::from_utf8(q.part(n).unwrap()).unwrap();
        let v: Vec<String> = x.split("<style:background-image").skip(1).map(|r| r[..r.find("/>").unwrap()].to_string()).collect();
        for i in &v {
            let href = i.split("xlink:href=\"").nth(1).unwrap().split('"').next().unwrap();
            assert_eq!(q.part(href).unwrap(), PNG, "{i}");
        }
        v
    })
}

#[test]
fn pictures_behind_go_back() {
    let docx = to_docx(&sample()).unwrap();
    assert_eq!(docx.warnings, ["Las imágenes de fondo de párrafos y tablas no se ven, pero se conservan al guardar en ODT."]);
    well_formed(&docx.bytes);
    // As somebody who writes in it leaves it.
    let mut e = Editor::new(docx.bytes).unwrap();
    let s = (e.start(), e.start());
    e.write(s, "x", &[]).unwrap();
    let odt = from_docx(&e.bytes().unwrap()).unwrap().bytes;
    well_formed(&odt);
    let [styles, content] = images(&odt);
    assert!(styles.len() == 1 && styles[0].contains(r#"style:repeat="stretch""#), "{styles:?}");
    assert_eq!(content.len(), 3, "{content:?}");
    for a in [r#"style:position="top left" style:repeat="no-repeat""#, r#"draw:opacity="40%""#, r#"style:position="center""#, r#"style:repeat="repeat""#] {
        let found = |i: &String| a.split("\" ").all(|a| i.contains(a.trim_end_matches('"')));
        assert!(content.iter().any(found), "{a}: {content:?}");
    }
    // And once more.
    assert_eq!(images(&from_docx(&to_docx(&odt).unwrap().bytes).unwrap().bytes), [styles, content]);
}

#[test]
fn a_paragraph_painted_since_loses_the_picture() {
    let docx = to_docx(&sample()).unwrap().bytes;
    let mut q = ooxml::Package::from_bytes(docx).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    assert!(x.contains("FFFF00"), "{x}");
    q.set("word/document.xml", x.replace("w:fill=\"FFFF00\"", "w:fill=\"00FF00\"").into_bytes());
    assert_eq!(images(&from_docx(&q.write().unwrap()).unwrap().bytes)[1].len(), 2);
}

/// What says it may come from elsewhere: a picture that is not there is not made up.
#[test]
fn one_that_is_not_there_is_not_written() {
    let docx = to_docx(&sample()).unwrap().bytes;
    let mut q = ooxml::Package::from_bytes(docx).unwrap();
    for n in ["word/document.xml", "word/styles.xml"] {
        let x = String::from_utf8(q.part(n).unwrap()).unwrap();
        q.set(n, x.replace("behind-", "../../behind-").into_bytes());
    }
    let odt = from_docx(&q.write().unwrap()).unwrap().bytes;
    well_formed(&odt);
    assert_eq!(images(&odt), [Vec::<String>::new(), vec![]]);
}

/// Many styles with the same picture, of some size: it is looked at once.
#[test]
fn many_with_the_same_one() {
    let autos: String = (0..20_000).map(|i| format!(r#"<style:style style:name="P{i}" style:family="paragraph"><style:paragraph-properties>{}</style:paragraph-properties></style:style>"#, image(""))).collect();
    let mut q = ooxml::Package::from_bytes(odt("", &autos, r#"<text:p text:style-name="P7">a</text:p>"#, "")).unwrap();
    let mut big = PNG.to_vec();
    big.resize(4 << 20, 7);
    q.set("Pictures/a.png", big);
    let t = testdir::CpuTimer::start();
    let docx = to_docx(&q.write().unwrap()).unwrap();
    assert!(t.elapsed().as_secs() < 10, "{:?}", t.elapsed());
    assert_eq!(docx.warnings.len(), 1);
}
