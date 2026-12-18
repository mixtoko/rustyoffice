use super::*;
use dibujo::Fuentes;

/// A new presentation with its masters listed.
fn en_blanco() -> Editor {
    let mut e = Editor::en_blanco();
    e.asegurar_patrones();
    e
}
fn releer(b: Vec<u8>) -> crate::Presentacion {
    crate::leer(&mut Paquete::de_bytes(b).unwrap(), &mut Fuentes::default(), &mut |_| {}).unwrap()
}
fn parte(b: &[u8], n: &str) -> String {
    let mut q = Paquete::de_bytes(b.to_vec()).unwrap();
    String::from_utf8(q.parte(n).unwrap()).unwrap()
}
/// Box of the placeholder of a type on a slide or pseudo-slide.
fn caja(e: &mut Editor, i: usize, tipo: &str) -> [f32; 4] {
    let (_, v) = e.dibujar(i, &mut Fuentes::default()).unwrap();
    v.iter().find(|f| f.marcador.as_deref() == Some(tipo)).unwrap_or_else(|| panic!("{tipo}: {:?}", v.iter().map(|f| &f.marcador).collect::<Vec<_>>())).caja
}
fn id_de(e: &mut Editor, i: usize, tipo: &str) -> u32 {
    let (_, v) = e.dibujar(i, &mut Fuentes::default()).unwrap();
    v.iter().find(|f| f.marcador.as_deref() == Some(tipo)).unwrap().id
}

#[test]
fn lista_de_patrones_disenos_y_temas() {
    let e = en_blanco();
    let v = e.patrones();
    assert_eq!(v.iter().filter(|x| x.clase == Clase::Patron).count(), 1);
    assert_eq!(v.iter().filter(|x| x.clase == Clase::Diseno).count(), 6);
    assert_eq!(v.iter().filter(|x| x.clase == Clase::Tema).count(), 1);
    assert_eq!(v[0].clase, Clase::Patron);
    assert!(v[1..7].iter().all(|x| x.patron == 0));
    assert_eq!(v[1].nombre, "Diapositiva de título");
}

#[test]
fn mover_el_titulo_del_patron_mueve_el_de_las_diapositivas() {
    let mut e = en_blanco();
    // "Título y objetos" inherits the title's place from the master.
    let i = e.nueva_diapositiva(Some(0), 1).unwrap();
    let antes = caja(&mut e, i, "title");
    let ver = e.version(i);
    let id = id_de(&mut e, PATRON, "title");
    let c = caja(&mut e, PATRON, "title");
    assert_eq!(c, antes);
    e.poner_cajas(PATRON, &[(id, [c[0] + 50., c[1] + 20., c[2] - 100., c[3]])]).unwrap();
    assert_ne!(e.version(i), ver, "every slide is drawn again");
    let despues = caja(&mut e, i, "title");
    assert!((despues[0] - antes[0] - 50.).abs() < 0.1 && (despues[1] - antes[1] - 20.).abs() < 0.1, "{antes:?} {despues:?}");
    // The layout in between shows it too.
    let k = e.patron_de(i).unwrap();
    assert!((caja(&mut e, k, "title")[0] - despues[0]).abs() < 0.1);
    let b = e.bytes().unwrap();
    assert!(parte(&b, "ppt/slideMasters/slideMaster1.xml").contains(&format!("x=\"{}\"", emu(c[0] + 50.))));
    // Undone, the original master comes back, also in what is saved.
    assert!(e.deshacer(false));
    assert_eq!(caja(&mut e, i, "title"), antes);
    let b2 = e.bytes().unwrap();
    assert!(!parte(&b2, "ppt/slideMasters/slideMaster1.xml").contains(&format!("x=\"{}\"", emu(c[0] + 50.))));
    assert!(e.deshacer(true));
    assert_eq!(caja(&mut e, i, "title"), despues);
}

