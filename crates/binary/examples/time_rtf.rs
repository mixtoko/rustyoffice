//! Time to translate an RTF file: `cargo run --release -p binary --example time_rtf FILE`.
fn main() {
    let b = std::fs::read(std::env::args().nth(1).expect("a file")).expect("readable");
    let t = std::time::Instant::now();
    let c = binary::rtf::to_docx(&b).expect("RTF");
    println!("{:?}, {} bytes, {:?}", t.elapsed(), c.bytes.len(), c.warnings);
}
