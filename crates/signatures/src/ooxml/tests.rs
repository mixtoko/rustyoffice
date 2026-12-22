use super::*;
use crate::report::Status;
use crate::testing::*;
use crate::trust::Trust;

fn now() -> i64 {
    crate::date::now()
}
fn signed() -> Vec<u8> {
    sign(&docx(), &identity("user-aes.p12"), &crate::odf::Options { now: now(), ..Default::default() }).unwrap()
}

#[test]
fn signs_and_verifies() {
    let b = signed();
    assert!(crate::is_signed(&b) && !crate::is_signed(&docx()));
    let r = verify(&b, Some(&store()), now());
    assert_eq!(r.signatures.len(), 1, "{r:?}");
    let s = &r.signatures[0];
    assert_eq!(s.status, Status::Valid, "{s:?}");
    assert!(s.uncovered.is_empty(), "{:?}", s.uncovered);
    assert_eq!(s.trust, Trust::Trusted { root: "RustyOffice Test Root".into() });
    assert!(s.xades && (s.time.unwrap() - now()).abs() < 60);
    // A second one.
    let b2 = sign(&b, &identity("ec.p12"), &crate::odf::Options { now: now(), ..Default::default() }).unwrap();
    let r = verify(&b2, None, now());
    assert_eq!(r.signatures.iter().map(|s| s.status).collect::<Vec<_>>(), [Status::Valid, Status::Valid], "{r:?}");
}

#[test]
fn changes_after_signing_show() {
    let b = signed();
    assert_eq!(verify(&replace(&b, "word/document.xml", Some(DOCUMENT.replace("Hola", "Chao").as_bytes())), None, now()).signatures[0].status, Status::Changed);
    // The properties are not signed, as in Office.
    assert_eq!(verify(&replace(&b, "docProps/core.xml", Some(b"<x/>")), None, now()).signatures[0].status, Status::Valid);
    // A new relationship to a new part: the part is not covered.
    let rels = String::from_utf8(unzip(&b).into_iter().find(|p| p.0 == "word/_rels/document.xml.rels").unwrap().1).unwrap();
    let rels = rels.replace("</Relationships>", "<Relationship Id=\"rId9\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/b.png\"/></Relationships>");
    let added = replace(&replace(&b, "word/_rels/document.xml.rels", Some(rels.as_bytes())), "word/media/b.png", Some(b"x"));
    let s = &verify(&added, None, now()).signatures[0];
    assert_eq!((s.status, s.uncovered.clone()), (Status::Valid, vec!["word/media/b.png".to_string()]));
    // Retargeting a signed relationship.
    let rels = String::from_utf8(unzip(&b).into_iter().find(|p| p.0 == "word/_rels/document.xml.rels").unwrap().1).unwrap();
    let moved = replace(&b, "word/_rels/document.xml.rels", Some(rels.replace("media/a.png", "media/c.png").as_bytes()));
    assert_eq!(verify(&moved, None, now()).signatures[0].status, Status::Changed);
    // The content type of a signed part.
    let ct = String::from_utf8(unzip(&b).into_iter().find(|p| p.0 == "[Content_Types].xml").unwrap().1).unwrap();
    let ct = ct.replace("wordprocessingml.document.main+xml", "wordprocessingml.template.main+xml");
    assert_eq!(verify(&replace(&b, "[Content_Types].xml", Some(ct.as_bytes())), None, now()).signatures[0].status, Status::Changed);
}

#[test]
fn strip_removes_them() {
    let s = strip(signed()).unwrap();
    assert!(!crate::is_signed(&s));
    let names: Vec<String> = unzip(&s).into_iter().map(|p| p.0).collect();
    assert!(!names.iter().any(|n| n.starts_with("_xmlsignatures")), "{names:?}");
    let rels = String::from_utf8(unzip(&s).into_iter().find(|p| p.0 == "_rels/.rels").unwrap().1).unwrap();
    assert!(!rels.contains("digital-signature") && rels.contains("officeDocument"));
    let ct = String::from_utf8(unzip(&s).into_iter().find(|p| p.0 == "[Content_Types].xml").unwrap().1).unwrap();
    assert!(!ct.contains("_xmlsignatures") && ct.contains("/word/document.xml"));
}

#[test]
fn broken_input_never_panics() {
    let b = signed();
    let x = String::from_utf8(unzip(&b).into_iter().find(|p| p.0 == "_xmlsignatures/sig1.xml").unwrap().1).unwrap();
    for cut in (0..x.len()).step_by(173) {
        let r = verify(&replace(&b, "_xmlsignatures/sig1.xml", Some(x[..cut].as_bytes())), None, now());
        assert_ne!(r.worst(), Some(Status::Valid));
    }
}
