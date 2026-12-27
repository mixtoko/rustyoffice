//! LibreOffice opens what we write and sees the same text. Skipped if it is not installed.
use std::path::{Path, PathBuf};
use std::process::Command;

const HTML: &str = r#"<html><head><meta charset="utf-8"><title>Prueba</title></head><body>
<h1>Título del documento</h1>
<p>Un párrafo con <b>negrita</b>, <i>cursiva</i>, <u>subrayado</u> y <a href="https://ejemplo.org/">un enlace</a>.</p>
<p style="text-align:center">Centrado   con  espacios</p>
<ol><li>uno</li><li>dos<ol><li>dos punto uno</li></ol></li><li>tres</li></ol>
<ul><li>viñeta</li><li>otra viñeta</li></ul>
<table border="1"><tr><th>Cabecera A</th><th>Cabecera B</th></tr><tr><td colspan="2">combinada</td></tr><tr><td>c1</td><td>c2</td></tr></table>
<h2>Segundo título</h2>
<p>Último párrafo con acentos: áéíóú ñ ç €.</p>
</body></html>"#;

fn soffice() -> Option<PathBuf> {
    let p = Path::new("/usr/bin/soffice");
    p.exists().then(|| p.to_path_buf())
}

/// Converts with its own profile and returns the output paths.
fn convert(dir: &Path, filter: &str, files: &[&Path]) -> Vec<PathBuf> {
    let html = files.iter().all(|a| a.extension().is_some_and(|e| e == "html"));
    let profile = dir.join("perfil");
    let output = dir.join(format!("salida-{}", filter.split(':').next().unwrap()));
    std::fs::create_dir_all(&output).unwrap();
    let st = Command::new("timeout")
        .arg("120")
        .arg(soffice().unwrap())
        .arg(format!("-env:UserInstallation=file://{}", profile.display()))
        .args(["--headless", "--norestore"])
        .args(if html { &["--infilter=HTML (StarWriter)"][..] } else { &[] })
        .args(["--convert-to", filter, "--outdir"])
        .arg(&output)
        .args(files)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(st.success(), "soffice falló con {filter}: {st:?}");
    let ext = filter.split(':').next().unwrap();
    files.iter().map(|a| output.join(a.with_extension(ext).file_name().unwrap())).collect()
}

fn lines(p: &Path) -> Vec<String> {
    let t = std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    t.trim_start_matches('\u{feff}').lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect()
}

