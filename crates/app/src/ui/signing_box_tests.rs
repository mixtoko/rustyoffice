use super::super::dialog::Act;
use super::super::signing::{Message, Op};
use super::super::tests::Bench;
use super::super::{Action, Key, Mods, WindowCommand};
use super::*;
use ::signatures::{Report, Status};
use crate::encrypted::{self, Protection};
use encryption::Password;
use std::path::PathBuf;

const P12: &[u8] = include_bytes!("../../../signatures/tests/data/user-aes.p12");
const PDF: &[u8] = include_bytes!("../../../pdf_import/tests/fixtures/libreoffice-draw.pdf");
const LOCKED_PDF: &[u8] = include_bytes!("../../../pdf_import/tests/fixtures/libreoffice-password.pdf");

fn key(s: &str) -> Protection {
    Protection::new(Password::take(&mut s.to_string()), false)
}
fn until(b: &mut Bench, ready: impl Fn(&App) -> bool) {
    let t = std::time::Instant::now();
    while !ready(&b.app) {
        assert!(t.elapsed() < std::time::Duration::from_secs(60), "{:?} {:?}", b.app.tabs[0].note, b.app.dialog.as_ref().and_then(|d| d.note.clone()));
        b.wait_event();
    }
}
fn read(b: &App) -> bool {
    !b.tabs[0].is_loading && !b.signatures_pending()
}
fn write(b: &mut Bench, s: &str) {
    b.paint();
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
}
/// The file open, and the dialog to sign it with the certificate chosen.
fn asked(b: &mut Bench, p: &Path, cert: &Path) -> u64 {
    b.app.open(p.to_path_buf());
    until(b, read);
    let id = b.app.tabs[0].id;
    let c = b.app.make(Action::Signing(Op::Sign));
    let c = c.or_else(|| crate::formats::pdf(p).then(|| b.app.handle_event(Event::Signatures(id, Message::SignAnyway))).flatten());
    assert!(matches!(c, Some(WindowCommand::Certificate { .. })), "{:?}", b.app.tabs[0].note);
    b.app.handle_event(Event::Signatures(id, Message::Certificate(cert.to_path_buf())));
    assert!(b.app.dialog.is_some());
    id
}
fn certificate(d: &Path) -> PathBuf {
    let c = d.join("yo.p12");
    std::fs::write(&c, P12).unwrap();
    c
}
fn touch(b: &mut Bench, a: Act) {
    b.app.make(Action::Dialog(a));
}
fn signed(b: &mut Bench) {
    touch(b, Act::Accept);
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
    until(b, |a| !a.signing.under_way(a.tabs[0].id) && read(a) && a.signatures_summary().is_some());
}
fn verified(b: &[u8], password: Option<&str>) -> Report {
    ::signatures::pades::verify_with(b, password, None, ::signatures::date::now())
}
fn letters(text: &str) -> Vec<u8> {
    let mut e = document::edit::Editor::blank();
    let s = e.start();
    e.write((s, s), text, &[]).unwrap();
    e.bytes().unwrap()
}

