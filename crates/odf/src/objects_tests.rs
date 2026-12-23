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
    let left = Objects { count: 1, bytes: 10, ..Default::default() }.file(Some(vec![1; 11]), "");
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

/// An ODS with a text inside, and something of nobody.
fn ods() -> Vec<u8> {
    let frame = |n: u32, what: &str| format!("<draw:frame draw:z-index=\"{n}\" table:end-cell-address=\"Uno.D6\" table:end-x=\"1cm\" table:end-y=\"0.2cm\" svg:x=\"1cm\" svg:y=\"0.1cm\" svg:width=\"6cm\" svg:height=\"3cm\">{what}</draw:frame>");
    let one = frame(1, "<draw:object xlink:href=\"./Object 1\"/><draw:image xlink:href=\"./ObjectReplacements/Object 1\"/>");
    let two = frame(2, "<draw:object-ole xlink:href=\"./Object 2\"/>");
    let body = format!("<office:spreadsheet><table:table table:name=\"Uno\"><table:table-row><table:table-cell office:value-type=\"string\"><text:p>fuera</text:p>{one}</table:table-cell><table:table-cell>{two}</table:table-cell></table:table-row></table:table></office:spreadsheet>");
    let (own, inside) = (content(&body), content("<office:text><text:p>dentro</text:p></office:text>"));
    let manifest = format!("<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"{TYPE}.spreadsheet\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"Object 1/\" manifest:media-type=\"{TYPE}.text\"/><manifest:file-entry manifest:full-path=\"Object 1/content.xml\" manifest:media-type=\"text/xml\"/></manifest:manifest>");
    let mime = format!("{TYPE}.spreadsheet");
    Package::new(&[("mimetype", mime.as_str()), ("content.xml", &own), ("Object 1/content.xml", &inside), ("Object 2", "cosas raras"), ("ObjectReplacements/Object 1", "VCLMTF-lo-que-sea"), ("META-INF/manifest.xml", &manifest)]).write().unwrap()
}
#[test]
fn a_sheet_has_them_too() {
    let c = crate::sheets::to_xlsx(&ods()).unwrap();
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    testdir::package::check("ODS with objects to Office", &c.bytes);
    let mut q = package(&c.bytes);
    assert_eq!(q.part("xl/embeddings/oleObject2.bin").unwrap(), b"cosas raras");
    let sheet = q.xml("xl/worksheets/sheet1.xml").unwrap();
    let rels = q.relationships("xl/worksheets/sheet1.xml");
    let (v, missed) = ooxml::sheet_objects::read(&mut q, None, &rels, &sheet);
    assert!(!missed && v.len() == 2, "{v:?}");
    assert_eq!((v[0].text.as_str(), v[1].text.as_str(), v[0].anchor[2], v[0].anchor[6], v[0].anchor[4]), ("opendocument.WriterDocument.1", "Package", 0, 5, 3));
    // Painted, in the two places where its picture is said.
    let mut sizes = vec![];
    let p = painted(&c.bytes, &mut |b, s| {
        sizes.push((b.len(), s));
        Some(b"\x89PNG pintado".to_vec())
    })
    .unwrap();
    testdir::package::check("painted sheet", &p);
    assert!(sizes.len() == 2 && (sizes[0].1 .0 - 170.).abs() < 2. && (sizes[0].1 .1 - 85.).abs() < 2., "{sizes:?}");
    let mut q = package(&p);
    let rels = q.relationships("xl/worksheets/sheet1.xml");
    let (w, _) = ooxml::sheet_objects::read(&mut q, None, &rels, &sheet);
    assert_eq!(w[0].picture.as_ref().unwrap().as_slice(), b"\x89PNG pintado");
    let vml = q.names().find(|n| n.ends_with(".vml")).unwrap().to_string();
    for r in q.relationships(&vml).into_values() {
        assert_eq!(q.part(&r.target).unwrap(), b"\x89PNG pintado");
    }
    // And back.
    let o = crate::sheets::from_xlsx(&p).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let mut q = package(&o.bytes);
    assert_eq!(q.part("Object 1/content.xml").unwrap(), package(&ods()).part("Object 1/content.xml").unwrap());
    assert_eq!(q.part("Object 2").unwrap(), b"cosas raras");
    let again = crate::sheets::to_xlsx(&o.bytes).unwrap();
    let mut q = package(&again.bytes);
    let rels = q.relationships("xl/worksheets/sheet1.xml");
    let sheet = q.xml("xl/worksheets/sheet1.xml").unwrap();
    let (w, _) = ooxml::sheet_objects::read(&mut q, None, &rels, &sheet);
    for (a, b) in v.iter().zip(&w) {
        assert!(a.text == b.text && a.anchor.iter().zip(b.anchor).all(|(a, b)| a.abs_diff(b) <= 1), "{a:?} {b:?}");
    }
    // Office gets a text of its own.
    let q = for_office(&c.bytes).unwrap();
    testdir::package::check("sheet for Office", &q);
    let mut q = package(&q);
    assert!(q.exists("xl/embeddings/oleObject1.docx"));
    assert!(String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap().contains("progId=\"Word.Document.12\""));
}

/// The same object 1,500 times, more than those that are read.
#[test]
fn the_uses_of_one_are_one() {
    let repeated = |b: &[u8]| {
        let mut q = package(b);
        let x = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
        q.set("content.xml", x.replace(FRAME, &FRAME.repeat(1500)).into_bytes());
        q.write().unwrap()
    };
    for (kind, office, back, dir) in PAIRS {
        let c = office(&repeated(&outer(kind, &[]))).unwrap();
        assert!(c.warnings.is_empty(), "{kind}: {:?}", c.warnings);
        assert_eq!(parts(&c.bytes, &format!("{dir}/embeddings/")).len(), 1, "{kind}");
        let mut o = package(&for_office(&c.bytes).unwrap());
        assert!(o.exists(&format!("{dir}/embeddings/oleobject1.xlsx")), "{kind}");
        let r = back(&o.write().unwrap()).unwrap();
        assert_eq!(parts(&r.bytes, "Object ").iter().filter(|n| n.ends_with("/content.xml")).count(), 1, "{kind}");
        let x = String::from_utf8(package(&r.bytes).part("content.xml").unwrap()).unwrap();
        assert_eq!(x.matches("<draw:object xlink:href=\"./Object 1\"").count(), 1500, "{kind}");
    }
}

/// The names change in one pass, and only those.
#[test]
fn moved_names() {
    let names = HashMap::from([("a.ods", "a.xlsx")]);
    assert_eq!(moved("\"embeddings/a.ods\" \"embeddings/ba.ods\" embeddings/a.ods", &names), "\"embeddings/a.xlsx\" \"embeddings/ba.ods\" embeddings/a.ods");
}
