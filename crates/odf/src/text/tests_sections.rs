//! Named sections, there and back.
use super::tests::{odt, well_formed};
use super::*;
use document::edit::Editor;
use document::NamedSection;

const MASTER_PAGES: &str = r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/><style:master-page style:name="Otra" style:page-layout-name="pm2"/>"#;
const AUTOS: &str = r#"<style:style style:name="PO" style:family="paragraph" style:parent-style-name="Standard" style:master-page-name="Otra"/><style:style style:name="H" style:family="text"><style:text-properties text:display="none"/></style:style><style:style style:name="S2" style:family="section"><style:section-properties><style:columns fo:column-count="2" fo:column-gap="0.5cm"/></style:section-properties></style:style>"#;

fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap().to_vec()).unwrap()
}
fn content(b: &[u8]) -> String {
    part(b, "content.xml")
}
fn named(name: &str, hidden: bool, protected: bool) -> NamedSection {
    NamedSection { name: name.into(), hidden, protected, key: None }
}
fn texts(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    for s in &e.doc.sections {
        document::paragraphs(&s.blocks, &mut |p| v.push(p.text()));
    }
    v
}
/// The `text:section` with a name, up to its end.
fn section<'a>(x: &'a str, name: &str) -> &'a str {
    let i = x.find(&format!("text:name=\"{name}\"")).unwrap_or_else(|| panic!("falta {name}: {x}"));
    &x[i..i + x[i..].find("</text:section>").unwrap()]
}

#[test]
fn hidden_and_protected_are_kept() {
    let body = r#"<text:p>uno</text:p><text:section text:name="Oculta" text:display="none"><text:p>secreto <text:span text:style-name="H">más</text:span></text:p><text:list text:style-name="L"><text:list-item><text:p>punto</text:p></text:list-item></text:list></text:section><text:section text:name="Fija &amp; más" text:protected="true"><text:p>fijo</text:p><text:section text:name="Dentro"><text:p>dentro</text:p></text:section></text:section><text:p>fin</text:p>"#;
    let r = to_docx(&odt("", AUTOS, body, MASTER_PAGES)).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    well_formed(&r.bytes);
    let mut e = Editor::new(r.bytes).unwrap();
    assert_eq!(e.named_sections(), [named("Oculta", true, false), named("Fija & más", false, true), named("Dentro", false, false)]);
    assert_eq!(texts(&e), ["uno", "fijo", "dentro", "fin"]);
    // Word does not show it either.
    let x = part(&e.bytes().unwrap(), "word/document.xml");
    let hidden = &x[x.find("rustyoffice.section.hidden").unwrap()..x.find("Fija").unwrap()];
    assert!(hidden.contains("secreto") && hidden.matches("<w:vanish").count() >= hidden.matches("<w:r>").count(), "{hidden}");

    // After writing something, everything is still there.
    let s = e.start();
    e.write((s, s), "x", &[]).unwrap();
    let b = from_docx(&e.bytes().unwrap()).unwrap().bytes;
    well_formed(&b);
    let x = content(&b);
    let h = section(&x, "Oculta");
    assert!(h.contains("text:display=\"none\"") && h.contains("secreto") && h.contains("punto"), "{h}");
    assert!(section(&x, "Fija &amp; más").contains("text:protected=\"true\""));
    // Only what was hidden on its own says so.
    assert_eq!(x.matches("text:display=\"none\"").count(), 2, "{x}");
    // And it can be shown again.
    let mut e = Editor::new(to_docx(&b).unwrap().bytes).unwrap();
    let s = e.start();
    e.change_named_section((s, s), "Oculta", &named("Vista", false, false)).unwrap();
    assert!(texts(&e).contains(&"secreto más".to_string()) || texts(&e).iter().any(|t| t.starts_with("secreto")), "{:?}", texts(&e));
    let x = content(&from_docx(&e.bytes().unwrap()).unwrap().bytes);
    assert!(!section(&x, "Vista").contains("text:display=\"none\"><text:p"), "{x}");
}

