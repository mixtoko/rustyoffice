//! ODG (drawing) and flat ODF: reading, writing and round trip, with files built in code.
use super::modelo::*;
use super::pruebas::{abrir, fijo, modelo_pptx, odp_nativo, regex_simple, retocar};
use super::*;
use std::io::{Read, Write};

const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:smil="urn:oasis:names:tc:opendocument:xmlns:smil-compatible:1.0" office:version="1.3""#;
const CAB: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>";
/// 1x1 pixel PNG.
const PNG64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==";

const COMUNES: &str = r##"<draw:marker draw:name="Arrow" svg:viewBox="0 0 20 30" svg:d="M10 0l-10 30h20z"/>
<draw:stroke-dash draw:name="Raya" draw:style="rect" draw:dots1="1" draw:dots1-length="0.6cm" draw:distance="0.3cm"/>
<style:style style:name="standard" style:family="graphic"><style:graphic-properties draw:stroke="none" draw:fill="none"/></style:style>"##;

fn auto_pagina(ancho: &str, alto: &str) -> String {
    let n = |s: &str| s.trim_end_matches("cm").parse::<f64>().unwrap();
    let o = if n(ancho) >= n(alto) { "landscape" } else { "portrait" };
    format!(r#"<style:page-layout style:name="PM1"><style:page-layout-properties fo:margin-top="0cm" fo:margin-left="0cm" fo:page-width="{ancho}" fo:page-height="{alto}" style:print-orientation="{o}"/></style:page-layout>"#)
}

const MAESTRAS: &str = r##"<style:master-page style:name="Maestra" style:page-layout-name="PM1"><draw:rect draw:name="Marca" draw:style-name="gr2" svg:x="0cm" svg:y="0cm" svg:width="1cm" svg:height="1cm"/></style:master-page>"##;

const AUTO_CONT: &str = r##"<style:style style:name="gr1" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:fill="solid" draw:fill-color="#ff0000" draw:stroke="solid" svg:stroke-color="#000000" svg:stroke-width="0.1cm"/></style:style>
<style:style style:name="gr2" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:fill="solid" draw:fill-color="#0000ff" draw:stroke="none"/></style:style>
<style:style style:name="gr3" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:stroke="dash" draw:stroke-dash="Raya" svg:stroke-color="#008000" svg:stroke-width="0.2cm" draw:marker-start="Arrow" draw:marker-start-width="0.5cm" draw:marker-end="Arrow" draw:marker-end-width="0.5cm"/></style:style>
<style:style style:name="gr4" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:stroke="solid" svg:stroke-color="#800000" svg:stroke-width="0.1cm" draw:marker-end="Arrow" draw:marker-end-width="0.3cm"/></style:style>
<style:style style:name="gr5" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:fill="none" draw:stroke="solid" svg:stroke-color="#000000" svg:stroke-width="0.05cm"/></style:style>"##;

/// Pages of a drawing; `imagen` is what follows `<draw:image` up to its end.
fn paginas(imagen: &str) -> String {
    format!(
        r##"<draw:page draw:name="Uno" draw:master-page-name="Maestra">
<draw:rect draw:id="r1" draw:name="Caja" draw:style-name="gr1" draw:layer="layout" svg:x="2cm" svg:y="2cm" svg:width="5cm" svg:height="3cm"><text:p>Hola caja</text:p></draw:rect>
<draw:ellipse draw:id="e1" draw:name="Elipse" draw:style-name="gr2" svg:width="4cm" svg:height="2cm" draw:transform="rotate (-0.5235988) translate (3cm 4cm)"/>
<draw:custom-shape draw:id="s1" draw:name="Estrella" draw:style-name="gr1" svg:x="12cm" svg:y="2cm" svg:width="3cm" svg:height="3cm"><text:p>Est</text:p><draw:enhanced-geometry draw:type="ooxml-star5" svg:viewBox="0 0 21600 21600" draw:enhanced-path="M 0 0 L 21600 21600 Z N"/></draw:custom-shape>
<draw:line draw:name="Linea" draw:style-name="gr3" svg:x1="2cm" svg:y1="12cm" svg:x2="10cm" svg:y2="13cm"/>
<draw:polyline draw:name="Poli" draw:style-name="gr5" svg:x="12cm" svg:y="8cm" svg:width="3cm" svg:height="2cm" svg:viewBox="0 0 3000 2000" draw:points="0,2000 1500,0 3000,2000"/>
<draw:polygon draw:name="Poligono" draw:style-name="gr1" svg:x="16cm" svg:y="8cm" svg:width="3cm" svg:height="3cm" svg:viewBox="0 0 3000 3000" draw:points="0,3000 1500,0 3000,3000"/>
<draw:path draw:name="Curva" draw:style-name="gr5" svg:x="20cm" svg:y="8cm" svg:width="3cm" svg:height="3cm" svg:viewBox="0 0 3000 3000" svg:d="M0 0C1000 3000 2000 0 3000 3000"/>
<draw:g draw:name="Grupo"><draw:rect draw:name="G1" draw:style-name="gr2" svg:x="2cm" svg:y="15cm" svg:width="1cm" svg:height="1cm"/><draw:rect draw:name="G2" draw:style-name="gr1" svg:x="4cm" svg:y="16cm" svg:width="1cm" svg:height="1cm"/></draw:g>
<draw:frame draw:name="Texto" svg:x="8cm" svg:y="15cm" svg:width="6cm" svg:height="2cm"><draw:text-box><text:p>Texto libre</text:p></draw:text-box></draw:frame>
<draw:frame draw:name="Imagen" svg:x="16cm" svg:y="15cm" svg:width="2cm" svg:height="2cm"><draw:image{imagen}</draw:image></draw:frame>
<draw:connector draw:name="Con1" draw:style-name="gr4" draw:type="standard" draw:start-shape="r1" draw:start-glue-point="2" draw:end-shape="e1" draw:end-glue-point="1" svg:x1="4.5cm" svg:y1="5cm" svg:x2="6cm" svg:y2="9cm"/>
<draw:connector draw:name="Con2" draw:style-name="gr4" draw:type="line" draw:start-shape="r1" draw:end-shape="s1" svg:x1="7cm" svg:y1="3.5cm" svg:x2="12cm" svg:y2="3.5cm"/>
</draw:page>
<draw:page draw:name="Dos" draw:master-page-name="Maestra">
<draw:rect draw:name="Segunda" draw:style-name="gr1" svg:x="1cm" svg:y="1cm" svg:width="6cm" svg:height="2cm"><text:p>Segunda página</text:p></draw:rect>
</draw:page>"##
    )
}

fn odg_con(ancho: &str, alto: &str) -> Vec<u8> {
    let estilos = format!(r#"{CAB}<office:document-styles {NS}><office:styles>{COMUNES}</office:styles><office:automatic-styles>{}{AUTO_CONT}</office:automatic-styles><office:master-styles>{MAESTRAS}</office:master-styles></office:document-styles>"#, auto_pagina(ancho, alto));
    let contenido = format!(r#"{CAB}<office:document-content {NS}><office:automatic-styles>{AUTO_CONT}</office:automatic-styles><office:body><office:drawing>{}</office:drawing></office:body></office:document-content>"#, paginas(" xlink:href=\"Pictures/p.png\">"));
    let png = crate::texto::base64(PNG64).unwrap();
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let o = zip::write::SimpleFileOptions::default();
    for (n, b) in [("mimetype", &b"application/vnd.oasis.opendocument.graphics"[..]), ("content.xml", contenido.as_bytes()), ("styles.xml", estilos.as_bytes()), ("Pictures/p.png", &png)] {
        w.start_file(n, o).unwrap();
        w.write_all(b).unwrap();
    }
    w.finish().unwrap().into_inner()
}
fn odg() -> Vec<u8> {
    odg_con("29.7cm", "21cm")
}

fn fodg() -> String {
    format!(
        r#"{CAB}<office:document {NS} office:mimetype="application/vnd.oasis.opendocument.graphics"><office:styles>{COMUNES}</office:styles><office:automatic-styles>{}{AUTO_CONT}</office:automatic-styles><office:master-styles>{MAESTRAS}</office:master-styles><office:body><office:drawing>{}</office:drawing></office:body></office:document>"#,
        auto_pagina("29.7cm", "21cm"),
        paginas(&format!("><office:binary-data>{PNG64}</office:binary-data>"))
    )
}

fn parte(b: &[u8], n: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).unwrap();
    let mut s = String::new();
    z.by_name(n).unwrap().read_to_string(&mut s).unwrap();
    s
}

/// No element repeats an attribute (LibreOffice would read the XML wrongly).
fn sin_atributos_repetidos(xml: &str) {
    for etiqueta in xml.split('<').skip(1) {
        let etiqueta = etiqueta.split('>').next().unwrap_or("");
        let mut vistos: Vec<&str> = vec![];
        let mut resto = etiqueta;
        while let Some(i) = resto.find("=\"") {
            let nombre = resto[..i].rsplit(char::is_whitespace).next().unwrap_or("");
            assert!(!vistos.contains(&nombre), "atributo repetido {nombre} en <{etiqueta}");
            vistos.push(nombre);
            let valor = &resto[i + 2..];
            resto = &valor[valor.find('"').map_or(valor.len(), |f| f + 1)..];
        }
    }
}

fn busca<'a>(v: &'a [Forma], n: &str) -> Option<&'a Forma> {
    v.iter().find_map(|f| if f.nombre == n { Some(f) } else if let Tipo::Grupo(h) = &f.tipo { busca(h, n) } else { None })
}
fn forma<'a>(m: &'a Pres, pag: usize, n: &str) -> &'a Forma {
    busca(&m.laminas[pag].formas, n).unwrap_or_else(|| panic!("falta la forma {n}: {:?}", m.laminas[pag].formas.iter().map(|f| &f.nombre).collect::<Vec<_>>()))
}
fn cm(v: f64) -> Emu {
    (v * CM).round() as Emu
}

