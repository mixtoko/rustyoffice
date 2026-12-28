use super::*;
use crate::testing::{data, identity, store};
use crate::trust::Trust;

const LIBREOFFICE: &[u8] = include_bytes!("../../pdf_import/tests/fixtures/libreoffice-draw.pdf");

fn options() -> odf::Options {
    odf::Options { description: Some("Conforme".into()), now: crate::date::now(), utc_offset: 3600 }
}

fn now() -> i64 {
    crate::date::now()
}

#[test]
fn dates() {
    assert_eq!(parse_date(b"D:20261222103000+01'00'"), Some(crate::date::to_unix(2026, 12, 22, 9, 30, 0)));
    assert_eq!(parse_date(b"D:20261222103000Z"), Some(crate::date::to_unix(2026, 12, 22, 10, 30, 0)));
    assert_eq!(parse_date(b"D:2026"), Some(crate::date::to_unix(2026, 1, 1, 0, 0, 0)));
    assert_eq!(parse_date(b"D:20261222103000-05'30"), Some(crate::date::to_unix(2026, 12, 22, 16, 0, 0)));
    for bad in [&b"D:20"[..], b"D:2026133", b"x", b"D:20261322", "D:é2026".as_bytes()] {
        assert_eq!(parse_date(bad), None);
    }
    let t = crate::date::to_unix(2026, 12, 22, 9, 30, 0);
    assert_eq!(date(t, 3600), "D:20261222103000+01'00'");
    assert_eq!(parse_date(date(t, -16200).as_bytes()), Some(t));
}

#[test]
fn signed_pdfs_verify_and_say_who_and_when() {
    for p12 in ["user-aes.p12", "ec.p12"] {
        let id = identity(p12);
        let o = options();
        let b = sign(LIBREOFFICE, &id, &o).unwrap();
        assert!(b.starts_with(LIBREOFFICE) && is_signed(&b) && !is_signed(LIBREOFFICE));
        let r = verify(&b, Some(&store()), now());
        assert!(r.pdf && r.problem.is_none(), "{r:?}");
        assert_eq!(r.signatures.len(), 1);
        let s = &r.signatures[0];
        assert_eq!(s.status, Status::Valid, "{s:?}");
        assert_eq!(s.added, Added::Nothing);
        assert_eq!(s.signer, id.cert.subject.display());
        assert_eq!(s.description.as_deref(), Some("Conforme"));
        assert_eq!(s.time, Some(o.now));
        assert!(!s.weak);
        if p12 == "user-aes.p12" {
            assert!(matches!(s.trust, Trust::Trusted { .. }), "{:?}", s.trust);
        }
        // The general entry points know it is a PDF.
        assert_eq!(crate::verify(&b, None, now()).worst(), Some(Status::Valid));
    }
}

#[test]
fn several_signatures_all_hold() {
    let a = sign(LIBREOFFICE, &identity("user-aes.p12"), &options()).unwrap();
    let b = sign(&a, &identity("ec.p12"), &options()).unwrap();
    let c = crate::sign(&b, &identity("user-aes.p12"), &options()).unwrap();
    let r = verify(&c, None, now());
    assert_eq!(r.signatures.iter().map(|s| s.status).collect::<Vec<_>>(), [Status::Valid; 3]);
    assert_eq!(r.signatures.iter().map(|s| s.added).collect::<Vec<_>>(), [Added::Signatures, Added::Signatures, Added::Nothing]);
    assert_eq!(r.signatures[1].signer, "RustyOffice Test EC");
}

