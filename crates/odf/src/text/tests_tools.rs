//! Alphabetical index, table formulas and frames through ODT.
use super::tests::{odt, well_formed};
use super::*;
use document::edit::{Editor, TextPos};

fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap().to_vec()).unwrap()
}
fn editor(b: &[u8]) -> Editor {
    Editor::new(b.to_vec()).unwrap()
}

#[test]
fn index_from_word_to_odt_and_back() {
    let mut e = Editor::blank();
    let s = (e.start(), e.start());
    let s = e.write(s, "Las manzanas", &[]).unwrap();
    e.insert_index_entry(s, "Fruta", "manzana").unwrap();
    e.insert_index_entry(s, "Árbol", "").unwrap();
    let start = e.start().p;
    let at = (TextPos { p: start, i: 0 }, TextPos { p: start, i: 0 });
    e.insert_alphabetical_index(at, "Índice alfabético", true, &|_| Some(2)).unwrap();
    let docx = e.bytes().unwrap();
    let o = from_docx(&docx).unwrap();
    well_formed(&o.bytes);
    let c = part(&o.bytes, "content.xml");
    assert!(c.contains("<text:alphabetical-index-mark text:string-value=\"manzana\" text:key1=\"Fruta\"/>"), "{c}");
    assert!(c.contains("<text:alphabetical-index-mark text:string-value=\"Árbol\"/>"), "{c}");
    assert!(c.contains("<text:alphabetical-index ") && c.contains("text:alphabetical-separators=\"true\""), "{c}");
    assert!(c.contains(">manzana, 2<"), "{c}");
    // Back to Word: the entries and the index are still there.
    let back = to_docx(&o.bytes).unwrap().bytes;
    let f = editor(&back);
    assert!(f.has_alphabetical_index());
    let mut v: Vec<(String, String)> = f.index_entries().into_iter().map(|(_, a, b)| (a, b)).collect();
    v.sort();
    assert_eq!(v, [("Fruta".to_string(), "manzana".to_string()), ("Árbol".into(), String::new())]);
    let x = part(&back, "word/document.xml");
    assert_eq!(x.matches("INDEX \\h").count(), 1, "{x}");
}

