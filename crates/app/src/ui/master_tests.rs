//! The master view from the user's side: masters and layouts edited like slides, backgrounds
//! and designs.
use super::*;
use crate::interfaz::pruebas::Banco;
use presentacion::edicion::{ClasePatron, PATRON, TEMAS};

fn presentacion() -> Banco {
    let mut b = Banco::nuevo();
    b.app.nueva_presentacion();
    b.pintar();
    b.app.preparar_laminas().unwrap();
    b.pintar();
    b
}
fn vl(b: &mut Banco) -> &mut VistaLaminas {
    b.app.laminas().expect("no es una presentación")
}
fn tecla(b: &mut Banco, k: Tecla) {
    b.app.tecla(k, Mods::default(), None);
    b.pintar();
}
/// Box of the first placeholder of a kind in what is in view.
fn caja(b: &mut Banco, tipo: &str) -> [f32; 4] {
    b.pintar();
    let v = vl(b);
    let id = v.formas().iter().find(|f| f.marcador.as_deref() == Some(tipo)).map(|f| f.id).expect("marcador");
    v.forma(id).unwrap().caja
}
fn ir_al_patron(b: &mut Banco) {
    let v = vl(b);
    let k = v.editor.as_ref().unwrap().patrones().iter().position(|p| p.clase == ClasePatron::Patron).unwrap();
    v.actual = PATRON + k;
    b.pintar();
}

#[test]
fn el_patron_se_edita_en_el_lienzo() {
    let mut b = presentacion();
    // A "Title and content" slide: its title is where the master's is.
    b.app.hacer(Accion::Proyector(Op::Nueva(1)));
    b.pintar();
    assert_eq!(vl(&mut b).actual, 1);
    let antes = caja(&mut b, "title");
    b.app.hacer(Accion::Proyector(Op::Modo(2)));
    b.pintar();
    assert!(vl(&mut b).en_patron());
    assert!(vl(&mut b).actual >= PATRON, "a layout is in view");
    assert!(vl(&mut b).estado_patron().is_some_and(|s| s.contains(':')));
    // On the master itself, the title moved with the keyboard.
    ir_al_patron(&mut b);
    let en_patron = caja(&mut b, "title");
    tecla(&mut b, Tecla::Tab);
    assert!(!vl(&mut b).sel.is_empty(), "Tab chooses a shape of the master");
    let ids: Vec<u32> = vl(&mut b).formas().iter().filter(|f| f.marcador.as_deref() == Some("title")).map(|f| f.id).collect();
    vl(&mut b).sel = ids;
    for _ in 0..4 {
        tecla(&mut b, Tecla::Aba);
    }
    let movida = caja(&mut b, "title");
    assert!(movida[1] > en_patron[1], "the master's title moved");
    // Slide-only orders say why they do nothing.
    let n = vl(&mut b).num();
    b.app.hacer(Accion::Proyector(Op::Nueva(1)));
    assert_eq!(vl(&mut b).num(), n);
    assert!(vl(&mut b).en_patron());
    // Esc twice: first the choice, then the view.
    tecla(&mut b, Tecla::Esc);
    tecla(&mut b, Tecla::Esc);
    assert!(!vl(&mut b).en_patron());
    assert_eq!(vl(&mut b).actual, 1);
    let despues = caja(&mut b, "title");
    assert!(despues[1] > antes[1], "the slide follows its master: {antes:?} -> {despues:?}");
    // Saved: the master changed, the slide did not need to.
    let bytes = b.app.pestanas[0].bytes().unwrap();
    assert_eq!(Editor::nuevo(bytes).unwrap().num(), 2);
    // Undo brings the master back.
    b.app.hacer(Accion::Deshacer);
    b.pintar();
    let deshecha = caja(&mut b, "title");
    assert!(deshecha[1] < despues[1]);
}

#[test]
fn fondo_de_la_diapositiva_y_de_todas() {
    let mut b = presentacion();
    b.app.hacer(Accion::Proyector(Op::Patron(OpP::Fondo(Some(0x1F3864)))));
    let col = |b: &mut Banco, i: usize| vl(b).editor.as_mut().unwrap().color_fondo(i);
    assert_eq!(col(&mut b, 0), Some(0x1F3864));
    b.app.hacer(Accion::Proyector(Op::Patron(OpP::FondoTodas)));
    assert_eq!(col(&mut b, 0), None, "the slide takes it from its master");
    let master = {
        let v = vl(&mut b);
        let e = v.editor.as_mut().unwrap();
        let k = e.patron_de(0).unwrap();
        PATRON + e.patrones()[k - PATRON].patron
    };
    assert_eq!(col(&mut b, master), Some(0x1F3864));
    // A new slide gets it too.
    b.app.hacer(Accion::Proyector(Op::Nueva(1)));
    b.pintar();
    assert_eq!(col(&mut b, 1), None);
    // One undo step for all of it.
    b.app.hacer(Accion::Deshacer);
    b.app.hacer(Accion::Deshacer);
    assert_eq!(col(&mut b, 0), Some(0x1F3864));
    assert_ne!(col(&mut b, master), Some(0x1F3864));
    // The menu lists the colours.
    b.app.hacer(Accion::Proyector(Op::Patron(OpP::MenuFondo)));
    assert!(b.app.menu.is_some());
}

