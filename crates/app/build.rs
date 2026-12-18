//! Packs the interface translations (`i18n/<lang>.tsv` besides `en.tsv`) for the binary:
//! one line per entry of `en.tsv`, in its order, with only the translation (empty where
//! there is none), deflated. The Spanish keys live once, in `en.tsv`, which is kept as text.
//! Writes `$OUT_DIR/i18n_tables.rs`: `const PACKED: &[(&str, &[u8])]`, code and data.
//!
//! Also lays out the startup code first in release builds for ELF targets (see `startup.ld`
//! and `tools/startup_order.py`): fewer pages of the binary in memory, a faster cold start.
use std::io::Write;
use std::path::Path;

fn entries(s: &str) -> impl Iterator<Item = (&str, &str)> {
    s.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| l.split_once('\t').unwrap_or((l, "")))
}

/// The INSERT script that packs the startup functions before `.text` (GNU ld and lld keep their
/// default layout and add that section). Functions it names that no longer exist are not there.
fn startup_order() {
    println!("cargo:rerun-if-changed=startup.ld");
    println!("cargo:rerun-if-env-changed=RUSTYOFFICE_NO_STARTUP_ORDER");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let elf = matches!(os.as_str(), "linux" | "freebsd" | "netbsd" | "openbsd" | "dragonfly");
    // Only the optimised builds that get measured and shipped: tests and dev builds link as usual.
    let release = std::env::var("PROFILE").is_ok_and(|p| p == "release");
    if !elf || !release || std::env::var_os("RUSTYOFFICE_NO_STARTUP_ORDER").is_some() {
        return;
    }
    let script = Path::new(&std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR")).join("startup.ld");
    if script.exists() {
        println!("cargo:rustc-link-arg-bin=rustyoffice=-Wl,-T,{}", script.display());
    }
}

fn main() {
    startup_order();
    let dir = Path::new("i18n");
    println!("cargo:rerun-if-changed=i18n");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let en = std::fs::read_to_string(dir.join("en.tsv")).expect("i18n/en.tsv");
    let keys: Vec<&str> = entries(&en).map(|e| e.0).collect();
    let mut files: Vec<_> = std::fs::read_dir(dir).expect("i18n").filter_map(|e| e.ok()).map(|e| e.path()).collect();
    files.sort();
    let mut index = String::from("const PACKED: &[(&str, &[u8])] = &[\n");
    for f in files {
        let code = match (f.file_stem().and_then(|s| s.to_str()), f.extension().and_then(|s| s.to_str())) {
            (Some(c), Some("tsv")) if c != "en" => c.to_string(),
            _ => continue,
        };
        println!("cargo:rerun-if-changed={}", f.display());
        let text = std::fs::read_to_string(&f).expect("table");
        let map: std::collections::HashMap<&str, &str> = entries(&text).collect();
        let lines: Vec<&str> = keys.iter().map(|k| map.get(k).copied().unwrap_or("")).collect();
        let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        z.write_all(lines.join("\n").as_bytes()).expect("deflate");
        let name = format!("i18n-{code}.z");
        std::fs::write(out.join(&name), z.finish().expect("deflate")).expect("write");
        index.push_str(&format!("    ({code:?}, include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{name}\"))),\n"));
    }
    index.push_str("];\n");
    std::fs::write(out.join("i18n_tables.rs"), index).expect("write");
}
