//! An RTF that is opened, saved as RTF and opened again, as whoever goes on working in one does.

fn docx(rtf: &[u8]) -> Vec<u8> {
    binary::rtf::to_docx(rtf).unwrap().bytes
}
fn rtf(docx: &[u8]) -> Vec<u8> {
    odf::text::to_rtf(docx, &mut |_, _| None).unwrap().bytes
}
/// The paragraph styles it has.
fn styles(rtf: &[u8]) -> usize {
    String::from_utf8_lossy(rtf).lines().filter(|l| l.starts_with("{\\s")).count()
}

#[test]
fn saving_an_rtf_again_leaves_it_as_it_was() {
    let mut bad = vec![];
    for s in interop::writer::samples() {
        let first = rtf(&s.ooxml);
        let one = docx(&first);
        let last = rtf(&one);
        if !odf::text::same_text(&one, &docx(&last)) {
            bad.push(format!("{}: the text is another", s.name));
        }
        if styles(&first) != styles(&last) {
            bad.push(format!("{}: {} styles are now {}", s.name, styles(&first), styles(&last)));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
