//! Dumps the visible text of each sheet as CSV, to compare it with LibreOffice.
use std::{io::Write, path::Path, time::Instant};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = Instant::now();
    let l = match spreadsheet::Workbook::open(Path::new(&a[1]), &mut |_| {}) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("ERROR {e}");
            std::process::exit(1)
        }
    };
    let n: usize = l.sheets.iter().map(|h| h.num_cells()).sum();
    let pss = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap_or_default();
    let pss = pss.lines().find(|l| l.starts_with("Pss:")).unwrap_or("").to_string();
    eprintln!("{} hojas, {n} celdas, {:?}, {pss}", l.sheets.len(), t.elapsed());
    for a in l.warnings.iter().chain(l.sheets.iter().flat_map(|h| &h.warnings)) {
        eprintln!("  aviso: {a}");
    }
    let Some(d) = a.get(2) else { return };
    for (i, h) in l.sheets.iter().enumerate() {
        let mut o = std::io::BufWriter::new(std::fs::File::create(format!("{d}/{i}.csv")).unwrap());
        for f in 0..h.used.0 {
            let v: Vec<String> = (0..h.used.1)
                .map(|c| format!("\"{}\"", l.visible(h, f, c).replace('"', "\"\"")))
                .collect();
            writeln!(o, "{}", v.join(",")).unwrap();
        }
    }
}
