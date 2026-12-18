//! Drop caps, hyphenation, line numbers, columns of their own width and fixed dates through ODT.
use super::pruebas::{bien_formado, odt};
use super::*;
use documento::edicion::{DropCapSettings, Editor, FieldKind};
use documento::typography::{LineNumbers, LineRestart};
use documento::{Bloque, Cont, Documento};

fn open(b: &[u8]) -> Documento {
    Documento::de_paquete(&mut ooxml::Paquete::de_bytes(b.to_vec()).unwrap()).unwrap()
}
fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Paquete::de_bytes(b.to_vec()).unwrap().parte(n).unwrap().to_vec()).unwrap()
}
fn paragraphs(d: &Documento) -> Vec<&documento::Parrafo> {
    d.secciones.iter().flat_map(|s| s.bloques.iter()).filter_map(|b| if let Bloque::Parrafo(p) = b { Some(p) } else { None }).collect()
}

#[test]
fn word_features_survive_odt() {
    let mut e = Editor::en_blanco();
    let s = (e.inicio(), e.inicio());
    let s = e.escribir(s, "Erase una vez un rey", &[]).unwrap();
    let s = e.partir(s).unwrap();
    let s = e.escribir(s, "Sin guiones", &[]).unwrap();
    e.set_paragraph_hyphenation(s, false).unwrap();
    e.set_paragraph_line_numbers(s, false).unwrap();
    let s = e.insert_field(s, FieldKind::Time, 1, 1).unwrap();
    let first = (e.inicio(), e.inicio());
    e.set_drop_cap(first, Some(DropCapSettings { lines: 3, letters: 1, distance: 4. })).unwrap();
    e.set_hyphenation(s, true).unwrap();
    e.set_line_numbers(s, Some(LineNumbers { count_by: 5, start: 1, distance: 0., restart: LineRestart::Page })).unwrap();
    let docx = e.bytes().unwrap();
    let o = de_docx(&docx).unwrap();
    bien_formado(&o.bytes);
    let c = part(&o.bytes, "content.xml");
    let st = part(&o.bytes, "styles.xml");
    assert!(c.contains("<style:drop-cap style:lines=\"3\" style:length=\"1\" style:distance=\"4pt\"/>"), "{c}");
    assert!(c.contains("fo:hyphenate=\"false\"") && c.contains("text:number-lines=\"false\"") && c.contains("<text:time"), "{c}");
    assert!(st.contains("fo:hyphenate=\"true\"") && st.contains("text:increment=\"5\""), "{st}");
    // The ODT has one paragraph with the letter in it.
    assert!(c.contains(">Erase una vez un rey<"), "{c}");
    let back = a_docx(&o.bytes).unwrap().bytes;
    let d = open(&back);
    assert!(d.hyphenation);
    assert_eq!(d.secciones[0].line_numbers.map(|l| l.count_by), Some(5));
    let p = paragraphs(&d);
    assert_eq!(p.iter().map(|p| p.texto()).collect::<Vec<_>>(), ["E", "rase una vez un rey", "Sin guiones"]);
    assert_eq!(p[0].prop.drop_cap.map(|d| (d.lines, d.distance)), Some((3, 4.)));
    assert!(p[2].prop.no_hyphenation && p[2].prop.no_line_numbers && !p[1].prop.no_hyphenation);
    assert!(p[2].trozos.iter().any(|t| matches!(&t.cont, Cont::Field(f) if matches!(f.kind, documento::fields::LiveField::Date { time: true, .. }))));
}

#[test]
fn libreoffice_features_reach_word() {
    let estilos = "<text:linenumbering-configuration text:number-lines=\"true\" text:offset=\"0.5cm\" style:num-format=\"1\" text:number-position=\"left\" text:increment=\"1\" text:restart-on-page=\"true\"/>";
    let autos = "<style:style style:name=\"P1\" style:family=\"paragraph\" style:parent-style-name=\"Standard\"><style:paragraph-properties><style:drop-cap style:lines=\"2\" style:length=\"word\" style:distance=\"0.2cm\"/></style:paragraph-properties><style:text-properties fo:hyphenate=\"true\"/></style:style>";
    let cuerpo = "<text:p text:style-name=\"P1\">Hola mundo</text:p><text:p>Hoy es <text:date text:fixed=\"true\">1/1/2000</text:date> y <text:date>2/2/2002</text:date></text:p>";
    let maestras = "<style:master-page style:name=\"Standard\" style:page-layout-name=\"pm1\"/>";
    let b = odt(estilos, autos, cuerpo, maestras);
    let x = a_docx(&b).unwrap().bytes;
    let doc = part(&x, "word/document.xml");
    assert!(doc.contains("w:dropCap=\"drop\"") && doc.contains("<w:lnNumType w:countBy=\"1\" w:distance=\"283\" w:restart=\"newPage\"/>"), "{doc}");
    assert!(part(&x, "word/settings.xml").contains("<w:autoHyphenation/>"));
    let d = open(&x);
    let p = paragraphs(&d);
    assert_eq!(p[0].texto(), "Hola");
    assert_eq!(p[1].texto(), " mundo");
    // The fixed date stays as it was written; the other one is a live field.
    assert!(p[2].texto().contains("1/1/2000"));
    assert!(p[2].trozos.iter().any(|t| matches!(t.cont, Cont::Field(_))));
    // Hyphenation is only where LibreOffice had it.
    assert!(!p[1].prop.no_hyphenation && p[2].prop.no_hyphenation);
}

