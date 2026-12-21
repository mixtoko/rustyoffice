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