#[test]
fn changes_after_signing_are_noticed() {
    let b = sign(LIBREOFFICE, &identity("user-aes.p12"), &options()).unwrap();
    // A byte of the page changed inside what is signed.
    let mut x = b.clone();
    let i = x.windows(6).position(|w| w == b"/Pages").unwrap();
    x[i + 1] = b'Q';
    let r = verify(&x, None, now());
    assert_eq!(r.worst(), Some(Status::Changed), "{r:?}");
    // The signature itself changed.
    let f = &signed::fields(&b, None).unwrap().fields[0];
    let (a, _) = f.gap.unwrap();
    let mut x = b.clone();
    x[a + 700] = if x[a + 700] == b'0' { b'1' } else { b'0' };
    assert_eq!(verify(&x, None, now()).worst(), Some(Status::Invalid));
    // An update after it that replaces the page (object 1 of that file) with an empty one.
    let mut x = b.clone();
    let prev = String::from_utf8_lossy(&x).rsplit("startxref").next().unwrap().split_whitespace().next().unwrap().to_string();
    let size = String::from_utf8_lossy(&b).rsplit("/Size ").next().unwrap().split(|c: char| !c.is_ascii_digit()).next().unwrap().to_string();
    let at = x.len();
    x.extend_from_slice(b"1 0 obj\n<</Type/Page/Parent 18 0 R/MediaBox[0 0 10 10]>>\nendobj\n");
    let xref = x.len();
    x.extend_from_slice(format!("xref\n1 1\n{at:010} 00000 n \ntrailer\n<</Size {size}/Root {}/Prev {prev}>>\nstartxref\n{xref}\n%%EOF\n", root(&b)).as_bytes());
    let r = verify(&x, None, now());
    assert_eq!(r.worst(), Some(Status::Changed), "{r:?}");
    assert_eq!(r.signatures[0].detail.as_deref(), Some("a page was changed"));
    // The content of the page (object 2) replaced, saying it is a cross-reference stream.
    let mut x = b.clone();
    let at = x.len();
    x.extend_from_slice(b"2 0 obj\n<</Type/XRef/Length 27>>\nstream\nBT 72 700 Td (900) Tj ET  \nendstream\nendobj\n");
    let xref = x.len();
    x.extend_from_slice(format!("xref\n2 1\n{at:010} 00000 n \ntrailer\n<</Size {size}/Root {}/Prev {prev}>>\nstartxref\n{xref}\n%%EOF\n", root(&b)).as_bytes());
    let r = verify(&x, None, now());
    assert_eq!(r.worst(), Some(Status::Changed), "{:?}", r.signatures[0].detail);
}

/// The `/Root` of the last trailer, as written.
fn root(b: &[u8]) -> String {
    let s = String::from_utf8_lossy(b);
    let r = s.rsplit("/Root ").next().unwrap();
    r.split('R').next().unwrap().trim().to_string() + " R"
}

#[test]
fn signed_by_other_programs() {
    let now = now();
    for (f, weak) in [("openssl-detached.pdf", false), ("openssl-ec.pdf", false), ("openssl-sha1.pdf", true), ("poppler-pkcs7.pdf", false), ("poppler-cades.pdf", false), ("poppler-libreoffice.pdf", false)] {
        let b = data(f);
        let r = verify(&b, Some(&store()), now);
        assert_eq!(r.signatures.len(), 1, "{f}: {r:?}");
        let s = &r.signatures[0];
        assert_eq!((s.status, s.weak), (Status::Valid, weak), "{f}: {s:?}");
        assert_eq!(s.added, Added::Nothing, "{f}");
        if f != "openssl-ec.pdf" {
            assert!(matches!(s.trust, Trust::Trusted { .. }), "{f}: {:?}", s.trust);
            assert_eq!(s.signer, "FICTICIO PRUEBA - 00000000T");
        }
        assert!(s.time.is_some(), "{f}");
        // And they can be signed again, keeping theirs.
        let again = sign(&b, &identity("ec.p12"), &options()).unwrap();
        let r = verify(&again, None, now);
        assert_eq!(r.signatures.iter().map(|s| (s.status, s.added)).collect::<Vec<_>>(), [(Status::Valid, Added::Signatures), (Status::Valid, Added::Nothing)], "{f}");
    }
}

/// An update of the file with these objects, by a trailer with this root.
fn update(b: &[u8], objs: &[(u32, &str)]) -> Vec<u8> {
    update_with(b, &objs.iter().map(|(n, o)| (*n, o.as_bytes().to_vec())).collect::<Vec<_>>())
}
fn update_with(b: &[u8], objs: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let s = String::from_utf8_lossy(b).into_owned();
    let last = |k: &str| s.rsplit(k).next().unwrap().trim_start().split(|c: char| !c.is_ascii_digit()).next().unwrap().to_string();
    let (prev, size) = (last("startxref"), last("/Size "));
    let (mut x, mut rows) = (b.to_vec(), String::new());
    for (n, o) in objs {
        rows.push_str(&format!("{n} 1\n{:010} 00000 n \n", x.len()));
        x.extend_from_slice(&[format!("{n} 0 obj\n").as_bytes(), o, b"\nendobj\n"].concat());
    }
    let at = x.len();
    x.extend_from_slice(format!("xref\n{rows}trailer\n<</Size {size}/Root {}/Prev {prev}>>\nstartxref\n{at}\n%%EOF\n", root(b)).as_bytes());
    x
}

