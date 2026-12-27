//! Alphabetical index, table formulas and the other everyday tools of the sixth wave.
use crate::edit::*;
use ooxml::Package;

pub(crate) fn editor_with(body: &str) -> Editor {
    let mut q = crate::blank::template();
    q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    Editor::new(q.write().unwrap()).unwrap()
}
pub(crate) fn p(s: &str) -> String {
    format!("<w:p><w:r><w:t>{s}</w:t></w:r></w:p>")
}
pub(crate) fn part(e: &mut Editor, n: &str) -> String {
    let b = e.bytes().unwrap();
    String::from_utf8(Package::from_bytes(b).unwrap().part(n).unwrap().to_vec()).unwrap()
}
pub(crate) fn texts(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    let mut q = Some(e.start().p);
    while let Some(x) = q {
        v.push(e.paragraph(x).unwrap().text());
        q = e.neighbor(x, 1);
    }
    v
}
fn at(p: u32, i: u32) -> Selection {
    (TextPos { p, i }, TextPos { p, i })
}

#[test]
fn an_entry_in_every_paragraph_that_says_it() {
    let mut e = editor_with(&format!("{}{}{}{}", p("la pera y otra pera"), p("peral"), p("Pera"), p("una (pera)")));
    let a = e.start().p;
    let (s, n) = e.insert_index_entries(at(a, 0), "pera", "Fruta: pera", "").unwrap();
    assert_eq!((n, e.index_entries().len()), (2, 2));
    assert_eq!(texts(&e), ["la pera y otra pera", "peral", "Pera", "una (pera)"]);
    // Again, nothing is repeated; and it is one step.
    assert_eq!(e.insert_index_entries(s, "pera", "Fruta: pera", "").unwrap().1, 0);
    e.undo(false);
    assert!(e.index_entries().is_empty());
}

