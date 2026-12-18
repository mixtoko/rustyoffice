//! Tests for selectable objects and preset shapes.
use super::*;
use documento::*;

fn par(t: &str, id: u32) -> Parrafo {
    let prop = Arc::new(PropC { fuente: "Carlito".into(), tam: 12., ..Default::default() });
    let mut p = Parrafo { fin: prop.clone(), id, ..Default::default() };
    p.trozos.push(Trozo { prop, cont: Cont::Texto(t.into()) });
    p
}
fn objeto(p: &mut Parrafo, ancla: Option<Ancla>, dibujo: Dibujo) {
    let prop = p.fin.clone();
    p.trozos.push(Trozo { prop, cont: Cont::Objeto(Arc::new(Objeto { ancho: 40., alto: 30., ancla, dibujo })) });
}

#[test]
fn objetos_con_su_sitio() {
    let mut a = par("antes ", 7);
    objeto(&mut a, None, Dibujo::Hueco("x".into()));
    let mut b = par("flotante", 9);
    let an = Ancla { h: (Respecto::Pagina, Donde::Desplazado(100.)), v: (Respecto::Texto, Donde::Desplazado(5.)), ajuste: Ajuste::Cuadrado, detras: false, distancia: [0.; 4] };
    let fig = Dibujo::Figura { geometria: "rightArrow".into(), fondo: Some(0xFF0000), borde: Some((1., 0)), dentro: None };
    objeto(&mut b, Some(an), fig);
    let d = Documento { secciones: vec![Seccion { ancho: 300., alto: 300., margen: [20.; 4], bloques: vec![Bloque::Parrafo(a), Bloque::Parrafo(b)], ..Default::default() }], tab_defecto: 36., ..Default::default() };
    let p = maquetar(&d, &mut dibujo::Fuentes::default());
    let o = &p[0].objetos;
    assert_eq!(o.len(), 2);
    let en_linea = o.iter().find(|x| !x.flotante).unwrap();
    assert_eq!((en_linea.sale.p, en_linea.sale.ini, en_linea.caja[2], en_linea.caja[3]), (7, 6, 40., 30.));
    let f = o.iter().find(|x| x.flotante).unwrap();
    assert_eq!((f.sale.p, f.sale.ini, f.caja[0]), (9, 8, 100.));
    // The arrow is a filled polygon with its outline.
    assert!(p[0].ordenes.iter().any(|x| matches!(x, dibujo::Orden::Figura(f) if matches!(f.relleno, Some(dibujo::Pintura::Liso(0xFF0000, _))))));
}

#[test]
fn vistazo_igual_que_entero() {
    let b: Vec<Bloque> = (0..400).map(|i| Bloque::Parrafo(par(&format!("párrafo {i} con algo de texto para llenar la línea entera y un poco más"), i + 1))).collect();
    let d = Documento { secciones: vec![Seccion { ancho: 300., alto: 300., margen: [20.; 4], bloques: b, ..Default::default() }], tab_defecto: 36., ..Default::default() };
    let mut f = dibujo::Fuentes::default();
    let (p, h) = maquetar_editable(&d, &mut f);
    assert!(p.len() > 20);
    let (desde, v) = vistazo(&d, &mut f, 12, 3, &h).unwrap();
    assert_eq!((desde, v.len()), (12, 3));
    for (a, b) in v.iter().zip(&p[12..15]) {
        assert_eq!(a.texto(), b.texto());
    }
    // Near the end there are fewer.
    let (_, v) = vistazo(&d, &mut f, p.len() - 1, 3, &h).unwrap();
    assert_eq!(v.len(), 1);
}
