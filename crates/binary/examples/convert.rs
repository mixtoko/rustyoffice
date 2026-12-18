//! Translates a .xls, .doc or .ppt into OOXML and reports how long it takes.
//! Usage: cargo run --release -p binario --example convertir -- INPUT [OUTPUT]
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let Some(e) = a.get(1) else {
        eprintln!("uso: convertir ENTRADA [SALIDA]");
        std::process::exit(2);
    };
    let b = std::fs::read(e).expect("no se pudo leer");
    let t = std::time::Instant::now();
    let r = match binary::kind(&b) {
        Some(binary::Kind::Sheet) => binary::xls::to_xlsx(&b),
        Some(binary::Kind::Text) => binary::doc::to_docx(&b),
        Some(binary::Kind::Presentation) => binary::ppt::to_pptx(&b),
        Some(binary::Kind::Encrypted) => Err("cifrado".into()),
        None => Err("no es un binario de Office".into()),
    };
    let ms = t.elapsed().as_secs_f64() * 1000.;
    match r {
        Ok(c) => {
            println!("{ms:.1} ms, {} bytes", c.bytes.len());
            for v in &c.warnings {
                println!("aviso: {v}");
            }
            if let Some(s) = a.get(2) {
                std::fs::write(s, &c.bytes).expect("no se pudo escribir");
            }
        }
        Err(x) => {
            println!("{ms:.1} ms, error: {x}");
            std::process::exit(1);
        }
    }
}
