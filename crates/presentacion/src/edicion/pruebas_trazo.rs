use super::*;
use dibujo::Fuentes;

fn xml(e: &mut Editor, i: usize) -> String {
    String::from_utf8(e.xml(i).unwrap().0.escribir()).unwrap()
}
fn cerca(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() < 0.05 && (a.1 - b.1).abs() < 0.05
}
fn extremos(e: &mut Editor, i: usize, id: u32) -> [(f32, f32); 2] {
    let (c, rot, fh, fv) = e.sitio_de(i, id).unwrap();
    Xf { x: c[0], y: c[1], w: c[2], h: c[3], rot, fh, fv }.extremos()
}

#[test]
fn dibujo_nuevo_es_un_a4_apaisado_en_blanco() {
    let mut e = Editor::dibujo_en_blanco();
    let (w, h) = e.medidas();
    assert!((w - 841.9).abs() < 0.2 && (h - 595.3).abs() < 0.2, "{w}x{h}");
    assert_eq!(e.num(), 1);
    assert_eq!(e.disenos().len(), 1);
    let mut f = Fuentes::default();
    assert!(e.dibujar(0, &mut f).unwrap().1.is_empty(), "sin marcadores");
    let i = e.nueva_diapositiva(Some(0), 0).unwrap();
    assert!(e.dibujar(i, &mut f).unwrap().1.is_empty());
    let otra = Editor::nuevo(e.bytes().unwrap()).unwrap();
    assert_eq!(otra.num(), 2);
    assert_eq!(otra.medidas(), (w, h));
}

#[test]
fn lineas_y_flechas_en_cualquier_sentido() {
    let mut e = Editor::dibujo_en_blanco();
    let mut f = Fuentes::default();
    let id = e.insertar_linea(0, (300., 200.), (100., 50.), ["none", "triangle"], [None, None]).unwrap();
    let [a, b] = extremos(&mut e, 0, id);
    assert!(cerca(a, (300., 200.)) && cerca(b, (100., 50.)), "{a:?} {b:?}");
    let (_, v) = e.dibujar(0, &mut f).unwrap();
    let fv = v.iter().find(|x| x.id == id).unwrap();
    assert!(fv.linea);
    assert_eq!(fv.volteo, (true, true));
    assert!(xml(&mut e, 0).contains("tailEnd type=\"triangle\""));
    e.poner_puntas(0, &[id], Some("oval"), Some("none")).unwrap();
    let s = xml(&mut e, 0);
    assert!(s.contains("headEnd type=\"oval\"") && !s.contains("tailEnd"));
    e.poner_linea(0, &[id], Some(3.), Some("dash")).unwrap();
    let s = xml(&mut e, 0);
    assert!(s.contains("w=\"38100\"") && s.contains("prstDash val=\"dash\""), "{s}");
    // Moving one end.
    e.poner_extremos(0, id, (10., 10.), (20., 100.), [None, None]).unwrap();
    let [a, b] = extremos(&mut e, 0, id);
    assert!(cerca(a, (10., 10.)) && cerca(b, (20., 100.)));
    // Everything undoes, one step each.
    for _ in 0..4 {
        assert!(e.deshacer(false));
    }
    assert!(!xml(&mut e, 0).contains("cxnSp"));
    assert!(e.insertar_linea(0, (f32::NAN, 0.), (1., 1.), ["none", "none"], [None, None]).is_err());
}

#[test]
fn los_conectores_siguen_a_sus_formas() {
    let mut e = Editor::dibujo_en_blanco();
    let a = e.insertar_geometria(0, "Rectángulo", "rect", [100., 100., 100., 50.]).unwrap();
    let b = e.insertar_geometria(0, "Elipse", "ellipse", [400., 100., 100., 50.]).unwrap();
    let c = e.insertar_linea(0, (0., 0.), (1., 1.), ["none", "triangle"], [Some(Union { forma: a, sitio: 3 }), Some(Union { forma: b, sitio: 1 })]).unwrap();
    // From the right side of A to the left side of B.
    let [p, q] = extremos(&mut e, 0, c);
    assert!(cerca(p, (200., 125.)) && cerca(q, (400., 125.)), "{p:?} {q:?}");
    assert_eq!(e.uniones(0, c), [Some(Union { forma: a, sitio: 3 }), Some(Union { forma: b, sitio: 1 })]);
    assert!(xml(&mut e, 0).contains("straightConnector1"));
    // B goes below A: the connector now leaves A from the bottom and reaches B's top.
    e.poner_cajas(0, &[(b, [100., 400., 100., 50.])]).unwrap();
    let [p, q] = extremos(&mut e, 0, c);
    assert!(cerca(p, (150., 150.)) && cerca(q, (150., 400.)), "{p:?} {q:?}");
    // Rotating a shape moves its sites too.
    e.girar_formas(0, &[(a, [0.; 4], 90.)]).unwrap();
    let [p, _] = extremos(&mut e, 0, c);
    assert!(cerca(p, (150., 175.)), "{p:?}");
    // Without B, that end stays where it was and is free.
    e.borrar_formas(0, &[b]).unwrap();
    assert_eq!(e.uniones(0, c)[1], None);
    assert!(e.uniones(0, c)[0].is_some());
    let mut otra = Editor::nuevo(e.bytes().unwrap()).unwrap();
    assert!(xml(&mut otra, 0).contains("stCxn"));
}

