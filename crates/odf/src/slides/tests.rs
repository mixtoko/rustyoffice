use super::*;
use super::model::*;
use render::Fonts;
use std::path::PathBuf;

/// ODP made by LibreOffice from `tests/fixtures/make_pptx.py`.
pub(super) fn fixed(n: &str) -> Vec<u8> {
    std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(n)).unwrap()
}

fn temporal(n: &str, b: &[u8]) -> PathBuf {
    let d = testdir::shared().join("odf-slides");
    std::fs::create_dir_all(&d).unwrap();
    let p = d.join(n);
    std::fs::write(&p, b).unwrap();
    p
}

pub(super) fn open(b: &[u8], n: &str) -> presentation::Presentation {
    // To inspect it by hand: RUSTYOFFICE_ODF_DUMP=folder cargo test.
    if let Ok(d) = std::env::var("RUSTYOFFICE_ODF_DUMP") {
        let _ = std::fs::write(PathBuf::from(d).join(n), b);
    }
    let p = temporal(n, b);
    let r = presentation::open(&p, &mut Fonts::default(), &mut |_| {}).unwrap();
    let _ = std::fs::remove_file(p);
    r
}

#[test]
fn libreoffice_odp_to_pptx() {
    let c = to_pptx(&fixed("slides.odp")).unwrap();
    let p = open(&c.bytes, "a.pptx");
    assert_eq!(p.pages.len(), 6, "{:?}", c.warnings);
    let texts: Vec<String> = p.pages.iter().map(|g| g.text()).collect();
    for (i, t) in texts.iter().enumerate() {
        eprintln!("--- {i}\n{t}");
    }
    assert!(texts[0].contains("Presentación de prueba") && texts[0].contains("ñandú"));
    assert!(texts[1].contains("Segundo nivel") && texts[1].contains("negrita"));
    assert_eq!(p.hidden_items, [false, false, false, true, false, false]);
    assert_eq!(p.notes[1], "Notas del orador uno");
    eprintln!("{:?} {:?}", c.warnings, p.warnings);
}

#[test]
fn pptx_to_odp_and_back() {
    let orig = fixed("slides.pptx");
    let c = from_pptx(&orig).unwrap();
    eprintln!("avisos: {:?}", c.warnings);
    if let Ok(d) = std::env::var("RUSTYOFFICE_ODF_DUMP") {
        let _ = std::fs::write(PathBuf::from(d).join("b.odp"), &c.bytes);
    }
    let roundtrip = to_pptx(&c.bytes).unwrap();
    let a = open(&orig, "orig.pptx");
    let b = open(&roundtrip.bytes, "vuelta.pptx");
    assert_eq!(a.pages.len(), b.pages.len());
    for (x, y) in a.pages.iter().zip(&b.pages) {
        assert_eq!(x.text(), y.text());
    }
    assert_eq!(a.hidden_items, b.hidden_items);
    assert_eq!(a.notes, b.notes);
}