#[test]
fn columns_of_their_own_width() {
    let estilos = "";
    let b = odt(estilos, "", "<text:p>Uno</text:p>", "<style:master-page style:name=\"Standard\" style:page-layout-name=\"pmc\"/>");
    // The page layout with columns goes into styles.xml.
    let mut q = ooxml::Paquete::de_bytes(b).unwrap();
    let st = String::from_utf8(q.parte("styles.xml").unwrap().to_vec()).unwrap();
    let st = st.replace(
        "<style:page-layout style:name=\"pm2\">",
        "<style:page-layout style:name=\"pmc\"><style:page-layout-properties fo:page-width=\"21cm\" fo:page-height=\"29.7cm\" fo:margin-top=\"2cm\" fo:margin-bottom=\"2cm\" fo:margin-left=\"2cm\" fo:margin-right=\"2cm\"><style:columns fo:column-count=\"2\" fo:column-gap=\"1cm\"><style:column style:rel-width=\"2*\" fo:start-indent=\"0cm\" fo:end-indent=\"0.5cm\"/><style:column style:rel-width=\"1*\" fo:start-indent=\"0.5cm\" fo:end-indent=\"0cm\"/></style:columns></style:page-layout-properties></style:page-layout><style:page-layout style:name=\"pm2\">",
    );
    q.poner("styles.xml", st.into_bytes());
    let b = q.escribir().unwrap();
    let x = a_docx(&b).unwrap().bytes;
    let d = open(&x);
    let w = &d.secciones[0].column_widths;
    assert_eq!(w.len(), 2, "{}", part(&x, "word/document.xml"));
    // 17 cm of text: 2/3 and 1/3 of it, minus half the gap each.
    let cm = 72. / 2.54;
    assert!((w[0].0 - (17. * 2. / 3. - 0.5) * cm).abs() < 1. && (w[1].0 - (17. / 3. - 0.5) * cm).abs() < 1., "{w:?}");
    assert!((w[0].1 - cm).abs() < 0.5, "{w:?}");
    // And back to ODT with the same widths.
    let o = de_docx(&x).unwrap();
    let st = part(&o.bytes, "styles.xml");
    assert!(st.contains("<style:column style:rel-width="), "{st}");
    let again = open(&a_docx(&o.bytes).unwrap().bytes);
    let v = &again.secciones[0].column_widths;
    assert!(v.len() == 2 && (v[0].0 - w[0].0).abs() < 1. && (v[1].0 - w[1].0).abs() < 1., "{v:?} {w:?}");
}

#[test]
fn picture_watermark_through_odt() {
    // A 1x1 PNG.
    const PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15,
        0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00,
        0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let mut e = Editor::en_blanco();
    let s = (e.inicio(), e.inicio());
    let s = e.escribir(s, "Texto", &[]).unwrap();
    e.set_picture_watermark(s, Some(documento::edicion::PictureWatermark { bytes: PNG.to_vec(), ext: "png", width: 100, height: 50, washout: true })).unwrap();
    let o = de_docx(&e.bytes().unwrap()).unwrap();
    bien_formado(&o.bytes);
    let st = part(&o.bytes, "styles.xml");
    assert!(st.contains("draw:color-mode=\"watermark\"") && st.contains("style:run-through=\"background\""), "{st}");
    let d = open(&a_docx(&o.bytes).unwrap().bytes);
    let mut found = None;
    for z in d.secciones[0].cabeceras.iter().flatten() {
        documento::parrafos(z, &mut |p| {
            for t in &p.trozos {
                if let Cont::Objeto(o) = &t.cont {
                    found = Some((matches!(o.dibujo, documento::Dibujo::Washout(_)), o.ancla.as_ref().is_some_and(|a| a.detras), o.ancho));
                }
            }
        });
    }
    let (washed, behind, w) = found.expect("picture");
    assert!(washed && behind && w > 300., "{found:?}");
}
