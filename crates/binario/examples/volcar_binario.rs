//! Like `volcar` in `hoja`, but translating the .xls first. For
//! `herramientas/comparar_hojas.py`, which requires the program to be called `volcar`, link it under
//! that name in another folder: `ln -s $PWD/target/release/examples/volcar_binario DIR/volcar`.
use std::io::Write;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let b = std::fs::read(&a[1]).expect("no se pudo leer");
    let t = std::time::Instant::now();
    let c = match binario::xls::a_xlsx(&b) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("ERROR {e}");
            std::process::exit(1)
        }
    };
    let tt = t.elapsed();
    let mut q = ooxml::Paquete::de_bytes(c.bytes).unwrap();
    let l = match hoja::Libro::de_paquete(&mut q, &mut |_| {}) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("ERROR {e}");
            std::process::exit(1)
        }
    };
    let n: usize = l.hojas.iter().map(|h| h.num_celdas()).sum();
    eprintln!("{} hojas, {n} celdas, traducir {tt:?}, total {:?}", l.hojas.len(), t.elapsed());
    for a in c.avisos.iter().chain(l.avisos.iter()).chain(l.hojas.iter().flat_map(|h| &h.avisos)) {
        eprintln!("  aviso: {a}");
    }
    let Some(d) = a.get(2) else { return };
    for (i, h) in l.hojas.iter().enumerate() {
        let mut o = std::io::BufWriter::new(std::fs::File::create(format!("{d}/{i}.csv")).unwrap());
        for f in 0..h.usadas.0 {
            let v: Vec<String> = (0..h.usadas.1).map(|c| format!("\"{}\"", l.visible(h, f, c).replace('"', "\"\""))).collect();
            writeln!(o, "{}", v.join(",")).unwrap();
        }
    }
}
