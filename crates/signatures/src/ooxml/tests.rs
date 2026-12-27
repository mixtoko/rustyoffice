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
    assert_eq!((s.status, s.uncovered.clone()), (Status::Valid, vec!["word/media/b.png".to_string(), "word/_rels/document.xml.rels#rId9".to_string()]));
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

fn rels_of(b: &[u8], part: &str) -> String {
    String::from_utf8(unzip(b).into_iter().find(|p| p.0 == part).unwrap().1).unwrap()
}

/// Relationships that a reader going by local names would take, and the verifier must not
/// let through: another namespace for the element or for its attributes, a repeated Id,
/// something else in the part.
#[test]
fn relationships_that_could_be_read_otherwise_are_changes() {
    let b = signed();
    let part = "word/_rels/document.xml.rels";
    let rels = rels_of(&b, part);
    let link = "Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"https://evil.example/\" TargetMode=\"External\"";
    let id = rels.split("Id=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
    for extra in [
        format!("<x:Relationship xmlns:x=\"urn:x\" Id=\"{id}\" {link}/>"),
        format!("<Relationship xmlns:x=\"urn:x\" x:Id=\"{id}\" x:Type=\"t\" x:Target=\"https://evil.example/\"/>"),
        format!("<Relationship Id=\"{id}\" {link}/>"),
        "<Relationship Id=\"rIdX\" Type=\"t\" Target=\"a\" Extra=\"1\"/>".to_string(),
        "<Other/>".to_string(),
    ] {
        let r = rels.replace("</Relationships>", &format!("{extra}</Relationships>"));
        let s = &verify(&replace(&b, part, Some(r.as_bytes())), None, now()).signatures[0];
        assert_eq!(s.status, Status::Changed, "{extra}");
    }
    // A new external relationship with a new Id is not covered.
    let r = rels.replace("</Relationships>", &format!("<Relationship Id=\"rIdNew\" {link}/></Relationships>"));
    let s = &verify(&replace(&b, part, Some(r.as_bytes())), None, now()).signatures[0];
    assert_eq!((s.status, s.uncovered.clone()), (Status::Valid, vec![format!("{part}#rIdNew")]));
}

/// Parts slipped in where signatures and the thumbnail live are not covered either.
#[test]
fn new_parts_beside_the_signatures_are_not_covered() {
    let b = signed();
    for p in ["_xmlsignatures/media/x.png", "_xmlsignatures/sig9.bin", "docProps/thumbnail.jpeg"] {
        let s = &verify(&replace(&b, p, Some(b"x")), None, now()).signatures[0];
        assert_eq!((s.status, s.uncovered.clone()), (Status::Valid, vec![p.to_string()]), "{p}");
    }
}

/// Past 16 signatures the rest are not checked, and the report says so.
#[test]
fn signatures_beyond_the_limit_are_said() {
    let id = identity("ec.p12");
    let o = crate::odf::Options { now: now(), ..Default::default() };
    let mut b = docx();
    for _ in 0..MAX_SIGNATURES + 1 {
        b = sign(&b, &id, &o).unwrap();
    }
    let r = verify(&b, None, now());
    assert_eq!((r.signatures.len(), r.skipped), (MAX_SIGNATURES, 1));
    assert!(r.signatures.iter().all(|s| s.status == Status::Valid));
    assert_eq!(r.worst(), Some(Status::Unsupported));
}

/// As Office does: the signature is inside what the password protects.
#[test]
fn a_docx_with_a_password_is_signed_inside() {
    use encryption::office::{decrypt, encrypt_with_spin};
    let sealed = encrypt_with_spin(&docx(), "clave", 1000).unwrap();
    let now = crate::date::now();
    let signed = crate::sign(&decrypt(&sealed, "clave").unwrap(), &identity("user-aes.p12"), &crate::odf::Options { now, ..Default::default() }).unwrap();
    let b = encrypt_with_spin(&signed, "clave", 1000).unwrap();
    assert!(!crate::is_signed(&b) && decrypt(&b, "otra").is_err());
    let open = decrypt(&b, "clave").unwrap();
    assert_eq!(open, signed);
    let s = verify(&open, Some(&store()), now).signatures.remove(0);
    assert!(s.status == Status::Valid && s.uncovered.is_empty(), "{s:?}");
    let mut text = unzip(&open).into_iter().find(|p| p.0 == "word/document.xml").unwrap().1;
    let i = text.windows(5).position(|w| w == b"<w:t>").unwrap() + 5;
    text[i] ^= 1;
    let changed = encrypt_with_spin(&replace(&open, "word/document.xml", Some(&text)), "clave", 1000).unwrap();
    assert_eq!(verify(&decrypt(&changed, "clave").unwrap(), None, now).signatures[0].status, Status::Changed);
    // A byte of the encrypted package.
    let mut x = b.clone();
    let i = x.len() / 2;
    x[i] ^= 1;
    assert!(decrypt(&x, "clave").map_or(true, |p| verify(&p, None, now).worst() != Some(Status::Valid)));
}
