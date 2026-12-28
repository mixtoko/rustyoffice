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
    let meta = r#"<meta:user-defined meta:name="Cliente">Ñandú</meta:user-defined><meta:user-defined meta:name="Vence" meta:value-type="date">2026-12-22</meta:user-defined><meta:user-defined meta:name="Pagado" meta:value-type="boolean">true</meta:user-defined><meta:user-defined meta:name="Category" meta:value-type="float">3.5</meta:user-defined>"#;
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
        assert!(m.contains("<meta:user-defined meta:name=\"Category\" meta:value-type=\"float\">3.5<"), "{m}");
        e = open(&b);
        assert_eq!(shown(&e)[0], "A E-13, 7, Ñandú, nada");
    }
}

/// In workbooks and presentations too, and beside the category.
#[test]
fn a_property_called_category_is_not_the_category() {
    use super::properties::Data;
    let own = "<meta:user-defined meta:name=\"Category\" meta:value-type=\"date\">2026-12-24</meta:user-defined>";
    let text = "<meta:user-defined meta:name=\"Category\">Actas</meta:user-defined>";
    let meta = |x: &str| format!("<office:document-meta xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\"><office:meta>{x}</office:meta></office:document-meta>");
    for (x, n) in [(own.to_string(), 1), (format!("{text}{own}"), 2)] {
        let parts = Data::of_meta(meta(&x).as_bytes()).parts();
        let of = |n: &str| parts.iter().find(|p| p.0 == n).map(|p| p.3.as_bytes());
        let (core, custom) = (of("docProps/core.xml"), of("docProps/custom.xml"));
        assert_eq!(core.is_some_and(|c| String::from_utf8_lossy(c).contains("<cp:category>Actas<")), n == 2);
        let back = Data::of_parts(core, None, custom).odf();
        assert!(back.contains(own) && back.matches("\"Category\"").count() == n, "{back}");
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

/// Numbers, money, dates and the like are seen as they were, and go back with their type.
#[test]
fn user_fields_with_a_type() {
    let decls = [
        ("Total", r#"office:value-type="float" office:value="1234.5""#, "N1", "1.234,50"),
        ("Precio", r#"office:value-type="currency" office:currency="EUR" office:value="1234.5""#, "N2", "1.234,50 €"),
        ("IVA", r#"office:value-type="percentage" office:value="0.21""#, "N3", "21 %"),
        ("Fecha", r#"office:value-type="date" office:date-value="2026-12-22""#, "N4", "22/12/26"),
        ("Hora", r#"office:value-type="time" office:time-value="PT09H30M00S""#, "N5", "09:30"),
        ("Pagado", r#"office:value-type="boolean" office:boolean-value="true""#, "N6", "VERDADERO"),
    ];
    let styles = r##"<office:automatic-styles><number:number-style style:name="N1"><number:number number:decimal-places="2" number:min-decimal-places="2" number:min-integer-digits="1" number:grouping="true"/></number:number-style><number:currency-style style:name="N2P0"><number:number number:decimal-places="2" number:min-decimal-places="2" number:min-integer-digits="1" number:grouping="true"/><number:text> </number:text><number:currency-symbol>€</number:currency-symbol></number:currency-style><number:currency-style style:name="N2"><style:text-properties fo:color="#ff0000"/><number:text>-</number:text><number:number number:decimal-places="2" number:min-decimal-places="2" number:min-integer-digits="1" number:grouping="true"/><number:text> </number:text><number:currency-symbol>€</number:currency-symbol><style:map style:condition="value()&gt;=0" style:apply-style-name="N2P0"/></number:currency-style><number:percentage-style style:name="N3"><number:number number:decimal-places="0" number:min-integer-digits="1"/><number:text> %</number:text></number:percentage-style><number:date-style style:name="N4"><number:day number:style="long"/><number:text>/</number:text><number:month number:style="long"/><number:text>/</number:text><number:year/></number:date-style><number:time-style style:name="N5"><number:hours number:style="long"/><number:text>:</number:text><number:minutes number:style="long"/></number:time-style><number:boolean-style style:name="N6"><number:boolean/></number:boolean-style></office:automatic-styles>"##;
    let d: String = decls.iter().map(|x| format!("<text:user-field-decl {} text:name=\"{}\"/>", x.1, x.0)).collect();
    let uses: String = decls.iter().map(|x| format!("<text:user-field-get style:data-style-name=\"{}\" text:name=\"{}\">{}</text:user-field-get>;", x.2, x.0, x.3)).collect();
    let more = r#"xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:number="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0""#;
    // Those of LibreOffice go with the common styles.
    let (own, shared) = styles.split_at(styles.find("<number:currency").unwrap());
    let (shared, rest) = shared.split_at(shared.find("<number:date").unwrap());
    let styles = format!("{own}{rest}");
    let common = format!("<office:document-styles {NS} {more}><office:styles>{shared}</office:styles></office:document-styles>");
    let content = format!("<office:document-content {NS} {more}>{styles}<office:body><office:text><text:user-field-decls>{d}</text:user-field-decls><text:p>{uses}</text:p></office:text></office:body></office:document-content>");
    let mut e = open(&zip(vec![("mimetype".into(), b"application/vnd.oasis.opendocument.text".to_vec()), ("content.xml".into(), content.into_bytes()), ("styles.xml".into(), common.into_bytes())], true).unwrap());
    let text: String = decls.iter().map(|x| format!("{};", x.3)).collect();
    for _ in 0..2 {
        assert_eq!(shown(&e)[0], text);
        let b = from_docx(&e.bytes().unwrap()).unwrap().bytes;
        let x = part(&b, "content.xml");
        for (n, decl, _, t) in &decls {
            assert!(x.contains(&format!("<text:user-field-decl {decl} text:name=\"{n}\"/>")), "{n}: {x}");
            assert!(x.contains(&format!(" text:name=\"{n}\" style:data-style-name=")) && x.contains(&format!(">{t}</text:user-field-get>")), "{n}: {x}");
        }
        e = open(&b);
    }
    // The same value changes nothing; another one, only its field.
    let s = end(&e);
    e.set_named(s, Named::Field, "precio", Some("1.234,50 €")).unwrap();
    assert_eq!(e.custom_data().variables[3].value, "22/12/26");
    assert_eq!(shown(&e)[0], text);
    e.set_named(s, Named::Field, "Precio", Some("99,90 €")).unwrap();
    let text = text.replace("1.234,50 €", "99,90 €");
    let b = from_docx(&e.bytes().unwrap()).unwrap().bytes;
    assert!(part(&b, "content.xml").contains("office:value-type=\"string\" office:string-value=\"99,90 €\" text:name=\"Precio\""));
    assert_eq!((shown(&e)[0].clone(), shown(&open(&b))[0].clone()), (text.clone(), text));
}

/// The headers have data styles of their own, with the same names as those of the text.
#[test]
fn formats_of_headers_are_theirs() {
    let more = r#"xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:number="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0""#;
    let field = |t: &str| format!("<text:p><text:user-field-get style:data-style-name=\"N1\" text:name=\"IVA\">{t}</text:user-field-get></text:p>");
    let content = format!("<office:document-content {NS} {more}><office:automatic-styles><number:number-style style:name=\"N1\"><number:number number:decimal-places=\"2\" number:min-decimal-places=\"2\" number:min-integer-digits=\"1\"/></number:number-style></office:automatic-styles><office:body><office:text><text:user-field-decls><text:user-field-decl office:value-type=\"float\" office:value=\"0.21\" text:name=\"IVA\"/></text:user-field-decls>{}</office:text></office:body></office:document-content>", field("0,21"));
    let styles = format!("<office:document-styles {NS} {more}><office:automatic-styles><number:percentage-style style:name=\"N1\"><number:number number:decimal-places=\"0\" number:min-integer-digits=\"1\"/><number:text>%</number:text></number:percentage-style><style:page-layout style:name=\"L\"><style:page-layout-properties fo:page-width=\"21cm\" fo:page-height=\"29.7cm\"/><style:header-style/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name=\"Standard\" style:page-layout-name=\"L\"><style:header>{}</style:header></style:master-page></office:master-styles></office:document-styles>", field("21%"));
    let b = to_docx(&zip(vec![("mimetype".into(), b"application/vnd.oasis.opendocument.text".to_vec()), ("content.xml".into(), content.into_bytes()), ("styles.xml".into(), styles.into_bytes())], true).unwrap()).unwrap().bytes;
    let header = ooxml::Package::from_bytes(b.clone()).unwrap().names().find(|n| n.starts_with("word/header")).unwrap().to_string();
    let (text, header) = (part(&b, "word/document.xml"), part(&b, &header));
    assert!(text.contains("ro:format=\"0.00\"") && header.contains("ro:format=\"0%\""), "{text}\n{header}");
}

fn docx(body: &str, vars: &str) -> Vec<u8> {
    let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    let ns = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
    q.set("word/document.xml", format!("<w:document {ns}><w:body>{body}</w:body></w:document>").into_bytes());
    q.set("word/settings.xml", format!("<w:settings {ns}><w:docVars>{vars}</w:docVars></w:settings>").into_bytes());
    q.write().unwrap()
}
#[test]
fn hostile_user_fields_of_word() {
    // Fifty thousand names are declared at once.
    let many: String = (0..50_000).map(|i| format!("<w:fldSimple w:instr=\"DOCVARIABLE Nombre{i}\"><w:r><w:t>{i}</w:t></w:r></w:fldSimple>")).collect();
    let t = testdir::CpuTimer::start();
    let b = from_docx(&docx(&format!("<w:p>{many}</w:p>"), "")).unwrap().bytes;
    assert_eq!(part(&b, "content.xml").matches("<text:user-field-decl ").count(), 50_000);
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
    // A condition with a nested field that does not fit is not read without it.
    let c = |k: &str| format!("<w:r><w:fldChar w:fldCharType=\"{k}\"/></w:r>");
    let i = |t: &str| format!("<w:r><w:instrText xml:space=\"preserve\">{t}</w:instrText></w:r>");
    let inside = format!("{}{}{}<w:r><w:t>x</w:t></w:r>{}", c("begin"), i(&format!("MERGEFIELD {}", "n".repeat(19_990))), c("separate"), c("end"));
    let long = format!("{}{}{inside}{}{}<w:r><w:t>visto</w:t></w:r>{}", c("begin"), i(" IF \""), i("\" = \"\" \"sí\" \"no\" "), c("separate"), c("end"));
    let x = part(&from_docx(&docx(&format!("<w:p>{long}</w:p>"), "")).unwrap().bytes, "content.xml");
    assert!(x.contains("visto") && !x.contains("conditional-text"), "{x}");
    // Word's picture is not something OpenDocument has: it goes around.
    let b = docx("<w:p><w:fldSimple w:instr=\"DOCVARIABLE Total \\# &quot;#.##0,00 €&quot;\"><w:r><w:t>1.234,50 €</w:t></w:r></w:fldSimple></w:p>", "<w:docVar w:name=\"Total\" w:val=\"1234.5\"/>");
    assert_eq!(shown(&Editor::new(b.clone()).unwrap())[0], "1.234,50 €");
    let c = from_docx(&b).unwrap();
    assert_eq!((shown(&open(&c.bytes))[0].as_str(), c.warnings.len()), ("1.234,50 €", 0));
    assert!(part(&to_docx(&c.bytes).unwrap().bytes, "word/document.xml").contains("#.##0,00 €"));
}
