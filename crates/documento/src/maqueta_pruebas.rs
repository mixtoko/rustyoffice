//! Tests of the editable layout: styles, navigator, objects and tables.
use crate::edicion::*;
use crate::*;
use ooxml::Paquete;
use std::sync::Arc;

pub(crate) const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
pub(crate) fn con(cuerpo: &str) -> Editor {
    let mut q = crate::nuevo::plantilla();
    q.poner("word/document.xml", format!("<w:document xmlns:w=\"{W}\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{cuerpo}<w:sectPr/></w:body></w:document>").into_bytes());
    Editor::nuevo(q.escribir().unwrap()).unwrap()
}
pub(crate) fn textos(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    for s in &e.doc.secciones {
        parrafos(&s.bloques, &mut |p| v.push(p.logico()));
    }
    v
}
pub(crate) fn en(e: &Editor, p: usize, i: u32) -> Sitio {
    let mut s = e.inicio();
    for _ in 0..p {
        s.p = e.vecino(s.p, 1).unwrap();
    }
    Sitio { i, ..s }
}
pub(crate) fn p(s: &str) -> String {
    format!("<w:p><w:r><w:t>{s}</w:t></w:r></w:p>")
}
/// Saves, opens what was saved again and returns the new editor and a part.
pub(crate) fn releido(e: &mut Editor, parte: &str) -> (Editor, String) {
    let b = e.bytes().unwrap();
    let x = String::from_utf8(Paquete::de_bytes(b.clone()).unwrap().parte(parte).unwrap().to_vec()).unwrap();
    (Editor::nuevo(b).unwrap(), x)
}
fn prop(e: &Editor, i: usize) -> (PropP, PropC) {
    let mut v = vec![];
    for s in &e.doc.secciones {
        parrafos(&s.bloques, &mut |p| v.push((p.prop.clone(), p.trozos.first().map_or((*p.fin).clone(), |t| (*t.prop).clone()))));
    }
    v.swap_remove(i)
}

#[test]
fn estilos_lista_y_nuevo_desde_la_seleccion() {
    let doc = format!("<w:p><w:pPr><w:jc w:val=\"center\"/><w:spacing w:before=\"240\"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val=\"32\"/></w:rPr><w:t>Rótulo</w:t></w:r></w:p>{}{}", p("uno"), p("dos"));
    let mut e = con(&doc);
    let l = e.lista_estilos();
    let normal = l.iter().find(|x| x.defecto).unwrap();
    assert_eq!((normal.id.as_str(), normal.usos), ("Normal", 3));
    assert!(l.iter().any(|x| x.id == "+heading 1" && x.datos.nombre == "Título 1"));
    let s = (en(&e, 0, 0), en(&e, 0, 3));
    let (_, id) = e.nuevo_estilo(s, "Mi rótulo", false).unwrap();
    assert!(e.nuevo_estilo(s, "mi rótulo", false).is_err());
    let (pp, c) = prop(&e, 0);
    assert_eq!((pp.estilo.as_str(), pp.alin, pp.antes, c.negrita, c.tam), (id.as_str(), Alin::Centro, 12., true, 16.));
    // The new style is applied to another paragraph and changes it completely.
    e.parrafos_con((en(&e, 2, 0), en(&e, 2, 0)), &FormatoP::Estilo(id.clone())).unwrap();
    assert_eq!(prop(&e, 2).1.tam, 16.);
    let i = e.lista_estilos().into_iter().find(|x| x.id == id).unwrap();
    assert_eq!((i.usos, i.propio), (2, true));
    // Changing the style changes every paragraph that uses it.
    let mut d = i.datos.clone();
    (d.tam, d.cursiva, d.alin, d.interlinea, d.izq) = (20., true, Alin::Derecha, Interlinea::Multiple(1.5), 36.);
    e.modificar_estilo(s, &id, &d).unwrap();
    for k in [0, 2] {
        let (pp, c) = prop(&e, k);
        assert_eq!((c.tam, c.cursiva, c.negrita, pp.alin, pp.izq, pp.interlinea), (20., true, true, Alin::Derecha, 36., Interlinea::Multiple(1.5)));
    }
    assert_eq!(prop(&e, 1).1.tam, 11.);
    // It is saved and read back the same.
    let (r, x) = releido(&mut e, "word/styles.xml");
    assert!(x.contains("Mi rótulo") && x.contains("w:customStyle=\"1\""));
    assert_eq!(prop(&r, 2).1.tam, 20.);
    // Undo brings the style back as it was.
    e.deshacer(false).unwrap();
    assert_eq!(prop(&e, 2).1.tam, 16.);
    e.deshacer(false).unwrap();
    assert_eq!(prop(&e, 2).1.tam, 11.);
    e.deshacer(false).unwrap();
    assert!(e.lista_estilos().iter().all(|x| x.id != id));
    assert_eq!(prop(&e, 0).1.tam, 16.);
}

