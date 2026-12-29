use super::*;
use std::io::Read;

fn run(text: &str, f: impl FnOnce(&mut PropC)) -> Run {
    let mut p = PropC::default();
    f(&mut p);
    Run { prop: Arc::new(p), content: RunContent::Text(text.into()) }
}
fn para(style: &str, outline: Option<u8>, chunks: Vec<Run>) -> Block {
    let mut p = Paragraph { chunks, ..Default::default() };
    p.prop.style = style.into();
    p.prop.outline = outline;
    Block::Paragraph(p)
}
fn text(t: &str) -> Block {
    para("Normal", None, vec![run(t, |_| {})])
}
fn png() -> Arc<Vec<u8>> {
    Arc::new([&[0x89, b'P', b'N', b'G', 13, 10, 26, 10][..], &[0; 16]].concat())
}
fn image(alt: &str, data: Arc<Vec<u8>>) -> Run {
    let o = Object { around: [0.; 4], map: None, width: 100., height: 50., anchor: None, drawing: Drawing::Image { data, clip: [0.; 4], look: Default::default() }, alt: alt.into() };
    Run { prop: Arc::default(), content: RunContent::Object(Arc::new(o)) }
}
fn book(d: &Document, cover: bool) -> (Vec<String>, HashMap<String, String>, Vec<u8>) {
    book_with(d, cover, &mut |_, _, _| None)
}
fn book_with(d: &Document, cover: bool, font: &mut dyn FnMut(&str, bool, bool) -> Option<BookFont>) -> (Vec<String>, HashMap<String, String>, Vec<u8>) {
    let b = write_with(d, &EpubOptions { title: "Libro <1>".into(), author: "Ana".into(), nobody: false, lang: "es-ES".into(), cover, modified: 1_766_361_600 }, font).unwrap();
    testdir::package::check("the book", &b);
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(b.clone())).unwrap();
    let mut names = vec![];
    let mut files = HashMap::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let name = f.name().unwrap().to_string();
        names.push(name.clone());
        let mut s = vec![];
        f.read_to_end(&mut s).unwrap();
        if !name.starts_with("EPUB/images/") && !name.starts_with("EPUB/fonts/") {
            files.insert(name, String::from_utf8(s).unwrap());
        }
    }
    (names, files, b)
}
/// Well-formed XML: every element closed in order, every attribute quoted.
fn well_formed(s: &str) {
    let mut stack: Vec<String> = vec![];
    let mut r = s;
    while let Some(i) = r.find('<') {
        r = &r[i + 1..];
        let end = r.find('>').expect("tag sin cerrar");
        let tag = &r[..end];
        r = &r[end + 1..];
        if tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        if let Some(n) = tag.strip_prefix('/') {
            assert_eq!(stack.pop().as_deref(), Some(n.trim()), "cierre fuera de orden en {s}");
            continue;
        }
        let name = tag.split([' ', '/']).next().unwrap().to_string();
        assert_eq!(tag.matches('"').count() % 2, 0, "{tag}");
        let attrs: Vec<&str> = tag.split('"').step_by(2).map(|a| a.trim()).filter(|a| a.ends_with('=')).collect();
        let mut seen = std::collections::HashSet::new();
        assert!(attrs.iter().all(|a| seen.insert(*a)), "atributo repetido en {tag}");
        if !tag.ends_with('/') {
            stack.push(name);
        }
    }
    assert!(stack.is_empty(), "{stack:?}");
}

