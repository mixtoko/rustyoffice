use super::*;

const NS: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" office:version=\"1.3\"";
const TYPE: &str = "application/vnd.oasis.opendocument";

fn content(body: &str) -> String {
    format!("<?xml version=\"1.0\"?><office:document-content {NS}><office:body>{body}</office:body></office:document-content>")
}
const SHEET: &str = "<office:spreadsheet><table:table table:name=\"Uno\"><table:table-row><table:table-cell office:value-type=\"string\"><text:p>dentro</text:p></table:table-cell></table:table-row></table:table></office:spreadsheet>";
const FRAME: &str = "<draw:frame draw:name=\"Objeto1\" text:anchor-type=\"as-char\" svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"8cm\" svg:height=\"4cm\"><draw:object xlink:href=\"./Object 1\"/><draw:image xlink:href=\"./ObjectReplacements/Object 1\"/></draw:frame>";

/// The sheet inside, of another version than the document.
fn sheet() -> String {
    content(SHEET).replace("office:version=\"1.3\"", "office:version=\"1.4\"")
}
/// A document with a sheet inside, with the parts and the manifest LibreOffice gives it.
fn outer(kind: &str, extra: &[(&str, &str)]) -> Vec<u8> {
    let body = if kind == "text" { format!("<office:text><text:p>uno{FRAME}</text:p></office:text>") } else { format!("<office:presentation><draw:page draw:name=\"a\">{FRAME}</draw:page></office:presentation>") };
    let mut entries = String::new();
    for (n, _) in extra {
        entries += &format!("<manifest:file-entry manifest:full-path=\"{n}\" manifest:media-type=\"text/xml\"/>");
    }
    let manifest = format!("<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"{TYPE}.{kind}\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"Object 1/\" manifest:media-type=\"{TYPE}.spreadsheet\"/><manifest:file-entry manifest:full-path=\"Object 1/content.xml\" manifest:media-type=\"text/xml\"/>{entries}</manifest:manifest>");
    let (own, inside) = (content(&body), sheet());
    let mime = format!("{TYPE}.{kind}");
    let mut parts = vec![("mimetype", mime.as_str()), ("content.xml", &own), ("Object 1/content.xml", &inside), ("ObjectReplacements/Object 1", "VCLMTF-lo-que-sea"), ("META-INF/manifest.xml", &manifest)];
    parts.extend(extra);
    Package::new(&parts).write().unwrap()
}
fn package(b: &[u8]) -> Package {
    Package::from_bytes(b.to_vec()).unwrap()
}
fn parts(b: &[u8], folder: &str) -> Vec<String> {
    let mut v: Vec<String> = package(b).names().filter(|n| n.starts_with(folder)).map(String::from).collect();
    v.sort();
    v
}
type Convert = fn(&[u8]) -> crate::ConvResult;
const PAIRS: [(&str, Convert, Convert, &str); 2] = [("text", crate::text::to_docx, crate::text::from_docx, "word"), ("presentation", crate::slides::to_pptx, crate::slides::from_pptx, "ppt")];

#[test]
fn an_object_of_odf_comes_back_as_it_was() {
    for (kind, office, back, dir) in PAIRS {
        let settings = "<office:document-settings xmlns:office=\"o\"/>";
        let b = outer(kind, &[("Object 1/settings.xml", settings), ("Object 1/Pictures/Una Foto.png", "png"), ("Object 1/Object 1/content.xml", "<nested/>")]);
        let c = office(&b).unwrap();
        assert!(c.warnings.is_empty(), "{kind}: {:?}", c.warnings);
        testdir::package::check("ODF with an object to Office", &c.bytes);
        let inside = package(&c.bytes).part(&format!("{dir}/embeddings/oleObject1.ods")).unwrap();
        assert_eq!(crate::kind(&inside), Some(crate::Kind::Sheet));
        assert!(crate::sheets::to_xlsx(&inside).is_ok());
        let r = back(&c.bytes).unwrap();
        assert!(r.warnings.is_empty(), "{kind}: {:?}", r.warnings);
        let mut q = package(&r.bytes);
        assert_eq!(q.part("Object 1/content.xml").unwrap(), sheet().as_bytes());
        assert_eq!(q.part("Object 1/settings.xml").unwrap(), settings.as_bytes());
        assert_eq!(q.part("Object 1/Object 1/content.xml").unwrap(), b"<nested/>");
        let m = String::from_utf8(q.part("META-INF/manifest.xml").unwrap()).unwrap();
        for e in ["Object 1/\"", "Object 1/content.xml\"", "Object 1/Pictures/Una Foto.png\""] {
            assert_eq!(m.matches(&format!("full-path=\"{e}")).count(), 1, "{kind} {e}: {m}");
        }
        // LibreOffice does not open an object whose manifest says another version.
        assert!(m.contains("full-path=\"Object 1/\" manifest:version=\"1.4\""), "{kind}: {m}");
        let x = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
        assert!(x.contains("<draw:object xlink:href=\"./Object 1\""), "{x}");
        // The picture LibreOffice drew is still there for it.
        assert!(package(&r.bytes).names().map(String::from).collect::<Vec<_>>().iter().any(|n| n.ends_with(".svm")));
    }
}

