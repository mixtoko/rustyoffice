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
    let r = match binario::tipo(&b) {
        Some(binario::Tipo::Hoja) => binario::xls::a_xlsx(&b),
        Some(binario::Tipo::Texto) => binario::doc::a_docx(&b),
        Some(binario::Tipo::Presentacion) => binario::ppt::a_pptx(&b),
        Some(binario::Tipo::Cifrado) => Err("cifrado".into()),
        None => Err("no es un binario de Office".into()),
    };
    let ms = t.elapsed().as_secs_f64() * 1000.;
    match r {
        Ok(c) => {
            println!("{ms:.1} ms, {} bytes", c.bytes.len());
            for v in &c.avisos {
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
