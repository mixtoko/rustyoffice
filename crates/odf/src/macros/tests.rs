use super::*;
use ooxml::Package;

const NS: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:form=\"urn:oasis:names:tc:opendocument:xmlns:form:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\"";
const MORE: &str = "xmlns:script=\"urn:oasis:names:tc:opendocument:xmlns:script:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:dom=\"http://www.w3.org/2001/xml-events\"";

fn call(event: &str) -> String {
    format!("<script:event-listener script:language=\"ooo:script\" script:event-name=\"dom:{event}\" xlink:href=\"vnd.sun.star.script:Standard.M.Main?language=Basic&amp;location=document\"/>")
}
fn listeners(event: &str) -> String {
    format!("<office:event-listeners>{}</office:event-listeners>", call(event))
}
fn zip(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(vec![]));
    for (n, b) in parts {
        w.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(b).unwrap();
    }
    w.finish().unwrap().into_inner()
}
fn manifest(lines: &[(&str, &str)]) -> String {
    let l: String = lines.iter().map(|(p, t)| format!("<manifest:file-entry manifest:full-path=\"{p}\" manifest:media-type=\"{t}\"/>")).collect();
    format!("<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\">{l}</manifest:manifest>")
}
fn part(b: &[u8], n: &str) -> Vec<u8> {
    Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap()
}
fn text(b: &[u8], n: &str) -> String {
    String::from_utf8(part(b, n)).unwrap()
}

const BASIC: &[u8] = b"<?xml version=\"1.0\"?>\n<!DOCTYPE script:module>\n<script:module script:name=\"M\">Sub Main\r\nEnd Sub</script:module>\xff";
/// A file with macros of every kind. `content`: the inside of its root.
pub(crate) fn with_macros(content: &str) -> Vec<u8> {
    let m = manifest(&[("/", "x"), ("content.xml", "text/xml"), ("Basic/", ""), ("Basic/Standard/M.xml", "text/xml"), ("Scripts/python/a&amp;b.py", "application/binary"), ("META-INF/macrosignatures.xml", "")]);
    zip(&[
        ("content.xml", format!("<office:document-content {NS} {MORE}>{content}</office:document-content>").as_bytes()),
        ("META-INF/manifest.xml", m.as_bytes()),
        ("META-INF/macrosignatures.xml", b"<signed/>"),
        ("Basic/Standard/M.xml", BASIC),
        ("Basic/script-lc.xml", b"<l/>"),
        ("Dialogs/Standard/D.xml", b"<d/>"),
        ("Scripts/python/a&b.py", b"print()"),
    ])
}
/// The same without them, as it is written.
fn fresh(content: &str) -> Vec<u8> {
    zip(&[("content.xml", format!("<office:document-content {NS}>{content}</office:document-content>").as_bytes()), ("META-INF/manifest.xml", manifest(&[("/", "x"), ("content.xml", "text/xml")]).as_bytes())])
}

#[test]
fn they_go_as_they_were() {
    let from = with_macros("<office:body/>");
    assert!(any(Cursor::new(&from)));
    let to = carry(Cursor::new(&from), &fresh("<office:scripts/><office:body/>")).unwrap().bytes;
    for n in ["Basic/Standard/M.xml", "Basic/script-lc.xml", "Dialogs/Standard/D.xml", "Scripts/python/a&b.py"] {
        assert_eq!(part(&from, n), part(&to, n), "{n}");
        assert!(ooxml::archive(&to).unwrap().by_name(n).is_ok(), "{n} has other capitals");
    }
    let m = text(&to, "META-INF/manifest.xml");
    for l in ["\"Basic/\" manifest:media-type=\"\"", "\"Basic/Standard/M.xml\" manifest:media-type=\"text/xml\"", "\"Scripts/python/a&amp;b.py\" manifest:media-type=\"application/binary\"", "\"Dialogs/Standard/D.xml\""] {
        assert_eq!(m.matches(l).count(), 1, "{l}: {m}");
    }
    // Their signature would no longer be good.
    assert!(!m.contains("macrosignatures") && !Package::from_bytes(to.clone()).unwrap().exists("META-INF/macrosignatures.xml"));
    // Nothing called them: the content is the same.
    assert_eq!(text(&to, "content.xml"), text(&fresh("<office:scripts/><office:body/>"), "content.xml"));
    // Saved once more, they are there still, and once.
    let again = carry(Cursor::new(&to), &fresh("<office:body/>")).unwrap().bytes;
    assert_eq!(part(&again, "Basic/Standard/M.xml"), BASIC);
}

