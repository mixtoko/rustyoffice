use super::*;
use crate::interfaz::pruebas::Banco;

impl Banco {
    fn presentacion() -> Banco {
        let mut b = Banco::nuevo();
        b.app.nueva_presentacion();
        b.pintar();
        b
    }
    fn vl(&mut self) -> &mut VistaLaminas {
        self.app.laminas().expect("no es una presentación")
    }
    fn escribe(&mut self, s: &str) {
        for c in s.chars() {
            let t = c.to_string();
            let k = match c {
                '\n' => Tecla::Intro,
                c => Tecla::Letra(c.to_lowercase().next().unwrap()),
            };
            self.app.tecla(k, Mods::default(), Some(&t));
        }
        self.pintar();
    }
    fn pulsa(&mut self, k: Tecla, ctrl: bool, mayus: bool) -> Option<Orden2> {
        let t = if let Tecla::Letra(c) = k { c.to_string() } else { String::new() };
        let r = self.app.tecla(k, Mods { ctrl, mayus, alt: false }, Some(&t));
        self.pintar();
        r
    }
    /// Centro de una forma en la pantalla.
    fn centro_de(&mut self, id: u32) -> (f32, f32) {
        let v = self.vl();
        let f = v.forma(id).expect("forma").clone();
        v.a_pantalla(Some(&f), (f.caja[0] + f.caja[2] / 2., f.caja[1] + f.caja[3] / 2.))
    }
    fn arrastra(&mut self, a: (f32, f32), b: (f32, f32)) {
        self.app.mover(a.0, a.1);
        self.app.pulsar(a.0, a.1, Mods::default(), 1);
        for k in 1..=4 {
            let t = k as f32 / 4.;
            self.app.mover(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            self.pintar();
        }
        self.app.soltar(b.0, b.1);
        self.pintar();
    }
    fn ids(&mut self) -> Vec<u32> {
        // Las formas se conocen al preparar la edición, con el primer clic.
        self.app.preparar_laminas().unwrap();
        self.pintar();
        self.vl().formas().iter().map(|f| f.id).collect()
    }
    fn releer(&mut self) -> Editor {
        let b = self.app.pestanas[self.app.actual].bytes().unwrap();
        Editor::nuevo(b).unwrap()
    }
}

#[test]
fn nueva_se_escribe_y_se_guarda() {
    let mut b = Banco::presentacion();
    assert!(!b.app.pestanas[0].cambiado());
    let titulo = b.ids()[0];
    let c = b.centro_de(titulo);
    b.clic(c.0, c.1);
    assert!(b.vl().texto.is_some(), "un marcador vacío se escribe con un clic");
    b.escribe("Hola\nmundo");
    b.pulsa(Tecla::Izq, false, true);
    b.pulsa(Tecla::Letra('b'), true, false);
    b.pulsa(Tecla::Esc, false, false);
    assert!(b.app.pestanas[0].cambiado());
    // Diapositiva nueva con el diseño de contenido tras la portada, y duplicada.
    b.pulsa(Tecla::Letra('m'), true, false);
    assert_eq!((b.vl().num(), b.vl().actual), (2, 1));
    b.pulsa(Tecla::Letra('d'), true, false);
    assert_eq!(b.vl().num(), 3);
    let mut e = b.releer();
    assert_eq!(e.num(), 3);
    let (_, f) = e.dibujar(0, &mut b.app.fuentes).unwrap();
    let t = f.iter().find_map(|f| f.texto.as_ref()).unwrap();
    assert_eq!(t.parrafos.len(), 2);
    assert!(t.hitos.iter().any(|h| h.log == "mund" && !h.letra.negrita) && t.hitos.iter().any(|h| h.log == "o" && h.letra.negrita));
    // Deshacer vuelve atrás de uno en uno, y la marca de cambios se va al guardar.
    b.pulsa(Tecla::Letra('z'), true, false);
    assert_eq!(b.vl().num(), 2);
    b.vl().marcar_guardado();
    assert!(!b.app.pestanas[0].cambiado());
}

#[test]
fn formas_se_mueven_redimensionan_copian_y_borran() {
    let mut b = Banco::presentacion();
    b.app.hacer(Accion::Proyector(Op::Forma(0)));
    b.pintar();
    let id = *b.vl().sel.first().expect("la forma nueva queda elegida");
    let c0 = b.vl().forma(id).unwrap().caja;
    b.pulsa(Tecla::Der, false, false);
    let c1 = b.vl().forma(id).unwrap().caja;
    assert!((c1[0] - c0[0] - 7.2).abs() < 0.1 && c1[1] == c0[1]);
    // Arrastrando, a escala de la pantalla.
    let p = b.centro_de(id);
    let k = b.vl().sitio.k;
    b.arrastra(p, (p.0 + 50., p.1 + 20.));
    let c2 = b.vl().forma(id).unwrap().caja;
    assert!((c2[0] - c1[0] - 50. / k).abs() < 0.5 && (c2[1] - c1[1] - 20. / k).abs() < 0.5, "{c1:?} {c2:?}");
    // Tirador de abajo a la derecha.
    let f = b.vl().forma(id).unwrap().clone();
    let asa = b.vl().asas(&f)[4];
    b.arrastra(asa, (asa.0 + 30., asa.1 + 10.));
    let c3 = b.vl().forma(id).unwrap().caja;
    assert!((c3[2] - c2[2] - 30. / k).abs() < 0.5 && (c3[3] - c2[3] - 10. / k).abs() < 0.5 && c3[0] == c2[0]);
    // Copiar y pegar en otra diapositiva.
    let Some(Orden2::Copiar(s)) = b.pulsa(Tecla::Letra('c'), true, false) else { panic!("no copia") };
    b.pulsa(Tecla::Letra('m'), true, false);
    let antes = b.ids().len();
    b.app.pegar(&s);
    b.pintar();
    assert_eq!(b.ids().len(), antes + 1);
    let nueva = *b.vl().sel.first().unwrap();
    assert_eq!(b.vl().forma(nueva).unwrap().caja, c3);
    // Al fondo, borrar y deshacer.
    b.app.hacer(Accion::Proyector(Op::Frente(false)));
    b.pintar();
    assert_eq!(b.ids()[0], nueva);
    b.pulsa(Tecla::Supr, false, false);
    assert_eq!(b.ids().len(), antes);
    b.pulsa(Tecla::Letra('z'), true, false);
    assert_eq!(b.ids().len(), antes + 1);
}

#[test]
fn miniaturas_se_reordenan_y_se_ocultan() {
    let mut b = Banco::presentacion();
    for _ in 0..2 {
        b.pulsa(Tecla::Letra('m'), true, false);
    }
    // Se marca cada una por su título.
    for i in 0..3 {
        b.vl().ir(i).unwrap();
        b.pintar();
        let id = b.ids()[0];
        let c = b.centro_de(id);
        b.clic(c.0, c.1);
        b.escribe(&format!("t{i}"));
        b.pulsa(Tecla::Esc, false, false);
    }
    let s = b.vl().sitio;
    let mini = |i: usize| (s.panel[0] + 60., s.panel[1] + 10. + i as f32 * s.paso + s.mini.1 / 2.);
    // La tercera, arriba del todo.
    let (a, z) = (mini(2), (mini(0).0, s.panel[1] + 6.));
    b.arrastra(a, z);
    assert_eq!(b.vl().actual, 0);
    let mut e = b.releer();
    let titulo = |e: &mut Editor, i: usize, f: &mut Fuentes| e.dibujar(i, f).unwrap().1.iter().find_map(|x| x.texto.as_ref().map(|t| t.hitos[0].log.clone())).unwrap();
    let f = &mut b.app.fuentes;
    assert_eq!([titulo(&mut e, 0, f), titulo(&mut e, 1, f), titulo(&mut e, 2, f)], ["t2", "t0", "t1"]);
    b.app.hacer(Accion::Proyector(Op::Ocultar));
    assert!(b.vl().oculta(0));
    b.app.hacer(Accion::Proyector(Op::Eliminar));
    assert_eq!(b.vl().num(), 2);
}

#[test]
fn notas_se_escriben_debajo() {
    let mut b = Banco::presentacion();
    let n = b.vl().sitio.notas;
    b.clic(n[0] + 40., n[1] + 20.);
    assert!(b.vl().notas_campo.is_some());
    b.escribe("Recordar");
    b.pulsa(Tecla::Intro, false, false);
    b.escribe("la cifra");
    b.pulsa(Tecla::Esc, false, false);
    assert_eq!(b.vl().notas_de(0), "Recordar\nla cifra");
    let mut e = b.releer();
    assert_eq!(e.notas(0), "Recordar\nla cifra");
    // Se pueden esconder para ganar sitio.
    b.accion(Accion::Notas);
    assert!(b.vl().sitio.notas[3] < 1.);
}

#[test]
fn texto_con_vinetas_y_niveles() {
    let mut b = Banco::presentacion();
    b.pulsa(Tecla::Letra('m'), true, false);
    let cuerpo = b.ids()[1];
    let c = b.centro_de(cuerpo);
    b.clic(c.0, c.1);
    b.escribe("uno\ndos");
    b.pulsa(Tecla::Inicio, false, false);
    b.pulsa(Tecla::Tab, false, false);
    let tv = b.vl().forma(cuerpo).unwrap().texto.clone().unwrap();
    assert_eq!((tv.parrafos[0].nivel, tv.parrafos[1].nivel), (0, 1));
    b.pulsa(Tecla::Tab, false, true);
    let tv = b.vl().forma(cuerpo).unwrap().texto.clone().unwrap();
    assert_eq!(tv.parrafos[1].nivel, 0);
    b.app.hacer(Accion::AlinH(1));
    let tv = b.vl().forma(cuerpo).unwrap().texto.clone().unwrap();
    assert_eq!(tv.parrafos[1].alin, 1);
}

#[test]
fn presenta_con_transiciones_y_vuelve() {
    let mut b = Banco::nuevo();
    b.app.nuevo_documento();
    let pag = |n: usize| maquetacion::Pagina { ancho: 400., alto: 300., ordenes: vec![Orden::Rect { x: 0., y: 0., w: 400., h: 300., color: n as u32 + 1 }], ..Default::default() };
    let tr = Transicion { tipo: Tipo::Empujar, dir: Dir::Izq, ms: 1 };
    b.app.poner_laminas(0, presentacion::Presentacion { paginas: (0..4).map(pag).collect(), ocultas: vec![false, true, false, false], notas: vec!["una nota".into(); 4], avisos: vec![], transiciones: vec![tr; 4] });
    b.pintar();
    assert_eq!(b.pulsa(Tecla::F5, false, false), Some(Orden2::Completa(true)));
    // Salta la oculta y, tras la última, avisa antes de salir.
    b.pulsa(Tecla::Der, false, false);
    assert!(b.app.animando());
    std::thread::sleep(std::time::Duration::from_millis(5));
    b.pintar();
    assert!(!b.app.animando());
    b.pulsa(Tecla::Der, false, false);
    assert_eq!(b.pulsa(Tecla::Der, false, false), None);
    b.pulsa(Tecla::Izq, false, false);
    assert_eq!(b.pulsa(Tecla::Esc, false, false), Some(Orden2::Completa(false)));
    assert_eq!(b.vl().actual, 3);
}

#[test]
fn transiciones_de_cada_tipo_mezclan_sin_salirse() {
    let m0 = Mapa { w: 8, h: 4, px: vec![0x0000FF; 32] };
    let m1 = Mapa { w: 8, h: 4, px: vec![0xFF0000; 32] };
    for (tp, _) in TIPOS {
        for dir in [Dir::Izq, Dir::Der, Dir::Arr, Dir::Aba] {
            for k in [0., 0.5, 1.] {
                let mut px = vec![0u32; 32];
                let mut l = Lienzo::nuevo(&mut px, 8, 4);
                super::laminas::fotograma(&mut l, &m0, &m1, &Transicion { tipo: tp, dir, ms: 100 }, k);
                if k == 1. {
                    assert!(px.iter().all(|c| *c & 0xFFFFFF == 0xFF0000), "{tp:?} {dir:?}");
                }
            }
        }
    }
}

#[test]
fn abre_edita_guarda_y_pregunta_al_cerrar() {
    let datos = Editor::en_blanco().bytes().unwrap();
    let p = std::env::temp_dir().join(format!("oficina-pp-{}.pptx", std::process::id()));
    std::fs::write(&p, &datos).unwrap();
    let mut b = Banco::nuevo();
    b.app.abrir(p.clone());
    b.esperar();
    assert!(matches!(b.app.vista(), Some(Vista::Laminas(_))));
    // Sin nada elegido, las letras no escriben.
    b.escribe("no");
    assert!(!b.app.pestanas[0].cambiado());
    let id = b.ids()[0];
    let c = b.centro_de(id);
    b.clic(c.0, c.1);
    b.escribe("Guardado");
    assert!(b.app.pestanas[0].cambiado());
    b.pulsa(Tecla::Letra('s'), true, false);
    assert!(!b.app.pestanas[0].cambiado(), "{:?}", b.app.pestanas[0].nota);
    let mut e = Editor::nuevo(std::fs::read(&p).unwrap()).unwrap();
    let (_, f) = e.dibujar(0, &mut b.app.fuentes).unwrap();
    assert!(f.iter().any(|f| f.texto.as_ref().is_some_and(|t| t.hitos.iter().any(|h| h.log == "Guardado"))));
    // Cerrar con cambios pregunta.
    b.escribe("!");
    b.pulsa(Tecla::Letra('w'), true, false);
    assert!(b.app.pregunta.is_some());
    std::fs::remove_file(p).unwrap();
}

#[test]
fn una_nueva_se_guarda_como_pptx() {
    let mut b = Banco::presentacion();
    let Some(Orden2::GuardarComo { nombre: sugerido, pdf: false, .. }) = b.pulsa(Tecla::Letra('s'), true, false) else { panic!("no pide dónde") };
    assert!(sugerido.ends_with(".pptx"), "{sugerido}");
    let ruta = std::env::temp_dir().join(format!("oficina-pn-{}.pptx", std::process::id()));
    let id = b.app.pestanas[0].id;
    b.app.evento(Evento::Guardar(id, Some(ruta.clone())));
    assert!(!b.app.pestanas[0].cambiado(), "{:?}", b.app.pestanas[0].nota);
    assert!(presentacion::abrir(&ruta, &mut b.app.fuentes, &mut |_| {}).is_ok_and(|p| p.paginas.len() == 1));
    std::fs::remove_file(ruta).unwrap();
}

/// Blank deck whose first slide shows the title on the first click and fades in the subtitle on the second.
fn animada() -> Vec<u8> {
    let mut q = ooxml::Paquete::de_bytes(Editor::en_blanco().bytes().unwrap()).unwrap();
    let s = String::from_utf8(q.parte("ppt/slides/slide1.xml").unwrap()).unwrap();
    let efecto = |n: u32, id: u32, preset: u32| format!(r#"<p:par><p:cTn id="{n}" fill="hold"><p:childTnLst><p:par><p:cTn id="{}" presetID="{preset}" presetClass="entr" nodeType="clickEffect"><p:childTnLst><p:set><p:cBhvr><p:cTn id="{}" dur="1"/><p:tgtEl><p:spTgt spid="{id}"/></p:tgtEl><p:attrNameLst><p:attrName>style.visibility</p:attrName></p:attrNameLst></p:cBhvr><p:to><p:strVal val="visible"/></p:to></p:set></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par>"#, n + 1, n + 2);
    let timing = format!(r#"<p:timing><p:tnLst><p:par><p:cTn id="1" dur="indefinite" restart="never" nodeType="tmRoot"><p:childTnLst><p:seq concurrent="1" nextAc="seek"><p:cTn id="2" dur="indefinite" nodeType="mainSeq"><p:childTnLst>{}{}</p:childTnLst></p:cTn><p:prevCondLst><p:cond evt="onPrev" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:prevCondLst><p:nextCondLst><p:cond evt="onNext" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:nextCondLst></p:seq></p:childTnLst></p:cTn></p:par></p:tnLst></p:timing>"#, efecto(3, 2, 1), efecto(6, 3, 10));
    let s = s.replace("</p:sld>", &format!("{timing}</p:sld>"));
    q.poner("ppt/slides/slide1.xml", s.into_bytes());
    q.escribir().unwrap()
}

#[test]
fn entradas_en_orden_de_clic_al_presentar() {
    let ruta = std::env::temp_dir().join(format!("oficina-anim-{}.pptx", std::process::id()));
    std::fs::write(&ruta, animada()).unwrap();
    let mut b = Banco::nuevo();
    b.app.abrir(ruta.clone());
    b.esperar();
    // Placeholders with text, so that there is something to hide.
    for i in 0..2 {
        let id = b.ids()[i];
        let c = b.centro_de(id);
        b.clic(c.0, c.1);
        b.escribe("algo");
        b.pulsa(Tecla::Esc, false, false);
    }
    b.pulsa(Tecla::Letra('m'), true, false);
    b.vl().ir(0).unwrap();
    assert_eq!(b.pulsa(Tecla::F5, false, false), Some(Orden2::Completa(true)));
    let n = |b: &mut Banco, c: usize| b.app.pagina_pase(0, c).unwrap().ordenes.len();
    assert_eq!(b.app.pasos_pase(0), 2);
    assert!(n(&mut b, 0) < n(&mut b, 1) && n(&mut b, 1) < n(&mut b, 2));
    // Two clicks stay on the first slide; the second one fades.
    b.pulsa(Tecla::Der, false, false);
    assert!(!b.app.animando());
    b.pulsa(Tecla::Der, false, false);
    assert!(b.app.animando());
    assert_eq!(b.app.pase.as_ref().map(|p| (p.i, p.clic)), Some((0, 2)));
    b.pulsa(Tecla::Der, false, false);
    assert_eq!(b.app.pase.as_ref().map(|p| (p.i, p.clic)), Some((1, 0)));
    // Going back shows the first slide complete.
    b.pulsa(Tecla::Izq, false, false);
    assert_eq!(b.app.pase.as_ref().map(|p| (p.i, p.clic)), Some((0, 2)));
    // Deleting the title drops its effect, so PowerPoint does not see a damaged file.
    b.pulsa(Tecla::Esc, false, false);
    let id = b.ids()[0];
    b.vl().sel = vec![id];
    b.pulsa(Tecla::Supr, false, false);
    let mut e = b.releer();
    assert_eq!(e.entradas(0).len(), 1);
    std::fs::remove_file(ruta).unwrap();
}

#[test]
fn un_odp_se_edita_y_se_guarda_como_odp() {
    let odp = odf::laminas::de_pptx(&Editor::en_blanco().bytes().unwrap()).unwrap().bytes;
    let ruta = std::env::temp_dir().join(format!("oficina-odp-{}.odp", std::process::id()));
    std::fs::write(&ruta, odp).unwrap();
    let mut b = Banco::nuevo();
    b.app.abrir(ruta.clone());
    b.esperar();
    let id = b.ids()[0];
    let c = b.centro_de(id);
    b.clic(c.0, c.1);
    b.escribe("Desde ODP");
    b.pulsa(Tecla::Letra('s'), true, false);
    assert!(!b.app.pestanas[0].cambiado(), "{:?}", b.app.pestanas[0].nota);
    // Still OpenDocument on disk, with the new text.
    let (pptx, _) = crate::formatos::leer(&ruta).unwrap();
    assert!(crate::formatos::odf(&ruta).is_some());
    let mut e = Editor::nuevo(pptx).unwrap();
    let (_, f) = e.dibujar(0, &mut b.app.fuentes).unwrap();
    assert!(f.iter().any(|f| f.texto.as_ref().is_some_and(|t| t.hitos.iter().any(|h| h.log.contains("ODP")))));
    std::fs::remove_file(ruta).unwrap();
}