#[test]
fn estilos_de_caracter_y_borrar() {
    let mut e = con(&format!("{}{}", p("una frase con énfasis"), p("otra")));
    let s = (en(&e, 0, 4), en(&e, 0, 9));
    let (_, id) = e.nuevo_estilo(s, "Destacado", true).unwrap();
    let d = e.lista_estilos().into_iter().find(|x| x.id == id).unwrap();
    assert!(d.caracter && d.usos == 1);
    let mut nuevo = d.datos.clone();
    nuevo.negrita = true;
    e.modificar_estilo(s, &id, &nuevo).unwrap();
    let q = e.parrafo(s.0.p).unwrap();
    let v: Vec<_> = q.trozos.iter().map(|t| (t.cont.largo(), t.prop.negrita)).collect();
    assert_eq!(v, [(4, false), (5, true), (13, false)]);
    e.estilo_caracter((en(&e, 1, 0), en(&e, 1, 4)), Some(&id)).unwrap();
    assert!(e.parrafo(en(&e, 1, 0).p).unwrap().trozos[0].prop.negrita);
    // Deleting it leaves the texts without it.
    e.borrar_estilo(s, &id).unwrap();
    assert!(e.lista_estilos().iter().all(|x| x.id != id));
    assert!(!e.parrafo(en(&e, 1, 0).p).unwrap().trozos[0].prop.negrita);
    let (r, x) = releido(&mut e, "word/document.xml");
    assert!(!x.contains("rStyle"));
    assert_eq!(textos(&r), ["una frase con énfasis", "otra"]);
    e.deshacer(false).unwrap();
    assert!(e.parrafo(en(&e, 1, 0).p).unwrap().trozos[0].prop.negrita);
    // Word's own ones are not deleted.
    assert!(e.borrar_estilo(s, "Normal").is_err());
}

#[test]
fn estilos_de_siempre_y_base() {
    let mut e = con(&p("hola"));
    let s = (en(&e, 0, 0), en(&e, 0, 0));
    let t = e.lista_estilos().into_iter().find(|x| x.id == "+heading 2").unwrap();
    let mut d = t.datos.clone();
    d.tam = 30.;
    // Changing one that does not exist creates it first.
    e.modificar_estilo(s, "+heading 2", &d).unwrap();
    let h = e.lista_estilos().into_iter().find(|x| x.datos.nombre == "Título 2" && !x.id.starts_with('+')).unwrap();
    assert_eq!(h.datos.tam, 30.);
    let mut d = h.datos.clone();
    d.basado = h.id.clone();
    assert!(e.modificar_estilo(s, &h.id, &d).is_err());
    e.parrafos_con(s, &FormatoP::Estilo(h.id.clone())).unwrap();
    assert_eq!(prop(&e, 0).1.tam, 30.);
    assert_eq!(prop(&e, 0).0.esquema, Some(1));
}