#[test]
fn what_calls_them_goes_too() {
    let old = format!(
        "<office:scripts>{}</office:scripts><office:body><office:spreadsheet><table:table table:name=\"A &amp; B\">{}<office:forms><form:form form:name=\"F\"><form:button form:name=\"Go\"><form:properties/>{}</form:button><form:button form:name=\"Two\">{}</form:button><form:button form:name=\"Two\">{}</form:button></form:form></office:forms><table:shapes><draw:rect draw:name=\"R\"><svg:title>t</svg:title>{}</draw:rect><draw:rect draw:name=\"L\">{}</draw:rect></table:shapes></table:table></office:spreadsheet></office:body>",
        listeners("load"),
        listeners("select"),
        listeners("click"),
        listeners("a"),
        listeners("b"),
        listeners("mouseover"),
        listeners("keydown"),
    );
    let new = |scripts: &str| fresh(&format!("{scripts}<office:body><office:spreadsheet><table:table table:name=\"A &amp; B\"><office:forms><form:form form:name=\"F\"><form:button form:name=\"Go\"><form:properties><x/></form:properties></form:button><form:button form:name=\"Two\"/></form:form></office:forms><table:shapes><draw:custom-shape draw:name=\"R\"><svg:title>t</svg:title><svg:desc/><text/></draw:custom-shape><draw:custom-shape draw:name=\"L\"/></table:shapes></table:table></office:spreadsheet></office:body>"));
    for scripts in ["", "<office:scripts/>"] {
        let to = carry(Cursor::new(with_macros(&old)), &new(scripts)).unwrap().bytes;
        let c = text(&to, "content.xml");
        let root = ooxml::tree::Tree::read(c.as_bytes()).unwrap();
        assert!(root.is_well_formed(), "{c}");
        let n = ooxml::xml::Node::read(c.as_bytes()).unwrap();
        let call = |n: &ooxml::xml::Node| n.child("event-listeners").and_then(|l| l.child("event-listener")).map(|l| (l.attr("event-name").unwrap().to_string(), l.attr("href").unwrap().to_string()));
        let main = |e: &str| Some((format!("dom:{e}"), "vnd.sun.star.script:Standard.M.Main?language=Basic&location=document".to_string()));
        assert_eq!(n.children[0].name.to_string(), "scripts");
        assert_eq!(call(&n.children[0]), main("load"));
        let mut found = vec![];
        n.walk(&mut |e| {
            if let Some(name) = e.attr("name").filter(|_| !e.is("form")) {
                found.push((name.to_string(), call(e)));
            }
        });
        // Of the two with the same name it is not known which is which.
        assert_eq!(found, [("A & B".into(), main("select")), ("Go".into(), main("click")), ("Two".into(), None), ("R".into(), main("mouseover")), ("L".into(), main("keydown"))]);
        assert!(c.contains("</form:properties><office:event-listeners") && c.contains("<svg:desc/><office:event-listeners"), "{c}");
    }
}

