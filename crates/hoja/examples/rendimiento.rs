//! Mide el recálculo de 100.000 fórmulas mezcladas sobre 10.000 filas de datos.
//! `cargo run --release -p hoja --example rendimiento`
use hoja::edicion::Editor;
use hoja::Libro;
use std::time::Instant;

const FILAS: u32 = 10_000;
/// Diez columnas de fórmulas, de la F a la O.
const FORMULAS: [&str; 10] = [
    "A{i}*2+D{i}",
    "IF(A{i}&gt;50,\"alto\",\"bajo\")",
    "ROUND(A{i}/3,2)+SUM(A{i}:D{i})",
    "VLOOKUP(B{i},$B$1:$D$10000,3,FALSE)",
    "MATCH(A{i},$A$1:$A$10000,0)",
    "COUNTIF($B$1:$B$10000,B{i})",
    "LEFT(B{i},3)&amp;\"-\"&amp;LEN(B{i})",
    "YEAR(C{i})+MONTH(C{i})",
    "IFERROR(INDEX($D$1:$D$10000,MATCH(B{i},$B$1:$B$10000,0)),0)",
    "SUMIF($B$1:$B$10000,B{i},$A$1:$A$10000)",
];

fn libro() -> Vec<u8> {
    let mut q = hoja::nuevo::plantilla("Datos");
    let mut x = String::from("<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>");
    for i in 1..=FILAS {
        x.push_str(&format!("<row r=\"{i}\"><c r=\"A{i}\"><v>{}</v></c><c r=\"B{i}\" t=\"inlineStr\"><is><t>art{}</t></is></c><c r=\"C{i}\"><v>{}</v></c><c r=\"D{i}\"><v>{}</v></c>", (i * 37) % 101, i % 997, 45000 + i % 700, i as f64 / 7.));
        for (k, f) in FORMULAS.iter().enumerate() {
            let col = (b'F' + k as u8) as char;
            x.push_str(&format!("<c r=\"{col}{i}\"><f>{}</f><v>0</v></c>", f.replace("{i}", &i.to_string())));
        }
        x.push_str("</row>");
    }
    x.push_str("</sheetData></worksheet>");
    q.poner("xl/worksheets/sheet1.xml", x.into_bytes());
    q.escribir().unwrap()
}

fn main() {
    let b = libro();
    // `rendimiento ARCHIVO.xlsx` guarda además el libro, para medir la aplicación con él.
    if let Some(r) = std::env::args().nth(1) {
        std::fs::write(&r, &b).unwrap();
    }
    let mut l = Libro::de_paquete(&mut ooxml::Paquete::de_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let todas: Vec<_> = (0..FILAS).flat_map(|f| (5..15).map(move |c| (0, f, c))).collect();
    // Una vez para calentar; luego la buena.
    hoja::recalculo::completar(&mut l, &todas);
    let t = Instant::now();
    hoja::recalculo::completar(&mut l, &todas);
    let total = t.elapsed();
    let sin = todas.iter().filter(|p| l.visible(&l.hojas[0], p.1, p.2).starts_with('=')).count();
    println!("recalcular {} fórmulas: {:?} ({sin} sin resultado)", todas.len(), total);
    for k in 0..FORMULAS.len() {
        let una: Vec<_> = (0..FILAS).map(|f| (0, f, 5 + k as u32)).collect();
        let t = Instant::now();
        hoja::recalculo::completar(&mut l, &una);
        println!("  {:<60} {:?}", FORMULAS[k].replace("&gt;", ">").replace("&amp;", "&"), t.elapsed());
    }
    // Lo que nota quien escribe: cambiar un dato del que dependen muchas fórmulas.
    let mut e = Editor::nuevo(b, false).unwrap();
    e.escribir(&mut l, 0, vec![(0, 0, "1".into())]).unwrap();
    let t = Instant::now();
    e.escribir(&mut l, 0, vec![(1, 1, "art5".into())]).unwrap();
    println!("escribir un dato con dependientes: {:?}", t.elapsed());
}
