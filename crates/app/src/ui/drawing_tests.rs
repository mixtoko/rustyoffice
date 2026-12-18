//! RustyDraw from the user's side: tools, gestures, menus, zoom and export.
use super::trazo::{extremos, sitio_forma, DrawCmd, REJILLA};
use super::*;
use crate::interfaz::pruebas::Banco;

fn dibujo() -> Banco {
    let mut b = Banco::nuevo();
    b.app.nuevo_dibujo();
    b.pintar();
    b
}
fn vd(b: &mut Banco) -> &mut VistaLaminas {
    b.app.laminas().expect("no es un dibujo")
}
/// From page points to the screen.
fn pant(b: &mut Banco, p: (f32, f32)) -> (f32, f32) {
    let s = vd(b).sitio;
    (s.ox + p.0 * s.k, s.oy + p.1 * s.k)
}
fn arrastrar(b: &mut Banco, a: (f32, f32), z: (f32, f32), pasos: usize) {
    b.app.mover(a.0, a.1);
    b.app.pulsar(a.0, a.1, Mods::default(), 1);
    for k in 1..=pasos {
        let t = k as f32 / pasos as f32;
        b.app.mover(a.0 + (z.0 - a.0) * t, a.1 + (z.1 - a.1) * t);
        b.pintar();
    }
    b.app.soltar(z.0, z.1);
    b.pintar();
}
fn herramienta(b: &mut Banco, k: u8) {
    b.app.hacer(Accion::Proyector(Op::Dibujo(OpD::Herr(k))));
}
/// Draws with tool `k` from one page point to another; the new shape.
fn trazar(b: &mut Banco, k: u8, a: (f32, f32), z: (f32, f32)) -> u32 {
    herramienta(b, k);
    let (a, z) = (pant(b, a), pant(b, z));
    arrastrar(b, a, z, 6);
    assert_eq!(vd(b).sel.len(), 1, "lo nuevo queda elegido");
    vd(b).sel[0]
}
fn forma(b: &mut Banco, id: u32) -> FormaVista {
    // The shapes as drawn are known after painting.
    b.pintar();
    vd(b).forma(id).expect("forma").clone()
}
fn cuantas(b: &mut Banco) -> usize {
    b.pintar();
    vd(b).formas().len()
}
fn centro(f: &FormaVista) -> (f32, f32) {
    (f.caja[0] + f.caja[2] / 2., f.caja[1] + f.caja[3] / 2.)
}
fn cerca(a: (f32, f32), b: (f32, f32), tol: f32) -> bool {
    (a.0 - b.0).abs() <= tol && (a.1 - b.1).abs() <= tol
}
fn diapositiva(b: &mut Banco) -> String {
    let bytes = b.app.pestanas[b.app.actual].bytes().unwrap();
    let mut q = ooxml::Paquete::de_bytes(bytes).unwrap();
    String::from_utf8(q.parte("ppt/slides/slide1.xml").unwrap()).unwrap()
}

#[test]
fn dibujo_nuevo_sin_notas_ni_marcadores() {
    let mut b = dibujo();
    assert_eq!(b.app.pestanas[0].titulo, "Dibujo 1");
    assert!(vd(&mut b).es_dibujo() && vd(&mut b).sin_notas);
    assert!(vd(&mut b).formas().is_empty());
    let (w, h) = vd(&mut b).medidas();
    assert!(w > h && (w - 841.9).abs() < 0.5, "A4 apaisado: {w}x{h}");
    // The drawing toolbar, not the slides one.
    assert!(b.app.zonas.iter().any(|z| z.1 == Accion::Proyector(Op::Dibujo(OpD::Herr(1)))));
    assert!(!b.app.zonas.iter().any(|z| z.1 == Accion::Presentar));
    b.app.nuevo_dibujo();
    assert_eq!(b.app.pestanas[1].titulo, "Dibujo 2");
}