fn sample() -> Document {
    let mut d = Document::default();
    let mut s = Section::default();
    let mut bullet = Paragraph { chunks: vec![run("uno", |_| {})], ..Default::default() };
    bullet.prop.num = Some((1, 0));
    bullet.mark = Some(Mark { picture: None, text: "•".into(), number: (0, 0), prop: Arc::default(), align: Align::Left, tab: true, space: false });
    let mut nested = bullet.clone();
    nested.prop.num = Some((1, 1));
    nested.chunks = vec![run("dos", |_| {})];
    let cell = |t: &str| Cell { columns: 1, union: UnionV::No, blocks: vec![text(t)], background: None, borders: [None; 4], margin: [0.; 4], vertical: Vertical::Top, width: None, turn: 0 };
    let table = Table { grid: vec![100., 100.], rows: vec![Row { cells: vec![cell("A"), cell("B")], header: true, ..Default::default() }, Row { cells: vec![cell("1"), cell("2 & 3")], ..Default::default() }], align: Align::Left, indent: 0., width: TableWidth::Auto, fixed_layout: false, space: [0.; 2], float: None, web: None };
    let mut centred = Paragraph { chunks: vec![run("Normal ", |_| {}), run("negrita", |c| c.bold = true), run(" roja", |c| c.color = Some(0xFF0000)), Run { prop: Arc::default(), content: RunContent::Note(0) }], ..Default::default() };
    centred.prop.align = Align::Center;
    centred.prop.style = "Cita".into();
    s.blocks = vec![
        para("Heading1", Some(0), vec![run("Primero", |c| c.bold = true)]),
        Block::Paragraph(centred),
        Block::Paragraph(bullet),
        Block::Paragraph(nested),
        Block::Table(table),
        para("Heading2", Some(1), vec![run("Sub", |_| {})]),
        para("Normal", None, vec![image("Un gato", png()), Run { prop: Arc::default(), content: RunContent::PageBreak }]),
        text("Tras el salto"),
        para("Heading1", Some(0), vec![run("Segundo", |_| {})]),
        text("Fin"),
    ];
    d.sections.push(s);
    d.notes.push(Note { mark: "1".into(), blocks: vec![text("Una nota")], final_: false, id: "1".into() });
    d
}

#[test]
fn structure_of_the_package() {
    let (names, f, b) = book(&sample(), false);
    // The type goes first and as it is, with its text right at byte 38.
    assert_eq!(&b[30..38], b"mimetype");
    assert_eq!(&b[38..58], b"application/epub+zip");
    assert_eq!(names[0], "mimetype");
    assert_eq!(names[1], "META-INF/container.xml");
    for k in ["EPUB/package.opf", "EPUB/nav.xhtml", "EPUB/style.css", "EPUB/chapter0001.xhtml"] {
        assert!(f.contains_key(k), "{k}: {names:?}");
    }
    for (k, v) in f.iter().filter(|(k, _)| k.ends_with(".xhtml") || k.ends_with(".opf") || k.ends_with(".xml")) {
        let _ = k;
        well_formed(v);
    }
    let opf = &f["EPUB/package.opf"];
    assert!(opf.contains("<dc:title>Libro &lt;1&gt;</dc:title>") && opf.contains("<dc:creator>Ana</dc:creator>") && opf.contains("<dc:language>es-ES</dc:language>"), "{opf}");
    assert!(opf.contains("urn:uuid:") && opf.contains("dcterms:modified\">2025-12-22T00:00:00Z") && opf.contains("properties=\"nav\""), "{opf}");
    assert!(opf.contains("image/png"), "{opf}");
    // Every file in the manifest is in the package.
    for h in opf.split("href=\"").skip(1).map(|x| x.split('"').next().unwrap()) {
        assert!(names.contains(&format!("EPUB/{h}")), "{h}");
    }
}

