//! Deflates the bundled faces that few documents use (see `rare!` in `src/fonts.rs`): the ones
//! that most text needs stay as they are, read straight from the program's file.
use std::io::Write;

const RARE: [&str; 4] = ["Carlito-BoldItalic", "Caladea-Bold", "Caladea-Italic", "Caladea-BoldItalic"];

fn main() {
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    for f in RARE {
        let from = format!("fonts/{f}.ttf");
        println!("cargo:rerun-if-changed={from}");
        let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        z.write_all(&std::fs::read(&from).expect("font")).expect("deflate");
        std::fs::write(out.join(format!("{f}.z")), z.finish().expect("deflate")).expect("write");
    }
}
