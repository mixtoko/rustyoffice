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
fn every_style_of_citations_both_ways() {
    for (style, _) in document::edit::CITATION_STYLES {
        let mut e = all_kinds();
        let s = e.start();
        e.set_citation_style((s, s), style).unwrap();
        let before = texts(&e);
        let mut e = Editor::new(to_docx(&from_docx(&e.bytes().unwrap()).unwrap().bytes).unwrap().bytes).unwrap();
        assert_eq!((e.citation_style(), e.foreign_citation_style()), (style, None));
        let s = e.start();
        e.update_citations((s, s)).unwrap();
        assert_eq!(texts(&e), before, "{style:?}");
    }
}
/// A style of Word that is not written here is still that one in an ODT.
#[test]
fn citations_in_another_style_both_ways() {
    let mut q = ooxml::Package::from_bytes(all_kinds().bytes().unwrap()).unwrap();
    let name = "customXml/item1.xml";
    let x = String::from_utf8(q.part(name).unwrap()).unwrap().replace("StyleName=\"APA\"", "StyleName=\"ISO 690 &amp; más\"");
    q.set(name, x.into_bytes());
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    assert_eq!(e.foreign_citation_style().as_deref(), Some("ISO 690 & más"));
    let before = texts(&e);
    let mut e = Editor::new(to_docx(&from_docx(&e.bytes().unwrap()).unwrap().bytes).unwrap().bytes).unwrap();
    assert_eq!(e.foreign_citation_style().as_deref(), Some("ISO 690 & más"));
    let s = e.start();
    e.update_citations((s, s)).unwrap();
    assert_eq!(texts(&e), before);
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
    e.set_note_numbering((first, first), false, &note_rules()).unwrap();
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
fn note_rules() -> NoteNumbering {
    NoteNumbering { format: "upperRoman".into(), start: 4, restart: document::NoteRestart::Page, place: document::NotePlace::Beneath }
}
fn check_pages_and_tables(mut e: Editor, from: &str) {
    let wide: Vec<bool> = e.doc.sections.iter().map(|s| s.width > s.height).collect();
    assert_eq!(wide, [false, true, false], "{from}");
    let s = e.doc.sections.last().unwrap();
    assert_eq!(s.columns, 3, "{from}");
    let w: Vec<f32> = s.column_widths.iter().map(|c| c.0.round()).collect();
    assert!((w[0] - 72.).abs() < 3. && (w[1] - 108.).abs() < 3. && s.column_line, "{from}: {w:?}");
    assert_eq!(e.note_numbering(false), note_rules(), "{from}");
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

/// Name, kind and text of each form field.
fn form_fields(e: &Editor) -> Vec<(String, String, String)> {
    let mut v: Vec<(String, String, String)> = vec![];
    let mut at = (e.start(), e.start());
    while let Some(f) = e.next_form(at, false).filter(|f| !v.iter().any(|x| x.0 == f.name)) {
        let text = e.logical(f.start.p)[f.start.i as usize..f.end.i as usize].to_string();
        at = (f.start, f.end);
        v.push((f.name, format!("{:?}", f.kind), text));
    }
    v.sort();
    v
}
/// One field of each kind at the end of a paragraph, filled in.
fn put_forms(e: &mut Editor, p: u32, pre: &str) {
    use document::edit::forms::{FormKind, FormValue};
    let list = FormKind::List { items: vec!["Uno".into(), "Dos".into()], free: false };
    let date = FormKind::Date { picture: "dd/MM/yyyy".into(), language: "es-ES".into() };
    for (n, k, v) in [("texto", FormKind::Text, FormValue::Text("Ana".into())), ("casilla", FormKind::Check(false), FormValue::Check(true)), ("lista", list, FormValue::Item(1)), ("fecha", date, FormValue::Date(20_808))] {
        let s = e.write(at(p, e.len(p)), " ", &[]).unwrap();
        let s = e.insert_form(s, &format!("{pre}{n}"), &k).unwrap();
        let f = e.form_at(s.0).unwrap();
        e.set_form(&f, v).unwrap();
    }
}
#[test]
fn forms_go_with_references_notes_and_columns() {
    // References, indexes and citations, all inside a control, with other fields after them.
    let mut e = all_kinds();
    let last = e.final_().p;
    put_forms(&mut e, last, "a-");
    let x = part(&e.bytes().unwrap(), "word/document.xml");
    let from = x.find(">Ver ").and_then(|i| x[..i].rfind("<w:r>")).unwrap();
    let to = from + x[from..].find("</w:p>").unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    q.set("word/document.xml", format!("{}<w:sdt><w:sdtPr><w:alias w:val=\"a-rico\"/></w:sdtPr><w:sdtContent>{}</w:sdtContent></w:sdt>{}", &x[..from], &x[from..to], &x[to..]).into_bytes());
    let docx = q.write().unwrap();
    // Turned pages, columns of any width, and fields in a table, in a note and beside one.
    let mut e = page_and_table_kinds();
    let first = e.doc.sections[0].blocks.iter().find_map(|b| if let document::Block::Paragraph(p) = b { Some(p.id) } else { None }).unwrap();
    put_forms(&mut e, first, "b-");
    let mut cell = 0;
    for b in &e.doc.sections[0].blocks {
        if let document::Block::Table(t) = b {
            if let document::Block::Paragraph(p) = &t.rows[0].cells[0].blocks[0] {
                cell = p.id;
            }
        }
    }
    put_forms(&mut e, cell, "c-");
    let last = e.final_().p;
    put_forms(&mut e, last, "d-");
    let pages = e.bytes().unwrap();
    for (docx, n, references) in [(docx, 5, true), (pages, 12, false)] {
        let before = form_fields(&Editor::new(docx.clone()).unwrap());
        assert_eq!(before.len(), n, "{before:?}");
        let odt = from_docx(&docx).unwrap().bytes;
        well_formed(&odt);
        let again = to_docx(&odt).unwrap().bytes;
        let twice = to_docx(&from_docx(&again).unwrap().bytes).unwrap().bytes;
        for (b, from) in [(docx, "docx"), (again, "odt"), (twice, "odt twice")] {
            let mut e = Editor::new(b).unwrap();
            assert_eq!(form_fields(&e), before, "{from}");
            if references {
                check(&mut e, LINE);
                // Updating the references inside the control leaves it as it was.
                assert_eq!(form_fields(&e).len(), n, "{from}");
            } else {
                check_pages_and_tables(e, from);
            }
        }
    }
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

/// A table without margins has those of Word, and the entries of an index are not blue.
#[test]
fn what_libreoffice_would_show_otherwise_is_said() {
    let mut e = all_kinds();
    let s = at(nth(&e, 1), 0);
    e.insert_table(s, 1, 1).unwrap();
    let odt = from_docx(&e.bytes().unwrap()).unwrap().bytes;
    let c = part(&odt, "content.xml");
    assert!(c.contains("fo:padding-left=\"5.4pt\"") && c.contains(" text:style-name=\"Index_20_Link\""), "{c}");
    assert!(part(&odt, "styles.xml").contains("style:name=\"Index_20_Link\""));
}

/// Answers and resolved comments, as LibreOffice writes them: the answer first, and a name also
/// in the ones that are at a point.
#[test]
fn threads_of_comments_both_ways() {
    let a = |n: &str, more: &str, t: &str| format!(r#"<office:annotation office:name="{n}" {more}><dc:creator>Ana</dc:creator><dc:date>2026-01-02T03:04:05</dc:date><text:p>{t}</text:p></office:annotation>"#);
    let b = format!(
        r#"<text:p>Uno {}{}dos<office:annotation-end office:name="q"/><office:annotation-end office:name="r"/>{} tres{}</text:p>"#,
        a("r2", r#"loext:parent-name="r" loext:resolved="false""#, "Otra"),
        a("r", r#"loext:parent-name="q" loext:resolved="false""#, "Respuesta") + &a("q", r#"loext:resolved="false""#, "Pregunta"),
        a("p", r#"loext:resolved="true""#, "Hecho"),
        a("s", "", "Suelto")
    );
    let check = |docx: &[u8]| {
        let e = Editor::new(docx.to_vec()).unwrap();
        let c = &e.doc.comments;
        let of = |t: &str| c.iter().position(|c| c.text == t).unwrap_or_else(|| panic!("{t}: {c:?}"));
        assert_eq!(c.len(), 5);
        assert_eq!((c[of("Respuesta")].parent, c[of("Otra")].parent, c[of("Pregunta")].parent), (Some(of("Pregunta")), Some(of("Pregunta")), None));
        assert_eq!(c.iter().filter(|c| c.resolved).map(|c| &*c.text).collect::<Vec<_>>(), ["Hecho"]);
        let d = part(docx, "word/document.xml");
        assert_eq!((d.matches("<w:commentRangeStart").count(), d.matches("<w:commentReference").count()), (5, 5), "{d}");
    };
    let docx = to_docx(&odt("", "", &b, MASTER)).unwrap().bytes;
    check(&docx);
    let o = from_docx(&docx).unwrap().bytes;
    well_formed(&o);
    let c = part(&o, "content.xml");
    assert_eq!((c.matches("loext:parent-name").count(), c.matches("loext:resolved=\"true\"").count()), (2, 1), "{c}");
    check(&to_docx(&o).unwrap().bytes);
    // One that answers itself, or in a ring, is read all the same.
    let ring = a("x", r#"loext:parent-name="y""#, "X") + &a("y", r#"loext:parent-name="x""#, "Y") + &a("z", r#"loext:parent-name="z""#, "Z");
    let docx = to_docx(&odt("", "", &format!("<text:p>{ring}</text:p>"), MASTER)).unwrap().bytes;
    assert_eq!(Editor::new(docx).unwrap().doc.comments.len(), 3);
}

/// The name of an index, its protection and what its entries are made of come back with it.
#[test]
fn indexes_keep_their_source() {
    let styles = r#"<style:style style:name="Mi_20_nivel" style:display-name="Mi nivel" style:family="paragraph"/><style:style style:name="Letra_20_mía" style:display-name="Letra mía" style:family="text"/>"#;
    let entry = r#"<text:index-entry-text text:style-name="Letra_20_mía"/><text:index-entry-span> &lt;p. </text:index-entry-span><text:index-entry-page-number/>"#;
    let alphabetical = format!(r#"<text:alphabetical-index text:protected="true" text:name="Mis &amp; voces"><text:alphabetical-index-source text:alphabetical-separators="true" text:ignore-case="false" text:combine-entries="false" text:comma-separated="true" fo:language="es" fo:country="ES"><text:index-title-template text:style-name="Mi_20_nivel">Voces &amp; más</text:index-title-template><text:alphabetical-index-entry-template text:outline-level="1" text:style-name="Mi_20_nivel">{entry}</text:alphabetical-index-entry-template></text:alphabetical-index-source><text:index-body><text:index-title text:name="z"><text:p>Voces &amp; más</text:p></text:index-title><text:p>uno &lt;p. 1</text:p></text:index-body></text:alphabetical-index>"#);
    let untitled = alphabetical.replace("Voces &amp; más", "").replace("<text:p></text:p>", "").replace("Mis &amp; voces", "Otras");
    let tables = r#"<text:table-index text:name="Tablas"><text:table-index-source text:caption-sequence-name="Tabla" text:caption-sequence-format="category-and-value"><text:index-title-template/><text:table-index-entry-template text:style-name="Mi_20_nivel"><text:index-entry-chapter/><text:index-entry-text/></text:table-index-entry-template></text:table-index-source><text:index-body><text:p>Tabla 1</text:p></text:index-body></text:table-index>"#;
    let contents = r#"<text:table-of-content text:name="Sumario1"><text:table-of-content-source text:outline-level="3" text:index-scope="chapter"><text:index-title-template/><text:table-of-content-entry-template text:outline-level="1" text:style-name="Mi_20_nivel"><text:index-entry-text/><text:index-entry-tab-stop style:type="right" style:leader-char="."/><text:index-entry-page-number/></text:table-of-content-entry-template></text:table-of-content-source><text:index-body><text:p>Uno<text:tab/>1</text:p></text:index-body></text:table-of-content>"#;
    let docx = to_docx(&odt(styles, "", &format!("{contents}<text:h text:outline-level=\"1\">Uno</text:h>{alphabetical}<text:p>x</text:p>{untitled}<text:p>x</text:p>{tables}<text:p>x</text:p>"), MASTER)).unwrap().bytes;
    // The styles are called as they are read, and not as each file has them.
    let named = |b: &[u8]| {
        let mut c = part(b, "content.xml");
        for s in part(b, "styles.xml").split("<style:style ").skip(1) {
            let of = |k: &str| s.split('>').next().unwrap().split(&format!("style:{k}=\"")).nth(1).map(|x| x.split('"').next().unwrap());
            if let (Some(n), Some(shown)) = (of("name"), of("display-name")) {
                c = c.replace(&format!("text:style-name=\"{n}\""), &format!("text:style-name=\"({shown})\""));
            }
        }
        c
    };
    let sources = |b: &[u8]| {
        let b = from_docx(b).unwrap().bytes;
        well_formed(&b);
        let c = named(&b);
        // Saved again, the same.
        let again = named(&from_docx(&to_docx(&b).unwrap().bytes).unwrap().bytes);
        let of = |c: &str| c.split("-source").skip(1).step_by(2).map(String::from).collect::<Vec<_>>();
        assert_eq!(of(&again), of(&c));
        ["table-of-content", "alphabetical-index", "table-index"].map(|t| c.split(&format!("<text:{t} ")).skip(1).map(|x| x.split("<text:index-body>").next().unwrap().to_string()).collect::<Vec<_>>())
    };
    let [toc, alpha, table] = sources(&docx);
    assert_eq!((toc.len(), alpha.len(), table.len()), (1, 2, 1));
    assert!(toc[0].starts_with("text:name=\"Sumario1\">") && toc[0].contains("text:index-scope=\"chapter\"") && toc[0].contains("text:style-name=\"(Mi nivel)\""), "{}", toc[0]);
    for (a, name, title) in [(&alpha[0], "Mis &amp; voces", "Voces &amp; más"), (&alpha[1], "Otras", "")] {
        assert!(a.contains(&format!("text:name=\"{name}\"")) && a.contains("text:protected=\"true\""), "{a}");
        for x in ["text:alphabetical-separators=\"true\"", "text:ignore-case=\"false\"", "text:comma-separated=\"true\"", "fo:country=\"ES\"", "&lt;p. </text:index-entry-span>", &format!("<text:index-title-template text:style-name=\"(Mi nivel)\">{title}</")] {
            assert!(a.contains(x), "{x}: {a}");
        }
        assert!(a.contains("<text:index-entry-text text:style-name=\"(Letra mía)\"/>"), "{a}");
    }
    assert!(table[0].contains("text:caption-sequence-format=\"category-and-value\"") && !table[0].contains("tab-stop"), "{}", table[0]);
    // Once it is brought up to date it is the same; with other options, only its name stays.
    let mut e = Editor::new(docx).unwrap();
    let s = (e.start(), e.start());
    let mut o = e.toc_options().unwrap();
    e.put_toc(s, &o, &|_| Some(1)).unwrap();
    assert_eq!(sources(&e.bytes().unwrap())[0], toc);
    let leader = o.leader.replace('-');
    let s = (e.start(), e.start());
    e.put_toc(s, &o, &|_| Some(1)).unwrap();
    let now = &sources(&e.bytes().unwrap())[0][0];
    assert!(now.contains("style:leader-char=\"-\""), "{now}");
    o.leader = leader;
    o.levels = 2;
    let s = (e.start(), e.start());
    e.put_toc(s, &o, &|_| Some(1)).unwrap();
    let now = &sources(&e.bytes().unwrap())[0][0];
    assert!(now.contains("text:name=\"Sumario1\"") && now.contains("text:outline-level=\"2\"") && !now.contains("Mi nivel") && now.contains("text:index-scope=\"chapter\""), "{now}");
    // What is not known, or not XML, does not come in.
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = part(&e.bytes().unwrap(), "word/document.xml");
    assert!(x.contains("ro:source=\"&lt;text:alphabetical"), "{x}");
    q.set("word/document.xml", x.replace("ro:source=\"&lt;text:alphabetical", "ro:source=\"&lt;&lt;text:alphabetical").replace("ro:source=\"&lt;text:table-index-source", "ro:source=\"&lt;text:table-index-source onload=&quot;x&quot;").into_bytes());
    let [_, alpha, table] = sources(&q.write().unwrap());
    assert!(alpha.iter().all(|a| !a.contains("fo:country") && a.contains("text:name=\"")) && !table[0].contains("onload"), "{alpha:?} {table:?}");
}
/// Indexes that Word does not have, and what is marked for them, come back to be made again.
#[test]
fn indexes_that_word_does_not_have() {
    let index = |tag: &str, source: &str| format!(r#"<text:{tag} text:name="de {tag}"><text:{tag}-source {source}><text:index-title-template>Título</text:index-title-template><text:{tag}-entry-template text:style-name="X"><text:index-entry-text/></text:{tag}-entry-template></text:{tag}-source><text:index-body><text:index-title text:name="z"><text:p>Título</text:p></text:index-title><text:p>de {tag} 1</text:p></text:index-body></text:{tag}>"#);
    let all = [("user-index", r#"text:use-index-marks="true" text:index-name="Mis &quot;cosas&quot;""#), ("object-index", r#"text:use-math-objects="true""#), ("table-index", r#"text:use-caption="false" text:caption-sequence-name="Tabla""#), ("illustration-index", r#"text:use-caption="false""#)];
    let marks = r#"<text:p>a<text:toc-mark text:string-value="suelto &amp; &quot;más\&quot;" text:outline-level="2"/><text:user-index-mark text:string-value="propio" text:index-name="Mis &quot;cosas&quot;" text:outline-level="3"/><text:toc-mark-start text:id="i1" text:outline-level="1"/>b c<text:toc-mark-end text:id="i1"/><text:alphabetical-index-mark text:string-value="voz" text:key1="clave" text:main-entry="true"/><text:alphabetical-index-mark text:string-value="otra"/></text:p>"#;
    let body = all.iter().map(|(t, s)| index(t, s) + "<text:p>x</text:p>").collect::<String>() + marks;
    let docx = to_docx(&odt("", "", &body, MASTER)).unwrap();
    let mut e = Editor::new(docx.bytes).unwrap();
    let seen = texts(&e);
    assert_eq!(seen.iter().filter(|t| *t == "Título").count(), 4, "{seen:?}");
    assert!(seen.iter().any(|t| t == "ab c"), "{seen:?}");
    assert!(!e.has_toc());
    let s = (e.start(), e.start());
    e.write(s, "más ", &[]).unwrap();
    let odt = from_docx(&e.bytes().unwrap()).unwrap().bytes;
    well_formed(&odt);
    let c = part(&odt, "content.xml");
    for (t, s) in all {
        assert!(c.contains(&format!("<text:{t} text:name=\"de {t}\"><text:{t}-source {s}><text:index-title-template>")), "{t}: {c}");
        let body = c.split(&format!("</text:{t}-source>")).nth(1).unwrap().split(&format!("</text:{t}>")).next().unwrap();
        assert!(body.contains("</text:index-title>") && body.split("</text:index-title>").nth(1).unwrap().contains(&format!("de {t} 1")), "{body}");
    }
    for m in [
        r#"<text:toc-mark text:string-value="suelto &amp; &quot;más\&quot;" text:outline-level="2"/>"#,
        r#"<text:user-index-mark text:string-value="propio" text:index-name="Mis &quot;cosas&quot;" text:outline-level="3"/>"#,
        r#"<text:toc-mark text:string-value="b c" text:outline-level="1"/>"#,
        r#"<text:alphabetical-index-mark text:string-value="voz" text:key1="clave" text:main-entry="true"/>"#,
        r#"<text:alphabetical-index-mark text:string-value="otra"/>"#,
    ] {
        assert!(c.contains(m), "{m}: {c}");
    }
    // Without what was kept of it, an index is what it shows.
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = part(&e.bytes().unwrap(), "word/document.xml").replace("ro:source=", "ro:other=");
    q.set("word/document.xml", x.into_bytes());
    let c = part(&from_docx(&q.write().unwrap()).unwrap().bytes, "content.xml");
    assert!(!c.contains("-index-source") && all.iter().all(|(t, _)| c.contains(&format!("de {t} 1"))) && c.matches("Título<").count() == 4, "{c}");
}

/// The columns of an index are its own, and it is seen in them.
#[test]
fn the_columns_of_an_index() {
    let autos = r#"<style:style style:name="Sect1" style:family="section"><style:section-properties><style:columns fo:column-count="2" fo:column-gap="1cm"/></style:section-properties></style:style>"#;
    let index = |t: &str| format!(r#"<text:{t} text:style-name="Sect1" text:name="A"><text:{t}-source><text:index-title-template/></text:{t}-source><text:index-body><text:index-title text:name="z"><text:p>Título</text:p></text:index-title><text:p>uno</text:p><text:p>dos</text:p></text:index-body></text:{t}>"#);
    for t in ["alphabetical-index", "user-index", "bibliography"] {
        for (before, after) in [("<text:p>antes</text:p>", ""), ("<text:p>antes</text:p>", "<text:p>después</text:p>"), ("", "<text:p>después</text:p>")] {
            let mut docx = to_docx(&odt("", autos, &format!("{before}{}{after}", index(t)), MASTER)).unwrap().bytes;
            for _ in 0..2 {
                let mut e = Editor::new(docx).unwrap();
                let shown: Vec<_> = e.doc.sections.iter().map(|s| s.columns).collect();
                assert_eq!(shown[..2], [1, 2], "{t} {after}: {shown:?}");
                // The title goes over both columns.
                let first: Vec<_> = e.doc.sections[0].blocks.iter().filter_map(|b| if let document::Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect();
                assert_eq!(first.last().map(|t| t.as_str()), Some("Título"), "{first:?}");
                let odt = from_docx(&e.bytes().unwrap()).unwrap().bytes;
                well_formed(&odt);
                let c = part(&odt, "content.xml");
                assert!(!c.contains("<text:section") && c.contains(&format!("<text:{t} text:style-name=\"Sect")) && c.contains("fo:column-count=\"2\""), "{c}");
                assert_eq!(c.matches("<text:p").count(), 3 + usize::from(!before.is_empty()) + usize::from(!after.is_empty()), "{t} {after}: {c}");
                assert!(c.contains(">Título</text:p></text:index-title>") && c.contains(">Título</text:index-title-template>"), "{c}");
                docx = to_docx(&odt).unwrap().bytes;
            }
            // Another text there is not its title: it would go when the index is made again.
            let mut e = Editor::new(docx).unwrap();
            let s = e.doc.sections[0].blocks.iter().filter_map(|b| if let document::Block::Paragraph(p) = b { Some(p.id) } else { None }).last().unwrap();
            e.write(at(s, 0), "Mi ", &[]).unwrap();
            let c = part(&from_docx(&e.bytes().unwrap()).unwrap().bytes, "content.xml");
            assert!(c.contains(">Mi Título</text:p>") && !c.contains("<text:index-title ") && c.contains("<text:index-title-template></"), "{c}");
        }
    }
}
/// A piece with a name that nothing can have is not copied: no program would open what is saved.
#[test]
fn broken_names_in_the_source_of_an_index() {
    for bad in ["text:index-a\"b", "text:index-<b", "text:index-a&b", "text:9-entry-template"] {
        let index = format!(r#"<text:user-index text:name="U"><text:user-index-source text:index-name="x"><{bad} text:style-name="X"/><text:user-index-entry-template text:style-name="X"><text:index-entry-text/><{bad}/></text:user-index-entry-template></text:user-index-source><text:index-body><text:p>uno</text:p></text:index-body></text:user-index>"#);
        let Ok(docx) = to_docx(&odt("", "", &index, MASTER)) else { continue };
        let odt = from_docx(&docx.bytes).unwrap().bytes;
        well_formed(&odt);
        let c = part(&odt, "content.xml");
        assert!(c.contains("<text:user-index ") && !c.contains(bad), "{bad}: {c}");
        // A quote takes with it what comes until the next one.
        assert!(c.contains("<text:index-entry-text/>") || bad.contains('"'), "{bad}: {c}");
    }
}

/// What is marked for a table of contents is in it, also when it is brought up to date here.
#[test]
fn marked_entries_are_in_the_table_of_contents() {
    let toc = |more: &str| format!(r#"<text:table-of-content text:name="S"><text:table-of-content-source text:outline-level="2"{more}><text:index-title-template/></text:table-of-content-source><text:index-body><text:p>Viejo</text:p></text:index-body></text:table-of-content>"#);
    let body = |marks: &str| format!(r#"<text:h text:outline-level="1">Uno</text:h><text:p>a{marks}</text:p><text:h text:outline-level="1">Dos</text:h>"#);
    let marks = r#"<text:toc-mark text:string-value="suelto" text:outline-level="2"/><text:toc-mark text:string-value="hondo" text:outline-level="3"/><text:user-index-mark text:string-value="ajeno" text:index-name="X" text:outline-level="1"/>"#;
    let instr = |docx: &[u8]| part(docx, "word/document.xml").split("<w:instrText").nth(1).unwrap().split_once('>').unwrap().1.split('<').next().unwrap().to_string();
    let source = |docx: &[u8]| part(&from_docx(docx).unwrap().bytes, "content.xml").split("<text:table-of-content-source").nth(1).unwrap().split('>').next().unwrap().to_string();
    let no = r#" text:use-index-marks="false""#;
    for (more, marks, listed) in [("", marks, true), (no, marks, false), ("", "", false), (r#" text:use-outline-level="false""#, marks, true)] {
        let headings = !more.contains("use-outline");
        let docx = to_docx(&odt("", "", &(toc(more) + &body(marks)), MASTER)).unwrap().bytes;
        assert_eq!(instr(&docx).contains(r#"\f \l &quot;1-2&quot;"#), listed, "{}", instr(&docx));
        assert_eq!(source(&docx), format!(r#" text:outline-level="2"{more}"#));
        let mut e = Editor::new(docx).unwrap();
        for _ in 0..2 {
            let s = (e.start(), e.start());
            e.insert_toc(s, &|_| Some(4)).unwrap();
            let t = texts(&e);
            let expected: Vec<&str> = [("Uno\t4", headings), ("suelto\t4", listed), ("Dos\t4", headings)].into_iter().filter(|x| x.1).map(|x| x.0).collect();
            assert_eq!(t.iter().filter(|t| t.ends_with("\t4")).collect::<Vec<_>>(), expected, "{more} {t:?}");
            assert_eq!(source(&e.bytes().unwrap()), format!(r#" text:outline-level="2"{more}"#));
        }
        // With other options it says the same of them.
        let mut o = e.toc_options().unwrap();
        o.pages = false;
        let s = (e.start(), e.start());
        e.put_toc(s, &o, &|_| None).unwrap();
        let now = source(&e.bytes().unwrap());
        assert!(now.starts_with(r#" text:outline-level="2""#) && now.contains(no) == (more == no) && now.contains("use-outline-level") != headings, "{more}: {now}");
    }
}

/// What each entry of a table of contents is made of, and that it is only of its chapter, go there and back
/// and are followed when it is brought up to date.
#[test]
fn tables_of_contents_of_a_chapter_with_their_own_entries() {
    let h = |l: u8, t: &str| format!("<text:h text:outline-level=\"{l}\">{t}</text:h>");
    let entry = |l: u8, parts: &str| format!("<text:table-of-content-entry-template text:outline-level=\"{l}\" text:style-name=\"Contents_20_{l}\">{parts}</text:table-of-content-entry-template>");
    let first = r#"<text:index-entry-page-number/><text:index-entry-tab-stop style:type="left" style:position="1.5cm" style:leader-char=" "/><text:index-entry-text/>"#;
    let second = r#"<text:index-entry-span>– </text:index-entry-span><text:index-entry-text/>"#;
    let toc = |n: u8| format!(r#"<text:table-of-content text:name="T{n}"><text:table-of-content-source text:outline-level="2" text:index-scope="chapter"><text:index-title-template/>{}{}</text:table-of-content-source><text:index-body><text:p>viejo</text:p></text:index-body></text:table-of-content>"#, entry(1, first), entry(2, second));
    let body = [h(1, "A"), toc(1), h(2, "a1"), h(1, "B"), toc(2), h(2, "b1"), h(2, "b2")].concat();
    let mut e = Editor::new(to_docx(&odt("", "", &body, MASTER)).unwrap().bytes).unwrap();
    for _ in 0..2 {
        let s = e.start();
        e.update_all((s, s), &|_| Some(7)).unwrap();
        assert_eq!(texts(&e), ["A", "7\tA", "– a1", "a1", "B", "7\tB", "– b1", "– b2", "b1", "b2"]);
        let c = part(&from_docx(&e.bytes().unwrap()).unwrap().bytes, "content.xml");
        assert!(c.matches("text:index-scope=\"chapter\"").count() == 2 && c.contains(second) && c.contains("style:position=\"1.5cm\"") && !c.contains("_Chapter"), "{c}");
    }
    // With other options it is written again, and says the same of the rest.
    let mut o = e.toc_options_of(1).unwrap();
    o.links = true;
    let s = e.start();
    e.put_toc_of((s, s), Some(1), &o, &|_| Some(8)).unwrap();
    let odt = from_docx(&e.bytes().unwrap()).unwrap().bytes;
    let c = part(&odt, "content.xml");
    assert!(c.contains(&format!("<text:index-entry-link-start/>{second}<text:index-entry-link-end/>")) && c.contains("style:type=\"left\" style:position=\"42.5pt\""), "{c}");
    assert_eq!(Editor::new(to_docx(&odt).unwrap().bytes).unwrap().toc_options_of(1).unwrap(), o);
}

/// The line above the notes is of the document: it is kept though there are none yet.
#[test]
fn the_line_of_the_notes_before_there_are_any() {
    let mut e = Editor::blank();
    let s = (e.start(), e.start());
    let line = document::NoteLine { width: 0.5, thickness: 2., color: 0xFF0000, side: 0 };
    e.set_note_line(s, Some(line)).unwrap();
    let b = to_docx(&from_docx(&e.bytes().unwrap()).unwrap().bytes).unwrap().bytes;
    let l = Editor::new(b).unwrap().doc.note_line.unwrap();
    assert!((l.width - 0.5).abs() < 0.01 && l.thickness == 2. && l.color == 0xFF0000 && l.side == 0, "{l:?}");
}

/// A digit or a sign beside the number of a list is text of it, not part of its level.
#[test]
fn a_list_with_a_digit_or_a_percent_beside_its_number() {
    for text in ["%13", "50%%1.", "%1%", "%1.%29"] {
        let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
        let (types, rels) = ("[Content_Types].xml", "word/_rels/document.xml.rels");
        let add = |q: &mut ooxml::Package, n: &str, end: &str, x: &str| {
            let t = String::from_utf8(q.part(n).unwrap().to_vec()).unwrap();
            q.set(n, t.replace(end, &format!("{x}{end}")).into_bytes());
        };
        if q.part("word/numbering.xml").is_err() {
            add(&mut q, types, "</Types>", r#"<Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>"#);
            add(&mut q, rels, "</Relationships>", r#"<Relationship Id="rIdN" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>"#);
        }
        let level = if text.contains("%2") { 1 } else { 0 };
        let lv = |i: usize, t: &str| format!(r#"<w:lvl w:ilvl="{i}"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="{t}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl>"#);
        let levels = if level == 1 { lv(0, "%1.") + &lv(1, text) } else { lv(0, text) };
        q.set("word/numbering.xml", format!(r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:abstractNum w:abstractNumId="0">{levels}</w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#).into_bytes());
        let t = String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap();
        let k = t.find("<w:body>").unwrap() + 8;
        q.set("word/document.xml", format!(r#"{}<w:p><w:pPr><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>x</w:t></w:r></w:p>{}"#, &t[..k], &t[k..]).into_bytes());
        let b = to_docx(&from_docx(&q.write().unwrap()).unwrap().bytes).unwrap().bytes;
        let x = part(&b, "word/numbering.xml");
        assert!(x.contains(&format!("w:lvlText w:val=\"{text}\"")), "{text}: {x}");
    }
}