fn imagen(nombre: &str) -> String {
    format!("<w:r><w:drawing><wp:inline xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\"><wp:extent cx=\"1270000\" cy=\"635000\"/><wp:docPr id=\"5\" name=\"{nombre}\"/><a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:nvPicPr><pic:cNvPr id=\"0\" name=\"i\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"rIdNo\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>")
}
fn objeto(e: &Editor, k: usize) -> Arc<Objeto> {
    let mut v = vec![];
    for s in &e.doc.secciones {
        parrafos(&s.bloques, &mut |p| {
            for t in &p.trozos {
                if let Cont::Objeto(o) = &t.cont {
                    v.push(o.clone());
                }
            }
        });
    }
    v.swap_remove(k)
}

#[test]
fn objetos_tamano_ajuste_y_sitio() {
    let mut e = con(&format!("<w:p><w:r><w:t xml:space=\"preserve\">uno </w:t></w:r>{}</w:p>{}", imagen("Foto"), p("dos")));
    let s = (en(&e, 0, 0), en(&e, 0, 0));
    let id = e.objeto_en(en(&e, 0, 4)).unwrap();
    assert!(e.objeto_en(en(&e, 0, 2)).is_none());
    let i = e.info_objeto(id).unwrap();
    assert_eq!((i.ancho, i.alto, i.envoltura, i.imagen), (100., 50., Envoltura::EnLinea, true));
    e.tam_objeto(s, id, 200., 100.).unwrap();
    assert_eq!((objeto(&e, 0).ancho, objeto(&e, 0).alto), (200., 100.));
    e.envolver(s, id, Envoltura::Cuadrado).unwrap();
    let o = objeto(&e, 0);
    assert!(o.ancla.as_ref().is_some_and(|a| a.ajuste == Ajuste::Cuadrado && !a.detras));
    e.envolver(s, id, Envoltura::Detras).unwrap();
    assert!(objeto(&e, 0).ancla.as_ref().is_some_and(|a| a.detras && a.ajuste == Ajuste::Ninguno));
    e.mover_objeto(s, id, 150., 0, 20.).unwrap();
    let a = objeto(&e, 0).ancla.clone().unwrap();
    assert_eq!((a.h, a.v), ((Respecto::Pagina, Donde::Desplazado(150.)), (Respecto::Texto, Donde::Desplazado(20.))));
    // To the other paragraph: it goes with it.
    let otro = en(&e, 1, 0).p;
    e.mover_objeto(s, id, 50., otro, 0.).unwrap();
    assert!(e.parrafo(otro).unwrap().trozos.iter().any(|t| matches!(t.cont, Cont::Objeto(_))));
    assert_eq!(textos(&e)[0], "uno ");
    e.poner_alternativo(s, id, "Un gato").unwrap();
    e.borde_objeto(s, id, Some((2., 0xFF0000))).unwrap();
    e.recortar_objeto(s, id, [0.1, 0., 0.1, 0.]).unwrap();
    let i = e.info_objeto(id).unwrap();
    assert_eq!((i.alternativo.as_str(), i.borde, i.ancho.round()), ("Un gato", Some((2., 0xFF0000)), 160.));
    e.envolver(s, id, Envoltura::EnLinea).unwrap();
    assert!(objeto(&e, 0).ancla.is_none());
    let (r, x) = releido(&mut e, "word/document.xml");
    assert!(x.contains("descr=\"Un gato\"") && x.contains("srcRect") && !x.contains("wp:anchor"));
    assert_eq!(textos(&r), textos(&e));
    while e.deshacer(false).is_some() {}
    assert_eq!(e.info_objeto(e.objeto_en(en(&e, 0, 4)).unwrap()).unwrap().ancho, 100.);
}

#[test]
fn formas_y_cuadros_nuevos() {
    let mut e = con(&p("texto"));
    let s = (en(&e, 0, 5), en(&e, 0, 5));
    let f = FormaNueva { tipo: TipoForma::Redondeado, relleno: Some(0x00FF00), contorno: Some((1., 0)), texto: "dentro".into(), ancho: 120., alto: 60., x: Some(100.), y: 10. };
    let s = e.insertar_forma(s, &f).unwrap();
    let o = objeto(&e, 0);
    assert!(matches!(&o.dibujo, Dibujo::Figura { geometria, fondo: Some(0x00FF00), .. } if &**geometria == "roundRect"));
    assert!(textos(&e).contains(&"dentro".to_string()));
    let c = FormaNueva { tipo: TipoForma::Cuadro, relleno: Some(0xFFFFFF), contorno: Some((0.75, 0)), texto: "a\nb".into(), ancho: 100., alto: 50., x: None, y: 0. };
    e.insertar_forma(s, &c).unwrap();
    assert!(matches!(&objeto(&e, 1).dibujo, Dibujo::Caja { .. }));
    let id = e.objeto_en(Sitio { p: s.0.p, i: 5 }).unwrap();
    e.relleno_objeto(s, id, None).unwrap();
    assert!(matches!(&objeto(&e, 0).dibujo, Dibujo::Figura { fondo: None, .. }));
    let (r, x) = releido(&mut e, "word/document.xml");
    assert!(x.contains("roundRect") && x.contains("wps:txbx"));
    assert_eq!(textos(&r), textos(&e));
}

#[test]
fn esquema_y_capitulos() {
    let h = |n: u8, t: &str| format!("<w:p><w:pPr><w:outlineLvl w:val=\"{n}\"/></w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>");
    let tabla = "<w:tbl><w:tr><w:tc><w:p><w:r><w:t>celda</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";
    let doc = format!("{}{}{}<w:p><w:bookmarkStart w:id=\"1\" w:name=\"aqui\"/><w:r><w:t>b</w:t></w:r><w:bookmarkEnd w:id=\"1\"/></w:p>{}{}{}{}", h(0, "Uno"), p("a"), h(1, "Uno.1"), tabla, h(0, "Dos"), p("c"), p("d"));
    let mut e = con(&doc);
    let v = e.esquema();
    let t: Vec<_> = v.iter().map(|x| (x.tipo, x.texto.as_str())).collect();
    assert_eq!(t, [(TipoEntrada::Titulo(0), "Uno"), (TipoEntrada::Titulo(1), "Uno.1"), (TipoEntrada::Marcador, "aqui"), (TipoEntrada::Tabla, "Tabla 1 (1×1): celda"), (TipoEntrada::Titulo(0), "Dos")]);
    assert!(v.windows(2).all(|w| w[0].orden <= w[1].orden));
    let s = (e.inicio(), e.inicio());
    let dos = v[4].sitio.p;
    e.mover_capitulo(s, dos, -1).unwrap();
    assert_eq!(textos(&e), ["Dos", "c", "d", "Uno", "a", "Uno.1", "b", "celda"]);
    assert!(e.mover_capitulo(s, dos, -1).is_err());
    e.mover_capitulo(s, dos, 1).unwrap();
    assert_eq!(textos(&e)[0], "Uno");
    e.deshacer(false).unwrap();
    assert_eq!(textos(&e)[0], "Dos");
    let (r, _) = releido(&mut e, "word/document.xml");
    assert_eq!(textos(&r), textos(&e));
}

#[test]
fn objetos_borrar_mover_y_texto() {
    let mut e = con(&format!("<w:p><w:r><w:t xml:space=\"preserve\">uno </w:t></w:r>{}<w:r><w:t>dos</w:t></w:r></w:p>{}", imagen("Foto"), p("tres")));
    let s = (en(&e, 0, 0), en(&e, 0, 0));
    let id = e.objeto_en(en(&e, 0, 4)).unwrap();
    // To the end of its own paragraph, and then to the other one.
    let s2 = e.mover_en_linea(s, id, en(&e, 0, 8)).unwrap();
    assert_eq!(s2.0.i, 8);
    assert_eq!((e.objeto_en(en(&e, 0, 7)).is_some(), textos(&e)[0].as_str()), (true, "uno dos\u{1}"));
    e.mover_en_linea(s, id, en(&e, 1, 2)).unwrap();
    let id = e.objeto_en(en(&e, 1, 2)).unwrap();
    assert!(e.datos_imagen(id).is_none(), "the test image has no data");
    e.borrar_objeto(s, id).unwrap();
    assert!(objetos(&e).is_empty());
    e.deshacer(false).unwrap();
    assert_eq!(objetos(&e).len(), 1);
    let f = FormaNueva { tipo: TipoForma::Cuadro, relleno: None, contorno: None, texto: "a\nb".into(), ancho: 50., alto: 50., x: None, y: 0. };
    e.insertar_forma(s, &f).unwrap();
    let c = e.objeto_en(en(&e, 0, 0)).unwrap();
    assert_eq!(e.texto_forma(c).as_deref(), Some("a\nb"));
    e.poner_texto_forma(s, c, "hola\nmundo\n!").unwrap();
    assert_eq!(e.texto_forma(c).as_deref(), Some("hola\nmundo\n!"));
    let (r, _) = releido(&mut e, "word/document.xml");
    assert_eq!(textos(&r), textos(&e));
}
fn objetos(e: &Editor) -> Vec<Arc<Objeto>> {
    let mut v = vec![];
    for s in &e.doc.secciones {
        parrafos(&s.bloques, &mut |p| {
            for t in &p.trozos {
                if let Cont::Objeto(o) = &t.cont {
                    v.push(o.clone());
                }
            }
        });
    }
    v
}

fn tabla_xml(filas: &[&[&str]]) -> String {
    let n = filas[0].len();
    let mut s = format!("<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/></w:tblPr><w:tblGrid>{}</w:tblGrid>", "<w:gridCol w:w=\"2000\"/>".repeat(n));
    for f in filas {
        s.push_str("<w:tr>");
        for c in *f {
            s.push_str(&format!("<w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/></w:tcPr><w:p><w:r><w:t>{c}</w:t></w:r></w:p></w:tc>"));
        }
        s.push_str("</w:tr>");
    }
    s + "</w:tbl>"
}
/// Texts of the table, row by row.
fn rejilla(e: &Editor) -> Vec<Vec<String>> {
    let mut v = vec![];
    for s in &e.doc.secciones {
        for b in &s.bloques {
            if let Bloque::Tabla(t) = b {
                for f in &t.filas {
                    v.push(f.celdas.iter().map(|c| c.bloques.iter().map(|b| if let Bloque::Parrafo(p) = b { p.texto() } else { String::new() }).collect::<Vec<_>>().join("/")).collect());
                }
            }
        }
    }
    v
}

#[test]
fn tablas_antes_combinar_y_dividir() {
    let mut e = con(&format!("{}{}", tabla_xml(&[&["a", "b"], &["c", "d"]]), p("fin")));
    let c = en(&e, 3, 0);
    e.tabla_antes(c, false).unwrap();
    assert_eq!(rejilla(&e), [["a", "b"], ["", ""], ["c", "d"]]);
    let c = en(&e, 0, 0);
    e.tabla_antes(c, true).unwrap();
    assert_eq!(rejilla(&e)[0], ["", "a", "b"]);
    // a and b in one cell.
    let (a, b) = (en(&e, 1, 0), en(&e, 2, 0));
    e.combinar_celdas((a, b)).unwrap();
    assert_eq!(rejilla(&e)[0], ["", "a/b"]);
    assert_eq!(e.doc.secciones[0].bloques.iter().find_map(|b| if let Bloque::Tabla(t) = b { Some(t.filas[0].celdas[1].columnas) } else { None }), Some(2));
    let a = en(&e, 1, 0);
    e.dividir_celda(a).unwrap();
    assert_eq!(rejilla(&e)[0], ["", "a/b", ""]);
    // Down a column: the empty cell of the middle row and c.
    let (x, y) = (en(&e, 5, 0), en(&e, 8, 0));
    assert_eq!(e.parrafo(y.p).unwrap().texto(), "c");
    e.combinar_celdas((x, y)).unwrap();
    assert_eq!(rejilla(&e)[1][1], "/c");
    assert!(e.combinar_celdas((en(&e, 0, 0), en(&e, 9, 0))).is_err(), "not a row or a column");
    let c = en(&e, 0, 0);
    e.anchos_columnas(c, &[50., 100., 150.]).unwrap();
    let t = e.doc.secciones[0].bloques.iter().find_map(|b| if let Bloque::Tabla(t) = b { Some(t.clone()) } else { None }).unwrap();
    assert_eq!(t.rejilla, [50., 100., 150.]);
    assert_eq!(t.filas[2].celdas[0].ancho, Some(50.));
    let (r, _) = releido(&mut e, "word/document.xml");
    assert_eq!(rejilla(&r), rejilla(&e));
    while e.deshacer(false).is_some() {}
    assert_eq!(rejilla(&e), [["a", "b"], ["c", "d"]]);
}

#[test]
fn tablas_propiedades_ordenar_y_convertir() {
    let mut e = con(&format!("{}{}", tabla_xml(&[&["Nombre", "Edad"], &["Luis", "30"], &["Ana", "4"], &["Eva", "12"]]), p("fin")));
    let c = en(&e, 1, 0);
    e.ordenar_tabla(c, 1, false, true).unwrap();
    assert_eq!(rejilla(&e).iter().map(|f| f[0].as_str()).collect::<Vec<_>>(), ["Nombre", "Ana", "Eva", "Luis"]);
    e.ordenar_tabla(c, 0, true, true).unwrap();
    assert_eq!(rejilla(&e).iter().map(|f| f[0].as_str()).collect::<Vec<_>>(), ["Nombre", "Luis", "Eva", "Ana"]);
    let (a, b) = (en(&e, 0, 0), en(&e, 1, 0));
    let p = PropCeldas { sombreado: Some(Some(0xFFE699)), vertical: Some(Vertical::Centro), bordes: Some(BordesCelda::Exterior), cabecera: Some(true), no_partir: Some(true) };
    e.propiedades_celdas((a, b), &p).unwrap();
    let t = e.doc.secciones[0].bloques.iter().find_map(|b| if let Bloque::Tabla(t) = b { Some(t.clone()) } else { None }).unwrap();
    assert_eq!((t.filas[0].celdas[0].fondo, t.filas[0].celdas[1].vertical), (Some(0xFFE699), Vertical::Centro));
    assert!(t.filas[0].cabecera);
    let (r, x) = releido(&mut e, "word/document.xml");
    assert!(x.contains("w:tblHeader") && x.contains("w:cantSplit") && x.contains("w:vAlign"));
    assert_eq!(rejilla(&r), rejilla(&e));
    // Table to text and back.
    let c = en(&e, 0, 0);
    e.tabla_a_texto(c).unwrap();
    assert_eq!(textos(&e)[..2], ["Nombre\tEdad", "Luis\t30"]);
    let (a, b) = (en(&e, 0, 0), en(&e, 3, 0));
    e.texto_a_tabla((a, b)).unwrap();
    assert_eq!(rejilla(&e), [["Nombre", "Edad"], ["Luis", "30"], ["Eva", "12"], ["Ana", "4"]]);
    let (r, _) = releido(&mut e, "word/document.xml");
    assert_eq!(rejilla(&r), rejilla(&e));
}

#[test]
fn columnas_y_color_de_pagina() {
    let mut e = con(&format!("{}{}", p("uno"), p("dos")));
    let c = en(&e, 0, 0);
    e.columnas_seccion((c, c), 2).unwrap();
    assert_eq!(e.doc.secciones[0].columnas, 2);
    e.color_pagina((c, c), Some(0xDEEAF6)).unwrap();
    assert_eq!(e.doc.fondo, Some(0xDEEAF6));
    let (r, x) = releido(&mut e, "word/settings.xml");
    assert!(x.contains("displayBackgroundShape"), "{x}");
    assert_eq!((r.doc.fondo, r.doc.secciones[0].columnas), (Some(0xDEEAF6), 2));
    e.color_pagina((c, c), None).unwrap();
    assert_eq!(e.doc.fondo, None);
    while e.deshacer(false).is_some() {}
    assert_eq!((e.doc.fondo, e.doc.secciones[0].columnas), (None, 1));
}
