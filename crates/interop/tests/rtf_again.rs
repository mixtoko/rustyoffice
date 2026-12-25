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

/// The tables with the text around come back to the same place, time after time.
#[test]
fn tables_stay_in_their_place() {
    let first = binary::doc::to_docx(include_bytes!("../../binary/tests/fixtures/placed.doc")).unwrap().bytes;
    // In twips: the points are not exact.
    let twips = |p: document::Place| if let document::Place::Offset(v) = p { document::Place::Offset((v * 20.).round()) } else { p };
    let places = |docx: &[u8]| -> Vec<_> {
        let mut q = ooxml::Package::from_bytes(docx.to_vec()).unwrap();
        let part = q.primary().unwrap();
        let x = q.xml(&part).unwrap();
        let d = document::Document::read(&mut q, &part, &x, &mut Default::default()).unwrap();
        d.sections[0].blocks.iter().filter_map(|b| if let document::Block::Table(t) = b { Some(t.float.as_deref().map(|f| ((f.h.0, twips(f.h.1)), (f.v.0, twips(f.v.1)), f.distance, f.overlap))) } else { None }).collect()
    };
    let was = places(&first);
    assert_eq!(was.iter().filter(|f| f.is_some()).count(), 3);
    let one = docx(&rtf(&first));
    assert_eq!(places(&one), was);
    assert_eq!(places(&docx(&rtf(&one))), was);
}
