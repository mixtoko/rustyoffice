//! Packs the function help (`src/help/<lang>.txt`) for the binary: per language, one line of
//! arguments per function in the order of `en.txt`, then as many lines of help, deflated.
//! A function a table lacks gets empty lines. Writes `$OUT_DIR/help_tables.rs`:
//! `const PACKED: &[(&str, &[u8])]`.
//! The names of the functions and the labels (`src/names/*.txt`) go deflated one by one.
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

/// `ENGLISH|arguments|help` lines, without comments.
fn entries(s: &str) -> impl Iterator<Item = (&str, (&str, &str))> {
    s.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| {
        let mut p = l.splitn(3, '|');
        match (p.next(), p.next(), p.next()) {
            (Some(n), Some(a), Some(h)) => (n, (a, h)),
            _ => panic!("function help without three fields: {l}"),
        }
    })
}

fn deflate(b: &[u8]) -> Vec<u8> {
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    z.write_all(b).expect("deflate");
    z.finish().expect("deflate")
}

fn main() {
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    println!("cargo:rerun-if-changed=src/names");
    for f in std::fs::read_dir("src/names").expect("names").map(|e| e.expect("names").path()) {
        println!("cargo:rerun-if-changed={}", f.display());
        let name = f.file_stem().and_then(|n| n.to_str()).expect("name");
        std::fs::write(out.join(format!("names-{name}.z")), deflate(&std::fs::read(&f).expect("read"))).expect("write");
    }
    let dir = Path::new("src/help");
    println!("cargo:rerun-if-changed=src/help");
    let read = |c: &str| std::fs::read_to_string(dir.join(format!("{c}.txt"))).unwrap_or_else(|e| panic!("help/{c}.txt: {e}"));
    let en = read("en");
    let names: Vec<&str> = entries(&en).map(|e| e.0).collect();
    let mut index = String::from("const PACKED: &[(&str, &[u8])] = &[\n");
    for code in ["en", "fr", "de", "it", "pt", "pt-BR", "ca", "gl", "eu", "nl", "pl"] {
        println!("cargo:rerun-if-changed=src/help/{code}.txt");
        let text = read(code);
        let map: HashMap<&str, (&str, &str)> = entries(&text).collect();
        let column = |f: fn(&(&str, &str)) -> String| names.iter().map(|n| map.get(n).map(f).unwrap_or_default()).collect::<Vec<_>>().join("\n");
        let both = column(|e| e.0.to_string()) + "\n" + &column(|e| e.1.to_string());
        std::fs::write(out.join(format!("help-{code}.z")), deflate(both.as_bytes())).expect("write");
        index.push_str(&format!("    ({code:?}, include_bytes!(concat!(env!(\"OUT_DIR\"), \"/help-{code}.z\"))),\n"));
    }
    std::fs::write(out.join("help_tables.rs"), index + "];\n").expect("write");
}
