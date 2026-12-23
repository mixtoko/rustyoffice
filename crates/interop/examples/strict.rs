//! What Office may complain about in some files: `cargo run -p interop --example strict -- FILE…`.
fn main() {
    for f in std::env::args().skip(1) {
        for e in interop::strict::problems(&std::fs::read(&f).expect("the file")) {
            println!("{f}: {e}");
        }
    }
}
