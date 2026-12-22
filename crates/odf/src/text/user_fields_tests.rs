use super::*;
use crate::Converted;
use document::edit::{Editor, Named, Selection, TextPos};
use document::merge::Data;
use document::RunContent;
use ooxml::condition::{Condition, Op, Part};

const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0" xmlns:form="urn:oasis:names:tc:opendocument:xmlns:form:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" office:version="1.3""#;

fn odt(body: &str, meta: &str) -> Vec<u8> {
    zip(
        vec![
            ("mimetype".into(), b"application/vnd.oasis.opendocument.text".to_vec()),
            ("content.xml".into(), format!("<office:document-content {NS}><office:body><office:text>{body}</office:text></office:body></office:document-content>").into_bytes()),
            ("meta.xml".into(), format!("<office:document-meta {NS}><office:meta>{meta}</office:meta></office:document-meta>").into_bytes()),
        ],
        true,
    )
    .unwrap()
}
fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap()).unwrap()
}
fn open(b: &[u8]) -> Editor {
    Editor::new(to_docx(b).unwrap().bytes).unwrap()
}
fn shown(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    document::all_paragraphs(&e.doc, &mut |p| {
        v.push(p.chunks.iter().map(|c| match &c.content {
            RunContent::Field(f) => f.value(&e.doc.field_data, "es-ES"),
            RunContent::Text(t) => t.clone(),
            _ => String::new(),
        }).collect())
    });
    v
}
fn end(e: &Editor) -> Selection {
    let p = e.start().p;
    let s = TextPos { p, i: e.paragraph(p).unwrap().logical().len() as u32 };
    (s, s)
}

#[test]
fn user_fields_and_properties_of_libreoffice() {
    let body = r#"<text:user-field-decls><text:user-field-decl office:value-type="string" office:string-value="E-12 &amp; «x»" text:name="Expediente"/><text:user-field-decl office:value-type="float" office:value="7" text:name="Copias"/><text:user-field-decl office:value-type="string" office:string-value="sin usar" text:name="Otro"/></text:user-field-decls><text:p>A <text:user-field-get text:name="Expediente">viejo</text:user-field-get>, <text:user-field-get text:name="Copias">7</text:user-field-get>, <text:user-defined text:name="Cliente">Acme</text:user-defined>, <text:user-defined text:name="Falta">nada</text:user-defined></text:p>"#;
    let meta = r#"<meta:user-defined meta:name="Cliente">Ñandú</meta:user-defined><meta:user-defined meta:name="Vence" meta:value-type="date">2026-12-22</meta:user-defined><meta:user-defined meta:name="Pagado" meta:value-type="boolean">true</meta:user-defined>"#;
    let mut e = open(&odt(body, meta));
    let text = "A E-12 & «x», 7, Ñandú, nada";
    assert_eq!(shown(&e)[0], text);
    let s = end(&e);
    e.set_named(s, Named::Field, "Expediente", Some("E-13")).unwrap();
    for _ in 0..2 {
        let b = from_docx(&e.bytes().unwrap()).unwrap().bytes;
        let x = part(&b, "content.xml");
        assert!(x.contains("<text:user-field-decl office:value-type=\"string\" office:string-value=\"E-13\" text:name=\"Expediente\"/><text:user-field-decl office:value-type=\"float\" office:value=\"7\" text:name=\"Copias\"/>"), "{x}");
        assert!(x.contains("text:name=\"Otro\"") && x.contains("<text:user-field-get text:name=\"Expediente\">E-13</text:user-field-get>"), "{x}");
        assert!(x.contains("<text:user-defined text:name=\"Cliente\">") && x.contains("<text:user-defined text:name=\"Falta\" text:fixed=\"true\">nada<"), "{x}");
        let m = part(&b, "meta.xml");
        assert!(m.contains("<meta:user-defined meta:name=\"Cliente\">Ñandú<") && m.contains("meta:value-type=\"date\">2026-12-22") && m.contains("meta:value-type=\"boolean\">true"), "{m}");
        e = open(&b);
        assert_eq!(shown(&e)[0], "A E-13, 7, Ñandú, nada");
    }
}

#[test]
fn conditions_go_and_come_back() {
    let field = |n: &str| vec![Part::Field { instr: ooxml::word_fields::merge_instruction(n), text: format!("«{n}»") }];
    let t = |s: &str| vec![Part::Text(s.into())];
    let mut e = Editor::blank();
    let c = Condition { left: field("Tel. fijo"), op: Op::Different, right: vec![], yes: t("Tel. <fijo>"), no: vec![] };
    e.insert_condition(end(&e), &c).unwrap();
    e.insert_merge_field(end(&e), "Tel. fijo").unwrap();
    e.insert_condition(end(&e), &Condition { left: field("Edad"), op: Op::AtLeast, right: t("18"), yes: t(" adulto"), no: t(" menor") }).unwrap();
    e.set_merge_source(Some(&document::merge::Origin { path: "/tmp/datos.v2.csv".into(), sheet: None })).unwrap();
    let d = Data::new_ones([vec!["Tel. fijo", "Edad"], vec!["91", "9"], vec!["", "30"]].map(|r| r.into_iter().map(String::from).collect()));
    let letters = |e: &mut Editor| shown(&Editor::new(e.merge_template().unwrap().generate(&d, &[0, 1], &mut |_| true).unwrap()).unwrap());
    assert_eq!(letters(&mut e), ["Tel. <fijo>91 menor", " adulto"]);
    for _ in 0..2 {
        let Converted { bytes: b, warnings: lost } = from_docx(&e.bytes().unwrap()).unwrap();
        assert!(lost.is_empty(), "{lost:?}");
        let x = part(&b, "content.xml");
        assert!(x.contains("text:condition=\"ooow:[datos.v2.datos.v2.Tel. fijo] != &quot;&quot;\" text:string-value-if-true=\"Tel. &lt;fijo&gt;\" text:string-value-if-false=\"\""), "{x}");
        assert!(x.contains("text:condition=\"ooow:[datos.v2.datos.v2.Edad] &gt;= 18\""), "{x}");
        e = open(&b);
        assert_eq!(letters(&mut e), ["Tel. <fijo>91 menor", " adulto"]);
    }
}

