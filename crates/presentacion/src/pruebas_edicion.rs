use super::*;
use crate::transicion::{Dir, Tipo};

fn releer(b: Vec<u8>) -> crate::Presentacion {
    crate::leer(&mut Paquete::de_bytes(b).unwrap(), &mut Fuentes::default(), &mut |_| {}).unwrap()
}
fn parte(b: &[u8], n: &str) -> String {
    let mut q = Paquete::de_bytes(b.to_vec()).unwrap();
    String::from_utf8(q.parte(n).unwrap()).unwrap()
}
/// Primera forma con texto de una diapositiva: (forma, cuerpo).
fn titulo(e: &mut Editor, i: usize) -> (u32, u32) {
    let (_, v) = e.dibujar(i, &mut Fuentes::default()).unwrap();
    let f = v.iter().find(|f| f.texto.is_some()).unwrap();
    (f.id, f.texto.as_ref().unwrap().cuerpo)
}
fn escribir(e: &mut Editor, i: usize, s: &str) {
    let (f, c) = titulo(e, i);
    let fin = PosT { p: 0, i: 0 };
    e.escribir(i, f, c, fin, fin, s, &[]).unwrap();
    e.cerrar_grupo();
}
const P0: PosT = PosT { p: 0, i: 0 };

#[test]
fn nueva_se_guarda_y_se_lee() {
    let mut e = Editor::en_blanco();
    assert_eq!(e.num(), 1);
    assert_eq!(e.disenos().len(), 6);
    assert!(!e.cambiado());
    // Los marcadores vacíos enseñan su texto de ejemplo, que no se guarda.
    let (pag, v) = e.dibujar(0, &mut Fuentes::default()).unwrap();
    assert!(v.iter().any(|f| !f.pista.is_empty() && f.marcador.as_deref() == Some("ctrTitle")), "{:?}", v.iter().map(|f| &f.marcador).collect::<Vec<_>>());
    assert!(pag.textos.is_empty());
    let b = e.bytes().unwrap();
    let p = releer(b.clone());
    assert_eq!(p.paginas.len(), 1);
    assert!(p.avisos.is_empty(), "{:?}", p.avisos);
    assert!(!parte(&b, "ppt/slides/slide1.xml").contains("Haga clic"));
}

#[test]
fn diapositivas_nuevas_duplicadas_movidas_y_borradas() {
    let mut e = Editor::en_blanco();
    escribir(&mut e, 0, "Uno");
    let i = e.nueva_diapositiva(Some(0), 1).unwrap();
    assert_eq!(i, 1);
    escribir(&mut e, 1, "Dos");
    e.poner_notas(1, "Nota de dos\nsegunda línea").unwrap();
    let j = e.duplicar(1).unwrap();
    assert_eq!((j, e.num()), (2, 3));
    assert_eq!(e.notas(2), "Nota de dos\nsegunda línea");
    e.mover_diapositiva(0, 2).unwrap();
    e.ocultar(0, true).unwrap();
    e.poner_transicion(1, Transicion { tipo: Tipo::Empujar, dir: Dir::Izq, ms: 500 }).unwrap();
    let b = e.bytes().unwrap();
    let p = releer(b.clone());
    let textos: Vec<String> = p.paginas.iter().map(|g| g.texto()).collect();
    assert_eq!(textos, ["Dos\n", "Dos\n", "Uno\n"]);
    assert_eq!(p.ocultas, [true, false, false]);
    assert_eq!(p.notas, ["Nota de dos\nsegunda línea", "Nota de dos\nsegunda línea", ""]);
    assert_eq!(p.transiciones[1].tipo, Tipo::Empujar);
    let tipos = parte(&b, "[Content_Types].xml");
    assert!(tipos.contains("/ppt/slides/slide2.xml") && tipos.contains("/ppt/slides/slide3.xml") && tipos.contains("notesSlide"));
    // Borrar quita la parte, sus notas y sus relaciones.
    e.borrar_diapositiva(2).unwrap();
    let b = e.bytes().unwrap();
    let p = releer(b.clone());
    assert_eq!(p.paginas.len(), 2);
    let q = Paquete::de_bytes(b).unwrap();
    assert!(!q.existe("ppt/slides/slide1.xml"), "la original, que era «Uno»");
    assert_eq!(q.nombres().filter(|n| n.starts_with("ppt/notesslides/") && !n.contains("_rels")).count(), 2);
    // Una presentación no se queda sin diapositivas.
    e.borrar_diapositiva(0).unwrap();
    assert!(e.borrar_diapositiva(0).is_err());
}