/// An ODP with LibreOffice's native elements (rect, ellipse, polygon, path...).
pub(super) fn native_odp() -> Vec<u8> {
    use std::io::{Read, Write};
    let mut png = vec![];
    zip::ZipArchive::new(std::io::Cursor::new(fixed("slides.pptx"))).unwrap().by_name("ppt/media/a.png").unwrap().read_to_end(&mut png).unwrap();
    let ns = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:smil="urn:oasis:names:tc:opendocument:xmlns:smil-compatible:1.0" office:version="1.3""#;
    let styles = format!(
        r##"<?xml version="1.0" encoding="UTF-8"?><office:document-styles {ns}><office:styles>
<draw:marker draw:name="Arrow" svg:viewBox="0 0 20 30" svg:d="M10 0l-10 30h20z"/>
<style:style style:name="Fondo-title" style:family="presentation"><style:graphic-properties draw:fill="none" draw:stroke="none"/><style:paragraph-properties fo:text-align="center"/><style:text-properties fo:font-size="40pt" fo:color="#202020"/></style:style>
<style:style style:name="Fondo-outline1" style:family="presentation"><style:graphic-properties draw:fill="none" draw:stroke="none"><text:list-style style:name="Fondo-outline1"><text:list-level-style-bullet text:level="1" text:bullet-char="●"><style:list-level-properties text:space-before="0.3cm" text:min-label-width="0.9cm"/></text:list-level-style-bullet><text:list-level-style-bullet text:level="2" text:bullet-char="–"><style:list-level-properties text:space-before="1.6cm" text:min-label-width="0.8cm"/></text:list-level-style-bullet></text:list-style></style:graphic-properties><style:text-properties fo:font-size="28pt"/></style:style>
<style:style style:name="Fondo-outline2" style:family="presentation" style:parent-style-name="Fondo-outline1"><style:text-properties fo:font-size="24pt"/></style:style>
</office:styles><office:automatic-styles><style:page-layout style:name="PM1"><style:page-layout-properties fo:page-width="28cm" fo:page-height="15.75cm" style:print-orientation="landscape"/></style:page-layout>
<style:style style:name="Mdp1" style:family="drawing-page"><style:drawing-page-properties draw:fill="solid" draw:fill-color="#fff8e0"/></style:style></office:automatic-styles>
<office:master-styles><style:master-page style:name="Fondo" style:page-layout-name="PM1" draw:style-name="Mdp1">
<draw:frame presentation:style-name="Fondo-title" presentation:class="title" svg:x="1cm" svg:y="0.5cm" svg:width="26cm" svg:height="2.5cm"><draw:text-box/></draw:frame>
<draw:frame presentation:style-name="Fondo-outline1" presentation:class="outline" svg:x="1cm" svg:y="3.5cm" svg:width="26cm" svg:height="11cm"><draw:text-box/></draw:frame>
</style:master-page></office:master-styles></office:document-styles>"##
    );
    let content = format!(
        r##"<?xml version="1.0" encoding="UTF-8"?><office:document-content {ns}><office:automatic-styles>
<style:style style:name="dp1" style:family="drawing-page"><style:drawing-page-properties presentation:transition-speed="slow" smil:type="barWipe" smil:subtype="topToBottom"/></style:style>
<style:style style:name="dp2" style:family="drawing-page"><style:drawing-page-properties presentation:visibility="hidden"/></style:style>
<style:style style:name="gr1" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#ff0000" draw:stroke="solid" svg:stroke-color="#000000" svg:stroke-width="0.05cm"/></style:style>
<style:style style:name="gr2" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#0000ff" draw:stroke="none"/></style:style>
<style:style style:name="gr3" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-color="#008000" svg:stroke-width="0.1cm" draw:marker-end="Arrow" draw:marker-end-width="0.3cm"/></style:style>
<style:style style:name="T1" style:family="text"><style:text-properties fo:font-weight="bold" fo:color="#00a000"/></style:style>
</office:automatic-styles><office:body><office:presentation>
<draw:page draw:name="Portada" draw:style-name="dp1" draw:master-page-name="Fondo">
<draw:frame presentation:style-name="Fondo-title" presentation:class="title" svg:x="1cm" svg:y="0.5cm" svg:width="26cm" svg:height="2.5cm"><draw:text-box><text:p>Título nativo</text:p></draw:text-box></draw:frame>
<draw:frame presentation:style-name="Fondo-outline1" presentation:class="outline" svg:x="1cm" svg:y="3.5cm" svg:width="26cm" svg:height="11cm"><draw:text-box><text:list><text:list-item><text:p>Uno <text:span text:style-name="T1">verde</text:span></text:p><text:list><text:list-item><text:p>Dos</text:p></text:list-item></text:list></text:list-item></text:list></draw:text-box></draw:frame>
</draw:page>
<draw:page draw:name="page2" draw:master-page-name="Fondo">
<draw:rect draw:name="Caja" draw:style-name="gr1" svg:x="2cm" svg:y="3cm" svg:width="4cm" svg:height="2cm"><text:p>Caja</text:p></draw:rect>
<draw:ellipse draw:style-name="gr2" svg:x="7cm" svg:y="3cm" svg:width="3cm" svg:height="3cm"/>
<draw:polygon draw:style-name="gr1" svg:x="11cm" svg:y="3cm" svg:width="3cm" svg:height="3cm" svg:viewBox="0 0 3000 3000" draw:points="0,3000 1500,0 3000,3000"/>
<draw:path draw:style-name="gr3" svg:x="15cm" svg:y="3cm" svg:width="3cm" svg:height="3cm" svg:viewBox="0 0 3000 3000" svg:d="M0 0C1000 3000 2000 0 3000 3000"/>
<draw:line draw:style-name="gr3" svg:x1="2cm" svg:y1="8cm" svg:x2="10cm" svg:y2="9cm"><text:p/></draw:line>
<draw:custom-shape draw:style-name="gr2" svg:x="19cm" svg:y="3cm" svg:width="3cm" svg:height="3cm"><text:p>Rombo</text:p><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="diamond" draw:enhanced-path="M 10800 0 L 21600 10800 10800 21600 0 10800 10800 0 Z N"/></draw:custom-shape>
<draw:frame svg:x="2cm" svg:y="10cm" svg:width="3cm" svg:height="3cm"><draw:image xlink:href="Pictures/p.png"/></draw:frame>
<draw:frame svg:x="12cm" svg:y="10cm" svg:width="8cm" svg:height="2cm"><table:table><table:table-column/><table:table-column/><table:table-row><table:table-cell><text:p>A1</text:p></table:table-cell><table:table-cell><text:p>B1</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell table:number-columns-spanned="2"><text:p>Unida</text:p></table:table-cell><table:covered-table-cell/></table:table-row></table:table></draw:frame>
<draw:g><draw:rect draw:style-name="gr2" svg:x="22cm" svg:y="10cm" svg:width="1cm" svg:height="1cm"/><draw:rect draw:style-name="gr1" svg:x="24cm" svg:y="12cm" svg:width="1cm" svg:height="1cm"/></draw:g>
</draw:page>
<draw:page draw:name="page3" draw:style-name="dp2" draw:master-page-name="Fondo">
<draw:frame presentation:style-name="Fondo-title" presentation:class="title" svg:x="1cm" svg:y="0.5cm" svg:width="26cm" svg:height="2.5cm"><draw:text-box><text:p>Oculta</text:p></draw:text-box></draw:frame>
<presentation:notes><draw:frame presentation:class="notes" svg:x="2cm" svg:y="14cm" svg:width="17cm" svg:height="13cm"><draw:text-box><text:p>Nota nativa</text:p></draw:text-box></draw:frame></presentation:notes>
</draw:page>
</office:presentation></office:body></office:document-content>"##
    );
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let o = zip::write::SimpleFileOptions::default();
    for (n, b) in [("mimetype", &b"application/vnd.oasis.opendocument.presentation"[..]), ("content.xml", content.as_bytes()), ("styles.xml", styles.as_bytes()), ("Pictures/p.png", &png)] {
        w.start_file(n, o).unwrap();
        w.write_all(b).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn odp_model(b: &[u8]) -> Pres {
    read_odp::read(&mut Zip::from_bytes(b).unwrap()).unwrap()
}
pub(super) fn pptx_model(b: &[u8]) -> Pres {
    read_pptx::read(&mut Zip::from_bytes(b).unwrap()).unwrap()
}

#[test]
pub(super) fn native_odp_to_pptx() {
    let odp = native_odp();
    if let Ok(d) = std::env::var("RUSTYOFFICE_ODF_DUMP") {
        let _ = std::fs::write(PathBuf::from(d).join("nativo.odp"), &odp);
    }
    let m = odp_model(&odp);
    assert_eq!((m.width, m.height), (10_080_000, 5_670_000));
    let c = to_pptx(&odp).unwrap();
    eprintln!("avisos: {:?}", c.warnings);
    let p = open(&c.bytes, "nativo.pptx");
    assert_eq!(p.pages.len(), 3);
    let t: Vec<String> = p.pages.iter().map(|g| g.text()).collect();
    assert!(t[0].contains("Título nativo") && t[0].contains("Uno verde") && t[0].contains("Dos"), "{}", t[0]);
    for s in ["Caja", "Rombo", "A1", "B1", "Unida"] {
        assert!(t[1].contains(s), "{s}: {}", t[1]);
    }
    assert_eq!(p.hidden_items, [false, false, true]);
    assert_eq!(p.notes[2], "Nota nativa");
    // Positions and sizes: those of the ODP, also when reading the PPTX back.
    let v = pptx_model(&c.bytes);
    let bbox = |m: &Pres, n: &str| m.slides[1].shapes.iter().find(|f| f.name == n).map(|f| f.bbox).unwrap();
    for m in [&m, &v] {
        let k = bbox(m, "Caja");
        assert_eq!((k.x, k.y, k.w, k.h), (720_000, 1_080_000, 1_440_000, 720_000));
    }
    let kinds: Vec<String> = v.slides[1].shapes.iter().map(|f| match &f.kind {
        Kind::Geom { prst, .. } => prst.clone(),
        Kind::Custom(_) => "camino".into(),
        Kind::Chart(_) => "chart".into(),
        Kind::Formula(_) => "formula".into(),
        Kind::Image { .. } => "imagen".into(),
        Kind::Table(_) => "tabla".into(),
        Kind::Group(h) => format!("grupo{}", h.len()),
        Kind::Connector(c) => c.clone(),
    }).collect();
    assert_eq!(kinds, ["rect", "ellipse", "camino", "camino", "line", "diamond", "imagen", "tabla", "grupo2"]);
    let line = v.slides[1].shapes[4].line.clone().unwrap();
    assert_eq!(line.end, Some(ArrowHead::Triangle));
    assert_eq!(line.color.unwrap().rgb, 0x008000);
    let tr = v.slides[0].transition.clone().unwrap();
    assert_eq!((tr.name.as_str(), tr.dur_ms), ("wipe", Some(1000)));
    // And back to ODP without losing text.
    let odp2 = from_pptx(&c.bytes).unwrap();
    let p2 = open(&to_pptx(&odp2.bytes).unwrap().bytes, "nativo2.pptx");
    let t2: Vec<String> = p2.pages.iter().map(|g| g.text()).collect();
    assert_eq!(t, t2);
    assert_eq!(p2.notes, p.notes);
    assert_eq!(p2.hidden_items, p.hidden_items);
    let k = bbox(&odp_model(&odp2.bytes), "Caja");
    assert_eq!((k.x, k.y, k.w, k.h), (720_000, 1_080_000, 1_440_000, 720_000));
}

/// Text pages of the PDF LibreOffice produces from an ODP; `None` if it is not installed.
fn libreoffice(odp: &[u8], n: &str) -> Option<Vec<String>> {
    use std::process::{Command, Stdio};
    let any = |p: &str| Command::new("which").arg(p).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    if !any("soffice") || !any("pdftotext") || !any("timeout") {
        eprintln!("sin soffice o pdftotext: no se comprueba con LibreOffice");
        return None;
    }
    let f = temporal(n, odp);
    let d = f.parent().unwrap().to_path_buf();
    let profile = d.join("perfil-lo");
    let ok = Command::new("timeout")
        .args(["120", "soffice", &format!("-env:UserInstallation=file://{}", profile.display()), "--headless", "--convert-to", "pdf", "--outdir"])
        .arg(&d)
        .arg(&f)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(ok.success(), "LibreOffice no pudo convertir {n}");
    let pdf = f.with_extension("pdf");
    assert!(pdf.exists(), "LibreOffice no pudo abrir {n}");
    let t = Command::new("pdftotext").arg(&pdf).arg("-").output().unwrap();
    let _ = std::fs::remove_file(&pdf);
    let _ = std::fs::remove_file(&f);
    let s = String::from_utf8_lossy(&t.stdout).to_string();
    let mut v: Vec<String> = s.split('\u{c}').map(String::from).collect();
    if v.last().is_some_and(|x| x.trim().is_empty()) {
        v.pop();
    }
    Some(v)
}

/// Words, without bullets or list numbers.
fn words(s: &str) -> Vec<String> {
    s.split_whitespace().filter(|w| w.chars().any(|c| c.is_alphabetic())).map(|w| w.trim_start_matches(|c: char| !c.is_alphanumeric()).to_string()).collect()
}

#[test]
fn libreoffice_opens_odp() {
    for (n, orig) in [("de_pptx.odp", fixed("slides.pptx")), ("nativo.odp", from_pptx(&to_pptx(&native_odp()).unwrap().bytes).unwrap().bytes)] {
        let odp = if n == "de_pptx.odp" { from_pptx(&orig).unwrap().bytes } else { orig.clone() };
        let Some(pages) = libreoffice(&odp, n) else { return };
        // The PDF does not include the hidden slides.
        let p = open(&to_pptx(&odp).unwrap().bytes, "lo.pptx");
        let visible: Vec<String> = p.pages.iter().zip(&p.hidden_items).filter(|x| !*x.1).map(|x| x.0.text()).collect();
        assert_eq!(pages.len(), visible.len(), "{n}");
        for (lo, ours) in pages.iter().zip(&visible) {
            // By letters: in a small shape LibreOffice may break a word in two lines.
            let letters = |t: &str| {
                let mut v: Vec<char> = words(t).concat().chars().collect();
                v.sort();
                v.into_iter().collect::<String>()
            };
            assert_eq!(letters(lo), letters(ours), "{n}");
        }
    }
}

/// Measures with large presentations from `RUSTYOFFICE_ODF_MEASURE` (large.odp and large.pptx, from `tests/fixtures/make_pptx.py large.pptx --large 50`):
/// `RUSTYOFFICE_ODF_MEASURE=folder cargo test --release -p odf -- --ignored --nocapture measure`.
#[test]
#[ignore]
fn measure() {
    let Ok(folder) = std::env::var("RUSTYOFFICE_ODF_MEASURE") else {
        return eprintln!("not measured: RUSTYOFFICE_ODF_MEASURE has to be a folder with large.odp and large.pptx");
    };
    let d = PathBuf::from(folder);
    let odp = std::fs::read(d.join("large.odp")).unwrap();
    let pptx = std::fs::read(d.join("large.pptx")).unwrap();
    let t = std::time::Instant::now();
    let a = to_pptx(&odp).unwrap();
    let t_a = t.elapsed();
    let t = std::time::Instant::now();
    let b = from_pptx(&pptx).unwrap();
    let t_b = t.elapsed();
    let f = temporal("medir.pptx", &a.bytes);
    let t = std::time::Instant::now();
    let p = presentation::open(&f, &mut Fonts::default(), &mut |_| {}).unwrap();
    let t_open = t.elapsed();
    eprintln!("ODP {} KB -> PPTX {} KB en {:?}; PPTX {} KB -> ODP {} KB en {:?}; abrir el PPTX ({} diapositivas): {:?}", odp.len() / 1024, a.bytes.len() / 1024, t_a, pptx.len() / 1024, b.bytes.len() / 1024, t_b, p.pages.len(), t_open);
}

/// Rebuilds a zip changing the text of its XML parts.
pub(super) fn relayout(b: &[u8], f: &dyn Fn(&str, String) -> String) -> Vec<u8> {
    use std::io::{Read, Write};
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).unwrap();
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for i in 0..z.len() {
        let mut e = z.by_index(i).unwrap();
        let n = e.name().unwrap().to_string();
        let mut v = vec![];
        e.read_to_end(&mut v).unwrap();
        if n.ends_with(".xml") || n.ends_with(".rels") {
            v = f(&n, String::from_utf8(v).unwrap()).into_bytes();
        }
        w.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(&v).unwrap();
    }
    w.finish().unwrap().into_inner()
}

#[test]
fn broken_inputs_do_not_crash() {
    assert!(to_pptx(b"").is_err() && from_pptx(b"basura").is_err());
    let odps = [native_odp(), fixed("slides.odp")];
    let pptxs = [fixed("slides.pptx"), to_pptx(&native_odp()).unwrap().bytes];
    // Nonsensical numbers in every numeric attribute.
    let absurd_values = ["99999999999999cm", "-1e308cm", "NaN", "1e400", "-99999999999999999999", "0", "inf"];
    let num = regex_simple;
    for d in absurd_values {
        for b in &odps {
            let r = relayout(b, &|_, s| num(&s, d));
            let _ = to_pptx(&r);
        }
        for b in &pptxs {
            let r = relayout(b, &|_, s| num(&s, d));
            let _ = from_pptx(&r);
        }
    }
    // Truncations: each XML cut at several places.
    for k in 1..12 {
        let cut = |_: &str, s: String| {
            let mut c = s.len() * k / 12;
            while !s.is_char_boundary(c) {
                c -= 1;
            }
            s[..c].to_string()
        };
        for b in &odps {
            let _ = to_pptx(&relayout(b, &cut));
        }
        for b in &pptxs {
            let _ = from_pptx(&relayout(b, &cut));
        }
    }
    // References to parts that do not exist and relationships in a loop.
    let r = relayout(&pptxs[0], &|_, s| s.replace("slideLayout1.xml", "noexiste.xml").replace("../media/a.png", "../slides/slide1.xml"));
    let _ = from_pptx(&r);
    let r = relayout(&odps[0], &|_, s| s.replace("Pictures/p.png", "../../etc/passwd").replace("draw:master-page-name=\"Fondo\"", "draw:master-page-name=\"Nada\""));
    let _ = to_pptx(&r);
}

/// Found by the fuzzer: a group whose child offset or scale is absurd put its shapes at
/// coordinates that overflowed when the group's box was added up.
#[test]
fn absurd_group_transforms_do_not_overflow() {
    let shape = |id: u32, y: &str| format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"R\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"{y}\"/><a:ext cx=\"100\" cy=\"100\"/></a:xfrm><a:prstGeom prst=\"rect\"/></p:spPr></p:sp>");
    for (off, ext) in [("x=\"0\" y=\"-99999999999999999999999\"", "cx=\"100\" cy=\"100\""), ("x=\"99999999999999999999999\" y=\"0\"", "cx=\"100\" cy=\"100\""), ("x=\"0\" y=\"0\"", "cx=\"1e-300\" cy=\"1\"")] {
        let group = format!("<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"90\" name=\"G\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"100\" cy=\"100\"/><a:chOff {off}/><a:chExt {ext}/></a:xfrm></p:grpSpPr>{}{}</p:grpSp></p:spTree>", shape(91, "0"), shape(92, "9223372036854775807"));
        let b = relayout(&fixed("slides.pptx"), &|n, s| if n.ends_with("slide1.xml") { s.replace("</p:spTree>", &group) } else { s });
        assert!(from_pptx(&b).is_ok());
    }
    for t in ["scale(1e300)", "scale(-1e300 1e300) translate(1e300 1e300)", "rotate(1e300) scale(1e200)", "translate(NaN NaN)"] {
        let g = format!("<draw:g><draw:rect svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"1cm\" svg:height=\"1cm\" draw:transform=\"{t}\"/><draw:rect svg:x=\"2cm\" svg:y=\"2cm\" svg:width=\"1cm\" svg:height=\"1cm\"/></draw:g></draw:page>");
        let b = relayout(&native_odp(), &|n, s| if n == "content.xml" { s.replacen("</draw:page>", &g, 1) } else { s });
        assert!(to_pptx(&b).is_ok(), "{t}");
    }
}

