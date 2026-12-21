//! Cross-references, indexes and citations through ODT.
use super::tests::{odt, well_formed};
use super::*;
use document::edit::*;

const MASTER: &str = r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/>"#;

fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap().to_vec()).unwrap()
}
fn texts(e: &Editor) -> Vec<String> {
    e.doc.sections.iter().flat_map(|s| &s.blocks).filter_map(|b| if let document::Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect()
}
fn at(p: u32, i: u32) -> Selection {
    (TextPos { p, i }, TextPos { p, i })
}
fn nth(e: &Editor, n: usize) -> u32 {
    (0..n).fold(e.start().p, |q, _| e.neighbor(q, 1).unwrap())
}
/// A document with a bit of everything, made with the editor.
fn all_kinds() -> Editor {
    let page = |_: u32| Some(1);
    let mut e = Editor::blank();
    let mut s = (e.start(), e.start());
    for (k, t) in ["Primero", "Plano de la casa", "Uno", "Dos", "Ver ", "Fin"].iter().enumerate() {
        if k > 0 {
            s = e.split(s).unwrap();
        }
        s = e.write(s, t, &[]).unwrap();
    }
    let heading = e.styles().into_iter().find(|x| x.1 == "Título 1").unwrap().0;
    e.paragraphs_with(at(nth(&e, 0), 0), &ParaFormat::Style(heading)).unwrap();
    let (one, two) = (nth(&e, 2), nth(&e, 3));
    e.paragraphs_with((at(one, 0).0, at(two, 0).0), &ParaFormat::List(Some(true))).unwrap();
    let n = e.insert_note(at(two, 3), false).unwrap();
    e.write(n, "la nota", &[]).unwrap();
    e.insert_caption(at(nth(&e, 1), 0), "Figura", "Plano").unwrap();
    let q = (0..9).map(|k| nth(&e, k)).find(|p| e.logical(*p).starts_with("Ver ")).unwrap();
    let t = e.reference_targets();
    let find = |k: RefKind| t.iter().rfind(|t| t.kind == k).unwrap().clone();
    for (k, show) in [(RefKind::Heading, RefShow::Text), (RefKind::Heading, RefShow::Page), (RefKind::Numbered, RefShow::Number), (RefKind::Footnote, RefShow::Number), (RefKind::Caption("Figura".into()), RefShow::Label)] {
        let s = e.write(at(q, e.len(q)), "|", &[]).unwrap();
        e.insert_cross_reference(s, &find(k), show, true, &page).unwrap();
    }
    let s = at(q, e.len(q));
    let mut b = Source { tag: "Per20".into(), kind: "Book".into(), title: "Mapas & planos".into(), year: "2020".into(), publisher: "Alba".into(), ..Default::default() };
    ooxml::bibliography::set_authors(&mut b, "Pérez, Ana");
    e.set_source(s, &b).unwrap();
    e.set_source(s, &Source { tag: "Gar19".into(), title: "Otro".into(), year: "2019".into(), ..b.clone() }).unwrap();
    let s = e.write(s, "|", &[]).unwrap();
    e.insert_citation(s, &Citation { items: vec![("Per20".into(), "7".into()), ("Gar19".into(), String::new())] }).unwrap();
    let end = e.neighbor(q, 1).unwrap();
    e.insert_bibliography(at(end, 0), "Bibliografía").unwrap();
    let start = at(nth(&e, 0), 0);
    e.insert_table_of_figures(start, "Figura", "Figuras", &page).unwrap();
    e.put_toc(start, &TocOptions { title: "Contenido".into(), levels: 2, leader: Some('-'), ..Default::default() }, &page).unwrap();
    e
}
fn check(e: &mut Editor, line: &str) {
    assert!(texts(e).iter().any(|t| t == line), "{:?}", texts(e));
    let o = e.toc_options().unwrap();
    assert_eq!((o.title.as_str(), o.levels, o.leader, o.links), ("Contenido", 2, Some('-'), true));
    assert_eq!(e.sources().len(), 2);
    // All of it is still alive: another heading text reaches the reference and the index.
    let h = e.reference_targets().into_iter().find(|t| t.kind == RefKind::Heading && t.text == "Primero").unwrap().p;
    e.write(at(h, 3), "XX", &[]).unwrap();
    let s = e.start();
    let (_, u) = e.update_all((s, s), &|_| Some(4)).unwrap();
    assert_eq!(u.broken, 0);
    let t = texts(e);
    assert!(t.iter().any(|t| t == "PriXXmero\t4"), "{t:?}");
    let line = line.replace("Primero|1", "PriXXmero|4");
    assert!(t.contains(&line), "{line} in {t:?}");
    assert!(t.iter().any(|t| t.starts_with("Figura 1") && t.ends_with("\t4")), "{t:?}");
}
const LINE: &str = "Ver |Primero|1|2|1|Figura 1|(Pérez, 2020, p. 7; Pérez, 2019)";

#[test]
fn everything_goes_to_odt_and_back() {
    let mut e = all_kinds();
    let docx = e.bytes().unwrap();
    let o = from_docx(&docx).unwrap();
    well_formed(&o.bytes);
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let c = part(&o.bytes, "content.xml");
    for x in ["text:reference-format=\"number\"", "<text:note-ref text:note-class=\"footnote\"", "<text:table-of-content ", "<text:illustration-index ", "<text:bibliography ", "text:bibliography-type=\"book\"", "style:leader-char=\"-\"", "text:reference-format=\"page\""] {
        assert!(c.contains(x), "{x} in {}", &c[c.find("<office:body").unwrap()..]);
    }
    let mut e = Editor::new(to_docx(&o.bytes).unwrap().bytes).unwrap();
    check(&mut e, LINE);
}
#[test]
fn numbered_citations_both_ways() {
    let mut e = all_kinds();
    let s = e.start();
    e.set_citation_style((s, s), CitationStyle::Ieee).unwrap();
    e.delete_source((s, s), "Gar19").unwrap();
    e.set_source((s, s), &Source { tag: "Nadie".into(), title: "Nadie".into(), ..Default::default() }).unwrap();
    let o = from_docx(&e.bytes().unwrap()).unwrap();
    assert_eq!(o.warnings.len(), 1, "{:?}", o.warnings);
    let mut e = Editor::new(to_docx(&o.bytes).unwrap().bytes).unwrap();
    assert_eq!(e.citation_style(), CitationStyle::Ieee);
}
#[test]
fn references_and_indexes_of_libreoffice() {
    let body = r##"<text:table-of-content text:name="T1"><text:table-of-content-source text:outline-level="4"><text:index-title-template>Índice</text:index-title-template><text:table-of-content-entry-template text:outline-level="1" text:style-name="Contents_20_1"><text:index-entry-text/><text:index-entry-page-number/></text:table-of-content-entry-template></text:table-of-content-source><text:index-body><text:index-title text:name="x"><text:p>Índice</text:p></text:index-title><text:p>Uno<text:tab/>1</text:p></text:index-body></text:table-of-content><text:h text:outline-level="1"><text:bookmark-start text:name="mi marca"/>Uno<text:bookmark-end text:name="mi marca"/></text:h><text:p>Figura <text:sequence text:ref-name="refF0" text:name="Figura">1</text:sequence>: Un mapa</text:p><text:p>Nota<text:note text:id="ftn7" text:note-class="footnote"><text:note-citation>1</text:note-citation><text:note-body><text:p>pie</text:p></text:note-body></text:note></text:p><text:p>Ver <text:bookmark-ref text:reference-format="text" text:ref-name="mi marca">Uno</text:bookmark-ref>, <text:sequence-ref text:reference-format="category-and-value" text:ref-name="refF0">Figura 1</text:sequence-ref>, <text:sequence-ref text:reference-format="caption" text:ref-name="refF0">Un mapa</text:sequence-ref>, <text:sequence-ref text:reference-format="value" text:ref-name="refF0">1</text:sequence-ref>, <text:note-ref text:note-class="footnote" text:reference-format="text" text:ref-name="ftn7">1</text:note-ref>, <text:bookmark-ref text:reference-format="chapter" text:ref-name="mi marca">Uno</text:bookmark-ref> y <text:sequence-ref text:reference-format="text" text:ref-name="refF0">Figura 1: Un mapa</text:sequence-ref></text:p>"##;
    let c = to_docx(&odt("", "", body, MASTER)).unwrap();
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    let mut e = Editor::new(c.bytes).unwrap();
    let line = "Ver Uno, Figura 1, Un mapa, 1, 1, Uno y Figura 1: Un mapa";
    assert!(texts(&e).iter().any(|t| t == line), "{:?}", texts(&e));
    let o = e.toc_options().unwrap();
    assert_eq!((o.title.as_str(), o.levels, o.links, o.pages), ("Índice", 4, false, true));
    let s = e.start();
    let (_, u) = e.update_all((s, s), &|_| Some(1)).unwrap();
    assert_eq!((u.fields, u.broken), (0, 0));
    assert!(texts(&e).iter().any(|t| t == line), "{:?}", texts(&e));
    // The caption changes and its references follow.
    let p = e.reference_targets().into_iter().find(|t| matches!(t.kind, RefKind::Caption(_))).unwrap().p;
    e.write(at(p, 13), "XX", &[]).unwrap();
    let (_, u) = e.update_all((s, s), &|_| Some(1)).unwrap();
    assert_eq!(u.broken, 0);
    assert!(texts(&e).iter().any(|t| t.starts_with("Ver Uno, Figura 1, Un XXmapa, 1, 1") && t.ends_with("Figura 1: Un XXmapa")), "{:?}", texts(&e));
}
#[test]
fn a_reference_over_two_paragraphs_keeps_its_text() {
    let mut e = Editor::blank();
    let s = (e.start(), e.start());
    e.write(s, "x", &[]).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = part(&e.bytes().unwrap(), "word/document.xml");
    let k = x.find("<w:sectPr").unwrap();
    let f = |k: &str| format!("<w:r><w:fldChar w:fldCharType=\"{k}\"/></w:r>");
    let two = format!("<w:p><w:r><w:t>a</w:t></w:r>{}<w:r><w:instrText>REF m</w:instrText></w:r>{}<w:r><w:t>uno</w:t></w:r></w:p><w:p><w:r><w:t>dos</w:t></w:r>{}<w:r><w:t>z</w:t></w:r></w:p>", f("begin"), f("separate"), f("end"));
    q.set("word/document.xml", format!("{}{two}{}", &x[..k], &x[k..]).into_bytes());
    let o = from_docx(&q.write().unwrap()).unwrap();
    let c = part(&o.bytes, "content.xml");
    assert!(c.contains("auno<") && c.contains("dosz<"), "{c}");
}

/// Turned pages, unequal columns, note numbers and the borders and sizes of tables.
fn page_and_table_kinds() -> Editor {
    let mut e = Editor::blank();
    let mut s = (e.start(), e.start());
    for t in ["Uno", "Dos", "Tres"] {
        s = e.write(s, t, &[]).unwrap();
        s = e.split(s).unwrap();
    }
    s = e.write(s, "Cuatro", &[]).unwrap();
    let first = e.start();
    e.insert_note((first, first), false).unwrap();
    e.set_note_numbering((first, first), false, &NoteNumbering { format: "upperRoman".into(), start: 4 }).unwrap();
    let two = e.neighbor(first.p, 1).unwrap();
    let two = TextPos { p: two, i: 0 };
    let t = e.insert_table((first, first), 2, 3).unwrap();
    let c = t.1;
    e.insert_column(c, true).unwrap();
    e.set_columns_width((c, c), &[], 85.).unwrap();
    e.set_rows_height((c, c), false, Some((40., true))).unwrap();
    e.cell_borders((c, c), Sides { bottom: true, ..Default::default() }, Some(CellLine { kind: LineKind::Dashed, width: 2.25, color: 0x3366CC })).unwrap();
    e.turned_page((two, two)).unwrap();
    e.set_column_layout(s, &ColumnLayout { count: 3, gap: 18., line: true, widths: vec![72., 108., 0.] }).unwrap();
    e
}
fn check_pages_and_tables(mut e: Editor, from: &str) {
    let wide: Vec<bool> = e.doc.sections.iter().map(|s| s.width > s.height).collect();
    assert_eq!(wide, [false, true, false], "{from}");
    let s = e.doc.sections.last().unwrap();
    assert_eq!(s.columns, 3, "{from}");
    let w: Vec<f32> = s.column_widths.iter().map(|c| c.0.round()).collect();
    assert!((w[0] - 72.).abs() < 3. && (w[1] - 108.).abs() < 3. && s.column_line, "{from}: {w:?}");
    assert_eq!(e.note_numbering(false), NoteNumbering { format: "upperRoman".into(), start: 4 }, "{from}");
    assert_eq!(e.doc.notes[0].mark, "IV", "{from}");
    let t = e.doc.sections[0].blocks.iter().find_map(|b| if let document::Block::Table(t) = b { Some(t) } else { None }).unwrap();
    assert!(t.grid.len() == 4 && (t.grid[0] - 85.).abs() < 1.5, "{from}: {:?}", t.grid);
    let x = part(&e.bytes().unwrap(), "word/document.xml");
    assert!(x.contains("w:color=\"3366CC\"") && x.contains("w:val=\"dashed\"") && x.contains("w:hRule=\"exact\""), "{from}: {x}");
}
#[test]
fn pages_and_tables_go_and_come_back() {
    let docx = page_and_table_kinds().bytes().unwrap();
    check_pages_and_tables(Editor::new(docx.clone()).unwrap(), "docx");
    let odt = from_docx(&docx).unwrap().bytes;
    check_pages_and_tables(Editor::new(to_docx(&odt).unwrap().bytes).unwrap(), "odt");
}

/// Writes the files LibreOffice is asked to open and save, and checks what it made of them:
/// `REFERENCES_DIR=… cargo test -p odf libreoffice_agrees -- --ignored`, once to write them and
/// again after converting `all.odt` and `all.docx` into `lo/`.
#[test]
#[ignore]
fn libreoffice_agrees() {
    let Ok(d) = std::env::var("REFERENCES_DIR") else { return };
    let d = std::path::Path::new(&d);
    let docx = all_kinds().bytes().unwrap();
    std::fs::write(d.join("all.odt"), from_docx(&docx).unwrap().bytes).unwrap();
    std::fs::write(d.join("all.docx"), docx).unwrap();
    let docx = page_and_table_kinds().bytes().unwrap();
    std::fs::write(d.join("pages.odt"), from_docx(&docx).unwrap().bytes).unwrap();
    std::fs::write(d.join("pages.docx"), docx).unwrap();
    if let Ok(b) = std::fs::read(d.join("lo/pages.odt")) {
        check_pages_and_tables(Editor::new(to_docx(&b).unwrap().bytes).unwrap(), "LibreOffice odt");
    }
    if let Ok(b) = std::fs::read(d.join("lo/pages.docx")) {
        check_pages_and_tables(Editor::new(b).unwrap(), "LibreOffice docx");
    }
    if let Ok(b) = std::fs::read(d.join("lo/all.odt")) {
        let mut e = Editor::new(to_docx(&b).unwrap().bytes).unwrap();
        println!("{:#?}\n{:?}", texts(&e), e.toc_options());
        let s = e.start();
        println!("{:?}", e.update_all((s, s), &|_| Some(1)).unwrap().1);
    }
    if let Ok(b) = std::fs::read(d.join("lo/all.docx")) {
        let mut e = Editor::new(b).unwrap();
        println!("{:#?}\n{:?}", texts(&e), e.toc_options());
        let s = e.start();
        println!("{:?}", e.update_all((s, s), &|_| Some(1)).unwrap().1);
    }
}
