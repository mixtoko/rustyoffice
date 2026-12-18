//! Developer tool: `crypt decrypt|encrypt|encrypt-whole IN PASSWORD OUT`. OpenDocument or OOXML
//! by content (to decrypt) or by the `.od?` extension (to encrypt).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 5 {
        eprintln!("usage: crypt decrypt|encrypt|encrypt-whole IN PASSWORD OUT");
        std::process::exit(2);
    }
    let b = std::fs::read(&a[2]).expect("read");
    let odf = if a[1] == "decrypt" { b.starts_with(b"PK") } else { a[2].rsplit('.').next().is_some_and(|e| e.starts_with("od")) };
    let r = match (a[1].as_str(), odf) {
        ("decrypt", true) => encryption::odf::decrypt(&b, &a[3]).map(|d| d.bytes),
        ("decrypt", false) => encryption::office::decrypt(&b, &a[3]),
        ("encrypt", true) => encryption::odf::encrypt(&b, &a[3], encryption::odf::Scheme::default()),
        ("encrypt", false) => encryption::office::encrypt(&b, &a[3]),
        ("encrypt-whole", true) => encryption::odf::encrypt(&b, &a[3], encryption::odf::Scheme::WholePackage),
        _ => panic!("decrypt, encrypt or encrypt-whole (ODF only)"),
    };
    match r {
        Ok(o) => std::fs::write(&a[4], o).expect("write"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