/// An index of two columns or of only some letters, as Word writes them.
#[test]
fn an_index_keeps_what_its_field_says() {
    let run = |x: &str| format!("<w:r>{x}</w:r>");
    let mark = |k: &str| run(&format!("<w:fldChar w:fldCharType=\"{k}\"/>"));
    let field = format!("<w:p>{}{}{}{}{}</w:p>", mark("begin"), run("<w:instrText xml:space=\"preserve\"> INDEX \\c \"2\" \\p a-m \\z \"3082\" </w:instrText>"), mark("separate"), run("<w:t>old</w:t>"), mark("end"));
    let mut e = editor_with(&format!("{}{field}", p("pera")));
    let a = e.start().p;
    e.insert_index_entry(at(a, 2), "pera", "").unwrap();
    assert_eq!(e.alphabetical_index_letters(), Some(false));
    let page = |_: u32| Some(1);
    e.insert_alphabetical_index(at(a, 0), "", true, &page).unwrap();
    let x = part(&mut e, "word/document.xml").replace("&quot;", "\"");
    assert!(x.contains(r#"INDEX \c "2" \p "a-m" \z "3082" \h "A""#), "{x}");
    e.insert_alphabetical_index(at(a, 0), "", false, &page).unwrap();
    let x = part(&mut e, "word/document.xml").replace("&quot;", "\"");
    assert!(x.contains(r#"INDEX \c "2" \p "a-m" \z "3082""#) && !x.contains("\\h"), "{x}");
}

#[test]
fn index_entries_and_index() {
    let mut e = editor_with(&format!("{}{}{}", p("Intro"), p("Las manzanas son rojas"), p("Las peras")));
    let intro = e.start().p;
    let one = e.neighbor(intro, 1).unwrap();
    let two = e.neighbor(one, 1).unwrap();
    // The entry is not seen and does not change the text.
    e.insert_index_entry((TextPos { p: one, i: 4 }, TextPos { p: one, i: 12 }), "manzana", "").unwrap();
    e.insert_index_entry(at(two, 9), "Fruta", "pera").unwrap();
    e.insert_index_entry(at(one, 0), "Fruta", "manzana").unwrap();
    assert_eq!(texts(&e), ["Intro", "Las manzanas son rojas", "Las peras"]);
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("XE &quot;Fruta:pera&quot;"), "{x}");
    let mut found: Vec<(String, String)> = e.index_entries().into_iter().map(|(_, a, b)| (a, b)).collect();
    found.sort();
    assert_eq!(found, [("Fruta".to_string(), "manzana".to_string()), ("Fruta".into(), "pera".into()), ("manzana".into(), String::new())]);
    // The index goes before the cursor, with the pages of each entry.
    let pages = |p: u32| Some(if p == two { 3 } else { 2 });
    e.insert_alphabetical_index(at(intro, 0), "Índice alfabético", true, &pages).unwrap();
    let t = texts(&e);
    assert_eq!(t[..7], ["Índice alfabético", "F", "Fruta", "manzana, 2", "pera, 3", "M", "manzana, 2"]);
    assert!(e.has_alphabetical_index());
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("INDEX \\h"), "{x}");
    // Updating replaces it, with no copies.
    let start = e.start().p;
    e.insert_alphabetical_index(at(start, 0), "Índice alfabético", false, &|_| Some(9)).unwrap();
    let t = texts(&e);
    assert_eq!(t, ["Índice alfabético", "Fruta", "manzana, 9", "pera, 9", "manzana, 9", "Intro", "Las manzanas son rojas", "Las peras"]);
    // It survives saving and opening.
    let b = e.bytes().unwrap();
    let f = Editor::new(b).unwrap();
    assert!(f.has_alphabetical_index());
    assert_eq!(f.index_entries().len(), 3);
    // One undo per action.
    e.undo(false);
    assert_eq!(texts(&e)[..2], ["Índice alfabético", "F"]);
}

#[test]
fn index_of_word_with_section_break() {
    // As Word writes it: the field ends in the paragraph that closes the two-column section.
    let fc = |t: &str| format!("<w:r><w:fldChar w:fldCharType=\"{t}\"/></w:r>");
    let body = format!(
        "{}<w:p>{}<w:r><w:instrText xml:space=\"preserve\"> INDEX \\e \"\t\" \\c \"2\" </w:instrText></w:r>{}<w:r><w:t>Viejo, 1</w:t></w:r></w:p><w:p><w:pPr><w:sectPr><w:cols w:num=\"2\"/></w:sectPr></w:pPr>{}</w:p>{}",
        p("Antes"),
        fc("begin"),
        fc("separate"),
        fc("end"),
        format!("<w:p><w:r><w:t>Gato</w:t></w:r>{}<w:r><w:instrText> XE \"gato\" </w:instrText></w:r>{}</w:p>", fc("begin"), fc("end"))
    );
    let mut e = editor_with(&body);
    let start = e.start().p;
    e.insert_alphabetical_index(at(start, 0), "", true, &|_| Some(1)).unwrap();
    assert_eq!(texts(&e), ["Antes", "G", "gato, 1", "Gato"]);
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("w:num=\"2\""), "{x}");
    assert_eq!(x.matches("INDEX").count(), 1);
}

#[test]
fn hyphenation_options_and_soft_hyphens() {
    use crate::typography::HyphenOptions;
    let mut e = editor_with(&format!("{}<w:p><w:r><w:t>Ca</w:t><w:softHyphen/><w:t>sa</w:t></w:r></w:p>", p("Uno")));
    let s = (e.start(), e.start());
    assert_eq!(e.doc.hyphen_options, HyphenOptions::default());
    e.set_hyphenation(s, true).unwrap();
    e.set_hyphen_options(s, HyphenOptions { zone: 9., limit: 2, no_caps: true }).unwrap();
    assert_eq!(e.doc.hyphen_options, HyphenOptions { zone: 9., limit: 2, no_caps: true });
    let x = part(&mut e, "word/settings.xml");
    let order = ["autoHyphenation", "consecutiveHyphenLimit w:val=\"2\"", "hyphenationZone w:val=\"180\"", "doNotHyphenateCaps"];
    let at: Vec<usize> = order.iter().map(|k| x.find(k).unwrap_or_else(|| panic!("{k} {x}"))).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{x}");
    // Changing them again does not repeat them.
    e.set_hyphen_options(s, HyphenOptions { zone: 18., limit: 0, no_caps: false }).unwrap();
    let x = part(&mut e, "word/settings.xml");
    assert_eq!(x.matches("hyphenationZone").count(), 1);
    assert!(!x.contains("doNotHyphenateCaps") && !x.contains("consecutiveHyphenLimit"), "{x}");
    // Word's soft hyphen is in the text, as a character that is not seen.
    let second = e.neighbor(e.start().p, 1).unwrap();
    assert_eq!(e.paragraph(second).unwrap().text(), "Ca\u{AD}sa");
}

fn table_xml(rows: &[&[&str]]) -> String {
    let mut s = String::from("<w:tbl><w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid>");
    for r in rows {
        s.push_str("<w:tr>");
        for c in *r {
            s.push_str(&format!("<w:tc>{}</w:tc>", p(c)));
        }
        s.push_str("</w:tr>");
    }
    s + "</w:tbl>"
}
/// Paragraph of each cell, by rows.
fn cells(e: &Editor) -> Vec<u32> {
    let mut v = vec![];
    let mut q = Some(e.start().p);
    while let Some(x) = q {
        if e.in_table(x) {
            v.push(x);
        }
        q = e.neighbor(x, 1);
    }
    v
}

/// A cell that was not merged is split in columns and rows; the rest of the table stays as it was.
#[test]
fn split_a_cell_into_some() {
    let mut e = editor_with(&format!("{}{}", table_xml(&[&["a", "b"], &["c", "d"], &["f", "g"]]), p("fin")));
    let c = cells(&e);
    // The one with «c»: three columns and two rows.
    e.split_cell_into(at(c[2], 0).1, 3, 2).unwrap();
    assert_eq!(cells(&e).len(), 12);
    let x = part(&mut e, "word/document.xml");
    // «a» and «f» go across the three, and «d» goes down the two.
    assert_eq!((x.matches("w:gridSpan w:val=\"3\"").count(), x.matches("w:vMerge w:val=\"restart\"").count(), x.matches("<w:vMerge/>").count()), (2, 1, 1), "{x}");
    assert_eq!((x.matches("<w:gridCol ").count(), x.matches("<w:tr>").count() + x.matches("<w:tr ").count()), (4, 4));
    e.undo(false).unwrap();
    assert_eq!(cells(&e).len(), 6);
    // One that was merged comes apart as it was, or in other columns.
    let c = cells(&e);
    e.merge_cells((at(c[0], 0).0, at(c[1], 1).1)).unwrap();
    let c = cells(&e);
    assert_eq!(e.merged_shape(c[0]), Some((2, 1)));
    e.split_cell_into(at(c[0], 0).1, 2, 1).unwrap();
    assert!(!part(&mut e, "word/document.xml").contains("gridSpan"));
    e.undo(false).unwrap();
    let c = cells(&e);
    e.split_cell_into(at(c[0], 0).1, 3, 1).unwrap();
    let x = part(&mut e, "word/document.xml");
    assert_eq!((x.matches("<w:gridCol ").count(), x.matches("w:gridSpan w:val=\"2\"").count()), (4, 5), "{x}");
    // Merged down: no more rows than it had, and each group of them is one.
    let mut e = editor_with(&format!("{}{}", table_xml(&[&["a", "b"], &["c", "d"], &["f", "g"]]), p("fin")));
    let c = cells(&e);
    e.merge_cells((at(c[0], 0).0, at(c[4], 1).1)).unwrap();
    let c = cells(&e);
    assert_eq!(e.merged_shape(c[0]), Some((1, 3)));
    assert!(e.split_cell_into(at(c[0], 0).1, 1, 4).is_err());
    e.split_cell_into(at(c[0], 0).1, 2, 2).unwrap();
    let x = part(&mut e, "word/document.xml");
    assert_eq!((x.matches("w:vMerge w:val=\"restart\"").count(), x.matches("<w:vMerge/>").count()), (2, 2), "{x}");
    let c = cells(&e);
    assert!(e.split_cell_into(at(c[0], 0).1, 1, 1).is_err() && e.split_cell_into(at(c[0], 0).1, 64, 1).is_err());
}

#[test]
fn formulas_in_cells() {
    let mut e = editor_with(&format!("{}{}", table_xml(&[&["Concepto", "Importe"], &["Pan", "1,50"], &["Leche", "2,25"], &["Total", ""]]), p("fin")));
    let c = cells(&e);
    let total = c[7];
    assert_eq!(e.usual_total(at(total, 0).1), "=SUM(ABOVE)");
    // Nothing to add above, and something to the left.
    let mut row = editor_with(&format!("{}{}", table_xml(&[&["2", "3", ""]]), p("fin")));
    let last = cells(&row)[2];
    assert_eq!(row.usual_total(at(last, 0).1), "=SUM(LEFT)");
    row.insert_table_formula(at(last, 0), "=SUM(LEFT)", None).unwrap();
    assert_eq!(row.paragraph(last).unwrap().text(), "5");
    let s = e.insert_table_formula(at(total, 0), "=SUM(ABOVE)", None).unwrap();
    assert_eq!(e.paragraph(total).unwrap().text(), "3,75");
    // A picture for the number; the cell's formula is replaced.
    e.insert_table_formula(s, "SUM(ABOVE)*2", Some("#,##0.00 €")).unwrap();
    assert_eq!(e.paragraph(total).unwrap().text(), "7,50 €");
    // The label cell can have its own: the number of rows above.
    e.insert_table_formula(at(c[6], 5), "COUNT(B1:B3)", None).unwrap();
    assert_eq!(e.paragraph(c[6]).unwrap().text(), "Total2");
    // Outside a table it says so.
    let last = e.neighbor(total, 1).unwrap();
    assert!(e.insert_table_formula(at(last, 0), "1+1", None).is_err());
    // Change a number and update: both formulas follow.
    let milk = c[5];
    e.replace("2,25", "3,25", Some(TextPos { p: milk, i: 0 }), at(milk, 0)).unwrap();
    assert_eq!(e.paragraph(milk).unwrap().text(), "3,25");
    let (_, n) = e.update_table_formulas(at(milk, 0)).unwrap();
    assert_eq!(n, 2);
    assert_eq!(e.paragraph(total).unwrap().text(), "9,50 €");
    // Kept in the file as fields; one undo step takes the update back.
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("=SUM(ABOVE)") && x.contains("\\# &quot;#.##0,00 €&quot;"), "{x}");
    e.undo(false);
    assert_eq!(e.paragraph(total).unwrap().text(), "7,50 €");
    let f = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!(f.paragraph(cells(&f)[7]).unwrap().text(), "7,50 €");
}

