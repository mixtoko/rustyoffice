use super::pruebas::Banco;
use super::*;

impl Banco {
    fn doc() -> Banco {
        let mut b = Banco::nuevo();
        b.app.hacer(Accion::NuevoWord);
        b
    }
    fn vw(&self) -> &VistaWord {
        let Some(Vista::Word(v)) = self.app.vista() else { panic!("no es un documento") };
        v
    }
    fn teclea(&mut self, s: &str) {
        for c in s.chars() {
            let t = c.to_string();
            let k = match c {
                '\n' => Tecla::Intro,
                '\t' => Tecla::Tab,
                c => Tecla::Letra(c.to_lowercase().next().unwrap()),
            };
            self.app.tecla(k, Mods::default(), Some(&t));
        }
        self.pintar();
    }
    fn con(&mut self, k: Tecla, ctrl: bool, mayus: bool) -> Option<Orden2> {
        let r = self.app.tecla(k, Mods { ctrl, mayus, alt: false }, None);
        self.pintar();
        r
    }
    fn texto(&mut self) -> String {
        self.app.hacer(Accion::Todo);
        self.vw().copiar()
    }
    fn guardado(&mut self) -> documento::Documento {
        let b = self.app.pestanas[self.app.actual].bytes().unwrap();
        let p = std::env::temp_dir().join(format!("oficina-w-{}-{:p}.docx", std::process::id(), &b));
        std::fs::write(&p, b).unwrap();
        let d = documento::Documento::abrir(&p).unwrap();
        std::fs::remove_file(p).unwrap();
        d
    }
}

#[test]
fn escribir_moverse_y_borrar() {
    let mut b = Banco::doc();
    assert!(!b.app.pestanas[0].cambiado());
    b.teclea("Hola mundo\nSegunda línea");
    assert!(b.app.titulo().starts_with('•'));
    b.con(Tecla::Arr, false, false);
    b.con(Tecla::Inicio, false, false);
    b.teclea("¡");
    b.con(Tecla::Fin, false, false);
    b.teclea("!");
    assert_eq!(b.texto(), "¡Hola mundo!\nSegunda línea");
    b.con(Tecla::Inicio, true, false);
    b.con(Tecla::Der, true, false);
    b.con(Tecla::Der, false, false);
    b.con(Tecla::Supr, true, false);
    assert_eq!(b.texto(), "¡Hmundo!\nSegunda línea");
    b.con(Tecla::Letra('z'), true, false);
    assert_eq!(b.texto(), "¡Hola mundo!\nSegunda línea");
    // Con mayúsculas se elige, y lo que se escribe lo sustituye.
    b.con(Tecla::Inicio, true, false);
    b.con(Tecla::Fin, false, true);
    b.teclea("X");
    assert_eq!(b.texto(), "X\nSegunda línea");
    b.con(Tecla::Fin, true, false);
    b.con(Tecla::Izq, true, true);
    let Some(Orden2::Copiar(s)) = b.con(Tecla::Letra('x'), true, false) else { panic!() };
    assert_eq!(s, "línea");
    b.con(Tecla::Inicio, true, false);
    b.app.pegar(&s);
    assert_eq!(b.texto(), "líneaX\nSegunda ");
}

#[test]
fn formato_y_listas() {
    let mut b = Banco::doc();
    b.accion(Accion::Negrita);
    b.teclea("Fuerte");
    b.accion(Accion::Negrita);
    b.teclea(" normal\n");
    b.accion(Accion::ListaTexto(true));
    b.teclea("uno\ndos\n\tnivel");
    let a = b.vw().aspecto();
    assert_eq!((a.lista, a.negrita), (2, false));
    let d = b.guardado();
    let mut v = vec![];
    documento::parrafos(&d.secciones[0].bloques, &mut |p| v.push((p.marca.as_ref().map(|m| m.texto.clone()).unwrap_or_default(), p.logico(), p.trozos[0].prop.negrita)));
    assert_eq!(v[0], (String::new(), "Fuerte normal".into(), true));
    assert_eq!(v[1..].iter().map(|x| format!("{}{}", x.0, x.1)).collect::<Vec<_>>(), ["1.uno", "2.dos", "a.nivel"]);
    // El estilo de título sale en el menú aunque el documento no lo tenga.
    b.con(Tecla::Inicio, true, false);
    b.accion(Accion::MenuEstilos);
    b.accion(Accion::Estilo(1));
    assert_eq!(b.vw().aspecto().parrafo.as_deref(), Some("Título 1"));
    assert_eq!(b.vw().aspecto().tam, 18.);
    b.accion(Accion::AlinH(1));
    assert_eq!(b.vw().aspecto().alin, 1);
    b.accion(Accion::Deshacer);
    b.accion(Accion::Deshacer);
    assert_eq!(b.vw().aspecto().tam, 11.);
}