/// Each shape on one line: what must survive the round trip, without rounding differences.
fn resumen(m: &Pres) -> Vec<String> {
    fn nombre_de(v: &[Forma], id: u32) -> Option<String> {
        v.iter().find_map(|f| if f.id == Some(id) { Some(f.nombre.clone()) } else if let Tipo::Grupo(h) = &f.tipo { nombre_de(h, id) } else { None })
    }
    fn uno(m: &Pres, pag: usize, f: &Forma, o: &mut Vec<String>) {
        let c = f.caja;
        let r = |v: Emu| (v as f64 / 3600.).round();
        let tipo = match &f.tipo {
            Tipo::Geom { prst, .. } => format!("geom:{prst}"),
            Tipo::Caminos(v) => format!("caminos:{}:{}", v.len(), v[0].cmds.iter().map(|c| match c { Cmd::M(..) => 'M', Cmd::L(..) => 'L', Cmd::C(..) | Cmd::Q(..) => 'C', Cmd::Z => 'Z' }).collect::<String>()),
            Tipo::Imagen { .. } => "imagen".into(),
            Tipo::Tabla(_) => "tabla".into(),
            Tipo::Grupo(h) => format!("grupo:{}", h.len()),
            Tipo::Conector(p) => format!("conector:{}", if p == "line" { "straightConnector1" } else { p }),
        };
        let texto = f.texto.as_ref().map(|t| t.parrafos.iter().map(|p| p.texto()).collect::<Vec<_>>().join("|")).unwrap_or_default();
        let l = f.linea.as_ref().map(|l| format!("{:?}/{}/{:?}/{:?}/{:?}", l.color.map(|c| c.rgb), (l.ancho as f64 / 3600.).round(), l.guion, l.ini, l.fin)).unwrap_or_default();
        let nom = |x: Option<(u32, u32)>| x.map(|x| (nombre_de(&m.laminas[pag].formas, x.0).unwrap_or_default(), x.1));
        let e = f.enlace.map(|e| format!("{:?}->{:?}", nom(e.ini), nom(e.fin))).unwrap_or_default();
        o.push(format!("{} {tipo} [{} {} {} {}] rot={:.1} fh={} fv={} relleno={:?} linea={l} texto={texto} enlace={e}", f.nombre, r(c.x), r(c.y), r(c.w), r(c.h), c.rot, c.fh, c.fv, f.relleno));
        if let Tipo::Grupo(h) = &f.tipo {
            for x in h {
                uno(m, pag, x, o);
            }
        }
    }
    let mut o = vec![];
    for (i, l) in m.laminas.iter().enumerate() {
        o.push(format!("-- pagina {i}"));
        for f in &l.formas {
            uno(m, i, f, &mut o);
        }
    }
    o
}

