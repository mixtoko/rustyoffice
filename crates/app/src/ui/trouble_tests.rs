//! What is seen of each file that does not open, and what its buttons do. None of the tests opens a program.
use super::tests::Bench;
use super::trouble::{is_bundle, of, Op};
use super::*;

/// Opens it and gives what is said, with the buttons there are.
fn seen(b: &mut Bench, p: &Path) -> (String, Vec<Action>) {
    b.app.open(p.to_path_buf());
    b.wait();
    b.paint();
    let t = match b.app.view() {
        Some(View::Error(t) | View::Foreign(t)) => t.clone(),
        _ => String::new(),
    };
    let v: Vec<Action> = b.app.trouble_buttons().into_iter().map(|x| x.1).filter(|a| *a != Action::Libreoffice).collect();
    // What there is can be pressed.
    assert!(v.iter().all(|a| b.app.areas.iter().any(|x| x.1 == *a)), "{p:?}");
    (t, v)
}
fn text(lines: usize) -> Vec<u8> {
    let t: String = (0..lines).map(|i| format!("<w:p><w:r><w:t>Line {i} of the text, {}</w:t></w:r></w:p>", i * 7919 % 1009)).collect();
    docx(&t)
}
fn docx(body: &str) -> Vec<u8> {
    let mut q = ooxml::Package::from_bytes(crate::formats::blank(odf::Kind::Text).unwrap()).unwrap();
    q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}</w:body></w:document>").into_bytes());
    q.write().unwrap()
}
const OTHER: Action = Action::Open;
const FOLDER: Action = Action::Trouble(Op::Folder);
const SALVAGE: Action = Action::Trouble(Op::Salvage);
const BESIDE: Action = Action::Trouble(Op::Beside);

