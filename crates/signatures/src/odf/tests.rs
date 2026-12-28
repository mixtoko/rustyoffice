use super::*;
use crate::report::Status;
use crate::testing::*;
use crate::trust::Trust;

fn now() -> i64 {
    crate::date::now()
}
fn signed() -> Vec<u8> {
    sign(&odt(), &identity("user-aes.p12"), &Options { now: now(), description: Some("Conforme & <bien>".into()), ..Default::default() }).unwrap()
}

#[test]
fn signs_and_verifies() {
    let b = signed();
    assert!(Package::open(&b).unwrap().has(SIGNATURES));
    let r = verify(&b, Some(&store()), now());
    assert_eq!(r.signatures.len(), 1, "{r:?}");
    let s = &r.signatures[0];
    assert_eq!(s.status, Status::Valid, "{s:?}");
    assert_eq!(s.signer, "FICTICIO PRUEBA - 00000000T");
    assert_eq!(s.issuer, "RustyOffice Test Intermediate");
    assert_eq!(s.trust, Trust::Trusted { root: "RustyOffice Test Root".into() });
    assert!(s.uncovered.is_empty(), "{:?}", s.uncovered);
    assert!(s.xades && !s.weak);
    assert!((s.time.unwrap() - now()).abs() < 60);
    assert_eq!(s.description.as_deref(), Some("Conforme & <bien>"));
    // Without the root, and without any store.
    assert_eq!(verify(&b, Some(&Store { roots: vec![], source: String::new() }), now()).signatures[0].trust, Trust::Untrusted(crate::trust::Reason::UnknownRoot));
    assert_eq!(verify(&b, None, now()).signatures[0].trust, Trust::Unchecked);
    // Unsigned documents have nothing to report.
    assert!(!verify(&odt(), None, now()).is_signed());
}

#[test]
fn every_key_signs() {
    for f in ["user-legacy.p12", "ec.p12"] {
        let b = sign(&odt(), &identity(f), &Options { now: now(), ..Default::default() }).unwrap();
        assert_eq!(verify(&b, None, now()).signatures[0].status, Status::Valid, "{f}");
    }
}

#[test]
fn changes_after_signing_show() {
    let b = signed();
    let changed = replace(&b, "content.xml", Some(CONTENT.replace("Hola", "Adiós").as_bytes()));
    let r = verify(&changed, Some(&store()), now());
    assert_eq!(r.signatures[0].status, Status::Changed);
    // The same content, canonically equal: still valid.
    let same = replace(&b, "content.xml", Some(CONTENT.replace("office:version=\"1.3\"", "office:version='1.3'  ").as_bytes()));
    assert_eq!(verify(&same, None, now()).signatures[0].status, Status::Valid);
    // A binary part changed, or gone.
    assert_eq!(verify(&replace(&b, "Pictures/a b.png", Some(b"x")), None, now()).signatures[0].status, Status::Changed);
    assert_eq!(verify(&replace(&b, "Pictures/a b.png", None), None, now()).signatures[0].status, Status::Changed);
    // A part added after signing is valid but not covered.
    let added = replace(&b, "Scripts/evil.xml", Some(b"<a/>"));
    let s = &verify(&added, None, now()).signatures[0];
    assert_eq!((s.status, s.uncovered.clone()), (Status::Valid, vec!["Scripts/evil.xml".to_string()]));
    // Two parts the readers would take for one.
    let twice = replace(&b, "Content.xml", Some(b"<a/>"));
    assert_eq!(verify(&twice, None, now()).worst(), Some(Status::Invalid));
}

fn sigxml(b: &[u8]) -> String {
    String::from_utf8(unzip(b).into_iter().find(|p| p.0 == SIGNATURES).unwrap().1).unwrap()
}
fn with_sigxml(b: &[u8], s: &str) -> Vec<u8> {
    replace(b, SIGNATURES, Some(s.as_bytes()))
}