/// `1.200 €` is a thousand and more where decimals go after a comma, and the picture of the total
/// is the one Word writes there. Updating everything works out the formulas too.
#[test]
fn formulas_with_the_numbers_of_each_language() {
    let word = |lang: &str, a: &str, b: &str, picture: &str| {
        let r = |t: &str| format!("<w:r><w:rPr><w:lang w:val=\"{lang}\"/></w:rPr><w:t>{t}</w:t></w:r>");
        let c = |t: &str| format!("<w:tr><w:tc><w:p>{t}</w:p></w:tc></w:tr>");
        let field = format!("<w:fldSimple w:instr=\" =SUM(ABOVE) {picture} \">{}</w:fldSimple>", r("0"));
        let mut e = editor_with(&format!("<w:tbl><w:tblGrid><w:gridCol w:w=\"2000\"/></w:tblGrid>{}{}{}</w:tbl>{}", c(&r(a)), c(&r(b)), c(&field), p("fin")));
        let s = at(cells(&e)[0], 0);
        let (s, done) = e.update_all(s, &|_| None).unwrap();
        assert_eq!(done.fields, 1);
        let total = e.paragraph(cells(&e)[2]).unwrap().text();
        assert_eq!(e.update_all(s, &|_| None).unwrap().1.fields, 0, "it was up to date");
        total
    };
    assert_eq!(word("es-ES", "1.200 €", "450 €", ""), "1650");
    assert_eq!(word("es-ES", "1.200 €", "450 €", "\\# &quot;#.##0,00 €&quot;"), "1.650,00 €");
    assert_eq!(word("es-ES", "750,50", "1.060", "\\# &quot;#,##0.00&quot;"), "1.810,50");
    assert_eq!(word("es-ES", "12.50", "1.25", ""), "13.75");
    assert_eq!(word("en-US", "$1,200", "$450.25", "\\# &quot;$#,##0.00&quot;"), "$1,650.25");
    assert_eq!(word("en-US", "1.200", "2", ""), "3.2");
}