#[test]
fn deshacer_rehacer_y_marca_de_cambios() {
    let mut e = Editor::en_blanco();
    let (f, c) = titulo(&mut e, 0);
    let mut pos = P0;
    for ch in ["H", "o", "l", "a"] {
        pos = e.escribir(0, f, c, pos, pos, ch, &[]).unwrap().1;
    }
    assert!(e.cambiado());
    assert_eq!(e.texto_entre(0, c, P0, PosT { p: 0, i: 9 }), "Hola");
    // Lo tecleado seguido se deshace de una vez.
    assert!(e.deshacer(false));
    assert_eq!(e.texto_entre(0, c, P0, PosT { p: 0, i: 9 }), "");
    assert!(!e.cambiado());
    assert!(e.deshacer(true));
    assert_eq!(e.texto_entre(0, c, P0, PosT { p: 0, i: 9 }), "Hola");
    e.marcar_guardado();
    assert!(!e.cambiado());
    e.nueva_diapositiva(Some(0), 0).unwrap();
    assert!(e.cambiado());
    e.deshacer(false);
    assert!(!e.cambiado() && e.num() == 1);
    assert_eq!(e.puede(), (true, true));
    // Un cambio nuevo tira lo deshecho.
    e.ocultar(0, true).unwrap();
    assert_eq!(e.puede(), (true, false));
}

#[test]
fn formas_se_mueven_colorean_copian_y_ordenan() {
    let mut e = Editor::en_blanco();
    let r = e.insertar_forma(0, 0, [100., 100., 200., 100.]).unwrap();
    let l = e.insertar_forma(0, 6, [10., 10., 100., 50.]).unwrap();
    let t = e.insertar_cuadro(0, [300., 300., 200., 40.]).unwrap();
    e.poner_cajas(0, &[(r, [50., 60., 70., 80.])]).unwrap();
    e.poner_color(0, &[r], false, Some(0x00FF00)).unwrap();
    e.poner_color(0, &[r], true, None).unwrap();
    e.orden_z(0, &[t], false).unwrap();
    let (_, v) = e.dibujar(0, &mut Fuentes::default()).unwrap();
    let fr = v.iter().find(|f| f.id == r).unwrap();
    assert_eq!(fr.caja, [50., 60., 70., 80.]);
    assert!(v.iter().find(|f| f.id == l).unwrap().linea);
    assert_eq!(v[0].id, t, "al fondo");
    let pag = e.dibujar(0, &mut Fuentes::default()).unwrap().0;
    assert!(pag.ordenes.iter().any(|o| matches!(o, Orden::Figura(f) if matches!(f.relleno, Some(dibujo::figura::Pintura::Liso(0x00FF00, _))))) || pag.ordenes.iter().any(|o| matches!(o, Orden::Rect { color: 0x00FF00, .. })));
    // Copiar y pegar en otra diapositiva, con identificadores nuevos.
    let rec = e.copiar(0, &[(r, fr.caja), (l, [10., 10., 100., 0.])]).unwrap();
    e.nueva_diapositiva(Some(0), 5).unwrap();
    let nuevas = e.pegar(1, &rec).unwrap();
    assert_eq!(nuevas.len(), 2);
    e.borrar_formas(0, &[r]).unwrap();
    let b = e.bytes().unwrap();
    let s1 = parte(&b, "ppt/slides/slide1.xml");
    let s2 = parte(&b, "ppt/slides/slide2.xml");
    assert!(!s1.contains("00FF00") && s2.contains("00FF00"), "{s2}");
    assert!(s2.contains("x=\"635000\" y=\"762000\""), "{s2}");
    let ids: Vec<&str> = s2.split("cNvPr id=\"").skip(1).map(|t| t.split('"').next().unwrap()).collect();
    assert_eq!(ids.len(), 3, "el grupo y las dos pegadas");
    let unicos: BTreeSet<&&str> = ids.iter().collect();
    assert_eq!(ids.len(), unicos.len(), "{ids:?}");
    assert!(releer(b).avisos.is_empty());
}