#[test]
fn colores_y_fuentes_de_un_diseno() {
    let mut b = presentacion();
    b.app.hacer(Accion::Proyector(Op::Patron(OpP::MenuTema)));
    assert!(b.app.menu.is_some());
    b.app.menu = None;
    b.app.hacer(Accion::Proyector(Op::Patron(OpP::Tema(1))));
    let bytes = b.app.pestanas[0].bytes().unwrap();
    let mut p = ooxml::Paquete::de_bytes(bytes).unwrap();
    // The slide master's theme, not the notes master's.
    let temas: Vec<String> = p.nombres().filter(|n| n.contains("theme/theme") && n.ends_with(".xml")).map(String::from).collect();
    let x = temas.iter().map(|n| String::from_utf8(p.parte(n).unwrap()).unwrap()).find(|x| !x.contains("name=\"Notas\"")).unwrap();
    assert!(x.contains(&format!("{:06X}", TEMAS[1].1[4])), "accent 1 of the design");
    assert!(x.contains(TEMAS[1].2));
}

#[test]
fn una_imagen_de_fondo() {
    let mut b = presentacion();
    let png: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 0x90, 0x77, 0x53, 0xDE, 0, 0, 0, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0, 0, 0x03, 0x01, 0x01, 0, 0x18, 0xDD, 0x8D, 0xB0, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let ruta = std::env::temp_dir().join(format!("oficina-fondo-{}.png", std::process::id()));
    std::fs::write(&ruta, png).unwrap();
    let id = b.app.pestanas[0].id;
    let o = b.app.hacer(Accion::Proyector(Op::Patron(OpP::FondoImagen)));
    assert_eq!(o, Some(Orden2::Imagen(id)));
    b.app.imagen_laminas(id, ruta.clone());
    std::fs::remove_file(&ruta).unwrap();
    assert!(vl(&mut b).sel.is_empty(), "not inserted as a picture");
    let bytes = b.app.pestanas[0].bytes().unwrap();
    let p = ooxml::Paquete::de_bytes(bytes).unwrap();
    assert!(p.nombres().any(|n| n.starts_with("ppt/media/fondo")));
}

#[test]
fn el_patron_editado_pasa_por_odp() {
    let mut b = presentacion();
    b.app.hacer(Accion::Proyector(Op::Nueva(1)));
    b.app.hacer(Accion::Proyector(Op::Patron(OpP::Fondo(Some(0x1F3864)))));
    b.app.hacer(Accion::Proyector(Op::Patron(OpP::FondoTodas)));
    b.app.hacer(Accion::Proyector(Op::Patron(OpP::Tema(3))));
    // A box on the master, moved title.
    b.app.hacer(Accion::Proyector(Op::Modo(2)));
    ir_al_patron(&mut b);
    let ids: Vec<u32> = vl(&mut b).formas().iter().filter(|f| f.marcador.as_deref() == Some("title")).map(|f| f.id).collect();
    vl(&mut b).sel = ids;
    for _ in 0..6 {
        tecla(&mut b, Tecla::Aba);
    }
    let y_patron = caja(&mut b, "title")[1];
    tecla(&mut b, Tecla::Esc);
    tecla(&mut b, Tecla::Esc);
    let y_diapo = caja(&mut b, "title")[1];
    let bytes = b.app.pestanas[0].bytes().unwrap();
    let odp = odf::laminas::de_pptx(&bytes).unwrap();
    let vuelta = odf::laminas::a_pptx(&odp.bytes).unwrap();
    let mut e = Editor::nuevo(vuelta.bytes).unwrap();
    assert_eq!(e.num(), 2);
    let k = e.patron_de(1).unwrap();
    let master = PATRON + e.patrones()[k - PATRON].patron;
    let fondo = e.color_fondo(master).or_else(|| e.color_fondo(k)).or_else(|| e.color_fondo(1));
    assert_eq!(fondo, Some(0x1F3864), "background kept through ODP");
    let mut f = std::mem::take(&mut b.app.fuentes);
    let formas = e.dibujar(1, &mut f).unwrap().1;
    b.app.fuentes = f;
    let t = formas.iter().find(|x| x.marcador.as_deref() == Some("title")).expect("title");
    assert!((t.caja[1] - y_diapo).abs() < 1., "title where the master put it: {} vs {y_diapo} ({y_patron})", t.caja[1]);
}

