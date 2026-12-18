//! Pruebas de ODT ↔ DOCX con documentos hechos aquí.
use super::*;
use documento::{Bloque as B, Cont, Documento};

const ESP: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0""#;

/// PNG de 1×1.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

pub fn odt(estilos: &str, autos: &str, cuerpo: &str, maestras: &str) -> Vec<u8> {
    let contenido = format!(r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content {ESP} office:version="1.3"><office:font-face-decls><style:font-face style:name="Liberation Serif" svg:font-family="'Liberation Serif'"/></office:font-face-decls><office:automatic-styles>{autos}</office:automatic-styles><office:body><office:text>{cuerpo}</office:text></office:body></office:document-content>"#);
    let est = format!(r#"<?xml version="1.0" encoding="UTF-8"?><office:document-styles {ESP} office:version="1.3"><office:styles><style:default-style style:family="paragraph"><style:paragraph-properties style:tab-stop-distance="1.25cm"/><style:text-properties style:font-name="Liberation Serif" fo:font-size="12pt"/></style:default-style><style:style style:name="Standard" style:family="paragraph"/><style:style style:name="Heading_20_1" style:display-name="Heading 1" style:family="paragraph" style:parent-style-name="Standard" style:default-outline-level="1"><style:text-properties fo:font-size="130%" fo:font-weight="bold"/></style:style><style:style style:name="Enfasis" style:family="text"><style:text-properties fo:font-style="italic"/></style:style>{estilos}</office:styles><office:automatic-styles><style:page-layout style:name="pm1"><style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm" style:print-orientation="portrait" fo:margin-top="2cm" fo:margin-bottom="2cm" fo:margin-left="2cm" fo:margin-right="2cm"/><style:header-style><style:header-footer-properties fo:min-height="0cm" fo:margin-bottom="0.5cm"/></style:header-style></style:page-layout><style:page-layout style:name="pm2"><style:page-layout-properties fo:page-width="29.7cm" fo:page-height="21cm" style:print-orientation="landscape" fo:margin-top="1cm" fo:margin-bottom="1cm" fo:margin-left="1cm" fo:margin-right="1cm"/></style:page-layout></office:automatic-styles><office:master-styles>{maestras}</office:master-styles></office:document-styles>"#);
    let mut q = ooxml::Paquete::nuevo(&[]);
    q.poner("mimetype", b"application/vnd.oasis.opendocument.text".to_vec());
    q.poner("content.xml", contenido.into_bytes());
    q.poner("styles.xml", est.into_bytes());
    q.poner("meta.xml", format!(r#"<office:document-meta {ESP}><office:meta><dc:title>Prueba</dc:title></office:meta></office:document-meta>"#).into_bytes());
    q.poner("Pictures/a.png", PNG.to_vec());
    q.escribir().unwrap()
}

const MAESTRAS: &str = r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p>Cabecera <text:page-number text:select-page="current">1</text:page-number> de <text:page-count>3</text:page-count></text:p></style:header></style:master-page><style:master-page style:name="Apaisada" style:page-layout-name="pm2"/>"#;

fn rico() -> Vec<u8> {
    let autos = r##"<style:style style:name="P1" style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties fo:text-align="center" fo:margin-left="1cm" fo:text-indent="-0.5cm" fo:line-height="150%"><style:tab-stops><style:tab-stop style:position="2cm" style:type="right" style:leader-text="."/></style:tab-stops></style:paragraph-properties></style:style>
<style:style style:name="P2" style:family="paragraph" style:parent-style-name="Standard" style:master-page-name="Apaisada"><style:paragraph-properties style:page-number="5"/></style:style>
<style:style style:name="T1" style:family="text"><style:text-properties fo:font-weight="bold" fo:color="#ff0000" style:text-underline-style="solid" style:text-underline-width="auto"/></style:style>
<style:style style:name="T2" style:family="text"><style:text-properties style:text-position="super 58%" fo:background-color="#ffff00" style:text-line-through-style="solid" fo:font-size="8pt"/></style:style>
<style:style style:name="Tabla1.A1" style:family="table-cell"><style:table-cell-properties fo:background-color="#cccccc" fo:border="0.5pt solid #000000" style:vertical-align="middle"/></style:style>
<style:style style:name="Tabla1.A" style:family="table-column"><style:table-column-properties style:column-width="4cm"/></style:style>
<style:style style:name="fr1" style:family="graphic"><style:graphic-properties style:wrap="parallel" style:horizontal-pos="center" style:horizontal-rel="paragraph" style:vertical-pos="from-top" style:vertical-rel="paragraph"/></style:style>
<text:list-style style:name="L1"><text:list-level-style-number text:level="1" style:num-suffix="." style:num-format="1"><style:list-level-properties text:list-level-position-and-space-mode="label-alignment"><style:list-level-label-alignment text:label-followed-by="listtab" text:list-tab-stop-position="1.27cm" fo:text-indent="-0.635cm" fo:margin-left="1.27cm"/></style:list-level-properties></text:list-level-style-number><text:list-level-style-bullet text:level="2" text:bullet-char="◦"><style:list-level-properties text:list-level-position-and-space-mode="label-alignment"><style:list-level-label-alignment text:label-followed-by="listtab" fo:text-indent="-0.635cm" fo:margin-left="1.905cm"/></style:list-level-properties></text:list-level-style-bullet></text:list-style>"##;
    let cuerpo = r#"<text:h text:style-name="Heading_20_1" text:outline-level="1">Título <text:span text:style-name="Enfasis">uno</text:span></text:h>
<text:p text:style-name="P1">Hola   <text:span text:style-name="T1">negrita roja</text:span> y<text:s text:c="2"/>más<text:tab/>tab<text:line-break/>línea <text:span text:style-name="T2">sup</text:span><text:note text:id="n1" text:note-class="footnote"><text:note-citation>1</text:note-citation><text:note-body><text:p>Nota al pie</text:p></text:note-body></text:note></text:p>
<text:p>Enlace a <text:a xlink:type="simple" xlink:href="https://ejemplo.org/">la web</text:a> y <text:bookmark-start text:name="m1"/>marca<text:bookmark-end text:name="m1"/>.<office:annotation><dc:creator>Ana</dc:creator><dc:date>2026-01-02T03:04:05</dc:date><text:p>Comentario</text:p></office:annotation></text:p>
<text:list text:style-name="L1"><text:list-item><text:p>uno</text:p><text:list><text:list-item><text:p>uno.a</text:p></text:list-item></text:list></text:list-item><text:list-item><text:p>dos</text:p></text:list-item></text:list>
<text:p>entre listas</text:p>
<text:list text:style-name="L1" text:continue-numbering="true"><text:list-item><text:p>tres</text:p></text:list-item></text:list>
<text:list text:style-name="L1"><text:list-item><text:p>otra vez uno</text:p></text:list-item></text:list>
<table:table table:name="Tabla1"><table:table-column table:style-name="Tabla1.A" table:number-columns-repeated="3"/><table:table-header-rows><table:table-row><table:table-cell table:style-name="Tabla1.A1" table:number-columns-spanned="2"><text:p>cab</text:p></table:table-cell><table:covered-table-cell/><table:table-cell><text:p>c3</text:p></table:table-cell></table:table-row></table:table-header-rows><table:table-row><table:table-cell table:number-rows-spanned="2"><text:p>alta</text:p></table:table-cell><table:table-cell><text:p>b2</text:p></table:table-cell><table:table-cell><text:p>b3</text:p></table:table-cell></table:table-row><table:table-row><table:covered-table-cell/><table:table-cell><text:p>c2</text:p></table:table-cell><table:table-cell><text:p>c3b</text:p></table:table-cell></table:table-row></table:table>
<text:p>Imagen <draw:frame draw:style-name="fr1" text:anchor-type="as-char" svg:width="2cm" svg:height="1cm"><draw:image xlink:href="Pictures/a.png"/></draw:frame> y anclada <draw:frame draw:style-name="fr1" text:anchor-type="paragraph" svg:width="3cm" svg:height="3cm" svg:y="0.5cm"><draw:image xlink:href="Pictures/a.png"/></draw:frame></text:p>
<text:p>Cuadro <draw:frame text:anchor-type="as-char" svg:width="4cm"><draw:text-box fo:min-height="1cm"><text:p>dentro del cuadro</text:p></draw:text-box></draw:frame></text:p>
<text:p text:style-name="P2">Página apaisada</text:p>
<text:section text:style-name="S1" text:name="Sección1"><text:p>en columnas</text:p></text:section>"#;
    let autos = format!(r##"{autos}<style:style style:name="S1" style:family="section"><style:section-properties><style:columns fo:column-count="2" fo:column-gap="0.5cm"/></style:section-properties></style:style>"##);
    odt("", &autos, cuerpo, MAESTRAS)
}

/// Cada parte XML se lee y ningún elemento repite atributo.
pub fn bien_formado(b: &[u8]) {
    let mut q = ooxml::Paquete::de_bytes(b.to_vec()).unwrap();
    let nombres: Vec<String> = q.nombres().map(String::from).collect();
    for n in nombres.iter().filter(|n| n.ends_with(".xml") || n.ends_with(".rels")) {
        let x = q.parte(n).unwrap();
        let e = dom::leer(&x).unwrap_or_else(|e| panic!("{n}: {e}"));
        fn mirar(e: &dom::E, n: &str) {
            let mut vistos = std::collections::HashSet::new();
            for (k, _) in &e.a {
                assert!(vistos.insert(k), "{n}: <{}> repite {k}", e.n);
            }
            e.elems().for_each(|x| mirar(x, n));
        }
        mirar(&e, n);
    }
}

fn textos_doc(d: &Documento) -> Vec<String> {
    let mut v = vec![];
    for s in &d.secciones {
        documento::parrafos(&s.bloques, &mut |p| v.push(p.texto()));
    }
    v
}
fn abrir_docx(b: &[u8]) -> Documento {
    let mut q = ooxml::Paquete::de_bytes(b.to_vec()).unwrap();
    let parte = q.principal().unwrap();
    let n = q.xml(&parte).unwrap();
    Documento::leer(&mut q, &parte, &n, &mut Default::default()).unwrap()
}

#[test]
fn odt_a_docx_lo_habitual() {
    let c = a_docx(&rico()).unwrap();
    let d = abrir_docx(&c.bytes);
    let t = textos_doc(&d);
    assert!(t.contains(&"Título uno".to_string()), "{t:?}");
    assert!(t.iter().any(|x| x == "Hola negrita roja y  más\ttab\nlínea sup"), "{t:?}");
    for s in ["uno", "uno.a", "dos", "tres", "otra vez uno", "cab", "alta", "c3b", "Página apaisada", "en columnas", "dentro del cuadro"] {
        assert!(t.iter().any(|x| x == s), "falta {s}: {t:?}");
    }
    // Dos páginas distintas y una sección en columnas.
    assert!(d.secciones.len() >= 3, "{}", d.secciones.len());
    let s0 = &d.secciones[0];
    assert!((s0.ancho - 595.3).abs() < 1., "{}", s0.ancho);
    assert!(s0.cabeceras.iter().any(|c| c.is_some()), "con encabezado");
    let ap = d.secciones.iter().find(|s| s.ancho > s.alto).expect("apaisada");
    assert_eq!(ap.num_inicial, Some(5));
    assert!(d.secciones.iter().any(|s| s.columnas == 2));
    assert_eq!(d.notas.len(), 1);
    // Formato de carácter.
    let mut negrita = false;
    let mut sup = false;
    let mut enlace = false;
    for s in &d.secciones {
        documento::parrafos(&s.bloques, &mut |p| {
            for x in &p.trozos {
                if let Cont::Texto(t) = &x.cont {
                    if t.contains("negrita roja") {
                        negrita = x.prop.negrita && x.prop.subrayado.is_some() && x.prop.color.is_some();
                    }
                    if t == "sup" {
                        sup = x.prop.posicion > 0 && x.prop.tachado && x.prop.fondo.is_some();
                    }
                    if t == "la web" {
                        enlace = x.prop.enlace.as_deref() == Some("https://ejemplo.org/");
                    }
                }
            }
        });
    }
    assert!(negrita && sup && enlace, "{negrita} {sup} {enlace}");
    // Listas: numeración que sigue y que vuelve a empezar.
    let mut marcas = vec![];
    for s in &d.secciones {
        documento::parrafos(&s.bloques, &mut |p| {
            if let Some(m) = &p.marca {
                marcas.push((p.texto(), m.texto.clone()));
            }
        });
    }
    let m = |t: &str| marcas.iter().find(|x| x.0 == t).map(|x| x.1.clone()).unwrap_or_default();
    assert_eq!((m("uno"), m("dos"), m("tres"), m("otra vez uno")), ("1.".into(), "2.".into(), "3.".into(), "1.".into()), "{marcas:?}");
    assert_eq!(m("uno.a"), "◦");
    // Tabla con combinadas y cabecera.
    let tabla = d.secciones.iter().flat_map(|s| &s.bloques).find_map(|b| if let B::Tabla(t) = b { Some(t) } else { None }).unwrap();
    assert_eq!(tabla.filas.len(), 3);
    assert!(tabla.filas[0].cabecera);
    assert_eq!(tabla.filas[0].celdas[0].columnas, 2);
    assert!(tabla.filas[0].celdas[0].fondo.is_some());
    assert_eq!(tabla.rejilla.len(), 3);
    assert!((tabla.rejilla[0] - 113.4).abs() < 1.);
    // Imágenes: una en línea y otra anclada.
    let mut objetos = vec![];
    for s in &d.secciones {
        documento::parrafos(&s.bloques, &mut |p| {
            for x in &p.trozos {
                if let Cont::Objeto(o) = &x.cont {
                    objetos.push(o.ancla.is_some());
                }
            }
        });
    }
    assert!(objetos.contains(&true) && objetos.contains(&false), "{objetos:?}");
}

#[test]
fn ida_y_vuelta_odt_docx_odt() {
    let original = odt_leer::leer(&rico()).unwrap();
    let docx = a_docx(&rico()).unwrap().bytes;
    bien_formado(&docx);
    let odt2 = de_docx(&docx).unwrap().bytes;
    bien_formado(&odt2);
    let vuelta = odt_leer::leer(&odt2).unwrap();
    assert_eq!(original.textos(), vuelta.textos());
    // Y otra vez: estable.
    let docx2 = a_docx(&odt2).unwrap().bytes;
    let d = abrir_docx(&docx2);
    assert_eq!(textos_doc(&d), textos_doc(&abrir_docx(&docx)));
    // El formato básico sobrevive.
    let busca = |doc: &modelo::Doc, que: &str| -> Option<modelo::PropC> {
        let mut r = None;
        for s in &doc.secciones {
            for b in &s.bloques {
                if let modelo::Bloque::P(p) = b {
                    for i in &p.ins {
                        if let modelo::Ins::Texto { t, pc, .. } = i {
                            if t.contains(que) {
                                r = Some(pc.clone());
                            }
                        }
                    }
                }
            }
        }
        r
    };
    let a = busca(&original, "negrita roja").unwrap();
    let b = busca(&vuelta, "negrita roja").unwrap();
    assert_eq!((a.negrita, a.color.clone(), a.subrayado), (b.negrita, b.color.clone(), b.subrayado));
    assert_eq!(vuelta.secciones.len(), original.secciones.len());
    assert_eq!(vuelta.comentarios.len(), 1);
    assert_eq!(vuelta.medios.len(), 1);
}

#[test]
fn docx_a_odt_y_vuelta() {
    // Un documento de Word hecho por el editor propio.
    let mut e = documento::edicion::Editor::en_blanco();
    let s = e.inicio();
    let s = e.escribir((s, s), "Primero  con dos espacios\tY tab", &[]).unwrap();
    let _ = s;
    let docx = e.bytes().unwrap();
    let odt = de_docx(&docx).unwrap();
    assert_eq!(odf_tipo(&odt.bytes), Some(crate::Tipo::Texto));
    let vuelta = a_docx(&odt.bytes).unwrap();
    assert_eq!(textos_doc(&abrir_docx(&vuelta.bytes)), textos_doc(&abrir_docx(&docx)));
}
fn odf_tipo(b: &[u8]) -> Option<crate::Tipo> {
    crate::tipo(b)
}

#[test]
fn espacios_como_los_lee_odf() {
    let mut p = modelo::Parrafo::default();
    p.ins.push(modelo::Ins::Texto { t: "  a  b ".into(), estilo: None, pc: Default::default() });
    p.ins.push(modelo::Ins::Texto { t: " c".into(), estilo: None, pc: modelo::PropC { negrita: Some(true), ..Default::default() } });
    let mut d = modelo::Doc::default();
    d.secciones.push(modelo::Seccion { bloques: vec![modelo::Bloque::P(p)], ..Default::default() });
    let b = odt_escribir::escribir(&d).unwrap();
    let v = odt_leer::leer(&b).unwrap();
    assert_eq!(v.textos(), vec!["  a  b  c".to_string()]);
}

#[test]
fn saltos_de_pagina_entre_parrafos() {
    let mut d = modelo::Doc::default();
    let t = |s: &str| modelo::Ins::Texto { t: s.into(), estilo: None, pc: Default::default() };
    let p = modelo::Parrafo { ins: vec![t("a"), modelo::Ins::Salto(modelo::Salto::Pagina), t("b")], ..Default::default() };
    let q = modelo::Parrafo { ins: vec![modelo::Ins::Salto(modelo::Salto::Pagina)], ..Default::default() };
    let r = modelo::Parrafo { ins: vec![t("c")], ..Default::default() };
    d.secciones.push(modelo::Seccion { bloques: vec![modelo::Bloque::P(p), modelo::Bloque::P(q), modelo::Bloque::P(r)], ..Default::default() });
    let b = odt_escribir::escribir(&d).unwrap();
    let v = odt_leer::leer(&b).unwrap();
    assert_eq!(v.textos(), d.textos());
    let saltos: Vec<bool> = v.secciones[0].bloques.iter().map(|b| matches!(b, modelo::Bloque::P(p) if p.pp.salto_antes == Some(true))).collect();
    assert_eq!(saltos, vec![false, true, false, true]);
}

#[test]
fn entradas_rotas_no_tumban() {
    for b in [&b""[..], b"PK\x03\x04", b"<office:document", b"<?xml version='1.0'?><x/>"] {
        assert!(a_docx(b).is_err());
        assert!(de_docx(b).is_err());
    }
    // Profundidad excesiva y repeticiones enormes.
    let hondo = format!("<text:p>{}x{}</text:p>", "<text:span>".repeat(300), "</text:span>".repeat(300));
    assert!(a_docx(&odt("", "", &hondo, MAESTRAS)).is_err());
    let enorme = r#"<table:table><table:table-column table:number-columns-repeated="1000000000"/><table:table-row table:number-rows-repeated="1000000000"><table:table-cell table:number-columns-repeated="1000000000"/></table:table-row></table:table>"#;
    let c = a_docx(&odt("", "", enorme, MAESTRAS));
    assert!(c.is_ok());
    // Cortes en cualquier punto del archivo.
    let bueno = rico();
    for n in (0..bueno.len()).step_by(997) {
        let _ = a_docx(&bueno[..n]);
    }
}

#[test]
fn odt_plano() {
    let fodt = format!(r#"<?xml version="1.0" encoding="UTF-8"?><office:document {ESP} office:version="1.3" office:mimetype="application/vnd.oasis.opendocument.text"><office:styles><style:style style:name="Standard" style:family="paragraph"/></office:styles><office:automatic-styles><style:style style:name="T1" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style></office:automatic-styles><office:body><office:text><text:p>plano <text:span text:style-name="T1">negrita</text:span><draw:frame text:anchor-type="as-char" svg:width="1cm" svg:height="1cm"><draw:image><office:binary-data>iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==</office:binary-data></draw:image></draw:frame></text:p></office:text></office:body></office:document>"#);
    let c = a_docx(fodt.as_bytes()).unwrap();
    let d = abrir_docx(&c.bytes);
    assert_eq!(textos_doc(&d), vec!["plano negrita"]);
    let m = odt_leer::leer(fodt.as_bytes()).unwrap();
    assert_eq!(m.medios.len(), 1);
    assert!(m.medios[0].1.starts_with(b"\x89PNG"));
}

#[test]
fn tabulaciones_desde_el_margen() {
    let o = rico();
    let docx = a_docx(&o).unwrap().bytes;
    let tab = |d: &modelo::Doc| -> Vec<f32> {
        d.secciones.iter().flat_map(|s| &s.bloques).filter_map(|b| if let modelo::Bloque::P(p) = b { p.pp.tabs.clone() } else { None }).flatten().map(|t| t.pos).collect()
    };
    let a = tab(&odt_leer::leer(&o).unwrap());
    // 2 cm de tabulación más 1 cm de sangría del párrafo.
    assert!(a.iter().any(|p| (p - 85.04).abs() < 0.1), "{a:?}");
    let vuelta = odt_leer::leer(&de_docx(&docx).unwrap().bytes).unwrap();
    let b = tab(&vuelta);
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(&b) {
        assert!((x - y).abs() < 0.1, "{a:?} {b:?}");
    }
}

#[test]
fn textos_iguales_en_la_vuelta() {
    let docx = a_docx(&rico()).unwrap().bytes;
    let d = docx_leer::leer(&docx).unwrap();
    let b = odt_escribir::escribir(&d).unwrap();
    let v = odt_leer::leer(&b).unwrap();
    let (a, c) = (d.textos(), v.textos());
    for i in 0..a.len().max(c.len()) {
        if a.get(i) != c.get(i) {
            panic!("{i}: {:?} != {:?}\n{:?}\n{:?}", a.get(i), c.get(i), a, c);
        }
    }
}

#[test]
fn campo_tras_texto_igual() {
    // Como escribe LibreOffice los números de página en DOCX.
    let pie = r#"<w:p><w:r><w:t xml:space="preserve">Página </w:t></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#;
    let mut e = documento::edicion::Editor::en_blanco();
    let _ = e.inicio();
    let docx = e.bytes().unwrap();
    let mut q = ooxml::Paquete::de_bytes(docx).unwrap();
    let x = String::from_utf8(q.parte("word/document.xml").unwrap()).unwrap();
    let i = x.find("<w:body>").unwrap() + 8;
    let x = format!("{}{pie}{}", &x[..i], &x[i..]);
    q.poner("word/document.xml", x.into_bytes());
    let d = docx_leer::leer(&q.escribir().unwrap()).unwrap();
    let modelo::Bloque::P(p) = &d.secciones[0].bloques[0] else { panic!() };
    assert!(matches!(&p.ins[..], [modelo::Ins::Texto { t, .. }, modelo::Ins::Campo { campo: modelo::Campo::Pagina, .. }] if t == "Página "), "{:?}", p.ins.len());
}

#[test]
fn avisa_de_las_macros() {
    let mut q = ooxml::Paquete::de_bytes(odt("", "", "<text:p>x</text:p>", MAESTRAS)).unwrap();
    q.poner("Basic/Standard/M.xml", b"<x/>".to_vec());
    let c = a_docx(&q.escribir().unwrap()).unwrap();
    assert!(c.avisos.iter().any(|a| a.contains("macros")), "{:?}", c.avisos);
}