#[test]
fn odg_a_pptx_conserva_las_formas() {
    let c = a_pptx(&odg()).unwrap();
    assert!(c.avisos.is_empty(), "{:?}", c.avisos);
    let m = modelo_pptx(&c.bytes);
    assert_eq!((m.ancho, m.alto), (cm(29.7), cm(21.)));
    assert_eq!(m.laminas.len(), 2);
    let marca = m.patrones[0].formas.iter().find(|f| f.nombre == "Marca").expect("forma del patrón");
    assert_eq!(marca.relleno, Some(Relleno::Solido(Color::de(0x0000FF))));

    // The presentation engine opens it and draws it.
    let p = abrir(&c.bytes, "dg_dibujo.pptx");
    assert_eq!(p.paginas.len(), 2);
    let t0 = p.paginas[0].texto();
    for s in ["Hola caja", "Est", "Texto libre"] {
        assert!(t0.contains(s), "{s}: {t0}");
    }
    assert!(p.paginas[1].texto().contains("Segunda página"));

    let caja = forma(&m, 0, "Caja");
    assert_eq!((caja.caja.x, caja.caja.y, caja.caja.w, caja.caja.h), (cm(2.), cm(2.), cm(5.), cm(3.)));
    assert_eq!(caja.relleno, Some(Relleno::Solido(Color::de(0xFF0000))));
    assert_eq!(caja.linea.as_ref().unwrap().color.unwrap().rgb, 0);
    assert_eq!(caja.texto.as_ref().unwrap().parrafos[0].texto(), "Hola caja");
    assert!(matches!(&caja.tipo, Tipo::Geom { prst, .. } if prst == "rect"));

    // Rotation of 30 degrees clockwise: ODF's "rotate (-a)", and the centre is that of the rotated shape.
    let el = forma(&m, 0, "Elipse");
    assert!(matches!(&el.tipo, Tipo::Geom { prst, .. } if prst == "ellipse"));
    assert!((el.caja.rot - 30.).abs() < 0.05, "{}", el.caja.rot);
    assert_eq!((el.caja.w, el.caja.h), (cm(4.), cm(2.)));
    // ODF rotates the shape about its corner and then translates it: the centre is the translation plus
    // half the width and half the height, rotated.
    let a = -0.5235988f64;
    let (cx, cy) = (3. + 2. * a.cos() + 1. * a.sin(), 4. - 2. * a.sin() + 1. * a.cos());
    let centro = ((el.caja.x + el.caja.w / 2) as f64 / CM, (el.caja.y + el.caja.h / 2) as f64 / CM);
    assert!((centro.0 - cx).abs() < 0.01 && (centro.1 - cy).abs() < 0.01, "{centro:?} frente a {:?}", (cx, cy));

    assert!(matches!(&forma(&m, 0, "Estrella").tipo, Tipo::Geom { prst, .. } if prst == "star5"));

    let ln = forma(&m, 0, "Linea");
    assert!(matches!(&ln.tipo, Tipo::Conector(p) if p == "line"));
    assert_eq!((ln.caja.x, ln.caja.y, ln.caja.w, ln.caja.h, ln.caja.fh, ln.caja.fv), (cm(2.), cm(12.), cm(8.), cm(1.), false, false));
    let l = ln.linea.as_ref().unwrap();
    assert_eq!((l.ini, l.fin, l.guion, l.ancho, l.color.unwrap().rgb), (Some(Punta::Triangulo), Some(Punta::Triangulo), Guion::Raya, cm(0.2), 0x008000));

    let cam = |n: &str| match &forma(&m, 0, n).tipo {
        Tipo::Caminos(v) => v[0].clone(),
        t => panic!("{n}: {t:?}"),
    };
    let poli = cam("Poli");
    assert!(!poli.relleno && poli.cmds.len() == 3 && !poli.cmds.contains(&Cmd::Z));
    assert!(cam("Poligono").cmds.contains(&Cmd::Z));
    assert!(cam("Curva").cmds.iter().any(|c| matches!(c, Cmd::C(_))));

    let g = forma(&m, 0, "Grupo");
    assert!(matches!(&g.tipo, Tipo::Grupo(h) if h.len() == 2));
    assert_eq!((g.caja.x, g.caja.y, g.caja.w, g.caja.h), (cm(2.), cm(15.), cm(3.), cm(2.)));
    assert!(busca(&m.laminas[0].formas, "G2").is_some());

    let t = forma(&m, 0, "Texto");
    assert_eq!(t.texto.as_ref().unwrap().parrafos[0].texto(), "Texto libre");
    assert_eq!(t.relleno, Some(Relleno::Nada));
    assert!(matches!(forma(&m, 0, "Imagen").tipo, Tipo::Imagen { .. }));

    // Glued connectors: shape ids and OOXML connection points (0 top, 1 left,
    // 2 bottom, 3 right). ODF point 1 (right) is OOXML's 3.
    let id = |n: &str| forma(&m, 0, n).id.unwrap();
    assert_ne!(id("Caja"), id("Elipse"));
    let c1 = forma(&m, 0, "Con1");
    // Down from the bottom, then across to the right side: one bend, turned a quarter.
    assert!(matches!(&c1.tipo, Tipo::Conector(p) if p == "bentConnector2"));
    assert_eq!(c1.caja.rot, 90.);
    assert_eq!(c1.enlace, Some(Enlace { ini: Some((id("Caja"), 2)), fin: Some((id("Elipse"), 3)) }));
    // Without a connection point, the side nearest to each end.
    let c2 = forma(&m, 0, "Con2");
    assert!(matches!(&c2.tipo, Tipo::Conector(p) if p == "straightConnector1"));
    assert_eq!(c2.enlace, Some(Enlace { ini: Some((id("Caja"), 3)), fin: Some((id("Estrella"), 1)) }));
    let xml = parte(&c.bytes, "ppt/slides/slide1.xml");
    assert!(xml.contains(&format!("<a:stCxn id=\"{}\" idx=\"2\"/>", id("Caja"))) && xml.contains(&format!("<a:endCxn id=\"{}\" idx=\"3\"/>", id("Elipse"))), "{xml}");
}

