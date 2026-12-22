//! Legacy .xls, .doc and .ppt: opened through translation, saved only in the modern format.
use super::tests::Bench;
use super::*;

const XLS: &[u8] = include_bytes!("../../../binary/tests/fixtures/mixed.xls");
const XLSB: &[u8] = include_bytes!("../../../binary/tests/fixtures/mixed.xlsb");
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
fn xlsb_opens_and_is_saved_as_xlsx() {
    let d = folder("xlsb");
    let (mut b, p) = open(&d, "mixed.xlsb", XLSB);
    assert_eq!(class(&p), Class::Sheet);
    assert!(matches!(b.app.view(), Some(View::Sheet(_))), "{:?}", b.app.tabs[0].note);
    let View::Sheet(v) = &mut b.app.tabs[0].view else { panic!() };
    // The file opens on its second sheet.
    v.go_to_cell(30, 1);
    b.app.key(Key::Char('5'), Mods::default(), Some("5"));
    b.key(Key::Enter, false);
    assert!(b.app.tabs[0].is_modified());
    let new = save_as_modern(&mut b, &p, "mixed.xlsx");
    assert_eq!(std::fs::read(&p).unwrap(), XLSB, "the original is untouched");
    let l = ::spreadsheet::Workbook::open(&new, &mut |_| {}).unwrap();
    assert_eq!((l.visible(&l.sheets[1], 30, 1), l.visible(&l.sheets[0], 3, 1)), ("5".into(), "2".into()));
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

fn type_password(b: &mut Bench, s: &str) {
    b.paint();
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.app.key(Key::Enter, Mods::default(), None);
    b.wait();
}

#[test]
fn encrypted_doc_asks_and_is_saved_encrypted_as_docx() {
    const ENCRYPTED: &[u8] = include_bytes!("../../../encryption/tests/fixtures/rc4_libreoffice.doc");
    let d = folder("cifrado");
    let (mut b, p) = open(&d, "secreto.doc", ENCRYPTED);
    assert!(matches!(b.app.view(), Some(View::Error(e)) if e == crate::encrypted::NEEDS_TEXT));
    type_password(&mut b, "mala");
    assert_eq!(b.app.dialog.as_ref().and_then(|d| d.note.clone()).as_deref(), Some(crate::encrypted::WRONG_TEXT));
    type_password(&mut b, "secret");
    assert!(matches!(b.app.view(), Some(View::Word(_))), "{:?}", b.app.tabs[0].note);
    assert!(b.app.tabs[0].password.is_some());
    // Saved in the modern format with the same password.
    let c = b.app.content;
    b.click(c[0] + c[2] / 2., c[1] + 150.);
    b.app.key(Key::Char('x'), Mods::default(), Some("añadido"));
    let new = save_as_modern(&mut b, &p, "secreto.docx");
    let docx = encryption::office::decrypt(&std::fs::read(&new).unwrap(), "secret").unwrap();
    let mut q = ooxml::Package::from_bytes(docx).unwrap();
    assert!(String::from_utf8(q.part("word/document.xml").unwrap()).unwrap().contains("añadido"));
    assert_eq!(std::fs::read(&p).unwrap(), ENCRYPTED, "the original is untouched");
    std::fs::remove_dir_all(&d).unwrap();
}

/// Makes a request to choose a file and gives what the window answers it with.
fn ask(b: &mut Bench, a: Action) -> impl Fn(Option<PathBuf>) -> Event {
    let Some(WindowCommand::SaveAs { id, purpose, .. }) = b.app.make(a) else { panic!("{:?}", b.app.tabs[0].note) };
    move |f| purpose.answer(id, f)
}

/// The dialogs do not block the window: each answer does what its own request asked for.
#[test]
fn answers_go_with_their_request() {
    use encryption::legacy::writer::{protect, Scheme};
    let d = folder("respuestas");
    let data = protect(PPT, Scheme::Api(128), "clave").unwrap();
    let encrypted = |f: &Path| encryption::office::decrypt(&std::fs::read(f).unwrap(), "clave").is_ok();
    let plain = |f: &Path| std::fs::read(f).unwrap().starts_with(b"PK");
    let remove = Action::Password(password::Op::Remove);
    let export = Action::Impress(impress::Op::ExportPng);
    let new = |n: &str| {
        let (mut b, _) = open(&d, &format!("{n}.ppt"), &data);
        type_password(&mut b, "clave");
        assert!(b.app.is_presentation(), "{:?}", b.app.tabs[0].note);
        (b, d.join(format!("{n}-guardar.pptx")), d.join(format!("{n}-quitar.pptx")))
    };
    // Remove, then Save, which is answered first; then the other one.
    let (mut b, kept, removed) = new("uno");
    let first = ask(&mut b, remove.clone());
    let second = ask(&mut b, Action::Save);
    b.app.handle_event(second(Some(kept.clone())));
    assert!(encrypted(&kept) && b.app.tabs[0].password.is_some());
    // On the file just saved, even: what it says is what is on disk.
    b.app.handle_event(first(Some(kept.clone())));
    assert!(plain(&kept) && b.app.tabs[0].password.is_none(), "{:?}", b.app.tabs[0].note);
    assert!(!removed.exists());
    // The other way round.
    let (mut b, kept, removed) = new("dos");
    let first = ask(&mut b, Action::Save);
    let second = ask(&mut b, remove.clone());
    b.app.handle_event(first(Some(kept.clone())));
    assert!(encrypted(&kept) && b.app.tabs[0].password.is_some());
    b.app.handle_event(second(Some(removed.clone())));
    assert!(plain(&removed) && b.app.tabs[0].password.is_none());
    // With an export to an image and one to PDF between them, all still open.
    let (mut b, kept, removed) = new("tres");
    let first = ask(&mut b, remove.clone());
    let image = ask(&mut b, export);
    let save = ask(&mut b, Action::Save);
    let Some(WindowCommand::SaveAs { id, purpose, .. }) = b.app.choose_pdf() else { panic!() };
    b.app.handle_event(image(Some(d.join("tres.png"))));
    assert!(!d.join("tres.png").exists() && b.app.prompt.take().is_some(), "a copy in the clear is asked about");
    b.app.handle_event(purpose.answer(id, None));
    b.app.handle_event(save(Some(kept.clone())));
    assert!(encrypted(&kept) && b.app.tabs[0].password.is_some(), "{:?}", b.app.tabs[0].note);
    // The answer to Remove is not taken for the PDF, nor cancels it.
    assert!(b.app.choose_pdf().is_some());
    b.app.handle_event(first(Some(removed.clone())));
    assert!(plain(&removed) && b.app.wants_pdf);
    // Save with Password and Save: only the first one asks for a new password.
    let (mut b, kept, removed) = new("cuatro");
    let first = ask(&mut b, Action::Password(password::Op::SaveAs));
    let second = ask(&mut b, Action::Save);
    b.app.handle_event(second(Some(kept.clone())));
    assert!(encrypted(&kept) && b.app.dialog.is_none());
    b.app.handle_event(first(Some(removed)));
    assert!(b.app.dialog.is_some());
    std::fs::remove_dir_all(&d).unwrap();
}

/// The password is right and the document cannot be read: LibreOffice would not get further.
#[test]
fn unreadable_protected_file_is_not_converted() {
    use encryption::legacy::writer::{protect, Scheme};
    // Without its piece table there is no text.
    let mut doc = DOC.to_vec();
    let w = (512..doc.len()).step_by(512).find(|&i| doc[i..].starts_with(&[0xEC, 0xA5])).unwrap();
    let u16_at = |i: usize| u16::from_le_bytes([doc[i], doc[i + 1]]) as usize;
    let lw = w + 0x22 + 2 * u16_at(w + 0x20);
    let clx = lw + 2 + 4 * u16_at(lw) + 2 + 8 * 33;
    doc[clx..clx + 8].fill(0);
    let d = folder("ilegible");
    let (mut b, p) = open(&d, "roto.doc", &protect(&doc, Scheme::Binary, "clave").unwrap());
    type_password(&mut b, "clave");
    assert!(matches!(b.app.view(), Some(View::Foreign(_))));
    b.app.convert();
    assert!(b.app.tabs[0].conversion.is_none());
    assert!(b.app.tabs[0].note.as_deref().is_some_and(|n| n.contains("contraseña")), "{:?}", b.app.tabs[0].note);
    b.app.close(0);
    assert!(!crate::encrypted::is_known(&p));
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn removing_the_password_of_a_legacy_file_saves_a_new_one() {
    use encryption::legacy::writer::{protect, Scheme};
    let d = folder("quitar");
    // The name does not say what it is: the contents do.
    let (mut b, p) = open(&d, "secreto.doc", &protect(PPT, Scheme::Api(128), "clave").unwrap());
    assert_eq!(class(&p), Class::Presentations);
    type_password(&mut b, "clave");
    assert!(b.app.is_presentation(), "{:?}", b.app.tabs[0].note);
    let remove = Action::Password(password::Op::Remove);
    // Cancelled: nothing changes.
    let answer = ask(&mut b, remove.clone());
    b.app.handle_event(answer(None));
    assert!(b.app.tabs[0].password.is_some());
    let answer = ask(&mut b, remove);
    let taken = d.join("ocupado.pptx");
    std::fs::create_dir_all(&taken).unwrap();
    b.app.handle_event(answer(Some(taken)));
    assert!(b.app.tabs[0].password.is_some() && b.app.tabs[0].path == p, "a failed save keeps the protection");
    // Opened again, and the password removed.
    let (mut b, _) = open(&d, "otro.ppt", &protect(PPT, Scheme::Api(40), "clave").unwrap());
    type_password(&mut b, "clave");
    let answer = ask(&mut b, Action::Password(password::Op::Remove));
    let plain = d.join("sin.pptx");
    b.app.handle_event(answer(Some(plain.clone())));
    assert!(std::fs::read(&plain).unwrap().starts_with(b"PK"), "{:?}", b.app.tabs[0].note);
    assert!(b.app.tabs[0].password.is_none() && b.app.tabs[0].path == plain);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn default_password_opens_without_asking() {
    let d = folder("velvet");
    let (b, p) = open(&d, "libro.xls", include_bytes!("../../../encryption/tests/fixtures/default_password_libreoffice.xls"));
    assert_eq!(class(&p), Class::Sheet);
    assert!(matches!(b.app.view(), Some(View::Sheet(_))), "{:?}", b.app.tabs[0].note);
    assert!(b.app.dialog.is_none() && b.app.tabs[0].password.is_none());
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