#[test]
fn each_one_says_what_happens() {
    let d = testdir::TempDir::new("trouble-says");
    let mut b = Bench::new();
    let zeros = vec![0; 9000];
    let whole = text(300);
    for (name, data, says) in [
        ("empty.pdf", &b""[..], "está vacío"),
        ("zeros.docx", &zeros, "solo hay ceros"),
        ("a.pages", b"PK\x03\x04", "Pages"),
        ("a.numbers", b"PK\x03\x04", "Numbers"),
        ("a.key", b"PK\x03\x04", "Keynote"),
        ("a.one", b"\x01\x02", "OneNote"),
        ("a.pub", &binary::CFB_MAGIC, "Publisher"),
        ("a.mdb", b"\0\x01\0\0Standard Jet DB\0", "Access"),
        ("a.wpd", b"\xffWPC\x10", "WordPerfect"),
        ("a.gdoc", b"{\"url\": \"x\"}", "Google"),
        // Known by what they have.
        ("video.docx", b"\0\0\0\x18ftypmp42\0\0", "vídeo"),
        ("database.docx", b"\0\x01\0\0Standard ACE DB\0", "Access"),
        ("rar.docx", b"Rar!\x1a\x07\x01\0", "comprimido"),
        ("program.docx", b"MZ\x90\0\x03\0", "programa"),
        ("junk.docx", b"\x01\x02\x03\x04", "No se reconoce"),
        ("junk.zzz", b"\x01\x02\x03\x04", "No se reconoce"),
        ("old.doc", &[&binary::CFB_MAGIC[..], &[1; 600]].concat(), "dañado"),
        ("cut.docx", &whole[..200], "cortado"),
        ("cut.pdf", b"%PDF-1.7\n1 0 obj\n", "dañado"),
        ("cut.png", b"\x89PNG\r\n\x1a\n\0\0", "dañado"),
        ("picture.docx", b"\x89PNG\r\n\x1a\n\0\0", "dañado"),
    ] {
        let p = d.join(name);
        std::fs::write(&p, data).unwrap();
        let (t, v) = seen(&mut b, &p);
        assert!(t.contains(says), "{name}: {t:?}");
        assert_eq!(v, [OTHER, FOLDER], "{name}");
        // Nobody needs to know what a package or a catalogue is.
        assert!(!["content.xml", "catálogo", "ZIP", "OLE", "Corrupt"].iter().any(|x| t.contains(x)), "{name}: {t}");
    }
    let p = d.join("folder.docx");
    std::fs::create_dir(&p).unwrap();
    assert!(seen(&mut b, &p).0.contains("carpeta"));
    let gone = seen(&mut b, &d.join("gone.docx"));
    assert!(gone.0.contains("ya no está en su sitio") && gone.1 == [OTHER, FOLDER]);
    let far = seen(&mut b, &d.join("no-folder/gone.docx"));
    assert!(far.0.contains("La carpeta") && far.1 == [OTHER]);
}
#[cfg(unix)]
#[test]
fn without_permission_or_too_large() {
    use std::os::unix::fs::PermissionsExt;
    let d = testdir::TempDir::new("trouble-permission");
    let p = d.join("a.docx");
    std::fs::write(&p, text(1)).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0)).unwrap();
    // Root reads everything.
    if std::fs::read(&p).is_err() {
        assert!(seen(&mut Bench::new(), &p).0.contains("permiso"));
    }
    let p = d.join("large.docx");
    let f = std::fs::File::create(&p).unwrap();
    std::os::unix::fs::FileExt::write_at(&f, &text(1), 0).unwrap();
    f.set_len(3 << 30).unwrap();
    let t = of(&p, "x");
    assert!(t.text.contains("3,0 GB") || t.text.contains("3.0 GB"), "{t:?}");
    assert!(!t.salvage);
}
/// The mark that Office leaves next to an open document takes to it.
#[test]
fn the_mark_of_an_open_document() {
    let d = testdir::TempDir::new("trouble-mark");
    let mut b = Bench::new();
    let mark = d.join("~$forme.docx");
    std::fs::write(&mark, b"\x03Ana").unwrap();
    assert_eq!(seen(&mut b, &mark).1, [OTHER, FOLDER]);
    std::fs::write(d.join("informe.docx"), text(2)).unwrap();
    let (t, v) = seen(&mut b, &mark);
    assert!(t.contains("«informe.docx»") && v == [BESIDE, OTHER, FOLDER], "{t} {v:?}");
    b.action(BESIDE);
    b.wait();
    assert!(matches!(b.app.view(), Some(View::Word(_))) && b.app.tabs[b.app.current].path == d.join("informe.docx"));
    // With two that could be, none is said.
    std::fs::write(d.join("conforme.docx"), text(2)).unwrap();
    std::fs::write(d.join("deforme.docx"), text(2)).unwrap();
    assert_eq!(of(&mark, "").beside, None);
    // LibreOffice says it whole.
    let lock = d.join(".~lock.conforme.docx#");
    std::fs::write(&lock, b",ana,pc,1;").unwrap();
    assert_eq!(of(&lock, "").beside, Some(d.join("conforme.docx")));
}
/// One that is damaged in the middle: it is recovered only on asking, and never written over.
#[test]
fn what_is_left_is_recovered() {
    let d = testdir::TempDir::new("trouble-salvage");
    let mut b = Bench::new();
    let lines: String = (0..300).map(|i| format!("<w:p><w:r><w:t>Line {i}.</w:t></w:r></w:p>")).collect();
    let p = d.join("a.docx");
    // The last tag is cut, and the package is right.
    let cut = |body: &str| {
        let mut q = ooxml::Package::from_bytes(docx("")).unwrap();
        q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}<w:p><w:r").into_bytes());
        q.write().unwrap()
    };
    let bad = cut(&lines);
    std::fs::write(&p, &bad).unwrap();
    let (t, v) = seen(&mut b, &p);
    assert!(t.contains("se puede leer una parte") && v == [SALVAGE, OTHER, FOLDER], "{t} {v:?}");
    b.action(SALVAGE);
    b.wait();
    b.paint();
    assert!(matches!(b.app.view(), Some(View::Word(_))) && b.app.tabs.len() == 1 && b.app.trouble_buttons().is_empty());
    assert!(b.app.tabs[0].warnings.iter().any(|w| w == crate::formats::DAMAGED));
    assert!(matches!(b.app.save(After::Nothing), Some(WindowCommand::SaveAs { .. })));
    assert_eq!(std::fs::read(&p).unwrap(), bad);
    // Closed and opened again, it is asked again.
    b.app.prompt = None;
    b.app.close(0);
    assert_eq!(seen(&mut b, &p).1[0], SALVAGE);
    // With nothing in what is left, it is not offered.
    std::fs::write(&p, cut("<w:p></w:p>")).unwrap();
    assert_eq!(seen(&mut b, &p).1, [OTHER, FOLDER]);
}
/// The text of an ODT is damaged, and the rest is right: it does not open as if it were blank.
#[test]
fn a_damaged_odt_is_not_a_blank_one() {
    let d = testdir::TempDir::new("trouble-odt");
    let p = d.join("a.odt");
    let mut b = odf::text::from_docx(&text(300)).unwrap().bytes;
    let name = memchr::memmem::find(&b, b"content.xml").unwrap();
    b[name + 11 + 900..].iter_mut().take(8).for_each(|c| *c ^= 0x5A);
    std::fs::write(&p, &b).unwrap();
    let mut x = Bench::new();
    assert!(seen(&mut x, &p).0.contains("dañado"));
    x.app.save(After::Nothing);
    assert_eq!(std::fs::read(&p).unwrap(), b);
}
/// Opened as what it is, it says so, and it is not written under a name of another kind.
#[test]
fn another_kind_is_opened_and_not_written_over() {
    let d = testdir::TempDir::new("trouble-kind");
    let mut b = Bench::new();
    let p = d.join("a.docx");
    let x = crate::formats::blank(odf::Kind::Sheet).unwrap();
    std::fs::write(&p, &x).unwrap();
    assert_eq!(seen(&mut b, &p), (String::new(), vec![]));
    assert!(matches!(b.app.view(), Some(View::Sheet(_))));
    b.key(Key::Char('7'), false);
    b.key(Key::Enter, false);
    let o = b.app.save(After::Nothing);
    assert!(matches!(&o, Some(WindowCommand::SaveAs { name, .. }) if name == "a.xlsx"), "{o:?}");
    assert_eq!(std::fs::read(&p).unwrap(), x);
}
/// Without a mouse, and for who listens to it.
#[test]
fn its_buttons_with_the_keyboard() {
    let d = testdir::TempDir::new("trouble-keys");
    let mut b = Bench::new();
    let p = d.join("~$forme.docx");
    std::fs::write(&p, b"\x03Ana").unwrap();
    std::fs::write(d.join("informe.docx"), text(1)).unwrap();
    seen(&mut b, &p);
    let at = |b: &Bench| b.app.trouble_buttons().into_iter().map(|x| x.1).find(|a| b.app.trouble_has(*a));
    assert_eq!(at(&b), Some(BESIDE));
    for (k, a) in [(Key::Tab, OTHER), (Key::Right, FOLDER), (Key::Tab, BESIDE), (Key::Left, FOLDER), (Key::Home, BESIDE), (Key::End, FOLDER), (Key::Up, OTHER), (Key::Up, BESIDE)] {
        b.key(k, false);
        assert_eq!(at(&b), Some(a), "{k:?}");
    }
    b.key(Key::Enter, false);
    b.wait();
    assert!(matches!(b.app.view(), Some(View::Word(_))));
    assert_eq!(at(&b), None);
}
/// None of them takes long to say what it is, nor breaks anything.
#[test]
fn a_hostile_one_is_soon_known() {
    let d = testdir::TempDir::new("trouble-hostile");
    let t = testdir::CpuTimer::start();
    let good = text(400);
    let mut b: Vec<Vec<u8>> = vec![b"PK\x03\x04".repeat(1 << 20), [&good[..], &b"PK\x05\x06".repeat(1 << 16)].concat()];
    b.extend((0..40).map(|i| {
        let mut x = good.clone();
        let at = x.len() * i / 40;
        x[at..].iter_mut().take(8).for_each(|c| *c ^= 0x5A);
        x
    }));
    for x in b {
        let p = d.join("a.docx");
        std::fs::write(&p, &x).unwrap();
        assert!(!of(&p, "x").text.is_empty());
    }
    assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
}
#[test]
fn a_program_of_a_mac_is_not_a_folder_to_open() {
    assert!(is_bundle(Path::new("/x/Report.app")) && !is_bundle(Path::new("/x/Reports")));
}