#[test]
fn trazos_libres_abiertos_y_cerrados() {
    let mut e = Editor::dibujo_en_blanco();
    let mut f = Fuentes::default();
    let p = [(10., 10.), (60., 30.), (20., 80.)];
    let abierto = e.insertar_trazo_libre(0, &p, false).unwrap();
    let cerrado = e.insertar_trazo_libre(0, &p, true).unwrap();
    let (_, v) = e.dibujar(0, &mut f).unwrap();
    for id in [abierto, cerrado] {
        let fv = v.iter().find(|x| x.id == id).unwrap();
        assert_eq!(fv.caja, [10., 10., 50., 70.]);
        assert!(fv.ordenes.1 > fv.ordenes.0, "se dibuja");
    }
    let s = xml(&mut e, 0);
    assert!(s.contains("fill=\"none\"") && s.contains("<a:close/>"));
    assert!(e.insertar_trazo_libre(0, &[(1., 1.)], false).is_err());
}

#[test]
fn girar_y_voltear() {
    let mut e = Editor::dibujo_en_blanco();
    let mut f = Fuentes::default();
    let a = e.insertar_geometria(0, "Estrella", "star5", [100., 100., 80., 80.]).unwrap();
    e.girar_formas(0, &[(a, [0.; 4], 75.)]).unwrap();
    let (_, v) = e.dibujar(0, &mut f).unwrap();
    assert_eq!(v[0].giro, 75.);
    e.girar_formas(0, &[(a, [0.; 4], 360.)]).unwrap();
    assert!(e.girar_formas(0, &[(a, [0.; 4], f32::NAN)]).is_err());
    assert!(!xml(&mut e, 0).contains("rot="));
    e.voltear(0, &[a], true).unwrap();
    assert!(xml(&mut e, 0).contains("flipH=\"1\""));
    e.voltear(0, &[a], true).unwrap();
    assert!(!xml(&mut e, 0).contains("flipH"));
    assert!(e.insertar_geometria(0, "x", "a\"b", [0., 0., 1., 1.]).is_err());
}

#[test]
fn agrupar_mover_y_desagrupar() {
    let mut e = Editor::dibujo_en_blanco();
    let mut f = Fuentes::default();
    let a = e.insertar_geometria(0, "Rectángulo", "rect", [100., 100., 50., 50.]).unwrap();
    let b = e.insertar_geometria(0, "Elipse", "ellipse", [200., 150., 60., 40.]).unwrap();
    let c = e.insertar_geometria(0, "Triángulo", "triangle", [10., 10., 20., 20.]).unwrap();
    let g = e.agrupar_formas(0, &[(a, [0.; 4]), (b, [0.; 4])]).unwrap();
    let (_, v) = e.dibujar(0, &mut f).unwrap();
    assert_eq!(v.len(), 2, "el grupo es una forma");
    let fg = v.iter().find(|x| x.id == g).unwrap();
    assert_eq!(fg.caja, [100., 100., 160., 90.]);
    // The group keeps the stacking place of its top shape: under the triangle.
    assert_eq!(v.last().unwrap().id, c);
    // Moved and stretched to double width, then ungrouped: the shapes go with it.
    e.poner_cajas(0, &[(g, [110., 100., 320., 90.])]).unwrap();
    let sueltas = e.desagrupar(0, g).unwrap();
    assert_eq!(sueltas, vec![a, b]);
    let (_, v) = e.dibujar(0, &mut f).unwrap();
    let caja = |id: u32| v.iter().find(|x| x.id == id).unwrap().caja;
    assert_eq!(caja(a), [110., 100., 100., 50.]);
    assert_eq!(caja(b), [310., 150., 120., 40.]);
    assert!(e.desagrupar(0, a).is_err());
    assert!(e.agrupar_formas(0, &[(a, [0.; 4])]).is_err());
    // A rotated group gives its turn to its shapes.
    let g = e.agrupar_formas(0, &[(a, [0.; 4]), (b, [0.; 4])]).unwrap();
    e.girar_formas(0, &[(g, [0.; 4], 180.)]).unwrap();
    e.desagrupar(0, g).unwrap();
    let (_, v) = e.dibujar(0, &mut f).unwrap();
    let fa = v.iter().find(|x| x.id == a).unwrap();
    assert_eq!(fa.giro, 180.);
    assert!((fa.caja[0] - 330.).abs() < 0.05 && (fa.caja[1] - 140.).abs() < 0.05, "{:?}", fa.caja);
    // Undo goes back through all of it.
    while e.deshacer(false) {}
    assert!(e.dibujar(0, &mut f).unwrap().1.is_empty());
}
