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
    assert_eq!(e.efectos(0).len(), 1);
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

/// A new presentation with three slides, the second one with notes, shown from the first.
fn en_pase() -> Banco {
    let mut b = Banco::presentacion();
    b.pulsa(Tecla::Letra('m'), true, false);
    b.pulsa(Tecla::Letra('m'), true, false);
    b.vl().editor.as_mut().unwrap().poner_notas(1, "Recordar la cifra de ventas").unwrap();
    b.vl().ir(0).unwrap();
    assert_eq!(b.pulsa(Tecla::F5, false, false), Some(Orden2::Completa(true)));
    b
}
fn pos(b: &Banco) -> Option<usize> {
    b.app.pase.as_ref().map(|p| p.i)
}

#[test]
fn el_pase_se_maneja_con_teclas_menu_y_numero() {
    use super::laminas::FILA_MENU;
    let mut b = en_pase();
    // Black screen: the next key brings the slide back without moving.
    b.pulsa(Tecla::Letra('b'), false, false);
    assert_eq!(b.app.pase.as_ref().unwrap().pantalla, Some(0));
    b.pulsa(Tecla::Der, false, false);
    assert_eq!((pos(&b), b.app.pase.as_ref().unwrap().pantalla), (Some(0), None));
    b.pulsa(Tecla::Letra('w'), false, false);
    assert_eq!(b.app.pase.as_ref().unwrap().pantalla, Some(0xFFFFFF));
    b.pulsa(Tecla::Letra('w'), false, false);
    assert_eq!(b.app.pase.as_ref().unwrap().pantalla, None);
    // A number and Enter jump to that slide; Home and End go to the ends.
    b.pulsa(Tecla::Letra('3'), false, false);
    assert_eq!(b.app.pase.as_ref().unwrap().numero, "3");
    b.pulsa(Tecla::Intro, false, false);
    assert_eq!(pos(&b), Some(2));
    b.pulsa(Tecla::Inicio, false, false);
    assert_eq!(pos(&b), Some(0));
    b.pulsa(Tecla::Fin, false, false);
    assert_eq!(pos(&b), Some(2));
    // The right button opens a menu; its second item goes back.
    b.app.pulsar_derecho(100., 100.);
    b.pintar();
    assert!(b.app.pase.as_ref().unwrap().menu.is_some());
    b.clic(140., 100. + 4. + FILA_MENU * 1.5);
    assert_eq!(pos(&b), Some(1));
    assert!(b.app.pase.as_ref().unwrap().menu.is_none());
    // "Go to slide" opens the list beside it, and a slide of it is chosen.
    b.app.pulsar_derecho(100., 100.);
    b.clic(140., 100. + 4. + FILA_MENU * 2.5);
    assert!(b.app.pase.as_ref().unwrap().menu.is_some(), "the list stays open");
    b.clic(100. + 270. + 40., 100. + 2. * FILA_MENU + 4. + FILA_MENU * 0.5);
    assert_eq!(pos(&b), Some(0));
    // A click advances; the laser pointer hides the system one.
    b.clic(400., 300.);
    assert_eq!(pos(&b), Some(1));
    b.pulsa(Tecla::Letra('l'), false, false);
    assert!(b.app.cursor_oculto());
    assert_eq!(b.pulsa(Tecla::Esc, false, false), Some(Orden2::Completa(false)));
    assert_eq!(b.vl().actual, 1, "the editor stays on the last slide shown");
}

