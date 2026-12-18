//! Mide combinar correspondencia: `cargo run --release --example combinar -p pdf -- N CARPETA [plantilla.docx]`.
//! Sin plantilla hace una carta propia. Deja `cartas.docx` y `cartas.pdf` en la carpeta.
use documento::combinar::{Datos, Plantilla};
use documento::edicion::Editor;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn carta() -> Plantilla {
    let mut e = Editor::en_blanco();
    let mut s = (e.inicio(), e.inicio());
    for (t, c) in [("", Some("Nombre")), (" ", Some("Apellidos")), ("\n", Some("Dirección")), ("\n", Some("Ciudad")), ("\nEstimado/a ", Some("Nombre")), (":", None)] {
        s = e.escribir(s, t, &[]).unwrap();
        if let Some(c) = c {
            s = e.insertar_campo(s, c).unwrap();
        }
    }
    for _ in 0..4 {
        s = e.partir(s).unwrap();
        s = e.escribir(s, "Le escribimos para informarle de las novedades de este mes, que esperamos sean de su interés. Gracias por confiar en nosotros durante todo este tiempo.", &[]).unwrap();
    }
    s = e.partir(s).unwrap();
    e.escribir(s, "Un saludo.", &[]).unwrap();
    e.plantilla_combinar().unwrap()
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n: usize = a.first().and_then(|n| n.parse().ok()).unwrap_or(500);
    let dir = std::path::PathBuf::from(a.get(1).map_or(".", |s| s.as_str()));
    let p = match a.get(2) {
        Some(f) => Plantilla::de_docx(std::fs::read(f).unwrap()).unwrap(),
        None => carta(),
    };
    let mut filas = vec![vec!["Nombre".to_string(), "Apellidos".into(), "Dirección".into(), "Ciudad".into()]];
    filas.extend((0..n).map(|i| vec![format!("Persona {i}"), "García López".into(), format!("Calle Mayor, {i}"), "Madrid".into()]));
    let d = Datos::nuevos(filas);
    let todas: Vec<usize> = (0..n).collect();
    let t = Instant::now();
    let b = p.generar(&d, &todas, &mut |_| true).unwrap();
    let docx = t.elapsed();
    std::fs::write(dir.join("cartas.docx"), &b).unwrap();
    let t = Instant::now();
    let mut q = ooxml::Paquete::de_bytes(b).unwrap();
    let parte = q.principal().unwrap();
    let x = q.xml(&parte).unwrap();
    let doc = documento::Documento::leer(&mut q, &parte, &x, &mut Default::default()).unwrap();
    let leer = t.elapsed();
    let t = Instant::now();
    let mut f = dibujo::Fuentes::default();
    let pags = maquetacion::maquetar(&doc, &mut f);
    let maquetar = t.elapsed();
    let t = Instant::now();
    let pdf = pdf::crear(&pags, "cartas", &AtomicBool::new(false)).unwrap();
    let crear = t.elapsed();
    std::fs::write(dir.join("cartas.pdf"), pdf).unwrap();
    println!("{n} cartas, {} páginas: docx {docx:.1?}, leer {leer:.1?}, maquetar {maquetar:.1?}, pdf {crear:.1?}", pags.len());
}