#[test]
fn table_properties_styles_split_and_join() {
    let mut e = editor_with(&format!("{}{}", table_xml(&[&["A", "B"], &["1", "2"], &["3", "4"]]), p("fin")));
    let c = cells(&e);
    let props = e.table_props(c[0]).unwrap();
    assert_eq!(props, TableProps { width: None, share: None, align: crate::Align::Left, indent: 0., header: 0, rows_split: true, whole: false, with_next: false, float: None });
    let new = TableProps { width: Some(300.), share: None, align: crate::Align::Center, indent: 0., header: 2, rows_split: false, whole: true, with_next: true, float: None };
    e.set_table_props(at(c[2], 0), &new).unwrap();
    assert_eq!(e.table_props(c[2]).unwrap(), new);
    // The columns follow the width: 2000 + 2000 twips become 3000 + 3000.
    let x = part(&mut e, "word/document.xml");
    assert_eq!(x.matches("w:gridCol w:w=\"3000\"").count(), 2, "{x}");
    let crate::Block::Table(t) = &e.doc.sections[0].blocks[0] else { panic!() };
    assert!(t.rows[0].header && t.rows[1].header && !t.rows[2].header && t.rows[2].cant_split && t.align == crate::Align::Center);
    // A share of the text, and nothing left of what is taken away.
    let other = TableProps { width: None, share: Some(0.5), header: 0, whole: false, with_next: false, ..new.clone() };
    e.set_table_props(at(c[2], 0), &other).unwrap();
    assert_eq!(e.table_props(c[2]).unwrap(), other);
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("w:w=\"2500\" w:type=\"pct\"") && !x.contains("keepNext") && !x.contains("tblHeader"), "{x}");
    e.set_table_props(at(c[2], 0), &new).unwrap();
    // Split before the third row, then join again.
    let c = cells(&e);
    e.split_table(at(c[4], 0)).unwrap();
    assert_eq!(e.doc.sections[0].blocks.iter().filter(|b| matches!(b, crate::Block::Table(_))).count(), 2);
    assert!(e.split_table(at(cells(&e)[0], 0)).is_err());
    let c = cells(&e);
    e.join_tables(at(c[0], 0)).unwrap();
    let tables: Vec<usize> = e.doc.sections[0].blocks.iter().filter_map(|b| if let crate::Block::Table(t) = b { Some(t.rows.len()) } else { None }).collect();
    assert_eq!(tables, [3]);
    assert!(e.join_tables(at(cells(&e)[0], 0)).is_err());
}

