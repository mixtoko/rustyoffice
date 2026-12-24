//! Writes the documents of the tests in a folder, to look at them or for `tools/roundtrip.py`:
//! `cargo run -p interop --example samples -- FOLDER`.
fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("a folder"));
    std::fs::create_dir_all(&dir).expect("the folder");
    for (ext, v) in [("docx", interop::writer::samples()), ("xlsx", interop::calc::samples()), ("pptx", interop::slides::samples())] {
        for s in v {
            std::fs::write(dir.join(format!("made-{}.{ext}", s.name)), s.ooxml).expect("a file");
        }
    }
    for s in interop::slides::drawings() {
        let odg = odf::slides::from_pptx_drawing(&s.ooxml).expect("a drawing");
        std::fs::write(dir.join(format!("made-{}.odg", s.name)), odg.bytes).expect("a file");
    }
}
