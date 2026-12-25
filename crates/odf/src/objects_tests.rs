use super::*;

#[path = "objects_limits_tests.rs"]
mod limits;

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
        assert_eq!(q.part("Embedded 1/content.xml").unwrap(), sheet().as_bytes());
        assert_eq!(q.part("Embedded 1/settings.xml").unwrap(), settings.as_bytes());
        assert_eq!(q.part("Embedded 1/Object 1/content.xml").unwrap(), b"<nested/>");
        let m = String::from_utf8(q.part("META-INF/manifest.xml").unwrap()).unwrap();
        for e in ["Embedded 1/\"", "Embedded 1/content.xml\"", "Embedded 1/Pictures/Una Foto.png\""] {
            assert_eq!(m.matches(&format!("full-path=\"{e}")).count(), 1, "{kind} {e}: {m}");
        }
        // LibreOffice does not open an object whose manifest says another version.
        assert!(m.contains("full-path=\"Embedded 1/\" manifest:version=\"1.4\""), "{kind}: {m}");
        let x = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
        assert!(x.contains("<draw:object xlink:href=\"./Embedded 1\""), "{x}");
        // The picture LibreOffice drew is still there for it.
        assert!(package(&r.bytes).names().map(String::from).collect::<Vec<_>>().iter().any(|n| n.ends_with(".svm")));
    }
}

/// An object inside another one goes with it, whether the manifest says it or not.
#[test]
fn an_object_inside_an_object_is_not_lost() {
    let deep = |to: &str| content(&format!("<office:spreadsheet><table:table table:name=\"H\"><table:shapes><draw:frame><draw:object xlink:href=\"./{to}\"/><draw:image xlink:href=\"Pictures/a &amp; b.png\"/></draw:frame></table:shapes></table:table></office:spreadsheet>"));
    let (one, two) = (deep("Object 1"), deep("Object 7").replace("<draw:image xlink:href=\"Pictures/a &amp; b.png\"/>", ""));
    for said in [true, false] {
        for (kind, office, back, _) in PAIRS {
            let b = outer(kind, &[]);
            let mut q = package(&b);
            q.set("Object 1/content.xml", one.clone().into_bytes());
            let extra = [("Object 1/Pictures/a & b.png", "png"), ("Object 1/Object 1/content.xml", two.as_str()), ("Object 1/Object 1/styles.xml", "<x/>"), ("Object 1/Object 1/Object 7/content.xml", "<nested/>")];
            let mut entries = String::new();
            for (n, t) in extra {
                q.set(n, t.into());
                entries += &format!("<manifest:file-entry manifest:full-path=\"{}\" manifest:media-type=\"text/xml\"/>", n.replace('&', "&amp;"));
            }
            if said {
                let m = String::from_utf8(q.part("META-INF/manifest.xml").unwrap()).unwrap();
                q.set("META-INF/manifest.xml", m.replace("</manifest:manifest>", &(entries + "</manifest:manifest>")).into_bytes());
            }
            let c = office(&q.write().unwrap()).unwrap();
            let r = back(&c.bytes).unwrap().bytes;
            testdir::package::check("an object inside an object", &r);
            let mut r = package(&r);
            for (n, t) in extra {
                assert_eq!(r.part(&n.replacen("Object 1/", "Embedded 1/", 1)).ok().as_deref(), Some(t.as_bytes()), "{kind} {said}: {n}");
            }
        }
    }
}

#[test]
fn for_office_everything_is_of_office() {
    for (kind, office, back, dir) in PAIRS {
        let c = office(&outer(kind, &[])).unwrap();
        let o = for_office(&Arc::new(c.bytes.clone())).expect("there is something to translate").bytes;
        testdir::package::check("a file for Office", &o);
        assert_eq!(parts(&o, &format!("{dir}/embeddings/")), [format!("{dir}/embeddings/oleobject1.xlsx")]);
        assert_eq!(format(&package(&o).part(&format!("{dir}/embeddings/oleObject1.xlsx")).unwrap()).unwrap().ext, "xlsx");
        assert!(for_office(&Arc::new(o.clone())).is_none());
        // Going to ODF, it is one of ODF again.
        let r = back(&o).unwrap();
        assert!(String::from_utf8(package(&r.bytes).part("Embedded 1/content.xml").unwrap()).unwrap().contains("dentro"));
    }
}