#[test]
fn libreoffice_reads_what_we_write() {
    if soffice().is_none() {
        eprintln!("sin LibreOffice: se salta");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("odf-lo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let html = dir.join("origen.html");
    std::fs::write(&html, HTML).unwrap();
    // LibreOffice makes a real ODT and DOCX from the HTML.
    let odt = dir.join("lo.odt");
    std::fs::rename(convert(&dir, "odt:writer8", &[&html]).remove(0), &odt).unwrap();
    let docx = dir.join("lo_word.docx");
    std::fs::rename(convert(&dir, "docx:MS Word 2007 XML", &[&html]).remove(0), &docx).unwrap();

    // LibreOffice's ODT → our DOCX, and LibreOffice's DOCX → our ODT.
    let own_docx = dir.join("propio_docx.docx");
    std::fs::write(&own_docx, odf::text::to_docx(&std::fs::read(&odt).unwrap()).unwrap().bytes).unwrap();
    let own_odt = dir.join("propio_odt.odt");
    std::fs::write(&own_odt, odf::text::from_docx(&std::fs::read(&docx).unwrap()).unwrap().bytes).unwrap();
    // And the full round trip: ODT → DOCX → ODT.
    let roundtrip = dir.join("vuelta.odt");
    let d = odf::text::to_docx(&std::fs::read(&odt).unwrap()).unwrap().bytes;
    std::fs::write(&roundtrip, odf::text::from_docx(&d).unwrap().bytes).unwrap();

    let txt = convert(&dir, "txt:Text (encoded):UTF8", &[&odt, &docx, &own_docx, &own_odt, &roundtrip]);
    let (a, b) = (lines(&txt[0]), lines(&txt[1]));
    assert!(a.iter().any(|l| l.contains("Título del documento")), "{a:?}");
    assert_eq!(lines(&txt[2]), a, "DOCX propio frente al ODT de LibreOffice");
    assert_eq!(lines(&txt[3]), b, "ODT propio frente al DOCX de LibreOffice");
    assert_eq!(lines(&txt[4]), a, "ida y vuelta");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The captions were not renumbered, the total of a table was an error and the plain text had
/// a style of its own.
#[test]
fn libreoffice_calculates_what_we_write() {
    if soffice().is_none() {
        eprintln!("sin LibreOffice: se salta");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("odf-calc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let field = |i: &str, v: &str| format!(r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> {i} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>{v}</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>"#);
    let caption = |v: &str| format!(r#"<w:p><w:r><w:t xml:space="preserve">Tabla </w:t></w:r>{}</w:p>"#, field("SEQ Tabla \\* ARABIC", v));
    let row = |x: String| format!("<w:tr><w:tc><w:p>{x}</w:p></w:tc></w:tr>");
    let number = |n: u32| row(format!("<w:r><w:t>{n}</w:t></w:r>"));
    let table = format!("<w:tbl>{}{}{}</w:tbl>", number(12), number(9), row(field("=SUM(ABOVE)", "21")));
    let mut q = document::blank::template();
    q.set("word/document.xml", format!(r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{}{}{table}<w:p/></w:body></w:document>"#, caption("1"), caption("2")).into_bytes());
    let own = dir.join("propio.odt");
    std::fs::write(&own, odf::text::from_docx(&q.write().unwrap()).unwrap().bytes).unwrap();
    // As plain text it gives what the file says, without calculating; as PDF it calculates.
    let pdf = convert(&dir, "pdf", &[&own]).remove(0);
    if let Ok(t) = Command::new("pdftotext").arg(&pdf).arg("-").output() {
        let t = String::from_utf8_lossy(&t.stdout);
        assert_eq!(t.split_whitespace().collect::<Vec<_>>().join(" "), "Tabla 1 Tabla 2 12 9 21");
    }
    // It gives back the formulas it understood, and one plain style, not its own and another with the name of ours.
    let back = std::fs::read_to_string(convert(&dir, "fodt:OpenDocument Text Flat XML", &[&own]).remove(0)).unwrap();
    assert_eq!((back.matches("text:formula=\"ooow:").count(), back.matches("table:formula=\"ooow:sum").count()), (2, 1));
    assert!(back.contains("style:name=\"Standard\"") && !back.contains("Default_20_Paragraph_20_Style"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A two-page ODG with text, shapes, a line with an arrow and a connector glued to two shapes.
fn sample_drawing() -> Vec<u8> {
    use std::io::Write;
    let ns = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3""#;
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-styles {ns}><office:styles><draw:marker draw:name="Arrow" svg:viewBox="0 0 20 30" svg:d="M10 0l-10 30h20z"/></office:styles><office:automatic-styles><style:page-layout style:name="PM1"><style:page-layout-properties fo:margin-top="0cm" fo:margin-bottom="0cm" fo:margin-left="0cm" fo:margin-right="0cm" fo:page-width="29.7cm" fo:page-height="21cm" style:print-orientation="landscape"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Maestra" style:page-layout-name="PM1"/></office:master-styles></office:document-styles>"#
    );
    let content = format!(
        r##"<?xml version="1.0" encoding="UTF-8"?><office:document-content {ns}><office:automatic-styles>
<style:style style:name="gr1" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#ffcc00" draw:stroke="solid" svg:stroke-color="#000000"/></style:style>
<style:style style:name="gr2" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-color="#cc0000" svg:stroke-width="0.1cm" draw:marker-end="Arrow" draw:marker-end-width="0.4cm"/></style:style>
</office:automatic-styles><office:body><office:drawing>
<draw:page draw:name="Uno" draw:master-page-name="Maestra">
<draw:rect draw:id="a" draw:style-name="gr1" svg:x="2cm" svg:y="2cm" svg:width="6cm" svg:height="3cm"><text:p>Primera pagina rectangulo</text:p></draw:rect>
<draw:ellipse draw:id="b" draw:style-name="gr1" svg:x="14cm" svg:y="8cm" svg:width="5cm" svg:height="3cm"><text:p>Elipse giratoria</text:p></draw:ellipse>
<draw:connector draw:style-name="gr2" draw:type="standard" draw:start-shape="a" draw:start-glue-point="2" draw:end-shape="b" draw:end-glue-point="3" svg:x1="5cm" svg:y1="5cm" svg:x2="14cm" svg:y2="9.5cm"/>
<draw:line draw:style-name="gr2" svg:x1="2cm" svg:y1="15cm" svg:x2="12cm" svg:y2="17cm"/>
</draw:page>
<draw:page draw:name="Dos" draw:master-page-name="Maestra">
<draw:polygon draw:style-name="gr1" svg:x="3cm" svg:y="3cm" svg:width="4cm" svg:height="4cm" svg:viewBox="0 0 4000 4000" draw:points="0,4000 2000,0 4000,4000"><text:p>Segunda pagina triangulo</text:p></draw:polygon>
</draw:page>
</office:drawing></office:body></office:document-content>"##
    );
    let manifest = r#"<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3"><manifest:file-entry manifest:full-path="/" manifest:version="1.3" manifest:media-type="application/vnd.oasis.opendocument.graphics"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/><manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/></manifest:manifest>"#;
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let o = zip::write::SimpleFileOptions::default();
    for (n, b) in [("mimetype", &b"application/vnd.oasis.opendocument.graphics"[..]), ("content.xml", content.as_bytes()), ("styles.xml", styles.as_bytes()), ("META-INF/manifest.xml", manifest.as_bytes())] {
        w.start_file(n, o).unwrap();
        w.write_all(b).unwrap();
    }
    w.finish().unwrap().into_inner()
}

/// LibreOffice Draw opens the ODG we write (the original one and the one that makes the round trip
/// through PPTX), with both pages and their text. It must be asked for: `cargo test -p odf -- --ignored libreoffice`.
#[test]
#[ignore]
fn libreoffice_opens_drawing() {
    if soffice().is_none() {
        eprintln!("sin LibreOffice: se salta");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("odf-lo-dibujo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let origin = sample_drawing();
    // LibreOffice's one as the reference and the one `from_pptx_drawing` writes after going through PPTX.
    let pptx = odf::slides::to_pptx(&origin).unwrap();
    let own = odf::slides::from_pptx_drawing(&pptx.bytes).unwrap();
    assert!(own.warnings.is_empty(), "{:?}", own.warnings);
    let (a, b) = (dir.join("origen.odg"), dir.join("propio.odg"));
    std::fs::write(&a, &origin).unwrap();
    std::fs::write(&b, &own.bytes).unwrap();
    let pdfs = convert(&dir, "pdf", &[&a, &b]);
    let has_pdftotext = Command::new("pdftotext").arg("-v").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok();
    if !has_pdftotext {
        eprintln!("sin pdftotext: solo se comprueba que el PDF existe");
    }
    for (pdf, n) in pdfs.iter().zip(["origen", "propio"]) {
        assert!(pdf.exists(), "{n}: LibreOffice no ha hecho el PDF");
        if !has_pdftotext {
            continue;
        }
        let t = Command::new("pdftotext").arg(pdf).arg("-").output().unwrap();
        let t = String::from_utf8_lossy(&t.stdout).to_string();
        // The text is broken into lines according to the shape's width: compared without line breaks.
        let mut pages: Vec<String> = t.split('\u{c}').map(|p| p.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
        if pages.last().is_some_and(|p| p.is_empty()) {
            pages.pop();
        }
        assert_eq!(pages.len(), 2, "{n}: {t:?}");
        assert!(pages[0].contains("Primera pagina rectangulo") && pages[0].contains("Elipse giratoria"), "{n}: {t:?}");
        assert!(pages[1].contains("Segunda pagina triangulo"), "{n}: {t:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// LibreOffice shows the same numbers as we do for chosen lists and numbered headings, in DOCX and
/// in ODT. It must be asked for: `cargo test -p odf -- --ignored libreoffice`.
#[test]
#[ignore]
fn libreoffice_numbers_lists_and_headings() {
    use document::edit::{chapter_library, number_library, Editor, ParaFormat};
    if soffice().is_none() {
        return;
    }
    let mut e = Editor::blank();
    let mut s = (e.start(), e.start());
    for t in ["Uno", "Dos", "primero", "segundo", "dentro", "Tres"] {
        s = e.write(s, t, &[]).unwrap();
        s = e.split(s).unwrap();
    }
    let at = |e: &Editor, n: usize| {
        let mut p = e.start();
        for _ in 0..n {
            p.p = e.neighbor(p.p, 1).unwrap();
        }
        p
    };
    for (n, name) in [(0, "Título 1"), (1, "Título 2"), (5, "Título 1")] {
        let k = e.styles().into_iter().find(|s| s.1 == name).unwrap().0;
        let p = at(&e, n);
        e.paragraphs_with((p, p), &ParaFormat::Style(k)).unwrap();
    }
    let p = at(&e, 0);
    e.set_chapters((p, p), Some(&chapter_library("Capítulo")[0])).unwrap();
    let mut l = number_library()[1].clone();
    l[1].text = "%1.%2 -".into();
    let (a, b) = (at(&e, 2), at(&e, 4));
    e.set_list((a, b), &l).unwrap();
    e.paragraphs_with((b, b), &ParaFormat::Level(1)).unwrap();

    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("odf-lists-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (docx, odt) = (dir.join("listas.docx"), dir.join("listas_odt.odt"));
    let bytes = e.bytes().unwrap();
    std::fs::write(&docx, &bytes).unwrap();
    std::fs::write(&odt, odf::text::from_docx(&bytes).unwrap().bytes).unwrap();
    for t in convert(&dir, "txt:Text (encoded):UTF8", &[&docx, &odt]) {
        assert_eq!(lines(&t), ["1 Uno", "1.1 Dos", "1) primero", "2) segundo", "2.a - dentro", "2 Tres"], "{}", t.display());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Charts of our ODS seen by LibreOffice: it saves them as XLSX with the same kinds, data, ranges
/// and places, and back from its own ODS too.
#[test]
fn libreoffice_keeps_charts() {
    use spreadsheet::{edit::Editor, Content, Range, Workbook};
    if soffice().is_none() {
        eprintln!("sin LibreOffice: se salta");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("odf-lo-graficos-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut q = spreadsheet::blank::template("Año 1");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let t = [["Mes", "Luz", "Agua"], ["ene", "3", "1"], ["feb", "5", "2"], ["mar", "4", "6"]];
    e.write(&mut l, 0, t.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
    // Columns, bars, lines, areas, pie and points.
    for kind in 0..6 {
        e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 3, c1: 2 }, kind).unwrap();
    }
    let ods = dir.join("own.ods");
    let r = odf::sheets::from_xlsx(&e.bytes(&l).unwrap()).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    std::fs::write(&ods, r.bytes).unwrap();
    let open = |b: Vec<u8>| Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
    let view = |l: &Workbook| {
        let mut v: Vec<_> = l.sheets[0].objects.iter().map(|o| {
            let Content::Chart(g) = &o.content else { panic!("{o:?}") };
            let g = l.refreshed_chart(g, 0);
            let s: Vec<_> = g.groups.iter().flat_map(|g| &g.series).map(|s| (s.name.clone(), s.values.clone(), s.xs.clone(), s.refs[2].as_deref().map(|r| r.replace('$', "")))).collect();
            // Its cell, and its size to a couple of pixels: the height of the rows depends on the font.
            let (spreadsheet::Anchor::OneCell(p, ..) | spreadsheet::Anchor::TwoCell(p, _)) = &o.anchor else { panic!("{o:?}") };
            let b = spreadsheet::objects::bbox(&l.sheets[0], &o.anchor);
            ([p.row as i64, p.col as i64, (b[2] / 2.).round() as i64, (b[3] / 2.).round() as i64], format!("{:?}", g.groups[0].kind), s)
        }).collect();
        v.sort_by_key(|x| x.0[0]);
        v
    };
    let expected = view(&l);
    assert_eq!(expected.len(), 6);
    let compare = |n: &str, v: Vec<([i64; 4], String, Vec<_>)>| {
        assert_eq!(v.len(), 6, "{n}");
        for (a, b) in expected.iter().zip(&v) {
            // In XLSX the width goes in columns, measured with another font.
            let same = |i: usize| (a.0[i] - b.0[i]).abs() <= 1 || i == 2 && n == "xlsx";
            assert!((0..4).all(same), "{n}: {:?} {:?}", a.0, b.0);
            assert_eq!((&a.1, &a.2), (&b.1, &b.2), "{n}");
        }
    };
    compare("own", view(&open(odf::sheets::to_xlsx(&std::fs::read(&ods).unwrap()).unwrap().bytes)));
    let xlsx = convert(&dir, "xlsx:Calc MS Excel 2007 XML", &[&ods]).remove(0);
    compare("xlsx", view(&open(std::fs::read(xlsx).unwrap())));
    let theirs = convert(&dir, "ods:calc8", &[&ods]).remove(0);
    let r = odf::sheets::to_xlsx(&std::fs::read(theirs).unwrap()).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    compare("ods", view(&open(r.bytes)));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Named sections and the rules of the notes: LibreOffice opens both formats and keeps
/// them.
#[test]
fn sections_and_notes_through_libreoffice() {
    use document::edit::{Editor, NoteNumbering};
    use document::{NamedSection, NotePlace, NoteRestart};
    if soffice().is_none() {
        eprintln!("sin LibreOffice: se salta");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("odf-secciones-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut e = Editor::blank();
    let mut s = (e.start(), e.start());
    for t in ["visible", "secreto", "protegido", "final"] {
        s = e.write(s, t, &[]).unwrap();
        s = e.split(s).unwrap();
    }
    let first = (e.start(), e.start());
    let second = e.neighbor(first.0.p, 1).unwrap();
    let third = e.neighbor(second, 1).unwrap();
    let on = |p| (document::edit::TextPos { p, i: 0 }, document::edit::TextPos { p, i: 0 });
    e.insert_note(first, false).unwrap();
    let rules = NoteNumbering { format: "lowerLetter".into(), start: 1, restart: NoteRestart::Page, place: NotePlace::Beneath };
    e.set_note_numbering(first, false, &rules).unwrap();
    e.insert_named_section(on(third), &NamedSection { name: "Fija".into(), hidden: false, protected: true, ..Default::default() }).unwrap();
    e.insert_named_section(on(second), &NamedSection { name: "Oculta".into(), hidden: true, protected: false, ..Default::default() }).unwrap();
    let sections = e.named_sections();
    let docx = dir.join("a.docx");
    std::fs::write(&docx, e.bytes().unwrap()).unwrap();
    let odt = dir.join("b.odt");
    std::fs::write(&odt, odf::text::from_docx(&e.bytes().unwrap()).unwrap().bytes).unwrap();
    for t in convert(&dir, "txt:Text (encoded):UTF8", &[&docx, &odt]) {
        let l = lines(&t).join("|");
        assert!(l.contains("visible") && l.contains("protegido"), "{}: {l}", t.display());
    }
    // Through LibreOffice and back.
    let again = convert(&dir, "fodt:OpenDocument Text Flat XML", &[&odt]).remove(0);
    let b = odf::text::to_docx(&std::fs::read(&again).unwrap()).unwrap().bytes;
    let mut e = Editor::new(b).unwrap();
    assert_eq!(e.named_sections(), sections);
    // It has no notes right below the text.
    assert_eq!(e.note_numbering(false), NoteNumbering { place: NotePlace::Foot, ..rules });
    // And its DOCX of ours keeps the rules too.
    let again = convert(&dir, "docx:MS Word 2007 XML", &[&odt]).remove(0);
    let mut e = Editor::new(std::fs::read(&again).unwrap()).unwrap();
    assert_eq!(e.note_numbering(false).restart, NoteRestart::Page);
    let _ = std::fs::remove_dir_all(&dir);
}

/// After a floating picture, a text box took one line more: it and what is under it went down.
#[test]
fn a_text_box_after_a_picture_stays_in_its_place_in_rtf() {
    if soffice().is_none() {
        eprintln!("sin LibreOffice: se salta");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("odf-rtf-box-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut png = std::io::Cursor::new(vec![]);
    image::RgbImage::from_pixel(8, 4, image::Rgb([200, 40, 40])).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let anchor = |n: u32, x: i64, y: i64, w: i64, h: i64, uri: &str, inside: &str| {
        format!(r#"<w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="{n}" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>{x}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>{y}</wp:posOffset></wp:positionV><wp:extent cx="{w}" cy="{h}"/><wp:wrapSquare wrapText="bothSides"/><wp:docPr id="{n}" name="n{n}"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="{uri}">{inside}</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#)
    };
    let frame = |w: i64, h: i64| format!(r#"<a:xfrm><a:off x="0" y="0"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#);
    let picture = |n: u32, x: i64, y: i64, w: i64, h: i64| {
        anchor(n, x, y, w, h, "http://schemas.openxmlformats.org/drawingml/2006/picture", &format!(r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="{n}" name="p"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rIdP"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr>{}</pic:spPr></pic:pic>"#, frame(w, h)))
    };
    let boxed = anchor(13, 4_300_000, 304_800, 1_500_000, 800_000, "http://schemas.microsoft.com/office/word/2010/wordprocessingShape", &format!(r#"<wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr>{}</wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:t>caja</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp>"#, frame(1_500_000, 800_000)));
    let long = "Largo y con varias palabras seguidas para que ocupe unas cuantas de sus líneas. ".repeat(4);
    let mut q = document::blank::template();
    let part = "word/document.xml";
    let id = ooxml::parts::add_part(&mut q, part, "word/media/p.png", png.into_inner(), "image", "image/png").unwrap();
    let body = format!("<w:p>{}<w:r><w:t>Primero.</w:t></w:r></w:p><w:p>{}{boxed}<w:r><w:t>{long}</w:t></w:r></w:p><w:p/>", picture(11, 0, 457_200, 1_800_000, 1_200_000), picture(12, 2_400_000, 304_800, 1_500_000, 1_500_000)).replace("rIdP", &id);
    q.set(part, format!(r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><w:body>{body}</w:body></w:document>"#).into_bytes());
    let docx = q.write().unwrap();
    let (rtf, odt) = (dir.join("rtf.rtf"), dir.join("odt.odt"));
    std::fs::write(&rtf, odf::text::to_rtf(&docx, &mut |_, _| None).unwrap().bytes).unwrap();
    std::fs::write(&odt, odf::text::from_docx(&docx).unwrap().bytes).unwrap();
    let places: Vec<_> = convert(&dir, "pdf", &[&rtf, &odt])
        .iter()
        .filter_map(|p| {
            let t = Command::new("pdftotext").arg("-bbox").arg(p).arg("-").output().ok()?;
            let t = String::from_utf8_lossy(&t.stdout).into_owned();
            let at = |w: &str| {
                let l = t.lines().find(|l| l.contains(&format!(">{w}<"))).unwrap_or_else(|| panic!("{w}: {t}"));
                [1, 3].map(|k| l.split('"').nth(k).unwrap().parse::<f32>().unwrap())
            };
            Some(["Primero.", "Largo", "caja"].map(at))
        })
        .collect();
    if let [a, b] = &places[..] {
        // From the paragraph it hangs from: the lines are not exactly as high in both.
        let from = |p: &[[f32; 2]; 3]| [p[2][0], p[2][1] - p[1][1]];
        assert!(from(a).iter().zip(from(b)).all(|(x, y)| (x - y).abs() < 1.) && (a[2][1] - b[2][1]).abs() < 4., "{places:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Columns with and without notes. LibreOffice closed on the page in columns that had endnotes.
#[test]
fn columns_and_notes_through_libreoffice() {
    use document::edit::{Editor, HeaderText, TextPos};
    use document::{Document, Start};
    if soffice().is_none() {
        eprintln!("no LibreOffice: skipped");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("odf-columns-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    const TWO: &str = r#"<w:cols w:num="2" w:space="708"/>"#;
    const THREE: &str = r#"<w:cols w:num="3" w:space="400"/>"#;
    const UNEQUAL: &str = r#"<w:cols w:num="2" w:sep="1" w:equalWidth="0"><w:col w:w="2800" w:space="500"/><w:col w:w="5204"/></w:cols>"#;
    // Each section: its columns, and whether it starts another page.
    type Case = (&'static str, Vec<(&'static str, bool)>, Option<bool>, bool);
    let cases: Vec<Case> = vec![
        ("plain", vec![(TWO, true)], None, false),
        ("endnote", vec![(TWO, true)], Some(true), false),
        ("footnote", vec![(TWO, true)], Some(false), false),
        ("several", vec![(TWO, true), ("", true), (THREE, true)], Some(true), false),
        ("one-page", vec![("", true), (TWO, false), (THREE, false)], Some(true), false),
        ("one-page-plain", vec![("", true), (TWO, false), (THREE, false)], None, false),
        ("middle", vec![("", true), (TWO, false), ("", true)], Some(true), false),
        ("header", vec![(TWO, true), (THREE, true)], Some(true), true),
        ("unequal", vec![(UNEQUAL, true)], Some(true), false),
        ("unequal-plain", vec![(UNEQUAL, true)], None, false),
    ];
    let seen = |d: &Document| -> Vec<_> {
        d.sections
            .iter()
            .map(|s| {
                let mut v = vec![];
                document::paragraphs(&s.blocks, &mut |p| v.extend(p.text().split_whitespace().next().map(String::from)));
                let widths: Vec<_> = s.column_widths.iter().map(|w| (w.0.round() as i32, w.1.round() as i32)).collect();
                (s.columns, s.column_line, widths, s.start == Start::Continuous, s.headers[0].is_some(), v)
            })
            .collect()
    };
    let mut files = vec![];
    for (name, sections, note, header) in &cases {
        let mut body = String::new();
        for (i, (cols, page)) in sections.iter().enumerate() {
            let kind = if *page { "nextPage" } else { "continuous" };
            let look = format!(r#"<w:sectPr><w:type w:val="{kind}"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1417" w:right="1701" w:bottom="1417" w:left="1701" w:header="708" w:footer="708" w:gutter="0"/>{cols}</w:sectPr>"#);
            let text = format!("<w:r><w:t>S{i} {}</w:t></w:r>", "enough words to fill several lines of a column ".repeat(8));
            let last = i + 1 == sections.len();
            body += &format!("<w:p>{text}</w:p><w:p>{}{text}</w:p>", if last { String::new() } else { format!("<w:pPr>{look}</w:pPr>") });
            if last {
                body += &look;
            }
        }
        let mut q = document::blank::template();
        q.set("word/document.xml", format!(r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#).into_bytes());
        let mut e = Editor::new(q.write().unwrap()).unwrap();
        if let Some(end) = note {
            let at = TextPos { p: e.start().p, i: 2 };
            let n = e.insert_note((at, at), *end).unwrap();
            e.write(n, "The note", &[]).unwrap();
        }
        if *header {
            e.set_header_text((e.start(), e.start()), false, &HeaderText { zones: ["Top".into(), String::new(), String::new()], more: false }).unwrap();
        }
        let docx = e.bytes().unwrap();
        let odt = dir.join(format!("{name}.odt"));
        std::fs::write(&odt, odf::text::from_docx(&docx).unwrap().bytes).unwrap();
        let read = |b: Vec<u8>| Document::from_package(&mut ooxml::Package::from_bytes(b).unwrap()).unwrap();
        let wanted = seen(&read(docx));
        let again = odf::text::to_docx(&std::fs::read(&odt).unwrap()).unwrap().bytes;
        let styles = ooxml::Package::from_bytes(again.clone()).unwrap().part("word/styles.xml").unwrap().to_vec();
        assert!(!String::from_utf8(styles).unwrap().contains("Columns End"), "{name}");
        let again = read(again);
        assert_eq!(seen(&again), wanted, "{name}, opened here again");
        files.push((*name, odt, wanted, note.is_some()));
    }
    let all: Vec<&Path> = files.iter().map(|x| x.1.as_path()).collect();
    for (p, (name, _, wanted, note)) in convert(&dir, "fodt:OpenDocument Text Flat XML", &all).iter().zip(&files) {
        let b = odf::text::to_docx(&std::fs::read(p).unwrap_or_else(|e| panic!("{name}: {e}"))).unwrap().bytes;
        let d = Document::from_package(&mut ooxml::Package::from_bytes(b).unwrap()).unwrap();
        assert_eq!(seen(&d), *wanted, "{name}, through LibreOffice");
        assert_eq!(!d.notes.is_empty(), *note, "{name}");
    }
    for (p, f) in convert(&dir, "pdf", &all).iter().zip(&files) {
        assert!(p.exists(), "{} as PDF", f.0);
        // Not a line is lost.
        if let Ok(t) = Command::new("pdftotext").arg(p).arg("-").output() {
            assert_eq!(String::from_utf8_lossy(&t.stdout).matches("enough").count(), 16 * f.2.len(), "{}", f.0);
        }
        if let Ok(k) = std::env::var("KEEP_DIR") {
            std::fs::copy(p, Path::new(&k).join(p.file_name().unwrap())).unwrap();
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