#[test]
fn tampered_signatures_fail() {
    let b = signed();
    let x = sigxml(&b);
    // The signed time, changed.
    let t = x.find("<xd:SigningTime>").unwrap() + 16;
    let mut y = x.clone();
    y.replace_range(t..t + 4, "1999");
    assert_eq!(verify(&with_sigxml(&b, &y), None, now()).signatures[0].status, Status::Changed);
    // The signature value, changed.
    let v = x.find("<SignatureValue>").unwrap() + 16;
    let mut y = x.clone();
    let c = if &y[v..v + 1] == "A" { "B" } else { "A" };
    y.replace_range(v..v + 1, c);
    assert_eq!(verify(&with_sigxml(&b, &y), None, now()).signatures[0].status, Status::Invalid);
    // Another certificate in KeyInfo: nothing verifies.
    let ec = crate::base64::encode(&cert("ec.pem").der);
    let a = x.find("<X509Certificate>").unwrap() + 17;
    let e = x[a..].find('<').unwrap() + a;
    let mut y = x.clone();
    y.replace_range(a..e, &ec);
    let s = &verify(&with_sigxml(&b, &y), None, now()).signatures[0];
    assert_eq!(s.status, Status::Invalid);
    // A copy of the signed properties with another time, under a second identifier with the
    // same name: identifiers must be unique.
    let sp = x.find("<Object><xd:QualifyingProperties").unwrap();
    let end = x[sp..].find("</Object>").unwrap() + sp + 9;
    let copy = x[sp..end].replace("<xd:SigningTime>", "<xd:SigningTime>1999");
    let mut y = x.clone();
    y.insert_str(end, &copy);
    let s = &verify(&with_sigxml(&b, &y), None, now()).signatures[0];
    assert_ne!(s.status, Status::Valid);
    // Something outside the signature that a reference could be pointed at.
    let mut y = x.replace("</document-signatures>", "<Signature xmlns=\"http://www.w3.org/2000/09/xmldsig#\"/></document-signatures>");
    assert_eq!(verify(&with_sigxml(&b, &y), None, now()).worst(), Some(Status::Invalid));
    // Text in the middle of the signature.
    y = x.replacen("<SignatureValue>", "evil<SignatureValue>", 1);
    assert_eq!(verify(&with_sigxml(&b, &y), None, now()).worst(), Some(Status::Invalid));
    // Not XML any more, or with a DOCTYPE.
    assert_eq!(verify(&with_sigxml(&b, &x[..x.len() / 2]), None, now()).worst(), Some(Status::Invalid));
    let y = x.replacen("<document-signatures", "<!DOCTYPE a><document-signatures", 1);
    assert_eq!(verify(&with_sigxml(&b, &y), None, now()).worst(), Some(Status::Invalid));
}

#[test]
fn a_second_signature_keeps_the_first() {
    let b = signed();
    let b2 = sign(&b, &identity("ec.p12"), &Options { now: now(), ..Default::default() }).unwrap();
    let r = verify(&b2, Some(&store()), now());
    assert_eq!(r.signatures.len(), 2);
    assert!(r.signatures.iter().all(|s| s.status == Status::Valid), "{r:?}");
    assert_eq!(r.signatures[1].signer, "RustyOffice Test EC");
}

#[test]
fn strip_removes_them() {
    let b = signed();
    let s = strip(b).unwrap();
    assert!(!Package::open(&s).unwrap().has(SIGNATURES));
    assert_eq!(unzip(&s).len(), unzip(&odt()).len());
    let plain = odt();
    assert_eq!(strip(plain.clone()).unwrap(), plain);
}

#[test]
fn broken_input_never_panics() {
    let b = signed();
    let x = sigxml(&b);
    for cut in (0..x.len()).step_by(211) {
        let _ = verify(&with_sigxml(&b, &x[..cut]), None, now());
    }
    for i in (0..b.len()).step_by(97) {
        let mut c = b.clone();
        c[i] ^= 0x20;
        let _ = verify(&c, None, now());
    }
}