#[test]
fn chapters_navigation_and_notes() {
    let (names, f, _) = book(&sample(), false);
    // Split at each main heading and at the page break.
    let chapters: Vec<&String> = names.iter().filter(|n| n.contains("chapter")).collect();
    assert_eq!(chapters.len(), 3, "{names:?}");
    let c1 = &f["EPUB/chapter0001.xhtml"];
    assert!(c1.contains("<h1 id=\"h0\" class=\"Heading1\">Primero</h1>"), "{c1}");
    assert!(c1.contains("<h2 id=\"h1\""), "{c1}");
    assert!(c1.contains("<ul>\n<li><span class=\"Normal\">uno</span><ul>\n<li><span class=\"Normal\">dos</span></li></ul>\n</li></ul>"), "{c1}");
    assert!(c1.contains("<thead>\n<tr><th><p class=\"Normal\">A</p></th>") && c1.contains("2 &amp; 3"), "{c1}");
    assert!(c1.contains("<b>negrita</b>") && c1.contains("color: #ff0000"), "{c1}");
    assert!(c1.contains("<img src=\"images/image1.png\" alt=\"Un gato\""), "{c1}");
    // The note at the end of its chapter, with links both ways.
    assert!(c1.contains("href=\"#note-0\" id=\"ref-0\"") && c1.contains("<aside epub:type=\"endnote\" role=\"doc-endnote\" id=\"note-0\">") && c1.contains("href=\"#ref-0\" role=\"doc-backlink\""), "{c1}");
    assert!(f["EPUB/chapter0002.xhtml"].contains("Tras el salto"));
    assert!(f["EPUB/chapter0003.xhtml"].contains("Segundo"));
    let nav = &f["EPUB/nav.xhtml"];
    assert!(nav.contains("<li><a href=\"chapter0001.xhtml#h0\">Primero</a>\n<ol>\n<li><a href=\"chapter0001.xhtml#h1\">Sub</a>"), "{nav}");
    assert!(nav.contains("chapter0003.xhtml#h2\">Segundo"), "{nav}");
    let css = &f["EPUB/style.css"];
    assert!(css.contains(".Cita {") && css.contains("text-align: center") && css.contains(".Heading1 {") && css.contains("font-weight: bold"), "{css}");
}

#[test]
fn cover_and_empty_documents() {
    let mut d = Document::default();
    let mut s = Section::default();
    s.blocks = vec![para("Normal", None, vec![image("", png())]), text("Hola")];
    d.sections.push(s);
    let (names, f, _) = book(&d, true);
    assert!(names.contains(&"EPUB/cover.xhtml".to_string()));
    assert!(f["EPUB/package.opf"].contains("properties=\"cover-image\"") && f["EPUB/package.opf"].contains("<itemref idref=\"cover\""));
    well_formed(&f["EPUB/cover.xhtml"]);
    let (names, _, _) = book(&d, false);
    assert!(!names.contains(&"EPUB/cover.xhtml".to_string()));
    // Nothing at all still makes a valid book with one chapter in its navigation.
    let (names, f, _) = book(&Document::default(), true);
    assert!(names.contains(&"EPUB/chapter0001.xhtml".to_string()));
    assert!(f["EPUB/nav.xhtml"].contains("<li><a href=\"chapter0001.xhtml\">Libro &lt;1&gt;</a>"));
}

#[test]
fn many_page_breaks_are_limited() {
    let mut d = Document::default();
    let mut s = Section::default();
    for i in 0..(MAX_CHAPTERS + 50) {
        let mut p = Paragraph { chunks: vec![run(&format!("p{i}"), |_| {})], ..Default::default() };
        p.prop.page_break_before = true;
        s.blocks.push(Block::Paragraph(p));
    }
    d.sections.push(s);
    let (names, f, _) = book(&d, false);
    assert_eq!(names.iter().filter(|n| n.contains("chapter")).count(), MAX_CHAPTERS);
    assert!(f[&format!("EPUB/chapter{MAX_CHAPTERS:04}.xhtml")].contains(&format!("p{}", MAX_CHAPTERS + 49)));
}

