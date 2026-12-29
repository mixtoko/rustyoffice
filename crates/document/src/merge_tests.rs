use super::*;
use crate::edit::{Editor, TextPos};

const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
fn docx(body: &str) -> Vec<u8> {
    let mut q = crate::blank::template();
    q.set("word/document.xml", format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document {NS}><w:body>{body}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:type w:val=\"continuous\"/></w:sectPr></w:body></w:document>").into_bytes());
    q.write().unwrap()
}
fn table(v: &[&[&str]]) -> Data {
    Data::new_ones(v.iter().map(|f| f.iter().map(|s| s.to_string()).collect()))
}
fn data() -> Data {
    table(&[&["Nombre", "Ciudad", "Dirección 2"], &["Ana", "Madrid", ""], &["", "", ""], &["Luis", "Vigo", "Piso 3"], &["Eva <&>", "Cádiz", ""]])
}
/// Texts of the paragraphs and number of sections.
fn read(b: Vec<u8>) -> (Vec<String>, usize) {
    let mut q = Package::from_bytes(b).unwrap();
    let part = q.primary().unwrap();
    let n = q.xml(&part).unwrap();
    let d = Document::read(&mut q, &part, &n, &mut Default::default()).unwrap();
    let mut v = vec![];
    for s in &d.sections {
        paragraphs(&s.blocks, &mut |p| v.push(p.text()));
    }
    assert!(d.sections.iter().skip(1).all(|s| s.start == Start::Page), "cada copia en su página");
    (v, d.sections.len())
}
fn continues(_: usize) -> bool {
    true
}

#[test]
fn reads_instructions() {
    let c = parse_field(" MERGEFIELD  Nombre \\* MERGEFORMAT ").unwrap();
    assert_eq!((c.name.as_str(), c.shift), ("Nombre", Case::Equals));
    let c = parse_field("mergefield \"Primer apellido\" \\b \"Sr. \" \\f \",\" \\* Upper").unwrap();
    assert_eq!((c.name.as_str(), c.before.as_str(), c.after.as_str(), c.shift), ("Primer apellido", "Sr. ", ",", Case::Upper));
    assert_eq!(c.value("pérez"), "Sr. PÉREZ,");
    assert_eq!(c.value(""), "");
    assert_eq!(parse_field(&instruction("Dice \"hola\"")).unwrap().name, "Dice \"hola\"");
    assert!(parse_field(" PAGE ").is_none() && parse_field(" MERGEFIELD ").is_none() && parse_field("").is_none());
    let c = parse_field("MERGEFIELD x \\* Caps").unwrap();
    assert_eq!(c.value("ana maría de la o"), "Ana María De La O");
}

#[test]
fn data_with_header() {
    let d = table(&[&["", "", ""], &["Nombre", "", "nombre", "  "], &["a", "b", "c", "d", "e"], &["x"]]);
    assert_eq!(d.fields, ["Nombre", "Campo2", "nombre 2"]);
    assert_eq!(d.rows(), 2);
    assert_eq!((d.cell(0, 2), d.cell(1, 0), d.cell(1, 1), d.cell(9, 9)), ("c", "x", "", ""));
    assert_eq!(data().column("dirección_2"), Some(2));
    assert_eq!(data().rows(), 3);
    assert_eq!(Data::new_ones(Vec::<Vec<String>>::new()).rows(), 0);
}