/// Replaces every attribute value that starts with a digit or sign with `d`.
pub(super) fn regex_simple(s: &str, d: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("=\"") {
        o.push_str(&rest[..i + 2]);
        rest = &rest[i + 2..];
        let end = rest.find('"').unwrap_or(rest.len());
        let v = &rest[..end];
        if v.starts_with(|c: char| c.is_ascii_digit() || c == '-') && !v.contains(' ') {
            o.push_str(d);
        } else {
            o.push_str(v);
        }
        rest = &rest[end..];
    }
    o.push_str(rest);
    o
}

/// A chart goes from ODP to PowerPoint as a chart, with its workbook, and comes back.
#[test]
fn charts_round_trip() {
    let object = crate::chart::sample_object().replacen("<chart:plot-area ", "<chart:plot-area chart:distance=\"4.2cm\" ", 1);
    let page = r#"<draw:page draw:name="A" draw:master-page-name="Default"><draw:frame draw:name="Ventas" svg:x="2cm" svg:y="3cm" svg:width="10cm" svg:height="6cm"><draw:object xlink:href="./Object 1"/><draw:image xlink:href="./ObjectReplacements/Object 1"/><svg:desc>Resumen</svg:desc></draw:frame></draw:page>"#;
    let content = format!(
        r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink"><office:body><office:presentation>{page}</office:presentation></office:body></office:document-content>"#
    );
    let mut q = ooxml::Package::new(&[("mimetype", "application/vnd.oasis.opendocument.presentation"), ("content.xml", &content), ("Object 1/content.xml", &object), ("Object 1/styles.xml", crate::chart::SAMPLE_STYLES)]);
    let check = |b: &[u8]| {
        let r = super::to_pptx(b).unwrap();
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        let mut q = ooxml::Package::from_bytes(r.bytes.clone()).unwrap();
        let rels = q.relationships("ppt/slides/slide1.xml");
        let part = rels.values().find(|r| r.kind == "chart").unwrap().target.clone();
        let g = ooxml::chart::read(&q.xml(&part).unwrap(), &Default::default());
        crate::chart::check_sample(&g);
        // Its data, to be changed in PowerPoint.
        let book = q.relationships(&part).values().next().unwrap().target.clone();
        assert!(q.exists(&book), "{book}");
        let slide = q.xml("ppt/slides/slide1.xml").unwrap();
        let f = slide.find("graphicFrame").unwrap();
        let ext = f.path(&["xfrm", "ext"]).unwrap();
        assert!((ext.num::<f64>("cx").unwrap() - 3_600_000.).abs() < 400. && (ext.num::<f64>("cy").unwrap() - 2_160_000.).abs() < 400.);
        assert_eq!(f.find("cNvPr").and_then(|n| n.attr("descr")), Some("Resumen"));
        r.bytes
    };
    let pptx = check(&q.write().unwrap());
    let odp = super::from_pptx(&pptx).unwrap();
    assert!(odp.warnings.is_empty(), "{:?}", odp.warnings);
    check(&odp.bytes);
    // As it was, with what Office does not have.
    let mut q = ooxml::Package::from_bytes(odp.bytes.clone()).unwrap();
    let mut part = |n: &str| String::from_utf8(q.part(n).unwrap()).unwrap();
    assert_eq!((part("Chart 1/content.xml"), part("Chart 1/styles.xml")), (object, crate::chart::SAMPLE_STYLES.to_string()));
    assert!(part("META-INF/manifest.xml").contains("Chart 1/styles.xml"));
}

