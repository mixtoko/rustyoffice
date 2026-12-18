//! Page setup, page borders, odd and even headers and watermarks.
use crate::edicion::*;
use crate::*;
use ooxml::Paquete;

fn con(cuerpo: &str) -> Editor {
    let mut q = crate::nuevo::plantilla();
    q.poner("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{cuerpo}<w:sectPr/></w:body></w:document>").into_bytes());
    Editor::nuevo(q.escribir().unwrap()).unwrap()
}
fn p(s: &str) -> String {
    format!("<w:p><w:r><w:t>{s}</w:t></w:r></w:p>")
}
fn parte(e: &mut Editor, n: &str) -> String {
    let b = e.bytes().unwrap();
    String::from_utf8(Paquete::de_bytes(b).unwrap().parte(n).unwrap().to_vec()).unwrap()
}
fn rotulos(d: &Documento) -> Vec<Rotulo> {
    let mut v = vec![];
    for s in &d.secciones {
        for z in s.cabeceras.iter().flatten() {
            parrafos(z, &mut |p| {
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

#[test]
fn formato_de_pagina_y_hoja_apaisada_en_medio() {
    let mut e = con(&format!("{}{}", p("uno"), p("dos")));
    let s0 = (e.inicio(), e.inicio());
    let mut d = DatosPagina::de(&e.doc.secciones[0]);
    d.ancho = 419.5;
    d.alto = 595.3;
    d.margen = [50., 40., 60., 30.];
    d.dist_cabecera = 20.;
    d.dist_pie = 25.;
    d.num_formato = "lowerRoman".into();
    d.num_inicial = Some(3);
    d.vertical = Vertical::Centro;
    e.formato_pagina(s0, &d).unwrap();
    let s = &e.doc.secciones[0];
    assert_eq!(DatosPagina::de(s), d);
    let x = parte(&mut e, "word/document.xml");
    assert!(x.contains("w:fmt=\"lowerRoman\"") && x.contains("w:start=\"3\"") && x.contains("<w:vAlign w:val=\"center\"/>"), "{x}");
    // Back to plain numbers: nothing left over.
    d.num_formato = "decimal".into();
    d.num_inicial = None;
    d.vertical = Vertical::Arriba;
    e.formato_pagina(s0, &d).unwrap();
    let x = parte(&mut e, "word/document.xml");
    assert!(!x.contains("pgNumType") && !x.contains("vAlign"), "{x}");
    // A landscape page in the middle: section break and then the page of the new section.
    let segundo = e.vecino(e.inicio().p, 1).unwrap();
    let s1 = (Sitio { p: segundo, i: 0 }, Sitio { p: segundo, i: 0 });
    let s1 = e.salto_seccion(s1).unwrap();
    let mut h = DatosPagina::de(&e.doc.secciones[1]);
    (h.ancho, h.alto) = (h.alto, h.ancho);
    e.formato_pagina(s1, &h).unwrap();
    assert_eq!(e.doc.secciones.len(), 2);
    assert!(e.doc.secciones[0].ancho < e.doc.secciones[0].alto && e.doc.secciones[1].ancho > e.doc.secciones[1].alto);
    assert!(parte(&mut e, "word/document.xml").contains("w:orient=\"landscape\""));
    // Wrong sizes are refused without touching anything.
    let mut mal = h.clone();
    mal.margen[1] = 800.;
    assert!(e.formato_pagina(s1, &mal).is_err());
}

#[test]
fn bordes_y_linea_entre_columnas() {
    let mut e = con(&p("uno"));
    let s = (e.inicio(), e.inicio());
    let l = Lado { grosor: 1.5, color: 0x1F4E79, estilo: TipoLado::Doble, espacio: 12. };
    e.bordes_pagina(s, Some(l)).unwrap();
    let sec = &e.doc.secciones[0];
    assert!(sec.bordes_texto && sec.bordes.iter().all(|b| *b == Some(l)), "{:?}", sec.bordes);
    e.columnas(s, 2).unwrap();
    e.linea_columnas(s, true).unwrap();
    assert!(e.doc.secciones[0].linea_columnas && e.doc.secciones[0].columnas == 2);
    let x = parte(&mut e, "word/document.xml");
    assert!(x.contains("w:sep=\"1\"") && x.contains("<w:pgBorders w:offsetFrom=\"text\">"), "{x}");
    // pgBorders goes before cols, as the schema asks.
    assert!(x.find("pgBorders").unwrap() < x.find("w:cols").unwrap());
    e.bordes_pagina(s, None).unwrap();
    e.linea_columnas(s, false).unwrap();
    assert!(e.doc.secciones[0].bordes.iter().all(Option::is_none) && !e.doc.secciones[0].linea_columnas);
}

#[test]
fn pares_e_impares() {
    let mut e = con(&p("uno"));
    let s = (e.inicio(), e.inicio());
    e.pares_impares(s, true).unwrap();
    assert!(e.doc.pares_impares);
    assert!(e.doc.secciones[0].cabeceras[2].is_some() && e.doc.secciones[0].pies[2].is_some());
    assert!(parte(&mut e, "word/settings.xml").contains("<w:evenAndOddHeaders/>"));
    e.pares_impares(s, false).unwrap();
    assert!(!e.doc.pares_impares);
    assert!(!parte(&mut e, "word/settings.xml").contains("evenAndOddHeaders"));
    // Undo puts it back, with its headers.
    e.deshacer(false).unwrap();
    assert!(e.doc.pares_impares);
}

#[test]
fn marca_de_agua() {
    let mut e = con(&p("uno"));
    let s = (e.inicio(), e.inicio());
    assert!(e.marca_agua_actual().is_none());
    let m = MarcaAgua { texto: "BORRADOR".into(), fuente: "Carlito".into(), color: 0xC00000, opacidad: 0.5, diagonal: true };
    e.marca_agua(s, Some(&m)).unwrap();
    let v = rotulos(&e.doc);
    assert_eq!(v.len(), 1, "{v:?}");
    assert!(v[0].marca_agua && v[0].texto == "BORRADOR" && v[0].color == 0xC00000 && (v[0].giro - 45.).abs() < 0.1 && (v[0].opacidad - 0.5).abs() < 0.01, "{v:?}");
    assert_eq!(e.marca_agua_actual(), Some(m.clone()));
    // Changing it replaces it, in every header.
    e.primera_distinta(s, true).unwrap();
    let m2 = MarcaAgua { texto: "CONFIDENCIAL".into(), diagonal: false, ..m };
    e.marca_agua(s, Some(&m2)).unwrap();
    let v = rotulos(&e.doc);
    assert_eq!(v.len(), 2, "{v:?}");
    assert!(v.iter().all(|r| r.texto == "CONFIDENCIAL" && r.giro == 0.));
    // And it survives saving and reading again.
    let b = e.bytes().unwrap();
    let d = Documento::de_paquete(&mut Paquete::de_bytes(b).unwrap()).unwrap();
    assert_eq!(rotulos(&d).len(), 2);
    e.marca_agua(s, None).unwrap();
    assert!(rotulos(&e.doc).is_empty() && e.marca_agua_actual().is_none());
    assert!(e.marca_agua(s, Some(&MarcaAgua { texto: "  ".into(), ..m2 })).is_err());
}

#[test]
fn rotulo_de_word_con_colores_y_opacidad() {
    let cab = r##"<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:v="urn:schemas-microsoft-com:vml"><w:p><w:r><w:pict><v:shape id="PowerPlusWaterMarkObject357" style="position:absolute;width:412pt;height:137pt;rotation:315;z-index:-1;mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin" fillcolor="silver" stroked="f"><v:fill opacity="32768f"/><v:textpath style="font-family:&quot;Times New Roman&quot;;font-size:1pt" string="MUESTRA"/></v:shape></w:pict></w:r></w:p></w:hdr>"##;
    let mut q = crate::nuevo::plantilla();
    q.poner("word/header1.xml", cab.as_bytes().to_vec());
    q.poner("word/_rels/document.xml.rels", b"<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rIdC\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/header\" Target=\"header1.xml\"/></Relationships>".to_vec());
    q.poner("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{}<w:sectPr><w:headerReference w:type=\"default\" r:id=\"rIdC\"/><w:pgBorders><w:top w:val=\"single\" w:sz=\"12\" w:space=\"24\" w:color=\"FF0000\"/></w:pgBorders><w:cols w:num=\"2\" w:sep=\"1\"/></w:sectPr></w:body></w:document>", p("x")).into_bytes());
    let d = Documento::de_paquete(&mut Paquete::de_bytes(q.escribir().unwrap()).unwrap()).unwrap();
    let v = rotulos(&d);
    assert_eq!(v.len(), 1);
    assert_eq!((v[0].color, &*v[0].fuente, v[0].marca_agua), (0xC0C0C0, "Times New Roman", true));
    assert!((v[0].opacidad - 0.5).abs() < 0.01 && (v[0].giro - 45.).abs() < 0.1);
    let s = &d.secciones[0];
    assert!(s.bordes_texto && s.linea_columnas);
    assert_eq!(s.bordes[0].map(|l| (l.grosor, l.color, l.espacio)), Some((1.5, 0xFF0000, 24.)));
    assert!(s.bordes[1].is_none());
    assert!(!d.avisos.iter().any(|a| a.contains("marca de agua")), "{:?}", d.avisos);
}

#[test]
fn tabuladores_con_relleno() {
    let estilo = "<w:p><w:pPr><w:tabs><w:tab w:val=\"left\" w:pos=\"1440\"/></w:tabs></w:pPr><w:r><w:t>a</w:t></w:r></w:p>";
    let mut e = con(estilo);
    let s = (e.inicio(), e.inicio());
    let t = Tabulador { pos: 300., tipo: Alin::Derecha, decimal: false, lider: Some('.') };
    e.tabuladores(s, &[t]).unwrap();
    let p = &e.parrafo(e.inicio().p).unwrap().prop;
    assert_eq!(p.tabs, vec![t]);
    let x = parte(&mut e, "word/document.xml");
    assert!(x.contains("w:val=\"clear\" w:pos=\"1440\"") && x.contains("w:val=\"right\" w:pos=\"6000\" w:leader=\"dot\""), "{x}");
    e.tabuladores(s, &[]).unwrap();
    assert!(e.parrafo(e.inicio().p).unwrap().prop.tabs.is_empty());
}

#[test]
fn parrafo_con_interlineado_exacto_y_saltos() {
    let mut e = con(&p("uno"));
    let s = (e.inicio(), e.inicio());
    let mut d = DatosParrafo::de(&e.parrafo(e.inicio().p).unwrap().prop);
    d.interlinea = Interlinea::Exacto(14.);
    d.juntas = true;
    d.salto_antes = true;
    e.parrafos_con(s, &FormatoP::Datos(d.clone())).unwrap();
    let pr = &e.parrafo(e.inicio().p).unwrap().prop;
    assert_eq!(DatosParrafo::de(pr), d);
    assert!(pr.lineas_juntas && pr.salto_antes && pr.interlinea == Interlinea::Exacto(14.));
    d.interlinea = Interlinea::Minimo(20.);
    e.parrafos_con(s, &FormatoP::Datos(d.clone())).unwrap();
    assert_eq!(e.parrafo(e.inicio().p).unwrap().prop.interlinea, Interlinea::Minimo(20.));
}

#[test]
fn reiniciar_y_seguir_listas() {
    let mut e = con(&format!("{}{}{}{}{}", p("a"), p("b"), p("medio"), p("c"), p("d")));
    let todos = |e: &Editor| {
        let mut v = vec![];
        let mut q = Some(e.inicio().p);
        while let Some(x) = q {
            v.push(x);
            q = e.vecino(x, 1);
        }
        v
    };
    let ps = todos(&e);
    assert_eq!(ps.len(), 5);
    let s = |p: u32| (Sitio { p, i: 0 }, Sitio { p, i: 0 });
    e.parrafos_con((s(ps[0]).0, s(ps[1]).1), &FormatoP::Lista(Some(true))).unwrap();
    e.parrafos_con((s(ps[3]).0, s(ps[4]).1), &FormatoP::Lista(Some(true))).unwrap();
    let marcas = |e: &Editor| todos(e).iter().map(|p| e.parrafo(*p).and_then(|x| x.marca.as_ref().map(|m| m.texto.clone())).unwrap_or_default()).collect::<Vec<_>>();
    assert_eq!(marcas(&e), ["1.", "2.", "", "1.", "2."]);
    e.reiniciar_lista(s(ps[3]), None).unwrap();
    assert_eq!(marcas(&e), ["1.", "2.", "", "3.", "4."]);
    e.reiniciar_lista(s(ps[4]), Some(7)).unwrap();
    assert_eq!(marcas(&e), ["1.", "2.", "", "3.", "7."]);
    assert!(e.reiniciar_lista(s(ps[2]), Some(1)).is_err());
    assert!(e.reiniciar_lista(s(ps[0]), None).is_err());
    // It stays so after saving and opening again.
    let b = e.bytes().unwrap();
    let f = Editor::nuevo(b).unwrap();
    assert_eq!(marcas(&f), ["1.", "2.", "", "3.", "7."]);
}

#[test]
fn leyendas_e_indice_de_ilustraciones() {
    let mut e = con(&format!("{}{}", p("imagen uno"), p("imagen dos")));
    let uno = e.inicio().p;
    let dos = e.vecino(uno, 1).unwrap();
    let s = |p: u32| (Sitio { p, i: 0 }, Sitio { p, i: 0 });
    let textos = |e: &Editor| {
        let mut v = vec![];
        let mut q = Some(e.inicio().p);
        while let Some(x) = q {
            v.push(e.parrafo(x).unwrap().texto());
            q = e.vecino(x, 1);
        }
        v
    };
    e.insertar_leyenda(s(dos), "Ilustración", "Segunda").unwrap();
    e.insertar_leyenda(s(uno), "Ilustración", "Primera").unwrap();
    assert_eq!(textos(&e), ["imagen uno", "Ilustración 1: Primera", "imagen dos", "Ilustración 2: Segunda"]);
    let x = parte(&mut e, "word/document.xml");
    assert!(x.contains("SEQ Ilustración \\* ARABIC"), "{x}");
    let st = parte(&mut e, "word/styles.xml");
    assert!(st.contains("w:val=\"Caption\""), "{st}");
    // The table of figures goes before the cursor and is updated in place.
    let ini = e.inicio().p;
    e.insertar_tabla_ilustraciones(s(ini), "Ilustración", "Índice de ilustraciones", &|_| Some(3)).unwrap();
    let t = textos(&e);
    assert_eq!(t[..3], ["Índice de ilustraciones", "Ilustración 1: Primera\t3", "Ilustración 2: Segunda\t3"]);
    let ini = e.inicio().p;
    e.insertar_tabla_ilustraciones(s(ini), "Ilustración", "Índice de ilustraciones", &|_| Some(4)).unwrap();
    let t = textos(&e);
    assert_eq!(t.len(), 7);
    assert_eq!(t[1], "Ilustración 1: Primera\t4");
    // Undo takes the caption away.
    e.deshacer(false);
    e.deshacer(false);
    e.deshacer(false);
    assert_eq!(textos(&e), ["imagen uno", "imagen dos", "Ilustración 1: Segunda"]);
}