#[test]
fn for_office_everything_is_of_office() {
    for (kind, office, back, dir) in PAIRS {
        let c = office(&outer(kind, &[])).unwrap();
        let o = for_office(&c.bytes).expect("there is something to translate");
        testdir::package::check("a file for Office", &o);
        assert_eq!(parts(&o, &format!("{dir}/embeddings/")), [format!("{dir}/embeddings/oleobject1.xlsx")]);
        assert_eq!(format(&package(&o).part(&format!("{dir}/embeddings/oleObject1.xlsx")).unwrap()).unwrap().ext, "xlsx");
        assert_eq!(for_office(&o), None);
        // Going to ODF, it is one of ODF again.
        let r = back(&o).unwrap();
        assert!(String::from_utf8(package(&r.bytes).part("Object 1/content.xml").unwrap()).unwrap().contains("dentro"));
    }
}

#[test]
fn what_is_of_nobody_goes_byte_by_byte() {
    for (kind, office, back, dir) in PAIRS {
        let c = office(&outer(kind, &[])).unwrap();
        let mut q = package(&c.bytes);
        q.set(&format!("{dir}/embeddings/oleObject1.ods"), b"\xD0\xCF\x11\xE0 algo".to_vec());
        let r = back(&q.write().unwrap()).unwrap();
        assert_eq!(package(&r.bytes).part("Object 1").unwrap(), b"\xD0\xCF\x11\xE0 algo");
        let again = office(&r.bytes).unwrap();
        assert_eq!(package(&again.bytes).part(&format!("{dir}/embeddings/oleObject1.bin")).unwrap(), b"\xD0\xCF\x11\xE0 algo");
        testdir::package::check("an unknown object", &again.bytes);
    }
}

#[test]
fn hostile_folders() {
    let mut o = Objects::default();
    let mut read = |p: &str| Some(p.as_bytes().to_vec());
    for h in ["../x", "/etc/passwd", "http://a/b", "", ".", "./", "a/../../b", "a\\b"] {
        assert_eq!(o.at(h, &mut read), None, "{h}");
    }
    // One that never ends inside another is not gone after.
    let mut b = outer("text", &[]);
    for _ in 0..8 {
        let c = crate::text::to_docx(&b).unwrap().bytes;
        let mut q = package(&c);
        q.set("word/embeddings/oleObject1.ods", c.clone());
        b = q.write().unwrap();
        b = crate::text::from_docx(&b).unwrap().bytes;
    }
    assert_eq!(DEPTH.get(), 0);
    let left = Objects { count: 1, bytes: 10, manifest: None }.file(Some(vec![1; 11]), "");
    assert_eq!(left, None);
}

#[test]
fn pictures_nobody_can_see_are_painted() {
    for (kind, office, back, dir) in PAIRS {
        let c = office(&outer(kind, &[])).unwrap();
        let mut asked = vec![];
        let b = painted(&c.bytes, &mut |b, size| {
            asked.push((format(b).unwrap().ext, size.0.round(), size.1.round()));
            Some(b"\x89PNG\r\n\x1a\nnew".to_vec())
        })
        .expect("there is one to paint");
        assert_eq!(asked, [("ods", 227., 113.)], "{kind}");
        testdir::package::check("painted objects", &b);
        assert_eq!(package(&b).part(&format!("{dir}/media/object1.png")).unwrap(), b"\x89PNG\r\n\x1a\nnew");
        assert!(painted(&b, &mut |_, _| panic!("already painted")).is_none());
        // And back it goes with the object.
        let r = back(&b).unwrap();
        let names: Vec<String> = package(&r.bytes).names().map(String::from).collect();
        assert!(names.iter().any(|n| n.starts_with("pictures/") && n.ends_with(".png")), "{names:?}");
        // One that cannot be painted stays as it came.
        assert!(painted(&c.bytes, &mut |_, _| None).is_none());
    }
}