#[test]
fn a_signature_taken_out_of_the_document_is_told() {
    let b = data("openssl-detached.pdf");
    assert!(!verify(&b, None, now()).removed);
    // The form without the field, and another amount.
    let x = update(&b, &[(1, "<</Type/Catalog/Pages 2 0 R>>"), (5, "<</Length 8>>\nstream\n0 0 m S \nendstream")]);
    let r = verify(&x, None, now());
    assert!(r.removed && r.signatures.is_empty() && r.is_signed(), "{r:?}");
    // The same with something before the PDF.
    let r = verify(&[b"junk\n", &x[..]].concat(), None, now());
    assert!(r.removed, "{r:?}");
    // Not by the words in the text of a document, nor by a signed PDF inside another.
    for inside in [&b"BT (/ByteRange [0 10 20 30] /Contents <00>) Tj ET"[..], &b] {
        let o = [format!("<</Length {}>>\nstream\n", inside.len()).as_bytes(), inside, b"\nendstream"].concat();
        let y = update_with(LIBREOFFICE, &[(5, o)]);
        assert!(has_mark(&y));
        let r = verify(&y, None, now());
        assert!(!r.is_signed(), "{r:?}");
    }
}

/// A signature by `id` that allows what permission `p` says.
fn certify(b: &[u8], p: u8) -> Vec<u8> {
    let id = identity("ec.p12");
    let n = signed::New { sub_filter: "ETSI.CAdES.detached".into(), time: date(now(), 0), reason: Some("x".repeat(200)), signer: None, reserve: reserve(&id), ..Default::default() };
    let mut q = signed::prepare(b, None, &n, None).unwrap();
    let from = format!("/Reason({})", "x".repeat(200));
    let to = format!("/Reference[<</Type/SigRef/TransformMethod/DocMDP/TransformParams<</Type/TransformParams/P {p}/V/1.2>>>>]");
    let to = format!("{to:<w$}", w = from.len());
    let i = q.bytes.windows(from.len()).position(|w| w == from.as_bytes()).unwrap();
    q.bytes[i..i + from.len()].copy_from_slice(to.as_bytes());
    let mut h = id.key.scheme().hash().hasher();
    q.ranges().iter().for_each(|r| h.update(r));
    let s = cms::sign(&h.finish(), &id, now()).unwrap();
    q.finish(&s).unwrap()
}

#[test]
fn a_certification_says_what_may_come_later() {
    let id = identity("user-aes.p12");
    let b = certify(LIBREOFFICE, 2);
    let r = verify(&sign(&b, &id, &options()).unwrap(), None, now());
    assert_eq!(r.signatures.iter().map(|s| s.status).collect::<Vec<_>>(), [Status::Valid; 2]);
    let b = certify(LIBREOFFICE, 1);
    assert_eq!(verify(&b, None, now()).worst(), Some(Status::Valid));
    assert!(matches!(sign(&b, &id, &options()), Err(Error::Unsupported(_))));
    // An object nothing shows, which others may have after them.
    let x = update(&b, &[(1, &String::from_utf8_lossy(&object(&b, 1)))]);
    assert_eq!(verify(&x, None, now()).worst(), Some(Status::Changed));
    let free = certify(LIBREOFFICE, 2);
    assert_eq!(verify(&update(&free, &[(1, &String::from_utf8_lossy(&object(&free, 1)))]), None, now()).signatures[0].added, Added::Other);
}

/// The last object `n` in the file, without its header.
fn object(b: &[u8], n: u32) -> Vec<u8> {
    let head = format!("\n{n} 0 obj");
    let i = b.windows(head.len()).rposition(|w| w == head.as_bytes()).unwrap() + head.len();
    let e = b[i..].windows(6).position(|w| w == b"endobj").unwrap();
    b[i..i + e].to_vec()
}

