use super::pruebas::Banco;
use super::*;

impl Banco {
    fn escribir(&mut self, s: &str) {
        for c in s.chars() {
            let t = c.to_string();
            self.app.tecla(Tecla::Letra(c.to_lowercase().next().unwrap()), Mods::default(), Some(&t));
        }
        self.pintar();
    }
    fn intro(&mut self, s: &str) {
        self.escribir(s);
        self.tecla(Tecla::Intro, false);
    }
    fn hoja(&self) -> &VistaHoja {
        let Some(Vista::Hoja(v)) = self.app.vista() else { panic!("no es una hoja") };
        v
    }
    fn valor(&self, a1: &str) -> String {
        let (f, c) = ::hoja::referencia(a1).unwrap();
        let v = self.hoja();
        v.libro.visible(&v.hoja().unwrap(), f, c)
    }
    fn centro(&self, a1: &str) -> (f32, f32) {
        let c = self.hoja().caja(::hoja::Rango::leer(a1).unwrap());
        (c[0] + c[2] / 2., c[1] + c[3] / 2.)
    }
    fn arrastrar(&mut self, a: (f32, f32), b: (f32, f32)) {
        self.pintar();
        self.app.mover(a.0, a.1);
        self.app.pulsar(a.0, a.1, Mods::default(), 1);
        self.app.mover(b.0, b.1);
        self.app.soltar(b.0, b.1);
        self.pintar();
    }
    fn ir(&mut self, a1: &str) {
        let (x, y) = self.centro(a1);
        self.clic(x, y);
    }
    fn nota(&self) -> String {
        self.app.pestanas[self.app.actual].nota.clone().unwrap_or_default()
    }
    fn con_datos() -> Banco {
        let mut b = Banco::nuevo();
        b.accion(Accion::Nuevo);
        for s in ["10", "20", "30,5"] {
            b.intro(s);
        }
        b
    }
}