#[test]
fn index_from_libreoffice() {
    let body = r#"<text:alphabetical-index text:name="Índice alfabético1"><text:alphabetical-index-source text:alphabetic-separators="true"><text:index-title-template>Índice</text:index-title-template></text:alphabetical-index-source><text:index-body><text:index-title><text:p>Índice</text:p></text:index-title><text:p>A</text:p><text:p>agua, 1</text:p></text:index-body></text:alphabetical-index><text:p>El <text:alphabetical-index-mark text:string-value="agua"/>agua y la <text:alphabetical-index-mark-start text:id="m1" text:key1="Frutas"/>pera<text:alphabetical-index-mark-end text:id="m1"/>.</text:p>"#;
    let b = odt("", "", body, r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/>"#);
    let x = to_docx(&b).unwrap().bytes;
    let e = editor(&x);
    assert!(e.has_alphabetical_index());
    let v: Vec<(String, String)> = e.index_entries().into_iter().map(|(_, a, b)| (a, b)).collect();
    assert_eq!(v, [("agua".to_string(), String::new()), ("Frutas".into(), "pera".into())]);
    let t: Vec<String> = e.doc.sections[0].blocks.iter().filter_map(|b| if let document::Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect();
    assert_eq!(t, ["Índice", "A", "agua, 1", "El agua y la pera."]);
    // Its title is known to be so.
    assert_eq!(e.alphabetical_index_title().as_deref(), Some("Índice"));
    let c = part(&from_docx(&x).unwrap().bytes, "content.xml");
    assert!(c.contains("<text:index-title") && c.matches(">Índice<").count() >= 1, "{c}");
    // The name that RustyOffice gave to its letters is read, and written as LibreOffice has it.
    assert!(part(&x, "word/document.xml").contains("INDEX \\h"));
    assert!(c.contains("text:alphabetical-separators=\"true\"") && !c.contains("alphabetic-"), "{c}");
}

#[test]
fn hyphenation_options_both_ways() {
    use document::typography::HyphenOptions;
    let mut e = Editor::blank();
    let s = (e.start(), e.start());
    let s = e.write(s, "Hola\u{AD}mundo", &[]).unwrap();
    e.set_hyphenation(s, true).unwrap();
    e.set_hyphen_options(s, HyphenOptions { zone: 12., limit: 3, no_caps: true }).unwrap();
    let o = from_docx(&e.bytes().unwrap()).unwrap();
    well_formed(&o.bytes);
    let st = part(&o.bytes, "styles.xml");
    assert!(st.contains("fo:hyphenation-ladder-count=\"3\"") && st.contains("loext:hyphenation-zone=\"12pt\"") && st.contains("loext:hyphenation-no-caps=\"true\""), "{st}");
    assert!(part(&o.bytes, "content.xml").contains("Hola\u{AD}mundo"));
    let f = editor(&to_docx(&o.bytes).unwrap().bytes);
    assert_eq!(f.doc.hyphen_options, HyphenOptions { zone: 12., limit: 3, no_caps: true });
    // A LibreOffice file without a zone keeps LibreOffice's, which is none.
    let styles = r#"<style:default-style style:family="paragraph"><style:paragraph-properties fo:hyphenation-ladder-count="no-limit"/><style:text-properties fo:hyphenate="true"/></style:default-style>"#;
    let b = odt(styles, "", "<text:p>Hola</text:p>", r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/>"#);
    let f = editor(&to_docx(&b).unwrap().bytes);
    assert_eq!(f.doc.hyphen_options, HyphenOptions { zone: 0., limit: 0, no_caps: false });
}

#[test]
fn table_formulas_both_ways() {
    let mut e = Editor::blank();
    let s = (e.start(), e.start());
    let s = e.insert_table(s, 3, 2).unwrap();
    let mut cells = vec![];
    let mut q = Some(s.1.p);
    while let Some(x) = q.filter(|x| e.in_table(*x)) {
        cells.push(x);
        q = e.neighbor(x, 1);
    }
    let at = |p: u32| (TextPos { p, i: 0 }, TextPos { p, i: 0 });
    e.write(at(cells[1]), "4", &[]).unwrap();
    e.write(at(cells[3]), "6", &[]).unwrap();
    e.insert_table_formula(at(cells[5]), "SUM(ABOVE)", None).unwrap();
    assert_eq!(e.paragraph(cells[5]).unwrap().text(), "10");
    let o = from_docx(&e.bytes().unwrap()).unwrap();
    well_formed(&o.bytes);
    let c = part(&o.bytes, "content.xml");
    assert!(c.contains("office:value-type=\"float\" office:value=\"10\" table:formula=\"ooow:sum &lt;B1:B2&gt;\""), "{c}");
    let f = editor(&to_docx(&o.bytes).unwrap().bytes);
    let mut f = f;
    let x = part(&f.bytes().unwrap(), "word/document.xml");
    assert!(x.contains("=SUM(B1:B2)"), "{x}");
    // Thousands are not decimals, and Word's picture has the separators of its language.
    e.write(at(cells[3]), "1.60", &[]).unwrap();
    e.insert_table_formula(at(cells[5]), "SUM(ABOVE)", Some("#,##0 €")).unwrap();
    assert_eq!(e.paragraph(cells[5]).unwrap().text(), "1.610 €");
    let c = part(&from_docx(&e.bytes().unwrap()).unwrap().bytes, "content.xml");
    assert!(c.contains("office:value=\"1610\"") && c.contains("number:grouping=\"true\"") && !c.contains("number:decimal-places=\"3\""), "{c}");
    // From LibreOffice: the formula is kept and can be updated.
    let body = r#"<table:table table:name="T"><table:table-column table:number-columns-repeated="2"/><table:table-row><table:table-cell office:value-type="float" office:value="2"><text:p>2</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="3"><text:p>3</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell table:formula="ooow:&lt;A1&gt;*&lt;B1&gt;" office:value-type="float" office:value="6"><text:p>6</text:p></table:table-cell><table:table-cell table:formula="ooow:sum &lt;A1:B1&gt;" office:value-type="float" office:value="5"><text:p>5</text:p></table:table-cell></table:table-row></table:table><text:p/>"#;
    let b = odt("", "", body, r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/>"#);
    let mut f = editor(&to_docx(&b).unwrap().bytes);
    let s = (f.start(), f.start());
    let (_, n) = f.update_table_formulas(s).unwrap();
    assert_eq!(n, 2);
    let x = part(&f.bytes().unwrap(), "word/document.xml");
    assert!(x.contains("=A1*B1") && x.contains("=SUM(A1:B1)"), "{x}");
}

/// A formula that LibreOffice does not have goes as a field with its result: before, such a document could not be saved.
#[test]
fn formulas_that_only_word_has_leave_their_result() {
    let body = r#"<table:table table:name="T"><table:table-column table:number-columns-repeated="2"/><table:table-row><table:table-cell><text:p>2</text:p></table:table-cell><table:table-cell table:formula="ooow:&lt;A1&gt;*3" office:value-type="float" office:value="6"><text:p>6</text:p></table:table-cell></table:table-row></table:table><text:p/>"#;
    let docx = to_docx(&odt("", "", body, r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/>"#)).unwrap().bytes;
    let x = part(&docx, "word/document.xml");
    assert!(x.contains(" =A1*3 "), "{x}");
    for (f, there) in [("IF(A1&gt;1,2,3)", None), ("SUM(A1,A1*2)", None), ("SUM(ABOVE)", None), ("foo(A1)", None), ("", None), ("max (A1:A1)|(A1)", Some("max &lt;A1:A1&gt;|&lt;A1&gt;")), ("(A1)+(A1)", Some("(&lt;A1&gt;)+(&lt;A1&gt;)")), ("SUM(LEFT)", Some("sum &lt;A1:A1&gt;"))] {
        let mut q = ooxml::Package::from_bytes(docx.clone()).unwrap();
        q.set("word/document.xml", x.replace(" =A1*3 ", &format!(" ={f} ")).into_bytes());
        let o = from_docx(&q.write().unwrap()).unwrap();
        let c = part(&o.bytes, "content.xml");
        assert!(c.contains(">6<"), "{f}: {c}");
        assert_eq!((c.contains("table:formula="), c.contains("field.UNHANDLED"), o.warnings.len()), (there.is_some(), there.is_none(), 0), "{f}: {:?}", o.warnings);
        assert!(there.is_none_or(|t| c.contains(&format!("table:formula=\"ooow:{t}\""))), "{f}: {c}");
    }
}

/// A note with a mark of its own does not count, and neither its text nor the note say it twice.
#[test]
fn notes_with_a_mark_of_their_own() {
    let note = |class: &str, own: &str, t: &str| format!("<text:note text:note-class=\"{class}\"><text:note-citation{own}>x</text:note-citation><text:note-body><text:p>{t}</text:p></text:note-body></text:note>");
    let body = format!("<text:p>a{}b{}c{}d{}</text:p>", note("footnote", "", "una"), note("footnote", " text:label=\"*&lt;4\"", "propia"), note("footnote", "", "dos"), note("endnote", " text:label=\"†\"", "fin"));
    let docx = to_docx(&odt("", "", &body, r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/>"#)).unwrap().bytes;
    let x = part(&docx, "word/document.xml");
    assert!(x.contains("<w:footnoteReference w:customMarkFollows=\"1\" w:id=\"2\"/><w:t xml:space=\"preserve\">*&lt;4</w:t></w:r>") && x.matches("customMarkFollows").count() == 2, "{x}");
    let n = part(&docx, "word/footnotes.xml");
    assert!(n.contains("<w:t xml:space=\"preserve\">*&lt;4</w:t></w:r>") && n.matches("<w:footnoteRef/>").count() == 2, "{n}");
    let seen = |docx: &[u8]| {
        let c = part(&from_docx(docx).unwrap().bytes, "content.xml");
        for t in ["<text:note-citation>1</text:note-citation>", "<text:note-citation text:label=\"*&lt;4\">*&lt;4</text:note-citation>", "<text:note-citation>2</text:note-citation>", "<text:note-citation text:label=\"†\">†</text:note-citation>"] {
            assert!(c.contains(t), "{t}: {c}");
        }
        assert!(["una", "propia", "dos", "fin"].iter().all(|t| c.contains(&format!(">{t}</text:p>"))) && c.contains("</text:note>c"), "{c}");
        assert!(!c.contains("<text:tab/>") && !c.contains("<text:s/>") && !c.contains("> "), "{c}");
    };
    seen(&docx);
    // As LibreOffice writes it, with a tab and the mark in its style; and Word, in another run.
    let mut q = ooxml::Package::from_bytes(docx.clone()).unwrap();
    q.set("word/footnotes.xml", n.replacen("*&lt;4</w:t></w:r><w:r><w:t xml:space=\"preserve\"> </w:t></w:r>", "*&lt;4</w:t></w:r><w:r><w:tab/></w:r>", 1).into_bytes());
    seen(&q.write().unwrap());
    // Without the mark that it says, it is one more.
    let mut q = ooxml::Package::from_bytes(docx.clone()).unwrap();
    q.set("word/document.xml", x.replace("<w:t xml:space=\"preserve\">*&lt;4</w:t>", "").into_bytes());
    let c = part(&from_docx(&q.write().unwrap()).unwrap().bytes, "content.xml");
    assert!(c.contains("<text:note-citation>3</text:note-citation>") && !c.contains("text:label=\"*"), "{c}");
    let r = String::from_utf8(to_rtf(&docx, &mut |_, _| None).unwrap().bytes).unwrap();
    assert_eq!((r.matches("\\chftn ").count(), r.matches("*<4").count()), (4, 2), "{r}");
}

/// The count of pages keeps its own numbers.
#[test]
fn the_count_of_pages_in_other_numbers() {
    let docx = to_docx(&odt("", "", "<text:p>de <text:page-count>3</text:page-count></text:p>", r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/>"#)).unwrap().bytes;
    for (switch, seen) in [("ROMAN", " style:num-format=\"I\""), ("alphabetic", " style:num-format=\"a\" style:num-letter-sync=\"true\""), ("Arabic", "")] {
        let mut q = ooxml::Package::from_bytes(docx.clone()).unwrap();
        let x = part(&docx, "word/document.xml");
        assert!(x.contains("\" NUMPAGES \""), "{x}");
        q.set("word/document.xml", x.replace("\" NUMPAGES \"", &format!("\" NUMPAGES \\* {switch} \\* MERGEFORMAT \"")).into_bytes());
        let docx = q.write().unwrap();
        let c = part(&from_docx(&docx).unwrap().bytes, "content.xml");
        assert!(c.contains(&format!("<text:page-count{seen}>3</text:page-count>")), "{switch}: {c}");
        let r = String::from_utf8(to_rtf(&docx, &mut |_, _| None).unwrap().bytes).unwrap();
        assert_eq!(r.contains(&format!("NUMPAGES \\\\* {switch}")), !seen.is_empty(), "{r}");
    }
}

/// A list that goes on after another one of its style has the number LibreOffice gives it.
#[test]
fn lists_that_go_on_after_another_of_their_style() {
    let auto = r#"<text:list-style style:name="L"><text:list-level-style-number text:level="1" style:num-suffix="." style:num-format="1"/><text:list-level-style-number text:level="2" style:num-suffix="." style:num-format="1" text:display-levels="2"/></text:list-style>"#;
    let list = |id: &str, on: &str, items: &str| format!("<text:list xml:id=\"{id}\" text:style-name=\"L\"{}>{items}</text:list>", if on.is_empty() { String::new() } else { format!(" text:continue-list=\"{on}\"") });
    let one = "<text:list-item><text:p>x</text:p></text:list-item>";
    let two = format!("<text:list-item><text:p>x</text:p><text:list>{one}</text:list></text:list-item>");
    let body = [list("a", "", &format!("{one}{two}")), list("b", "", one), list("c", "a", &two), list("d", "b", one), list("e", "c", one)].concat();
    let mut b = to_docx(&odt(auto, "", &body, r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/>"#)).unwrap().bytes;
    for round in 0..3 {
        let e = document::edit::Editor::new(b.clone()).unwrap();
        let mut labels = vec![];
        document::paragraphs(&e.doc.sections[0].blocks, &mut |p| labels.extend(p.mark.as_ref().map(|m| m.text.to_string())));
        assert_eq!(labels, ["1.", "2.", "2.1.", "1.", "3.", "3.1.", "2.", "4."], "{round}");
        b = to_docx(&from_docx(&b).unwrap().bytes).unwrap().bytes;
    }
}

/// A page break in the middle of a numbered heading, or of an item: it has one number, not two.
#[test]
fn a_page_break_inside_what_has_a_number() {
    let styles = "<w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"heading 1\"/><w:pPr><w:numPr><w:numId w:val=\"1\"/></w:numPr><w:outlineLvl w:val=\"0\"/></w:pPr></w:style><w:style w:type=\"paragraph\" w:styleId=\"Step\"><w:name w:val=\"Step\"/><w:pPr><w:numPr><w:numId w:val=\"1\"/></w:numPr></w:pPr></w:style>";
    let p = |pp: &str, broken: bool| format!("<w:p><w:pPr>{pp}</w:pPr><w:r><w:t>a</w:t></w:r>{}</w:p>", if broken { "<w:r><w:br w:type=\"page\"/><w:t>b</w:t></w:r>" } else { "" });
    for pp in ["<w:pStyle w:val=\"Heading1\"/>", "<w:pStyle w:val=\"Step\"/>", "<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>"] {
        let mut b = super::tests_roundtrip::docx(&[p(pp, false), p(pp, true), p(pp, false)].concat(), styles, "", "<w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>", "");
        for round in 0..3 {
            let e = document::edit::Editor::new(b.clone()).unwrap();
            let mut marks = vec![];
            document::paragraphs(&e.doc.sections[0].blocks, &mut |p| marks.extend(p.mark.as_ref().map(|m| m.text.to_string()).filter(|m| !m.trim().is_empty())));
            assert_eq!(marks, ["1.", "2.", "3."], "{pp} {round}");
            b = to_docx(&from_docx(&b).unwrap().bytes).unwrap().bytes;
        }
    }
}

/// Headings with the number of their style, among others that say it themselves: one count, and those
/// that start again do so there.
#[test]
fn numbers_of_the_style_and_of_the_paragraph_are_one_count() {
    let numbers = "<w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num><w:num w:numId=\"2\"><w:abstractNumId w:val=\"0\"/><w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"1\"/></w:lvlOverride></w:num>";
    let style = |id: &str, more: &str| format!("<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{id}\"/>{more}</w:style>");
    let step = style("Step", "<w:pPr><w:numPr><w:numId w:val=\"1\"/></w:numPr></w:pPr>") + &style("Child", "<w:basedOn w:val=\"Step\"/>");
    let p = |c: char| match c {
        's' => "<w:p><w:pPr><w:pStyle w:val=\"Step\"/></w:pPr><w:r><w:t>a</w:t></w:r></w:p>".to_string(),
        'c' => "<w:p><w:pPr><w:pStyle w:val=\"Child\"/></w:pPr><w:r><w:t>a</w:t></w:r></w:p>".to_string(),
        n => format!("<w:p><w:pPr><w:pStyle w:val=\"Step\"/><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"{n}\"/></w:numPr></w:pPr><w:r><w:t>a</w:t></w:r></w:p>"),
    };
    for (body, want) in [("s11s1", "1. 2. 3. 4. 5."), ("s2", "1. 1."), ("ss2sc", "1. 2. 1. 2. 3."), ("c1s2", "1. 2. 3. 1."), ("12s", "1. 1. 2.")] {
        let mut b = super::tests_roundtrip::docx(&body.chars().map(p).collect::<String>(), &step, "", numbers, "");
        let rtf = String::from_utf8(to_rtf(&b, &mut |_, _| None).unwrap().bytes).unwrap();
        let said: Vec<_> = rtf.split("{\\listtext ").skip(1).map(|x| x.split('\\').next().unwrap()).collect();
        assert_eq!(said.join(" "), want, "{body} {rtf}");
        for round in 0..3 {
            let e = document::edit::Editor::new(b.clone()).unwrap();
            let mut v = vec![];
            document::paragraphs(&e.doc.sections[0].blocks, &mut |p| v.extend(p.mark.as_ref().map(|m| m.text.to_string())));
            assert_eq!(v.join(" "), want, "{body} {round}");
            b = to_docx(&from_docx(&b).unwrap().bytes).unwrap().bytes;
        }
    }
}

/// A header with the list of the text: each one counts by itself, there and back.
#[test]
fn lists_of_a_header_count_apart() {
    let item = |n: u32| format!("<w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"{n}\"/></w:numPr></w:pPr><w:r><w:t>a</w:t></w:r></w:p>");
    let numbers = "<w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num><w:num w:numId=\"2\"><w:abstractNumId w:val=\"0\"/><w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"1\"/></w:lvlOverride></w:num>";
    let b = super::tests_roundtrip::docx(&(item(1).repeat(2) + &item(2).repeat(2)), "", "", numbers, "");
    let mut e = document::edit::Editor::new(b).unwrap();
    let s = (e.start(), e.start());
    e.set_header_text(s, false, &document::edit::HeaderText { zones: ["Report".into(), String::new(), String::new()], more: false }).unwrap();
    let b = e.bytes().unwrap();
    let mut q = ooxml::Package::from_bytes(b.clone()).unwrap();
    let name = q.names().find(|n| n.starts_with("word/") && part(&b, n).contains("Report")).unwrap().to_string();
    let x = part(&b, &name);
    let end = x.rfind("</").unwrap();
    q.set(&name, format!("{}{}{}", &x[..end], item(1).repeat(2) + &item(2), &x[end..]).into_bytes());
    let mut b = q.write().unwrap();
    for round in 0..3 {
        let e = document::edit::Editor::new(b.clone()).unwrap();
        let marks = |b: &[document::Block]| {
            let mut v = vec![];
            document::paragraphs(b, &mut |p| v.extend(p.mark.as_ref().map(|m| m.text.to_string())));
            v.join(" ")
        };
        let s = &e.doc.sections[0];
        assert_eq!((marks(&s.blocks), marks(s.headers[0].as_ref().unwrap())), ("1. 2. 1. 2.".into(), "1. 2. 1.".into()), "{round}");
        b = to_docx(&from_docx(&b).unwrap().bytes).unwrap().bytes;
    }
}

/// Numbers with more zeros: Word has no name for them.
#[test]
fn lists_with_two_or_more_zeros() {
    let styles = r#"<text:list-style style:name="L"><text:list-level-style-number text:level="1" style:num-suffix="." style:num-format="001, 002, 003, ..."/><text:list-level-style-number text:level="2" style:num-format="00001, 00002, 00003, ..."/></text:list-style>"#;
    let body = r#"<text:list text:style-name="L"><text:list-item><text:p>a</text:p><text:list><text:list-item><text:p>b</text:p></text:list-item></text:list></text:list-item></text:list>"#;
    let docx = to_docx(&odt(styles, "", body, r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/>"#)).unwrap().bytes;
    let x = part(&docx, "word/numbering.xml");
    assert!(x.contains("<mc:Choice Requires=\"w14\"><w:numFmt w:val=\"custom\" w:format=\"001, 002, 003, ...\"/></mc:Choice><mc:Fallback><w:numFmt w:val=\"decimal\"/></mc:Fallback>"), "{x}");
    let mut e = editor(&docx);
    let p = e.start().p;
    let (levels, _) = e.list_levels(p).unwrap();
    assert_eq!((&levels[0].format[..], &levels[1].format[..]), ("001, 002, 003, ...", "00001, 00002, 00003, ..."));
    assert_eq!(e.paragraph(p).unwrap().mark.as_ref().map(|m| m.text.clone()).as_deref(), Some("001."));
    let c = part(&from_docx(&docx).unwrap().bytes, "styles.xml") + &part(&from_docx(&docx).unwrap().bytes, "content.xml");
    assert!(c.contains("style:num-format=\"001, 002, 003, ...\"") && c.contains("style:num-format=\"00001, 00002, 00003, ...\""), "{c}");
    // Another text for them, and then other numbers.
    for (format, n) in [("001, 002, 003, ...", 1), ("upperRoman", 0)] {
        let mut l = levels.clone();
        (l[0].format, l[0].text) = (format.into(), "(%1)".into());
        e.set_list((TextPos { p, i: 0 }, TextPos { p, i: 0 }), &l).unwrap();
        assert_eq!(e.list_levels(p).unwrap().0[0], l[0]);
        let x = part(&e.bytes().unwrap(), "word/numbering.xml");
        let last = &x[x.rfind("w:abstractNum ").unwrap()..];
        let last = &last[..last.find("</w:lvl>").unwrap()];
        assert_eq!((last.matches("AlternateContent>").count(), last.matches("custom").count(), last.matches("numFmt").count()), (n, n, 1 + n), "{last}");
    }
}

/// The borders of a thick and a thin line take what they do in Word, not three times the thick one.
#[test]
fn borders_of_a_thick_and_a_thin_line() {
    let docx = to_docx(&odt("", "", "<text:p>a</text:p>", r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/>"#)).unwrap().bytes;
    let x = part(&docx, "word/document.xml");
    for (kind, whole) in [("thinThickSmallGap", "7.5pt"), ("thickThinMediumGap", "12pt"), ("thinThickThinSmallGap", "9pt"), ("double", "18pt")] {
        let mut q = ooxml::Package::from_bytes(docx.clone()).unwrap();
        let changed = x.replacen("<w:pPr>", &format!("<w:pPr><w:pBdr><w:top w:val=\"{kind}\" w:sz=\"48\" w:color=\"FF0000\"/></w:pBdr>"), 1);
        assert_ne!(x, changed, "{x}");
        q.set("word/document.xml", changed.into_bytes());
        let c = part(&from_docx(&q.write().unwrap()).unwrap().bytes, "content.xml");
        assert!(c.contains(&format!("fo:border-top=\"{whole} double #FF0000\"")), "{kind}: {c}");
    }
}

#[test]
fn frame_side_and_position_both_ways() {
    use document::edit::{FramePosition, NewShape, ShapeKind};
    use document::{Place, RelativeTo, WrapSide};
    let mut e = Editor::blank();
    let a = e.start();
    e.write((a, a), "texto", &[]).unwrap();
    let s = (TextPos { i: 5, ..a }, TextPos { i: 5, ..a });
    let c = NewShape { kind: ShapeKind::TextBox, fill: None, shape_outline: Some((0.75, 0)), text: "nota".into(), width: 100., height: 50., x: Some(50.), y: 0. };
    let s = e.insert_shape(s, &c).unwrap();
    let id = e.object_at(TextPos { p: a.p, i: 5 }).unwrap();
    e.set_frame_position(s, id, &FramePosition { h: (RelativeTo::Page, Place::Offset(72.)), v: (RelativeTo::Text, Place::Offset(10.)), side: WrapSide::Right, distance: [9., 18., 0., 27.] }).unwrap();
    let o = from_docx(&e.bytes().unwrap()).unwrap();
    well_formed(&o.bytes);
    let c = part(&o.bytes, "content.xml");
    assert!(c.contains("style:wrap=\"right\"") && c.contains("style:horizontal-rel=\"page\""), "{c}");
    let mut f = editor(&to_docx(&o.bytes).unwrap().bytes);
    let x = part(&f.bytes().unwrap(), "word/document.xml");
    assert!(x.contains("wrapText=\"right\""), "{x}");
    let id = f.object_at(TextPos { p: f.start().p, i: 5 }).or_else(|| f.object_at(TextPos { p: f.start().p, i: 0 })).unwrap();
    let p = f.frame_position(id).unwrap();
    assert_eq!((p.h.0, p.side), (RelativeTo::Page, WrapSide::Right));
    assert!(matches!(p.h.1, Place::Offset(v) if (v - 72.).abs() < 0.5), "{p:?}");
    assert!(p.distance.iter().zip([9., 18., 0., 27.]).all(|(a, b)| (a - b).abs() < 0.1), "{p:?}");
}

#[test]
fn links_of_pictures_and_shapes_both_ways() {
    use document::edit::{NewShape, ShapeKind};
    let mut e = Editor::blank();
    let a = e.start();
    e.write((a, a), "texto", &[]).unwrap();
    let s = (TextPos { i: 5, ..a }, TextPos { i: 5, ..a });
    let c = NewShape { kind: ShapeKind::Ellipse, fill: Some(0xFF0000), shape_outline: None, text: String::new(), width: 100., height: 50., x: Some(50.), y: 0. };
    let s = e.insert_shape(s, &c).unwrap();
    let at = (0..8).map(|i| TextPos { i, ..a }).find(|p| e.object_at(*p).is_some()).unwrap();
    let id = e.object_at(at).unwrap();
    // Inside the link of the text, which goes on around it.
    e.set_link((a, TextPos { i: 6, ..a }), "https://a.es", "").unwrap();
    e.set_object_link(s, id, Some("https://b.es/?x=1&y=2")).unwrap();
    let o = from_docx(&e.bytes().unwrap()).unwrap();
    well_formed(&o.bytes);
    let c = part(&o.bytes, "content.xml");
    assert!(c.contains("<draw:a xlink:type=\"simple\" xlink:href=\"https://b.es/?x=1&amp;y=2\"><draw:") && c.contains("xlink:href=\"https://a.es\""), "{c}");
    let f = editor(&to_docx(&o.bytes).unwrap().bytes);
    let id = (0..8).find_map(|i| f.object_at(TextPos { i, ..f.start() })).unwrap();
    assert_eq!(f.object_link(id).as_deref(), Some("https://b.es/?x=1&y=2"));
}

#[test]
fn labels_with_merge_fields_both_ways() {
    use document::mailings::{lines, Fill, LABELS};
    use document::merge::Origin;
    let sheet = LABELS[4]; // 2 x 7 with a gap
    let q = sheet.document(document::blank::template(), &lines("«Nombre»\n«Primer apellido»", 9.), Fill::Records, false).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let source = Origin { path: "/datos/mi gente.xlsx".into(), sheet: Some("Hoja1".into()) };
    e.set_merge_source(Some(&source)).unwrap();
    let docx = e.bytes().unwrap();
    let o = from_docx(&docx).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    well_formed(&o.bytes);
    let c = part(&o.bytes, "content.xml");
    assert_eq!(c.matches("<text:database-next ").count(), 13, "{c}");
    assert_eq!(c.matches("text:column-name=\"Primer apellido\"").count(), 14);
    assert!(c.contains("text:database-name=\"mi gente\" text:table-name=\"Hoja1\""), "{c}");
    let back = to_docx(&o.bytes).unwrap().bytes;
    let mut f = editor(&back);
    // Still a sheet of labels, with the same fields and data.
    assert_eq!(f.label_count(), Some(14));
    assert_eq!(f.merge_source(), Some(source));
    let names = |e: &Editor| e.merge_fields().into_iter().map(|c| (c.field.name, c.ahead)).collect::<Vec<_>>();
    assert_eq!(names(&f), names(&e));
    // And the same measures.
    let table = |e: &Editor| match &e.doc.sections[0].blocks[0] {
        document::Block::Table(t) => (t.grid.clone(), t.rows.iter().map(|r| (r.height, r.exact)).collect::<Vec<_>>()),
        _ => panic!(),
    };
    let (a, b) = (table(&e), table(&f));
    assert!(a.0.iter().zip(&b.0).all(|(x, y)| (x - y).abs() < 0.06) && a.0.len() == b.0.len(), "{a:?} {b:?}");
    assert!(a.1.iter().zip(&b.1).all(|(x, y)| (x.0 - y.0).abs() < 0.06 && x.1 && y.1) && a.1.len() == b.1.len(), "{a:?} {b:?}");
    let (s, z) = (&e.doc.sections[0], &f.doc.sections[0]);
    assert!(s.margin.iter().zip(&z.margin).all(|(x, y)| (x - y).abs() < 0.06), "{:?} {:?}", s.margin, z.margin);
    // A text file keeps no sheet.
    let csv = Origin { path: "/datos/gente.csv".into(), sheet: None };
    e.set_merge_source(Some(&csv)).unwrap();
    let b = to_docx(&from_docx(&e.bytes().unwrap()).unwrap().bytes).unwrap().bytes;
    assert_eq!(editor(&b).merge_source(), Some(csv));
}

#[test]
fn envelope_both_ways() {
    use document::mailings::Envelope;
    let (to_pos, from_pos) = Envelope::positions(229., 162.);
    let v = Envelope { width: 229., height: 162., to: "Ana\nVigo".into(), from: "Luis".into(), to_pos, from_pos };
    let mut e = Editor::blank();
    let s = e.write((e.start(), e.start()), "Querida Ana", &[]).unwrap();
    e.insert_envelope(s, &v).unwrap();
    let f = editor(&to_docx(&from_docx(&e.bytes().unwrap()).unwrap().bytes).unwrap().bytes);
    assert_eq!(f.doc.sections.len(), 2);
    let s = &f.doc.sections[0];
    assert!((s.width - 649.1).abs() < 0.1 && (s.height - 459.2).abs() < 0.1, "{} {}", s.width, s.height);
    assert_eq!(s.page_num_start, Some(0));
    assert_eq!(f.envelope(), Some(("Ana\nVigo".into(), "Luis".into())));
}

#[test]
fn merge_switches_are_kept() {
    let mut e = Editor::blank();
    e.insert_merge_field((e.start(), e.start()), "x").unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap().replace("MERGEFIELD x", "MERGEFIELD x \\* Upper");
    q.set("word/document.xml", x.into_bytes());
    let o = from_docx(&q.write().unwrap()).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    assert!(part(&o.bytes, "content.xml").contains("text:database-display") && part(&to_docx(&o.bytes).unwrap().bytes, "word/document.xml").contains("MERGEFIELD x \\* Upper"));
}

/// The style of our comments is not in every document, and LibreOffice needs small capitals alone.
#[test]
fn comments_and_small_capitals() {
    use document::edit::CharFormat;
    let mut e = Editor::blank();
    let s = e.write((e.start(), e.start()), "uno", &[]).unwrap();
    let all = (TextPos { p: s.1.p, i: 0 }, s.1);
    e.set_comment(all, "nota").unwrap();
    e.format_value(all, &[CharFormat::SmallCaps(true)]).unwrap();
    let o = from_docx(&e.bytes().unwrap()).unwrap().bytes;
    well_formed(&o);
    let c = part(&o, "content.xml");
    assert!(c.contains("fo:font-variant=\"small-caps\"") && !c.contains("fo:text-transform"), "{c}");
    let f = editor(&to_docx(&o).unwrap().bytes);
    let mut caps = vec![];
    document::paragraphs(&f.doc.sections[0].blocks, &mut |q| caps.extend(q.chunks.iter().map(|t| (t.prop.small_caps, t.prop.caps))));
    assert!(caps.contains(&(true, false)), "{caps:?}");
}

/// LibreOffice has notes in frames, and comments in headers: they stay there in an ODT, and a DOCX,
/// that is not opened with them, has them in the text.
#[test]
fn notes_and_comments_out_of_the_text() {
    let note = |t: &str| format!(r#"<text:note text:note-class="footnote"><text:note-citation>1</text:note-citation><text:note-body><text:p>{t}</text:p></text:note-body></text:note>"#);
    let comment = r#"<office:annotation><dc:creator>Ana</dc:creator><dc:date>2026-01-02T03:04:05</dc:date><text:p>arriba</text:p></office:annotation>"#;
    let frame = format!(r#"<draw:frame text:anchor-type="paragraph" svg:width="5cm" svg:height="2cm"><draw:text-box><text:p>Caja{}</text:p></draw:text-box></draw:frame>"#, note("de la &lt;caja&gt;"));
    let header = format!(r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p>Encabezado{comment}</text:p></style:header></style:master-page>"#);
    let plain = r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/>"#;
    let count = |b: &[u8], n: &str, t: &str| part(b, n).matches(t).count();
    // Each one alone, and saved as ODT without and with the editor.
    for (body, master, n, t) in [(format!("<text:p>Uno{frame}</text:p>"), plain, "content.xml", "<text:note "), ("<text:p>Uno</text:p>".into(), header.as_str(), "styles.xml", "<office:annotation ")] {
        let held = to_docx(&odt("", "", &body, master)).unwrap().bytes;
        assert_eq!(count(&from_docx(&held).unwrap().bytes, n, t), 1, "{t}");
        let mut e = editor(&held);
        assert!(!e.mend());
        let s = (e.start(), e.start());
        e.write(s, "Más ", &[]).unwrap();
        assert_eq!(count(&from_docx(&e.held_bytes().unwrap()).unwrap().bytes, n, t), 1, "{t}");
        let (b, moved) = document::edit::for_word(held).unwrap();
        assert!(moved);
        testdir::package::check("the DOCX", &b);
        assert!(!document::edit::for_word(b).unwrap().1);
    }
    // Both and one in the text, to a DOCX, that also is what the editor gives.
    let body = format!("<text:p>Uno{}{frame}</text:p><text:p>Fin</text:p>", note("del texto"));
    let held = to_docx(&odt("", "", &body, &header)).unwrap().bytes;
    for b in [document::edit::for_word(held.clone()).unwrap().0, editor(&held).bytes().unwrap()] {
        testdir::package::check("the DOCX", &b);
        let x = part(&b, "word/document.xml");
        assert_eq!((x.matches("<w:footnoteReference ").count(), x.matches("<w:commentReference ").count()), (1, 1), "{x}");
        assert!(x.contains(" (de la &lt;caja&gt;)"), "{x}");
        assert!(!part(&b, "word/settings.xml").contains(ooxml::NOTES_ANYWHERE));
        let q = ooxml::Package::from_bytes(b.clone()).unwrap();
        for n in q.names().filter(|n| n.starts_with("word/header")) {
            assert!(!part(&b, n).contains("comment"), "{n}");
        }
        assert_eq!(editor(&b).doc.comments[0].text, "arriba");
    }
}

/// Word bases the style of the title of an index on Heading 1, without its level: it is no
/// heading, and an update must not put it in the index.
#[test]
fn the_title_of_an_index_is_not_a_heading() {
    let mut q = document::blank::template();
    let styles = String::from_utf8(q.part("word/styles.xml").unwrap().to_vec()).unwrap();
    q.set("word/styles.xml", styles.replacen("</w:styles>", r#"<w:style w:type="paragraph" w:styleId="Tit"><w:name w:val="Big"/><w:pPr><w:outlineLvl w:val="0"/></w:pPr></w:style><w:style w:type="paragraph" w:styleId="TtuloTDC"><w:name w:val="TOC Heading"/><w:basedOn w:val="Tit"/><w:pPr><w:outlineLvl w:val="9"/></w:pPr></w:style></w:styles>"#, 1).into_bytes());
    q.set("word/document.xml", br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:pPr><w:pStyle w:val="TtuloTDC"/></w:pPr><w:r><w:t>Contenido</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val="Tit"/></w:pPr><w:r><w:t>Uno</w:t></w:r></w:p></w:body></w:document>"#.to_vec());
    let docx = q.write().unwrap();
    let levels = |b: &[u8]| {
        let mut v = vec![];
        document::paragraphs(&Editor::new(b.to_vec()).unwrap().doc.sections[0].blocks, &mut |p| v.push(p.prop.outline));
        v
    };
    assert_eq!(levels(&docx), [None, Some(0)]);
    let odt = from_docx(&docx).unwrap().bytes;
    let (c, s) = (part(&odt, "content.xml"), part(&odt, "styles.xml"));
    assert!(c.matches("<text:h").count() == 1 && s.contains("style:default-outline-level=\"\""), "{c}");
    let back = to_docx(&odt).unwrap().bytes;
    assert_eq!(levels(&back), [None, Some(0)]);
    assert!(part(&back, "word/styles.xml").contains("<w:outlineLvl w:val=\"9\"/>"));
}

/// Thousands of notes with their own mark in one run, and of tables inserted with their paragraphs.
#[test]
fn thousands_of_marked_notes_and_inserted_tables() {
    const N: usize = 20_000;
    let docx = to_docx(&odt("", "", "<text:p>a<text:note text:note-class=\"footnote\"><text:note-citation>1</text:note-citation><text:note-body><text:p>n</text:p></text:note-body></text:note></text:p>", r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/>"#)).unwrap().bytes;
    let x = part(&docx, "word/document.xml");
    let i = x.find("<w:p>").or_else(|| x.find("<w:p ")).unwrap();
    let with = |body: &str| {
        let mut q = ooxml::Package::from_bytes(docx.clone()).unwrap();
        q.set("word/document.xml", format!("{}{body}{}", &x[..i], &x[i..]).into_bytes());
        q.write().unwrap()
    };
    let t = testdir::CpuTimer::start();
    let references: String = (0..N).map(|k| format!("<w:footnoteReference w:customMarkFollows=\"1\" w:id=\"{}\"/><w:t>*</w:t>", k + 9)).collect();
    let all: String = (0..N).map(|k| format!("<w:footnote w:id=\"{}\"><w:p><w:r><w:t>* n</w:t></w:r></w:p></w:footnote>", k + 9)).collect();
    let mut q = ooxml::Package::from_bytes(with(&format!("<w:p><w:r>{references}</w:r></w:p>"))).unwrap();
    let n = part(&docx, "word/footnotes.xml").replace("</w:footnotes>", &(all + "</w:footnotes>"));
    q.set("word/footnotes.xml", n.into_bytes());
    let notes = q.write().unwrap();
    let r = String::from_utf8(to_rtf(&notes, &mut |_, _| None).unwrap().bytes).unwrap();
    assert!(r.matches("{\\footnote").count() > N);
    let who = "w:author=\"Ana\" w:date=\"2026-01-01T00:00:00Z\"";
    let row = format!("<w:tbl><w:tr><w:trPr><w:ins w:id=\"1\" {who}/></w:trPr><w:tc><w:p><w:ins w:id=\"4\" w:author=\"Luis\"><w:r><w:t>c</w:t></w:r></w:ins></w:p></w:tc></w:tr></w:tbl>");
    let one = format!("<w:p><w:pPr><w:rPr><w:ins w:id=\"2\" {who}/></w:rPr></w:pPr><w:ins w:id=\"3\" {who}><w:r><w:t>b</w:t></w:r></w:ins></w:p>");
    let tables = with(&(one + &row).repeat(N));
    assert!(to_rtf(&tables, &mut |_, _| None).is_ok());
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
}

/// In an ODT opened again, the text of a new note was larger than that of the others.
#[test]
fn a_new_note_is_like_the_others() {
    for final_ in [false, true] {
        let mut b = Editor::blank().bytes().unwrap();
        for text in ["uno", "dos"] {
            let mut e = Editor::new(b).unwrap();
            let at = e.start();
            let s = e.insert_note((at, at), final_).unwrap();
            e.write(s, text, &[]).unwrap();
            b = super::to_docx(&super::from_docx(&e.bytes().unwrap()).unwrap().bytes).unwrap().bytes;
        }
        let x = part(&b, if final_ { "word/endnotes.xml" } else { "word/footnotes.xml" });
        for text in ["uno", "dos"] {
            let r = &x[x[..x.find(text).unwrap()].rfind("<w:r>").unwrap()..x.find(text).unwrap()];
            assert!(r.contains("<w:sz w:val=\"20\"/>"), "{text}: {x}");
        }
    }
}