#[test]
fn formas_conector_que_sigue_y_deshacer() {
    let mut b = dibujo();
    let r = trazar(&mut b, 5, (100., 100.), (250., 200.));
    assert!(vd(&mut b).herramienta().is_none(), "la herramienta vale para una forma");
    let e = trazar(&mut b, 6, (500., 100.), (650., 220.));
    let c = trazar(&mut b, 3, (200., 150.), (580., 160.));
    let s = diapositiva(&mut b);
    assert!(s.contains("prst=\"rect\"") && s.contains("prst=\"ellipse\""));
    assert!(s.contains("stCxn") && s.contains("endCxn"), "{s}");
    // Glued to the nearest sites: the rectangle's right side and the ellipse's left side.
    let (fr, fe, fc) = (forma(&mut b, r), forma(&mut b, e), forma(&mut b, c));
    let [a, z] = extremos(&fc);
    assert!(cerca(a, sitio_forma(&fr, 3), 0.5) && cerca(z, sitio_forma(&fe, 1), 0.5), "{a:?} {z:?}");
    // Moving the rectangle down drags the connector's start with it.
    let (desde, hasta) = (pant(&mut b, centro(&fr)), pant(&mut b, (centro(&fr).0, centro(&fr).1 + 200.)));
    arrastrar(&mut b, desde, hasta, 4);
    let (fr, fc) = (forma(&mut b, r), forma(&mut b, c));
    assert!((fr.caja[1] - 300.).abs() < 1.5, "{:?}", fr.caja);
    let [a, _] = extremos(&fc);
    assert!(cerca(a, sitio_forma(&fr, 3), 0.5) || cerca(a, sitio_forma(&fr, 0), 0.5), "{a:?}");
    // Undo puts it all back in one step.
    b.tecla(Tecla::Letra('z'), true);
    let (fr, fc) = (forma(&mut b, r), forma(&mut b, c));
    assert!((fr.caja[1] - 100.).abs() < 1.5);
    assert!(cerca(extremos(&fc)[0], sitio_forma(&fr, 3), 0.5));
    // Deleting a glued shape leaves a free line.
    vd(&mut b).sel = vec![e];
    b.tecla(Tecla::Supr, false);
    assert!(!diapositiva(&mut b).contains("endCxn"));
    assert_eq!(cuantas(&mut b), 2);
}

#[test]
fn flechas_lineas_y_sus_extremos() {
    let mut b = dibujo();
    let f = trazar(&mut b, 2, (300., 300.), (100., 100.));
    let s = diapositiva(&mut b);
    assert!(s.contains("<a:tailEnd type=\"triangle\""), "{s}");
    let fv = forma(&mut b, f);
    assert!(fv.linea);
    let [a, z] = extremos(&fv);
    assert!(cerca(a, (300., 300.), 0.6) && cerca(z, (100., 100.), 0.6), "{a:?} {z:?}");
    // Clicking near the middle of the line takes it; far from it inside its box does not.
    let p = pant(&mut b, (200., 200.));
    b.clic(p.0, p.1);
    assert_eq!(vd(&mut b).sel, vec![f]);
    let p = pant(&mut b, (280., 120.));
    b.clic(p.0, p.1);
    assert!(vd(&mut b).sel.is_empty());
    // Its end is dragged on its own.
    vd(&mut b).sel = vec![f];
    b.pintar();
    let (de, a_) = (pant(&mut b, (100., 100.)), pant(&mut b, (100., 400.)));
    arrastrar(&mut b, de, a_, 4);
    let [a, z] = extremos(&forma(&mut b, f));
    assert!(cerca(a, (300., 300.), 0.6) && cerca(z, (100., 400.), 0.6), "{a:?} {z:?}");
    // Width, dash and heads from the menus.
    b.app.op_dibujo(OpD::Grosor(4));
    b.app.op_dibujo(OpD::Guion(2));
    b.app.op_dibujo(OpD::Puntas(3));
    let s = diapositiva(&mut b);
    assert!(s.contains("w=\"38100\"") && s.contains("prstDash val=\"dash\"") && s.contains("<a:headEnd type=\"triangle\""), "{s}");
    // A plain line has no heads.
    trazar(&mut b, 1, (400., 100.), (600., 100.));
    assert!(diapositiva(&mut b).contains("prst=\"line\""));
}