#[test]
fn hostile_pdfs_never_panic() {
    let b = sign(LIBREOFFICE, &identity("ec.p12"), &options()).unwrap();
    let f = &signed::fields(&b, None).unwrap().fields[0];
    let (a, z) = f.gap.unwrap();
    // A byte range that covers part of the signature, or not all of the rest.
    for (from, to) in [(a + 2, z), (a, z - 2), (a - 1, z)] {
        let mut x = b.clone();
        let old = format!("{a} {z} ");
        let i = x.windows(old.len()).position(|w| w == old.as_bytes()).unwrap();
        let new = format!("{from} {to} ");
        let new = format!("{new:<w$}", w = old.len());
        x[i..i + old.len()].copy_from_slice(new.as_bytes());
        assert_eq!(verify(&x, None, now()).worst(), Some(Status::Invalid));
    }
    // Every cut and some flipped bytes: no panic.
    for cut in (0..b.len()).step_by(997) {
        let _ = verify(&b[..cut], None, now());
        let mut x = b.clone();
        x[cut] ^= 0x20;
        let _ = verify(&x, None, now());
    }
    assert!(verify(b"%PDF-1.7 /ByteRange", None, now()).problem.is_some());
}

/// What poppler says of what RustyOffice signs, if it is installed.
#[test]
fn poppler_checks_our_signatures() {
    let have = |p: &str| std::process::Command::new(p).arg("-h").output().is_ok();
    if !have("pdfsig") || !have("certutil") {
        eprintln!("pdfsig or certutil missing: skipped");
        return;
    }
    let d = testdir::TempDir::new("pades-poppler");
    let nss = d.path().join("nss");
    std::fs::create_dir_all(&nss).unwrap();
    let db = format!("sql:{}", nss.display());
    let root = d.path().join("root.pem");
    std::fs::write(&root, data("root.pem")).unwrap();
    let run = |args: &[&str]| std::process::Command::new(args[0]).args(&args[1..]).output().unwrap();
    assert!(run(&["certutil", "-N", "-d", &db, "--empty-password"]).status.success());
    assert!(run(&["certutil", "-A", "-n", "root", "-t", "C,C,C", "-i", root.to_str().unwrap(), "-d", &db]).status.success());
    let once = sign(LIBREOFFICE, &identity("user-aes.p12"), &options()).unwrap();
    let twice = sign(&once, &identity("user-aes.p12"), &options()).unwrap();
    let p = d.path().join("signed.pdf");
    std::fs::write(&p, &twice).unwrap();
    let out = run(&["pdfsig", "-nssdir", &db, "-no-ocsp", p.to_str().unwrap()]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(text.matches("Signature Validation: Signature is Valid.").count(), 2, "{text}");
    assert_eq!(text.matches("Certificate Validation: Certificate is Trusted.").count(), 2, "{text}");
    assert!(text.contains("ETSI.CAdES.detached") && text.contains("Total document signed"), "{text}");
    // poppler signs after ours: ours still hold, with a signature added after them.
    if !have("pk12util") {
        return;
    }
    let p12 = d.path().join("user.p12");
    std::fs::write(&p12, data("user-aes.p12")).unwrap();
    assert!(run(&["pk12util", "-i", p12.to_str().unwrap(), "-d", &db, "-W", "prueba"]).status.success());
    let sign_with_poppler = |b: &[u8]| {
        let (from, to) = (d.path().join("from.pdf"), d.path().join("to.pdf"));
        std::fs::write(&from, b).unwrap();
        let out = run(&["pdfsig", "-nssdir", &db, "-add-signature", "-nick", "Prueba", "-etsi-cades-b", from.to_str().unwrap(), to.to_str().unwrap()]);
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        std::fs::read(&to).unwrap()
    };
    let r = verify(&sign_with_poppler(&twice), Some(&store()), crate::date::now());
    assert_eq!(r.signatures.len(), 3);
    assert!(r.signatures.iter().all(|s| s.status == Status::Valid), "{:?}", r.signatures.iter().map(|s| (s.status, s.detail.clone())).collect::<Vec<_>>());
    assert_eq!(r.signatures.iter().map(|s| s.added.clone()).collect::<Vec<_>>(), [Added::Signatures, Added::Signatures, Added::Nothing]);
    // Whoever signs after whoever, all hold.
    let ours = |b: &[u8]| sign(b, &identity("ec.p12"), &options()).unwrap();
    let theirs = |b: &[u8]| sign_with_poppler(b);
    type Signer<'a> = &'a dyn Fn(&[u8]) -> Vec<u8>;
    for base in [LIBREOFFICE.to_vec(), data("openssl-detached.pdf"), data("poppler-cades.pdf"), data("ghostscript.pdf")] {
        for order in [[&theirs as Signer, &theirs, &ours, &ours], [&ours, &theirs, &ours, &theirs], [&theirs, &ours, &theirs, &theirs], [&ours, &ours, &theirs, &theirs]] {
            let b = order.iter().fold(base.clone(), |b, s| s(&b));
            let r = verify(&b, Some(&store()), crate::date::now());
            assert!(r.signatures.len() >= 4);
            assert!(r.signatures.iter().all(|s| s.status == Status::Valid && s.added != Added::Other), "{:?}", r.signatures.iter().map(|s| (s.status, s.added, s.detail.clone())).collect::<Vec<_>>());
        }
    }
}

fn drawing(w: f64, h: f64) -> Option<Drawing> {
    Some(Drawing { content: format!("0 0 {w} {h} re S"), picture: None })
}
fn boxed(b: &[u8], place: [f64; 4]) -> Vec<u8> {
    sign_with(b, None, &identity("user-aes.p12"), &options(), Some(&Look { page: 0, place, draw: &drawing })).unwrap()
}

#[test]
fn a_box_over_a_signed_page_needs_a_signature_that_holds() {
    let one = boxed(LIBREOFFICE, [0.1, 0.1, 0.3, 0.2]);
    let two = boxed(&one, [0.5, 0.1, 0.7, 0.2]);
    let three = boxed(&two, [0.5, 0.5, 0.7, 0.6]);
    let of = |b: &[u8]| verify(b, None, now()).signatures.iter().map(|s| (s.status, s.added)).collect::<Vec<_>>();
    use Status::{Changed, Valid};
    assert_eq!(of(&one), [(Valid, Added::Nothing)]);
    assert_eq!(of(&two), [(Valid, Added::Boxes), (Valid, Added::Nothing)]);
    assert_eq!(of(&three), [(Valid, Added::Boxes), (Valid, Added::Boxes), (Valid, Added::Nothing)]);
    // The last one says something else: its box is only a drawing over what was signed.
    let mut x = three.clone();
    let (a, z) = signed::fields(&three, None).unwrap().fields[2].gap.unwrap();
    // The last digits of what is not zeros at the end: the value of the signature.
    let i = (a..z).rev().find(|i| x[*i].is_ascii_hexdigit() && x[*i] != b'0').unwrap() - 20;
    x[i] = if x[i] == b'1' { b'2' } else { b'1' };
    let v = of(&x);
    assert!(v[0].0 == Changed && v[1].0 == Changed && v[2].0 != Valid, "{v:?}");
}

#[test]
fn encrypted_pdfs_are_checked_with_their_password() {
    let b = include_bytes!("../../pdf_import/tests/fixtures/libreoffice-password.pdf");
    let id = identity("ec.p12");
    assert!(sign(b, &id, &options()).is_err());
    let look = Look { page: 0, place: [0.1, 0.1, 0.3, 0.2], draw: &drawing };
    let one = sign_with(b, Some("clave"), &id, &options(), Some(&look)).unwrap();
    let two = sign_with(&one, Some("clave"), &id, &options(), None).unwrap();
    let r = verify_with(&two, Some("clave"), None, now());
    assert_eq!(r.signatures.iter().map(|s| (s.status, s.added)).collect::<Vec<_>>(), [(Status::Valid, Added::Signatures), (Status::Valid, Added::Nothing)]);
    assert_eq!(r.signatures[0].description.as_deref(), Some("Conforme"));
    // Without it, nothing is said to be right.
    assert_ne!(verify(&two, None, now()).worst(), Some(Status::Valid));
    let mut x = two.clone();
    x[b.len() / 2] ^= 1;
    assert_ne!(verify_with(&x, Some("clave"), None, now()).worst(), Some(Status::Valid));
}

#[test]
fn the_box_of_a_signature_that_holds_is_not_a_warning() {
    use signed::Unseen::Annotations;
    let warned = |b: &[u8], p: Option<&str>| unseen(b, p, now()).unwrap().contains(&Annotations);
    let one = boxed(LIBREOFFICE, [0.1, 0.1, 0.3, 0.2]);
    let two = boxed(&one, [0.5, 0.1, 0.7, 0.2]);
    assert!(!warned(LIBREOFFICE, None) && !warned(&one, None) && !warned(&two, None));
    // Without knowing whether they hold, they are.
    assert!(signed::unseen(&one, None).unwrap().contains(&Annotations));
    // The second says something else: neither holds.
    let mut x = two.clone();
    let i = x.windows(9).rposition(|w| w == b"/Conforme" || w == b"(Conforme").unwrap() + 2;
    x[i] = b'0';
    assert!(warned(&x, None));
    let sealed = include_bytes!("../../pdf_import/tests/fixtures/libreoffice-password.pdf");
    let look = Look { page: 0, place: [0.1, 0.1, 0.3, 0.2], draw: &drawing };
    let b = sign_with(sealed, Some("clave"), &identity("ec.p12"), &options(), Some(&look)).unwrap();
    assert!(!warned(&b, Some("clave")));
}

/// A form signed by two, each in the field left for them: the fields stay where they were, both
/// signatures hold, and poppler finds none left.
#[test]
fn the_fields_of_a_form_are_signed_by_two() {
    let field = |name: &str, x: u32, more: &str| format!("<</Type/Annot/Subtype/Widget/FT/Sig/T({name})/Rect[{x} 80 {} 160]/F 4/P 3 0 R{more}>>", x + 200);
    let objs = [
        "<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[4 0 R 5 0 R]/SigFlags 1>>>>".to_string(),
        "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 600 800]>>".into(),
        "<</Type/Page/Parent 2 0 R/Annots[4 0 R 5 0 R]>>".into(),
        field("one", 60, "/Lock<</Type/SigFieldLock/Action/Include/Fields[(one)]>>"),
        field("two", 320, "/SV<</Ff 66/SubFilter[/adbe.pkcs7.detached]/DigestMethod[(SHA256)]>>"),
    ];
    let form = pdf_import::hostile::assemble(&objs.map(String::into_bytes), "");
    let look = Look { page: 0, place: [0.; 4], draw: &drawing };
    let by = |b: &[u8], who: &str, k| sign_field(b, None, &identity(who), &options(), Some(&look), Some(k)).unwrap();
    let one = by(&form, "user-aes.p12", 4);
    let two = by(&one, "ec.p12", 5);
    assert!(two.starts_with(&one) && one.starts_with(&form));
    let r = verify(&two, Some(&store()), now());
    assert_eq!(r.signatures.iter().map(|s| (s.status, s.added)).collect::<Vec<_>>(), [(Status::Valid, Added::Boxes), (Status::Valid, Added::Nothing)]);
    assert!(signed::empty(&two, None).unwrap().is_empty() && signed::empty(&one, None).unwrap().len() == 1);
    assert!(unseen(&two, None, now()).unwrap().is_empty());
    if std::process::Command::new("pdfsig").arg("-h").output().is_err() {
        eprintln!("pdfsig missing: skipped");
        return;
    }
    let d = testdir::TempDir::new("pades-fields");
    let p = d.path().join("form.pdf");
    std::fs::write(&p, &two).unwrap();
    let out = std::process::Command::new("pdfsig").args(["-nocert", p.to_str().unwrap()]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(text.matches("Signature Validation: Signature is Valid.").count(), 2, "{text}");
    assert!(text.contains("Signature Field Name: one") && text.contains("Signature Field Name: two") && !text.contains("not signed"), "{text}");
}

/// Six people sign the same page, each with a box: all of them hold and are told.
#[test]
fn several_people_sign_the_same_page() {
    let mut b = LIBREOFFICE.to_vec();
    for i in 0..6 {
        let (x, y) = (0.03 + 0.32 * (i % 3) as f64, 0.7 + 0.1 * (i / 3) as f64);
        b = boxed(&b, [x, y, x + 180. / 595., y + 60. / 842.]);
    }
    let r = verify(&b, None, now());
    assert!(r.signatures.len() == 6 && r.signatures.iter().all(|s| s.status == Status::Valid), "{r:?}");
    assert!(r.signatures[..5].iter().all(|s| s.added == Added::Boxes));
}
