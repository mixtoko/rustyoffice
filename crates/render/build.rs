//! Deflates the bundled faces that few documents use (see `rare!` in `src/fonts.rs`): the ones
//! that most text needs stay as they are, read straight from the program's file. And the
//! shapes of artistic text, a tenth of what they take; those of the other shapes are in too many files.
use std::io::Write;

const RARE: [&str; 3] = ["Carlito-BoldItalic", "Caladea-Italic", "Caladea-BoldItalic"];

const TABLES: [&str; 1] = ["text_warps.xml"];

fn main() {
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let faces = RARE.map(|f| (format!("fonts/{f}.ttf"), f));
    for (from, f) in faces.into_iter().chain(TABLES.map(|f| (format!("src/{f}"), f))) {
        println!("cargo:rerun-if-changed={from}");
        let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        z.write_all(&std::fs::read(&from).expect("read")).expect("deflate");
        std::fs::write(out.join(format!("{f}.z")), z.finish().expect("deflate")).expect("write");
    }
}
