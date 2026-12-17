//! Vuelca el texto visible de cada hoja como CSV, para compararlo con LibreOffice.
use std::{io::Write, path::Path, time::Instant};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = Instant::now();
    let l = match hoja::Libro::abrir(Path::new(&a[1]), &mut |_| {}) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("ERROR {e}");
            std::process::exit(1)
        }
    };
    let n: usize = l.hojas.iter().map(|h| h.num_celdas()).sum();
    let pss = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap_or_default();
    let pss = pss.lines().find(|l| l.starts_with("Pss:")).unwrap_or("").to_string();
    eprintln!("{} hojas, {n} celdas, {:?}, {pss}", l.hojas.len(), t.elapsed());
    for a in l.avisos.iter().chain(l.hojas.iter().flat_map(|h| &h.avisos)) {
        eprintln!("  aviso: {a}");
    }
    let Some(d) = a.get(2) else { return };
    for (i, h) in l.hojas.iter().enumerate() {
        let mut o = std::io::BufWriter::new(std::fs::File::create(format!("{d}/{i}.csv")).unwrap());
        for f in 0..h.usadas.0 {
            let v: Vec<String> = (0..h.usadas.1)
                .map(|c| format!("\"{}\"", l.visible(h, f, c).replace('"', "\"\"")))
                .collect();
            writeln!(o, "{}", v.join(",")).unwrap();
        }
    }
}
