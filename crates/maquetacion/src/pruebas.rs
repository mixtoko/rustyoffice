use super::*;
use documento::*;

fn par(t: &str) -> Parrafo {
    let prop = Arc::new(PropC { fuente: "Carlito".into(), tam: 12., ..Default::default() });
    let mut p = Parrafo { fin: prop.clone(), ..Default::default() };
    if !t.is_empty() {
        p.trozos.push(Trozo { prop, cont: Cont::Texto(t.into()) });
    }
    p
}
fn con(p: &mut Parrafo, c: Cont) {
    let prop = p.fin.clone();
    p.trozos.push(Trozo { prop, cont: c });
}
fn doc(b: Vec<Bloque>) -> Documento {
    Documento {
        secciones: vec![Seccion { ancho: 300., alto: 200., margen: [20.; 4], bloques: b, ..Default::default() }],
        tab_defecto: 36.,
        ..Default::default()
    }
}
fn haz(d: &Documento) -> Vec<Pagina> {
    maquetar(d, &mut Fuentes::default())
}
fn junto(p: &[Pagina]) -> String {
    p.iter().map(|p| p.texto()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}
fn celda(b: Vec<Bloque>) -> Celda {
    Celda { columnas: 1, union: UnionV::No, bloques: b, fondo: None, bordes: [None; 4], margen: [0.; 4], vertical: Vertical::Arriba, ancho: None }
}
fn tabla(filas: Vec<Fila>) -> Tabla {
    Tabla { rejilla: vec![], filas, alin: Alin::Izquierda, sangria: 0., ancho: AnchoT::Auto, fija: false }
}

#[test]
fn todo_el_texto_aparece() {
    let t: String = (0..800).map(|i| format!("palabra{i} ")).collect();
    let p = haz(&doc(vec![Bloque::Parrafo(par(&t)), Bloque::Parrafo(par("fin"))]));
    assert!(p.len() > 3);
    assert_eq!(junto(&p), format!("{t}fin"));
    for g in &p {
        assert!(g.textos.iter().all(|t| t.y + t.h <= 180.5 && t.y >= 19.9 && t.x >= 19.9));
    }
}
#[test]
fn palabra_larga_se_parte() {
    let t = "x".repeat(3000);
    let p = haz(&doc(vec![Bloque::Parrafo(par(&t))]));
    assert_eq!(p.iter().map(|p| p.texto()).collect::<String>().trim(), t);
    assert!(p.iter().flat_map(|p| &p.textos).all(|t| t.x + t.w <= 281.));
}
#[test]
fn justificado_llega_al_margen() {
    let mut q = par(&"una frase cualquiera ".repeat(20));
    q.prop.alin = Alin::Justificado;
    let p = haz(&doc(vec![Bloque::Parrafo(q)]));
    let y0 = p[0].textos[0].y;
    let fin = p[0].textos.iter().filter(|t| t.y == y0 && &*t.forma.texto != " ").map(|t| t.x + t.w).fold(0., f32::max);
    assert!((fin - 280.).abs() < 0.1, "{fin}");
}
#[test]
fn salto_y_numero_de_pagina() {
    let mut a = par("uno");
    con(&mut a, Cont::SaltoPagina);
    let mut d = doc(vec![Bloque::Parrafo(a), Bloque::Parrafo(par("dos"))]);
    let mut pie = par("Página ");
    con(&mut pie, Cont::NumPagina);
    con(&mut pie, Cont::Texto(" de ".into()));
    con(&mut pie, Cont::NumPaginas);
    d.secciones[0].pies[0] = Some(Arc::new(vec![Bloque::Parrafo(pie)]));
    let p = haz(&d);
    assert_eq!(p.len(), 2);
    assert!(p[0].texto().contains("Página 1 de 2") && p[1].texto().contains("Página 2 de 2"));
    assert!(p[1].texto().contains("dos"));
}
#[test]
fn total_en_el_cuerpo() {
    let mut a = par("total ");
    con(&mut a, Cont::NumPaginas);
    con(&mut a, Cont::SaltoPagina);
    con(&mut a, Cont::Texto("b".into()));
    assert!(haz(&doc(vec![Bloque::Parrafo(a)]))[0].texto().contains("total 2"));
}
#[test]
fn fila_mayor_que_la_pagina() {
    let t: String = (0..400).map(|i| format!("w{i} ")).collect();
    let cab = Fila { celdas: vec![celda(vec![Bloque::Parrafo(par("CAB"))]), celda(vec![])], cabecera: true, ..Default::default() };
    let f = |no_partir| Fila {
        celdas: vec![celda(vec![Bloque::Parrafo(par(&t))]), celda(vec![Bloque::Parrafo(par("corta"))])],
        no_partir,
        ..Default::default()
    };
    for np in [false, true] {
        let p = haz(&doc(vec![Bloque::Parrafo(par("antes")), Bloque::Tabla(tabla(vec![cab.clone(), f(np)])), Bloque::Parrafo(par("despues"))]));
        assert!(p.len() > 2 && p.len() < 60, "{}", p.len());
        let s = junto(&p);
        assert!((0..400).all(|i| s.contains(&format!("w{i} "))) && s.ends_with("despues"));
        assert!(s.matches("CAB").count() >= p.len() - 1);
    }
}
#[test]
fn objeto_gigante_y_flotante() {
    let o = |ancla| {
        Cont::Objeto(Arc::new(Objeto { ancho: 100., alto: 900., ancla, dibujo: Dibujo::Hueco("x".into()) }))
    };
    let mut a = par("");
    con(&mut a, o(None));
    assert!(haz(&doc(vec![Bloque::Parrafo(a), Bloque::Parrafo(par("b"))])).len() == 2);
    for ajuste in [Ajuste::Cuadrado, Ajuste::ArribaAbajo, Ajuste::Ninguno] {
        let an = Ancla { h: (Respecto::Texto, Donde::Alineado(1.)), v: (Respecto::Texto, Donde::Desplazado(0.)), ajuste, detras: false, distancia: [0.; 4] };
        let mut a = par(&"texto alrededor ".repeat(30));
        con(&mut a, o(Some(an)));
        let p = haz(&doc(vec![Bloque::Parrafo(a), Bloque::Parrafo(par("fin"))]));
        assert!(p.len() < 10 && junto(&p).ends_with("fin"));
        if ajuste == Ajuste::Cuadrado {
            assert!(p[0].textos.iter().all(|t| t.x + t.w <= 181.), "el texto se aparta");
        }
    }
}
#[test]
fn union_vertical_entre_paginas() {
    for (filas, de) in [(6, 0), (40, 0), (3, 1)] {
        let mut v = vec![];
        for i in 0..filas {
            let mut a = celda(if i == de { (0..90).map(|k| Bloque::Parrafo(par(&format!("u{k}")))).collect() } else { vec![Bloque::Parrafo(par(""))] });
            a.union = if i < de { UnionV::No } else if i == de { UnionV::Inicio } else { UnionV::Sigue };
            v.push(Fila { celdas: vec![a, celda(vec![Bloque::Parrafo(par(&format!("f{i}")))])], ..Default::default() });
        }
        let p = haz(&doc(vec![Bloque::Tabla(tabla(v)), Bloque::Parrafo(par("fin"))]));
        let s = junto(&p);
        assert!((0..90).all(|k| s.contains(&format!("u{k}"))) && (0..filas).all(|k| s.contains(&format!("f{k}"))), "{s}");
        for g in &p {
            assert!(g.textos.iter().all(|t| t.y + t.h <= g.alto), "nada fuera de la hoja");
        }
    }
}
#[test]
fn flotante_no_tapa_el_pie() {
    let caja = |ajuste| {
        let an = Ancla { h: (Respecto::Texto, Donde::Desplazado(0.)), v: (Respecto::Texto, Donde::Desplazado(100.)), ajuste, detras: false, distancia: [0.; 4] };
        let mut a = par("a");
        con(&mut a, Cont::Objeto(Arc::new(Objeto { ancho: 50., alto: 100., ancla: Some(an), dibujo: Dibujo::Hueco("IMG".into()) })));
        let d = doc(vec![Bloque::Parrafo(a)]);
        let s = &d.secciones[0];
        let suelo = s.alto - s.margen[2];
        let p = haz(&d);
        let y = p[0].ordenes.iter().filter_map(|o| match o {
            Orden::Rect { y, h, .. } => Some(y + h),
            _ => None,
        });
        (y.fold(0f32, f32::max), suelo)
    };
    let (y, suelo) = caja(Ajuste::ArribaAbajo);
    assert!(y > 0. && y <= suelo + 0.5, "{y} {suelo}");
    let (y, suelo) = caja(Ajuste::Ninguno);
    assert!(y > suelo, "sin ajuste se respeta la posición: {y} {suelo}");
}
#[test]
fn notas_al_pie() {
    let mut a = par("texto");
    con(&mut a, Cont::Nota(0));
    let mut d = doc(vec![Bloque::Parrafo(a)]);
    d.notas.push(Nota { marca: "1".into(), bloques: vec![Bloque::Parrafo(par("la nota"))], final_: false, id: "1".into() });
    let p = haz(&d);
    let t = p[0].textos.iter().find(|t| &*t.forma.texto == "nota").unwrap();
    assert!((t.y + t.h - 180.).abs() < 0.5);
    d.notas[0].bloques = (0..60).map(|i| Bloque::Parrafo(par(&format!("n{i}")))).collect();
    let s = junto(&haz(&d));
    assert!((0..60).all(|i| s.contains(&format!("n{i}"))));
}
#[test]
fn columnas_igualadas() {
    let mut d = doc((0..10).map(|i| Bloque::Parrafo(par(&format!("l{i}")))).collect());
    d.secciones[0].columnas = 2;
    d.secciones[0].entre_columnas = 20.;
    let mut s = d.secciones[0].clone();
    (s.columnas, s.inicio, s.bloques) = (1, Inicio::Continua, vec![Bloque::Parrafo(par("final"))]);
    d.secciones.push(s);
    let p = haz(&d);
    assert_eq!(p.len(), 1);
    let de = |x: &str| p[0].textos.iter().find(|t| &*t.forma.texto == x).unwrap();
    assert!(de("l4").x < 100. && de("l5").x > 100. && de("final").y > de("l4").y);
}
#[test]
fn tabuladores() {
    let mut a = par("a");
    con(&mut a, Cont::Tab);
    con(&mut a, Cont::Texto("99".into()));
    a.prop.tabs.push(Tabulador { pos: 260., tipo: Alin::Derecha, decimal: false, lider: Some('.') });
    let p = haz(&doc(vec![Bloque::Parrafo(a)]));
    let t = p[0].textos.last().unwrap();
    assert!((t.x + t.w - 280.).abs() < 0.1);
    assert!(p[0].ordenes.iter().any(|o| matches!(o, Orden::Texto { forma, .. } if forma.texto.starts_with("..."))));
}
#[test]
fn paginas_imposibles() {
    let mut d = doc(vec![Bloque::Parrafo(par("hola que tal")), Bloque::Tabla(tabla(vec![Fila { celdas: (0..60).map(|_| celda(vec![Bloque::Parrafo(par("abc"))])).collect(), ..Default::default() }]))]);
    d.secciones[0].ancho = 36.;
    d.secciones[0].alto = 36.;
    d.secciones[0].margen = [3.; 4];
    d.secciones[0].cabeceras[0] = Some(Arc::new((0..50).map(|_| Bloque::Parrafo(par("cab"))).collect()));
    assert!(haz(&d).len() < 200);
}
#[test]
fn retocar_es_como_componerlo_todo() {
    let mut v: Vec<Bloque> = (0..120)
        .map(|i| {
            let mut p = par(&format!("{i} {}", "palabra ".repeat(i % 40)));
            p.prop.con_siguiente = i % 7 == 0;
            Bloque::Parrafo(p)
        })
        .collect();
    v.insert(50, Bloque::Tabla(tabla((0..9).map(|_| Fila { celdas: vec![celda(vec![Bloque::Parrafo(par("x"))])], ..Default::default() }).collect())));
    let mut d = doc(v);
    let mut f = Fuentes::default();
    let (mut p, mut h) = maquetar_editable(&d, &mut f);
    assert!(p.len() > 4);
    let mut rapidas = 0;
    for b in [0, 3, 30, 49, 51, 70, 119, 120] {
        for n in [1, 9, 60, 2] {
            d.secciones[0].bloques[b] = Bloque::Parrafo(par(&"cambio ".repeat(n)));
            let bien = retocar(&d, &mut f, 0, b, &mut p, &mut h);
            let (q, g) = maquetar_editable(&d, &mut f);
            if bien {
                rapidas += 1;
                assert_eq!(format!("{p:?}"), format!("{q:?}"), "bloque {b}, {n}");
            } else {
                (p, h) = (q, g);
            }
        }
    }
    assert!(rapidas > 10, "{rapidas}");
}
#[test]
fn retocar_partido_es_como_componerlo_todo() {
    let v: Vec<Bloque> = (0..120).map(|i| Bloque::Parrafo(par(&format!("{i} {}", "palabra ".repeat(i % 40))))).collect();
    let mut d = doc(v);
    let mut f = Fuentes::default();
    let (mut p, mut h) = maquetar_editable(&d, &mut f);
    let mut rapidas = 0;
    for b in [0, 3, 30, 49, 70, 118, 121] {
        // Enter in the middle of block `b`: two halves where there was one.
        d.secciones[0].bloques[b] = Bloque::Parrafo(par("primera mitad"));
        d.secciones[0].bloques.insert(b + 1, Bloque::Parrafo(par(&"segunda ".repeat(b % 30 + 1))));
        let bien = crate::retocar_partido(&d, &mut f, 0, b, &mut p, &mut h);
        let (q, g) = maquetar_editable(&d, &mut f);
        if bien {
            rapidas += 1;
            assert_eq!(format!("{p:?}"), format!("{q:?}"), "bloque {b}");
        } else {
            (p, h) = (q, g);
        }
    }
    assert!(rapidas > 3, "{rapidas}");
}