#[test]
fn what_is_of_nobody_goes_byte_by_byte() {
    for (kind, office, back, dir) in PAIRS {
        let c = office(&outer(kind, &[])).unwrap();
        let mut q = package(&c.bytes);
        q.set(&format!("{dir}/embeddings/oleObject1.ods"), b"\xD0\xCF\x11\xE0 algo".to_vec());
        let r = back(&q.write().unwrap()).unwrap();
        assert_eq!(package(&r.bytes).part("Embedded 1").unwrap(), b"\xD0\xCF\x11\xE0 algo");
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
    assert!(LEFT.with_borrow(|l| l.is_none()));
    let left = Objects { count: 1, bytes: 10, ..Default::default() }.file(Some(vec![1; 11]), "");
    assert_eq!(left, None);
}

#[test]
fn pictures_nobody_can_see_say_what_they_are_of() {
    for (kind, office, back, _) in PAIRS {
        let c = Arc::new(office(&outer(kind, &[])).unwrap().bytes);
        let asked = std::sync::Mutex::new(vec![]);
        let b = stand_in::painted(&c, &|b, size| {
            asked.lock().unwrap().push((format(b).unwrap().ext, size.0.round(), size.1.round()));
            Some(b"\x89PNG\r\n\x1a\nnew".to_vec())
        })
        .bytes
        .expect("there is one to paint");
        assert_eq!(asked.into_inner().unwrap(), [("ods", 227., 114.)], "{kind}");
        testdir::package::check("painted objects", &b);
        let b = Arc::new(b);
        assert!(stand_in::painted(&b, &|_, _| panic!("already painted")).bytes.is_none());
        // And back it goes with the object.
        let r = back(&b).unwrap();
        let names: Vec<String> = package(&r.bytes).names().map(String::from).collect();
        assert!(names.iter().any(|n| n.starts_with("pictures/") && n.ends_with(".png")), "{names:?}");
        // One that is not touched goes back as it came.
        let r = back(&c).unwrap();
        let mut q = package(&r.bytes);
        let svm = q.names().find(|n| n.ends_with(".svm")).unwrap().to_string();
        assert_eq!(q.part(&svm).unwrap(), b"VCLMTF-lo-que-sea", "{kind}");
    }
}

/// The frame of an object, with its number and what goes in it and before its closing.
fn frame(n: usize, attrs: &str, picture: bool) -> String {
    let i = if picture { format!("<draw:image xlink:href=\"./ObjectReplacements/Object {n}\"/>") } else { String::new() };
    format!("<draw:frame svg:width=\"8cm\" svg:height=\"4cm\" {attrs}><draw:object xlink:href=\"./Object {n}\"/>{i}</draw:frame>")
}
/// A document with those objects (type and content), `styles` and a body of its kind.
fn several(kind: &str, objects: &[(&str, String)], styles: &str, body: &str) -> Vec<u8> {
    let body = match kind {
        "text" => format!("<office:text>{body}</office:text>"),
        "graphics" => format!("<office:drawing><draw:page draw:name=\"a\">{body}</draw:page></office:drawing>"),
        _ => format!("<office:presentation><draw:page draw:name=\"a\">{body}</draw:page></office:presentation>"),
    };
    let extra = " xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\"";
    let own = content(&body).replacen("<office:body>", &format!("<office:automatic-styles>{styles}</office:automatic-styles><office:body>"), 1).replacen(NS, &format!("{NS}{extra}"), 1);
    let mut entries = String::new();
    let mut q = Package::new(&[("mimetype", &format!("{TYPE}.{kind}")), ("content.xml", &own)]);
    for (i, (t, x)) in objects.iter().enumerate() {
        let n = i + 1;
        entries += &format!("<manifest:file-entry manifest:full-path=\"Object {n}/\" manifest:media-type=\"{TYPE}.{t}\"/><manifest:file-entry manifest:full-path=\"Object {n}/content.xml\" manifest:media-type=\"text/xml\"/>");
        q.set(&format!("Object {n}/content.xml"), x.clone().into_bytes());
        q.set(&format!("ObjectReplacements/Object {n}"), b"VCLMTF".to_vec());
    }
    q.set("META-INF/manifest.xml", format!("<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"{TYPE}.{kind}\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/>{entries}</manifest:manifest>").into_bytes());
    q.write().unwrap()
}
fn text_of(b: &[u8], n: &str) -> String {
    String::from_utf8(package(b).part(n).unwrap()).unwrap()
}
const MATH: &str = "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><msup><mi>x</mi><mn>2</mn></msup></math>";
fn odd_chart() -> String {
    content("<office:chart><chart:chart xmlns:chart=\"urn:oasis:names:tc:opendocument:xmlns:chart:1.0\" chart:class=\"chart:raro\"/></office:chart>")
}

#[test]
fn a_formula_beside_an_object() {
    let b = several("text", &[("spreadsheet", sheet()), ("formula", MATH.into())], "", &format!("<text:p>a{}{}</text:p>", frame(1, "text:anchor-type=\"as-char\"", true), frame(2, "text:anchor-type=\"as-char\"", true)));
    let c = crate::text::to_docx(&b).unwrap();
    let r = crate::text::from_docx(&c.bytes).unwrap();
    let x = text_of(&r.bytes, "content.xml");
    for h in ["Object 1", "Embedded 1"] {
        assert!(x.contains(&format!("\"./{h}\"")), "{x}");
    }
    assert_eq!(text_of(&r.bytes, "Object 1/content.xml").matches("math").count(), 2);
    assert!(text_of(&r.bytes, "Embedded 1/content.xml").contains("dentro"));
}

/// What only LibreOffice understands goes back as it was, not as something nobody can open.
#[test]
fn formulas_and_odd_charts_stay_of_odf() {
    let objects = [("formula", MATH.to_string()), ("chart", odd_chart()), ("spreadsheet", sheet()), ("base", content("<office:database/>"))];
    for (kind, office, back) in [("presentation", crate::slides::to_pptx as Convert, crate::slides::from_pptx as Convert), ("graphics", crate::slides::to_pptx, crate::slides::from_pptx_drawing), ("text", crate::text::to_docx, crate::text::from_docx)] {
        let text = kind == "text";
        let body: String = (1..=4).map(|n| if text { format!("<text:p>{}</text:p>", frame(n, "text:anchor-type=\"as-char\"", true)) } else { frame(n, "svg:x=\"1cm\" svg:y=\"1cm\"", true) }).collect();
        let c = office(&several(kind, &objects, "", &body)).unwrap();
        testdir::package::check("odd objects", &c.bytes);
        let r = back(&c.bytes).unwrap();
        let x = text_of(&r.bytes, "content.xml");
        assert!(!x.contains("draw:object-ole") && x.matches("<draw:object ").count() == 4, "{kind}: {x}");
        let all = parts(&r.bytes, "");
        let inside: Vec<String> = all.iter().filter(|n| n.ends_with("/content.xml")).map(|n| text_of(&r.bytes, n)).collect();
        for t in ["<mi", "chart:raro", "dentro", "office:database"] {
            assert_eq!(inside.iter().filter(|x| x.contains(t)).count(), 1, "{kind} {t}: {all:?}");
        }
    }
}

/// Sheets of several megabytes and a picture that is not of theirs.
#[test]
fn large_objects_leave_room_for_the_rest() {
    let big = |n: usize| sheet().replace("dentro", &format!("dentro {n} {}", "x".repeat(5 << 20)));
    let objects: Vec<_> = (0..5).map(|n| ("spreadsheet", big(n))).collect();
    let body: String = (1..=5).map(|n| format!("<text:p>{}</text:p>", frame(n, "text:anchor-type=\"as-char\"", true))).collect();
    let photo = "<text:p><draw:frame text:anchor-type=\"as-char\" svg:width=\"1cm\" svg:height=\"1cm\"><draw:image xlink:href=\"Pictures/a.png\"/></draw:frame></text:p>";
    let mut q = package(&several("text", &objects, "", &(body + photo)));
    q.set("Pictures/a.png", stand_in::NO_PICTURE.to_vec());
    let r = crate::text::from_docx(&crate::text::to_docx(&q.write().unwrap()).unwrap().bytes).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    assert_eq!(parts(&r.bytes, "embedded ").iter().filter(|n| n.ends_with("/content.xml")).count(), 5);
    // A dot that is of nobody is a picture like any other.
    assert_eq!(parts(&r.bytes, "pictures/").iter().filter(|n| n.ends_with(".png")).count(), 1);
}

#[test]
fn each_without_a_picture_is_seen_as_its_own() {
    let objects: Vec<_> = (0..3).map(|n| ("spreadsheet", sheet().replace("dentro", &format!("dentro {n}")))).collect();
    for (kind, office, back, dir) in PAIRS {
        let body: String = (1..=3).map(|n| frame(n, "", false)).collect();
        let body = if kind == "text" { format!("<text:p>{body}</text:p>") } else { body };
        let c = Arc::new(office(&several(kind, &objects, "", &body)).unwrap().bytes);
        let seen = std::sync::Mutex::new(vec![]);
        let b = stand_in::painted(&c, &|b, _| {
            let mut seen = seen.lock().unwrap();
            seen.push(package(b).part("content.xml").unwrap());
            Some(format!("\x7f{}", seen.len()).into_bytes())
        });
        let mut seen = seen.into_inner().unwrap();
        seen.sort();
        seen.dedup();
        assert_eq!((seen.len(), parts(&b.bytes.unwrap(), &format!("{dir}/media/")).len()), (3, 3), "{kind}");
        // They go back without one, and not with a dot.
        let r = back(&c).unwrap();
        let x = text_of(&r.bytes, "content.xml");
        assert!(!x.contains("<draw:image") && parts(&r.bytes, "pictures/").is_empty(), "{kind}: {x}");
        assert_eq!(x.matches("<draw:object ").count(), 3);
    }
}

#[test]
fn the_frame_keeps_its_line_and_its_turn() {
    let style = "<style:style style:name=\"g\" style:family=\"graphic\"><style:graphic-properties fo:border=\"2pt solid #ff0000\" draw:stroke=\"solid\" svg:stroke-width=\"2pt\" svg:stroke-color=\"#ff0000\" draw:fill=\"solid\" draw:fill-color=\"#00ff00\"/></style:style>";
    let attrs = "draw:style-name=\"g\" text:anchor-type=\"paragraph\" draw:transform=\"rotate (0.5) translate (5cm 5cm)\"";
    for (kind, office, back, dir) in PAIRS {
        let f = frame(1, attrs, true);
        let body = if kind == "text" { format!("<text:p>a{f}</text:p>") } else { f };
        let c = office(&several(kind, &[("spreadsheet", sheet())], style, &body)).unwrap();
        testdir::package::check("turned object", &c.bytes);
        let r = back(&c.bytes).unwrap();
        let again = office(&r.bytes).unwrap();
        for b in [&c.bytes, &again.bytes] {
            let x = text_of(b, if dir == "word" { "word/document.xml" } else { "ppt/slides/slide1.xml" });
            if dir == "word" {
                assert!(x.contains("rotation:331.35") && x.contains("strokecolor=\"#ff0000\" strokeweight=\"2.00pt\""), "{x}");
            } else {
                let p = &x[x.find("<p:pic>").unwrap()..];
                assert!(p.contains("rot=\"1988") && p.contains("00FF00") && p.contains("<a:ln w=\"254"), "{p}");
            }
        }
        let x = text_of(&r.bytes, "content.xml");
        assert!(["rotate (0.5", "rotate (0.4999", "rotate (-5.783"].iter().any(|r| x.contains(r)), "{x}");
        assert!(x.contains("ff0000") && (kind == "text" || x.contains("00ff00")), "{x}");
    }
}

#[test]
fn in_a_group_of_a_text_it_is_said() {
    let g = format!("<text:p><draw:g text:anchor-type=\"paragraph\">{}<draw:rect svg:x=\"0cm\" svg:y=\"0cm\" svg:width=\"1cm\" svg:height=\"1cm\"/></draw:g></text:p>", frame(1, "svg:x=\"1cm\" svg:y=\"1cm\"", true));
    let c = crate::text::to_docx(&several("text", &[("spreadsheet", sheet())], "", &g)).unwrap();
    assert!(c.warnings.iter().any(|w| w.contains("objetos incrustados")), "{:?}", c.warnings);
}

/// Each level uses the next one many times: every content is translated once, and all of them have
/// one limit.
#[test]
fn many_inside_many() {
    let mut b = crate::text::to_docx(&outer("text", &[])).unwrap().bytes;
    let document = text_of(&b, "word/document.xml");
    let (i, j) = (document.find("<w:object").unwrap(), document.find("</w:object>").unwrap() + 11);
    let rels = text_of(&b, "word/_rels/document.xml.rels");
    let id = |t: &str| t.split_once("oleObject1.ods").and_then(|(a, _)| a.rsplit_once("Id=\"")).map(|x| x.1.split('"').next().unwrap().to_string()).unwrap();
    let id = id(&rels);
    for level in 0..4 {
        let mut q = package(&b);
        let one = b.clone();
        let mut all = String::new();
        let mut more = String::new();
        for n in 0..12 {
            // As different files: only their content is the same, or not even that.
            let mut own = package(&one);
            own.set("docProps/n.txt", format!("{level} {}", n % 6).into_bytes());
            q.set(&format!("word/embeddings/n{n}.docx"), own.write().unwrap());
            more += &format!("<Relationship Id=\"n{n}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/package\" Target=\"embeddings/n{n}.docx\"/>");
            all += &document[i..j].replace(&format!("\"{id}\""), &format!("\"n{n}\""));
        }
        q.set("word/document.xml", format!("{}{all}{}", &document[..i], &document[j..]).into_bytes());
        q.set("word/_rels/document.xml.rels", rels.replace("</Relationships>", &format!("{more}</Relationships>")).into_bytes());
        b = q.write().unwrap();
    }
    let t = testdir::CpuTimer::start();
    let r = crate::text::from_docx(&b).unwrap();
    assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
    assert_eq!(text_of(&r.bytes, "content.xml").matches("<draw:object").count(), 12);
    assert!(LEFT.with_borrow(|l| l.is_none()));
    // Together they have a limit; what does not fit goes as it came.
    let _all = Work::begin();
    LEFT.with_borrow_mut(|l| l.as_mut().unwrap().count = 1);
    assert!(translated(Kind::Text, &crate::text::to_docx(&outer("text", &[])).unwrap().bytes, false).is_some());
    assert!(translated(Kind::Text, &b, false).is_none());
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
        let mut o = package(&for_office(&Arc::new(c.bytes.clone())).unwrap().bytes);
        assert!(o.exists(&format!("{dir}/embeddings/oleobject1.xlsx")), "{kind}");
        let r = back(&o.write().unwrap()).unwrap();
        assert_eq!(parts(&r.bytes, "embedded ").iter().filter(|n| n.ends_with("/content.xml")).count(), 1, "{kind}");
        let x = String::from_utf8(package(&r.bytes).part("content.xml").unwrap()).unwrap();
        assert_eq!(x.matches("<draw:object xlink:href=\"./Embedded 1\"").count(), 1500, "{kind}");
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
    let ooxml::sheet_objects::Found { objects: v, missed, unseen } = ooxml::sheet_objects::read(&mut q, None, &rels, &sheet, &mut ooxml::shared_parts::SharedParts::new(1 << 30));
    assert!(!missed && !unseen && v.len() == 2, "{v:?}");
    assert_eq!((v[0].text.as_str(), v[1].text.as_str(), v[0].anchor[2], v[0].anchor[6], v[0].anchor[4]), ("Word.OpenDocumentText.12", "Package", 0, 5, 3));
    // Painted, in the two places where its picture is said.
    let sizes = std::sync::Mutex::new(vec![]);
    let p = stand_in::painted(&Arc::new(c.bytes.clone()), &|b, s| {
        sizes.lock().unwrap().push((b.len(), s));
        Some(b"\x89PNG pintado".to_vec())
    });
    let (p, mut sizes) = (p.bytes.unwrap(), sizes.into_inner().unwrap());
    sizes.sort_by(|a, b| b.1 .0.total_cmp(&a.1 .0));
    testdir::package::check("painted sheet", &p);
    assert!(sizes.len() == 2 && (sizes[0].1 .0 - 170.).abs() < 2. && (sizes[0].1 .1 - 85.).abs() < 2., "{sizes:?}");
    let mut q = package(&p);
    let rels = q.relationships("xl/worksheets/sheet1.xml");
    let w = ooxml::sheet_objects::read(&mut q, None, &rels, &sheet, &mut ooxml::shared_parts::SharedParts::new(1 << 30)).objects;
    assert_eq!(w[0].picture.as_ref().unwrap().as_slice(), b"\x89PNG pintado");
    let vml = q.names().find(|n| n.ends_with(".vml")).unwrap().to_string();
    for r in q.relationships(&vml).into_values() {
        assert_eq!(q.part(&r.target).unwrap(), b"\x89PNG pintado");
    }
    // And back.
    let o = crate::sheets::from_xlsx(&p).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let mut q = package(&o.bytes);
    assert_eq!(q.part("Embedded 1/content.xml").unwrap(), package(&ods()).part("Object 1/content.xml").unwrap());
    assert_eq!(q.part("Embedded 2").unwrap(), b"cosas raras");
    let again = crate::sheets::to_xlsx(&o.bytes).unwrap();
    let mut q = package(&again.bytes);
    let rels = q.relationships("xl/worksheets/sheet1.xml");
    let sheet = q.xml("xl/worksheets/sheet1.xml").unwrap();
    let w = ooxml::sheet_objects::read(&mut q, None, &rels, &sheet, &mut ooxml::shared_parts::SharedParts::new(1 << 30)).objects;
    for (a, b) in v.iter().zip(&w) {
        assert!(a.text == b.text && a.anchor.iter().zip(b.anchor).all(|(a, b)| a.abs_diff(b) <= 1), "{a:?} {b:?}");
    }
    // Not touched, the picture of LibreOffice is still there, and none for the one without.
    let mut q = package(&crate::sheets::from_xlsx(&c.bytes).unwrap().bytes);
    let pictures: Vec<String> = q.names().filter(|n| n.starts_with("pictures/")).map(String::from).collect();
    assert_eq!(pictures.len(), 1, "{pictures:?}");
    assert_eq!(q.part(&pictures[0]).unwrap(), b"VCLMTF-lo-que-sea");
    // Office gets a text of its own.
    let q = for_office(&Arc::new(c.bytes.clone())).unwrap().bytes;
    testdir::package::check("sheet for Office", &q);
    let mut q = package(&q);
    assert!(q.exists("xl/embeddings/oleObject1.docx"));
    assert!(String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap().contains("progId=\"Word.Document.12\""));
}

/// A part inside that nobody can read would spoil the whole file: the object goes whole, as it was.
#[test]
fn an_object_with_a_damaged_part_stays_whole() {
    let b = outer("presentation", &[("Object 1/settings.xml", "<office:document-settings xmlns:office=\"o\"/>")]);
    let c = crate::slides::to_pptx(&b).unwrap();
    let mut inside = package(&package(&c.bytes).part("ppt/embeddings/oleObject1.ods").unwrap());
    for bad in [&b"<office:document-settings xmlns:office=\"o\" a=\"\xFF\"/>"[..], b"<office:document-settings xmlns:office=\"o\">", b"<other:a/>"] {
        inside.set("settings.xml", bad.to_vec());
        let data = inside.write().unwrap();
        let mut q = package(&c.bytes);
        q.set("ppt/embeddings/oleObject1.ods", data.clone());
        let r = crate::slides::from_pptx(&q.write().unwrap()).unwrap();
        testdir::package::check("an ODP with a damaged object", &r.bytes);
        let mut q = package(&r.bytes);
        assert!(!q.exists("Embedded 1/settings.xml"));
        assert_eq!(q.part("Embedded 1").unwrap(), data);
    }
}
#[test]
fn a_doctype_is_only_read_at_the_start() {
    let good = ["<?xml version=\"1.0\"?>\n<!DOCTYPE math PUBLIC \"-//W3C\" \"a.dtd\">\n<math><mi>x</mi></math>", "<!-- old --><!DOCTYPE math><math/>", "<math/>"];
    assert!(good.iter().all(|s| closes_all(s.as_bytes())));
    let bad = ["<math><!DOCTYPE x><mi>x</mi></math>", "<?xml version=\"1.0\"?><math><mo>=</mo><!DOCTYPE x [<!ENTITY a \"aaaa\">]></math>", "<math/><!DOCTYPE x>"];
    assert!(bad.iter().all(|s| !closes_all(s.as_bytes())));
}