#[test]
fn a_condition_word_does_not_have_is_kept() {
    let raw = r#"text:condition="ooow:page &gt; 1 AND &quot;a&quot; == &quot;b&quot;" text:string-value-if-true="sí &quot;x&quot;" text:string-value-if-false="no\""#;
    let body = format!("<text:user-field-decls><text:user-field-decl office:value-type=\"float\" office:value=\"1\" text:name=\"Tono\"/></text:user-field-decls><text:p>Es <text:conditional-text {raw}>no\\</text:conditional-text>. <text:conditional-text text:condition=\"ooow:Tono == 1\" text:string-value-if-true=\"tú\" text:string-value-if-false=\"usted\">tú</text:conditional-text></text:p>");
    let mut e = open(&odt(&body, ""));
    assert_eq!(shown(&e)[0], "Es no\\. tú");
    let x = part(&from_docx(&e.bytes().unwrap()).unwrap().bytes, "content.xml");
    assert!(x.contains(raw) && x.contains(">no\\</text:conditional-text>"), "{x}");
    let s = end(&e);
    e.set_named(s, Named::Field, "tono", Some("2")).unwrap();
    assert_eq!(shown(&e)[0], "Es no\\. usted");
    let x = part(&from_docx(&e.bytes().unwrap()).unwrap().bytes, "content.xml");
    assert!(x.contains("office:value=\"2\"") && x.contains(">usted</text:conditional-text>"), "{x}");
}

#[test]
fn word_fields_inside_others() {
    // The shape Word gives them: nothing of the instruction may show up in the text.
    let r = |x: &str| format!("<w:r>{x}</w:r>");
    let mark = |k: &str| r(&format!("<w:fldChar w:fldCharType=\"{k}\"/>"));
    let instr = |s: &str| r(&format!("<w:instrText xml:space=\"preserve\">{s}</w:instrText>"));
    let text = |s: &str| r(&format!("<w:t xml:space=\"preserve\">{s}</w:t>"));
    let field = |i: &str, t: &str| mark("begin") + i + &mark("separate") + t + &mark("end");
    let name = |n: &str| field(&instr(&format!(" MERGEFIELD {n} ")), &text(&format!("«{n}»")));
    let simple = "<w:fldSimple w:instr=\" MERGEFIELD Sexo \"><w:r><w:t>«Sexo»</w:t></w:r></w:fldSimple>";
    let body = [
        text("a ") + &field(&(instr(" IF ") + &name("Sexo") + &instr(" = \"M\" \"él\" \"ella\" ")), &text("él")) + &text(" b"),
        field(&(instr(" IF ") + simple + &instr(" = \"M\" \"él\" \"ella\" ")), &text("ella")),
        field(&(instr(" IF ") + &name("Sexo") + &instr(" = \"M\" \"Don ") + &name("Nombre") + &instr("\" \"\" ")), &(text("Don ") + &name("Nombre"))),
        // Always the same, and broken ones: only what they show.
        field(&instr(" IF 1 = 1 \"si\" \"no\" "), &text("si")),
        field(&(instr(" IF ") + &name("Sexo")), &text("roto")),
        mark("begin") + &instr(" IF ") + &mark("begin") + &mark("end") + &mark("end") + &mark("end") + &text("fin"),
    ]
    .map(|p| format!("<w:p>{p}</w:p>"))
    .concat();
    let mut e = Editor::blank();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap().replace("<w:body>", &format!("<w:body>{body}"));
    q.set("word/document.xml", x.into_bytes());
    let b = q.write().unwrap();
    let want = ["a él b", "ella", "Don «Nombre»", "si", "roto", "fin"];
    assert_eq!(shown(&Editor::new(b.clone()).unwrap())[..6], want);
    let Converted { bytes: o, warnings: lost } = from_docx(&b).unwrap();
    assert_eq!(lost.len(), 1, "{lost:?}");
    assert_eq!(part(&o, "content.xml").matches("<text:conditional-text").count(), 2);
    assert_eq!(shown(&open(&o))[..6], want);
}

#[test]
fn hostile_user_fields() {
    let many: String = (0..5000).map(|i| format!("<text:user-field-decl text:name=\"n{i}\" office:string-value=\"{i}\"/>")).collect();
    let long = "x".repeat(50_000);
    let body = format!("<text:user-field-decls>{many}<text:user-field-decl/></text:user-field-decls><text:p><text:user-field-get>1</text:user-field-get><text:user-field-get text:name=\"{long}\">2</text:user-field-get><text:user-defined/><text:conditional-text>3</text:conditional-text><text:conditional-text text:condition=\"ooow:{long} == 1\" text:string-value-if-true=\"{long}\">4</text:conditional-text><text:conditional-text text:condition=\"ooow:[\">5</text:conditional-text></text:p>");
    let e = open(&odt(&body, &format!("<meta:user-defined/><meta:user-defined meta:name=\"{long}\" meta:value-type=\"float\">{long}</meta:user-defined>")));
    assert_eq!(shown(&e)[0], "12345");
}