#[test]
fn inserts_and_generates_three() {
    let mut e = Editor::blank();
    let mut s = (e.start(), e.start());
    s = e.write(s, "Hola ", &[]).unwrap();
    s = e.insert_merge_field(s, "Nombre").unwrap();
    s = e.write(s, ", de ", &[]).unwrap();
    s = e.insert_merge_field(s, "Ciudad").unwrap();
    s = e.write(s, ".", &[]).unwrap();
    let p = e.paragraph(s.1.p).unwrap().logical();
    assert_eq!(p, "Hola «Nombre», de «Ciudad».");
    let v = e.merge_fields();
    assert_eq!(v.iter().map(|c| (c.a, c.b, c.field.name.as_str())).collect::<Vec<_>>(), [(5, 15, "Nombre"), (20, 30, "Ciudad")]);
    // Typing inside the paragraph of a field does not force reading everything.
    e.take_change();
    e.write((TextPos { i: 0, ..s.1 }, TextPos { i: 0, ..s.1 }), "¡", &[]).unwrap();
    assert_eq!(e.take_change(), crate::edit::Change::Paragraph(0, 0));
    let end = TextPos { i: e.len(s.1.p), ..s.1 };
    let s = e.split((end, end)).unwrap();
    e.write(s, "Adiós", &[]).unwrap();
    let b = e.bytes().unwrap();
    let x = String::from_utf8(Package::from_bytes(b.clone()).unwrap().part("word/document.xml").unwrap()).unwrap();
    assert!(x.contains("<w:fldSimple w:instr=\" MERGEFIELD Nombre \"><w:r><w:t>«Nombre»</w:t></w:r></w:fldSimple>"), "{x}");
    let p = e.merge_template().unwrap();
    assert_eq!(p.names(), ["Nombre", "Ciudad"]);
    let mut seen = vec![];
    let r = p.generate(&data(), &[0, 1, 2], &mut |n| {
        seen.push(n);
        true
    });
    let (t, n) = read(r.unwrap());
    assert_eq!(t, ["¡Hola Ana, de Madrid.", "Adiós", "¡Hola Luis, de Vigo.", "Adiós", "¡Hola Eva <&>, de Cádiz.", "Adiós"]);
    assert_eq!(n, 3);
    assert_eq!(seen, [0, 1, 2, 3]);
    // It is still the same document, and it can be opened and merged again.
    let p2 = Template::from_docx(b).unwrap();
    assert_eq!(read(p2.generate(&data(), &[2], &mut continues).unwrap()).0[0], "¡Hola Eva <&>, de Cádiz.");
    assert!(p.generate(&data(), &[], &mut continues).is_err());
    assert_eq!(p.generate(&data(), &[0, 1], &mut |n| n == 0).unwrap_err(), "cancelado");
}