#[test]
fn the_box_is_drawn_with_the_mouse_on_the_page() {
    let d = testdir::TempDir::new("firma-visible");
    let (p, cert) = (d.join("carta.pdf"), certificate(&d));
    std::fs::write(&p, PDF).unwrap();
    let mut b = Bench::new();
    let id = asked(&mut b, &p, &cert);
    b.paint();
    assert!(b.app.shared.board.is_none());
    touch(&mut b, Act::Toggle(VISIBLE));
    // Not before the page is seen.
    touch(&mut b, Act::Accept);
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
    until(&mut b, |a| a.shared.board.is_some());
    b.paint();
    let c = b.app.shared.board.as_ref().unwrap().borrow().place;
    let at = |x: f32, y: f32| (c[0] + x * c[2], c[1] + y * c[3]);
    let (from, to) = (at(0.1, 0.1), at(0.5, 0.2));
    b.app.press(from.0, from.1, Mods::default(), 1);
    b.app.move_to(to.0, to.1);
    b.app.release(to.0, to.1);
    let placed = b.app.signing_placed(id).unwrap();
    let near = |a: [f32; 4], z: [f32; 4]| a.iter().zip(z).all(|(a, z)| (a - z).abs() < 0.02);
    assert!(near(placed.borrow().place, [0.1, 0.1, 0.4, 0.1]), "{:?}", placed.borrow().place);
    // A press on it that does not move changes nothing.
    let mid = at(0.3, 0.15);
    b.app.press(mid.0, mid.1, Mods::default(), 1);
    b.app.release(mid.0, mid.1);
    let out = at(0.8, 0.8);
    b.app.press(out.0, out.1, Mods::default(), 1);
    b.app.release(out.0, out.1);
    assert!(near(placed.borrow().place, [0.1, 0.1, 0.4, 0.1]), "{:?}", placed.borrow().place);
    // A picture of one's own.
    let im = d.join("firma.png");
    let px = [[200, 0, 0, 255], [0, 0, 200, 90]].concat();
    std::fs::write(&im, render::image_write::png(&px, 2, 1, image::ExtendedColorType::Rgba8).unwrap()).unwrap();
    touch(&mut b, Act::Button(CHOOSE));
    let bad = d.join("nada.png");
    std::fs::write(&bad, b"nothing").unwrap();
    b.app.handle_event(Event::Image(id, bad));
    assert!(placed.borrow().picture.is_none() && b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
    touch(&mut b, Act::Button(CHOOSE));
    b.app.handle_event(Event::Image(id, im));
    assert!(placed.borrow().picture.as_ref().is_some_and(|p| p.1.alpha.is_some()));
    b.paint();
    // A page that is not there.
    b.app.dialog.as_mut().unwrap().set(PAGE, "7000");
    touch(&mut b, Act::Accept);
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
    b.app.dialog.as_mut().unwrap().set(PAGE, "1");
    // A wrong password: it is all still there.
    b.app.dialog.as_mut().unwrap().focus = 1;
    write(&mut b, "mala");
    b.app.dialog.as_mut().unwrap().set(2, "Conforme (sí)");
    touch(&mut b, Act::Accept);
    until(&mut b, |a| a.dialog.is_some() && a.shared.board.is_some());
    assert_eq!(b.app.dialog.as_ref().unwrap().text(2), "Conforme (sí)");
    write(&mut b, "prueba");
    signed(&mut b);
    let s = std::fs::read(&p).unwrap();
    assert!(s.starts_with(PDF));
    let r = verified(&s, None);
    assert!(r.worst() == Some(Status::Valid) && r.signatures[0].description.as_deref() == Some("Conforme (sí)"), "{r:?}");
    let more = &s[PDF.len()..];
    let has = |w: &[u8]| more.windows(w.len()).any(|x| x == w);
    assert!(has(b"/Rect [") && !has(b"/Rect [0 0 0 0]") && has(b"/SMask") && has(b"/Im0"));
    assert!(b.app.signing.placed.is_none() && b.app.shared.board.is_none());
}

#[test]
fn the_box_keeps_what_it_has_inside() {
    let s = |words| Stamp { page: 0, place: [0.; 4], words, picture: None };
    let long = "palabra ".repeat(60);
    for (w, h) in [(200., 60.), (60., 200.), (30., 12.), (500., 300.)] {
        let o = s([true; 3]).draw((w, h), "FICTICIO PRUEBA - 00000000T", "2026-12-27 10:30", &long).unwrap().content;
        // Balanced, and with nothing but numbers and operators.
        let ops: Vec<&str> = o.split_whitespace().filter(|t| t.parse::<f64>().is_err()).collect();
        assert_eq!(ops.iter().filter(|t| **t == "q").count(), ops.iter().filter(|t| **t == "Q").count());
        assert!(ops.iter().all(|t| ["q", "Q", "G", "w", "re", "S", "g", "cm", "m", "l", "h", "f"].contains(t)), "{ops:?}");
        assert!(!o.contains("NaN") && !o.contains("inf"));
    }
    let mut f = render::Fonts::default();
    let lines = s([true; 3]).lines("Ana\n Gil", "hoy", "a\u{7}b");
    assert_eq!(lines.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["Firmado por Ana Gil", "Fecha: hoy", "Motivo: ab"]);
    let (size, v) = fitted(&mut f, &lines, 400., 100.).unwrap();
    assert!(size == SIZES.1 && v.len() == 3);
    let (size, v) = fitted(&mut f, &lines, 60., 60.).unwrap();
    assert!(size < SIZES.1 && v.len() as f64 * size * 1.2 <= 60.);
    // Letters no font has.
    assert!(outline(&mut f, "a\u{10FFFD}b", false).is_some());
    // Nothing to show.
    let mut p = Placed::new(1);
    p.on = true;
    p.board = Some(Rc::new(RefCell::new(Board::to_place(vec![], (10., 10.), ROOM, [0.; 4]))));
    p.words = [false, false, true];
    assert!(p.stamp().is_err());
    p.comment = "x".into();
    assert!(p.stamp().is_ok_and(|s| s.is_some()));
}

#[test]
fn a_pdf_with_a_password_is_signed_and_goes_on_having_it() {
    let d = testdir::TempDir::new("pdf-clave-firma");
    let (p, cert) = (d.join("cerrado.pdf"), certificate(&d));
    let pw = "clave";
    std::fs::write(&p, LOCKED_PDF).unwrap();
    encrypted::remember(&p, key(pw));
    let mut b = Bench::new();
    asked(&mut b, &p, &cert);
    touch(&mut b, Act::Toggle(VISIBLE));
    until(&mut b, |a| a.shared.board.is_some());
    b.app.dialog.as_mut().unwrap().focus = 1;
    write(&mut b, "prueba");
    signed(&mut b);
    let s = std::fs::read(&p).unwrap();
    assert!(s.starts_with(LOCKED_PDF) && pdf_import::Document::open(s.clone(), None).is_err());
    assert_eq!(verified(&s, Some(pw)).worst(), Some(Status::Valid));
    assert!(b.app.signatures_summary().is_some_and(|s| s.contains("válida")), "{:?}", b.app.tabs[0].note);
    assert!(!s.windows(8).any(|w| w == b"FICTICIO") || verified(&s, None).worst() != Some(Status::Valid));
    only(&d, &["cerrado.pdf", "yo.p12"]);
    encrypted::forget(&p);
}
/// Nothing else was written there, not even for a while that was forgotten.
fn only(d: &Path, names: &[&str]) {
    let mut v: Vec<String> = std::fs::read_dir(d).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with(".~lock")).collect();
    v.sort();
    assert_eq!(v, names);
}