#[test]
fn un_cuadro_en_el_patron_sale_en_todas() {
    let mut e = en_blanco();
    e.nueva_diapositiva(Some(0), 4).unwrap();
    let id = e.insertar_cuadro(PATRON, [20., 20., 200., 30.]).unwrap();
    let (_, v) = e.dibujar(PATRON, &mut Fuentes::default()).unwrap();
    let c = v.iter().find(|f| f.id == id).and_then(|f| f.texto.as_ref()).map(|t| t.cuerpo).unwrap();
    e.escribir(PATRON, id, c, PosT::default(), PosT::default(), "Logo", &[]).unwrap();
    let b = e.bytes().unwrap();
    let p = releer(b);
    // Not on the title slide's layout? It shows the master's shapes too.
    assert!(p.paginas.iter().all(|g| g.texto().contains("Logo")), "{:?}", p.paginas.iter().map(|g| g.texto()).collect::<Vec<_>>());
}

#[test]
fn fondo_de_diapositiva_y_de_patron() {
    let mut e = en_blanco();
    e.nueva_diapositiva(Some(0), 1).unwrap();
    e.poner_fondo(PATRON, Fondo::Color(0x203040)).unwrap();
    e.poner_fondo(0, Fondo::Color(0xFFEE00)).unwrap();
    assert_eq!(e.color_fondo(0), Some(0xFFEE00));
    let color = |p: &Pagina| match p.ordenes.first() {
        Some(Orden::Rect { color, .. }) => *color,
        o => panic!("{o:?}"),
    };
    let f = &mut Fuentes::default();
    assert_eq!(color(&e.pagina(0, f).unwrap()), 0xFFEE00);
    assert_eq!(color(&e.pagina(1, f).unwrap()), 0x203040);
    e.poner_fondo(0, Fondo::Heredado).unwrap();
    assert_eq!(color(&e.pagina(0, f).unwrap()), 0x203040);
    assert_eq!(e.color_fondo(0), None);
    // A picture as background.
    let png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0D, 0x0A, 0x2D, 0xB4, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82];
    e.poner_fondo(1, Fondo::Imagen(png, "png".into())).unwrap();
    assert!(e.pagina(1, f).unwrap().ordenes.iter().any(|o| matches!(o, Orden::Imagen { .. })));
    let b = e.bytes().unwrap();
    let p = releer(b.clone());
    assert_eq!(color(&p.paginas[0]), 0x203040);
    assert!(parte(&b, "[Content_Types].xml").contains("/ppt/media/fondo1.png") || parte(&b, "[Content_Types].xml").contains("Extension=\"png\""));
    assert!(e.poner_fondo(PATRON + 7, Fondo::Color(0)).is_err(), "a theme has no background");
}

#[test]
fn aplicar_un_tema_cambia_colores_y_fuentes() {
    let mut e = en_blanco();
    e.poner_tema(2).unwrap();
    let b = e.bytes().unwrap();
    let t = parte(&b, "ppt/theme/theme1.xml");
    assert!(t.contains("549E39") && t.contains("typeface=\"Georgia\""), "{t}");
    assert!(t.contains("<a:dk1><a:srgbClr val=\"000000\"/></a:dk1>"));
    assert!(t.find("<a:dk1>").unwrap() < t.find("<a:folHlink>").unwrap());
    assert!(releer(b).avisos.is_empty());
    assert!(e.deshacer(false));
    let b = e.bytes().unwrap();
    assert!(!parte(&b, "ppt/theme/theme1.xml").contains("549E39"));
}

#[test]
fn los_patrones_se_leen_al_necesitarlos_y_sobreviven_a_deshacer() {
    let mut e = Editor::en_blanco();
    assert!(e.patrones().is_empty(), "opening does not parse the masters");
    e.nueva_diapositiva(Some(0), 1).unwrap();
    let k = e.patron_de(1).unwrap();
    assert!(!e.patrones().is_empty());
    // Undoing to a step from before they were listed keeps them drawable.
    assert!(e.deshacer(false));
    assert!(e.dibujar(k, &mut Fuentes::default()).is_ok());
    assert!(e.deshacer(true));
    assert!(e.dibujar(k, &mut Fuentes::default()).is_ok());
}