#[test]
fn el_motor_de_edicion_acepta_el_pptx_del_dibujo() {
    let c = a_pptx(&odg()).unwrap();
    let mut ed = presentacion::edicion::Editor::nuevo(c.bytes.clone()).unwrap();
    assert_eq!(ed.num(), 2);
    let (_, formas) = ed.dibujar(0, &mut dibujo::Fuentes::default()).unwrap();
    assert!(formas.len() >= 12, "{}", formas.len());
    let (_, formas) = ed.dibujar(1, &mut dibujo::Fuentes::default()).unwrap();
    assert_eq!(formas.len(), 1);
}

#[test]
fn pptx_a_odg_y_vuelta() {
    let c = a_pptx(&odg()).unwrap();
    let d = de_pptx_dibujo(&c.bytes).unwrap();
    // To inspect it by hand: ODF_VOLCAR=folder cargo test.
    if let Ok(c) = std::env::var("ODF_VOLCAR") {
        let _ = std::fs::write(std::path::PathBuf::from(c).join("dibujo.odg"), &d.bytes);
    }
    assert!(d.avisos.is_empty(), "{:?}", d.avisos);
    assert_eq!(crate::tipo(&d.bytes), Some(crate::Tipo::Dibujo));
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&d.bytes[..])).unwrap();
    let primero = z.by_index(0).unwrap();
    assert_eq!((primero.name().unwrap().to_string(), primero.compression()), ("mimetype".into(), zip::CompressionMethod::Stored));
    drop(primero);
    assert_eq!(parte(&d.bytes, "mimetype"), "application/vnd.oasis.opendocument.graphics");
    assert!(parte(&d.bytes, "META-INF/manifest.xml").contains("manifest:media-type=\"application/vnd.oasis.opendocument.graphics\""));
    let cont = parte(&d.bytes, "content.xml");
    for n in ["content.xml", "styles.xml", "meta.xml", "META-INF/manifest.xml"] {
        sin_atributos_repetidos(&parte(&d.bytes, n));
        dom::leer(parte(&d.bytes, n).as_bytes()).unwrap();
    }
    assert!(cont.contains("<office:drawing>") && !cont.contains("<office:presentation>"));
    for no in ["presentation:notes", "presentation:class", "presentation:footer-decl", "presentation:settings", "smil:", "anim:", "presentation:placeholder"] {
        assert!(!cont.contains(no), "{no}");
    }
    for si in ["<draw:polyline", "<draw:polygon", "<draw:path", "<draw:g", "<draw:connector", "draw:start-shape=", "draw:end-shape=", "draw:marker-start=", "<draw:line"] {
        assert!(cont.contains(si), "{si}");
    }
    // Con1: bottom (2) to OOXML right (3 = ODF 1); Con2: right (3 = 1) to left (1 = 3).
    assert!(cont.contains("draw:start-glue-point=\"2\"") && cont.contains("draw:end-glue-point=\"1\"") && cont.contains("draw:start-glue-point=\"1\"") && cont.contains("draw:end-glue-point=\"3\""), "{cont}");
    let est = parte(&d.bytes, "styles.xml");
    assert!(est.contains("fo:page-width=\"29.7cm\"") && est.contains("fo:page-height=\"21cm\"") && est.contains("style:print-orientation=\"landscape\""));
    assert!(!est.contains("presentation:notes") && !est.contains("presentation:class"));

    // And to PPTX again: the same, shape by shape.
    let c2 = a_pptx(&d.bytes).unwrap();
    assert!(c2.avisos.is_empty(), "{:?}", c2.avisos);
    let (a, b) = (resumen(&modelo_pptx(&c.bytes)), resumen(&modelo_pptx(&c2.bytes)));
    assert_eq!(a, b);
    assert!(a.iter().any(|l| l.starts_with("Con1") && l.contains("enlace=(\"Caja\", 2)")) || a.iter().any(|l| l.starts_with("Con1") && l.contains("Caja")), "{a:#?}");
    assert_eq!(abrir(&c2.bytes, "dg_vuelta.pptx").paginas.len(), 2);
}

