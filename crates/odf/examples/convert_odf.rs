//! Converts between ODF and Office from the command line, to look at the result in other programs:
//! `cargo run -p odf --example convert_odf -- in.odt out.docx`.
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [from, to] = &a[..] else { return eprintln!("convert IN OUT") };
    let b = std::fs::read(from).expect("cannot read");
    let ext = |p: &str| p.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let r = match (ext(from).as_str(), ext(to).as_str()) {
        ("odt" | "fodt", _) => odf::text::to_docx(&b),
        ("docx", _) => odf::text::from_docx(&b),
        ("ods" | "fods", _) => odf::sheets::to_xlsx(&b),
        ("xlsx", _) => odf::sheets::from_xlsx(&b),
        ("odp" | "odg", _) => odf::slides::to_pptx(&b),
        ("pptx", _) => odf::slides::from_pptx(&b),
        _ => return eprintln!("unknown format"),
    }
    .expect("cannot convert");
    r.warnings.iter().for_each(|w| eprintln!("{w}"));
    std::fs::write(to, r.bytes).expect("cannot write");
}