#[test]
fn fontwork_round_trip() {
    let odp = native_odp();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&odp)).unwrap();
    let mut content = String::new();
    std::io::Read::read_to_string(&mut z.by_name("content.xml").unwrap(), &mut content).unwrap();
    let fontwork = r#"<draw:custom-shape draw:style-name="gr1" svg:x="19cm" svg:y="3cm" svg:width="6cm" svg:height="3cm"><text:p>Arco</text:p><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:text-path="true" draw:text-path-mode="shape" draw:text-path-scale="shape" draw:type="fontwork-arch-up-curve" draw:modifiers="200"/></draw:custom-shape>"#;
    let at = content.find("<draw:custom-shape").unwrap();
    let end = content[at..].find("</draw:custom-shape>").unwrap() + at + "</draw:custom-shape>".len();
    content.replace_range(at..end, fontwork);
    let odp = relayout(&odp, &|n, x| if n == "content.xml" { content.clone() } else { x });
    // To PPTX: the warp in the body, the red fill and black line on the letters.
    let c = to_pptx(&odp).unwrap();
    let m = pptx_model(&c.bytes);
    let f = m.slides[1].shapes.iter().find(|s| s.text.as_ref().is_some_and(|t| t.warp.is_some())).expect("fontwork");
    let w = f.text.as_ref().unwrap().warp.as_ref().unwrap();
    assert_eq!((w.preset.as_str(), &w.adj[..]), ("textArchUp", &[("adj".to_string(), 12_000_000)][..]));
    assert_eq!(f.fill, Some(Fill::Solid(Color::from_rgb(0xff0000))));
    assert_eq!(f.line.as_ref().and_then(|l| l.color), Some(Color::from_rgb(0)));
    let p = open(&c.bytes, "fontwork.pptx");
    assert!(p.pages[1].text().contains("Arco"));
    // And back: fontwork again, with LibreOffice's type and units.
    let back = from_pptx(&c.bytes).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&back.bytes)).unwrap();
    let mut x = String::new();
    std::io::Read::read_to_string(&mut z.by_name("content.xml").unwrap(), &mut x).unwrap();
    assert!(x.contains("draw:text-path=\"true\"") && x.contains("draw:type=\"fontwork-arch-up-curve\"") && x.contains("draw:modifiers=\"200\""), "{x}");
    assert!(!x.contains("<draw:text-box><text:p>Arco"));
}