#[test]
fn pagina_vertical_y_tamano() {
    let c = a_pptx(&odg_con("21cm", "29.7cm")).unwrap();
    let m = modelo_pptx(&c.bytes);
    assert_eq!((m.ancho, m.alto), (cm(21.), cm(29.7)));
    let d = de_pptx_dibujo(&c.bytes).unwrap();
    let est = parte(&d.bytes, "styles.xml");
    assert!(est.contains("fo:page-width=\"21cm\"") && est.contains("fo:page-height=\"29.7cm\"") && est.contains("style:print-orientation=\"portrait\""), "{est}");
    // Larger than the engine can hold: it is clamped and a warning is given.
    let grande = a_pptx(&odg_con("400cm", "21cm")).unwrap();
    assert!(grande.avisos.iter().any(|a| a.contains("tamaño de la página")), "{:?}", grande.avisos);
}

#[test]
fn odg_plano_igual_que_el_empaquetado() {
    let plano = a_pptx(fodg().as_bytes()).unwrap();
    let emp = a_pptx(&odg()).unwrap();
    assert!(plano.avisos.is_empty(), "{:?}", plano.avisos);
    assert_eq!(resumen(&modelo_pptx(&plano.bytes)), resumen(&modelo_pptx(&emp.bytes)));
    // The base64 image reaches the PPTX as a file.
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&plano.bytes[..])).unwrap();
    let png = (0..z.len()).filter_map(|i| z.name_for_index(i)?.ok().map(|n| n.to_string())).find(|n| n.starts_with("ppt/media/")).expect("la imagen");
    let mut b = vec![];
    z.by_name(&png).unwrap().read_to_end(&mut b).unwrap();
    assert!(b.starts_with(b"\x89PNG"));
    // Also with a byte order mark and leading spaces.
    let con_bom = format!("\u{feff}\n  {}", fodg());
    assert!(a_pptx(con_bom.as_bytes()).is_ok());
}