/// xmlsec1, if installed, checks what is signed here.
#[test]
fn xmlsec1_agrees() {
    let Ok(o) = std::process::Command::new("xmlsec1").arg("--version").output() else { return };
    if !o.status.success() {
        return;
    }
    let dir = testdir::TempDir::new("xmlsec");
    let b = signed();
    for (n, v) in unzip(&b) {
        let p = dir.join(&n);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, v).unwrap();
    }
    // References are relative to the signature file: a copy at the root of the package.
    std::fs::copy(dir.join(SIGNATURES), dir.join("sig.xml")).unwrap();
    // xmlsec1 opens the files of references without decoding them.
    std::fs::copy(dir.join("Pictures/a b.png"), dir.join("Pictures/a%20b.png")).unwrap();
    std::fs::write(dir.join("root.pem"), data("root.pem")).unwrap();
    std::fs::write(dir.join("ca.pem"), data("ca.pem")).unwrap();
    let id = sigxml(&b).split("Signature xmlns=\"http://www.w3.org/2000/09/xmldsig#\" Id=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
    let o = std::process::Command::new("xmlsec1")
        .current_dir(&*dir)
        .args(["--verify", "--enabled-reference-uris", "empty,same-doc,local,remote", "--trusted-pem", "root.pem", "--untrusted-pem", "ca.pem", "--id-attr:Id", "http://uri.etsi.org/01903/v1.3.2#:SignedProperties", "--id-attr:Id", "SignatureProperty", "--id-attr:Id", "Signature", "--node-id", &id, "sig.xml"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    // And it notices a change.
    std::fs::write(dir.join("content.xml"), CONTENT.replace("Hola", "Chao")).unwrap();
    let o = std::process::Command::new("xmlsec1")
        .current_dir(&*dir)
        .args(["--verify", "--enabled-reference-uris", "empty,same-doc,local,remote", "--trusted-pem", "root.pem", "--untrusted-pem", "ca.pem", "--id-attr:Id", "http://uri.etsi.org/01903/v1.3.2#:SignedProperties", "--id-attr:Id", "SignatureProperty", "--id-attr:Id", "Signature", "--node-id", &id, "sig.xml"])
        .output()
        .unwrap();
    assert!(!o.status.success());
}

/// A signature laid out by LibreOffice (its template, values by xmlsec1): valid, with the
/// chain from its unsigned properties.
#[test]
fn libreoffice_layout_verifies() {
    let b = data("libreoffice-xmlsec1.odt");
    let r = verify(&b, Some(&store()), now());
    let s = &r.signatures[0];
    assert_eq!(s.status, Status::Valid, "{s:?}");
    assert!(s.uncovered.is_empty() && s.xades && s.time_local);
    assert_eq!(s.trust, Trust::Trusted { root: "RustyOffice Test Root".into() });
    let changed = replace(&b, "meta.xml", Some(b"<x/>"));
    assert_eq!(verify(&changed, None, now()).signatures[0].status, Status::Changed);
}

#[test]
fn files_are_probed_by_their_entries() {
    let d = testdir::TempDir::new("probe");
    let (signed, plain) = (d.path().join("a.odt"), d.path().join("b.odt"));
    std::fs::write(&signed, data("libreoffice-xmlsec1.odt")).unwrap();
    std::fs::write(&plain, odt()).unwrap();
    assert!(crate::file_is_signed(&signed));
    assert!(!crate::file_is_signed(&plain) && !crate::file_is_signed(&d.path().join("none")));
}

/// Both ways of encrypting: what is signed is the package as it is, and none of it is left out.
#[test]
fn encrypted_packages_are_signed_as_they_are() {
    use encryption::odf::{decrypt, encrypt_with_cost, Scheme};
    for (scheme, part) in [(Scheme::PerEntry, "content.xml"), (Scheme::WholePackage, "encrypted-package")] {
        let sealed = encrypt_with_cost(&odt(), "clave", scheme, 1000, (1, 64, 1)).unwrap();
        let b = sign(&sealed, &identity("user-aes.p12"), &Options { now: now(), ..Default::default() }).unwrap();
        let s = verify(&b, None, now()).signatures.remove(0);
        assert!(s.status == Status::Valid && s.uncovered.is_empty(), "{s:?}");
        assert!(decrypt(&b, "clave").unwrap().scheme == scheme && decrypt(&b, "otra").is_err());
        let mut data = unzip(&b).into_iter().find(|p| p.0 == part).unwrap().1;
        data[20] ^= 1;
        assert_eq!(verify(&replace(&b, part, Some(&data)), None, now()).signatures[0].status, Status::Changed);
        // Another key derivation, or an entry in the clear.
        let m = String::from_utf8(unzip(&b).into_iter().find(|p| p.0 == "META-INF/manifest.xml").unwrap().1).unwrap();
        assert_eq!(verify(&replace(&b, "META-INF/manifest.xml", Some(m.replace("key-size=\"32\"", "key-size=\"16\"").as_bytes())), None, now()).signatures[0].status, Status::Changed);
    }
}