/// What the warp of OOXML does not say of a fontwork goes with it, and one of ours is told apart.
#[test]
fn a_fontwork_of_libreoffice_is_the_same_when_it_comes_back() {
    let of = |geometry: &str| {
        let shape = format!(r#"<draw:custom-shape svg:x="1cm" svg:y="3cm" svg:width="6cm" svg:height="3cm"><text:p>Arco</text:p><draw:enhanced-geometry draw:text-path="true" {geometry}/></draw:custom-shape>"#);
        let pptx = to_pptx(&draw_tests::odg("", "", "", &shape)).unwrap().bytes;
        let slide = draw_tests::part(&pptx, "ppt/slides/slide1.xml");
        (slide, draw_tests::part(&from_pptx_drawing(&pptx).unwrap().bytes, "content.xml"))
    };
    for g in [r#"draw:text-path-mode="shape" draw:text-path-scale="path" draw:text-path-same-letter-heights="true" draw:type="fontwork-arch-up-curve""#, r#"draw:text-path-mode="normal" draw:text-path-scale="shape" draw:text-path-same-letter-heights="false" draw:type="fontwork-arch-left-curve""#] {
        let (slide, back) = of(g);
        assert!(slide.contains(" warped=\"") && back.contains(g) && !back.contains("ro:own"), "{g}: {slide} {back}");
    }
    // Where the shape puts its text goes with it, for who draws it.
    let side = r#"<style:style style:name="s" style:family="graphic"><style:graphic-properties draw:textarea-horizontal-align="right"/></style:style>"#;
    let shape = r#"<draw:custom-shape draw:style-name="s" svg:width="6cm" svg:height="3cm"><text:p>Arco</text:p><draw:enhanced-geometry draw:text-path="true" draw:text-path-scale="shape" draw:type="fontwork-wave"/></draw:custom-shape>"#;
    let pptx = to_pptx(&draw_tests::odg("", "", side, shape)).unwrap().bytes;
    assert!(draw_tests::part(&pptx, "ppt/slides/slide1.xml").contains("warped=\"scale=shape;side=right\""));
    let (slide, back) = of(r#"draw:type="fontwork-arch-up-curve""#);
    assert!(!slide.contains(" warped=") && back.contains(" ro:own=\"true\"") && back.contains("text-path-scale=\"shape\""), "{back}");
    let (slide, back) = of(r#"draw:type="fontwork-arch-up-curve" draw:text-path-mode="path" draw:text-path-scale="shape" ro:own="true""#);
    assert!(!slide.contains(" warped=") && back.contains(" ro:own=\"true\""), "{slide} {back}");
}

/// Said by the slide and not by its letters: they came back dark over a dark background.
#[test]
fn letters_over_a_dark_background_stay_light() {
    let mut e = presentation::edit::Editor::blank();
    let v = e.draw(0, &mut render::Fonts::default()).unwrap().1;
    for s in &v {
        let zero = presentation::edit::BodyPos { p: 0, i: 0 };
        e.write(0, s.id, s.text.as_ref().unwrap().body, zero, zero, "claro", &[]).unwrap();
    }
    let colors = |b: &[u8]| {
        let mut e = presentation::edit::Editor::new(b.to_vec()).unwrap();
        e.draw(0, &mut render::Fonts::default()).unwrap().0.commands.iter().filter_map(|c| if let render::Command::Text { color, .. } = c { Some(*color) } else { None }).collect::<Vec<_>>()
    };
    e.set_backgrounds(&[0], presentation::edit::Background::Color(0x101010)).unwrap();
    let b = e.bytes().unwrap();
    let was = colors(&b);
    assert!(was.len() == 2 && was.iter().all(|c| c & 0xFFFFFF == 0xFFFFFF), "{was:x?}");
    assert_eq!(colors(&crate::slides::to_pptx(&from_pptx(&b).unwrap().bytes).unwrap().bytes), was);
}

/// The width of a line that is not painted: it came back black.
#[test]
fn a_line_without_paint_is_not_seen() {
    let mut e = presentation::edit::Editor::blank();
    let id = e.draw(0, &mut render::Fonts::default()).unwrap().1[0].id;
    e.set_line(0, &[id], Some(3.), None).unwrap();
    let p = pptx_model(&e.bytes().unwrap());
    assert!(p.slides[0].shapes[0].line.as_ref().is_none_or(|l| l.color.is_none()));
    // That of its layout, if it has one.
    let line = r#"<a:ln w="9525"><a:solidFill><a:srgbClr val="00FF00"/></a:solidFill></a:ln>"#;
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let layout = q.names().find(|n| n.ends_with("slidelayout1.xml")).unwrap().to_string();
    let x = String::from_utf8(q.part(&layout).unwrap()).unwrap();
    let at = x.find("</p:spPr>").unwrap();
    q.set(&layout, format!("{}{line}{}", &x[..at], &x[at..]).into_bytes());
    let l = pptx_model(&q.write().unwrap()).slides[0].shapes[0].line.clone().unwrap();
    assert_eq!((l.color.unwrap().rgb, l.width), (0x00FF00, 38_100));
}

/// In a layout without subtitle, its points have the margins of the body: they came back closer to their bullets.
#[test]
fn points_in_a_subtitle_keep_their_margins() {
    let (mut e, mut f) = (presentation::edit::Editor::blank(), render::Fonts::default());
    let s = e.draw(0, &mut f).unwrap().1.pop().unwrap();
    let zero = presentation::edit::BodyPos { p: 0, i: 0 };
    e.write(0, s.id, s.text.unwrap().body, zero, zero, "one\ntwo", &[]).unwrap();
    e.change_layouts(&[0], 4, &mut f).unwrap();
    let places = |b: &[u8]| {
        let mut e = presentation::edit::Editor::new(b.to_vec()).unwrap();
        e.draw(0, &mut Fonts::default()).unwrap().0.commands.iter().filter_map(|c| if let render::Command::Text { x, shape, .. } = c { Some((x.round(), shape.text.to_string())) } else { None }).collect::<Vec<_>>()
    };
    let b = e.bytes().unwrap();
    let was = places(&b);
    assert!(was.iter().any(|w| w.1.contains("two")), "{was:?}");
    assert_eq!(places(&crate::slides::to_pptx(&from_pptx(&b).unwrap().bytes).unwrap().bytes), was);
}

/// A centred title that is only told to be read from right to left goes on being centred.
#[test]
fn a_centred_title_from_right_to_left_stays_centred() {
    let (mut e, mut f) = (presentation::edit::Editor::blank(), render::Fonts::default());
    let s = e.draw(0, &mut f).unwrap().1.remove(0);
    let (body, zero) = (s.text.unwrap().body, presentation::edit::BodyPos { p: 0, i: 0 });
    e.write(0, s.id, body, zero, zero, "Title", &[]).unwrap();
    let at = |b: &[u8]| {
        let mut e = presentation::edit::Editor::new(b.to_vec()).unwrap();
        e.draw(0, &mut Fonts::default()).unwrap().0.commands.iter().find_map(|c| if let render::Command::Text { x, .. } = c { Some(x.round()) } else { None }).unwrap()
    };
    let was = at(&e.bytes().unwrap());
    e.paragraphs(0, s.id, body, 0, 0, presentation::edit::ParaFormat::Direction(true, 1), &[]).unwrap();
    let b = e.bytes().unwrap();
    assert_eq!((at(&b), at(&crate::slides::to_pptx(&from_pptx(&b).unwrap().bytes).unwrap().bytes)), (was, was));
}

/// A title that is an ellipse goes on being one: its text is wrapped inside it.
#[test]
fn a_placeholder_keeps_its_outline() {
    let (mut e, mut f) = (presentation::edit::Editor::blank(), render::Fonts::default());
    let s = e.draw(0, &mut f).unwrap().1.remove(0);
    for prst in ["ellipse", "roundRect"] {
        e.change_outline(0, &[s.id], prst).unwrap();
        let b = e.bytes().unwrap();
        let back = crate::slides::to_pptx(&from_pptx(&b).unwrap().bytes).unwrap().bytes;
        let xml = String::from_utf8(ooxml::Package::from_bytes(back).unwrap().part("ppt/slides/slide1.xml").unwrap()).unwrap();
        assert!(xml.contains(&format!("prst=\"{prst}\"")), "{xml}");
    }
}