#[test]
fn over_pages_and_columns() {
    let body = r#"<text:p>a</text:p><text:section text:name="Larga"><text:p>b</text:p><text:p text:style-name="PO">c</text:p></text:section><text:section text:name="Doble" text:style-name="S2"><text:p>d</text:p></text:section><text:p>e</text:p>"#;
    let b = to_docx(&odt("", AUTOS, body, MASTER_PAGES)).unwrap().bytes;
    let mut e = Editor::new(b).unwrap();
    assert_eq!(e.named_sections(), [named("Larga", false, false), named("Doble", false, false)]);
    assert_eq!(e.doc.named_sections.len(), 3, "partida en dos por el cambio de página");
    assert_eq!(e.doc.sections.iter().map(|s| s.columns).collect::<Vec<_>>(), [1, 1, 2, 1]);
    // Both parts change at once.
    let s = e.start();
    e.change_named_section((s, s), "Larga", &named("Larga", false, true)).unwrap();
    let r = from_docx(&e.bytes().unwrap()).unwrap();
    let x = content(&r.bytes);
    assert_eq!(x.matches("<text:section").count(), 2, "{x}");
    let l = section(&x, "Larga");
    assert!(l.contains(">b<") && l.contains(">c<") && l.contains("protected"), "{l}");
    assert!(section(&x, "Doble").contains(">d<"));
    let again = Editor::new(to_docx(&r.bytes).unwrap().bytes).unwrap();
    assert_eq!(again.doc.sections.len(), 4);
    // One of columns only is not a named section.
    let mut e = Editor::blank();
    let s = e.start();
    let s = e.write((s, s), "x", &[]).unwrap();
    e.set_column_layout(s, &document::edit::ColumnLayout { count: 2, gap: 18., line: false, widths: vec![] }).unwrap();
    let e = Editor::new(to_docx(&from_docx(&e.bytes().unwrap()).unwrap().bytes).unwrap().bytes).unwrap();
    assert!(e.named_sections().is_empty());
}

#[test]
fn hidden_at_the_start_or_everything() {
    let hidden = r#"<text:section text:name="H" text:display="none"><text:p>nada</text:p></text:section>"#;
    // Before the paragraph that says the page.
    let b = to_docx(&odt("", AUTOS, &format!("{hidden}<text:p text:style-name=\"PO\">a</text:p><text:p>b</text:p>"), MASTER_PAGES)).unwrap().bytes;
    let mut e = Editor::new(b).unwrap();
    assert_eq!((e.doc.sections.len(), texts(&e)), (1, vec!["a".to_string(), "b".into()]));
    // Inside, the page would be lost: it goes to the first paragraph that is seen.
    let x = content(&from_docx(&e.bytes().unwrap()).unwrap().bytes);
    let h = section(&x, "H");
    let style = h.split("text:style-name=\"").nth(1).unwrap().split('"').next().unwrap();
    assert!(!x.contains(&format!("style:name=\"{style}\" style:family=\"paragraph\" style:master-page-name")), "{x}");
    // A page with nothing to be seen, and a document with nothing.
    for body in [hidden.to_string(), format!("<text:p>a</text:p>{hidden}"), format!("{hidden}{hidden}"), format!("<text:p>a</text:p><text:p text:style-name=\"PO\"/>{hidden}<text:p text:style-name=\"PO\">b</text:p>")] {
        let mut e = Editor::new(to_docx(&odt("", AUTOS, &body, MASTER_PAGES)).unwrap().bytes).unwrap();
        let x = content(&from_docx(&e.bytes().unwrap()).unwrap().bytes);
        assert_eq!(x.matches("nada").count(), body.matches("nada").count(), "{x}");
    }
}

#[test]
fn what_cannot_be_kept_is_said() {
    let body = r##"<text:section text:name="C" text:display="condition" text:condition="ooow:1==1" text:is-hidden="true"><text:p>con</text:p></text:section><text:section text:name="C" text:protected="true" text:protection-key="abc"><text:section-source xlink:href="../otro.odt"/><text:p>enlazada</text:p></text:section><text:p>x</text:p>"##;
    let r = to_docx(&odt("", AUTOS, body, MASTER_PAGES)).unwrap();
    assert_eq!(r.warnings.len(), 2, "{:?}", r.warnings);
    let mut e = Editor::new(r.bytes).unwrap();
    assert_eq!(texts(&e), ["enlazada", "x"]);
    // ODF does not take two with the same name.
    let x = content(&from_docx(&e.bytes().unwrap()).unwrap().bytes);
    assert!(x.contains("text:name=\"C\"") && x.contains("text:name=\"C (2)\""), "{x}");
}

/// In cells and notes too, and next to tables and page breaks made here.
#[test]
fn made_here() {
    let mut e = Editor::blank();
    let s = e.start();
    let mut s = e.write((s, s), "a", &[]).unwrap();
    s = e.split(s).unwrap();
    let c = e.insert_table(s, 2, 2).unwrap().1;
    e.write((c, c), "celda", &[]).unwrap();
    e.insert_named_section((c, c), &named("En celda", true, false)).unwrap_or_else(|e| panic!("{e}"));
    let first = e.start();
    e.insert_named_section((first, first), &named("Uno", false, true)).unwrap();
    let b = from_docx(&e.bytes().unwrap()).unwrap().bytes;
    let again = Editor::new(to_docx(&b).unwrap().bytes).unwrap();
    assert_eq!(again.named_sections(), e.named_sections());
    assert_eq!(texts(&again), texts(&e));
}