#[test]
fn tablas_imagen_y_reemplazo() {
    let mut b = Banco::doc();
    b.teclea("antes\n");
    b.accion(Accion::MenuInsertar);
    b.accion(Accion::MenuTabla);
    b.accion(Accion::Tabla(2, 2));
    b.teclea("a\tb\tc\td\te");
    assert_eq!(b.texto(), "antes\na\nb\nc\nd\ne\n\n");
    b.con(Tecla::Inicio, true, false);
    b.con(Tecla::Aba, false, false);
    b.con(Tecla::Aba, false, false);
    b.teclea("!");
    assert!(b.vw().en_tabla() && b.texto().contains("!"));
    let mut png = vec![];
    image::RgbImage::from_pixel(8, 4, image::Rgb([9, 9, 9])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let r = std::env::temp_dir().join(format!("oficina-im-{}.png", std::process::id()));
    std::fs::write(&r, png).unwrap();
    b.con(Tecla::Fin, true, false);
    let Some(Orden2::Imagen(id)) = b.app.hacer(Accion::Imagen) else { panic!() };
    b.app.evento(Evento::Imagen(id, r.clone()));
    b.teclea("pie antes");
    std::fs::remove_file(r).unwrap();
    let mut im = 0;
    documento::parrafos(&b.guardado().secciones[0].bloques, &mut |p| im += p.trozos.iter().filter(|t| matches!(t.cont, documento::Cont::Objeto(_))).count());
    assert_eq!(im, 1);
    b.con(Tecla::Letra('h'), true, false);
    b.teclea("antes\tluego");
    b.accion(Accion::Reemplazar(false));
    assert_eq!(b.vw().hallazgos.len(), 1);
    b.accion(Accion::Reemplazar(true));
    let t = b.texto();
    assert!(t.starts_with("luego\n") && t.ends_with("pie luego"), "{t:?}");
}

#[test]
fn editar_uno_abierto_y_guardarlo() {
    let datos = documento::edicion::Editor::en_blanco().bytes().unwrap();
    let p = std::env::temp_dir().join(format!("oficina-ab-{}.docx", std::process::id()));
    std::fs::write(&p, &datos).unwrap();
    let mut b = Banco::nuevo();
    b.app.abrir(p.clone());
    b.esperar();
    // Sin cursor, las teclas no escriben nada.
    b.teclea("no");
    assert!(!b.app.pestanas[0].cambiado());
    let c = b.app.contenido;
    b.clic(c[0] + c[2] / 2., c[1] + 200.);
    b.teclea("Sí, guardado");
    assert!(b.app.pestanas[0].cambiado());
    b.con(Tecla::Letra('s'), true, false);
    assert!(!b.app.pestanas[0].cambiado(), "{:?}", b.app.pestanas[0].nota);
    assert_eq!(documento::Documento::abrir(&p).unwrap().secciones.len(), 1);
    let mut f = documento::edicion::Editor::nuevo(std::fs::read(&p).unwrap()).unwrap();
    assert_eq!(f.logico(f.inicio().p), "Sí, guardado");
    f.bytes().unwrap();
    // Cerrar con cambios pregunta.
    b.teclea("!");
    b.con(Tecla::Letra('w'), true, false);
    assert!(b.app.pregunta.is_some());
    std::fs::remove_file(p).unwrap();
}
#[test]
fn exporta_a_pdf() {
    let dir = std::env::temp_dir().join(format!("oficina-pdf-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut b = Banco::doc();
    b.teclea("Hola");
    b.app.hacer(Accion::Nuevo);
    b.pintar();
    // Una hoja vacía no da un PDF en blanco.
    for (i, bien) in [(0, true), (1, false)] {
        b.app.actual = i;
        let id = b.app.pestanas[i].id;
        assert!(matches!(b.app.elegir_pdf(), Some(Orden2::GuardarComo { pdf: true, .. })));
        let ruta = dir.join(format!("{i}.pdf"));
        b.app.evento(Evento::Guardar(id, Some(ruta.clone())));
        let t = std::time::Instant::now();
        while b.app.pestanas[i].conversion.is_some() {
            assert!(t.elapsed().as_secs() < 20);
            b.esperar_evento();
        }
        assert_eq!(std::fs::read(&ruta).is_ok_and(|x| x.starts_with(b"%PDF-")), bien, "{:?}", b.app.pestanas[i].nota);
    }
    assert!(b.app.pestanas[0].cambiado(), "exportar no es guardar");
    std::fs::remove_dir_all(&dir).unwrap();
}
#[test]
fn presenta_y_vuelve() {
    let mut b = Banco::nuevo();
    b.app.nuevo_documento();
    let pag = |n: usize| maquetacion::Pagina { ancho: 400., alto: 300., ordenes: vec![Orden::Rect { x: 0., y: 0., w: 400., h: 300., color: n as u32 + 1 }], ..Default::default() };
    b.app.poner_laminas(0, presentacion::Presentacion { paginas: (0..4).map(pag).collect(), ocultas: vec![false, true, false, false], notas: vec!["una nota".into(); 4], avisos: vec![] });
    b.pintar();
    assert_eq!(b.con(Tecla::F5, false, false), Some(Orden2::Completa(true)));
    // Salta la oculta y, tras la última, avisa antes de salir.
    b.con(Tecla::Der, false, false);
    b.con(Tecla::Der, false, false);
    assert_eq!(b.con(Tecla::Der, false, false), None);
    b.con(Tecla::Izq, false, false);
    assert_eq!(b.con(Tecla::Esc, false, false), Some(Orden2::Completa(false)));
    assert!(b.app.vista().is_some() && b.vw().pagina_actual() == 3);
    // Escribir o guardar no cambia nada.
    b.teclea("hola");
    b.con(Tecla::Letra('v'), true, false);
    b.app.pegar("x");
    b.con(Tecla::Letra('s'), true, false);
    assert!(!b.app.pestanas[0].cambiado());
    b.accion(Accion::Notas);
    assert!(b.app.notas_actuales().is_some());
}
fn docx(t: &str) -> Vec<u8> {
    let mut e = documento::edicion::Editor::en_blanco();
    let i = e.inicio();
    e.escribir((i, i), t, &[]).unwrap();
    e.bytes().unwrap()
}
struct Carpeta(PathBuf);
impl Carpeta {
    fn nueva(n: &str) -> Carpeta {
        let d = std::env::temp_dir().join(format!("oficina-{n}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        Carpeta(d)
    }
    fn con(&self, n: &str, b: &[u8]) -> PathBuf {
        let r = self.0.join(n);
        std::fs::write(&r, b).unwrap();
        r
    }
}
impl Drop for Carpeta {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
impl Banco {
    fn abierto(&mut self, r: &Path) {
        self.app.abrir(r.to_path_buf());
        self.esperar();
        let c = self.app.contenido;
        self.clic(c[0] + c[2] / 2., c[1] + 200.);
    }
}
#[test]
fn la_pregunta_es_de_su_pestana() {
    let d = Carpeta::nueva("pregunta");
    let (pa, pb) = (d.con("a.docx", &docx("AAA")), d.con("b.docx", &docx("BBB")));
    let mut b = Banco::nuevo();
    for r in [&pa, &pb] {
        b.abierto(r);
        b.teclea("x");
    }
    b.app.pedir_cerrar(0);
    b.app.evento(Evento::Abrir(vec![pb]));
    assert_eq!(b.app.actual, 1);
    b.pintar();
    b.accion(Accion::NoGuardar(Tras::Cerrar));
    assert_eq!(b.app.pestanas.iter().map(|p| (p.titulo.as_str(), p.cambiado())).collect::<Vec<_>>(), [("b.docx", true)]);
}
#[test]
fn recarga_sin_perder_lo_escrito() {
    let d = Carpeta::nueva("recarga");
    let r = d.con("r.docx", &docx("uno"));
    let mut b = Banco::nuevo();
    b.abierto(&r);
    d.con("r.docx", &docx("dos, de otro programa"));
    b.app.comprobar();
    assert!(b.app.leyendo());
    b.teclea("x");
    assert!(!b.app.pestanas[0].cambiado() && b.app.pestanas[0].nota.as_ref().unwrap().contains("Espera"));
    b.esperar();
    assert!(b.texto().contains("dos, de otro"));
    // La versión nueva no se puede leer: no se pisa sin preguntar.
    let c = b.app.contenido;
    b.clic(c[0] + c[2] / 2., c[1] + 200.);
    d.con("r.docx", b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1 con clave");
    b.app.comprobar();
    b.esperar();
    b.app.comprobar();
    assert!(!b.app.leyendo(), "no se reintenta sin parar");
    b.teclea("x");
    assert!(b.app.pestanas[0].cambiado(), "{:?}", b.app.pestanas[0].nota);
    b.con(Tecla::Letra('s'), true, false);
    assert!(b.app.pregunta.as_ref().unwrap().texto.contains("Otro programa"));
    assert!(std::fs::read(&r).unwrap().ends_with(b"con clave"));
}
#[test]
fn pdf_y_recarga() {
    let d = Carpeta::nueva("pdf-recarga");
    let r = d.con("c.docx", &docx("uno"));
    let mut b = Banco::nuevo();
    b.abierto(&r);
    b.app.exportar(d.0.join("c.pdf"));
    b.con(Tecla::F5, false, false);
    assert!(b.app.leyendo() && b.app.pestanas[0].conversion.is_none());
    b.esperar();
    // Un nombre sin extensión es de PDF, no de Word.
    b.app.hacer(Accion::ExportarPdf);
    let Some(Orden2::GuardarComo { id, .. }) = b.con(Tecla::Intro, false, false) else { panic!() };
    b.app.evento(Evento::Guardar(id, Some(d.0.join("salida"))));
    assert_eq!(b.app.pestanas[0].ruta, r);
    assert!(b.app.pestanas[0].conversion.is_some() && !d.0.join("salida.docx").exists());
}
#[test]
fn celda_a_medias_no_se_pierde() {
    let mut b = Banco::nuevo();
    b.accion(Accion::Nuevo);
    b.teclea("=SUMA(");
    assert_eq!(b.app.salir(), None);
    b.app.pedir_cerrar(0);
    assert!(b.app.pestanas.len() == 1 && b.app.editando());
    b.app.hacer(Accion::NuevoWord);
    assert_eq!(b.app.salir(), None);
    assert!(b.app.editando(), "vuelve a la celda");
}
