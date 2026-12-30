//! Tagged PDF and forms, checked by reading the file back.
use super::*;
use document::*;
use std::io::Read;

fn run(t: &str, f: impl FnOnce(&mut PropC)) -> Run {
    let mut p = PropC { font: "Carlito".into(), size: 11., ..Default::default() };
    f(&mut p);
    Run { prop: Arc::new(p), content: RunContent::Text(t.into()) }
}
fn para(id: u32, outline: Option<u8>, chunks: Vec<Run>) -> Block {
    let mut p = Paragraph { chunks, id, ..Default::default() };
    p.prop.outline = outline;
    Block::Paragraph(p)
}
fn png() -> Arc<Vec<u8>> {
    let mut b = vec![];
    image::RgbaImage::from_pixel(4, 4, image::Rgba([200, 10, 10, 255])).write_to(&mut Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
    Arc::new(b)
}
fn object(alt: &str) -> Run {
    let o = Object { around: [0.; 4], map: None, width: 40., height: 30., anchor: None, drawing: Drawing::Image { data: png(), clip: [0.; 4], look: Default::default() }, alt: alt.into() };
    Run { prop: Arc::new(PropC::default()), content: RunContent::Object(Arc::new(o)) }
}
/// A heading, a paragraph with a link and a note, a list, a table, a figure and a header.
pub fn sample(alt: &str) -> Document {
    let mut d = Document::default();
    let mut s = Section::default();
    let mut item = Paragraph { chunks: vec![run("elemento", |_| {})], id: 4, ..Default::default() };
    item.prop.num = Some((1, 0));
    item.mark = Some(Mark { text: "•".into(), picture: None, number: (0, 0), prop: Arc::new(PropC { font: "Carlito".into(), size: 11., ..Default::default() }), align: Align::Left, tab: true, space: false });
    let cell = |id: u32, t: &str| Cell { columns: 1, union: UnionV::No, blocks: vec![para(id, None, vec![run(t, |_| {})])], background: None, borders: [None; 4], margin: [0.; 4], vertical: Vertical::Top, width: None, turn: 0 };
    let table = Table { grid: vec![100., 100.], rows: vec![Row { cells: vec![cell(10, "Cabecera"), cell(11, "Otra")], header: true, ..Default::default() }, Row { cells: vec![cell(12, "uno"), cell(13, "dos")], ..Default::default() }], align: Align::Left, indent: 0., width: TableWidth::Auto, fixed_layout: false, space: [0.; 2], float: None, web: None };
    s.blocks = vec![
        para(1, Some(0), vec![run("Título", |c| c.bold = true)]),
        para(2, None, vec![run("Texto con ", |_| {}), run("enlace", |c| c.link = Some("https://example.org".into())), run(" y nota", |_| {}), Run { prop: Arc::new(PropC::default()), content: RunContent::Note(0) }]),
        Block::Paragraph(item),
        Block::Table(table),
        para(5, None, vec![object(alt)]),
    ];
    s.headers[0] = Some(Arc::new(vec![para(20, None, vec![run("Cabecera de página", |_| {})])]));
    d.sections.push(s);
    d.notes.push(document::Note { mark: "1".into(), blocks: vec![para(30, None, vec![run("La nota", |_| {})])], final_: false, id: "1".into() });
    d
}
pub fn laid_out(d: &Document) -> Vec<Page> {
    layout::layout(d, &mut render::Fonts::default())
}
/// The objects and the inflated streams.
pub fn read(b: &[u8]) -> (String, Vec<String>) {
    let find = |from: usize, w: &[u8]| b[from..].windows(w.len()).position(|x| x == w).map(|i| i + from);
    let mut streams = vec![];
    let mut at = 0;
    while let Some(i) = find(at, b"stream\n") {
        let start = i + 7;
        if i >= 3 && &b[i - 3..i] == b"end" {
            at = start;
            continue;
        }
        let head = &b[at..i];
        let k = head.windows(8).rposition(|x| x == b"/Length ").unwrap() + 8;
        let len: usize = head[k..].iter().take_while(|c| c.is_ascii_digit()).map(|c| (c - b'0') as usize).fold(0, |a, d| a * 10 + d);
        let raw = &b[start..start + len];
        let mut s = vec![];
        if flate2::read::ZlibDecoder::new(raw).read_to_end(&mut s).is_ok() {
            streams.push(String::from_utf8_lossy(&s).into_owned());
        }
        at = start + len;
    }
    (String::from_utf8_lossy(b).into_owned(), streams)
}

fn tagged(d: &Document, op: Options) -> (String, Vec<String>) {
    let p = laid_out(d);
    let op = Options { tags: Some(Arc::new(tags::from_document(d, "es-ES"))), ..op };
    read(&create_with(&p, &op, &AtomicBool::new(false)).unwrap())
}

#[test]
fn structure_tree_of_a_document() {
    let (t, streams) = tagged(&sample("Un cuadrado rojo"), Options::default());
    assert!(t.contains("/StructTreeRoot ") && t.contains("/MarkInfo<</Marked true>>") && t.contains("/Lang(es-ES)") && t.contains("/DisplayDocTitle true"), "{t}");
    for s in ["/S/Document", "/S/H1", "/S/P", "/S/L", "/S/LI", "/S/LBody", "/S/Table", "/S/TR", "/S/TH", "/S/TD", "/S/Figure", "/S/Link", "/S/Note"] {
        assert!(t.contains(s), "falta {s}");
    }
    assert!(t.contains("/Alt <FEFF"), "texto alternativo");
    assert!(t.contains("/Type/OBJR") && t.contains("/StructParent ") && t.contains("/StructParents 0/Tabs/S"));
    assert!(t.contains("<pdfuaid:part>1</pdfuaid:part>") && !t.contains("pdfaid:part"), "PDF/UA solo");
    // The page: balanced marks, the header as an artifact, and one MCID per element of the tree.
    let page = streams.iter().find(|s| s.contains("BDC")).unwrap();
    assert_eq!(page.matches("BDC").count() + page.matches("BMC").count(), page.matches("EMC").count());
    assert!(page.contains("/Artifact BMC") && page.contains("/H1 <</MCID 0>> BDC"), "{page}");
    let mcids = page.matches("<</MCID").count();
    let nums = t.split("/Nums[0 [").nth(1).unwrap().split(']').next().unwrap();
    assert_eq!(nums.matches(" R").count(), mcids, "ParentTree");
    // Marks never cross a q/Q.
    let mut depth = 0i32;
    let mut open: Option<i32> = None;
    for w in page.split_whitespace() {
        match w {
            "q" => depth += 1,
            "Q" => {
                assert!(open.is_none_or(|o| o < depth), "EMC fuera de su q");
                depth -= 1;
            }
            "BDC" | "BMC" => open = Some(depth),
            "EMC" => {
                assert_eq!(open, Some(depth));
                open = None;
            }
            _ => {}
        }
    }
}

#[test]
fn figures_without_text_do_not_claim_ua() {
    let (t, _) = tagged(&sample(""), Options::default());
    assert!(t.contains("/S/Figure") && !t.contains("<pdfuaid:part>") && t.contains("/Metadata "));
}

#[test]
fn tagged_with_archive_and_with_password() {
    let (t, _) = tagged(&sample("x"), Options { archive: true, ..Default::default() });
    assert!(t.contains("<pdfaid:part>2") && t.contains("<pdfuaid:part>1") && t.contains("pdfaExtension:schemas") && t.contains("/OutputIntents"));
    let keys = Arc::new(lock::Keys::new(Some(&encryption::Password::take(&mut "a".to_string())), None, lock::Permissions::ALL).unwrap());
    let (t, _) = tagged(&sample("x"), Options { lock: Some(keys), ..Default::default() });
    // The alternative text is encrypted like every string.
    assert!(t.contains("/Encrypt ") && t.contains("/S/Figure") && !t.contains("/Alt <FEFF"));
}

#[test]
fn without_tags_nothing_changes() {
    let d = sample("x");
    let p = laid_out(&d);
    let (t, streams) = read(&create_with(&p, &Options::default(), &AtomicBool::new(false)).unwrap());
    assert!(!t.contains("StructTreeRoot") && !t.contains("/StructParent") && !t.contains("/Metadata") && t.contains("/Lang(es-ES)"));
    assert!(streams.iter().all(|s| !s.contains("BDC") && !s.contains("BMC")));
}

#[test]
fn slides_are_grouped_by_paragraph() {
    let mut f = render::Fonts::default();
    let c = f.find("Carlito", false, false);
    let mut p = Page { width: 300., height: 200., ..Default::default() };
    for (i, w) in ["Uno", "dos", "Tres"].iter().enumerate() {
        let shape = f.shape_text(&c, w);
        p.commands.push(Command::Text { x: 10. + 40. * i as f32, y: 30., size: 12., color: 0, shape: shape.clone(), rotation: 0. });
        let following = if i == 1 { layout::After::Paragraph } else { layout::After::Nothing };
        p.texts.push(layout::PageText { x: 10. + 40. * i as f32, y: 20., w: 30., h: 14., size: 12., shape, following, source: Default::default(), turn: 0, angle: layout::Angle::NONE });
    }
    p.commands.push(Command::Rect { x: 0., y: 0., w: 5., h: 5., color: 1 });
    let op = Options { tags: Some(Arc::new(Structure::plain("en-GB"))), ..Default::default() };
    let (t, streams) = read(&create_with(&[p], &op, &AtomicBool::new(false)).unwrap());
    assert_eq!(t.matches("/S/P/").count(), 2, "dos párrafos");
    assert!(t.contains("/Lang(en-GB)"));
    let page = streams.iter().find(|s| s.contains("BDC")).unwrap();
    assert!(page.contains("/P <</MCID 0>> BDC") && page.contains("/P <</MCID 1>> BDC") && page.contains("/Artifact BMC"), "{page}");
}

#[test]
#[ignore]
fn write_sample() {
    let d = sample("Un cuadrado rojo");
    let p = laid_out(&d);
    let op = Options { tags: Some(Arc::new(tags::from_document(&d, "es-ES"))), title: "Prueba".into(), ..Default::default() };
    std::fs::write(std::env::var("SAMPLE_PDF").unwrap(), create_with(&p, &op, &AtomicBool::new(false)).unwrap()).unwrap();
}

fn form_document() -> document::edit::Editor {
    let ns = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"";
    let sdt = |pr: &str, t: &str| format!("<w:sdt><w:sdtPr>{pr}</w:sdtPr><w:sdtContent><w:r><w:t>{t}</w:t></w:r></w:sdtContent></w:sdt>");
    let body = format!(
        "<w:p><w:r><w:t>Nombre: </w:t></w:r>{}</w:p><w:p><w:r><w:t>Acepto </w:t></w:r>{}</w:p><w:p>{}</w:p><w:p>{}{}</w:p>",
        sdt("<w:alias w:val=\"nombre\"/><w:text/>", "Ana"),
        sdt("<w14:checkbox><w14:checked w14:val=\"1\"/></w14:checkbox>", "☒"),
        sdt("<w:alias w:val=\"color\"/><w:dropDownList><w:listItem w:displayText=\"Rojo\" w:value=\"1\"/><w:listItem w:displayText=\"Azul\" w:value=\"2\"/></w:dropDownList>", "Azul"),
        sdt("<w:alias w:val=\"nombre\"/><w:lock w:val=\"contentLocked\"/><w:text/>", "fijo"),
        sdt("<w:alias w:val=\"nombre_2\"/><w:text/>", "otro"),
    );
    let mut q = document::blank::template();
    q.set("word/document.xml", format!("<w:document {ns}><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    document::edit::Editor::from_package(q).unwrap()
}

#[test]
fn fillable_form_fields() {
    let e = form_document();
    let p = laid_out(&e.doc);
    let f = forms::from_fields(&e.all_forms(), &p);
    let names: Vec<&str> = f.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names.len(), 5, "{names:?}");
    let unique: std::collections::HashSet<&str> = names.iter().copied().collect();
    assert_eq!(unique.len(), 5, "{names:?}");
    assert!(f.iter().any(|x| x.kind == FieldKind::Text("Ana".into()) && x.name == "nombre" && !x.read_only));
    assert!(f.iter().any(|x| x.kind == FieldKind::Check(true)));
    assert!(f.iter().any(|x| matches!(&x.kind, FieldKind::Choice { chosen: Some(1), free: false, .. })));
    assert!(f.iter().any(|x| x.read_only && x.kind == FieldKind::Text("fijo".into())));
    assert!(f.iter().all(|x| x.bbox[2] > 0. && x.bbox[3] > 0. && x.page == 0));
    let op = Options { forms: Arc::new(f.clone()), ..Default::default() };
    let (t, _) = read(&create_with(&p, &op, &AtomicBool::new(false)).unwrap());
    assert!(t.contains("/AcroForm<</Fields[") && t.contains("/DR<</Font<</Helv "), "{t}");
    for k in ["/FT/Tx", "/FT/Btn/V/Yes/AS/Yes", "/FT/Ch/Opt[", "/Ff 1", "/Ff 131072", "/Subtype/Widget", "/AP<</N "] {
        assert!(t.contains(k), "falta {k}");
    }
    // With tags each field is a Form element.
    let op = Options { forms: Arc::new(f.clone()), tags: Some(Arc::new(tags::from_document(&e.doc, "es-ES"))), ..Default::default() };
    let (t, _) = read(&create_with(&p, &op, &AtomicBool::new(false)).unwrap());
    assert_eq!(t.matches("/S/Form").count(), 5);
    // In an archive the font is inside, with all that can be typed.
    let op = Options { forms: Arc::new(f), archive: true, ..Default::default() };
    let (t, _) = read(&create_with(&p, &op, &AtomicBool::new(false)).unwrap());
    assert!(t.contains("/AcroForm<</Fields[") && t.matches("/Subtype/Widget/F 4").count() == 5);
    assert!(!t.contains("/BaseFont/Helvetica") && t.contains("/Subtype/TrueType/BaseFont/ROFORM+") && t.contains("/FontFile2"), "{t}");
}

#[test]
fn the_fields_of_dates_say_how_they_are_written() {
    let ns = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
    let date = |name: &str, picture: &str, lang: &str, t: &str| format!("<w:p><w:sdt><w:sdtPr><w:alias w:val=\"{name}\"/><w:date><w:dateFormat w:val=\"{picture}\"/><w:lid w:val=\"{lang}\"/></w:date></w:sdtPr><w:sdtContent><w:r><w:t>{t}</w:t></w:r></w:sdtContent></w:sdt></w:p>");
    let body = [date("a", "dd/MM/yyyy", "es-ES", "05/03/2026"), date("b", "MMMM d, yyyy", "en-US", "March 5, 2026"), date("c", "d 'de' MMMM 'de' yyyy", "es-ES", "5 de marzo de 2026"), date("d", "MMMM yyyy d", "es-ES", "x")].concat();
    let mut q = document::blank::template();
    q.set("word/document.xml", format!("<w:document {ns}><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    let e = document::edit::Editor::from_package(q).unwrap();
    let p = laid_out(&e.doc);
    let f = forms::from_fields(&e.all_forms(), &p);
    let dates: Vec<_> = f.iter().map(|f| f.date.as_deref()).collect();
    assert_eq!(dates, [Some("dd/mm/yyyy"), Some("mmmm d, yyyy"), None, None]);
    let hex = |s: &str| s.encode_utf16().map(|u| format!("{u:04X}")).collect::<String>();
    for archive in [false, true] {
        let op = Options { forms: Arc::new(f.clone()), archive, ..Default::default() };
        let (t, _) = read(&create_with(&p, &op, &AtomicBool::new(false)).unwrap());
        // An archive runs nothing, but it is still said how the date is written.
        assert_eq!(t.matches("/AA<</K<</S/JavaScript").count(), if archive { 0 } else { 2 });
        assert_eq!(t.contains(&hex("AFDate_FormatEx(\"dd/mm/yyyy\");")), !archive);
        assert!(t.contains(&hex("a (dd/mm/yyyy)")) && t.contains(&hex("05/03/2026")));
    }
}

/// What the font of the fields lacks is drawn with one that has it, and not with question marks.
#[test]
fn other_letters_are_seen_in_the_fields() {
    for archive in [false, true] {
        let field = |t: &str| forms::FormField { page: 0, bbox: [10., 10., 100., 14.], name: t.into(), kind: FieldKind::Text(t.into()), read_only: false, date: None, size: 10., room: 0., paragraph: 0 };
        let op = Options { forms: Arc::new(vec![field("Łódź"), field("“Š” €")]), archive, ..Default::default() };
        let (_, streams) = read(&create_with(&[Page { width: 200., height: 100., ..Default::default() }], &op, &AtomicBool::new(false)).unwrap());
        let looks: Vec<_> = streams.iter().filter(|s| s.starts_with("/Tx BMC")).collect();
        assert!(looks.len() == 2 && !looks[0].contains("/Helv") && looks[0].contains("TJ"), "{looks:?}");
        assert!(looks[1].contains("<938A942080> Tj"), "{looks:?}");
    }
}

/// A field without a name is called what is written for who fills it in.
#[test]
fn fields_named_after_what_is_beside_them() {
    let ns = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"";
    let run = |t: &str| format!("<w:r><w:t xml:space=\"preserve\">{t}</w:t></w:r>");
    let sdt = |pr: &str, t: &str| format!("<w:sdt><w:sdtPr>{pr}</w:sdtPr><w:sdtContent>{}</w:sdtContent></w:sdt>", run(t));
    let (text, tick) = (|| sdt("<w:text/>", "aquí"), || sdt("<w14:checkbox><w14:checked w14:val=\"0\"/></w14:checkbox>", "☐"));
    let cell = |x: String| format!("<w:tc><w:tcPr><w:tcW w:w=\"3000\" w:type=\"dxa\"/></w:tcPr><w:p>{x}</w:p></w:tc>");
    let body = [
        format!("<w:p>{}{}{}{}</w:p>", run("Nombre: "), text(), run("  Primer  apellido: "), text()),
        format!("<w:p>{}{}{}{}</w:p>", tick(), run(" Acepto las normas."), tick(), run(" Quiero avisos")),
        format!("<w:tbl><w:tblGrid><w:gridCol w:w=\"3000\"/><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr>{}{}</w:tr></w:tbl>", cell(run("Tel. móvil")), cell(text())),
        format!("<w:p>{}</w:p>", text()),
    ]
    .concat();
    let mut q = document::blank::template();
    q.set("word/document.xml", format!("<w:document {ns}><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    let e = document::edit::Editor::from_package(q).unwrap();
    let f = forms::from_fields(&e.all_forms(), &laid_out(&e.doc));
    let names: Vec<&str> = f.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["Nombre", "Primer apellido", "Acepto las normas", "Quiero avisos", "Tel_ móvil", "Campo"]);
}

#[test]
#[ignore]
fn write_form() {
    let e = form_document();
    let p = laid_out(&e.doc);
    let op = Options { forms: Arc::new(forms::from_fields(&e.all_forms(), &p)), ..Default::default() };
    std::fs::write(std::env::var("SAMPLE_PDF").unwrap(), create_with(&p, &op, &AtomicBool::new(false)).unwrap()).unwrap();
}

#[test]
#[ignore]
fn write_form_docx() {
    let mut e = form_document();
    std::fs::write(std::env::var("SAMPLE_DOCX").unwrap(), e.bytes().unwrap()).unwrap();
}

/// Time of a tagged export against a plain one, and of the EPUB, on a real-sized file:
/// `RUSTYOFFICE_MEASURE=doc.docx cargo test --release -p pdf measure_tags -- --ignored --nocapture`.
#[test]
#[ignore]
fn measure_tags() {
    let Some(r) = std::env::var_os("RUSTYOFFICE_MEASURE") else { return };
    let d = document::edit::Editor::new(std::fs::read(&r).unwrap()).unwrap().doc;
    let p = laid_out(&d);
    let median = |f: &mut dyn FnMut() -> usize| {
        let mut v: Vec<(std::time::Duration, usize)> = (0..7).map(|_| {
            let t = std::time::Instant::now();
            let n = f();
            (t.elapsed(), n)
        }).collect();
        v.sort();
        v[3]
    };
    let plain = median(&mut || create_with(&p, &Options::default(), &AtomicBool::new(false)).unwrap().len());
    let tagged = median(&mut || {
        let op = Options { tags: Some(Arc::new(tags::from_document(&d, "es-ES"))), ..Default::default() };
        create_with(&p, &op, &AtomicBool::new(false)).unwrap().len()
    });
    let structure = median(&mut || tags::from_document(&d, "es-ES").nodes.len());
    let s = Arc::new(tags::from_document(&d, "es-ES"));
    let prebuilt = median(&mut || create_with(&p, &Options { tags: Some(s.clone()), ..Default::default() }, &AtomicBool::new(false)).unwrap().len());
    eprintln!("estructura {:?} ({} nodos), escritura con ella hecha {:?}", structure.0, structure.1, prebuilt.0);
    let epub = median(&mut || document::epub::write(&d, &document::epub::EpubOptions { cover: true, ..Default::default() }).unwrap().len());
    eprintln!("{} páginas: PDF {:?} ({} B), etiquetado {:?} ({} B, {:+.1} %), EPUB {:?} ({} B)", p.len(), plain.0, plain.1, tagged.0, tagged.1, (tagged.0.as_secs_f64() / plain.0.as_secs_f64() - 1.) * 100., epub.0, epub.1);
}

#[test]
#[ignore]
fn write_measured() {
    let Some(r) = std::env::var_os("RUSTYOFFICE_MEASURE") else { return };
    let d = document::edit::Editor::new(std::fs::read(&r).unwrap()).unwrap().doc;
    let p = laid_out(&d);
    let op = Options { tags: Some(Arc::new(tags::from_document(&d, "es-ES"))), ..Default::default() };
    std::fs::write(std::env::var("SAMPLE_PDF").unwrap(), create_with(&p, &op, &AtomicBool::new(false)).unwrap()).unwrap();
}

#[test]
fn a_right_to_left_letter_made_of_shared_glyphs_says_which_it_is() {
    let mut f = render::Fonts::default();
    let c = f.find("DejaVu Sans", false, false);
    let page = |f: &mut render::Fonts, text: &str| {
        let shape = f.shape_line(&c, text, None);
        let mut p = Page { width: 300., height: 200., ..Default::default() };
        p.commands.push(Command::Text { x: 10., y: 30., size: 12., color: 0, shape, rotation: 0. });
        let (_, streams) = read(&create_with(&[p], &Options::default(), &AtomicBool::new(false)).unwrap());
        streams.into_iter().find(|s| s.contains("BT")).unwrap()
    };
    // One glyph for each letter: the table of the font is enough.
    for t in ["שלום abc", "abc"] {
        let s = page(&mut f, t);
        assert!(!s.contains("ActualText"), "{s}");
    }
    // A glyph that stands for one letter in one place and for another elsewhere says which, and a
    // point beside its letter says nothing.
    let s = page(&mut f, "ש\u{5B8}ל");
    let spans = s.matches("/Span<</ActualText").count();
    assert_eq!((spans, spans), (s.matches("BDC").count(), s.matches("EMC").count()), "{s}");
    assert!(spans == 0 || s.contains("ActualText <FEFF>"), "{s}");
}

/// A letter that was already in the text without its accent still says it: `x̄` was copied as `x`.
#[test]
fn a_letter_with_a_mark_of_its_own_says_both() {
    let mut f = render::Fonts::default();
    let c = f.find("DejaVu Sans", false, false);
    let written = |f: &mut render::Fonts, text: &str| {
        let shape = f.shape_line(&c, text, None);
        let several = shape.glyphs.windows(2).any(|w| w[0].byte == w[1].byte);
        let mut p = Page { width: 300., height: 200., ..Default::default() };
        p.commands.push(Command::Text { x: 10., y: 30., size: 12., color: 0, shape, rotation: 0. });
        let (_, streams) = read(&create_with(&[p], &Options::default(), &AtomicBool::new(false)).unwrap());
        (several, streams.into_iter().find(|s| s.contains("BT")).unwrap())
    };
    let (several, s) = written(&mut f, "x x\u{304}");
    if several {
        assert!(s.contains("/ActualText <FEFF00780304>"), "{s}");
        assert_eq!((s.matches("BDC").count(), s.matches("EMC").count()), (1, 1), "{s}");
    }
    // What is written with one glyph for each letter goes as always.
    assert!(!written(&mut f, "señal óptima").1.contains("ActualText"));
}

/// The kids of an object of the tree, and its role.
fn kids(t: &str, id: usize) -> (String, Vec<usize>) {
    let o = t.split(&format!("\n{id} 0 obj")).nth(1).unwrap().split("endobj").next().unwrap();
    let role = o.split("/S/").nth(1).unwrap().split('/').next().unwrap().to_string();
    let k = o.split("/K[").nth(1).unwrap().split(']').next().unwrap();
    let w: Vec<&str> = k.split_whitespace().collect();
    (role, w.windows(3).filter(|w| w[1] == "0" && w[2] == "R").filter_map(|w| w[0].parse().ok()).collect())
}

/// A table with the text round it is read where it is in the document, wherever it is on the page.
#[test]
fn a_table_with_its_own_place_is_read_in_its_place() {
    use document::typography::TableFloat;
    use document::{Place, RelativeTo};
    let long = "Lorem ipsum dolor sit amet, consectetur adipiscing elit. ".repeat(12);
    for (from, y) in [(RelativeTo::Text, Place::Offset(30.)), (RelativeTo::Page, Place::Aligned(1.)), (RelativeTo::Margin, Place::Offset(0.))] {
        let mut d = sample("x");
        d.notes.clear();
        let b = &mut d.sections[0].blocks;
        b.truncate(4);
        b.remove(2);
        b[1] = para(2, None, vec![run(&long, |_| {})]);
        b.push(para(6, None, vec![run(&long, |_| {})]));
        b.push(para(7, None, vec![run(&long, |_| {})]));
        let Block::Table(t) = &mut b[2] else { panic!() };
        t.float = Some(Box::new(TableFloat { h: (RelativeTo::Margin, Place::Offset(150.)), v: (from, y), distance: [0., 7., 0., 7.], overlap: true }));
        let (t, _) = tagged(&d, Options::default());
        let root: usize = t.split("/Type/StructTreeRoot/K ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
        let (role, all) = kids(&t, root);
        assert_eq!(role, "Document");
        assert_eq!(all.iter().map(|k| kids(&t, *k).0).collect::<Vec<_>>(), ["H1", "P", "Table", "P", "P"], "{from:?}");
        let rows: Vec<Vec<String>> = kids(&t, all[2]).1.iter().map(|r| kids(&t, *r).1.iter().map(|c| kids(&t, *c).0).collect()).collect();
        assert_eq!(rows, [["TH", "TH"], ["TD", "TD"]]);
    }
}

/// The font of the fields is wider than that of the page: the box grows, or the letters do not fit it.
#[test]
fn the_text_of_a_field_is_seen_whole() {
    use crate::forms::{FieldKind, FormField};
    let field = |room: f32| FormField { page: 0, bbox: [50., 50., 40., 14.], name: "a".into(), kind: FieldKind::Text("05/03/2026".into()), read_only: false, date: None, size: 11., room, paragraph: 0 };
    let pages = [Page { width: 200., height: 200., ..Default::default() }];
    let made = |room: f32| {
        let b = create_with(&pages, &Options { forms: Arc::new(vec![field(room)]), ..Default::default() }, &Default::default()).unwrap();
        let s = String::from_utf8_lossy(&b).into_owned();
        let rect = s.split("/Rect[").nth(1).unwrap().split(']').next().unwrap().split(' ').map(|x| x.parse().unwrap()).collect::<Vec<f32>>();
        let size: f32 = s.split("/DA(/Helv ").find_map(|x| x.split(' ').next()?.parse().ok().filter(|x| *x > 0.)).unwrap();
        (rect[2] - rect[0], size)
    };
    let (wide, size) = made(100.);
    assert!(wide > 55. && wide < 65. && size == 11., "{wide} {size}");
    let (wide, size) = made(40.);
    assert!((wide - 40.).abs() < 0.1 && size < 8. && size >= 6.6, "{wide} {size}");
}

/// A field with nothing yet is not as narrow as the hint it had: a name fits in it, and the longest item
/// of a list. Never out of its cell.
#[test]
fn what_will_be_typed_fits_in_a_field() {
    let ns = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
    let field = |kind: &str| format!("<w:sdt><w:sdtPr><w:showingPlcHdr/>{kind}</w:sdtPr><w:sdtContent><w:r><w:t>Here</w:t></w:r></w:sdtContent></w:sdt>");
    let list = field("<w:dropDownList><w:listItem w:displayText=\"No\" w:value=\"1\"/><w:listItem w:displayText=\"In the afternoon, from five\" w:value=\"2\"/></w:dropDownList>");
    let text = field("<w:text/>");
    let cell = |s: &str| format!("<w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/></w:tcPr><w:p>{s}</w:p></w:tc>");
    let body = format!("<w:p>{text}</w:p><w:p>{list}</w:p><w:p>{text}<w:r><w:t xml:space=\"preserve\"> and </w:t></w:r></w:p><w:p>{text}<w:r><w:t xml:space=\"preserve\"> </w:t></w:r></w:p><w:p><w:r><w:t xml:space=\"preserve\">Name: </w:t></w:r>{text}<w:r><w:t xml:space=\"preserve\"> </w:t></w:r></w:p><w:tbl><w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr>{}{}</w:tr></w:tbl>", cell(&text), cell(""));
    let mut q = document::blank::template();
    q.set("word/document.xml", format!("<w:document {ns}><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    let e = document::edit::Editor::from_package(q).unwrap();
    let p = laid_out(&e.doc);
    let f = forms::from_fields(&e.all_forms(), &p);
    let b = create_with(&p, &Options { forms: Arc::new(f), ..Default::default() }, &Default::default()).unwrap();
    let s = String::from_utf8_lossy(&b).into_owned();
    let wide: Vec<f32> = s.split("/Rect[").skip(1).map(|x| x.split(']').next().unwrap().split(' ').map(|x| x.parse().unwrap()).collect::<Vec<f32>>()).map(|r| r[2] - r[0]).collect();
    assert_eq!(wide.len(), 6, "{wide:?}");
    // A space after it, as the one put with a new field, does not take its room.
    assert!(wide[0] > 150. && wide[1] > 100. && wide[2] < 40. && wide[3] > 150. && wide[4] > 150. && (60. ..=100.).contains(&wide[5]), "{wide:?}");
}
