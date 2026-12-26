//! What is kept does not grow with how many use it.
use super::*;
use crate::text::{to_docx, word_kept};

fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap()).unwrap()
}
/// As it is written in an attribute.
fn quoted(s: &str) -> String {
    s.replace('<', "&lt;").replace('"', "&quot;")
}
/// Effects of letters that take almost all that one can have.
fn effects() -> String {
    ["w14:props3d", "w14:scene3d", "w14:shadow"].map(|n| format!("<{n}>{}</{n}>", "<w14:bevelT w14:w=\"1\" w14:h=\"2\" w14:prst=\"circle\"/>".repeat(74))).concat()
}
/// An ODT where that many pieces of text use a style with that, inside a paragraph with something else.
fn odt(pieces: usize, w: &str) -> Vec<u8> {
    let style = |n: &str, f: &str, w: &str| format!("<style:style style:name=\"{n}\" style:family=\"{f}\"><style:text-properties xmlns:ro=\"urn:rustyoffice:odf\" ro:word=\"{}\"/></style:style>", quoted(w));
    let text = "<text:span text:style-name=\"T1\">a</text:span> ".repeat(pieces);
    let master = "<style:master-page style:name=\"Standard\" style:page-layout-name=\"pm1\"/>";
    crate::text::tests::odt("", &(style("P1", "paragraph", "<w:specVanish/>") + &style("T1", "text", w)), &format!("<text:p text:style-name=\"P1\">{text}</text:p>"), master)
}

#[test]
fn a_style_with_a_lot_used_by_many() {
    let w = effects();
    assert!((11_000..12_000).contains(&w.len()));
    let c = to_docx(&odt(6000, &w)).unwrap();
    let x = part(&c.bytes, "word/document.xml");
    assert_eq!(c.warnings, [FULL], "{} {}", x.len(), &x[..3000.min(x.len())]);
    let kept = x.matches("<w14:props3d").count();
    assert!((2000..3000).contains(&kept) && x.len() < MAX * 5 / 4, "{kept} in {}", x.len());
    assert_eq!(x.matches("<w:t").count(), 12_000);
    // The next one starts again.
    let c = to_docx(&odt(3, &w)).unwrap();
    assert!(c.warnings.is_empty() && part(&c.bytes, "word/document.xml").matches("<w14:props3d").count() == 3);
    // And what is small is not counted.
    let c = to_docx(&odt(60_000, "<w:snapToGrid w:val=\"0\"/>")).unwrap();
    assert!(c.warnings.is_empty() && part(&c.bytes, "word/document.xml").matches("<w:snapToGrid").count() == 60_000);
}

#[test]
fn what_is_the_same_is_in_memory_once() {
    let mut seen = vec![];
    let r = whole(|| {
        let a = share::<str>("a".to_string());
        // Those of a document inside another count with it.
        whole(|| {
            assert!(Arc::ptr_eq(a.as_ref().unwrap(), &share::<str>("a".to_string()).unwrap()));
            assert!(share::<str>("b".repeat(MAX)).is_some() && share::<str>("c".repeat(SMALL + 1)).is_none() && share::<str>("c".to_string()).is_some());
            Ok(crate::Converted { bytes: vec![], warnings: vec![] })
        })
        .map(|c| assert!(c.warnings.is_empty()))?;
        let of = |s: &str| word_kept::WordKept::parse(&word_kept::LETTERS, s);
        let (under, over) = (of("<w:snapToGrid w:val=\"0\"/>"), of("<w:specVanish/>"));
        for _ in 0..2 {
            let mut both = under.clone();
            both.over(&over);
            seen.push(both.xml());
        }
        Ok(crate::Converted { bytes: vec![], warnings: vec![] })
    });
    assert_eq!(r.unwrap().warnings, [FULL]);
    assert_eq!(seen, ["<w:snapToGrid w:val=\"0\"/><w:specVanish/>"; 2]);
    assert!(STATE.with_borrow(|s| s.deep == 0 && s.read == 0 && s.texts.all.is_empty()));
    // Also when it fails.
    assert!(whole(|| Err("x".into())).is_err() && STATE.with_borrow(|s| s.deep == 0));
}

#[test]
fn a_style_without_what_does_not_fit() {
    let _ = whole(|| {
        let long = "x".repeat(SMALL);
        let mut a = format!("<p a=\"1\" ro:word=\"{long}\" b=\"2\"/><q ro:ppt=\"{long}\"/>");
        let was = a.clone();
        style(&mut a);
        assert_eq!(a, was);
        assert!(write(MAX - 2 * SMALL - 100) && !write(MAX));
        style(&mut a);
        assert_eq!(a, "<p a=\"1\" b=\"2\"/><q/>");
        Ok(crate::Converted { bytes: vec![], warnings: vec![] })
    });
}