#[test]
fn encabezado_y_pie_de_pagina() {
    use super::super::dialogo::Act;
    use presentacion::edicion::{FechaPie, Pie};
    let mut b = presentacion();
    b.app.hacer(Accion::Proyector(Op::Nueva(1)));
    b.app.hacer(Accion::Proyector(Op::Nueva(1)));
    b.app.hacer(Accion::Proyector(Op::Patron(OpP::Pie)));
    assert!(b.app.dialogo.is_some());
    b.pintar();
    for k in [10, 11, 13, 14] {
        b.app.hacer(Accion::Dialogo(Act::Marcar(k)));
        b.pintar();
    }
    // The date is fixed now: a field to write it, and the footer text.
    b.app.dialogo.as_mut().unwrap().poner(12, "Lunes");
    for c in "Mi curso".chars() {
        b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
    }
    b.app.tecla(Tecla::Intro, Mods::default(), None);
    assert!(b.app.dialogo.is_none(), "{:?}", b.app.pestanas[0].nota);
    let pie = |b: &mut Banco, i: usize| vl(b).editor.as_mut().unwrap().pie(i);
    let esperado = Pie { fecha: Some(FechaPie::Fija("Lunes".into())), numero: true, texto: Some("Mi curso".into()) };
    assert_eq!(pie(&mut b, 0), Pie::default(), "not on the title slide");
    assert_eq!(pie(&mut b, 1), esperado);
    assert_eq!(pie(&mut b, 2), esperado);
    // Only on this one, from the dialog's button: the number goes.
    b.app.hacer(Accion::Proyector(Op::Patron(OpP::Pie)));
    b.app.hacer(Accion::Dialogo(Act::Marcar(13)));
    b.app.hacer(Accion::Dialogo(Act::Boton(17)));
    assert!(b.app.dialogo.is_none());
    assert!(!pie(&mut b, 2).numero && pie(&mut b, 1).numero);
    // Through ODP and back.
    let bytes = b.app.pestanas[0].bytes().unwrap();
    let odp = odf::laminas::de_pptx(&bytes).unwrap();
    let mut e = Editor::nuevo(odf::laminas::a_pptx(&odp.bytes).unwrap().bytes).unwrap();
    assert_eq!(e.pie(1), esperado);
    assert_eq!(e.pie(0), Pie::default());
    // An automatic date stays automatic.
    let auto = Pie { fecha: Some(FechaPie::Auto), ..esperado.clone() };
    e.poner_pie(&[1], &auto, false).unwrap();
    let odp = odf::laminas::de_pptx(&e.bytes().unwrap()).unwrap();
    let mut e = Editor::nuevo(odf::laminas::a_pptx(&odp.bytes).unwrap().bytes).unwrap();
    assert_eq!(e.pie(1), auto);
    // Not from the master view.
    b.app.hacer(Accion::Proyector(Op::Modo(2)));
    b.app.hacer(Accion::Proyector(Op::Patron(OpP::Pie)));
    assert!(b.app.dialogo.is_none());
}

