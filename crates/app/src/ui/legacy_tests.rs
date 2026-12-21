//! Legacy .xls, .doc and .ppt: opened through translation, saved only in the modern format.
use super::tests::Bench;
use super::*;

const XLS: &[u8] = include_bytes!("../../../binary/tests/fixtures/mixed.xls");
const DOC: &[u8] = include_bytes!("../../../binary/tests/fixtures/mixed.doc");
const PPT: &[u8] = include_bytes!("../../../binary/tests/fixtures/mixed.ppt");

fn folder(n: &str) -> PathBuf {
    let d = testdir::shared_file(&format!("legacy-{n}"));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Opens `data` saved as `name` and waits until it is read.
fn open(d: &Path, name: &str, data: &[u8]) -> (Bench, PathBuf) {
    let p = d.join(name);
    std::fs::write(&p, data).unwrap();
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    (b, p)
}

/// Save goes through Save as, with the modern extension proposed; then saves there.
fn save_as_modern(b: &mut Bench, original: &Path, expected: &str) -> PathBuf {
    let id = b.app.tabs[0].id;
    let Some(WindowCommand::SaveAs { name, .. }) = b.action(Action::Save) else { panic!("{:?}", b.app.tabs[0].note) };
    assert_eq!(name, expected);
    // Typing the old extension does not write the old format.
    let target = original.with_file_name(format!("copia.{}", original.extension().unwrap().to_string_lossy()));
    b.app.handle_event(Event::Save(id, Some(target.clone())));
    assert!(!target.exists());
    let new = PathBuf::from(format!("{}.{}", target.display(), expected.rsplit('.').next().unwrap()));
    assert_eq!(b.app.tabs[0].path, new, "{:?}", b.app.tabs[0].note);
    new
}

/// What the translation could not carry over is told in the tab.
fn warnings_in_tab(b: &Bench, warnings: Vec<String>) {
    for a in warnings {
        assert!(b.app.tabs[0].warnings.contains(&a), "{a}");
    }
}

#[test]
fn xls_is_edited_and_saved_as_xlsx() {
    let d = folder("xls");
    let (mut b, p) = open(&d, "mixed.xls", XLS);
    assert_eq!(class(&p), Class::Sheet);
    assert!(matches!(b.app.view(), Some(View::Sheet(_))), "{:?}", b.app.tabs[0].note);
    warnings_in_tab(&b, binary::xls::to_xlsx(XLS).unwrap().warnings);
    // A new value in an empty cell far away.
    let View::Sheet(v) = &mut b.app.tabs[0].view else { panic!() };
    v.go_to_cell(98, 25);
    for c in "1234".chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.key(Key::Enter, false);
    assert!(b.app.tabs[0].is_modified());
    let new = save_as_modern(&mut b, &p, "mixed.xlsx");
    assert_eq!(std::fs::read(&p).unwrap(), XLS, "the original is untouched");
    let l = ::spreadsheet::Workbook::open(&new, &mut |_| {}).unwrap();
    let h = &l.sheets[0];
    assert_eq!(l.visible(h, 98, 25), "1234");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn doc_is_edited_and_saved_as_docx() {
    let d = folder("doc");
    let (mut b, p) = open(&d, "mixed.doc", DOC);
    assert_eq!(class(&p), Class::Word);
    let Some(View::Word(v)) = b.app.view() else { panic!("{:?}", b.app.tabs[0].note) };
    assert!(v.slides.is_none());
    warnings_in_tab(&b, binary::doc::to_docx(DOC).unwrap().warnings);
    let c = b.app.content;
    b.click(c[0] + c[2] / 2., c[1] + 150.);
    b.app.key(Key::Char('x'), Mods::default(), Some("añadido"));
    b.paint();
    assert!(b.app.tabs[0].is_modified());
    let new = save_as_modern(&mut b, &p, "mixed.docx");
    let doc = document::Document::open(&new).unwrap();
    let mut all = String::new();
    for s in &doc.sections {
        document::paragraphs(&s.blocks, &mut |p| all.push_str(&p.text()));
    }
    assert!(all.contains("añadido"));
    assert_eq!(std::fs::read(&p).unwrap(), DOC, "the original is untouched");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn ppt_renders() {
    let d = folder("ppt");
    let (b, p) = open(&d, "mixed.ppt", PPT);
    assert_eq!(class(&p), Class::Presentations);
    assert!(b.app.is_presentation(), "{:?}", b.app.tabs[0].note);
    warnings_in_tab(&b, binary::ppt::to_pptx(PPT).unwrap().warnings);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn encrypted_says_it_has_a_password() {
    // Set fEncrypted in the FIB of the WordDocument stream (it starts on a sector, with 0xA5EC).
    let mut b = DOC.to_vec();
    let i = (512..b.len()).step_by(512).find(|&i| b[i..].starts_with(&[0xEC, 0xA5])).unwrap();
    b[i + 0x0B] |= 1;
    let d = folder("cifrado");
    let (bench, _) = open(&d, "secreto.doc", &b);
    let Some(View::Error(e)) = bench.app.view() else { panic!("expected an error view") };
    assert!(e.contains("contraseña"), "{e}");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn failed_conversion_opens_externally() {
    // A compound file that is none of the three: LibreOffice may still know it.
    let mut b = XLS.to_vec();
    let n = b.windows(16).position(|w| w == "W\0o\0r\0k\0b\0o\0o\0k\0".as_bytes()).unwrap();
    b[n] = b'X';
    let d = folder("rara");
    let (bench, _) = open(&d, "raro.xls", &b);
    assert!(matches!(bench.app.view(), Some(View::Foreign(_))));
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn rtf_opens_is_edited_and_saved_as_docx() {
    let d = folder("rtf");
    let data = b"{\\rtf1\\ansi{\\fonttbl{\\f0 Arial;}}\\pard Texto \\b fuerte\\b0\\par}";
    let (mut b, p) = open(&d, "nota.rtf", data);
    assert_eq!(class(&p), Class::Word);
    assert!(matches!(b.app.view(), Some(View::Word(_))), "{:?}", b.app.tabs[0].note);
    let c = b.app.content;
    b.click(c[0] + c[2] / 2., c[1] + 150.);
    b.app.key(Key::Char('x'), Mods::default(), Some("x"));
    let id = b.app.tabs[0].id;
    let Some(WindowCommand::SaveAs { name, .. }) = b.action(Action::Save) else { panic!("{:?}", b.app.tabs[0].note) };
    assert_eq!(name, "nota.docx");
    let new = d.join(name);
    b.app.handle_event(Event::Save(id, Some(new.clone())));
    let doc = document::Document::open(&new).unwrap();
    let mut all = String::new();
    document::paragraphs(&doc.sections[0].blocks, &mut |p| all.push_str(&p.text()));
    assert!(all.contains("fuerte") && all.contains('x'), "{all}");
    assert_eq!(std::fs::read(&p).unwrap(), data, "the original is untouched");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn rtf_from_the_clipboard_keeps_its_format() {
    use crate::clip::{Memory, Offer, Ready, RTF};
    let mut b = Bench::new();
    b.action(Action::NewDocument);
    b.paint();
    let r = b"{\\rtf1 uno \\b dos\\b0\\par}".to_vec();
    b.app.paste_from(&mut Memory(Some(Offer::new("uno dos".into(), Some(Arc::new(Ready(RTF, Arc::new(r))))))));
    b.app.make(Action::All);
    assert!(matches!(b.app.make(Action::Copy), Some(WindowCommand::Copy(_))));
    let o = Offer::new("x".into(), b.app.take_extra());
    let out = String::from_utf8(o.get(RTF).unwrap().to_vec()).unwrap();
    assert!(out.starts_with("{\\rtf1") && out.contains("\\b dos"), "{out}");
}