#[test]
fn odp_plano() {
    let f = format!(
        r#"{CAB}<office:document {NS} office:mimetype="application/vnd.oasis.opendocument.presentation"><office:automatic-styles><style:page-layout style:name="PM1"><style:page-layout-properties fo:page-width="28cm" fo:page-height="15.75cm"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Fondo" style:page-layout-name="PM1"/></office:master-styles><office:body><office:presentation><draw:page draw:name="a" draw:master-page-name="Fondo"><draw:frame presentation:class="title" svg:x="1cm" svg:y="1cm" svg:width="20cm" svg:height="3cm"><draw:text-box><text:p>Título plano</text:p></draw:text-box></draw:frame></draw:page></office:presentation></office:body></office:document>"#
    );
    let c = a_pptx(f.as_bytes()).unwrap();
    let m = modelo_pptx(&c.bytes);
    assert_eq!((m.ancho, m.alto), (cm(28.), cm(15.75)));
    assert!(abrir(&c.bytes, "dg_plano.pptx").paginas[0].texto().contains("Título plano"));
}

#[test]
fn marcadores_de_pptx_pasan_a_formas_corrientes() {
    // A PPTX with title, body, notes, hidden slides and transitions (the native ODP, converted to PPTX).
    let pptx = a_pptx(&odp_nativo()).unwrap().bytes;
    let d = de_pptx_dibujo(&pptx).unwrap();
    for a in ["Las transiciones no se guardan en un dibujo.", "Las notas del orador no se guardan en un dibujo.", "Un dibujo no tiene páginas ocultas: se ven todas."] {
        assert!(d.avisos.iter().any(|x| x == a), "{a}: {:?}", d.avisos);
    }
    let cont = parte(&d.bytes, "content.xml");
    sin_atributos_repetidos(&cont);
    sin_atributos_repetidos(&parte(&d.bytes, "styles.xml"));
    assert!(!cont.contains(" presentation:") && !cont.contains("<presentation:") && !cont.contains(" smil:"), "{cont}");
    let vuelta = a_pptx(&d.bytes).unwrap();
    let (a, b) = (abrir(&pptx, "dg_a.pptx"), abrir(&vuelta.bytes, "dg_b.pptx"));
    assert_eq!(a.paginas.len(), b.paginas.len());
    for (x, y) in a.paginas.iter().zip(&b.paginas) {
        let (mut p, mut q): (Vec<_>, Vec<_>) = (x.texto().split_whitespace().map(String::from).collect(), y.texto().split_whitespace().map(String::from).collect());
        p.sort();
        q.sort();
        assert_eq!(p, q);
    }
    // Also with LibreOffice's PPTX from the tests.
    let orig = fijo("laminas.pptx");
    let d = de_pptx_dibujo(&orig).unwrap();
    assert!(!parte(&d.bytes, "content.xml").contains("presentation:class"));
    let v = a_pptx(&d.bytes).unwrap();
    assert_eq!(abrir(&v.bytes, "dg_c.pptx").paginas.len(), abrir(&orig, "dg_d.pptx").paginas.len());
}