/// A section in a text box: LibreOffice only opens it if the box comes from the `Frame` style.
#[test]
fn in_a_text_box() {
    let body = r##"<text:p>a<draw:frame draw:name="F" text:anchor-type="paragraph" svg:x="1cm" svg:y="1cm" svg:width="5cm"><draw:text-box fo:min-height="2cm"><text:section text:name="Logo"><text:p>dentro</text:p></text:section></draw:text-box></draw:frame></text:p>"##;
    let b = from_docx(&to_docx(&odt("", AUTOS, body, MASTER_PAGES)).unwrap().bytes).unwrap().bytes;
    let x = content(&b);
    let i = x.find("<draw:text-box").unwrap();
    assert!(x[i..].contains("<text:section text:name=\"Logo\""), "{x}");
    let frame = &x[x[..i].rfind("<draw:frame").unwrap()..i];
    let style = frame.split("draw:style-name=\"").nth(1).unwrap().split('"').next().unwrap();
    assert!(x.contains(&format!("<style:style style:name=\"{style}\" style:family=\"graphic\" style:parent-style-name=\"Frame\"")), "{x}");
}

/// Word needs a paragraph to end a section after a table: it takes no room, or a table as high as
/// its page (an envelope) would leave an empty page after it.
#[test]
fn after_a_table_the_end_of_its_section_takes_no_room() {
    let body = r#"<table:table table:name="T"><table:table-column/><table:table-row><table:table-cell><text:p>uno</text:p></table:table-cell></table:table-row></table:table><text:p text:style-name="PO">dos</text:p>"#;
    let r = to_docx(&odt("", AUTOS, body, MASTER_PAGES)).unwrap();
    well_formed(&r.bytes);
    let e = Editor::new(r.bytes.clone()).unwrap();
    assert_eq!(e.doc.sections.len(), 2);
    let Some(document::Block::Paragraph(p)) = e.doc.sections[0].blocks.last() else { panic!() };
    assert!(matches!(p.prop.line_spacing, document::LineRule::Exact(h) if h <= 1.) && p.prop.after == 0., "{:?}", p.prop);
    // And it is not written back.
    let x = content(&from_docx(&r.bytes).unwrap().bytes);
    assert_eq!(x.matches("<text:p").count(), 2, "{x}");
}
#[test]
fn passwords_are_kept() {
    // As LibreOffice writes a new one, an old one and one of an algorithm nobody knows.
    let keys = [
        " text:protection-key=\"PNdEhh9iB/HiF27QZdCXfDAWnnvloWvTsLNgO9v63/c=\" text:protection-key-digest-algorithm=\"http://www.w3.org/2000/09/xmldsig#sha256\"",
        " text:protection-key=\"MwhHSZzPegPmH8myri1lIL1syaE=\"",
        " text:protection-key=\"AAAA\" text:protection-key-digest-algorithm=\"urn:a&amp;b\"",
    ];
    let section = |k: &str, i: usize| format!("<text:section text:name=\"S{i}\" text:protected=\"true\"{k}><text:p>t{i}</text:p></text:section><text:p/>");
    let body: String = keys.iter().enumerate().map(|(i, k)| section(k, i)).collect();
    let r = to_docx(&odt("", AUTOS, &body, MASTER_PAGES)).unwrap();
    assert!(r.warnings.is_empty() && testdir::package::problems(&r.bytes).is_empty(), "{:?}", r.warnings);
    let mut e = Editor::new(r.bytes).unwrap();
    let opened: Vec<_> = e.named_sections().iter().map(|s| s.key.as_ref().map(|k| (k.opens("clavé"), k.opens("mala")))).collect();
    assert_eq!(opened, [Some((Some(true), Some(false))), Some((Some(true), Some(false))), Some((None, None))]);
    let s = NamedSection { key: Some(document::SectionKey::new("nueva")), ..named("New", false, true) };
    let at = e.start();
    e.change_named_section((at, at), "S1", &s).unwrap();
    let x = content(&from_docx(&e.bytes().unwrap()).unwrap().bytes);
    assert!(x.contains(keys[0]) && x.contains(keys[2]) && !x.contains(keys[1]), "{x}");
    let again = Editor::new(to_docx(&from_docx(&e.bytes().unwrap()).unwrap().bytes).unwrap().bytes).unwrap();
    assert!(again.named_sections().contains(&s));
    // What cannot be a digest is said.
    let r = to_docx(&odt("", AUTOS, &section(" text:protection-key=\"?\"", 0), MASTER_PAGES)).unwrap();
    assert_eq!(r.warnings, ["La contraseña de alguna sección protegida no se entiende: queda protegida sin ella."]);
}