#[test]
fn alternative_text_is_read_from_word() {
    let mut q = crate::blank::template();
    let body = "<w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"914400\" cy=\"914400\"/><wp:docPr id=\"1\" name=\"Imagen 1\" descr=\"Un  perro\n en la playa\"/><a:graphic><a:graphicData><pic:pic><pic:blipFill><a:blip r:embed=\"rIdX\"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>";
    let ns = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"";
    q.set("word/document.xml", format!("<?xml version=\"1.0\"?><w:document {ns}><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    let mut q = ooxml::Package::from_bytes(q.write().unwrap()).unwrap();
    let part = q.primary().unwrap();
    let n = q.xml(&part).unwrap();
    let d = Document::read(&mut q, &part, &n, &mut Default::default()).unwrap();
    let mut alt = vec![];
    paragraphs(&d.sections[0].blocks, &mut |p| {
        for t in &p.chunks {
            if let RunContent::Object(o) = &t.content {
                alt.push(o.alt.clone());
            }
        }
    });
    assert_eq!(alt, ["Un perro en la playa"]);
}

/// The quotes of the font closed the `style` attribute.
#[test]
fn text_with_a_font_of_its_own() {
    let mut d = Document::default();
    d.sections.push(Section { blocks: vec![para("Normal", None, vec![run("a", |_| {}), run("b", |c| c.font = "O'Neil & \"Hijos\"".into())])], ..Default::default() });
    let (_, files, _) = book(&d, false);
    assert!(files.values().any(|x| x.contains("<span style=\"font-family: 'ONeil  Hijos', sans-serif;\">b</span>")), "{files:?}");
}

#[test]
fn numbered_headings_keep_their_number() {
    let mut d = Document::default();
    let heading = |t: &str, mark: &str| {
        let Block::Paragraph(mut p) = para("Heading1", Some(0), vec![run(t, |_| {})]) else { unreachable!() };
        p.prop.num = Some((1, 0));
        p.mark = Some(Mark { picture: None, text: mark.into(), number: (0, 0), prop: Arc::default(), align: Align::Left, tab: true, space: false });
        Block::Paragraph(p)
    };
    d.sections.push(Section { blocks: vec![heading("One", "1."), heading("Two", "2."), heading("Three", " ")], ..Default::default() });
    let (_, f, _) = book(&d, false);
    assert!(f["EPUB/chapter0002.xhtml"].contains(">2. Two</h1>") && !f["EPUB/chapter0002.xhtml"].contains("<ol>"), "{}", f["EPUB/chapter0002.xhtml"]);
    assert!(f["EPUB/chapter0003.xhtml"].contains(">Three</h1>") && f["EPUB/nav.xhtml"].contains(">2. Two</a>"));
}

#[test]
fn fonts_go_once_and_by_their_name() {
    let mut d = Document::default();
    let f = |t: &str, font: &str, bold: bool| run(t, |c| (c.font, c.bold) = (font.into(), bold));
    let chunks = vec![f("a", "Uno", false), f("b", "Uno", true), f("c", "O'tra", false), f("d", "Dos", false), f(" ", "Blanca", false), f("e", "No está", false), f("g", "<\u{1}>", false)];
    d.sections.push(Section { blocks: vec![para("Normal", None, chunks)], ..Default::default() });
    let mut asked = vec![];
    let (names, files, _) = book_with(&d, false, &mut |n, bold, italic| {
        asked.push((n.to_string(), bold));
        let font = |data: &[u8]| Some(BookFont { data: data.to_vec(), bold: false, italic, weights: n == "Dos" });
        match n {
            "Uno" | "O'tra" | "<\u{1}>" => font(b"\0\x01\0\0uno"),
            "Dos" => font(b"OTTOdos"),
            _ => None,
        }
    });
    // Only of what is written, and a font with no bold is told once, as it is.
    assert!(asked.contains(&("Uno".into(), true)) && !asked.iter().any(|a| a.0 == "Blanca"), "{asked:?}");
    let css = &files["EPUB/style.css"];
    assert_eq!(css.matches("@font-face").count(), 3, "{css}");
    assert!(css.contains("'Uno'; font-weight: normal; font-style: normal; src: url(fonts/font2.ttf)") || css.contains("'Uno'; font-weight: normal; font-style: normal; src: url(fonts/font1.ttf)"), "{css}");
    assert!(css.contains("'Dos'; font-weight: 100 900") && css.contains("'Otra'"), "{css}");
    assert_eq!(names.iter().filter(|n| n.starts_with("EPUB/fonts/")).count(), 2, "{names:?}");
    let opf = &files["EPUB/package.opf"];
    assert!(opf.contains("media-type=\"font/otf\"") && opf.contains("media-type=\"font/ttf\""), "{opf}");
}

#[test]
fn equations_are_mathematics() {
    let mut d = Document::default();
    let e = equations::syntax::read("a over b < c");
    let math = Run { prop: Arc::default(), content: RunContent::Equation(Arc::new(equations::Equation::fresh(e, true))) };
    d.sections.push(Section { blocks: vec![para("Heading1", Some(0), vec![run("Uno <math ", |_| {})]), para("Heading1", Some(0), vec![run("Dos", |_| {}), math])], ..Default::default() });
    let (_, f, _) = book(&d, false);
    let c = &f["EPUB/chapter0002.xhtml"];
    well_formed(c);
    assert!(c.contains("<math xmlns=\"http://www.w3.org/1998/Math/MathML\" display=\"block\" alttext=\"") && c.contains("<mfrac>") && !c.contains("StarMath"), "{c}");
    // The reader is told which chapters have them.
    let opf = &f["EPUB/package.opf"];
    assert!(opf.contains("chapter0001.xhtml\" media-type=\"application/xhtml+xml\"/>") && opf.contains("chapter0002.xhtml\" media-type=\"application/xhtml+xml\" properties=\"mathml\"/>"), "{opf}");
}

/// What a book has no place for was left out with nothing said.
#[test]
fn what_does_not_go_in_a_book_is_said() {
    let doc = |head: &str| {
        let mut q = crate::blank::template();
        let x = String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap();
        let ns = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
        q.set("word/header9.xml", format!("<w:hdr {ns}><w:p><w:r><w:t>{head}</w:t></w:r></w:p></w:hdr>").into_bytes());
        let rels = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap().to_vec()).unwrap();
        q.set("word/_rels/document.xml.rels", rels.replace("</Relationships>", "<Relationship Id=\"rIdH9\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/header\" Target=\"header9.xml\"/></Relationships>").into_bytes());
        let at = x.find("<w:sectPr").and_then(|i| Some(i + x[i..].find('>')? + 1)).unwrap();
        q.set("word/document.xml", format!("{}<w:headerReference xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" w:type=\"default\" r:id=\"rIdH9\"/>{}", &x[..at], &x[at..]).into_bytes());
        Document::from_package(&mut q).unwrap()
    };
    assert!(losses(&doc("")).is_empty());
    assert_eq!(losses(&doc("Cabecera")), ["los encabezados y los pies de página no van en un libro electrónico"]);
}

/// In a paragraph that goes from right to left, its margins and its side are those where it begins and ends.
#[test]
fn text_from_right_to_left_keeps_its_side() {
    let one = |align: Align| {
        let mut b = para("Normal", None, vec![run("a", |_| {})]);
        if let Block::Paragraph(p) = &mut b {
            (p.prop.rtl, p.prop.align, p.prop.left) = (true, align, 36.);
        }
        let mut d = Document::default();
        d.sections.push(Section { blocks: vec![b], ..Default::default() });
        book(&d, false).1["EPUB/style.css"].clone() + &book(&d, false).1["EPUB/chapter0001.xhtml"]
    };
    let x = one(Align::Left);
    assert!(x.contains("direction: rtl; text-align: right; margin: 0 36pt 0 0"), "{x}");
    assert!(one(Align::Right).contains("direction: rtl; text-align: left;"));
}
