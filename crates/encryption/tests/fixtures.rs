//! Files written by other programs: LibreOffice 26.8 (Standard OOXML encryption, whole-package
//! and per-entry ODF) and msoffcrypto-tool (Agile, as Office writes it).
use encryption::{odf, office, Error};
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

/// What RustyOffice writes opens in LibreOffice with the password, and not without it.
/// Needs LibreOffice with Python UNO: `cargo test -p encryption -- --ignored libreoffice`.
#[test]
#[ignore]
fn libreoffice_opens_what_we_encrypt() {
    let dir = std::env::temp_dir().join(format!("rustyoffice-encryption-{}", std::process::id()));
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
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../herramientas/lo_password.py");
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