#[test]
fn escribe_calcula_y_deshace() {
    let mut b = Banco::con_datos();
    assert!(b.app.titulo().starts_with('•'));
    // Pointing with the mouse and with the arrows.
    b.ir("C1");
    b.escribir("=su");
    b.tecla(Tecla::Tab, false);
    let (p, q) = (b.centro("A1"), b.centro("A3"));
    b.arrastrar(p, q);
    b.escribir(")+");
    b.tecla(Tecla::Izq, false);
    b.tecla(Tecla::Izq, false);
    assert_eq!(b.app.pestanas[0].celda.as_ref().unwrap().campo.texto, "=SUMA(A1:A3)+A1");
    b.tecla(Tecla::F4, false);
    b.tecla(Tecla::Intro, false);
    assert_eq!(b.valor("C1"), "70,5");
    b.ir("A1");
    b.intro("1");
    assert_eq!(b.valor("C1"), "52,5");
    b.tecla(Tecla::Letra('z'), true);
    assert_eq!((b.valor("A1"), b.valor("C1")), ("10".into(), "70,5".into()));
    b.tecla(Tecla::Letra('y'), true);
    assert_eq!(b.valor("C1"), "52,5");
    // A bad formula stays open so it can be fixed.
    b.ir("D1");
    b.intro("=SUMA(");
    b.ir("E5");
    assert!(b.app.editando());
    assert!(!b.nota().is_empty());
    b.tecla(Tecla::Esc, false);
    assert!(!b.app.editando() && b.valor("D1").is_empty());
    // Esc changes nothing; F2 edits what is there.
    b.ir("A3");
    b.tecla(Tecla::F2, false);
    b.tecla(Tecla::Borrar, false);
    b.tecla(Tecla::Borrar, false);
    b.tecla(Tecla::Intro, false);
    assert_eq!(b.valor("A3"), "30");
    b.ir("A3");
    b.tecla(Tecla::Supr, false);
    assert_eq!(b.valor("A3"), "");
}
#[test]
fn copia_pega_rellena_y_ajusta() {
    let mut b = Banco::con_datos();
    b.ir("B1");
    b.intro("=A1*2");
    b.ir("B1");
    let Some(Orden2::Copiar(s)) = b.tecla(Tecla::Letra('c'), true) else { panic!() };
    assert_eq!(b.hoja().marcas.len(), 1);
    b.ir("B2");
    assert_eq!(b.tecla(Tecla::Letra('v'), true), Some(Orden2::Pegar));
    b.app.pegar(&s);
    assert_eq!(b.valor("B2"), "40");
    // Double click on the handle: as far as the data next to it goes.
    b.ir("B2");
    let c = b.hoja().caja(::hoja::Rango::leer("B2").unwrap());
    b.pintar();
    b.app.pulsar(c[0] + c[2], c[1] + c[3], Mods::default(), 2);
    b.app.soltar(c[0] + c[2], c[1] + c[3]);
    assert_eq!(b.valor("B3"), "61");
    // Dragging a series.
    let (p, q) = (b.centro("A1"), b.centro("A2"));
    b.arrastrar(p, q);
    let c = b.hoja().caja(::hoja::Rango::leer("A1:A2").unwrap());
    let q = b.centro("A5");
    b.arrastrar((c[0] + c[2], c[1] + c[3]), q);
    assert_eq!((b.valor("A3"), b.valor("A5")), ("30".into(), "50".into()));
    // Cut and paste from outside.
    b.ir("A1");
    b.tecla(Tecla::Letra('x'), true);
    b.ir("D1");
    b.app.pegar("10");
    assert_eq!((b.valor("A1"), b.valor("D1"), b.valor("B1")), ("".into(), "10".into(), "20".into()));
    b.ir("F1");
    b.app.pegar("uno\t1,5\r\ndos\t2");
    assert_eq!((b.valor("F2"), b.valor("G1")), ("dos".into(), "1,5".into()));
    // Column width from the header.
    let c = b.hoja().caja(::hoja::Rango::leer("A1").unwrap());
    let y = c[1] - 5.;
    b.arrastrar((c[0] + c[2], y), (c[0] + c[2] + 50., y));
    let d = b.hoja().caja(::hoja::Rango::leer("A1").unwrap());
    assert!((d[2] - c[2] - 50.).abs() < 2., "{c:?} {d:?}");
}
#[test]
fn formato_menus_y_hojas() {
    let mut b = Banco::con_datos();
    b.ir("A1");
    b.accion(Accion::Negrita);
    b.accion(Accion::Formato(3));
    assert_eq!(b.valor("A1"), "10,00 €");
    assert!(b.app.aspecto().unwrap().negrita);
    b.accion(Accion::MenuColor(true));
    b.accion(Accion::Color(true, Some(0xFFFF00)));
    assert!(b.app.menu.is_none());
    assert_eq!(b.app.aspecto().unwrap().relleno, Some(0xFFFF00));
    b.accion(Accion::MenuFormato);
    b.tecla(Tecla::Aba, false);
    b.tecla(Tecla::Intro, false);
    assert_eq!(b.valor("A1"), "10");
    b.accion(Accion::MenuBordes);
    b.accion(Accion::Bordes(0));
    // Right-click menu: insert a row.
    let (x, y) = b.centro("A2");
    b.pintar();
    b.app.pulsar_derecho(x, y);
    b.accion(Accion::Filas(1));
    assert_eq!((b.valor("A2"), b.valor("A3")), ("".into(), "20".into()));
    // AutoSum below the data.
    b.ir("A5");
    b.accion(Accion::Suma);
    b.tecla(Tecla::Intro, false);
    assert_eq!(b.valor("A5"), "50,5");
    // Sheets.
    b.accion(Accion::NuevaHoja);
    assert_eq!(b.hoja().idx, 1);
    b.app.hacer(Accion::RenombrarHoja(1));
    b.intro("Otra hoja");
    assert_eq!(b.hoja().libro.hojas[1].nombre, "Otra hoja");
    b.ir("A1");
    b.escribir("=");
    b.accion(Accion::Hoja(0));
    b.ir("A1");
    assert_eq!(b.app.pestanas[0].celda.as_ref().unwrap().campo.texto, "=Hoja1!A1");
    b.tecla(Tecla::Intro, false);
    assert_eq!((b.hoja().idx, b.valor("A1")), (1, "10".into()));
    b.app.hacer(Accion::QuitarHoja(0));
    assert_eq!((b.hoja().idx, b.hoja().libro.hojas.len()), (0, 1));
    b.tecla(Tecla::Letra('z'), true);
    assert_eq!(b.hoja().libro.hojas.len(), 2);
}
#[test]
fn busca_y_reemplaza() {
    let mut b = Banco::nuevo();
    b.accion(Accion::Nuevo);
    for s in ["Gato negro", "perro", "el gato", "=\"gato\"&1"] {
        b.intro(s);
    }
    b.tecla(Tecla::Letra('h'), true);
    b.escribir("gato");
    assert_eq!(b.hoja().hallazgos.len(), 3);
    b.tecla(Tecla::Tab, false);
    b.escribir("pez");
    b.accion(Accion::Reemplazar(false));
    b.accion(Accion::Reemplazar(true));
    assert_eq!((b.valor("A1"), b.valor("A3"), b.valor("A4")), ("pez negro".into(), "el pez".into(), "pez1".into()));
    b.tecla(Tecla::Esc, false);
    assert!(b.app.busca.is_none());
    b.tecla(Tecla::Letra('z'), true);
    assert_eq!(b.valor("A3"), "el gato");
}
#[test]
fn guarda_pregunta_y_no_pierde_nada() {
    let dir = std::env::temp_dir().join(format!("oficina-guardar-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ruta = dir.join("libro.xlsx");
    let mut b = Banco::con_datos();
    let id = b.app.pestanas[0].id;
    assert!(matches!(b.tecla(Tecla::Letra('s'), true), Some(Orden2::GuardarComo { .. })));
    // A name without an extension gets it added.
    b.app.evento(Evento::Guardar(id, Some(dir.join("libro"))));
    assert!(ruta.exists() && !b.app.pestanas[0].cambiado(), "{}", b.nota());
    assert_eq!(b.app.titulo(), "libro.xlsx — RustyOffice");
    b.app.comprobar();
    assert!(!b.app.leyendo(), "lo guardado por la propia aplicación no se relee");
    // Closing with changes asks first.
    b.ir("A1");
    b.escribir("99");
    assert_eq!(b.tecla(Tecla::Letra('w'), true), None);
    assert!(b.app.pregunta.is_some());
    b.tecla(Tecla::Esc, false);
    assert_eq!((b.app.pestanas.len(), b.valor("A1")), (1, "99".into()));
    // If it changes outside, there is a warning before overwriting it.
    std::thread::sleep(std::time::Duration::from_millis(20));
    let otro = std::fs::read(&ruta).unwrap();
    std::fs::write(&ruta, [&otro[..], b" "].concat()).unwrap();
    b.app.comprobar();
    assert!(!b.app.leyendo() && b.nota().contains("cambiado"));
    b.tecla(Tecla::F5, false);
    assert!(!b.app.leyendo() && b.nota().contains("sin guardar"));
    b.tecla(Tecla::Letra('s'), true);
    assert!(b.app.pregunta.as_ref().unwrap().texto.contains("Otro programa"));
    b.pintar();
    b.accion(Accion::Sobrescribir);
    assert!(!b.app.pestanas[0].cambiado());
    let l = Libro::abrir(&ruta, &mut |_| {}).unwrap();
    assert_eq!(l.visible(&l.hojas[0], 0, 0), "99");
    // Quit saving.
    b.ir("B1");
    b.intro("fin");
    assert_eq!(b.app.salir(), None);
    b.pintar();
    assert_eq!(b.accion(Accion::GuardarY(Tras::Salir)), Some(Orden2::Salir));
    let l = Libro::abrir(&ruta, &mut |_| {}).unwrap();
    assert_eq!(l.visible(&l.hojas[0], 0, 1), "fin");
    // Quit without saving.
    b.app.nuevo_libro();
    b.intro("x");
    assert_eq!(b.app.salir(), None);
    b.pintar();
    assert_eq!(b.accion(Accion::NoGuardar(Tras::Salir)), Some(Orden2::Salir));
    std::fs::remove_dir_all(&dir).unwrap();
}
#[test]
fn csv_se_guarda_y_se_convierte() {
    let dir = std::env::temp_dir().join(format!("oficina-csv-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ruta = dir.join("a.csv");
    std::fs::write(&ruta, "nombre;n\nana;0012\n").unwrap();
    let mut b = Banco::nuevo();
    b.app.abrir(ruta.clone());
    b.esperar();
    b.ir("A2");
    b.intro("eva");
    b.tecla(Tecla::Letra('s'), true);
    assert_eq!(std::fs::read_to_string(&ruta).unwrap(), "nombre;n\neva;0012\n");
    let id = b.app.pestanas[0].id;
    b.app.evento(Evento::Guardar(id, Some(dir.join("a.xlsx"))));
    assert_eq!(b.app.pestanas[0].titulo, "a.xlsx");
    assert_eq!(b.valor("B2"), "0012");
    b.app.evento(Evento::Guardar(id, Some(dir.join("b.csv"))));
    assert_eq!(std::fs::read_to_string(dir.join("b.csv")).unwrap(), "\u{feff}nombre;n\r\neva;0012\r\n");
    std::fs::remove_dir_all(&dir).unwrap();
}
#[test]
fn filtro_de_una_columna() {
    let mut b = Banco::nuevo();
    b.accion(Accion::Nuevo);
    for s in ["tipo", "rojo", "azul", "rojo", "verde"] {
        b.intro(s);
    }
    b.ir("A3");
    let vis = |b: &Banco| { let v = b.hoja(); (0..5).filter(|f| v.libro.hojas[0].alto.tam(*f) > 0.).collect::<Vec<u32>>() };
    b.app.tecla(Tecla::Letra('l'), Mods { ctrl: true, mayus: true, ..Default::default() }, None);
    b.accion(Accion::MenuFiltro(0));
    b.accion(Accion::FiltroMarca(Some(1)));
    b.accion(Accion::FiltroAceptar);
    assert_eq!(vis(&b), [0, 2, 4]);
    // Typing in the search box and accepting keeps only what was found.
    b.accion(Accion::MenuFiltro(0));
    b.accion(Accion::FiltroMarca(None));
    for c in "ver".chars() {
        b.tecla(Tecla::Letra(c), false);
    }
    b.tecla(Tecla::Intro, false);
    assert_eq!(vis(&b), [0, 4]);
    b.app.tecla(Tecla::Letra('l'), Mods { ctrl: true, mayus: true, ..Default::default() }, None);
    assert_eq!(vis(&b).len(), 5);
}
#[test]
fn ordenar_una_columna_pregunta() {
    let mut b = Banco::nuevo();
    b.accion(Accion::Nuevo);
    for (c, v) in [("A1", ["nombre", "b", "a"]), ("B1", ["nota", "1", "2"])] {
        b.ir(c);
        v.iter().for_each(|s| b.intro(s));
    }
    let ab = |b: &Banco| ["A1", "B1", "A2", "B2", "A3", "B3"].map(|c| b.valor(c)).join(" ");
    let antes = ab(&b);
    let elegir = |b: &mut Banco| {
        b.ir("A1");
        if let Some(v) = b.app.vista_hoja() {
            v.elegir(::hoja::Rango { f0: 0, c0: 0, f1: 2, c1: 0 });
        }
    };
    elegir(&mut b);
    b.app.hacer(Accion::Ordenar(false));
    assert!(b.app.pregunta.is_some());
    b.tecla(Tecla::Esc, false);
    assert_eq!(ab(&b), antes);
    b.app.hacer(Accion::Ordenar(false));
    b.tecla(Tecla::Intro, false);
    assert_eq!(ab(&b), "nombre nota a 2 b 1");
}
#[test]
fn grafico_se_crea_se_mueve_y_se_quita() {
    let mut b = Banco::nuevo();
    b.accion(Accion::Nuevo);
    for (c, v) in [("A1", ["mes", "ene", "feb"]), ("B1", ["luz", "3", "5"])] {
        b.ir(c);
        v.iter().for_each(|s| b.intro(s));
    }
    b.ir("B2");
    b.app.hacer(Accion::MenuGrafico);
    b.pintar();
    b.accion(Accion::Grafico(0));
    let caja = |b: &mut Banco| {
        let h = b.app.vista_hoja().unwrap().hoja().unwrap();
        h.objetos.first().map(|o| ::hoja::objetos::caja(&h, &o.ancla).map(|x| x.round()))
    };
    let a = caja(&mut b).unwrap();
    let v = b.app.vista_hoja().unwrap();
    assert_eq!(v.elegido, Some(0));
    let (c, _) = v.arrastrar_objeto(0, false, (0., 0.)).unwrap();
    let (x, y) = (c[0] + 60., c[1] + 60.);
    b.app.pulsar(x, y, Mods::default(), 1);
    b.app.mover(x + 40., y + 30.);
    b.app.soltar(x + 40., y + 30.);
    assert_eq!(caja(&mut b).unwrap(), [a[0] + 40., a[1] + 30., a[2], a[3]]);
    b.pintar();
    // Dragging the corner resizes it.
    let (x, y) = (c[0] + c[2] + 40., c[1] + c[3] + 30.);
    b.app.pulsar(x, y, Mods::default(), 1);
    b.app.soltar(x - 100., y - 50.);
    assert_eq!(caja(&mut b).unwrap(), [a[0] + 40., a[1] + 30., a[2] - 100., a[3] - 50.]);
    b.tecla(Tecla::Der, false);
    assert_eq!(caja(&mut b).unwrap()[0], a[0] + 48.);
    b.tecla(Tecla::Supr, false);
    assert!(caja(&mut b).is_none());
    assert_eq!(b.valor("B2"), "3");
    b.app.hacer(Accion::Deshacer);
    assert!(caja(&mut b).is_some());
}
#[test]
fn ayuda_al_escribir_formulas() {
    let mut b = Banco::con_datos();
    b.ir("C1");
    let texto = |b: &Banco| b.app.pestanas[0].celda.as_ref().map(|c| c.campo.texto.clone()).unwrap_or_default();
    // The arrows choose in the list and Enter completes.
    b.escribir("=bus");
    assert_eq!(b.app.sugeridas()[..2], ["BUSCARV", "BUSCARX"]);
    b.tecla(Tecla::Aba, false);
    b.tecla(Tecla::Intro, false);
    assert_eq!(texto(&b), "=BUSCARX(");
    assert!(b.app.sugeridas().is_empty());
    // Esc closes the list without leaving the cell, and it comes back when typing continues.
    b.escribir("10;a1:a3;a1:a3;0)+su");
    b.tecla(Tecla::Esc, false);
    assert!(b.app.editando() && b.app.sugeridas().is_empty());
    b.escribir("m");
    assert_eq!(b.app.sugeridas()[0], "SUMA");
    b.tecla(Tecla::Tab, false);
    b.escribir("a1;");
    assert_eq!(texto(&b), "=BUSCARX(10;a1:a3;a1:a3;0)+SUMA(a1;");
    b.pintar();
    b.escribir("a2)");
    b.tecla(Tecla::Intro, false);
    assert_eq!(b.valor("C1"), "40");
}
