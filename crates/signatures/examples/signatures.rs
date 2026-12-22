//! Checks or signs a document from the command line, to compare with other programs.
//!
//! `cargo run -p signatures --example signatures -- verify FILE`
//! `cargo run -p signatures --example signatures -- sign IN OUT FILE.p12` (password on stdin)
use std::io::BufRead;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let now = signatures::date::now();
    match a.first().map(String::as_str) {
        Some("verify") if a.len() == 2 => {
            let b = std::fs::read(&a[1]).expect("read");
            let r = signatures::verify(&b, signatures::trust::system(), now);
            println!("{r:#?}");
        }
        Some("sign") if a.len() == 4 => {
            let b = std::fs::read(&a[1]).expect("read");
            let mut pw = String::new();
            std::io::stdin().lock().read_line(&mut pw).expect("password");
            let pw = zeroize::Zeroizing::new(pw.trim_end_matches(['\r', '\n']).to_string());
            let id = signatures::pkcs12::open(&std::fs::read(&a[3]).expect("p12"), &pw).expect("open .p12");
            let o = signatures::odf::Options { now, ..Default::default() };
            let out = signatures::sign(&b, &id, &o).expect("sign");
            std::fs::write(&a[2], out).expect("write");
        }
        _ => eprintln!("verify FILE | sign IN OUT FILE.p12"),
    }
}