#[test]
fn mano_alzada_texto_y_formas_basicas() {
    let mut b = dibujo();
    herramienta(&mut b, 4);
    let puntos: Vec<(f32, f32)> = (0..=40).map(|i| i as f32 / 40. * std::f32::consts::TAU).map(|t| (300. + 80. * t.cos(), 300. + 80. * t.sin())).collect();
    let p0 = pant(&mut b, puntos[0]);
    b.app.mover(p0.0, p0.1);
    b.app.pulsar(p0.0, p0.1, Mods::default(), 1);
    for p in &puntos[1..] {
        let q = pant(&mut b, *p);
        b.app.mover(q.0, q.1);
    }
    let q = pant(&mut b, puntos[40]);
    b.app.soltar(q.0, q.1);
    b.pintar();
    let s = diapositiva(&mut b);
    assert!(s.contains("<a:custGeom>") && s.contains("<a:close/>"), "un trazo que vuelve a su principio se cierra");
    // Shapes menu: a star.
    b.app.op_dibujo(OpD::Tool(DrawCmd::Shape(5, 1)));
    let p = pant(&mut b, (500., 100.));
    let q = pant(&mut b, (600., 200.));
    arrastrar(&mut b, p, q, 3);
    assert!(diapositiva(&mut b).contains("prst=\"star5\""));
    // Text box: writing right away.
    let t = trazar(&mut b, 8, (100., 450.), (400., 500.));
    assert!(vd(&mut b).texto.as_ref().is_some_and(|x| x.forma == t));
    for c in "Hola".chars() {
        b.app.tecla(Tecla::Letra(c.to_ascii_lowercase()), Mods::default(), Some(&c.to_string()));
    }
    b.tecla(Tecla::Esc, false);
    assert!(diapositiva(&mut b).contains(">Hola<"));
}

#[test]
fn girar_voltear_y_rejilla() {
    let mut b = dibujo();
    b.app.op_dibujo(OpD::Rejilla);
    assert!(vd(&mut b).dib.as_ref().unwrap().rejilla);
    // With the grid, what is drawn starts and ends on it.
    let r = trazar(&mut b, 5, (101., 99.), (203., 152.));
    let c = forma(&mut b, r).caja;
    for v in c {
        assert!((v / REJILLA - (v / REJILLA).round()).abs() < 0.01, "{c:?}");
    }
    // The rotation handle above the shape, turned a quarter to the right: 90 degrees (on the
    // grid, in steps of 15).
    let f = forma(&mut b, r);
    let (cx, cy) = centro(&f);
    let asa = pant(&mut b, (cx, f.caja[1]));
    let asa = (asa.0, asa.1 - 22.);
    let d = pant(&mut b, (cx + 300., cy + 3.));
    arrastrar(&mut b, asa, d, 6);
    assert!((forma(&mut b, r).giro - 90.).abs() < 0.01, "{}", forma(&mut b, r).giro);
    b.app.hacer(Accion::Proyector(Op::Girar(90)));
    assert!((forma(&mut b, r).giro - 180.).abs() < 0.01);
    b.app.op_dibujo(OpD::Voltear(true));
    assert!(diapositiva(&mut b).contains("flipH=\"1\""));
    // Moving snaps the corner to the grid.
    let (p, q) = (pant(&mut b, (cx, cy)), pant(&mut b, (cx + 33., cy + 17.)));
    arrastrar(&mut b, p, q, 3);
    let c = forma(&mut b, r).caja;
    assert!((c[0] / REJILLA - (c[0] / REJILLA).round()).abs() < 0.01, "{c:?}");
}