#[test]
fn what_is_not_as_it_should_be_does_not_go() {
    let m = manifest(&[]);
    let content = format!("<office:document-content {NS}><office:body/></office:document-content>");
    let base = |more: &[(&str, &[u8])]| zip(&[&[("content.xml", content.as_bytes()), ("META-INF/manifest.xml", m.as_bytes())], more].concat());
    let to = fresh("<office:body/>");
    let goes = |b: Vec<u8>| carry(Cursor::new(b), &to).map(|_| ()).map_err(|e| e == LOST);
    assert_eq!(goes(base(&[("Basic/M.xml", b"a")])), Ok(()));
    for n in ["Basic/../content.xml", "Basic/../../x", "Basic//x", "Basic/./x", "Scripts/a\\..\\b", "Scripts/c:x", "Scripts/a\nb"] {
        assert_eq!(goes(base(&[("Basic/M.xml", b"a"), (n, b"a")])), Err(true), "{n:?}");
    }
    assert!(!is_safe("/Basic/x") && !is_safe("") && is_safe("Scripts/python/a.b/..x.py") && is_safe("Basic/"));
    let many: Vec<(String, &[u8])> = (0..=MAX_ENTRIES).map(|i| (format!("Basic/{i}.xml"), &b"a"[..])).collect();
    let many: Vec<(&str, &[u8])> = many.iter().map(|x| (&*x.0, x.1)).collect();
    assert_eq!(goes(base(&many)), Err(true));
    assert_eq!(goes(base(&many[1..])), Ok(()));
    let large = vec![0u8; MAX_BYTES as usize + 1];
    assert_eq!(goes(base(&[("Scripts/x", &large)])), Err(true));
    assert_eq!(goes(b"PK\x03\x04 broken".to_vec()), Err(true));
    // Empty lists are not macros.
    assert!(!any(Cursor::new(base(&[("Basic/script-lc.xml", b"a"), ("Basic/Standard/script-lb.xml", b"a")]))));
    assert!(!any(Cursor::new(b"nothing".to_vec())));
}

/// A file made to take long takes what its size asks for.
#[test]
fn many_names_are_cheap() {
    let t = testdir::CpuTimer::start();
    let space: String = (0..20_000).map(|i| format!(" xmlns:n{i}=\"u\"")).collect();
    let each: String = (0..20_000).map(|i| format!("<draw:rect draw:name=\"r{i}\">{}</draw:rect>", listeners("click"))).collect();
    let old = format!("<office:document-content {NS} {MORE}{space}><office:body>{each}</office:body></office:document-content>");
    let new = format!("<office:document-content><office:body>{}</office:body></office:document-content>", (0..50_000).map(|i| format!("<draw:rect draw:name=\"r{i}\"/>")).collect::<String>());
    let _ = tie(&old, &new);
    let _ = tie(&"<a ".repeat(200_000), &new);
    let _ = tie(&"<office:scripts>".repeat(200_000), &"<draw:g draw:name=\"r1\">".repeat(200_000));
    assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
    // Nor does it write much more than it reads.
    let long: String = (0..150).map(|i| format!(" xmlns:n{i}=\"{}\"", "u".repeat(200))).collect();
    let used: String = (0..150).map(|i| format!("n{i}: ")).collect();
    let each: String = (0..20_000).map(|i| format!("<draw:rect draw:name=\"r{i}\">{}</draw:rect>", listeners(&used))).collect();
    assert!(tie(&format!("<office:document-content {NS} {MORE}{long}><office:body>{each}</office:body></office:document-content>"), &new).is_none());
}

/// Broken files and contents: anything but a panic.
#[test]
fn broken_files_do_no_harm() {
    let body = format!("<office:scripts>{}</office:scripts><office:body><draw:rect draw:name=\"é\">{}</draw:rect></office:body>", listeners("load"), listeners("click"));
    let (from, to) = (with_macros(&body), fresh("<office:body><draw:rect draw:name=\"é\"/></office:body>"));
    let (old, new) = (text(&from, "content.xml"), text(&to, "content.xml"));
    let mut seed = 7u64;
    let mut random = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    for _ in 0..20_000 {
        let mut b = from.clone();
        for _ in 0..=random(3) {
            let i = random(b.len());
            b[i] = random(256) as u8;
        }
        if let Ok(c) = carry(Cursor::new(b), &to) {
            assert!(ooxml::archive(&c.bytes).is_ok());
        }
        let mut c: Vec<char> = old.chars().collect();
        let (i, j) = (random(c.len()), random(c.len()));
        match random(3) {
            0 => c[i] = ['<', '>', '"', '/', '&', ' ', '!', 'é'][random(8)],
            1 => c.truncate(i),
            _ => drop(c.drain(i.min(j)..i.max(j))),
        }
        let c: String = c.into_iter().collect();
        let _ = tie(&c, &new);
        // What is put in is well formed, whatever it comes from.
        if let Some(Some(x)) = tie(&c, &new) {
            assert!(ooxml::tree::Tree::read(x.as_bytes()).unwrap().is_well_formed(), "{c}\n{x}");
        }
        let _ = tie(&new, &c);
    }
}