#[test]
fn enfasis_trayectoria_y_con_la_anterior() {
    use presentacion::animacion::{Efecto, Inicio};
    let mut b = presentacion();
    // Something written in the title, so that the shape draws.
    let id = vl(&mut b).formas().iter().find(|f| f.marcador.as_deref() == Some("ctrTitle")).unwrap().id;
    let f = vl(&mut b).forma(id).unwrap().clone();
    let c = vl(&mut b).a_pantalla(Some(&f), (f.caja[0] + f.caja[2] / 2., f.caja[1] + f.caja[3] / 2.));
    b.clic(c.0, c.1);
    for ch in "Hola".chars() {
        b.app.tecla(Tecla::Letra(ch.to_ascii_lowercase()), Mods::default(), Some(&ch.to_string()));
    }
    tecla(&mut b, Tecla::Esc);
    b.pintar();
    vl(&mut b).sel = vec![id];
    b.app.hacer(Accion::Proyector(Op::Patron(OpP::Enfasis(0))));
    vl(&mut b).sel = vec![id];
    b.app.hacer(Accion::Proyector(Op::Patron(OpP::Enfasis(2))));
    b.app.hacer(Accion::Proyector(Op::MenuAnimacion));
    assert!(b.app.menu.is_some());
    b.app.menu = None;
    vl(&mut b).sel = vec![id];
    b.app.hacer(Accion::Proyector(Op::Patron(OpP::Inicio(2))));
    let p = vl(&mut b).editor.as_mut().unwrap().efectos(0);
    assert_eq!(p.len(), 1, "{p:?}");
    assert_eq!(p[0].iter().map(|a| (a.efecto, a.inicio)).collect::<Vec<_>>(), [(Efecto::Pulso, Inicio::Clic), (Efecto::Trayecto(250, 0), Inicio::TrasAnterior)]);
    // In the show, the click plays both and then the shape stays moved.
    assert_eq!(b.app.tecla(Tecla::F5, Mods::default(), None), Some(Orden2::Completa(true)));
    assert_eq!(b.app.pasos_pase(0), 1);
    let x = |b: &mut Banco, c: usize| {
        let p = b.app.pagina_pase(0, c).unwrap();
        p.ordenes.iter().find_map(|o| if let dibujo::Orden::Texto { x, .. } = o { Some(*x) } else { None }).unwrap()
    };
    let (antes, despues) = (x(&mut b, 0), x(&mut b, 1));
    assert!(despues > antes + 100., "{antes} -> {despues}");
    b.app.tecla(Tecla::Der, Mods::default(), None);
    assert!(b.app.animando());
    let mut px = vec![0u32; 640 * 360];
    let mut l = Lienzo::nuevo(&mut px, 640, 360);
    assert!(b.app.pintar_pase(&mut l, 640, 360, 1.));
}

#[test]
fn todas_las_diapositivas_como_png() {
    let mut b = presentacion();
    b.app.hacer(Accion::Proyector(Op::Nueva(1)));
    b.app.hacer(Accion::Proyector(Op::Nueva(1)));
    let Some(Orden2::GuardarComo { nombre, .. }) = b.app.hacer(Accion::Proyector(Op::Patron(OpP::PngTodas))) else { panic!("asks where") };
    assert!(nombre.ends_with(".png"));
    let dir = std::env::temp_dir().join(format!("oficina-png-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let id = b.app.pestanas[0].id;
    b.app.evento(Evento::Guardar(id, Some(dir.join("charla-3.png"))));
    let mut v: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(v, ["charla-1.png", "charla-2.png", "charla-3.png"], "{:?}", b.app.pestanas[0].nota);
    // The next export is of one slide again.
    assert!(!vl(&mut b).extra.png_todas);
}

#[test]
fn diapositivas_que_pasan_solas() {
    let mut b = presentacion();
    b.app.hacer(Accion::Proyector(Op::Nueva(1)));
    vl(&mut b).ir(0).unwrap();
    b.app.hacer(Accion::Proyector(Op::Patron(OpP::Avance(5))));
    b.app.hacer(Accion::Proyector(Op::Patron(OpP::AvanceTodas)));
    assert_eq!(vl(&mut b).editor.as_mut().unwrap().avance(1), Some(5000));
    b.app.hacer(Accion::Proyector(Op::MenuTransicion));
    assert!(b.app.menu.is_some());
    b.app.menu = None;
    // Kept through ODP.
    let bytes = b.app.pestanas[0].bytes().unwrap();
    let odp = odf::laminas::de_pptx(&bytes).unwrap();
    assert_eq!(Editor::nuevo(odf::laminas::a_pptx(&odp.bytes).unwrap().bytes).unwrap().avance(1), Some(5000));
    // A very short time, to see it go on in the show.
    vl(&mut b).editor.as_mut().unwrap().poner_avance(&[0], Some(1)).unwrap();
    assert_eq!(b.app.tecla(Tecla::F5, Mods::default(), None), Some(Orden2::Completa(true)));
    let mut px = vec![0u32; 320 * 180];
    let mut l = Lienzo::nuevo(&mut px, 320, 180);
    b.app.pintar_pase(&mut l, 320, 180, 1.);
    assert!(b.app.proximo_tic_pase().is_some());
    std::thread::sleep(std::time::Duration::from_millis(5));
    b.app.pintar_pase(&mut l, 320, 180, 1.);
    assert_eq!(b.app.pase.as_ref().map(|p| p.i), Some(1));
    // Back to on click.
    b.app.tecla(Tecla::Esc, Mods::default(), None);
    vl(&mut b).ir(0).unwrap();
    b.app.hacer(Accion::Proyector(Op::Patron(OpP::Avance(0))));
    assert_eq!(vl(&mut b).editor.as_mut().unwrap().avance(0), None);
}