#[test]
fn agrupar_alinear_y_distribuir() {
    let mut b = dibujo();
    let ids = [trazar(&mut b, 5, (50., 50.), (100., 100.)), trazar(&mut b, 6, (200., 120.), (300., 160.)), trazar(&mut b, 5, (500., 80.), (520., 200.))];
    vd(&mut b).sel = ids.to_vec();
    b.app.op_dibujo(OpD::Alinear(3));
    assert!(ids.iter().all(|id| (forma(&mut b, *id).caja[1] - 50.).abs() < 0.5), "arriba");
    b.app.op_dibujo(OpD::Distribuir(true));
    let c: Vec<[f32; 4]> = ids.iter().map(|id| forma(&mut b, *id).caja).collect();
    let (h1, h2) = (c[1][0] - (c[0][0] + c[0][2]), c[2][0] - (c[1][0] + c[1][2]));
    assert!((h1 - h2).abs() < 0.5 && (c[0][0] - 50.).abs() < 0.5 && (c[2][0] - 500.).abs() < 0.5, "{c:?}");
    b.app.hacer(Accion::Proyector(Op::Agrupar));
    assert_eq!(cuantas(&mut b), 1);
    let g = vd(&mut b).sel[0];
    assert!(diapositiva(&mut b).contains("<p:grpSp>"));
    // The group moves as one.
    let f = forma(&mut b, g);
    let (p, q) = (pant(&mut b, (60., 60.)), pant(&mut b, (60., 260.)));
    arrastrar(&mut b, p, q, 3);
    assert!((forma(&mut b, g).caja[1] - f.caja[1] - 200.).abs() < 1.);
    b.app.hacer(Accion::Proyector(Op::Desagrupar));
    assert_eq!(cuantas(&mut b), 3);
    assert_eq!(vd(&mut b).sel.len(), 3);
    b.pintar();
    assert!(vd(&mut b).formas().iter().all(|f| (f.caja[1] - 250.).abs() < 1.), "las piezas quedan donde estaba el grupo");
    for _ in 0..3 {
        b.tecla(Tecla::Letra('z'), true);
    }
    assert_eq!(cuantas(&mut b), 3);
    assert!(ids.iter().all(|id| (forma(&mut b, *id).caja[1] - 50.).abs() < 0.5), "deshecho hasta la alineación");
}

#[test]
fn zoom_rueda_y_paginas() {
    let mut b = dibujo();
    let k0 = vd(&mut b).sitio.k;
    let s = vd(&mut b).sitio.lienzo;
    // The same zoom as RustyImpress, keeping the point under the mouse where it is.
    // (Near an edge the scroll stops at the margin, so not every point can stay.)
    let m = (s[0] + s[2] * 0.5, s[1] + s[3] * 0.4);
    let bajo = |b: &mut Banco| {
        let s = vd(b).sitio;
        ((m.0 - s.ox) / s.k, (m.1 - s.oy) / s.k)
    };
    let p0 = bajo(&mut b);
    b.app.mover(m.0, m.1);
    let ctrl = Mods { ctrl: true, ..Default::default() };
    for _ in 0..3 {
        b.app.rueda(0., -1., ctrl);
    }
    b.pintar();
    let k1 = vd(&mut b).sitio.k;
    assert!((k1 / k0 - 1.5).abs() < 1e-3 && (vd(&mut b).zoom() - 1.5).abs() < 1e-4, "{k0} → {k1}");
    let p1 = bajo(&mut b);
    assert!((p1.0 - p0.0).abs() < 2. && (p1.1 - p0.1).abs() < 2., "{p0:?} {p1:?}");
    // The wheel scrolls a zoomed drawing instead of changing page.
    let oy = vd(&mut b).sitio.oy;
    b.app.rueda(0., 40., Mods::default());
    b.pintar();
    assert!(vd(&mut b).sitio.oy < oy);
    b.accion(Accion::Zoom(0));
    assert!((vd(&mut b).sitio.k - k0).abs() < 1e-4, "ver la página entera");
    // Pages: new, then the thumbnails reorder them.
    b.app.op_dibujo(OpD::PaginaNueva);
    assert_eq!((vd(&mut b).num(), vd(&mut b).actual), (2, 1));
    assert!(vd(&mut b).formas().is_empty(), "las páginas nuevas van en blanco");
}

