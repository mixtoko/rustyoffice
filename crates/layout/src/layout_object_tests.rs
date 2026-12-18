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

#[test]
fn bordes_de_pagina_marca_de_agua_y_linea_entre_columnas() {
    use dibujo::Orden;
    let mut f = Fuentes::default();
    let lado = Lado { grosor: 2., color: 0xFF0000, estilo: TipoLado::Simple, espacio: 10. };
    let r = Rotulo { texto: "BORRADOR".into(), fuente: "Carlito".into(), color: 0, opacidad: 0.5, giro: 45., marca_agua: true };
    let ancla = Ancla { h: (Respecto::Margen, Donde::Alineado(0.5)), v: (Respecto::Margen, Donde::Alineado(0.5)), ajuste: Ajuste::Ninguno, detras: true, distancia: [0.; 4] };
    let mut c = Parrafo::default();
    c.trozos.push(Trozo { prop: Default::default(), cont: Cont::Objeto(Arc::new(Objeto { ancho: 200., alto: 50., ancla: Some(ancla), dibujo: Dibujo::Rotulo(Arc::new(r)) })) });
    let texto: Vec<Bloque> = (0..40).map(|i| Bloque::Parrafo(Parrafo { trozos: vec![Trozo { prop: Default::default(), cont: Cont::Texto(format!("línea {i}")) }], ..Default::default() })).collect();
    let s = Seccion { ancho: 300., alto: 300., margen: [20.; 4], bordes: [Some(lado); 4], bordes_texto: true, columnas: 2, linea_columnas: true, cabeceras: [Some(Arc::new(vec![Bloque::Parrafo(c)])), None, None], bloques: texto, ..Default::default() };
    let d = Documento { secciones: vec![s], tab_defecto: 36., ..Default::default() };
    let p = &maquetar(&d, &mut f)[0];
    let rojas = p.ordenes.iter().filter(|o| matches!(o, Orden::Linea { color: 0xFF0000, .. })).count();
    assert_eq!(rojas, 4);
    // Measured from the text: 10 pt outside the margins plus half the line.
    assert!(p.ordenes.iter().any(|o| matches!(o, Orden::Linea { x0, color: 0xFF0000, .. } if (*x0 - 9.).abs() < 0.01)));
    // The watermark goes turned, lightened and before the text.
    let marca = p.ordenes.iter().position(|o| matches!(o, Orden::Texto { giro, color, .. } if *giro == 45. && *color == 0x808080)).expect("marca de agua");
    let primer = p.ordenes.iter().position(|o| matches!(o, Orden::Texto { giro, .. } if *giro == 0.)).unwrap();
    assert!(marca < primer);
    // One line in the middle of the two columns.
    assert!(p.ordenes.iter().any(|o| matches!(o, Orden::Linea { x0, x1, color: 0, .. } if (*x0 - 150.).abs() < 0.01 && x0 == x1)));
}