#[test]
fn frame_position_and_wrap_side() {
    use crate::edit::{FramePosition, NewShape, ShapeKind};
    use crate::{Place, RelativeTo, WrapSide};
    let mut e = editor_with(&p("texto"));
    let a = e.start();
    let s = (TextPos { i: 5, ..a }, TextPos { i: 5, ..a });
    let c = NewShape { kind: ShapeKind::TextBox, fill: None, shape_outline: Some((0.75, 0)), text: "nota".into(), width: 100., height: 50., x: Some(50.), y: 0. };
    let s = e.insert_shape(s, &c).unwrap();
    let id = e.object_at(TextPos { p: a.p, i: 5 }).unwrap();
    let f = e.frame_position(id).unwrap();
    assert_eq!(f.side, WrapSide::Both);
    let new = FramePosition { h: (RelativeTo::Margin, Place::Offset(72.)), v: (RelativeTo::Page, Place::Offset(144.)), side: WrapSide::Left, distance: [9., 18., 0., 27.] };
    e.set_frame_position(s, id, &new).unwrap();
    let f = e.frame_position(id).unwrap();
    assert_eq!(f.h.0, RelativeTo::Margin);
    assert_eq!(f.v.0, RelativeTo::Page);
    assert_eq!((f.h.1, f.v.1, f.side), (Place::Offset(72.), Place::Offset(144.), WrapSide::Left));
    // The model sees it as the layout will.
    let crate::Block::Paragraph(q) = &e.doc.sections[0].blocks[0] else { panic!() };
    let an = q.chunks.iter().find_map(|r| if let crate::RunContent::Object(o) = &r.content { o.anchor.clone() } else { None }).unwrap();
    assert_eq!((an.h.0, an.v.0, an.side), (RelativeTo::Margin, RelativeTo::Page, WrapSide::Left));
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("wrapText=\"left\"") && x.contains("relativeFrom=\"margin\""), "{x}");
    // To one side instead of at a distance, and back.
    let aligned = FramePosition { h: (RelativeTo::Margin, Place::Aligned(0.5)), v: (RelativeTo::Page, Place::Aligned(1.)), ..new };
    e.set_frame_position(s, id, &aligned).unwrap();
    assert_eq!(e.frame_position(id), Some(aligned));
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("align>center<") && x.contains("align>bottom<") && !x.contains("posOffset"), "{x}");
    e.set_frame_position(s, id, &new).unwrap();
    assert_eq!(e.frame_position(id), Some(new));
}