#[test]
fn exportar_la_pagina_a_png_y_svg() {
    let mut b = dibujo();
    trazar(&mut b, 6, (100., 100.), (300., 200.));
    let d = std::env::temp_dir().join(format!("oficina-dibujo-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let id = b.app.pestanas[0].id;
    let Some(Orden2::GuardarComo { nombre, .. }) = b.app.op_dibujo(OpD::Exportar(false)) else { panic!("pide dónde") };
    assert_eq!(nombre, "Dibujo 1-1.png");
    b.app.guardar_en(id, d.join("a.png"));
    let png = std::fs::read(d.join("a.png")).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
    let im = image::load_from_memory(&png).unwrap();
    // The same export as RustyImpress: 1920 pixels wide.
    let (w, h) = vd(&mut b).medidas();
    assert_eq!((im.width(), im.height()), (1920, (1920. * h / w).round() as u32));
    assert!(w > h, "A4 apaisado");
    b.app.guardar_en(id, d.join("a.svg"));
    let svg = std::fs::read_to_string(d.join("a.svg")).unwrap();
    assert!(svg.starts_with("<?xml") && svg.contains("<path d=\"M"), "{}", &svg[..svg.len().min(400)]);
    // Exporting is a copy: the drawing is still unsaved and in memory.
    assert!(b.app.pestanas[0].cambiado());
    std::fs::remove_dir_all(&d).unwrap();
}

/// Frame times while dragging on a busy page: `cargo test --release medir_arrastre -- --ignored --nocapture`.
#[test]
#[ignore]
fn medir_arrastre() {
    let mut b = dibujo();
    let mut ids = vec![];
    for i in 0..120 {
        let (x, y) = (20. + (i % 12) as f32 * 66., 20. + (i / 12) as f32 * 56.);
        ids.push(trazar(&mut b, [5, 6, 2][i % 3], (x, y), (x + 50., y + 40.)));
    }
    let medir = |b: &mut Banco, que: &str, a: (f32, f32), z: (f32, f32)| {
        b.app.mover(a.0, a.1);
        b.app.pulsar(a.0, a.1, Mods::default(), 1);
        let mut t = vec![];
        for k in 1..=60 {
            let q = (a.0 + (z.0 - a.0) * k as f32 / 60., a.1 + (z.1 - a.1) * k as f32 / 60.);
            let t0 = std::time::Instant::now();
            b.app.mover(q.0, q.1);
            b.pintar();
            t.push(t0.elapsed().as_secs_f64() * 1000.);
        }
        b.app.soltar(z.0, z.1);
        t.sort_by(f64::total_cmp);
        println!("{que}: mediana {:.2} ms, peor {:.2} ms", t[30], t[59]);
    };
    let c = pant(&mut b, (45., 40.));
    medir(&mut b, "mover una forma entre 120", c, (c.0 + 300., c.1 + 200.));
    herramienta(&mut b, 5);
    let (p, q) = (pant(&mut b, (300., 300.)), pant(&mut b, (500., 450.)));
    medir(&mut b, "dibujar un rectángulo", p, q);
    herramienta(&mut b, 4);
    medir(&mut b, "mano alzada", p, q);
    let f = forma(&mut b, ids[0]);
    vd(&mut b).sel = vec![ids[0]];
    b.pintar();
    let asa = pant(&mut b, (f.caja[0] + f.caja[2] / 2., f.caja[1]));
    medir(&mut b, "girar", (asa.0, asa.1 - 22.), (asa.0 + 200., asa.1 + 100.));
}

#[test]
fn guardar_odg_y_volver_a_abrirlo() {
    let mut b = dibujo();
    let r = trazar(&mut b, 5, (100., 100.), (250., 200.));
    let e = trazar(&mut b, 6, (500., 100.), (650., 220.));
    trazar(&mut b, 3, (200., 150.), (580., 160.));
    let t = trazar(&mut b, 8, (100., 400.), (400., 450.));
    assert!(vd(&mut b).texto.as_ref().is_some_and(|x| x.forma == t));
    for c in "Esquema".chars() {
        b.app.tecla(Tecla::Letra(c.to_ascii_lowercase()), Mods::default(), Some(&c.to_string()));
    }
    b.tecla(Tecla::Esc, false);
    vd(&mut b).sel = vec![r];
    b.app.hacer(Accion::Proyector(Op::Girar(30)));
    b.app.op_dibujo(OpD::PaginaNueva);
    b.app.op_dibujo(OpD::Tool(DrawCmd::Shape(5, 1)));
    let (p, q) = (pant(&mut b, (300., 200.)), pant(&mut b, (400., 300.)));
    arrastrar(&mut b, p, q, 3);
    let d = std::env::temp_dir().join(format!("oficina-dibujo-odg-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let id = b.app.pestanas[0].id;
    let Some(Orden2::GuardarComo { nombre, .. }) = b.app.hacer(Accion::GuardarComo) else { panic!("pide dónde") };
    assert_eq!(nombre, "Dibujo 1.odg");
    // Without an extension it gets the drawing's.
    b.app.guardar_en(id, d.join("esquema"));
    let ruta = d.join("esquema.odg");
    assert_eq!(b.app.pestanas[0].ruta, ruta, "{:?}", b.app.pestanas[0].nota);
    assert!(!b.app.pestanas[0].cambiado());
    assert_eq!(crate::formatos::odf(&ruta), Some(odf::Tipo::Dibujo));
    if let Some(copia) = std::env::var_os("RUSTYDRAW_COPIA") {
        std::fs::copy(&ruta, copia).unwrap();
    }
    // Opened again: still a drawing, two pages, glued connector and rotation kept.
    let mut b = Banco::nuevo();
    b.app.abrir(ruta.clone());
    b.esperar();
    assert!(vd(&mut b).es_dibujo(), "{:?}", b.app.pestanas[0].nota);
    assert_eq!(vd(&mut b).num(), 2);
    b.app.preparar_laminas().unwrap();
    let s = diapositiva(&mut b);
    assert!(s.contains("stCxn") && s.contains("endCxn") && s.contains(">Esquema<") && s.contains("rot=\"1800000\""), "{s}");
    b.pintar();
    let fs: Vec<FormaVista> = vd(&mut b).formas().to_vec();
    assert_eq!(fs.len(), 4);
    let _ = e;
    // Moving the rectangle still drags the connector.
    let rect = fs.iter().find(|f| !f.linea && f.giro != 0.).expect("el rectángulo girado").clone();
    let con = fs.iter().find(|f| f.linea).unwrap().id;
    let antes = extremos(&forma(&mut b, con));
    let (p, q) = (pant(&mut b, centro(&rect)), pant(&mut b, (centro(&rect).0, centro(&rect).1 + 150.)));
    arrastrar(&mut b, p, q, 4);
    let despues = extremos(&forma(&mut b, con));
    assert!((despues[0].1 - antes[0].1 - 150.).abs() < 2., "{antes:?} {despues:?}");
    // Saved over the ODG it came from.
    b.tecla(Tecla::Letra('s'), true);
    assert!(!b.app.pestanas[0].cambiado(), "{:?}", b.app.pestanas[0].nota);
    assert_eq!(crate::formatos::odf(&ruta), Some(odf::Tipo::Dibujo));
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn la_copia_de_recuperacion_vuelve_como_dibujo() {
    let mut b = dibujo();
    trazar(&mut b, 5, (100., 100.), (200., 200.));
    let bytes = b.app.pestanas[0].bytes().unwrap();
    let id = b.app.pestana_de_bytes("Dibujo 1".into(), "odg", bytes).unwrap();
    let i = b.app.pestanas.iter().position(|p| p.id == id).unwrap();
    assert!(matches!(&b.app.pestanas[i].vista, Vista::Laminas(v) if v.es_dibujo() && v.sin_notas));
}