#[test]
fn volteos_de_pptx_a_odg_y_vuelta() {
    // The line flipped on both axes, as the editor would leave it.
    let pptx = a_pptx(&odg()).unwrap().bytes;
    let retocado = retocar(&pptx, &|n, s| {
        if n != "ppt/slides/slide1.xml" {
            return s;
        }
        s.replacen("<a:xfrm><a:off x=\"720000\" y=\"4320000\"/>", "<a:xfrm flipH=\"1\" flipV=\"1\"><a:off x=\"720000\" y=\"4320000\"/>", 1)
    });
    let a = modelo_pptx(&retocado);
    let ln = forma(&a, 0, "Linea");
    assert!(ln.caja.fh && ln.caja.fv, "{:?}", ln.caja);
    let d = de_pptx_dibujo(&retocado).unwrap();
    let cont = parte(&d.bytes, "content.xml");
    // Flipping on both axes swaps the ends: it starts at (10, 13) and ends at (2, 12).
    assert!(cont.contains("svg:x1=\"10cm\" svg:y1=\"13cm\" svg:x2=\"2cm\" svg:y2=\"12cm\""), "{cont}");
    let b = modelo_pptx(&a_pptx(&d.bytes).unwrap().bytes);
    let ln2 = forma(&b, 0, "Linea");
    assert_eq!((ln2.caja.x, ln2.caja.y, ln2.caja.w, ln2.caja.h, ln2.caja.fh, ln2.caja.fv), (ln.caja.x, ln.caja.y, ln.caja.w, ln.caja.h, true, true));
}

