//! Files written by other programs: LibreOffice 26.8 (Standard OOXML encryption, whole-package
//! and per-entry ODF, RC4 .doc and .xls) and msoffcrypto-tool (Agile, as Office writes it).
use encryption::{legacy, odf, office, Error};
use std::io::Read;

fn entry(zip: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
    let mut s = String::new();
    z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

#[test]
fn libreoffice_standard_docx_and_xlsx() {
    let f = include_bytes!("fixtures/standard_libreoffice.docx");
    assert!(office::is_encrypted_package(f));
    let z = office::decrypt(f, "secret").unwrap();
    assert!(entry(&z, "word/document.xml").contains("Hello secret world"));
    assert_eq!(office::decrypt(f, "Secret"), Err(Error::WrongPassword));
    let z = office::decrypt(include_bytes!("fixtures/standard_libreoffice.xlsx"), "secret").unwrap();
    assert!(entry(&z, "xl/workbook.xml").contains("sheet"));
}

#[test]
fn agile_sha512_docx() {
    let f = include_bytes!("fixtures/agile_msoffcrypto.docx");
    let z = office::decrypt(f, "pässwörd").unwrap();
    assert!(entry(&z, "word/document.xml").contains("Hello secret world"));
    assert_eq!(office::decrypt(f, "passwörd"), Err(Error::WrongPassword));
}

#[test]
fn libreoffice_whole_package_odt() {
    let f = include_bytes!("fixtures/whole_package_libreoffice.odt");
    assert!(odf::is_encrypted(f));
    let d = odf::decrypt(f, "secret").unwrap();
    assert_eq!(d.scheme, odf::Scheme::WholePackage);
    assert!(entry(&d.bytes, "content.xml").contains("Hello secret world"));
    assert_eq!(odf::decrypt(f, "secreto").err(), Some(Error::WrongPassword));
}

#[test]
fn libreoffice_per_entry_ods() {
    let f = include_bytes!("fixtures/per_entry_libreoffice.ods");
    assert!(odf::is_encrypted(f));
    let d = odf::decrypt(f, "secret").unwrap();
    assert_eq!(d.scheme, odf::Scheme::PerEntry);
    assert!(entry(&d.bytes, "content.xml").contains("table:table"));
    assert!(!odf::is_encrypted(&d.bytes));
    assert_eq!(odf::decrypt(f, "").err(), Some(Error::WrongPassword));
}

#[test]
fn libreoffice_rc4_doc_and_xls() {
    let f = include_bytes!("fixtures/rc4_libreoffice.doc");
    assert_eq!(binary::kind(f), Some(binary::Kind::Encrypted));
    assert!(legacy::is_encrypted(f) && !office::is_encrypted_package(f));
    let d = binary::doc::to_docx(&legacy::decrypt(f, "secret").unwrap()).unwrap().bytes;
    assert!(entry(&d, "word/document.xml").contains("Hello secret world"));
    assert_eq!(legacy::decrypt(f, "Secret"), Err(Error::WrongPassword));
    let f = include_bytes!("fixtures/rc4_libreoffice.xls");
    let d = binary::xls::to_xlsx(&legacy::decrypt(f, "secret").unwrap()).unwrap().bytes;
    assert!(entry(&d, "xl/workbook.xml").contains("Hoja con espacios"));
    assert!(entry(&d, "xl/sharedStrings.xml").contains("Manzana"));
    assert_eq!(legacy::decrypt(f, "secreto"), Err(Error::WrongPassword));
    assert_eq!(legacy::decrypt_default(f), None);
    // Excel's default password: opens without being given one.
    let f = include_bytes!("fixtures/default_password_libreoffice.xls");
    let d = binary::xls::to_xlsx(&legacy::decrypt_default(f).unwrap()).unwrap().bytes;
    assert!(entry(&d, "xl/sharedStrings.xml").contains("Manzana"));
}

/// The schemes LibreOffice reads and does not write: the files the tests are made with open in
/// it, so both agree on them. Same needs as below.
#[test]
#[ignore]
fn libreoffice_opens_the_legacy_test_files() {
    use legacy::writer::{protect, Scheme};
    let dir = testdir::TempDir::new("legacy-encryption");
    std::fs::create_dir_all(&dir).unwrap();
    let doc = legacy::decrypt(include_bytes!("fixtures/rc4_libreoffice.doc"), "secret").unwrap();
    let xls = legacy::decrypt(include_bytes!("fixtures/rc4_libreoffice.xls"), "secret").unwrap();
    let (mut names, mut jobs) = (vec![], vec![]);
    for (k, scheme) in [Scheme::Xor, Scheme::Binary, Scheme::Api(128)].into_iter().enumerate() {
        for (ext, plain, filter) in [("doc", &doc, "Text"), ("xls", &xls, "Text - txt - csv (StarCalc)")] {
            let p = dir.join(format!("{k}.{ext}")).display().to_string();
            std::fs::write(&p, protect(plain, scheme, "clave").unwrap()).unwrap();
            jobs.push(format!(r#"{{"in":"{p}","out":"{p}.txt","filter":"{filter}","load":"clave"}}"#));
            names.push(p);
        }
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/lo_password.py");
    let out = std::process::Command::new("timeout")
        .args(["300", "python3", script, &dir.join("profile").display().to_string(), &format!("[{}]", jobs.join(","))])
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&out.stdout);
    for p in names {
        let text = std::fs::read_to_string(format!("{p}.txt")).unwrap_or_default();
        assert!(text.contains("Hello secret world") || text.contains("Manzana"), "{p}: {log}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// What RustyOffice writes opens in LibreOffice with the password, and not without it.
/// Needs LibreOffice with Python UNO: `cargo test -p encryption -- --ignored libreoffice`.
#[test]
#[ignore]
fn libreoffice_opens_what_we_encrypt() {
    let dir = testdir::TempDir::new("encryption");
    std::fs::create_dir_all(&dir).unwrap();
    let docx = office::decrypt(include_bytes!("fixtures/standard_libreoffice.docx"), "secret").unwrap();
    let ods = odf::decrypt(include_bytes!("fixtures/per_entry_libreoffice.ods"), "secret").unwrap().bytes;
    let odt = odf::decrypt(include_bytes!("fixtures/whole_package_libreoffice.odt"), "secret").unwrap().bytes;
    let xlsx = office::decrypt(include_bytes!("fixtures/standard_libreoffice.xlsx"), "secret").unwrap();
    // What RustyOffice's own ODF writer produces, encrypted both ways.
    let our_odt = ::odf::text::from_docx(&docx).unwrap().bytes;
    let our_ods = ::odf::sheets::from_xlsx(&xlsx).unwrap().bytes;
    let files = [
        ("e.odt", odf::encrypt(&our_odt, "clave ñ", odf::Scheme::PerEntry).unwrap(), "Text"),
        ("f.ods", odf::encrypt(&our_ods, "clave ñ", odf::Scheme::WholePackage).unwrap(), "Text - txt - csv (StarCalc)"),
        ("g.xlsx", office::encrypt(&xlsx, "clave ñ").unwrap(), "Text - txt - csv (StarCalc)"),
        ("a.docx", office::encrypt(&docx, "clave ñ").unwrap(), "Text"),
        ("b.ods", odf::encrypt(&ods, "clave ñ", odf::Scheme::PerEntry).unwrap(), "Text - txt - csv (StarCalc)"),
        ("c.odt", odf::encrypt(&odt, "clave ñ", odf::Scheme::WholePackage).unwrap(), "Text"),
        ("d.odt", odf::encrypt(&odt, "clave ñ", odf::Scheme::PerEntry).unwrap(), "Text"),
    ];
    let mut jobs = vec![];
    for (n, b, filter) in &files {
        std::fs::write(dir.join(n), b).unwrap();
        let p = dir.join(n).display().to_string();
        jobs.push(format!(r#"{{"in":"{p}","out":"{p}.txt","filter":"{filter}","load":"clave ñ"}}"#));
        jobs.push(format!(r#"{{"in":"{p}","out":"{p}.bad","filter":"{filter}","load":"wrong"}}"#));
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/lo_password.py");
    let out = std::process::Command::new("timeout")
        .args(["300", "python3", script, &dir.join("profile").display().to_string(), &format!("[{}]", jobs.join(","))])
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&out.stdout);
    for (n, _, _) in &files {
        let text = std::fs::read_to_string(dir.join(format!("{n}.txt"))).unwrap_or_default();
        assert!(text.contains("Hello secret world") || text.contains("a,b"), "{n}: {log}");
        assert!(!dir.join(format!("{n}.bad")).exists(), "{n} opened with a wrong password");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The password to modify and the recommendation RustyOffice writes are read by LibreOffice,
/// which takes them to an OpenDocument file.
#[test]
#[ignore]
fn libreoffice_reads_the_password_to_modify() {
    use encryption::modify::{self, Modify, Verifier};
    let dir = testdir::TempDir::new("modify");
    std::fs::create_dir_all(&dir).unwrap();
    let plain = Modify { recommended: true, verifier: Some(Verifier::Plain(encryption::Password::take(&mut "clave ñ".to_string()))) };
    let files: [(&str, &[u8], &str, &str); 6] = [
        ("a.docx", include_bytes!("fixtures/modify/password.docx"), "odt", "writer8"),
        ("a.odt", include_bytes!("fixtures/modify/password.odt"), "odt", "writer8"),
        ("a.xlsx", include_bytes!("fixtures/modify/password.xlsx"), "ods", "calc8"),
        ("a.ods", include_bytes!("fixtures/modify/password.ods"), "ods", "calc8"),
        ("a.pptx", include_bytes!("fixtures/modify/password.pptx"), "odp", "impress8"),
        ("a.odp", include_bytes!("fixtures/modify/password.odp"), "odp", "impress8"),
    ];
    let mut jobs = vec![];
    for (n, b, ext, filter) in &files {
        let clean = modify::write(b.to_vec(), &Modify::default()).unwrap();
        std::fs::write(dir.join(n), modify::apply(clean, &plain, None).unwrap().0).unwrap();
        let p = dir.join(n).display().to_string();
        jobs.push(format!(r#"{{"in":"{p}","out":"{p}.{ext}","filter":"{filter}","modify":true}}"#));
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/lo_password.py");
    let out = std::process::Command::new("timeout")
        .args(["300", "python3", script, &dir.join("profile").display().to_string(), &format!("[{}]", jobs.join(","))])
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&out.stdout);
    for (n, _, ext, _) in &files {
        let b = std::fs::read(dir.join(format!("{n}.{ext}"))).unwrap_or_else(|_| panic!("{n}: {log}"));
        let m = modify::read(&mut ooxml::Package::from_bytes(b).unwrap());
        assert!(m.verifier.as_ref().is_some_and(|v| v.check("clave ñ") && !v.check("clave")), "{n}: {m:?} {log}");
        // Of PowerPoint's recommendation, LibreOffice only knows «mark as final».
        assert_eq!(log.contains(&format!("{n}.{ext} True")), *n != "a.pptx", "{log}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