#[test]
fn texto_con_formato_y_vinetas() {
    let mut e = Editor::en_blanco();
    let (f, c) = titulo(&mut e, 0);
    let (c, pos) = e.escribir(0, f, c, P0, P0, "Hola mundo", &[]).unwrap();
    let (c, pos) = e.partir(0, f, c, pos, pos).unwrap();
    e.escribir(0, f, c, pos, pos, "segunda", &[FormatoT::Negrita(true)]).unwrap();
    e.formatear(0, f, c, PosT { p: 0, i: 5 }, PosT { p: 0, i: 10 }, &FormatoT::Color(Some(0xC00000))).unwrap();
    e.parrafos(0, f, c, 0, 1, FormatoP::Alin(2), &[(0, 0), (0, 0)]).unwrap();
    e.parrafos(0, f, c, 1, 1, FormatoP::Vineta(1), &[(0, 0)]).unwrap();
    e.parrafos(0, f, c, 1, 1, FormatoP::Nivel(1), &[(0, 1)]).unwrap();
    assert_eq!(e.largos(0, c), [10, 7]);
    let b = e.bytes().unwrap();
    let s = parte(&b, "ppt/slides/slide1.xml");
    assert!(s.contains("C00000") && s.contains("b=\"1\"") && s.contains("algn=\"r\"") && s.contains("lvl=\"1\"") && s.contains("buChar"), "{s}");
    let p = releer(b);
    assert_eq!(p.paginas[0].texto(), "Hola mundo\n•\tsegunda\n");
    // Escribir en una forma sin texto le crea el cuerpo.
    let r = e.insertar_forma(0, 2, [0., 0., 100., 100.]).unwrap();
    let (c2, _) = e.escribir(0, r, 0, P0, P0, "Dentro", &[]).unwrap();
    assert_ne!(c2, 0);
    let (o, fv) = e.dibujar_forma(0, r, &mut Fuentes::default()).unwrap();
    assert_eq!(fv.id, r);
    assert!(o.iter().any(|o| matches!(o, Orden::Texto { .. })));
}

#[test]
fn enlaces_se_ponen_leen_y_quitan() {
    let mut e = Editor::en_blanco();
    let (f, c) = titulo(&mut e, 0);
    let (c, _) = e.escribir(0, f, c, P0, P0, "Ver la web", &[]).unwrap();
    let (a, b) = (PosT { p: 0, i: 4 }, PosT { p: 0, i: 10 });
    let c = e.enlazar(0, f, c, a, b, Some("https://example.org/a?b=1&c=2")).unwrap();
    assert_eq!(e.enlace_en(0, c, PosT { p: 0, i: 6 }).as_deref(), Some("https://example.org/a?b=1&c=2"));
    assert_eq!(e.enlace_en(0, c, PosT { p: 0, i: 2 }), None);
    assert_eq!(e.tramo_enlace(0, c, PosT { p: 0, i: 10 }).map(|x| (x.1, x.2)), Some((a, b)), "at its end too");
    let bytes = e.bytes().unwrap();
    let rels = parte(&bytes, "ppt/slides/_rels/slide1.xml.rels");
    assert!(rels.contains("TargetMode=\"External\"") && rels.contains("relationships/hyperlink"), "{rels}");
    let p = releer(bytes);
    assert_eq!(p.paginas[0].enlaces.len(), 1);
    assert_eq!(&*p.paginas[0].enlaces[0].destino, "https://example.org/a?b=1&c=2");
    // One step to undo, and taking it away.
    assert!(e.deshacer(false));
    assert_eq!(e.enlace_en(0, c, PosT { p: 0, i: 6 }), None);
    assert!(e.deshacer(true));
    e.enlazar(0, f, c, a, b, None).unwrap();
    assert_eq!(e.enlace_en(0, c, PosT { p: 0, i: 6 }), None);
    assert!(releer(e.bytes().unwrap()).paginas[0].enlaces.is_empty());
}

