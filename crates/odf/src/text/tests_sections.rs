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
    NamedSection { name: name.into(), hidden, protected, ..Default::default() }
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

/// The header of a page that comes inside a named section is not in it: its control was opened in the
/// header and closed in the text, and the document was read as damaged, without what followed.
#[test]
fn a_header_inside_a_section() {
    let head = r#"<style:header><text:section text:name="Suya"><text:p>arriba</text:p></text:section></style:header>"#;
    let masters = MASTER_PAGES.replace("style:page-layout-name=\"pm2\"/>", &format!("style:page-layout-name=\"pm2\">{head}</style:master-page>"));
    for hidden in ["", r#" text:display="none""#] {
        let body = format!(r#"<text:p>a</text:p><text:section text:name="Larga"{hidden}><text:p>b</text:p><text:p text:style-name="PO">c</text:p></text:section><text:p>d</text:p>"#);
        let b = to_docx(&odt("", AUTOS, &body, &masters)).unwrap().bytes;
        well_formed(&b);
        let mut e = Editor::new(b).unwrap();
        assert!(!e.doc.warnings.iter().any(|w| w == crate::CUT), "{:?}", e.doc.warnings);
        assert_eq!(texts(&e).last().map(String::as_str), Some("d"));
        let again = from_docx(&e.bytes().unwrap()).unwrap().bytes;
        assert!(part(&again, "styles.xml").contains("arriba"));
        let l = content(&again);
        assert!(section(&l, "Larga").contains(">c<") && !section(&l, "Larga").contains(">d<"), "{l}");
    }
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
    let body = r##"<text:section text:name="C" text:display="condition" text:condition="ooow:1==1" text:is-hidden="true"><text:p>con</text:p></text:section><text:section text:name="C" text:protected="true" text:protection-key="abc"><office:dde-source office:dde-item="x"/><text:p>enlazada</text:p></text:section><text:p>x</text:p>"##;
    let r = to_docx(&odt("", AUTOS, body, MASTER_PAGES)).unwrap();
    assert_eq!(r.warnings.len(), 1, "{:?}", r.warnings);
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

/// What Word does not have of a section goes and comes back, while nobody changes it.
#[test]
fn sections_keep_their_looks() {
    let style = |n: &str, attrs: &str, inside: &str| format!("<style:style style:name=\"{n}\" style:family=\"section\"><style:section-properties {attrs}>{inside}</style:section-properties></style:style>");
    let notes = "<text:notes-configuration text:note-class=\"footnote\" text:start-value=\"5\" style:num-prefix=\"(\" style:num-format=\"I\"/><text:notes-configuration text:note-class=\"endnote\"/>";
    let back = "fo:background-color=\"#ffeeaa\"";
    let sides = "fo:margin-left=\"1cm\" fo:margin-right=\"2cm\"";
    let two = "<style:columns fo:column-count=\"2\" fo:column-gap=\"0.5cm\"/>";
    let autos = [style("A", &format!("{back} style:editable=\"false\""), ""), style("B", &format!("{sides} style:writing-mode=\"rl-tb\""), notes), style("C", &format!("{back} text:dont-balance-text-columns=\"true\""), two), style("D", "style:editable=\"false\"", "")].concat();
    let condition = "text:condition=\"ooow:page &gt; 3\" text:display=\"condition\"";
    let body = [("A", ""), ("B", ""), ("C", ""), ("D", condition), ("D", "")].iter().enumerate().map(|(i, (s, more))| format!("<text:section text:style-name=\"{s}\" text:name=\"S{i}\" {more}><text:p>t{i}</text:p></text:section><text:p>fuera</text:p>")).collect::<String>();
    let docx = to_docx(&odt("", &autos, &body, "")).unwrap().bytes;
    well_formed(&docx);
    // One with nothing special, or a condition, says nothing.
    assert_eq!(part(&docx, "word/document.xml").matches("ro:sectionLook=").count(), 3);
    let of = |b: &[u8], n: usize| {
        let x = content(b);
        let i = x.find(&format!("text:name=\"S{n}\"")).unwrap();
        let tag = x[x[..i].rfind('<').unwrap()..].split('>').next().unwrap().to_string();
        let style = tag.split("style-name=\"").nth(1).map_or("", |s| s.split('"').next().unwrap());
        let look = x.split(&format!("<style:style style:name=\"{style}\"")).nth(1).map_or("", |s| s.split("</style:style>").next().unwrap());
        format!("{tag} {look}")
    };
    let b = from_docx(&docx).unwrap().bytes;
    well_formed(&b);
    for (n, all) in [(0, vec![back]), (1, vec![sides, "style:writing-mode=\"rl-tb\"", notes]), (2, vec![back, "text:dont-balance-text-columns=\"true\"", "fo:column-count=\"2\""]), (3, vec!["text:display=\"condition\"", "text:condition=\"ooow:page &gt; 3\""])] {
        let x = of(&b, n);
        all.iter().for_each(|a| assert!(x.contains(a), "{n} {a}: {x}"));
        // What is of its style, in the element of its properties.
        let own = x.split("<style:section-properties").nth(1).map_or("", |s| s.split('>').next().unwrap());
        let style = [vec![back], vec![sides, "style:writing-mode=\"rl-tb\""], vec![back, "text:dont-balance-text-columns=\"true\""], vec![]];
        assert!(style[n].iter().all(|a| own.contains(a)), "{n} {own}");
    }
    assert!(!of(&b, 4).contains("style-name"));
    // Hidden by hand, there is no condition any more; its other looks stay.
    let mut e = Editor::new(docx).unwrap();
    for n in [3, 0] {
        let s = e.start();
        let old = e.named_sections().into_iter().find(|s| s.name == format!("S{n}")).unwrap();
        e.change_named_section((s, s), &old.name.clone(), &NamedSection { hidden: true, condition: None, ..old }).unwrap();
    }
    let b = from_docx(&e.bytes().unwrap()).unwrap().bytes;
    let (x, y) = (of(&b, 0), of(&b, 3));
    assert!(x.contains(back) && x.contains("text:display=\"none\"") && y.contains("text:display=\"none\"") && !y.contains("condition"), "{x} {y}");
}

/// The file a section comes from and the condition that hides it go through a DOCX, and are not read nor lost.
#[test]
fn links_and_conditions_are_kept() {
    let source = r#"<text:section-source xlink:type="simple" xlink:href="../a%20b.odt" text:section-name="Uno" text:filter-name="writer8"/>"#;
    let body = format!(r##"<text:section text:name="A" text:protected="true">{source}<text:p>linked</text:p></text:section><text:section text:name="B" text:condition="ooow:x EQ &quot;1&quot;" text:display="condition" text:is-hidden="true"><text:p>gone</text:p></text:section><text:section text:name="C" text:condition="ooow:x EQ 2" text:display="condition"><text:p>seen</text:p></text:section><text:p>x</text:p>"##);
    let r = to_docx(&odt("", AUTOS, &body, MASTER_PAGES)).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    let mut e = Editor::new(r.bytes).unwrap();
    assert_eq!(texts(&e), ["linked", "seen", "x"]);
    let x = content(&from_docx(&e.bytes().unwrap()).unwrap().bytes);
    assert!(section(&x, "A").contains(source), "{x}");
    let of = |n: &str| section(&x, n).split_once('>').unwrap().0.to_string();
    assert!(of("B").contains("text:condition=\"ooow:x EQ &quot;1&quot;\" text:display=\"condition\" text:is-hidden=\"true\""), "{x}");
    assert!(of("C").contains("text:condition=\"ooow:x EQ 2\" text:display=\"condition\"") && !of("C").contains("is-hidden"), "{x}");
    for k in ["text:condition=", "text:display="] {
        assert_eq!(x.matches(k).count(), 2, "{x}");
    }
}

/// LibreOffice shows the header of a first page where the page style changes, and nowhere else: the
/// letters of a mail merge, each a section like the one before, take two styles in turns.
#[test]
fn every_section_has_its_first_page() {
    let page = r#"<w:sectPr><w:headerReference w:type="first" r:id="rId7" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1417" w:right="1701" w:bottom="1417" w:left="1701" w:header="708" w:footer="708" w:gutter="0"/><w:titlePg/></w:sectPr>"#;
    let docx = to_docx(&odt("", "", "<text:p>x</text:p>", "")).unwrap().bytes;
    let mut p = ooxml::Package::from_bytes(docx).unwrap();
    let x = String::from_utf8(p.part("word/document.xml").unwrap().to_vec()).unwrap();
    let (a, b) = (x.find("<w:body>").unwrap() + 8, x.find("</w:body>").unwrap());
    let end = |t: &str| format!("<w:p><w:pPr>{page}</w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>");
    p.set("word/document.xml", format!("{}{}{}{}<w:p/>{page}{}", &x[..a], end("a"), end("b"), end("c"), &x[b..]).into_bytes());
    ooxml::parts::add_part(&mut p, "word/document.xml", "word/header7.xml", br#"<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:r><w:t>Letterhead</w:t></w:r></w:p></w:hdr>"#.to_vec(), "header", "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml").unwrap();
    let rels = String::from_utf8(p.part("word/_rels/document.xml.rels").unwrap().to_vec()).unwrap();
    let id = rels.split("header7.xml").next().unwrap().rsplit("Id=\"").next().unwrap().split('"').next().unwrap().to_string();
    let doc = String::from_utf8(p.part("word/document.xml").unwrap().to_vec()).unwrap().replace("rId7", &id);
    p.set("word/document.xml", doc.into_bytes());
    let b = from_docx(&p.write().unwrap()).unwrap().bytes;
    well_formed(&b);
    let pages: Vec<String> = content(&b).split("style:master-page-name=\"").skip(1).map(|x| x.split('"').next().unwrap().to_string()).collect();
    assert_eq!(pages.len(), 2, "{pages:?}");
    let texts = content(&b);
    let of = |t: &str| {
        let i = texts.find(&format!(">{t}</text:p>")).unwrap();
        let style = texts[..i].rsplit("text:style-name=\"").next().unwrap().split('"').next().unwrap();
        texts.split(&format!("style:name=\"{style}\"")).nth(1).unwrap().split("style:master-page-name=\"").nth(1).unwrap().split('"').next().unwrap().to_string()
    };
    assert_ne!(of("a"), of("b"));
    assert_eq!(of("a"), of("c"));
    // And it stays so after going through a DOCX again.
    let again = from_docx(&to_docx(&b).unwrap().bytes).unwrap().bytes;
    assert_eq!(part(&again, "styles.xml").matches("<style:master-page ").count(), part(&b, "styles.xml").matches("<style:master-page ").count());
}

/// A section in columns that takes whole pages, or all the text, keeps them after an edit: they are not
/// of the page, whose own layout goes back as it was.
#[test]
fn columns_of_whole_pages_are_kept() {
    let autos = format!("{AUTOS}<style:style style:name=\"PS\" style:family=\"paragraph\" style:master-page-name=\"Standard\"/>");
    let two = |inside: &str| format!("<text:section text:style-name=\"S2\" text:name=\"Two\">{inside}</text:section>");
    let page = two("<text:p text:style-name=\"PO\">b</text:p><text:p>c</text:p>");
    let cases = [
        ("a page", format!("<text:p>a</text:p>{page}<text:p text:style-name=\"PS\">d</text:p>"), vec![1, 2, 1]),
        ("the last page", format!("<text:p>a</text:p>{page}"), vec![1, 2]),
        ("everything", two("<text:p>a</text:p><text:p>b</text:p>"), vec![2]),
        ("everything on the other page", page, vec![2]),
    ];
    for (what, body, wanted) in cases {
        let mut bytes = odt("", &autos, &body, MASTER_PAGES);
        for turn in 0..3 {
            let mut e = Editor::new(to_docx(&bytes).unwrap().bytes).unwrap();
            let seen: Vec<_> = e.doc.sections.iter().filter(|s| !s.blocks.is_empty() && !texts_of(s).is_empty()).map(|s| s.columns).collect();
            assert_eq!(seen, wanted, "{what}, turn {turn}");
            let s = e.start();
            e.write((s, s), "x", &[]).unwrap();
            bytes = from_docx(&e.bytes().unwrap()).unwrap().bytes;
            let (x, styles) = (content(&bytes), part(&bytes, "styles.xml"));
            assert_eq!((x.matches("fo:column-count=\"2\"").count(), x.matches("<text:section ").count()), (1, 1), "{what}: {x}");
            assert!(section(&x, "Two").contains("b<") && !styles.contains("<style:columns"), "{what}: {x}\n{styles}");
        }
    }
}
fn texts_of(s: &document::Section) -> String {
    let mut o = String::new();
    document::paragraphs(&s.blocks, &mut |p| o.push_str(&p.text()));
    o
}