#[test]
fn documents_with_a_password_are_signed_and_go_on_having_it() {
    let docx = letters("Hola");
    let odt = odf::text::from_docx(&docx).unwrap().bytes;
    for (name, plain, whole) in [("a.docx", &docx, false), ("a.odt", &odt, false), ("b.odt", &odt, true)] {
        let d = testdir::TempDir::new("clave-firma");
        let (p, cert) = (d.join(name), certificate(&d));
        let k = Protection::new(Password::take(&mut "clave".to_string()), whole);
        let sealed = encrypted::seal(Some(&k), plain.clone()).unwrap();
        std::fs::write(&p, &sealed).unwrap();
        encrypted::remember(&p, k);
        let mut b = Bench::new();
        asked(&mut b, &p, &cert);
        write(&mut b, "prueba");
        signed(&mut b);
        let s = std::fs::read(&p).unwrap();
        assert!(s != sealed);
        only(&d, &[name, "yo.p12"]);
        let inside = if name.ends_with("docx") {
            assert!(!s.starts_with(b"PK") && encryption::office::decrypt(&s, "mala").is_err());
            encryption::office::decrypt(&s, "clave").unwrap()
        } else {
            assert!(encryption::odf::is_encrypted(&s) && encryption::odf::decrypt(&s, "mala").is_err());
            assert!(encryption::odf::decrypt(&s, "clave").is_ok());
            s.clone()
        };
        let r = ::signatures::verify(&inside, None, ::signatures::date::now());
        assert!(r.worst() == Some(Status::Valid) && r.signatures[0].uncovered.is_empty(), "{name}: {r:?}");
        assert!(b.app.signatures_summary().is_some_and(|s| s.contains("firma válida")), "{name}");
        // Unchanged, a copy is the same file, with its password.
        let copy = d.join(format!("copia {name}"));
        let id = b.app.tabs[0].id;
        b.app.handle_event(Event::Save(id, Some(copy.clone())));
        assert!(std::fs::read(&copy).unwrap() == s, "{name}: {:?}", b.app.tabs[0].note);
        assert!(encrypted::is_known(&copy) && !encrypted::is_known(&p));
        // Changed, it is asked, and saved encrypted without them.
        let c = b.app.content;
        b.click(c[0] + c[2] / 2., c[1] + 200.);
        write(&mut b, "x");
        b.app.make(Action::Save);
        assert!(b.app.prompt.take().is_some(), "{name}");
        b.app.make(Action::Signing(Op::SaveAnyway));
        let now = std::fs::read(&copy).unwrap();
        assert!(now != s && !::signatures::is_signed(&now), "{name}: {:?}", b.app.tabs[0].note);
        let plain = if name.ends_with("docx") { encryption::office::decrypt(&now, "clave").unwrap() } else { encryption::odf::decrypt(&now, "clave").unwrap().bytes };
        assert!(!::signatures::is_signed(&plain), "{name}");
        encrypted::forget(&copy);
    }
}