#[test]
fn la_consola_del_presentador_lleva_reloj_notas_y_miniaturas() {
    use super::laminas::Mando;
    use std::time::{Duration, Instant};
    let mut b = en_pase();
    assert!(b.app.proximo_tic().is_some_and(|t| t <= Instant::now() + super::laminas::CURSOR_QUIETO), "only to hide the pointer");
    b.pulsa(Tecla::Letra('c'), false, false);
    assert!(b.app.pase.as_ref().unwrap().consola.visible);
    // While it is visible the clock ticks, at most once a second.
    let t = b.app.proximo_tic().unwrap();
    assert!(t <= Instant::now() + Duration::from_millis(1001), "{t:?}");
    // Its thumbnails jump to their slide.
    let z = b.app.zonas.iter().find(|z| z.1 == Accion::Proyector(Op::Pase(Mando::Ir(1)))).map(|z| z.0).expect("thumbnail of slide 2");
    b.clic(z[0] + z[2] / 2., z[1] + 10.);
    assert_eq!(pos(&b), Some(1));
    // Buttons: next, and the notes text size.
    let tam = b.app.pase.as_ref().unwrap().consola.tam;
    let z = b.app.zonas.iter().find(|z| z.1 == Accion::Proyector(Op::Pase(Mando::Letra(1)))).map(|z| z.0).unwrap();
    b.clic(z[0] + 4., z[1] + 4.);
    assert!(b.app.pase.as_ref().unwrap().consola.tam > tam);
    b.app.rueda(0., 120., Mods::default());
    // The timer stops while paused and starts again from zero.
    b.app.mando_pase(Mando::Pausa);
    let a = b.app.pase.as_ref().unwrap().consola.transcurrido();
    std::thread::sleep(Duration::from_millis(15));
    assert_eq!(b.app.pase.as_ref().unwrap().consola.transcurrido(), a);
    b.app.mando_pase(Mando::Reiniciar);
    assert_eq!(b.app.pase.as_ref().unwrap().consola.transcurrido(), Duration::ZERO);
    b.app.mando_pase(Mando::Pausa);
    // Back to the show: no clock any more, and the pointer hides when still.
    b.pulsa(Tecla::Letra('c'), false, false);
    b.app.pase.as_mut().unwrap().movido = Instant::now() - super::laminas::CURSOR_QUIETO;
    assert!(b.app.cursor_oculto() && b.app.proximo_tic().is_none());
    // With its own window, the show is drawn there and this one is the console.
    b.app.pase_aparte(true);
    let mut px = vec![0u32; 320 * 200];
    b.app.pintar_aparte(&mut px, 320, 200, 1.);
    assert!(px.iter().any(|p| *p == 0xFFFFFF), "the slide is drawn in the other window");
    b.pintar();
    assert!(b.app.zonas.iter().any(|z| z.1 == Accion::Proyector(Op::Pase(Mando::Cambiar))));
    assert!(!b.app.cursor_oculto() || b.app.pase.as_ref().unwrap().aparte);
}

#[test]
fn las_formas_entran_y_salen_volando_barriendo_o_con_zoom() {
    use presentacion::animacion::Efecto;
    use presentacion::transicion::Dir;
    let mut b = Banco::presentacion();
    b.app.hacer(Accion::Proyector(Op::Forma(0)));
    b.pintar();
    let id = b.vl().sel[0];
    let e = b.vl().editor.as_mut().unwrap();
    e.poner_efecto(0, &[id], Some((Efecto::Volar(Dir::Aba), false))).unwrap();
    e.poner_efecto(0, &[id], Some((Efecto::Zoom, true))).unwrap();
    assert_eq!(e.efectos(0).len(), 2);
    b.pulsa(Tecla::F5, false, false);
    assert_eq!(b.app.pasos_pase(0), 2);
    let n = |b: &mut Banco, c: usize| b.app.pagina_pase(0, c).unwrap().ordenes.len();
    assert!(n(&mut b, 0) < n(&mut b, 1) && n(&mut b, 2) == n(&mut b, 0), "in after the first click, out after the second");
    b.pulsa(Tecla::Der, false, false);
    assert!(b.app.animando(), "it flies in");
    for _ in 0..3 {
        b.pintar();
    }
    std::thread::sleep(std::time::Duration::from_millis(520));
    b.pintar();
    assert!(!b.app.animando());
    b.pulsa(Tecla::Der, false, false);
    assert!(b.app.animando(), "it zooms out");
    b.pulsa(Tecla::Esc, false, false);
    // Removing the effects leaves the slide without timing.
    let e = b.vl().editor.as_mut().unwrap();
    e.poner_efecto(0, &[id], None).unwrap();
    assert!(e.efectos(0).is_empty());
}

