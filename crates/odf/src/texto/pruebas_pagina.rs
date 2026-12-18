//! Page setup, page borders, column line and watermarks through ODT and back.
use super::pruebas::{bien_formado, odt};
use super::*;
use documento::edicion::{DatosPagina, Editor, MarcaAgua};
use documento::{Cont, Dibujo, Documento, Lado, Rotulo, TipoLado};

fn abrir(b: &[u8]) -> Documento {
    Documento::de_paquete(&mut ooxml::Paquete::de_bytes(b.to_vec()).unwrap()).unwrap()
}
fn rotulos(d: &Documento) -> Vec<Rotulo> {
    let mut v = vec![];
    for s in &d.secciones {
        for z in s.cabeceras.iter().flatten() {
            documento::parrafos(z, &mut |p| {
                for t in &p.trozos {
                    if let Cont::Objeto(o) = &t.cont {
                        if let Dibujo::Rotulo(r) = &o.dibujo {
                            v.push((**r).clone());
                        }
                    }
                }
            });
        }
    }
    v
}
fn parte(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Paquete::de_bytes(b.to_vec()).unwrap().parte(n).unwrap().to_vec()).unwrap()
}

#[test]
fn pagina_bordes_columnas_y_marca_de_agua_ida_y_vuelta() {
    let mut e = Editor::en_blanco();
    let s = (e.inicio(), e.inicio());
    let s = e.escribir(s, "Texto", &[]).unwrap();
    let mut d = DatosPagina::de(&e.doc.secciones[0]);
    d.num_formato = "lowerRoman".into();
    d.num_inicial = Some(3);
    d.margen = [60., 50., 70., 80.];
    e.formato_pagina(s, &d).unwrap();
    e.bordes_pagina(s, Some(Lado { grosor: 1., color: 0x1F4E79, estilo: TipoLado::Simple, espacio: 12. })).unwrap();
    e.columnas(s, 2).unwrap();
    e.linea_columnas(s, true).unwrap();
    e.pares_impares(s, true).unwrap();
    e.marca_agua(s, Some(&MarcaAgua { texto: "BORRADOR".into(), fuente: "Carlito".into(), color: 0xC0C0C0, opacidad: 0.5, diagonal: true })).unwrap();
    let docx = e.bytes().unwrap();
    let antes = abrir(&docx);
    let o = de_docx(&docx).unwrap();
    bien_formado(&o.bytes);
    let st = parte(&o.bytes, "styles.xml");
    assert!(st.contains("style:num-format=\"i\"") && st.contains("fo:border-top=\"1pt solid #1F4E79\"") && st.contains("<style:column-sep") && st.contains("draw:name=\"PowerPlusWaterMarkObject"), "{st}");
    assert!(st.contains("draw:type=\"fontwork-plain-text\"") && st.contains("draw:transform=\"rotate (0.785"), "{st}");
    let vuelta = abrir(&a_docx(&o.bytes).unwrap().bytes);
    let (a, b) = (&antes.secciones[0], &vuelta.secciones[0]);
    assert_eq!((b.num_formato.as_str(), b.num_inicial), ("lowerRoman", Some(3)));
    for i in 0..4 {
        assert!((a.margen[i] - b.margen[i]).abs() < 0.2, "margen {i}: {:?} {:?}", a.margen, b.margen);
        let (x, y) = (a.bordes[i].unwrap(), b.bordes[i].expect("borde"));
        assert!((x.espacio - y.espacio).abs() < 0.2 && x.color == y.color && (x.grosor - y.grosor).abs() < 0.1, "{x:?} {y:?}");
    }
    assert!(b.bordes_texto && b.linea_columnas && b.columnas == 2);
    assert!(vuelta.pares_impares);
    let r = rotulos(&vuelta);
    assert!(!r.is_empty() && r.iter().all(|r| r.marca_agua && r.texto == "BORRADOR" && (r.giro - 45.).abs() < 0.1 && (r.opacidad - 0.5).abs() < 0.01 && r.color == 0xC0C0C0 && &*r.fuente == "Carlito"), "{r:?}");
}

#[test]
fn marca_de_agua_de_libreoffice() {
    // As LibreOffice writes it (Format > Watermark).
    let autos = r##"<style:style style:name="Mgr1" style:family="graphic"><style:graphic-properties draw:stroke="none" draw:fill="solid" draw:fill-color="#c9211e" draw:opacity="30%" style:run-through="background" style:wrap="run-through" style:vertical-pos="middle" style:vertical-rel="page-content" style:horizontal-pos="center" style:horizontal-rel="page-content"/></style:style><style:style style:name="MP2" style:family="paragraph"><style:text-properties fo:font-family="Liberation Sans" fo:font-size="1pt"/></style:style>"##;
    let maestras = r##"<style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p><draw:custom-shape text:anchor-type="char" draw:z-index="1" draw:name="PowerPlusWaterMarkObject1" draw:style-name="Mgr1" draw:text-style-name="MP2" svg:width="15.876cm" svg:height="3.977cm" draw:transform="rotate (0.785398163397448) translate (0.98cm 16.56cm)"><text:p text:style-name="MP2">SECRETO</text:p><draw:enhanced-geometry draw:text-path="true" draw:type="fontwork-plain-text"/></draw:custom-shape>Cabecera</text:p></style:header></style:master-page>"##;
    let b = odt(autos, "", "<text:p>Hola</text:p>", maestras);
    // The automatic styles of the header live in styles.xml: put them there too.
    let b = {
        let mut q = ooxml::Paquete::de_bytes(b).unwrap();
        let s = String::from_utf8(q.parte("styles.xml").unwrap().to_vec()).unwrap().replacen("<office:automatic-styles>", &format!("<office:automatic-styles>{autos}"), 1);
        q.poner("styles.xml", s.into_bytes());
        q.escribir().unwrap()
    };
    let c = a_docx(&b).unwrap();
    assert!(!c.avisos.iter().any(|a| a.contains("formas")), "{:?}", c.avisos);
    let d = abrir(&c.bytes);
    let r = rotulos(&d);
    assert_eq!(r.len(), 1, "{r:?}");
    assert!(r[0].marca_agua && r[0].texto == "SECRETO" && (r[0].giro - 45.).abs() < 0.1 && r[0].color == 0xC9211E && (r[0].opacidad - 0.3).abs() < 0.01 && &*r[0].fuente == "Liberation Sans", "{r:?}");
    // The header text is still there.
    let mut t = String::new();
    documento::parrafos(d.secciones[0].cabeceras[0].as_ref().unwrap(), &mut |p| t.push_str(&p.texto()));
    assert_eq!(t, "Cabecera");
}