#[test]
fn a_tampered_document_with_a_password_says_so() {
    let d = testdir::TempDir::new("clave-cambiada");
    let id = ::signatures::pkcs12::open(P12, "prueba").unwrap();
    let o = ::signatures::odf::Options { now: ::signatures::date::now(), ..Default::default() };
    let mut q = ooxml::Package::from_bytes(::signatures::sign(&letters("Hola"), &id, &o).unwrap()).unwrap();
    q.set("word/document.xml", b"<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body/></w:document>".to_vec());
    let p = d.join("a.docx");
    std::fs::write(&p, encrypted::seal(Some(&key("clave")), q.write().unwrap()).unwrap()).unwrap();
    encrypted::remember(&p, key("clave"));
    let mut b = Bench::new();
    b.app.open(p.clone());
    until(&mut b, read);
    assert!(b.app.signatures_summary().is_some_and(|s| s.contains("se modificó")), "{:?}", b.app.signatures_summary());
    encrypted::forget(&p);
}

#[test]
fn a_pdf_is_exported_with_a_password_and_a_signature_that_is_seen() {
    use pdf::lock::{Keys, Permissions, Print};
    let d = testdir::TempDir::new("exportar-clave-firma");
    let (p, cert) = (d.join("carta.odt"), certificate(&d));
    std::fs::write(&p, odf::text::from_docx(&letters("Hola")).unwrap().bytes).unwrap();
    // What others may do does not bind who makes it.
    let none = Permissions { print: Print::No, modify: false, annotate: false, copy: false };
    let open = Password::take(&mut "abrir".to_string());
    for (n, open) in [None, Some(&open)].into_iter().enumerate() {
        let mut b = Bench::new();
        b.app.open(p.clone());
        until(&mut b, read);
        let id = b.app.tabs[0].id;
        let out = d.join(format!("{n}.pdf"));
        let mut job = b.app.basic_job(Target::File(out.clone())).unwrap();
        job.op.lock = Some(Arc::new(Keys::new(open, None, none).unwrap()));
        b.app.signing.job = Some((id, job));
        b.app.handle_event(Event::Signatures(id, Message::Certificate(cert.clone())));
        touch(&mut b, Act::Toggle(VISIBLE));
        until(&mut b, |a| a.shared.board.is_some());
        b.paint();
        b.app.dialog.as_mut().unwrap().focus = 1;
        write(&mut b, "prueba");
        touch(&mut b, Act::Accept);
        until(&mut b, |a| a.tabs[0].note.as_deref().is_some_and(|n| n.starts_with("Exportado y firmado")));
        let s = std::fs::read(&out).unwrap();
        let word = open.map(|p| p.as_str());
        assert_eq!(verified(&s, word).worst(), Some(Status::Valid), "{:?}", verified(&s, word));
        assert_eq!(pdf_import::Document::open(s, None).is_err(), open.is_some());
    }
}

/// A form with two fields to be signed, each on its page, and one that asks for a reason.
fn form() -> Vec<u8> {
    let field = |name: &str, page: u32, more: &str| format!("<</Type/Annot/Subtype/Widget/FT/Sig/T({name})/Rect[60 80 240 160]/F 4/P {page} 0 R{more}>>");
    let page = |field: u32| format!("<</Type/Page/Parent 2 0 R/Contents 5 0 R/Annots[{field} 0 R]>>");
    let objs = [
        "<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[6 0 R 7 0 R]/SigFlags 1>>>>".to_string(),
        "<</Type/Pages/Kids[3 0 R 4 0 R]/Count 2/MediaBox[0 0 600 800]>>".into(),
        page(6),
        page(7),
        "<</Length 25>>\nstream\n0 0 1 rg 50 700 90 9 re f\n\nendstream".into(),
        field("solicitante", 3, ""),
        field("responsable", 4, "/SV<</Ff 8/Reasons[(Apruebo)(Recibido)]>>"),
    ];
    pdf_import::hostile::assemble(&objs.map(String::into_bytes), "")
}