#[test]
fn zoom_clasificador_patron_y_otro_diseno() {
    let mut b = Banco::presentacion();
    b.ids();
    // Ctrl++ zooms in; the wheel then scrolls the slide instead of changing it.
    b.pulsa(Tecla::Letra('+'), true, false);
    b.pulsa(Tecla::Letra('+'), true, false);
    assert!(b.vl().zoom() > 1.2);
    let l = b.vl().sitio.lienzo;
    b.app.mover(l[0] + l[2] / 2., l[1] + l[3] / 2.);
    b.app.rueda(0., 40., Mods::default());
    b.pintar();
    assert!(b.vl().extra.desp.1 > 0., "scrolls the zoomed slide");
    b.pulsa(Tecla::Letra('0'), true, false);
    assert_eq!((b.vl().zoom(), b.vl().extra.desp), (1., (0., 0.)));
    // Sorter: the third slide dragged to the front, and back with a double click.
    for _ in 0..2 {
        b.pulsa(Tecla::Letra('m'), true, false);
    }
    let vers: Vec<u64> = (0..3).map(|i| b.vl().ver(i)).collect();
    b.app.hacer(Accion::Proyector(Op::Modo(1)));
    b.pintar();
    assert_eq!(b.vl().extra.modo, Modo::Clasificador);
    let r = b.vl().extra.rejilla;
    let centro = |i: usize| (r.x0 + (i % r.n) as f32 * r.cw + r.cw / 2., r.y0 + (i / r.n) as f32 * r.rh + r.th / 2.);
    assert_eq!(b.vl().mini_rejilla(centro(2).0, centro(2).1), Some(2));
    b.arrastra(centro(2), (r.x0 + 2., centro(0).1));
    assert_eq!(b.vl().actual, 0);
    assert_eq!(b.vl().ver(0), vers[2], "the third is now first");
    b.app.mover(centro(1).0, centro(1).1);
    b.app.pulsar(centro(1).0, centro(1).1, Mods::default(), 2);
    b.app.soltar(centro(1).0, centro(1).1);
    b.pintar();
    assert_eq!((b.vl().extra.modo, b.vl().actual), (Modo::Normal, 1));
    // Master view: the layout of the slide in view, then the next one; Esc goes back.
    b.app.hacer(Accion::Proyector(Op::Modo(2)));
    b.pintar();
    assert_eq!(b.vl().extra.modo, Modo::Patron);
    let k = b.vl().actual;
    assert!(k >= presentacion::edicion::PATRON);
    b.pulsa(Tecla::Aba, false, false);
    assert_ne!(b.vl().actual, k);
    b.pulsa(Tecla::Esc, false, false);
    assert_eq!((b.vl().extra.modo, b.vl().actual), (Modo::Normal, 1));
    // Another layout for the slide in view.
    b.vl().ir(0).unwrap();
    let n = b.vl().editor.as_ref().unwrap().disenos().len();
    let antes = b.vl().editor.as_mut().unwrap().diseno_de(0);
    let otro = (0..n).find(|k| Some(*k) != antes).unwrap();
    b.app.hacer(Accion::Proyector(Op::Diseno(otro as u8)));
    assert_eq!(b.vl().editor.as_mut().unwrap().diseno_de(0), Some(otro));
    assert!(b.releer().num() == 3);
}

#[test]
fn las_celdas_de_una_tabla_se_escriben() {
    let mut b = Banco::presentacion();
    b.ids();
    b.app.hacer(Accion::Tabla(2, 2));
    b.pintar();
    let t = *b.vl().sel.first().unwrap();
    let celda = |b: &mut Banco, k: usize| {
        let c = b.vl().forma(t).unwrap().celdas[k].caja;
        b.vl().a_pantalla(None, (c[0] + c[2] / 2., c[1] + c[3] / 2.))
    };
    // A click on the chosen table writes in the cell under it.
    let p = celda(&mut b, 1);
    b.clic(p.0, p.1);
    assert_eq!(b.vl().celda_actual(), Some((0, 1)));
    b.escribe("b");
    b.pulsa(Tecla::Tab, false, false);
    assert_eq!(b.vl().celda_actual(), Some((1, 0)));
    b.escribe("c");
    b.pulsa(Tecla::Tab, false, true);
    assert_eq!(b.vl().celda_actual(), Some((0, 1)), "Shift+Tab goes back");
    // Tab in the last cell adds a row.
    let p = celda(&mut b, 3);
    b.clic(p.0, p.1);
    b.escribe("d");
    b.pulsa(Tecla::Tab, false, false);
    assert_eq!(b.vl().celda_actual(), Some((2, 0)));
    b.escribe("e");
    b.app.hacer(Accion::Proyector(Op::Tabla(4)));
    b.pintar();
    assert_eq!(b.vl().forma(t).unwrap().celdas.len(), 9);
    // The new, empty column goes again.
    b.vl().extra.celda_menu = Some((0, 1));
    b.app.hacer(Accion::Proyector(Op::Tabla(5)));
    b.pintar();
    assert_eq!(b.vl().forma(t).unwrap().celdas.len(), 6);
    let mut e = b.releer();
    let (_, f) = e.dibujar(0, &mut b.app.fuentes).unwrap();
    let textos: Vec<String> = f.iter().find(|x| !x.celdas.is_empty()).unwrap().celdas.iter().map(|c| c.texto.hitos.iter().map(|h| h.log.clone()).collect()).collect();
    assert_eq!(textos, ["", "b", "c", "d", "e", ""]);
}

