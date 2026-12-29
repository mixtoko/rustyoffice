use super::*;
use crate::dictionaries::{user_dirs_in, user_root_for, System};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Write;
use std::sync::atomic::AtomicBool;

/// A temporary folder of its own for each test.
fn folder(n: &str) -> PathBuf {
    // Removed when the test process exits.
    let d = testdir::shared().join(format!("dictionaries-{n}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

const AFF: &str = "SET UTF-8\nTRY aeiou\n";
const DIC: &str = "3\ncasa\nperro\ngato\n";
const HYPH: &str = "UTF-8\n1ta\n1pa\n";
const DAT: &str = "UTF-8\ncasa|1\n(sust.)|hogar|vivienda\nperro|1\n-|can\n";

fn file(kind: Kind, src: &str, dst: &str, b: &[u8]) -> CatalogFile {
    CatalogFile { kind, src: src.into(), dst: dst.into(), size: b.len() as u64, sha256: Sha256::digest(b).into() }
}
/// A catalog with one language, and the "server" that has its files: no network.
fn fake() -> (Catalog, HashMap<String, Vec<u8>>) {
    let files: Vec<(Kind, &str, &str, &[u8])> = vec![
        (Kind::Spelling, "dictionaries/qx.aff", "qx_QX.aff", AFF.as_bytes()),
        (Kind::Spelling, "dictionaries/qx.dic", "qx_QX.dic", DIC.as_bytes()),
        (Kind::Hyphenation, "hyph_qx.dic", "hyph_qx.dic", HYPH.as_bytes()),
        (Kind::Thesaurus, "thes_qx.dat", "th_qx_QX.dat", DAT.as_bytes()),
        (Kind::Document, "README.txt", "README.txt", b"GPL"),
    ];
    let p = Package { code: "qx_QX".into(), folder: "qx".into(), licences: ["GPL".into(), "LGPL".into(), "MPL".into()], files: files.iter().map(|f| file(f.0, f.1, f.2, f.3)).collect() };
    let c = Catalog { commit: "0".repeat(40), packages: vec![p] };
    let server = files.iter().map(|f| (c.url(&c.packages[0], &file(f.0, f.1, f.2, f.3)), f.3.to_vec())).collect();
    (c, server)
}

#[test]
fn real_catalog_is_complete() {
    let c = catalog();
    assert_eq!(c.commit.len(), 40);
    assert!(c.packages.len() >= 30, "{}", c.packages.len());
    for p in &c.packages {
        // Every language can spell, says its licences and stays within the size limits.
        assert!(p.files.iter().any(|f| f.dst.ends_with(".aff")) && p.files.iter().any(|f| f.dst.ends_with(".dic")), "{}", p.code);
        assert!(!p.licences[0].is_empty(), "{}", p.code);
        assert!(p.size() < 200 << 20, "{}", p.code);
        assert!(!p.has(Kind::Hyphenation) || !p.licences[1].is_empty(), "{}", p.code);
        assert!(!p.has(Kind::Thesaurus) || !p.licences[2].is_empty(), "{}", p.code);
        for f in &p.files {
            let u = c.url(p, f);
            assert!(u.starts_with("https://raw.githubusercontent.com/LibreOffice/dictionaries/"), "{u}");
            assert!(!u.contains(".."), "{u}");
        }
    }
    let es = c.package("es_ES").unwrap();
    assert!(es.has(Kind::Spelling) && es.has(Kind::Hyphenation) && es.has(Kind::Thesaurus));
    assert!(es.licences[0].contains("MPL"));
    // Broken catalogs are refused.
    assert!(parse_catalog("commit\t123\n").is_err());
    assert!(parse_catalog(&format!("commit\t{}\npackage\t../x\tes\ta\tb\tc\n", "0".repeat(40))).is_err());
    assert!(parse_catalog(&format!("commit\t{}\npackage\tes\tes\ta\tb\tc\nfile\tspell\tes.aff\t../es.aff\t1\t{}\n", "0".repeat(40), "0".repeat(64))).is_err());
}

#[test]
fn installs_from_a_fake_server_and_removes() {
    let root = folder("instalar");
    let (c, server) = fake();
    let asked = RefCell::new(vec![]);
    let fetch = |u: &str, max: u64| -> Result<Vec<u8>, String> {
        asked.borrow_mut().push((u.to_string(), max));
        server.get(u).cloned().ok_or_else(|| "404".to_string())
    };
    let steps = RefCell::new(vec![]);
    let dest = install(&c, &c.packages[0], &root, &fetch, &|a, b| steps.borrow_mut().push((a, b))).unwrap();
    assert_eq!(dest, root.join("qx_QX"));
    // Each file asked for once, with its own size as the limit.
    assert_eq!(asked.borrow().len(), 5);
    assert!(asked.borrow().iter().all(|(u, max)| server[u].len() as u64 == *max));
    assert_eq!(steps.borrow().last(), Some(&(c.packages[0].size(), c.packages[0].size())));
    for n in ["qx_QX.aff", "qx_QX.dic", "hyph_qx.dic", "th_qx_QX.dat", "th_qx_QX.idx", "README.txt"] {
        assert!(dest.join(n).is_file(), "{n}");
    }
    // What is installed is found and works: spelling, hyphenation and synonyms.
    assert_eq!(user_dirs_in(&root), [dest.clone()]);
    let d = crate::Dictionary::from_files(&dest.join("qx_QX.aff"), &dest.join("qx_QX.dic")).unwrap();
    assert!(d.is_correct("perro") && !d.is_correct("pero"));
    let t = crate::thesaurus::Thesaurus::open(&dest.join("th_qx_QX.idx"), &dest.join("th_qx_QX.dat")).unwrap();
    assert_eq!(t.lookup("perro")[0].synonyms, ["can"]);
    let dirs = user_dirs_in(&root);
    assert_eq!(crate::find_in(&dirs, "qx-QX"), Some((dest.join("qx_QX.aff"), dest.join("qx_QX.dic"))));
    assert_eq!(crate::dictionaries::find_in(&dirs, "hyph_", "qx", ".dic"), [dest.join("hyph_qx.dic")]);
    let l = installed_in(&dirs, Some(&root), &[]);
    assert_eq!(l, [Installed { code: "qx_QX".into(), spelling: Some(Origin::User("qx_QX".into())), hyphenation: Some(Origin::User("qx_QX".into())), thesaurus: Some(Origin::User("qx_QX".into())) }]);
    // Installing again replaces it whole; nothing temporary is left behind.
    install(&c, &c.packages[0], &root, &fetch, &|_, _| {}).unwrap();
    let left: Vec<String> = std::fs::read_dir(&root).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(left, ["qx_QX"]);
    remove(&root, "qx_QX").unwrap();
    assert!(!dest.exists());
    assert!(remove(&root, "../etc").is_err() && remove(&root, "").is_err());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn refuses_changed_or_failed_downloads() {
    let root = folder("rechazar");
    let (c, server) = fake();
    // One byte changed: the hash does not match and nothing is installed.
    let tampered = |u: &str, _: u64| -> Result<Vec<u8>, String> {
        let mut b = server[u].clone();
        if u.ends_with(".dic") && !u.contains("hyph") {
            b[2] = b'X';
        }
        Ok(b)
    };
    let e = install(&c, &c.packages[0], &root, &tampered, &|_, _| {}).unwrap_err();
    assert!(e.contains("no coincide"), "{e}");
    // Without network: the error says so and nothing is left.
    let offline = |_: &str, _: u64| -> Result<Vec<u8>, String> { Err("sin conexión".into()) };
    assert_eq!(install(&c, &c.packages[0], &root, &offline, &|_, _| {}).unwrap_err(), "sin conexión");
    // A file the catalog says is valid but is not (a word list without its count).
    let mut bad = c.packages[0].clone();
    let junk = b"casa\nperro\n";
    bad.files[1] = file(Kind::Spelling, "dictionaries/qx.dic", "qx_QX.dic", junk);
    let mut server2 = server.clone();
    server2.insert(c.url(&bad, &bad.files[1]), junk.to_vec());
    let e = install(&c, &bad, &root, &|u, _| Ok(server2[u].clone()), &|_, _| {}).unwrap_err();
    assert!(e.contains("no es un archivo de diccionario"), "{e}");
    assert_eq!(std::fs::read_dir(&root).map(|l| l.count()).unwrap_or(0), 0);
    std::fs::remove_dir_all(&root).unwrap();
}

fn oxt(path: &Path, entries: &[(&str, &[u8])]) {
    let f = std::fs::File::create(path).unwrap();
    let mut w = zip::ZipWriter::new(f);
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (n, b) in entries {
        w.start_file(*n, o).unwrap();
        w.write_all(b).unwrap();
    }
    w.finish().unwrap();
}

#[test]
fn installs_a_libreoffice_extension_taking_only_dictionaries() {
    let d = folder("oxt");
    let root = d.join("dictionaries");
    let file = d.join("qx.oxt");
    oxt(
        &file,
        &[
            ("META-INF/manifest.xml", b"<manifest/>"),
            ("description.xml", b"<description/>"),
            ("dictionaries/qx_QX.aff", AFF.as_bytes()),
            ("dictionaries/qx_QX.dic", DIC.as_bytes()),
            ("dictionaries/qx_QY.aff", AFF.as_bytes()),
            ("dictionaries/qx_QY.dic", DIC.as_bytes()),
            ("hyph_qx_QX.dic", HYPH.as_bytes()),
            ("th_qx_QX_v2.dat", DAT.as_bytes()),
            ("th_qx_QX_v2.idx", b"stale index"),
            ("pythonpath/lightproof_qx.py", b"import os"),
            ("../../escape.sh", b"rm -rf"),
            ("README_qx.txt", b"licence"),
        ],
    );
    let dest = install_oxt(&file, &root).unwrap();
    assert_eq!(dest, root.join("qx_QX"));
    let mut names: Vec<String> = std::fs::read_dir(&dest).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names, ["README_qx.txt", "hyph_qx_QX.dic", "qx_QX.aff", "qx_QX.dic", "qx_QY.aff", "qx_QY.dic", "th_qx_QX_v2.dat", "th_qx_QX_v2.idx"]);
    // The index is rebuilt from the data, not taken from the archive.
    assert_ne!(std::fs::read(dest.join("th_qx_QX_v2.idx")).unwrap(), b"stale index");
    assert!(!d.join("escape.sh").exists());
    // Not an archive, or an archive without dictionaries.
    std::fs::write(d.join("x.oxt"), b"not a zip").unwrap();
    assert!(install_oxt(&d.join("x.oxt"), &root).is_err());
    oxt(&d.join("y.oxt"), &[("description.xml", b"<d/>"), ("pythonpath/a.py", b"x")]);
    assert!(install_oxt(&d.join("y.oxt"), &root).unwrap_err().contains("no contiene"));
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn lists_what_each_language_has() {
    let d = folder("lista");
    let (sys, user) = (d.join("sistema"), d.join("usuario"));
    let mine = user.join("es_ES");
    for x in [&sys, &mine] {
        std::fs::create_dir_all(x).unwrap();
    }
    std::fs::write(sys.join("en_US.aff"), AFF).unwrap();
    std::fs::write(sys.join("en_US.dic"), DIC).unwrap();
    std::fs::write(sys.join("hyph_en_US.dic"), HYPH).unwrap();
    std::fs::write(sys.join("hyph_es.dic"), HYPH).unwrap();
    std::fs::write(mine.join("th_es_v2.idx"), "UTF-8\n0\n").unwrap();
    let folders = vec![mine.clone(), sys.clone()];
    let l = installed_in(&folders, Some(&user), &["es-ES".to_string(), "fr-FR".to_string()]);
    let get = |c: &str| l.iter().find(|x| x.code == c).cloned().unwrap();
    // `hyph_es` alone does not make a language of its own: it serves `es_ES`.
    assert_eq!(l.iter().map(|x| x.code.as_str()).collect::<Vec<_>>(), ["en_US", "es_ES", "fr_FR"]);
    assert_eq!(get("en_US").spelling, Some(Origin::Files(sys.clone())));
    assert_eq!(get("en_US").thesaurus, None);
    // The system checks Spanish; hyphenation from the machine's files, synonyms the user's.
    assert_eq!(get("es_ES").spelling, Some(Origin::System));
    assert_eq!(get("es_ES").hyphenation, Some(Origin::Files(sys.clone())));
    assert_eq!(get("es_ES").thesaurus, Some(Origin::User("es_ES".into())));
    assert_eq!(get("fr_FR"), Installed { code: "fr_FR".into(), spelling: Some(Origin::System), hyphenation: None, thesaurus: None });
    std::fs::remove_dir_all(&d).unwrap();
}

fn env(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
    let m: HashMap<String, OsString> = vars.iter().map(|(k, v)| (k.to_string(), OsString::from(v))).collect();
    move |k| m.get(k).cloned()
}

#[cfg(unix)]
#[test]
fn user_folder_on_linux_and_macos() {
    let e = env(&[("HOME", "/home/ana"), ("XDG_DATA_HOME", "/datos")]);
    assert_eq!(user_root_for(System::Unix, &e), Some(PathBuf::from("/datos/rustyoffice/dictionaries")));
    let e = env(&[("HOME", "/home/ana"), ("XDG_DATA_HOME", "relativa")]);
    assert_eq!(user_root_for(System::Unix, &e), Some(PathBuf::from("/home/ana/.local/share/rustyoffice/dictionaries")));
    assert_eq!(user_root_for(System::MacOs, &e), Some(PathBuf::from("/home/ana/Library/Application Support/rustyoffice/dictionaries")));
    assert_eq!(user_root_for(System::Unix, &env(&[])), None);
    assert_eq!(user_root_for(System::MacOs, &env(&[("HOME", "")])), None);
}

#[cfg(windows)]
#[test]
fn user_folder_on_windows() {
    let e = env(&[("LOCALAPPDATA", r"C:\Users\ana\AppData\Local"), ("APPDATA", r"C:\Users\ana\AppData\Roaming")]);
    assert_eq!(user_root_for(System::Windows, &e), Some(PathBuf::from(r"C:\Users\ana\AppData\Local\rustyoffice\dictionaries")));
    let e = env(&[("APPDATA", r"C:\Users\ana\AppData\Roaming")]);
    assert_eq!(user_root_for(System::Windows, &e), Some(PathBuf::from(r"C:\Users\ana\AppData\Roaming\rustyoffice\dictionaries")));
    assert_eq!(user_root_for(System::Windows, &env(&[("LOCALAPPDATA", "relativa")])), None);
}

#[test]
fn user_folder_here_and_its_languages() {
    // Whatever the system, the folder ends in rustyoffice/dictionaries.
    if let Some(r) = user_root_for(System::current(), &|k| std::env::var_os(k)) {
        assert!(r.ends_with(Path::new("rustyoffice").join("dictionaries")), "{r:?}");
    }
    let root = folder("subcarpetas");
    for n in ["es_ES", "ca-valencia", ".partial-xx", "no valid", "en_US"] {
        std::fs::create_dir_all(root.join(n)).unwrap();
    }
    std::fs::write(root.join("de_DE"), "a file, not a folder").unwrap();
    assert_eq!(user_dirs_in(&root), ["ca-valencia", "en_US", "es_ES"].map(|n| root.join(n)));
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn windows_device_names_are_never_written() {
    for n in ["COM1.dic", "lpt1.aff", "AUX.dic", "nul.aff", "con", "Prn.txt", "COM0.dic", "com9"] {
        assert!(!plain_file(n) && classify(n).is_none(), "{n}");
    }
    for n in ["com1", "LPT9", "aux", "NUL"] {
        assert!(!plain_code(n), "{n}");
    }
    // Names that only start like a device are fine.
    assert!(plain_file("COM10.dic") && plain_file("console.dic") && plain_code("comX") && plain_code("es_ES"));
    let d = folder("dispositivos");
    let root = d.join("dictionaries");
    oxt(&d.join("d.oxt"), &[("COM1.aff", AFF.as_bytes()), ("COM1.dic", DIC.as_bytes()), ("dictionaries/nul.dic", DIC.as_bytes()), ("hyph_com1.dic", HYPH.as_bytes())]);
    // The device pair is skipped; the language cannot be named after one either.
    assert!(install_oxt(&d.join("d.oxt"), &root).is_err());
    assert!(remove(&root, "com1").is_err());
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn downloads_only_over_https_and_can_be_cancelled() {
    // Refused before anything runs: no network in tests.
    for u in ["http://example.com/a.dic", "file:///etc/passwd", "https://a b", "-K/etc/x"] {
        assert_eq!(curl(u, 10).unwrap_err(), "dirección no válida", "{u}");
        assert_eq!(curl_sent(u, &["x"], 10, &AtomicBool::new(false), &|_| ()).unwrap_err(), "dirección no válida".into(), "{u}");
        assert_eq!(curl_direct(u, 10, 1, &AtomicBool::new(false)).unwrap_err(), "dirección no válida".into(), "{u}");
    }
    let cancel = AtomicBool::new(true);
    assert_eq!(curl_cancellable("https://example.invalid/x.dic", 10, &cancel).unwrap_err(), CANCELLED);
}

#[test]
fn recovers_from_interrupted_installs() {
    let root = folder("recuperar");
    // Cut between moving the old copy aside and putting the new one in place.
    std::fs::create_dir_all(root.join(".old-qx_QX-99")).unwrap();
    std::fs::write(root.join(".old-qx_QX-99/qx_QX.dic"), DIC).unwrap();
    // A replaced copy that was not deleted, and a half-written one.
    std::fs::create_dir_all(root.join("es_ES")).unwrap();
    std::fs::create_dir_all(root.join(".old-es_ES-98/x")).unwrap();
    std::fs::create_dir_all(root.join(".partial-fr_FR-97")).unwrap();
    recover(&root);
    let mut left: Vec<String> = std::fs::read_dir(&root).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    assert_eq!(left, ["es_ES", "qx_QX"]);
    assert!(root.join("qx_QX/qx_QX.dic").is_file());
    // A stale aside copy with this very process number does not stop a reinstall.
    std::fs::create_dir_all(root.join(format!(".old-qx_QX-{}/stale", std::process::id()))).unwrap();
    let (c, server) = fake();
    install(&c, &c.packages[0], &root, &|u, _| Ok(server[u].clone()), &|_, _| {}).unwrap();
    assert!(root.join("qx_QX/th_qx_QX.idx").is_file());
    let mut left: Vec<String> = std::fs::read_dir(&root).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    assert_eq!(left, ["es_ES", "qx_QX"]);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn where_a_download_may_be_sent() {
    let ours = ["release-assets.example.com", "objects.example.com"];
    for u in ["https://release-assets.example.com/a/b?c=d%2F&e=f;g", "https://objects.example.com/"] {
        assert!(is_of(u, &ours), "{u}");
    }
    for u in [
        "",
        "http://objects.example.com/a",
        "HTTPS://objects.example.com/a",
        "https://objects.example.com",
        "https://objects.example.com.evil.example/a",
        "https://evil-objects.example.com/a",
        "https://objects.example.com@evil.example/a",
        "https://user@objects.example.com/a",
        "https://objects.example.com:8443/a",
        "https://evil.example?https://objects.example.com/a",
        "https://evil.example#objects.example.com/a",
        "https://evil.example\\objects.example.com/a",
        "https://objects.example.com/a\nb",
        "https://objects.example.com/a b",
        "file:///etc/passwd",
    ] {
        assert!(!is_of(u, &ours), "{u:?}");
    }
}

#[test]
fn what_the_server_answered() {
    for (s, w) in [("curl: (22) The requested URL returned error: 403\n", Why::Busy), ("curl: (22) The requested URL returned error: 429", Why::Busy), ("curl: (22) The requested URL returned error: 404", Why::Missing), ("curl: (22) The requested URL returned error: 500", Why::Other), ("", Why::Other), ("403", Why::Other)] {
        assert_eq!(refused(s), w, "{s}");
    }
}
