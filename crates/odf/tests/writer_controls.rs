//! The controls of the forms of LibreOffice Writer: they cannot be filled in here, but they are seen
//! and they go back to the ODT.
use odf::text::{from_docx, to_docx};

const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:form="urn:oasis:names:tc:opendocument:xmlns:form:1.0" xmlns:number="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0" xmlns:script="urn:oasis:names:tc:opendocument:xmlns:script:1.0" xmlns:ooo="http://openoffice.org/2004/office""#;
const AUTOS: &str = r##"<style:style style:name="g" style:family="graphic"><style:graphic-properties fo:border="0.06pt solid #ff0000" fo:background-color="#ffffc0" style:vertical-pos="from-top" style:horizontal-pos="from-left"/></style:style><style:style style:name="d" style:family="graphic" style:data-style-name="N1"><style:graphic-properties/></style:style><style:style style:name="p" style:family="paragraph"><style:paragraph-properties fo:text-align="center"/><style:text-properties fo:color="#0000ff" fo:font-size="14pt" fo:font-weight="bold"/></style:style><number:date-style style:name="N1"><number:year number:style="long"/><number:text>/</number:text><number:month number:style="long"/><number:text>/</number:text><number:day number:style="long"/></number:date-style>"##;
const FORM: &str = r#"<form:form form:name="Order" form:control-implementation="ooo:com.sun.star.form.component.Form">"#;

