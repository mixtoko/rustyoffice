//! Adds the pivot table to the sample workbook written by `herramientas/muestras.py`,
//! with RustyCalc's own engine: revenue by product (rows) and region (columns), from the
//! "Orders" sheet into the "Pivot" sheet.
//! Usage: `cargo run --example muestra_dinamica -p hoja -- budget.xlsx`
use hoja::dinamica::{Definicion, Funcion};
use hoja::edicion::Editor;
use hoja::{Destino, Libro, Rango};

fn main() {
    let ruta = std::env::args().nth(1).expect("usage: muestra_dinamica FILE.xlsx");
    let bytes = std::fs::read(&ruta).expect("read the workbook");
    let mut l = Libro::abrir(ruta.as_ref(), &mut |_| {}).expect("open the workbook");
    let mut e = Editor::nuevo(bytes, false).expect("editor");
    let pedidos = l.indice_hoja("Orders").expect("an Orders sheet");
    let destino = l.indice_hoja("Pivot").expect("a Pivot sheet");
    // `usadas` counts rows and columns: the last ones are one less.
    let (f1, c1) = l.hojas[pedidos].usadas;
    let mut d = Definicion::nueva(pedidos, Rango { f0: 0, c0: 0, f1: f1.saturating_sub(1), c1: c1.saturating_sub(1) });
    // Columns of Orders: Date, Region, Product, Channel, Units, Revenue.
    d.filas = vec![2];
    d.columnas = vec![1];
    d.valores = vec![(5, Funcion::Suma)];
    e.crear_dinamica(&mut l, &d, Destino::Celda(destino, 2, 0)).expect("create the pivot table");
    let b = e.bytes(&l).expect("save");
    std::fs::write(&ruta, en_ingles(&b)).expect("write the workbook");
}

/// The engine writes the pivot table's labels in Spanish for now. This is an English sample, so
/// they are renamed in the saved parts, as anyone can rename a pivot table's labels in Excel.
fn en_ingles(b: &[u8]) -> Vec<u8> {
    use std::io::{Read, Write};
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).expect("zip");
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let op = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for i in 0..z.len() {
        let mut f = z.by_index(i).expect("part");
        let nombre = f.name().expect("part name").to_string();
        let mut d = Vec::new();
        f.read_to_end(&mut d).expect("read part");
        if nombre.ends_with(".xml") {
            let t = String::from_utf8(d).expect("utf-8");
            d = t.replace(">Suma de ", ">Sum of ").replace("\"Suma de ", "\"Sum of ").replace("Total general", "Grand Total").into_bytes();
        }
        out.start_file(nombre, op).expect("part");
        out.write_all(&d).expect("write part");
    }
    out.finish().expect("zip").into_inner()
}