/// The page numbers end where the text of the section of the index does.
#[test]
fn the_index_is_as_wide_as_its_section() {
    let section = |w: u32| format!("<w:p><w:pPr><w:sectPr><w:pgSz w:w=\"{w}\" w:h=\"9000\"/><w:pgMar w:left=\"1000\" w:right=\"1000\" w:top=\"1000\" w:bottom=\"1000\"/></w:sectPr></w:pPr></w:p>");
    let mut e = editor_with(&["<w:p><w:r><w:t>uno</w:t></w:r></w:p>", &section(8000), "<w:p><w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr><w:r><w:t>dos</w:t></w:r></w:p>", &section(14000)].concat());
    let crate::Block::Paragraph(q) = &e.doc.sections[1].blocks[0] else { panic!() };
    let s = TextPos { p: q.id, i: 0 };
    e.insert_toc((s, s), &|_| Some(1)).unwrap();
    assert!(part(&mut e, "word/document.xml").contains("w:pos=\"12000\""));
    // Brought up to date from another section, it stays where it was.
    let s = e.start();
    e.insert_toc((s, s), &|_| Some(2)).unwrap();
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("w:pos=\"12000\"") && !x.contains("w:pos=\"6000\""), "{x}");
}

/// The stops of the styles of LibreOffice, before the edge of the text, do not catch the page numbers.
#[test]
fn the_stops_of_the_style_give_way_to_that_of_the_index() {
    let mut q = ooxml::Package::from_bytes(editor_with("<w:p><w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr><w:r><w:t>uno</w:t></w:r></w:p>").bytes().unwrap()).unwrap();
    let styles = String::from_utf8(q.part("word/styles.xml").unwrap()).unwrap();
    let toc = "<w:style w:type=\"paragraph\" w:styleId=\"TOC1\"><w:name w:val=\"toc 1\"/><w:pPr><w:tabs><w:tab w:val=\"right\" w:pos=\"2355\"/></w:tabs></w:pPr></w:style></w:styles>";
    q.set("word/styles.xml", styles.replace("</w:styles>", toc).into_bytes());
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    let s = e.start();
    e.insert_toc((s, s), &|_| Some(1)).unwrap();
    let entry = e.doc.sections[0].blocks.iter().find_map(|b| if let crate::Block::Paragraph(p) = b { p.text().contains("uno\t1").then_some(p) } else { None }).unwrap();
    assert_eq!(entry.prop.tabs.len(), 1, "{:?}", entry.prop.tabs);
    assert!(entry.prop.tabs[0].pos > 120.);
}