#[test]
fn empty_complex_field_and_drawings() {
    let fc = |t: &str| format!("<w:r><w:fldChar w:fldCharType=\"{t}\"/></w:r>");
    let complex = format!(
        "{}<w:r><w:instrText xml:space=\"preserve\"> MERGEFIELD Nombre \\b \"Sra. \" \\* Upper </w:instrText></w:r>{}<w:r><w:rPr><w:b/></w:rPr><w:t>«Nombre»</w:t></w:r>{}",
        fc("begin"),
        fc("separate"),
        fc("end")
    );
    let body = format!(
        "<w:p w14:paraId=\"1A2B3C4D\" xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"><w:bookmarkStart w:id=\"0\" w:name=\"_GoBack\"/><w:r><w:t xml:space=\"preserve\">Para </w:t></w:r>{complex}<w:bookmarkEnd w:id=\"0\"/></w:p>\
         <w:p><w:fldSimple w:instr=\" MERGEFIELD Dirección_2 \"><w:r><w:t>«Dirección_2»</w:t></w:r></w:fldSimple></w:p>\
         <w:p><w:r><w:drawing><wp:inline xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\"><wp:extent cx=\"10\" cy=\"10\"/><wp:docPr id=\"7\" name=\"x\"/></wp:inline></w:drawing></w:r></w:p>\
         <w:tbl><w:tr><w:tc><w:p><w:r><w:t>fin</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"
    );
    let p = Template::from_docx(docx(&body)).unwrap();
    assert_eq!(p.names(), ["Nombre", "Dirección_2"]);
    let b = p.generate(&data(), &[0, 1], &mut continues).unwrap();
    let x = String::from_utf8(Package::from_bytes(b.clone()).unwrap().part("word/document.xml").unwrap()).unwrap();
    // No repeated bookmarks or identifiers, and with the format of the result.
    assert!(!x.contains("_GoBack") && !x.contains("paraId") && !x.contains("fldChar") && !x.contains("continuous"), "{x}");
    assert!(x.contains("<w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">Sra. ANA</w:t></w:r>"), "{x}");
    assert!(x.contains("docPr id=\"100000\"") && x.contains("docPr id=\"100001\"") && !x.contains("id=\"7\""));
    assert_eq!(x.matches("<w:sectPr>").count(), 2);
    let (t, n) = read(b);
    // The empty address does not leave a blank paragraph.
    assert_eq!(t, ["Para Sra. ANA", "", "fin", "", "Para Sra. LUIS", "Piso 3", "", "fin"]);
    assert_eq!(n, 2);
}

#[test]
fn replaces_for_preview() {
    let pr = Arc::new(PropC::default());
    let bold = Arc::new(PropC { bold: true, ..PropC::default() });
    let p = Paragraph {
        chunks: vec![
            Run { prop: pr.clone(), content: RunContent::Text("Hola «No".into()) },
            Run { prop: bold.clone(), content: RunContent::Text("mbre»".into()) },
            Run { prop: pr.clone(), content: RunContent::Tab },
            Run { prop: pr.clone(), content: RunContent::Text("«C»!".into()) },
        ],
        ..Default::default()
    };
    assert_eq!(p.logical(), "Hola «Nombre»\t«C»!");
    let n = substitute(&p, &[(5, 15, "Ana".into()), (16, 21, String::new())]);
    assert_eq!(n.logical(), "Hola Ana\t!");
    assert!(!n.chunks[1].prop.bold);
    let n = substitute(&p, &[(0, 23, "x".into())]);
    assert_eq!(n.logical(), "x");
    assert_eq!(substitute(&p, &[]).logical(), p.logical());
    let n = substitute(&p, &[(5, 15, "a\nb\tc".into())]);
    assert_eq!(n.logical(), "Hola a\nb\tc\t«C»!");
    // Inside a table, by paragraph id.
    let cell = Cell { columns: 1, union: UnionV::No, blocks: vec![Block::Paragraph(Paragraph { id: 7, ..p.clone() })], background: None, borders: [None; 4], margin: [0.; 4], vertical: Vertical::Top, width: None, turn: 0 };
    let mut b = vec![Block::Table(Table { grid: vec![], rows: vec![Row { cells: vec![cell], ..Default::default() }], align: Align::Left, indent: 0., width: TableWidth::Auto, fixed_layout: false, space: [0.; 2], float: None, web: None })];
    replace_blocks(&mut b, &[(7, vec![(5, 15, "Eva".to_string())])].into_iter().collect());
    let mut v = vec![];
    paragraphs(&b, &mut |p| v.push(p.logical()));
    assert_eq!(v, ["Hola Eva\t«C»!"]);
}

#[test]
fn source_in_settings() {
    let mut e = Editor::blank();
    assert_eq!(e.merge_source(), None);
    assert!(!e.is_modified());
    let o = Origin { path: "/tmp/datos de prueba/clientes ñ.xlsx".into(), sheet: Some("Hoja 1".into()) };
    e.set_merge_source(Some(&o)).unwrap();
    assert!(e.is_modified());
    assert_eq!(e.merge_source().as_ref(), Some(&o));
    let b = e.bytes().unwrap();
    let mut q = Package::from_bytes(b.clone()).unwrap();
    let x = String::from_utf8(q.part("word/settings.xml").unwrap()).unwrap();
    assert!(x.contains("<w:mailMerge><w:mainDocumentType w:val=\"formLetters\"/>") && x.contains("SELECT * FROM `Hoja 1$`"), "{x}");
    let r = String::from_utf8(q.part("word/_rels/settings.xml.rels").unwrap()).unwrap();
    assert!(r.contains("Target=\"file:///tmp/datos%20de%20prueba/clientes%20%C3%B1.xlsx\" TargetMode=\"External\""), "{r}");
    let mut e = Editor::new(b).unwrap();
    assert_eq!(e.merge_source().as_ref(), Some(&o));
    let csv = Origin { path: "/tmp/d.csv".into(), sheet: None };
    e.set_merge_source(Some(&csv)).unwrap();
    assert_eq!(e.merge_source().as_ref(), Some(&csv));
    // What was generated is no longer linked to the data.
    let p = e.merge_template().unwrap();
    let mut g = Package::from_bytes(p.generate(&data(), &[0], &mut continues).unwrap()).unwrap();
    assert!(!String::from_utf8(g.part("word/settings.xml").unwrap()).unwrap().contains("mailMerge"));
    assert_eq!(read_source(&mut g, "word/document.xml"), None);
    // As Word writes it, with Windows paths: it is read, even though it does not exist here.
    let mut q = Package::new(&[
        ("word/_rels/document.xml.rels", "<Relationships><Relationship Id=\"rId1\" Type=\"x/settings\" Target=\"settings.xml\"/></Relationships>"),
        ("word/settings.xml", "<w:settings xmlns:w=\"w\"><w:mailMerge><w:mainDocumentType w:val=\"formLetters\"/><w:connectString w:val=\"Provider=Microsoft.ACE.OLEDB.12.0;User ID=Admin;Data Source=C:\\datos.xlsx;Mode=Read\"/><w:query w:val=\"SELECT * FROM `Clientes$`\"/></w:mailMerge></w:settings>"),
    ]);
    assert_eq!(read_source(&mut q, "word/document.xml"), Some(Origin { path: "C:\\datos.xlsx".into(), sheet: Some("Clientes".into()) }));
}
/// What is checked before reading is what the document says, with its computer if it has one.
#[test]
fn the_target_as_it_is_written() {
    let of = |rel: &str, connection: &str| {
        let rels = format!("<Relationships><Relationship Id=\"rId1\" Type=\"x/mailMergeSource\" Target=\"{rel}\" TargetMode=\"External\"/></Relationships>");
        let settings = format!("<w:settings xmlns:w=\"w\" xmlns:r=\"{R}\"><w:mailMerge><w:connectString w:val=\"Data Source={connection};\"/><w:dataSource r:id=\"rId1\"/></w:mailMerge></w:settings>");
        let mut q = Package::new(&[
            ("word/_rels/document.xml.rels", "<Relationships><Relationship Id=\"rId1\" Type=\"x/settings\" Target=\"settings.xml\"/></Relationships>"),
            ("word/settings.xml", &settings),
            ("word/_rels/settings.xml.rels", &rels),
        ]);
        (read_target(&mut q, "word/document.xml").unwrap().0, read_source(&mut q, "word/document.xml").unwrap().path)
    };
    assert_eq!(of("file://server/x/a.csv", ""), ("file://server/x/a.csv".into(), "//server/x/a.csv".into()));
    assert_eq!(of("file:///C:\\x\\a.csv", ""), ("file:///C:\\x\\a.csv".into(), "C:\\x\\a.csv".into()));
    assert_eq!(of("file://C%3A%5Cx%5Ca.csv", ""), ("file:///C%3A%5Cx%5Ca.csv".into(), "C:\\x\\a.csv".into()));
    assert_eq!(of("", "\\\\server\\x\\a.csv").0, "\\\\server\\x\\a.csv");
    assert_eq!(of("", "/x/50% #1.csv"), ("/x/50%25 %231.csv".into(), "/x/50% #1.csv".into()));
    for (p, u) in [("/x/ñ 1.csv", "file:///x/%C3%B1%201.csv"), ("C:\\x\\a b.csv", "file:///C:/x/a%20b.csv"), ("\\\\server\\x\\a.csv", "file://server/x/a.csv")] {
        assert_eq!(to_url(Path::new(p)), u);
        assert_eq!(from_url(u).unwrap().to_string_lossy().replace('\\', "/"), p.replace('\\', "/"));
    }
}

#[test]
fn reserved_chars_and_garbage() {
    assert!(Template::from_docx(docx("<w:p><w:r><w:t>a\u{E000}0\u{E001}</w:t></w:r></w:p>")).is_err());
    assert!(Template::from_docx(b"no es un zip".to_vec()).is_err());
    // An unclosed field breaks nothing.
    let p = Template::from_docx(docx("<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText>MERGEFIELD x</w:instrText></w:r><w:r><w:t>y</w:t></w:r></w:p>")).unwrap();
    assert!(p.fields.is_empty());
    assert_eq!(read(p.generate(&data(), &[0], &mut continues).unwrap()).1, 1);
}

#[test]
fn number_and_date_pictures() {
    let v = |instr: &str, x: &str| parse_field(instr).unwrap().value(x);
    ooxml::regional::with_regional(ooxml::regional::Regional::EsEs, || {
        assert_eq!(v("MERGEFIELD Importe \\# \"#.##0,00 €\"", "1250,5"), "1.250,50 €");
        assert_eq!(v("MERGEFIELD Importe \\# #,##0.00 \\* MERGEFORMAT", "1.250"), "1.250,00");
        assert_eq!(v("MERGEFIELD Importe \\# 0,00 \\b \"son \"", "pendiente"), "son pendiente");
        assert_eq!(v("MERGEFIELD Vence \\@ \"d 'de' MMMM 'de' yyyy\"", "15/01/2027"), "15 de enero de 2027");
        assert_eq!(v("MERGEFIELD Vence \\@ \"dd/MM/yyyy\"", "2027-01-15"), "15/01/2027");
        for x in ["32/01/2027", "1/2/3/4", "99999999999999999999/1/2027", "mañana", ""] {
            assert_eq!(v("MERGEFIELD Vence \\@ \"d MMMM\"", x), x);
        }
    });
    ooxml::regional::with_regional(ooxml::regional::Regional::EnUs, || {
        assert_eq!(v("MERGEFIELD Due \\@ \"d MMMM yyyy\"", "1/15/2027"), "15 January 2027");
        assert_eq!(v("MERGEFIELD Total \\# \"$#,##0.00\"", "1,250"), "$1,250.00");
    });
}

/// A copy whose last line is a field without data is still a copy, on its own page.
#[test]
fn an_empty_field_at_the_end_keeps_the_copies_apart() {
    let f = |n: &str| format!("<w:p><w:fldSimple w:instr=\" MERGEFIELD {n} \"><w:r><w:t>x</w:t></w:r></w:fldSimple></w:p>");
    let t = Template::from_docx(docx(&(f("Nombre") + &f("&quot;Dirección 2&quot;")))).unwrap();
    let (v, n) = read(t.generate(&data(), &[0, 1, 2], &mut continues).unwrap());
    assert_eq!((v, n), (["Ana", "", "Luis", "Piso 3", "Eva <&>"].map(String::from).to_vec(), 3));
}

#[test]
fn a_line_with_only_empty_fields_goes_from_the_preview() {
    let line = |id, s: &str| Paragraph { id, chunks: vec![Run { prop: Default::default(), content: RunContent::Text(s.into()) }], ..Default::default() };
    let c: std::collections::HashMap<_, _> = [(7, vec![(0, 5, String::new()), (6, 11, String::new())])].into_iter().collect();
    assert!(comes_out_empty(&line(7, "«Aa» «Bb»"), &[(7, vec![(0, 6, String::new()), (7, 13, String::new())])].into_iter().collect()));
    assert!(!comes_out_empty(&line(7, "xxxxx,yyyyy"), &c) && !comes_out_empty(&line(8, "xxxxx yyyyy"), &c) && !comes_out_empty(&line(7, "xxxxx yyyyy\t"), &c));
    let cell = |v: Vec<Paragraph>| Cell { columns: 1, union: UnionV::No, blocks: v.into_iter().map(Block::Paragraph).collect(), background: None, borders: [None; 4], margin: [0.; 4], vertical: Vertical::Top, width: None, turn: 0 };
    let cells = vec![cell(vec![line(7, "xxxxx yyyyy"), line(8, "fin")]), cell(vec![line(8, "a"), line(7, "xxxxx yyyyy")])];
    let mut b = vec![Block::Table(Table { grid: vec![], rows: vec![Row { cells, ..Default::default() }], align: Align::Left, indent: 0., width: TableWidth::Auto, fixed_layout: false, space: [0.; 2], float: None, web: None })];
    replace_blocks(&mut b, &c);
    let mut v = vec![];
    paragraphs(&b, &mut |p| v.push(p.logical()));
    assert_eq!(v, ["fin", "a", " "]);
}

/// A letter with fields in its header, its footer and its notes, two lists (one of a style) and, with
/// `cover`, a first page without a header.
fn letter(cover: bool) -> Vec<u8> {
    let f = |n: &str| format!("<w:fldSimple w:instr=\" MERGEFIELD {n} \"><w:r><w:t>«{n}»</w:t></w:r></w:fldSimple>");
    let p = |x: &str, pr: &str| format!("<w:p><w:pPr>{pr}</w:pPr>{x}</w:p>");
    let t = |s: &str| format!("<w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r>");
    let num = "<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"41\"/></w:numPr>";
    let mut body = String::new();
    if cover {
        body += &(p(&t("Cover"), "") + &p("", "<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/></w:sectPr>"));
    }
    body += &(p(&(t("Dear ") + &f("Nombre") + "<w:r><w:footnoteReference w:id=\"2\"/></w:r>"), "") + &p(&t("one"), num) + &p(&t("two"), num) + &p(&t("head"), "<w:pStyle w:val=\"Clause\"/>") + &p(&(t("Bye") + "<w:r><w:endnoteReference w:id=\"2\"/></w:r>"), ""));
    let mut q = crate::blank::template();
    let main = "word/document.xml";
    let ty = |k: &str| format!("application/vnd.openxmlformats-officedocument.wordprocessingml.{k}+xml");
    let mut rel = |part: &str, x: String, kind: &str| {
        let b = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n{x}").into_bytes();
        if q.relationships(main).values().any(|r| r.target == part) {
            q.set(part, b);
            return String::new();
        }
        ooxml::parts::add_part(&mut q, main, part, b, kind, &ty(kind)).unwrap()
    };
    let h = rel("word/headerx.xml", format!("<w:hdr {NS}>{}</w:hdr>", p(&(t("Head ") + &f("Nombre")), "")), "header");
    let g = rel("word/footerx.xml", format!("<w:ftr {NS}>{}</w:ftr>", p(&(t("Foot ") + &f("Ciudad")), "")), "footer");
    for k in ["footnote", "endnote"] {
        let x = format!("<w:{k}s {NS}><w:{k} w:type=\"separator\" w:id=\"0\"><w:p><w:r><w:separator/></w:r></w:p></w:{k}><w:{k} w:id=\"2\">{}</w:{k}></w:{k}s>", p(&(t(&format!("{k} of ")) + &f("Nombre")), ""));
        rel(&format!("word/{k}s.xml"), x, &format!("{k}s"));
    }
    let level = |s: &str| format!("<w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/>{s}<w:lvlText w:val=\"%1.\"/></w:lvl>");
    let lists = format!("<w:numbering {NS}><w:abstractNum w:abstractNumId=\"0\">{}</w:abstractNum><w:abstractNum w:abstractNumId=\"1\">{}</w:abstractNum><w:num w:numId=\"41\"><w:abstractNumId w:val=\"0\"/></w:num><w:num w:numId=\"42\"><w:abstractNumId w:val=\"1\"/></w:num></w:numbering>", level(""), level("<w:pStyle w:val=\"Clause\"/>"));
    rel("word/numbering.xml", lists, "numbering");
    rel("word/styles.xml", format!("<w:styles {NS}><w:style w:type=\"paragraph\" w:styleId=\"Clause\"><w:name w:val=\"Clause\"/><w:pPr><w:numPr><w:numId w:val=\"42\"/></w:numPr><w:ind w:left=\"900\"/></w:pPr></w:style></w:styles>"), "styles");
    body += &format!("<w:sectPr><w:headerReference w:type=\"default\" r:id=\"{h}\"/><w:footerReference w:type=\"default\" r:id=\"{g}\"/><w:pgSz w:w=\"11906\" w:h=\"16838\"/></w:sectPr>");
    q.set(main, format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document {NS}><w:body>{body}</w:body></w:document>").into_bytes());
    q.write().unwrap()
}

/// What each copy says is of its own record, also in its header, its footer and its notes, and its
/// lists start again.
#[test]
fn each_copy_has_its_notes_headers_and_lists() {
    let story = |z: &Story| {
        let mut s = String::new();
        paragraphs(z.as_deref().map_or(&[], |b| b), &mut |p| s += &p.text());
        s
    };
    for cover in [false, true] {
        let t = Template::from_docx(letter(cover)).unwrap();
        assert_eq!(t.names(), ["Nombre", "Ciudad"]);
        for rows in [vec![0], vec![0, 1, 2]] {
            let b = t.generate(&data(), &rows, &mut continues).unwrap();
            let mut q = Package::from_bytes(b).unwrap();
            let part = q.primary().unwrap();
            let n = q.xml(&part).unwrap();
            let d = Document::read(&mut q, &part, &n, &mut Default::default()).unwrap();
            let who: Vec<(&str, &str)> = [("Ana", "Madrid"), ("Luis", "Vigo"), ("Eva <&>", "Cádiz")][..rows.len()].to_vec();
            let per = 1 + cover as usize;
            assert_eq!(d.sections.len(), rows.len() * per);
            assert_eq!(d.notes.len(), 2 * rows.len());
            for (i, (name, town)) in who.iter().enumerate() {
                if cover {
                    let c = &d.sections[i * per];
                    assert_eq!((story(&c.headers[0]).as_str(), story(&c.footers[0]).as_str()), ("", ""), "{i}");
                }
                let s = &d.sections[i * per + per - 1];
                assert_eq!((story(&s.headers[0]), story(&s.footers[0])), (format!("Head {name}"), format!("Foot {town}")));
                let mut marks = vec![];
                paragraphs(&s.blocks, &mut |p| marks.extend(p.mark.as_ref().map(|m| m.text.clone())));
                assert_eq!(marks, ["1.", "2.", "1."], "{cover} {i}");
                for k in ["footnote", "endnote"] {
                    let says = format!("{k} of {name}");
                    assert_eq!(d.notes.iter().filter(|n| { let mut t = String::new(); paragraphs(&n.blocks, &mut |p| t += &p.text()); t == says }).count(), 1, "{says}");
                }
            }
        }
    }
}
