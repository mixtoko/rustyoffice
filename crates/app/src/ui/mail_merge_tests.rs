use super::super::pruebas::Banco;
use super::*;

fn vw(b: &Banco) -> &VistaWord {
    let Some(Vista::Word(v)) = b.app.vista() else { panic!("not a document") };
    v
}
/// Everything the pages show, joined.
fn visto(b: &Banco) -> String {
    vw(b).paginas.iter().flat_map(|p| &p.textos).map(|t| &*t.forma.texto).collect::<Vec<_>>().join("")
}
fn c(o: Oc) -> Accion {
    Accion::Correspondencia(o)
}
fn temporal(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("oficina-comb-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn panel_previa_y_generar() {
    let dir = temporal("a");
    let datos = dir.join("gente.csv");
    std::fs::write(&datos, "Nombre;Ciudad\nAna;Vigo\nLuis/Pi;Soria\nEva;Jaca\n").unwrap();
    let mut b = Banco::nuevo();
    b.app.hacer(Accion::NuevoWord);
    for ch in "Hola ".chars() {
        b.app.tecla(Tecla::Letra(ch), Mods::default(), Some(&ch.to_string()));
    }
    b.pintar();
    // Menu, then the panel without data.
    b.accion(Accion::Orto(ortografia::Oo::Herramientas));
    assert_eq!(b.accion(c(Oc::Abrir)), None);
    let id = b.app.pestanas[0].id;
    assert_eq!(b.accion(c(Oc::Elegir)), Some(Orden2::Combinar(Pide { id, que: Que::Datos, nombre: String::new(), carpeta: None })));
    b.app.evento(Evento::Combinar(Mensaje::Elegido(id, Que::Datos, datos.clone())));
    b.esperar();
    assert_eq!(b.app.combinar.as_ref().unwrap().elegidos, [0, 1, 2]);
    // The panel takes room from the document.
    assert!(b.app.contenido[2] < 900. - ANCHO);
    b.accion(c(Oc::Insertar(0)));
    assert!(visto(&b).contains("Hola «Nombre»"), "{}", visto(&b));
    // Preview: record 1, then the next one, without touching the document.
    b.accion(c(Oc::Previa));
    assert!(visto(&b).contains("Hola Ana"), "{}", visto(&b));
    b.accion(c(Oc::Registro(1)));
    assert!(visto(&b).contains("Hola Luis/Pi"));
    assert_eq!(vw(&b).fila_previa(), Some(1));
    // Filter by city: only Jaca.
    b.accion(c(Oc::MenuFiltro));
    b.accion(c(Oc::FiltroCampo(1)));
    for ch in "ja".chars() {
        b.app.tecla(Tecla::Letra(ch), Mods::default(), Some(&ch.to_string()));
    }
    assert_eq!(b.app.combinar.as_ref().unwrap().elegidos, [2]);
    assert!(visto(&b).contains("Hola Eva"));
    b.app.tecla(Tecla::Esc, Mods::default(), None);
    // The preview has no cursor; a click goes back to the fields.
    assert!(!vw(&b).con_cursor());
    b.clic(200., 200.);
    assert_eq!(vw(&b).fila_previa(), None);
    b.app.tecla(Tecla::Fin, Mods { ctrl: true, ..Default::default() }, None);
    b.app.tecla(Tecla::Letra('!'), Mods::default(), Some("!"));
    b.pintar();
    assert_eq!(vw(&b).fila_previa(), None);
    assert!(visto(&b).contains("Hola «Nombre»!"));
    // The data source is saved with the document.
    let bytes = b.app.pestanas[0].bytes().unwrap();
    let mut q = ooxml::Paquete::de_bytes(bytes.clone()).unwrap();
    let parte = q.principal().unwrap();
    assert_eq!(documento::combinar::leer_origen(&mut q, &parte).map(|o| o.ruta), Some(datos.clone()));
    // Whole filter off, one record unticked: two copies in a new document.
    b.accion(Accion::Campo(Cual::Combinar));
    b.app.tecla(Tecla::Borrar, Mods::default(), None);
    b.app.tecla(Tecla::Borrar, Mods::default(), None);
    b.app.tecla(Tecla::Esc, Mods::default(), None);
    assert_eq!(b.app.combinar.as_ref().unwrap().elegidos, [0, 1, 2]);
    b.accion(c(Oc::Marcar(1)));
    b.accion(c(Oc::Generar(Que::Documento)));
    b.esperar();
    assert_eq!(b.app.pestanas.len(), 2);
    assert!(b.app.pestanas[1].titulo.starts_with("Combinado"));
    assert_eq!(vw(&b).paginas.len(), 2);
    assert!(visto(&b).contains("Hola Ana!") && visto(&b).contains("Hola Eva!") && !visto(&b).contains("Luis"));
    assert!(b.app.pestanas[1].cambiado());
    // One PDF per record, named by a field.
    b.app.elegir(0);
    b.pintar();
    b.accion(c(Oc::Marcar(1)));
    let Some(Orden2::Combinar(p)) = b.accion(c(Oc::Generar(Que::Carpeta))) else { panic!() };
    let salida = temporal("b");
    b.app.evento(Evento::Combinar(Mensaje::Elegido(p.id, p.que, salida.clone())));
    b.esperar();
    let mut v: Vec<String> = std::fs::read_dir(&salida).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    assert_eq!(v, ["Ana.pdf", "Eva.pdf", "Luis Pi.pdf"]);
    assert!(std::fs::read(salida.join("Ana.pdf")).unwrap().starts_with(b"%PDF"));
    // Reopening keeps the link; without the data file it asks again.
    let doc = dir.join("carta.docx");
    std::fs::write(&doc, &bytes).unwrap();
    let mut b2 = Banco::nuevo();
    b2.app.abrir(doc.clone());
    b2.esperar();
    b2.accion(Accion::Orto(ortografia::Oo::Herramientas));
    assert_eq!(b2.accion(c(Oc::Abrir)), None);
    b2.esperar();
    assert_eq!(b2.app.combinar.as_ref().unwrap().elegidos.len(), 3);
    std::fs::remove_file(&datos).unwrap();
    let mut b3 = Banco::nuevo();
    b3.app.abrir(doc);
    b3.esperar();
    b3.accion(Accion::Orto(ortografia::Oo::Herramientas));
    assert!(matches!(b3.accion(c(Oc::Abrir)), Some(Orden2::Combinar(Pide { que: Que::Datos, carpeta: Some(_), .. }))));
    assert!(b3.app.combinar.as_ref().unwrap().nota.as_ref().unwrap().contains("gente.csv"));
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(salida);
}

#[test]
fn nombres_de_archivo() {
    let d = temporal("c");
    std::fs::write(d.join("Ana.pdf"), b"x").unwrap();
    let mut u = Default::default();
    assert_eq!(hilos::archivo(&d, "Ana", 0, &mut u), d.join("Ana (2).pdf"));
    // Where case does not count (Windows, macOS), Ana.pdf must not be overwritten.
    let distingue = !d.join("ANA.PDF").exists();
    assert_eq!(hilos::archivo(&d, "ana", 0, &mut u), d.join(if distingue { "ana.pdf" } else { "ana (3).pdf" }));
    assert_eq!(hilos::archivo(&d, " ../a:b\n", 0, &mut u), d.join("a b.pdf"));
    assert_eq!(hilos::archivo(&d, "", 4, &mut u), d.join("Registro 5.pdf"));
    let _ = std::fs::remove_dir_all(d);
}