/// Writes the ODT of the round trip into `$PAGINA_ODT`, to look at it in LibreOffice.
#[test]
#[ignore]
fn escribir_para_libreoffice() {
    let Ok(ruta) = std::env::var("PAGINA_ODT") else { return };
    let mut e = Editor::en_blanco();
    let s = (e.inicio(), e.inicio());
    let s = e.escribir(s, &"Texto de prueba para ver la página. ".repeat(60), &[]).unwrap();
    e.bordes_pagina(s, Some(Lado { grosor: 1.5, color: 0x1F4E79, estilo: TipoLado::Doble, espacio: 12. })).unwrap();
    e.columnas(s, 2).unwrap();
    e.linea_columnas(s, true).unwrap();
    e.marca_agua(s, Some(&MarcaAgua { texto: "BORRADOR".into(), fuente: "Carlito".into(), color: 0xC00000, opacidad: 0.5, diagonal: true })).unwrap();
    std::fs::write(&ruta, de_docx(&e.bytes().unwrap()).unwrap().bytes).unwrap();
}

#[test]
fn listas_reiniciadas_y_seguidas_por_odt() {
    use documento::edicion::{FormatoP, Sitio};
    let mut e = Editor::en_blanco();
    let mut s = (e.inicio(), e.inicio());
    for (i, t) in ["a", "b", "medio", "c", "d", "e"].iter().enumerate() {
        if i > 0 {
            s = e.partir(s).unwrap();
        }
        s = e.escribir(s, t, &[]).unwrap();
    }
    let mut ps = vec![];
    let mut q = Some(e.inicio().p);
    while let Some(x) = q {
        ps.push(x);
        q = e.vecino(x, 1);
    }
    let s = |p: u32| (Sitio { p, i: 0 }, Sitio { p, i: 0 });
    e.parrafos_con((s(ps[0]).0, s(ps[1]).1), &FormatoP::Lista(Some(true))).unwrap();
    e.parrafos_con((s(ps[3]).0, s(ps[5]).1), &FormatoP::Lista(Some(true))).unwrap();
    e.reiniciar_lista(s(ps[3]), None).unwrap();
    e.reiniciar_lista(s(ps[5]), Some(9)).unwrap();
    let marcas = |d: &Documento| {
        let mut v = vec![];
        documento::parrafos(&d.secciones[0].bloques, &mut |p| v.push(p.marca.as_ref().map(|m| m.texto.clone()).unwrap_or_default()));
        v
    };
    let docx = e.bytes().unwrap();
    let antes = marcas(&abrir(&docx));
    assert_eq!(antes[..6], ["1.", "2.", "", "3.", "4.", "9."]);
    let vuelta = abrir(&a_docx(&de_docx(&docx).unwrap().bytes).unwrap().bytes);
    assert_eq!(marcas(&vuelta)[..6], antes[..6]);
}

#[test]
fn leyendas_por_odt() {
    use documento::edicion::Sitio;
    let mut e = Editor::en_blanco();
    let s = (e.inicio(), e.inicio());
    let s = e.escribir(s, "imagen", &[]).unwrap();
    e.insertar_leyenda(s, "Tabla", "Ventas").unwrap();
    let ini = e.inicio().p;
    e.insertar_tabla_ilustraciones((Sitio { p: ini, i: 0 }, Sitio { p: ini, i: 0 }), "Tabla", "Índice de tablas", &|_| Some(1)).unwrap();
    let docx = e.bytes().unwrap();
    let o = de_docx(&docx).unwrap();
    bien_formado(&o.bytes);
    let c = parte(&o.bytes, "content.xml");
    assert!(c.contains("<text:sequence-decl text:display-outline-level=\"0\" text:name=\"Tabla\"/>") && c.contains("text:name=\"Tabla\" text:formula=\"ooow:Tabla+1\" style:num-format=\"1\">1</text:sequence>"), "{c}");
    let v = a_docx(&o.bytes).unwrap().bytes;
    let x = parte(&v, "word/document.xml");
    assert!(x.contains("SEQ Tabla \\* ARABIC"), "{x}");
    let mut t = vec![];
    documento::parrafos(&abrir(&v).secciones[0].bloques, &mut |p| t.push(p.texto()));
    assert!(t.iter().any(|t| t == "Tabla 1: Ventas"), "{t:?}");
    assert!(t.iter().any(|t| t == "Tabla 1: Ventas\t1"), "{t:?}");
}