#[test]
fn the_fields_of_a_form_are_signed_where_they_are() {
    let d = testdir::TempDir::new("firma-campo");
    let (p, cert) = (d.join("solicitud.pdf"), certificate(&d));
    std::fs::write(&p, form()).unwrap();
    let mut b = Bench::new();
    let empty = |b: &[u8]| pdf_import::signed::empty(b, None).unwrap().iter().map(|e| e.name.clone()).collect::<Vec<_>>();
    // Opens it, looks at what it has and asks for the password of the certificate.
    let ask = |b: &mut Bench| {
        b.app.open(p.clone());
        until(b, read);
        let id = b.app.tabs[0].id;
        b.app.signing.fields = None;
        assert!(b.app.make(Action::Signing(Op::Sign)).is_none());
        until(b, |a| a.signing.fields.is_some());
        b.app.handle_event(Event::Signatures(id, Message::Certificate(cert.clone())));
        b.app.signing_placed(id).unwrap()
    };
    let place = ask(&mut b);
    // The first one is offered, in its box.
    until(&mut b, |a| a.shared.board.is_some());
    b.paint();
    assert_eq!((place.borrow().object(), place.borrow().page, place.borrow().on), (Some(6), 0, true));
    let near = |a: &[([f32; 4], bool)], z: [f32; 4], on: bool| a.len() == 1 && a[0].1 == on && a[0].0.iter().zip(z).all(|(a, z)| (a - z).abs() < 0.001);
    assert!(near(&place.borrow().marks(), [0.1, 0.8, 0.3, 0.1], true));
    // It cannot be moved.
    let c = b.app.shared.board.as_ref().unwrap().borrow().place;
    b.app.press(c[0] + 0.2 * c[2], c[1] + 0.85 * c[3], Mods::default(), 1);
    b.app.move_to(c[0] + 0.6 * c[2], c[1] + 0.2 * c[3]);
    b.app.release(c[0] + 0.6 * c[2], c[1] + 0.2 * c[3]);
    assert_eq!(place.borrow().object(), Some(6));
    // The other one is on another page and asks for one of its reasons.
    touch(&mut b, Act::Choose(WHERE, 1));
    until(&mut b, |a| a.shared.board.is_some());
    assert_eq!((place.borrow().object(), place.borrow().page), (Some(7), 1));
    b.app.dialog.as_mut().unwrap().set(2, "Conforme");
    touch(&mut b, Act::Accept);
    assert!(b.app.dialog.as_ref().unwrap().note.as_ref().is_some_and(|n| n.contains("«Apruebo»")));
    // A new box, or none, can be too.
    touch(&mut b, Act::Choose(WHERE, 3));
    assert!(place.borrow().object().is_none() && !place.borrow().on && b.app.shared.board.is_none());
    touch(&mut b, Act::Choose(WHERE, 2));
    until(&mut b, |a| a.shared.board.is_some());
    assert!(place.borrow().object().is_none() && place.borrow().on && place.borrow().page == 1);
    assert!(near(&place.borrow().marks(), [0.1, 0.8, 0.3, 0.1], false));
    touch(&mut b, Act::Choose(WHERE, 1));
    until(&mut b, |a| a.shared.board.is_some());
    b.app.dialog.as_mut().unwrap().set(2, "Apruebo");
    b.app.dialog.as_mut().unwrap().focus = 1;
    write(&mut b, "prueba");
    signed(&mut b);
    let one = std::fs::read(&p).unwrap();
    assert!(one.starts_with(&form()) && empty(&one) == ["solicitante"]);
    // The one left, and both hold.
    let place = ask(&mut b);
    until(&mut b, |a| a.shared.board.is_some());
    assert_eq!(place.borrow().object(), Some(6));
    b.app.dialog.as_mut().unwrap().focus = 1;
    write(&mut b, "prueba");
    signed(&mut b);
    let two = std::fs::read(&p).unwrap();
    assert!(two.starts_with(&one) && empty(&two).is_empty());
    let r = verified(&two, None);
    assert!(r.signatures.len() == 2 && r.signatures.iter().all(|s| s.status == Status::Valid), "{r:?}");
    // With none left, it is asked as in any other PDF.
    let place = ask(&mut b);
    assert!(place.borrow().fields.is_empty() && !place.borrow().on);
}