/// A new index takes the place of what is selected, whatever is around it, in one undo step.
#[test]
fn an_index_replaces_the_selection() {
    let heading = "<w:p><w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr><w:r><w:t>Head</w:t></w:r></w:p>";
    let body = format!("{}{}{heading}", p("before HERE after"), p("HERE"));
    type Put = fn(&mut Editor, Selection) -> Result<Selection, String>;
    let all: [Put; 4] = [
        |e, s| e.insert_toc(s, &|_| Some(1)),
        |e, s| e.insert_alphabetical_index(s, "", false, &|_| Some(1)),
        |e, s| e.insert_table_of_figures(s, "Figure", "", &|_| Some(1)),
        |e, s| e.insert_bibliography(s, ""),
    ];
    for put in all {
        let mut e = editor_with(&body);
        let first = e.start().p;
        let second = e.neighbor(first, 1).unwrap();
        let before = texts(&e);
        // The whole paragraph: nothing is left of it.
        put(&mut e, (at(second, 0).0, at(second, 4).0)).unwrap();
        let v = texts(&e);
        assert_eq!((v[0].as_str(), v.last().unwrap().as_str()), ("before HERE after", "Head"));
        assert!(v.len() > 2 && !v.contains(&"HERE".to_string()), "{v:?}");
        e.undo(false).unwrap();
        assert_eq!(texts(&e), before);
        // In the middle: between the two halves.
        put(&mut e, (at(first, 7).0, at(first, 11).0)).unwrap();
        let v = texts(&e);
        assert_eq!(v[0], "before ");
        assert!(v.iter().position(|t| t == " after").is_some_and(|i| i > 1), "{v:?}");
        e.undo(false).unwrap();
        assert_eq!(texts(&e), before);
    }
    // Not in a table, and then nothing is lost.
    let mut e = editor_with(&format!("<w:tbl><w:tblGrid><w:gridCol/></w:tblGrid><w:tr><w:tc>{}</w:tc></w:tr></w:tbl>{heading}", p("cell")));
    let c = e.start().p;
    assert!(e.insert_toc((at(c, 0).0, at(c, 4).0), &|_| Some(1)).is_err());
    assert_eq!(texts(&e), ["cell", "Head"]);
}

#[test]
fn table_properties_not_touched_stay_as_they_were() {
    let rows = vec![&["x"][..]; 120];
    let t = table_xml(&rows).replace("<w:tr>", "<w:tr><w:trPr><w:tblHeader w:val=\"1\"/></w:trPr>");
    let w = |v: &str| {
        let pr = format!("<w:tbl><w:tblPr><w:tblW w:w=\"{v}\" w:type=\"pct\"/><w:tblInd w:w=\"113\" w:type=\"dxa\"/></w:tblPr>");
        t.replacen("<w:tbl>", &pr, 1) + &p("fin")
    };
    for v in ["5104", "1667", "33.3%"] {
        let mut e = editor_with(&w(v));
        let c = cells(&e)[0];
        let mut q = e.table_props(c).unwrap();
        assert_eq!(q.header, 120);
        q.align = crate::Align::Center;
        e.set_table_props(at(c, 0), &q).unwrap();
        let x = part(&mut e, "word/document.xml");
        assert!(x.contains(&format!("w:tblW w:w=\"{v}\" w:type=\"pct\"")) && x.contains("w:jc w:val=\"center\"") && x.matches("<w:tblHeader w:val=\"1\"/>").count() == 120, "{}", &x[..1500]);
    }
}

