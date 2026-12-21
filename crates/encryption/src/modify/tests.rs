use super::*;

const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

/// A package with a main part and, perhaps, one more.
fn ooxml(main: &str, xml: &str, other: Option<(&str, &str, &str)>) -> Vec<u8> {
    let root = "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"/>";
    let rel = |k: &str, t: &str| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/{k}\" Target=\"/{t}\"/></Relationships>");
    let mut q = Package::new(&[("[Content_Types].xml", root), ("_rels/.rels", &rel("officeDocument", main)), (main, xml)]);
    if let Some((kind, part, x)) = other {
        q.set(&parts::rels_path(main), rel(kind, part).into_bytes());
        q.set(part, x.as_bytes().to_vec());
    }
    q.write().unwrap()
}
fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap()).unwrap()
}
fn read_bytes(b: &[u8]) -> Modify {
    read(&mut Package::from_bytes(b.to_vec()).unwrap())
}
fn docx(settings: &str) -> Vec<u8> {
    ooxml("word/document.xml", &format!("<w:document xmlns:w=\"{WORD}\"/>"), Some(("settings", "word/settings.xml", &format!("<w:settings xmlns:w=\"{WORD}\">{settings}</w:settings>"))))
}
fn xlsx(extra: &str) -> Vec<u8> {
    ooxml("xl/workbook.xml", &format!("<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><fileVersion/>{extra}<workbookPr/><sheets/></workbook>"), None)
}
fn pptx() -> Vec<u8> {
    ooxml("ppt/presentation.xml", "<p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"><p:sldSz/><p:extLst><p:ext uri=\"x\"/></p:extLst></p:presentation>", None)
}
fn ods() -> Vec<u8> {
    let mut q = Package::new(&[("mimetype", "application/vnd.oasis.opendocument.spreadsheet"), ("content.xml", "<x/>"), ("META-INF/manifest.xml", "<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"/>")]);
    q.write().unwrap()
}
/// A verifier that is quick to check.
fn quick(password: &str) -> Verifier {
    let salt = vec![9u8; 16];
    Verifier::Spun { algorithm: Hash::Sha256, hash: spun(Hash::Sha256, &salt, &units(password), 10).to_vec(), salt, spin: 10, word: false }
}

#[test]
fn password_in_digits() {
    // The example of ECMA-376 part 4, 14.7.1: «Example» is 0x64CEED7E, written backwards.
    assert_eq!(&*word_digits("Example"), "7EEDCE64");
    let salt = b"0123456789abcdef".to_vec();
    let hash = spun(Hash::Sha1, &salt, &units("7EEDCE64"), 5).to_vec();
    let v = Verifier::Spun { algorithm: Hash::Sha1, salt, hash, spin: 5, word: true };
    assert!(v.check("Example") && !v.check("example") && !v.check(""));
    // Only in Word documents: for another format it is made again, if the password is known.
    let m = Modify { recommended: false, verifier: Some(v) };
    let there = |b, password| read_bytes(&apply(b, &m, password).unwrap().0).verifier.unwrap().check("Example");
    assert!(there(docx(""), None) && !there(xlsx(""), None) && there(xlsx(""), Some("Example")) && there(ods(), Some("Example")));
}

#[test]
fn new_ones_and_conversions() {
    for odf in [false, true] {
        let v = Verifier::new("clavé", odf).unwrap();
        assert!(v.check("clavé") && !v.check("clave"));
        assert!(!format!("{v:?}").contains("clav"));
    }
    let m = Modify { recommended: true, verifier: Some(quick("a")) };
    assert_eq!(m.converted(Format::Odf, None).unwrap(), Some(m.clone()));
    // Another program's hash is only made again knowing the password.
    let m = Modify { recommended: true, verifier: Some(Verifier::Short(ooxml::key::legacy("abc"))) };
    assert!(m.verifier.as_ref().unwrap().check("abc"));
    assert_eq!(m.converted(Format::Sheet, None).unwrap(), Some(m.clone()));
    assert_eq!(m.converted(Format::Text, None).unwrap(), None);
    assert!(matches!(m.converted(Format::Text, Some("abc")).unwrap(), Some(Modify { recommended: true, verifier: Some(Verifier::Spun { .. }) })));
    let m = Modify { recommended: false, verifier: Some(Verifier::Plain(Password::take(&mut "abc".to_string()))) };
    assert!(m.converted(Format::Text, None).unwrap().unwrap().verifier.unwrap().check("abc"));
}

#[test]
fn every_format_there_and_back() {
    let all = Modify { recommended: true, verifier: Some(quick("a")) };
    let files = [docx("<w:zoom w:percent=\"100\"/>"), ooxml("word/document.xml", &format!("<w:document xmlns:w=\"{WORD}\"/>"), Some(("styles", "word/styles.xml", "<x/>"))), xlsx(""), pptx(), ods()];
    for f in files {
        assert_eq!(read_bytes(&f), Modify::default());
        // Nothing to say: the same bytes.
        assert!(write(f.clone(), &Modify::default()).unwrap() == f);
        for m in [all.clone(), Modify { recommended: false, ..all.clone() }, Modify { verifier: None, recommended: true }] {
            let g = write(f.clone(), &m).unwrap();
            assert_eq!(read_bytes(&g), m);
            assert!(write(g.clone(), &m).unwrap() == g);
            let h = write(g, &Modify::default()).unwrap();
            assert_eq!(read_bytes(&h), Modify::default());
        }
    }
    // In their place in the schemas.
    let g = part(&write(docx("<w:zoom w:percent=\"100\"/>"), &all).unwrap(), "word/settings.xml");
    assert!(g.find("<w:writeProtection").unwrap() < g.find("<w:zoom").unwrap() && g.contains("w:recommended=\"1\"") && g.contains("w:cryptAlgorithmSid=\"12\""), "{g}");
    let g = part(&write(xlsx(""), &all).unwrap(), "xl/workbook.xml");
    assert!(g.find("<fileVersion").unwrap() < g.find("<fileSharing").unwrap() && g.find("<fileSharing").unwrap() < g.find("<workbookPr").unwrap(), "{g}");
    let g = part(&write(pptx(), &all).unwrap(), "ppt/presentation.xml");
    assert!(g.find("<p:sldSz").unwrap() < g.find("<p:modifyVerifier").unwrap() && g.find("<p:modifyVerifier").unwrap() < g.find("<p:extLst").unwrap(), "{g}");
}

#[test]
fn keeps_what_it_does_not_change() {
    let f = xlsx("<fileSharing userName=\"Ana\" reservationPassword=\"CC1A\"/>");
    let m = read_bytes(&f);
    assert_eq!(m, Modify { recommended: false, verifier: Some(Verifier::Short(0xCC1A)) });
    let g = part(&write(f, &Modify { recommended: true, ..m }).unwrap(), "xl/workbook.xml");
    assert!(g.contains("userName=\"Ana\"") && g.contains("reservationPassword=\"CC1A\"") && g.contains("readOnlyRecommended=\"1\""), "{g}");
}

#[test]
fn marked_as_final() {
    let mut q = Package::from_bytes(docx("")).unwrap();
    q.set("docProps/custom.xml", b"<Properties xmlns:vt=\"v\"><property name=\"_MarkAsFinal\"><vt:bool>true</vt:bool></property></Properties>".to_vec());
    let f = q.write().unwrap();
    assert!(read_bytes(&f).recommended);
    let g = write(f, &Modify::default()).unwrap();
    assert!(!read_bytes(&g).recommended && part(&g, "docProps/custom.xml").contains("<vt:bool>false</vt:bool>"));
}

#[test]
fn work_and_sizes_are_bounded() {
    let with = |spin: &str, hash: &str| read_bytes(&docx(&format!("<w:writeProtection w:cryptAlgorithmSid=\"4\" w:cryptSpinCount=\"{spin}\" w:hash=\"{hash}\" w:salt=\"AAAA\"/>"))).verifier;
    let hash = base64_encode(&[1; 20]);
    assert!(matches!(with("10000000", &hash), Some(Verifier::Spun { .. })));
    for (spin, h) in [("10000001", &hash[..]), ("-1", &hash), ("99999999999999999999", &hash), ("1", "AAAA"), ("1", "*")] {
        let v = with(spin, h);
        assert_eq!(v, Some(Verifier::Unknown), "{spin} {h}");
        assert!(!v.unwrap().check("x"));
    }
    // Without a hash there is no password, only the recommendation.
    assert_eq!(read_bytes(&docx("<w:writeProtection w:recommended=\"true\"/>")), Modify { recommended: true, verifier: None });
    let s = |n: &str| format!("<c:config-item-set c:name=\"ModifyPasswordInfo\"><c:config-item c:name=\"algorithm-name\">PBKDF2</c:config-item><c:config-item c:name=\"salt\">AAAA</c:config-item><c:config-item c:name=\"iteration-count\">{n}</c:config-item><c:config-item c:name=\"hash\">{}</c:config-item></c:config-item-set>", base64_encode(&[1; 16]));
    let long = s("1000").replace(&base64_encode(&[1; 16]), &base64_encode(&[1; 20]));
    assert_eq!(read_settings(&long).verifier, Some(Verifier::Unknown));
    assert!(matches!(read_settings(&s("1000")).verifier, Some(Verifier::Pbkdf2 { .. })));
    for n in ["0", "10000001", "x"] {
        assert_eq!(read_settings(&s(n)).verifier, Some(Verifier::Unknown));
    }
    for i in 0..s("1").len() {
        read_settings(&s("1")[..i]);
    }
    assert_eq!(read_settings("<c:config-item c:name=\"ModifyPasswordHash\">4660</c:config-item>").verifier, Some(Verifier::Short(0x1234)));
}

/// Files LibreOffice 26.8 wrote with «clave» (`.xls`: the hash 0x1234).
#[test]
fn from_libreoffice() {
    macro_rules! file {
        ($n:literal) => {
            read_bytes(include_bytes!(concat!("../../tests/fixtures/modify/", $n)))
        };
    }
    for (n, m) in [("odt", file!("password.odt")), ("ods", file!("password.ods")), ("odp", file!("password.odp")), ("odg", file!("password.odg")), ("docx", file!("password.docx")), ("xlsx", file!("password.xlsx")), ("pptx", file!("password.pptx"))] {
        assert!(!m.recommended, "{n}");
        let v = m.verifier.expect(n);
        assert!(v.check("clave") && !v.check("Clave"), "{n}");
    }
    let m = file!("recommended.odt");
    assert!(m.recommended && m.verifier.is_some());
    assert_eq!(Modify::from_legacy(include_bytes!("../../tests/fixtures/modify/password.xls")), Modify { recommended: false, verifier: Some(Verifier::Short(0x1234)) });
}