fn odt(forms: &str, body: &str) -> Vec<u8> {
    let content = format!(r#"<office:document-content {NS} office:version="1.3"><office:automatic-styles>{AUTOS}</office:automatic-styles><office:body><office:text><office:forms form:automatic-focus="false">{forms}</office:forms>{body}</office:text></office:body></office:document-content>"#);
    let mut q = ooxml::Package::new(&[]);
    q.set("mimetype", b"application/vnd.oasis.opendocument.text".to_vec());
    q.set("content.xml", content.into_bytes());
    q.set("styles.xml", format!("<office:document-styles {NS} office:version=\"1.3\"><office:styles/></office:document-styles>").into_bytes());
    q.write().unwrap()
}
/// A line with the drawing of a control, with that style.
fn line(id: &str, style: &str) -> String {
    format!(r#"<text:p>x<draw:control text:anchor-type="as-char" draw:name="Control {id}" draw:style-name="{style}" draw:text-style-name="p" svg:width="5cm" svg:height="1cm" draw:control="{id}"/></text:p>"#)
}
fn part(file: &[u8], name: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(file.to_vec()).unwrap().part(name).unwrap()).unwrap()
}
fn content(docx: &[u8]) -> String {
    part(&from_docx(docx).unwrap().bytes, "content.xml")
}
/// The pictures of a DOCX, as text.
fn pictures(docx: &[u8]) -> String {
    let mut q = ooxml::Package::from_bytes(docx.to_vec()).unwrap();
    let names: Vec<String> = q.names().filter(|n| n.ends_with(".svg")).map(String::from).collect();
    names.iter().map(|n| String::from_utf8(q.part(n).unwrap()).unwrap()).collect()
}
fn changed(docx: &[u8], f: impl Fn(String) -> String) -> Vec<u8> {
    let mut q = ooxml::Package::from_bytes(docx.to_vec()).unwrap();
    let x = f(part(docx, "word/document.xml"));
    q.set("word/document.xml", x.into_bytes());
    q.write().unwrap()
}
fn all_in(x: &str, wanted: &[&str]) {
    for w in wanted {
        assert!(x.contains(w), "{w} in {x}");
    }
}
/// Each drawing has its control, and there is no other.
fn tied(x: &str) -> usize {
    let ids = |k: &str| {
        let mut v: Vec<&str> = x.split(k).skip(1).map(|r| r.split('"').next().unwrap()).collect();
        v.sort_unstable();
        v
    };
    let (drawn, there) = (ids(" draw:control=\""), ids(" xml:id=\""));
    assert_eq!(drawn, there, "{x}");
    let mut once = there.clone();
    once.dedup();
    assert_eq!(once.len(), there.len(), "{x}");
    there.len()
}
fn two_forms() -> (String, String) {
    let forms = format!(
        r#"{FORM}<form:button form:name="send" xml:id="c1" form:id="c1" form:label="Send it" form:control-implementation="ooo:com.sun.star.form.component.CommandButton"/><form:checkbox form:name="yes" xml:id="c2" form:id="c2" form:label="I agree" form:current-state="checked"/><form:listbox form:name="which" xml:id="c3" form:id="c3" form:bound-column="1"><form:option form:label="Alpha" form:value="1"/><form:option form:label="Beta" form:value="2" form:current-selected="true"/></form:listbox><form:form form:name="Inner"><form:date form:name="day" xml:id="c4" form:id="c4" form:current-value="2026-03-09"/></form:form></form:form><form:form form:name="Second"><form:password form:name="secret" xml:id="c5" form:id="c5" form:value="hunter2" form:echo-char="*"/></form:form>"#
    );
    (forms, ["c1", "c2", "c3"].map(|c| line(c, "g")).concat() + &line("c4", "d") + &line("c5", "g"))
}

#[test]
fn they_go_back_with_all_that_they_have() {
    let (forms, body) = two_forms();
    let c = to_docx(&odt(&forms, &body)).unwrap();
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    let back = from_docx(&c.bytes).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    let x = part(&back.bytes, "content.xml");
    assert_eq!(tied(&x), 5);
    all_in(&x, &[
        "<office:text><office:forms ", r#"xmlns:ooo="http://openoffice.org/2004/office""#, r#"form:name="send""#, r#"form:label="Send it""#, r#"form:current-state="checked""#,
        r#"<form:option form:label="Beta" form:value="2" form:current-selected="true">"#, r#"form:value="hunter2""#, r#"draw:name="Control c1""#, r#"svg:width="141.73pt""#,
        r##"fo:border="0.06pt solid #ff0000""##, r##"fo:background-color="#ffffc0""##, r##"fo:color="#0000ff""##, r#"fo:text-align="center""#, "<number:text>/</number:text>",
    ]);
    // The one that is inside of another still is, and after its controls.
    let at = |k: &str| x.find(k).unwrap_or_else(|| panic!("{k} in {x}"));
    assert!(at("form:name=\"Order\"") < at("form:name=\"which\"") && at("form:name=\"which\"") < at("form:name=\"Inner\"") && at("form:name=\"Inner\"") < at("form:name=\"day\""));
    let inner = &x[at("form:name=\"day\"")..at("form:name=\"Second\"")];
    assert_eq!(inner.matches("</form:form>").count(), 2, "{inner}");
    assert_eq!(x.matches("<form:form ").count(), 3, "{x}");
    // Nor is there any picture of them.
    let mut q = ooxml::Package::from_bytes(back.bytes).unwrap();
    assert!(!q.names().any(|n| n.starts_with("Pictures/")));
    // It is the same once more.
    let again = content(&to_docx(&q.write().unwrap()).unwrap().bytes);
    let forms = |x: &str| x.split("<office:forms").nth(1).unwrap().split("</office:forms>").next().unwrap().to_string();
    assert_eq!(forms(&again), forms(&x));
}

#[test]
fn they_are_seen_but_not_what_a_password_has() {
    let (forms, body) = two_forms();
    let docx = to_docx(&odt(&forms, &body)).unwrap().bytes;
    let seen = pictures(&docx);
    all_in(&seen, &["Send it", "I agree", "Beta", "2026/03/09", "********", "#FF0000", "#FFFFC0", "#0000FF"]);
    assert!(!seen.contains("hunter2"));
}

#[test]
fn a_copy_is_another_one_and_a_deleted_one_leaves_nothing() {
    let (forms, body) = two_forms();
    let docx = to_docx(&odt(&forms, &body)).unwrap().bytes;
    let twice = content(&changed(&docx, |x| {
        let (a, b) = (x.find("<w:p>").or(x.find("<w:p ")).unwrap(), x.rfind("</w:p>").unwrap() + 6);
        format!("{}{}{}", &x[..b], &x[a..b], &x[b..])
    }));
    assert_eq!((tied(&twice), twice.matches("<form:form ").count()), (10, 3));
    let less = content(&changed(&docx, |x| {
        let a = x.rfind("<w:drawing>").unwrap();
        let b = x.rfind("</w:drawing>").unwrap() + 12;
        format!("{}{}", &x[..a], &x[b..])
    }));
    assert_eq!((tied(&less), less.matches("<form:form ").count()), (4, 2));
    assert!(!less.contains("hunter2") && !less.contains("\"Second\""));
    let none = content(&changed(&docx, |x| {
        let (a, b) = (x.find("<w:drawing>").unwrap(), x.rfind("</w:drawing>").unwrap() + 12);
        format!("{}{}", &x[..a], &x[b..])
    }));
    assert!(!none.contains("office:forms"));
}

#[test]
fn those_of_a_group_go_back_in_it() {
    let one = |id: &str, y: u32| format!(r#"<draw:control draw:name="In {id}" draw:style-name="g" svg:x="1cm" svg:y="{y}cm" svg:width="3cm" svg:height="1cm" draw:control="{id}"/>"#);
    let body = format!(r#"<text:p>x<draw:g text:anchor-type="paragraph" draw:style-name="g">{}{}</draw:g></text:p>"#, one("c1", 1), one("c2", 3));
    let forms = format!(r#"{FORM}<form:button form:name="a" xml:id="c1" form:label="First"/><form:checkbox form:name="b" xml:id="c2" form:label="Next"/></form:form>"#);
    let c = to_docx(&odt(&forms, &body)).unwrap();
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    all_in(&pictures(&c.bytes), &["First", "Next"]);
    let x = content(&c.bytes);
    assert_eq!(tied(&x), 2);
    let group = x.split("<draw:g ").nth(1).unwrap().split("</draw:g>").next().unwrap();
    assert_eq!(group.matches("<draw:control ").count(), 2, "{group}");
    all_in(group, &[r#"draw:name="In c1""#, r#"svg:y="3cm""#]);
}

#[test]
fn another_picture_in_its_place_is_only_a_picture() {
    let (forms, body) = two_forms();
    let docx = to_docx(&odt(&forms, &body)).unwrap().bytes;
    let mut q = ooxml::Package::from_bytes(docx).unwrap();
    let names: Vec<String> = q.names().filter(|n| n.ends_with(".svg")).map(String::from).collect();
    for n in names {
        q.set(&n, br#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><rect width="9" height="9"/></svg>"#.to_vec());
    }
    let x = content(&q.write().unwrap());
    assert!(!x.contains("draw:control") && !x.contains("office:forms") && x.contains("<draw:image "), "{x}");
}

#[test]
fn what_is_not_kept_is_told() {
    let said = |forms: &str, body: &str| to_docx(&odt(forms, body)).unwrap().warnings;
    let button = |more: &str, inside: &str| format!(r#"{FORM}<form:button form:name="b" xml:id="c1" form:label="Go"{more}>{inside}</form:button></form:form>"#);
    assert!(said(&button("", ""), &line("c1", "g")).is_empty());
    let deeds = [button(r#" xlink:href="https://example.org/""#, ""), button("", r#"<office:event-listeners><script:event-listener script:language="ooo:script" script:event-name="form:performaction" xlink:href="vnd.sun.star.script:a.b.c?language=Basic&amp;location=document"/></office:event-listeners>"#)];
    for f in deeds {
        let docx = to_docx(&odt(&f, &line("c1", "g"))).unwrap();
        assert_eq!(docx.warnings.len(), 1, "{:?}", docx.warnings);
        let x = content(&docx.bytes);
        assert!(tied(&x) == 1 && !x.contains("example.org") && !x.contains("vnd.sun.star"), "{x}");
    }
    // One without its drawing, one without its control and one too big.
    assert_eq!(said(&button("", ""), "<text:p>x</text:p>").len(), 1);
    assert_eq!(said("", &line("c1", "g")).len(), 1);
    let big = "x".repeat(70_000);
    let v = to_docx(&odt(&format!(r#"{FORM}<form:text xml:id="c1" form:value="{big}"/><form:text xml:id="c2" form:value="small"/></form:form>"#), &(line("c1", "g") + &line("c2", "g")))).unwrap();
    assert_eq!(v.warnings.len(), 1);
    assert_eq!(tied(&content(&v.bytes)), 1);
    // And with too many forms one inside another, those of the first ones stay.
    let deep = format!(r#"{FORM}<form:text xml:id="c1"/>{}<form:text xml:id="c2"/>{}</form:form>"#, "<form:form>".repeat(40), "</form:form>".repeat(40));
    let v = to_docx(&odt(&deep, &(line("c1", "g") + &line("c2", "g")))).unwrap();
    assert_eq!((v.warnings.len(), tied(&content(&v.bytes))), (1, 1));
}

/// What a DOCX says that is kept is looked at again.
#[test]
fn a_docx_cannot_bring_anything() {
    let (forms, body) = two_forms();
    let docx = to_docx(&odt(&forms, &body)).unwrap().bytes;
    let with = |kept: &str| {
        let kept = kept.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
        content(&changed(&docx, |x| {
            let a = x.find(" ro:control=\"").unwrap() + 13;
            let b = a + x[a..].find('"').unwrap();
            format!("{}{kept}{}", &x[..a], &x[b..])
        }))
    };
    let x = with(r#"1 0 <form:form form:name="F" xlink:href="https://example.org/"><office:event-listeners/></form:form><form:button form:name="evil" xlink:href="https://example.org/" form:image-data="https://example.org/"><script:event-listener xlink:href="https://example.org/"/></form:button><style:graphic-properties fo:border="none" xlink:href="https://example.org/"/><draw:object xlink:href="https://example.org/"/><number:date-style><draw:image xlink:href="https://example.org/"/></number:date-style>"#);
    assert!(x.contains("\"evil\"") && !x.contains("example.org") && !x.contains("event-listener"), "{x}");
    assert_eq!(tied(&x), 5);
    let deep = format!("1 0 {}", "<form:form>".repeat(5000));
    let long = format!("1 0 <form:form></form:form><form:text form:value=\"{}\"/>", "x".repeat(300_000));
    let many = format!("1 {} {}<form:text/>", vec!["0"; 100].join("."), "<form:form></form:form>".repeat(100));
    for bad in ["", "1", "1 0", "1 0 ", "x 0 <form:form/><form:text/>", "1 0 <form:text/>", "1 0 <form:form/>", "1 0 <form:form", "1 0 </r><r>", &deep, &long, &many] {
        let x = with(bad);
        assert_eq!(tied(&x), 4, "{}", &bad[..bad.len().min(60)]);
        // It is still seen.
        assert_eq!(x.matches("<draw:image ").count(), 1);
    }
}

/// Many drawings of one long control, styles with thousands of attributes and hours that there are not.
#[test]
fn a_hostile_file_takes_neither_memory_nor_time() {
    let start = std::time::Instant::now();
    let long = "a".repeat(50_000);
    let forms = format!(r#"{FORM}<form:textarea form:name="t" xml:id="c1" form:id="c1" form:current-value="{long}"/><form:time form:name="h" xml:id="c2" form:id="c2" form:current-value="PT99999999999999H99999999999M1S"/></form:form>"#);
    let made = to_docx(&odt(&forms, &(line("c2", "g") + &line("c1", "g").repeat(5_000)))).unwrap();
    let x = part(&made.bytes, "word/document.xml");
    assert!(x.len() < 20 << 20, "{}", x.len());
    assert!(x.contains("ro:control=") && !made.warnings.is_empty());
    let many: String = (0..20_000).map(|i| format!(" fo:x{}=\"{}\"", "abcdefghij".chars().cycle().skip(i % 10).take(1 + i / 10 % 200).collect::<String>() + &"k".repeat(i / 2_000), "v".repeat(200))).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    let body = format!(r#"<text:p><draw:control text:anchor-type="as-char" draw:style-name="many" svg:width="5cm" svg:height="1cm" draw:control="c2"/></text:p>"#);
    let file = odt(&forms, &body);
    let mut q = ooxml::Package::from_bytes(file).unwrap();
    let c = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
    q.set("content.xml", c.replacen("</office:automatic-styles>", &format!(r#"<style:style style:name="many" style:family="graphic"><style:graphic-properties{many}/></style:style></office:automatic-styles>"#), 1).into_bytes());
    let x = part(&to_docx(&q.write().unwrap()).unwrap().bytes, "word/document.xml");
    assert!(x.len() < 1 << 20, "{}", x.len());
    assert!(start.elapsed().as_secs() < 60);
}