#[test]
fn the_title_of_the_alphabetical_index_stays() {
    let page = |_: u32| Some(1);
    let mut e = editor_with(&format!("{}{}", p("Las manzanas"), p("Fin")));
    let s = at(e.start().p, 3);
    e.insert_index_entry(s, "manzana", "").unwrap();
    e.insert_alphabetical_index(s, "Mis palabras", true, &page).unwrap();
    for _ in 0..2 {
        let s = (e.start(), e.start());
        e.update_all(s, &page).unwrap();
        assert_eq!(texts(&e), ["Mis palabras", "M", "manzana, 1", "Las manzanas", "Fin"]);
        assert_eq!(e.alphabetical_index_title().as_deref(), Some("Mis palabras"));
        let x = part(&mut e, "word/document.xml");
        assert_eq!((x.matches("INDEX").count(), x.matches("w:val=\"28\"").count()), (1, 1), "{x}");
    }
    // Before the field, which is all that Word makes again; also the one of a file with it inside.
    let after = |e: &mut Editor| {
        let x = part(e, "word/document.xml");
        assert!(x.find("Mis palabras") < x.find("INDEX") && x.contains("docPartGallery w:val=\"Index\""), "{x}");
        assert_eq!(x.matches("Mis palabras").count(), 1);
    };
    after(&mut e);
    let fc = |t: &str| format!("<w:r><w:fldChar w:fldCharType=\"{t}\"/></w:r>");
    let old = format!("<w:p>{}<w:r><w:instrText> INDEX \\e \", \" </w:instrText></w:r>{}<w:r><w:t>Mis palabras</w:t></w:r></w:p><w:p><w:pPr><w:ind w:left=\"220\" w:hanging=\"220\"/></w:pPr><w:r><w:t>uva, 3</w:t></w:r>{}</w:p>{}", fc("begin"), fc("separate"), fc("end"), p("Fin"));
    let mut f = editor_with(&old);
    let s = (f.start(), f.start());
    let last = f.neighbor(f.neighbor(s.0.p, 1).unwrap(), 1).unwrap();
    f.insert_index_entry(at(last, 3), "uva", "").unwrap();
    for _ in 0..2 {
        f.insert_alphabetical_index(s, "Mis palabras", false, &page).unwrap();
        assert_eq!(texts(&f), ["Mis palabras", "uva, 1", "Fin"]);
        after(&mut f);
    }
    // Without a title or without letters nothing of the index is taken for one.
    for letters in [true, false] {
        let s = (e.start(), e.start());
        e.insert_alphabetical_index(s, "", letters, &page).unwrap();
        e.update_all(s, &page).unwrap();
        assert_eq!(texts(&e).len(), if letters { 4 } else { 3 });
        assert_eq!(e.alphabetical_index_title(), None);
    }
}

/// An index at the end of a control with more text: only the paragraph before it may be its title.
#[test]
fn the_text_before_an_index_in_a_control_stays() {
    let fc = |t: &str| format!("<w:r><w:fldChar w:fldCharType=\"{t}\"/></w:r>");
    let index = format!("<w:p>{}<w:r><w:instrText> INDEX \\e \", \" </w:instrText></w:r>{}<w:r><w:t>uva, 3</w:t></w:r>{}</w:p>", fc("begin"), fc("separate"), fc("end"));
    let body = format!("<w:sdt><w:sdtPr/><w:sdtContent>{}{}{}{index}</w:sdtContent></w:sdt>{}", p("Uno"), p("Dos"), p("Tres"), p("Fin"));
    for title in ["Tres", "Otro"] {
        let mut e = editor_with(&body);
        let s = (e.start(), e.start());
        e.insert_index_entry(s, "uva", "").unwrap();
        assert_eq!(e.alphabetical_index_title().as_deref(), Some("Tres"));
        e.insert_alphabetical_index(s, title, false, &|_| Some(1)).unwrap();
        assert_eq!(texts(&e), ["Uno", "Dos", title, "uva, 1", "Fin"]);
    }
}

/// Marking an entry everywhere does not go over the whole document for each place.
#[test]
fn an_entry_in_many_places() {
    let took = |n: usize| {
        let mut e = editor_with(&p("the red fox").repeat(n));
        let s = (e.start(), e.start());
        let time = testdir::CpuTimer::start();
        assert_eq!(e.insert_index_entries(s, "fox", "fox", "").unwrap().1, n);
        let t = time.elapsed().as_secs_f64();
        e.undo(false).unwrap();
        println!("{n}: {t:.2} s");
        t
    };
    let (few, many) = (took(1500), took(12_000));
    assert!(many < few.max(0.05) * 30., "{few} {many}");
}
