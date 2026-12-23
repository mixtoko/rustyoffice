//! Lines to sign on, from LibreOffice to Office and back.
use ooxml::signature_line::SignatureLine;

const SVG: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"40\" height=\"20\"><rect width=\"40\" height=\"20\"/></svg>";

fn line() -> SignatureLine {
    SignatureLine { name: "Ann <A>".into(), title: "Director".into(), email: "ann@example.org".into(), instructions: "Read it\n& sign".into(), show_date: false, comments: true, ..Default::default() }
}
/// The frame as LibreOffice writes it, in a document with its picture.
fn with_frame(b: Vec<u8>, at: &str, place: &str, l: &SignatureLine) -> Vec<u8> {
    let frame = format!("<draw:frame xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\" {place} draw:name=\"Sign\" svg:width=\"8cm\" svg:height=\"4cm\"><draw:image xlink:href=\"Pictures/a.svg\"/>{}<svg:desc>Here</svg:desc></draw:frame>", l.odf());
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    let x = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
    assert!(x.contains(at));
    q.set("content.xml", x.replacen(at, &format!("{frame}{at}"), 1).into_bytes());
    q.set("Pictures/a.svg", SVG.into());
    q.write().unwrap()
}
fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap()).unwrap()
}
#[test]
fn in_a_text() {
    let l = line();
    for place in ["text:anchor-type=\"as-char\"", "text:anchor-type=\"paragraph\" svg:x=\"2cm\" svg:y=\"1cm\""] {
        let b = with_frame(crate::text::tests::odt("", "", "<text:p>Sign: END</text:p>", ""), "END", place, &l);
        let x = crate::text::to_docx(&b).unwrap();
        assert!(x.warnings.is_empty(), "{:?}", x.warnings);
        assert!(testdir::package::problems(&x.bytes).is_empty(), "{:?}", testdir::package::problems(&x.bytes));
        let e = document::edit::Editor::new(x.bytes.clone()).unwrap();
        let s = part(&x.bytes, "word/document.xml");
        assert!(s.contains("<o:signatureline") && s.contains("alt=\"Here\""), "{s}");
        assert!(ooxml::Package::from_bytes(x.bytes.clone()).unwrap().names().any(|n| n.ends_with(".emf")));
        let floats = format!("{:?}", e.doc.sections[0].blocks).contains("anchor: Some");
        assert_eq!(floats, place.contains("paragraph"), "{s}");
        let o = part(&crate::text::from_docx(&x.bytes).unwrap().bytes, "content.xml");
        assert!(o.contains(&l.odf()) && o.contains("<svg:desc>Here</svg:desc>") && o.contains(".emf\""), "{o}");
    }
}
#[test]
fn in_a_sheet() {
    let l = line();
    let cell = "<table:table table:name=\"A\"><table:table-row><table:table-cell office:value-type=\"string\"><text:p>x</text:p>END</table:table-cell></table:table-row></table:table>";
    let b = with_frame(crate::sheets::tests::ods("", cell, "", ""), "END</table:table-cell>", "svg:x=\"1cm\" svg:y=\"1cm\"", &l);
    let x = crate::sheets::to_xlsx(&b).unwrap();
    assert!(x.warnings.is_empty() && testdir::package::problems(&x.bytes).is_empty(), "{:?} {:?}", x.warnings, testdir::package::problems(&x.bytes));
    let one = crate::sheets::tests::workbook(&x.bytes);
    let c = &one.sheets[0].controls;
    assert_eq!((c.len(), c[0].signature.as_deref(), c[0].picture.as_deref()), (1, Some(&l), Some(&l.picture())));
    let o = crate::sheets::from_xlsx(&x.bytes).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    assert!(part(&o.bytes, "content.xml").contains(&l.odf()));
    let two = crate::sheets::tests::workbook(&crate::sheets::to_xlsx(&o.bytes).unwrap().bytes);
    let d = &two.sheets[0].controls;
    assert_eq!((d.len(), d[0].signature.as_deref()), (1, Some(&l)));
    assert!(c[0].anchor.iter().zip(d[0].anchor).all(|(a, b)| a.abs_diff(b) <= 1), "{:?} {:?}", c[0].anchor, d[0].anchor);
}