#[test]
fn caja_extremos_y_conexiones() {
    let c = Caja { x: 100, y: 200, w: 40, h: 20, ..Default::default() };
    assert_eq!(c.extremos(), ((100., 200.), (140., 220.)));
    assert_eq!(Caja { fh: true, ..c }.extremos(), ((140., 200.), (100., 220.)));
    assert_eq!([0, 1, 2, 3].map(|i| c.conexion(i).unwrap()), [(120., 200.), (100., 210.), (120., 220.), (140., 210.)]);
    assert_eq!(c.conexion(4), None);
    // Rotated 90 degrees clockwise, the top point moves to the right.
    let g = Caja { rot: 90., ..c };
    let (x, y) = g.conexion(0).unwrap();
    assert!((x - 130.).abs() < 1e-9 && (y - 210.).abs() < 1e-9, "{x} {y}");
}

#[test]
fn entradas_hostiles_no_revientan() {
    for b in [&b""[..], b"<", b"<office:document", b"<a/>", b"<?xml version='1.0'?><office:document/>", b"<!DOCTYPE a><office:document/>", b"\xEF\xBB\xBF<", b"   <!-- sin cerrar"] {
        assert!(a_pptx(b).is_err(), "{:?}", String::from_utf8_lossy(b));
    }
    assert!(a_pptx("<a>".repeat(100_000).as_bytes()).is_err());
    assert!(a_pptx(format!("<office:document>{}", "<draw:g>".repeat(5_000)).as_bytes()).is_err());
    let f = fodg();
    // Broken and empty binaries.
    for malo in ["!!!!", "", "iVBOR", "=====", "AAAA\u{0}AAAA"] {
        let r = f.replace(PNG64, malo);
        let _ = a_pptx(r.as_bytes());
    }
    // Absurd references: missing shapes, to itself, nonsensical points.
    for (de, a) in [("draw:start-shape=\"r1\"", "draw:start-shape=\"nada\""), ("draw:end-shape=\"e1\"", "draw:end-shape=\"Con1\" draw:id=\"Con1\""), ("draw:start-glue-point=\"2\"", "draw:start-glue-point=\"99999999999\""), ("draw:end-glue-point=\"1\"", "draw:end-glue-point=\"-1\""), ("draw:id=\"r1\"", "draw:id=\"\"")] {
        let r = f.replace(de, a);
        let c = a_pptx(r.as_bytes()).unwrap();
        let _ = de_pptx_dibujo(&c.bytes).unwrap();
    }
    // Repeated ids: they must not produce repeated ids in the PPTX.
    let r = f.replace("draw:id=\"e1\"", "draw:id=\"r1\"");
    let c = a_pptx(r.as_bytes()).unwrap();
    let xml = parte(&c.bytes, "ppt/slides/slide1.xml");
    let mut ids: Vec<&str> = xml.split("<p:cNvPr id=\"").skip(1).filter_map(|x| x.split('"').next()).collect();
    let n = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(n, ids.len(), "ids repetidos");
    // Truncations at several places and nonsensical numbers, in the flat and in the packaged file.
    for k in 1..24 {
        let mut c = f.len() * k / 24;
        while !f.is_char_boundary(c) {
            c -= 1;
        }
        let _ = a_pptx(f[..c].as_bytes());
    }
    let pptx = a_pptx(&odg()).unwrap().bytes;
    for k in 1..12 {
        let cortar = |_: &str, s: String| {
            let mut c = s.len() * k / 12;
            while !s.is_char_boundary(c) {
                c -= 1;
            }
            s[..c].to_string()
        };
        let _ = a_pptx(&retocar(&odg(), &cortar));
        let _ = de_pptx_dibujo(&retocar(&pptx, &cortar));
    }
    for d in ["99999999999999cm", "-1e308cm", "NaN", "1e400", "-99999999999999999999", "0", "inf"] {
        let _ = a_pptx(regex_simple(&f, d).as_bytes());
        let _ = a_pptx(&retocar(&odg(), &|_, s| regex_simple(&s, d)));
        let _ = de_pptx_dibujo(&retocar(&pptx, &|_, s| regex_simple(&s, d)));
    }
    assert!(de_pptx_dibujo(b"").is_err() && de_pptx_dibujo(b"no es un zip").is_err());
}
