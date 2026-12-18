//! Measures mail merge: `cargo run --release --example merge -p pdf -- N CARPETA [plantilla.docx]`.
//! Without a template it makes its own letter. It leaves `cartas.docx` and `cartas.pdf` in the folder.
//! Without a template it also leaves `carta.docx` linked to `datos.csv`, for UI screenshots.
use document::merge::{Data, Template};
use document::edit::Editor;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn letter_doc(dir: &std::path::Path) -> Template {
    let mut e = Editor::blank();
    let mut s = (e.start(), e.start());
    for (t, c) in [("", Some("Nombre")), (" ", Some("Apellidos")), ("\n", Some("Dirección")), ("\n", Some("Ciudad")), ("\nEstimado/a ", Some("Nombre")), (":", None)] {
        s = e.write(s, t, &[]).unwrap();
        if let Some(c) = c {
            s = e.insert_merge_field(s, c).unwrap();
        }
    }
    for _ in 0..4 {
        s = e.split(s).unwrap();
        s = e.write(s, "Le escribimos para informarle de las novedades de este mes, que esperamos sean de su interés. Gracias por confiar en nosotros durante todo este tiempo.", &[]).unwrap();
    }
    s = e.split(s).unwrap();
    e.write(s, "Un saludo.", &[]).unwrap();
    let csv = std::path::absolute(dir.join("datos.csv")).unwrap();
    let rows: String = (0..40).map(|i| format!("Persona {i};García López;Calle Mayor, {i};{}\n", ["Madrid", "Vigo", "Soria"][i % 3])).collect();
    std::fs::write(&csv, format!("Nombre;Apellidos;Dirección;Ciudad\n{rows}")).unwrap();
    e.set_merge_source(Some(&document::merge::Origin { path: csv, sheet: None })).unwrap();
    std::fs::write(dir.join("carta.docx"), e.bytes().unwrap()).unwrap();
    e.merge_template().unwrap()
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n: usize = a.first().and_then(|n| n.parse().ok()).unwrap_or(500);
    let dir = std::path::PathBuf::from(a.get(1).map_or(".", |s| s.as_str()));
    let p = match a.get(2) {
        Some(f) => Template::from_docx(std::fs::read(f).unwrap()).unwrap(),
        None => letter_doc(&dir),
    };
    let mut rows = vec![vec!["Nombre".to_string(), "Apellidos".into(), "Dirección".into(), "Ciudad".into()]];
    rows.extend((0..n).map(|i| vec![format!("Persona {i}"), "García López".into(), format!("Calle Mayor, {i}"), "Madrid".into()]));
    let d = Data::new_ones(rows);
    let every: Vec<usize> = (0..n).collect();
    let t = Instant::now();
    let b = p.generate(&d, &every, &mut |_| true).unwrap();
    let docx = t.elapsed();
    std::fs::write(dir.join("cartas.docx"), &b).unwrap();
    let t = Instant::now();
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    let part = q.primary().unwrap();
    let x = q.xml(&part).unwrap();
    let doc = document::Document::read(&mut q, &part, &x, &mut Default::default()).unwrap();
    let read = t.elapsed();
    let t = Instant::now();
    let mut f = render::Fonts::default();
    let page_list = layout::layout(&doc, &mut f);
    let layout = t.elapsed();
    let t = Instant::now();
    let pdf = pdf::create(&page_list, "cartas", &AtomicBool::new(false)).unwrap();
    let create = t.elapsed();
    std::fs::write(dir.join("cartas.pdf"), pdf).unwrap();
    println!("{n} cartas, {} páginas: docx {docx:.1?}, leer {read:.1?}, maquetar {layout:.1?}, pdf {create:.1?}", page_list.len());
}
