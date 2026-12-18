//! Like `dump` in `spreadsheet`, but translating the .xls first. For
//! `tools/compare_sheets.py`, which requires the program to be called `dump`, link it under
//! that name in another folder: `ln -s $PWD/target/release/examples/volcar_binario DIR/volcar`.
use std::io::Write;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let b = std::fs::read(&a[1]).expect("no se pudo leer");
    let t = std::time::Instant::now();
    let c = match binary::xls::to_xlsx(&b) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("ERROR {e}");
            std::process::exit(1)
        }
    };
    let tt = t.elapsed();
    let mut q = ooxml::Package::from_bytes(c.bytes).unwrap();
    let l = match spreadsheet::Workbook::from_package(&mut q, &mut |_| {}) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("ERROR {e}");
            std::process::exit(1)
        }
    };
    let n: usize = l.sheets.iter().map(|h| h.num_cells()).sum();
    eprintln!("{} hojas, {n} celdas, traducir {tt:?}, total {:?}", l.sheets.len(), t.elapsed());
    for a in c.warnings.iter().chain(l.warnings.iter()).chain(l.sheets.iter().flat_map(|h| &h.warnings)) {
        eprintln!("  aviso: {a}");
    }
    let Some(d) = a.get(2) else { return };
    for (i, h) in l.sheets.iter().enumerate() {
        let mut o = std::io::BufWriter::new(std::fs::File::create(format!("{d}/{i}.csv")).unwrap());
        for f in 0..h.used.0 {
            let v: Vec<String> = (0..h.used.1).map(|c| format!("\"{}\"", l.visible(h, f, c).replace('"', "\"\""))).collect();
            writeln!(o, "{}", v.join(",")).unwrap();
        }
    }
}