#[test]
fn imagen_y_tabla() {
    let mut e = Editor::en_blanco();
    // PNG de 1×1.
    let png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0D, 0x0A, 0x2D, 0xB4, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82];
    let n = e.hechos.len();
    e.insertar_imagen(0, png, "png", 400, 300).unwrap();
    assert_eq!(e.hechos.len(), n + 1, "relación e imagen en un solo paso");
    e.insertar_tabla(0, 2, 3).unwrap();
    let b = e.bytes().unwrap();
    let q = Paquete::de_bytes(b.clone()).unwrap();
    assert!(q.existe("ppt/media/imagen1.png"));
    assert!(parte(&b, "ppt/slides/_rels/slide1.xml.rels").contains("../media/imagen1.png"));
    assert!(parte(&b, "[Content_Types].xml").contains("image/png"));
    let p = releer(b);
    assert!(p.paginas[0].ordenes.iter().any(|o| matches!(o, Orden::Imagen { .. })));
    e.deshacer(false);
    e.deshacer(false);
    assert!(!e.cambiado());
}

#[test]
fn lo_que_no_se_entiende_se_copia_tal_cual() {
    let mut q = plantilla::nueva();
    q.poner("customXml/item1.xml", b"<raro xmlns='x'><dato/></raro>".to_vec());
    let b0 = q.escribir().unwrap();
    let mut e = Editor::nuevo(b0.clone()).unwrap();
    escribir(&mut e, 0, "Algo");
    let b = e.bytes().unwrap();
    assert_eq!(parte(&b, "customXml/item1.xml"), "<raro xmlns='x'><dato/></raro>");
    assert_eq!(parte(&b, "ppt/slideMasters/slideMaster1.xml"), parte(&b0, "ppt/slideMasters/slideMaster1.xml"));
    // Guardar dos veces seguidas da lo mismo.
    assert_eq!(b, e.bytes().unwrap());
}

#[test]
fn notas_sin_patron_de_notas() {
    let mut q = plantilla::nueva();
    // Sin patrón de notas, como algunos archivos hechos por otros programas.
    let pres = String::from_utf8(q.parte("ppt/presentation.xml").unwrap()).unwrap();
    let pres = pres.replace("<p:notesMasterIdLst><p:notesMasterId r:id=\"rId3\"/></p:notesMasterIdLst>", "");
    q.poner("ppt/presentation.xml", pres.into_bytes());
    let r = String::from_utf8(q.parte("ppt/_rels/presentation.xml.rels").unwrap()).unwrap();
    let r = r.replace("<Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster\" Target=\"notesMasters/notesMaster1.xml\"/>", "");
    assert!(!r.contains("notesMaster\""));
    q.poner("ppt/_rels/presentation.xml.rels", r.into_bytes());
    q.borrar("ppt/notesMasters/notesMaster1.xml");
    let mut e = Editor::nuevo(q.escribir().unwrap()).unwrap();
    e.poner_notas(0, "Hola & adiós <3").unwrap();
    let b = e.bytes().unwrap();
    assert_eq!(releer(b.clone()).notas, ["Hola & adiós <3"]);
    assert!(parte(&b, "ppt/presentation.xml").contains("notesMasterIdLst"));
}

#[test]
fn datos_rotos_no_rompen() {
    assert!(Editor::nuevo(b"no es un zip".to_vec()).is_err());
    let mut e = Editor::en_blanco();
    assert!(e.poner_cajas(0, &[(99_999, [0.; 4])]).is_err());
    assert!(!e.cambiado(), "un cambio fallido no deja paso");
    assert!(e.dibujar(7, &mut Fuentes::default()).is_err());
    assert!(e.texto(0, 99_999, 0, false, |_, _, _| ()).is_err());
    e.mover_diapositiva(5, 0).unwrap();
    assert_eq!(relativa("ppt/slides", "ppt/media/a.png"), "../media/a.png");
    assert_eq!(relativa("ppt", "ppt/slides/s.xml"), "slides/s.xml");
}