#[test]
fn girar_agrupar_animar_y_exportar() {
    let mut b = Banco::presentacion();
    b.ids();
    b.app.hacer(Accion::Proyector(Op::Forma(0)));
    b.pintar();
    let a = *b.vl().sel.first().unwrap();
    // The handle above the shape turns it; square angles hold.
    let f = b.vl().forma(a).unwrap().clone();
    let g = b.vl().asa_giro(&f).expect("rotation handle");
    let c = b.centro_de(a);
    b.arrastra(g, (c.0 + 120., c.1 + 2.));
    assert!((b.vl().forma(a).unwrap().giro - 90.).abs() < 0.5, "{}", b.vl().forma(a).unwrap().giro);
    b.app.hacer(Accion::Proyector(Op::Girar(-90)));
    b.pintar();
    assert!(b.vl().forma(a).unwrap().giro.abs() < 0.01);
    // Two shapes grouped and ungrouped.
    b.app.hacer(Accion::Proyector(Op::Forma(1)));
    b.pintar();
    let z = *b.vl().sel.first().unwrap();
    b.vl().sel = vec![a, z];
    let antes = b.ids().len();
    b.app.hacer(Accion::Proyector(Op::Agrupar));
    b.pintar();
    assert_eq!(b.ids().len(), antes - 1);
    b.app.hacer(Accion::Proyector(Op::Desagrupar));
    b.pintar();
    assert_eq!(b.ids().len(), antes);
    // An entrance and an exit, shown as numbered marks while editing.
    let ids = b.vl().sel.clone();
    b.vl().sel = vec![ids[0]];
    b.app.hacer(Accion::Proyector(Op::Efecto(2, false)));
    b.vl().sel = vec![ids[1]];
    b.app.hacer(Accion::Proyector(Op::Efecto(4, true)));
    b.pintar();
    assert_eq!(b.vl().efectos_vistos(), [(ids[0], 0, false), (ids[1], 1, true)]);
    b.app.hacer(Accion::Proyector(Op::Efecto(mas::QUITAR, false)));
    assert_eq!(b.vl().efectos_vistos().len(), 1);
    // The slide as a PNG.
    let Some(Orden2::GuardarComo { nombre, .. }) = b.app.hacer(Accion::Proyector(Op::ExportarPng)) else { panic!("asks where") };
    assert!(nombre.ends_with("-1.png"), "{nombre}");
    let ruta = std::env::temp_dir().join(format!("oficina-png-{}.png", std::process::id()));
    let id = b.app.pestanas[0].id;
    b.app.evento(Evento::Guardar(id, Some(ruta.clone())));
    let (w, h) = image::image_dimensions(&ruta).unwrap();
    assert_eq!((w, h), (1920, 1080));
    std::fs::remove_file(ruta).unwrap();
}

#[test]
fn buscar_y_reemplazar_en_todas_las_diapositivas() {
    let mut b = Banco::presentacion();
    for i in 0..2 {
        if i > 0 {
            b.pulsa(Tecla::Letra('m'), true, false);
        }
        let id = b.ids()[0];
        let c = b.centro_de(id);
        b.clic(c.0, c.1);
        b.escribe("Un gato");
        b.pulsa(Tecla::Esc, false, false);
        b.pulsa(Tecla::Esc, false, false);
    }
    b.vl().ir(0).unwrap();
    b.pulsa(Tecla::Letra('f'), true, false);
    for c in "GATO".chars() {
        b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
    }
    b.pintar();
    assert_eq!(b.vl().extra.hallazgos.len(), 2);
    assert!(b.vl().texto.as_ref().is_some_and(|t| t.ancla != t.cur), "the result is selected");
    b.pulsa(Tecla::F3, false, false);
    assert_eq!((b.vl().extra.cual, b.vl().actual), (1, 1));
    b.app.hacer(Accion::Reemplazo);
    for c in "perro".chars() {
        b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
    }
    b.app.hacer(Accion::Reemplazar(true));
    b.pintar();
    assert!(b.vl().extra.hallazgos.is_empty());
    let mut e = b.releer();
    assert_eq!(e.buscar("Un perro", true).len(), 2);
}
