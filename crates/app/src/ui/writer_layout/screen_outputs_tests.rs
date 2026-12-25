//! Whatever way a document goes out, it goes as it is on paper: neither the codes of its fields nor the
//! text without pages are more than a way to see it.
use super::super::super::mail_merge::{Message as Merge, Oc, Request, What};
use super::super::super::signing::{Message as Signing, Op};
use super::super::super::tests::Bench;
use super::super::redact_ui::tests::{inflated, pdf_of, said};
use super::super::redact_ui::RedactOp;
use super::super::tools_tests::{accept, bench, set};
use super::*;
use crate::ui::dialog::Act;
use crate::ui::paper::{compose, Target};
use ooxml::condition::{Condition, Op as Is, Part};

/// Only in the code of a field: nobody sees it on paper.
const IN_CODE: &str = "Clave77";
const SECRET: &str = "Zutano";
const P12: &[u8] = include_bytes!("../../../../signatures/tests/data/user-aes.p12");

fn doc(b: &Bench) -> &WordView {
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    v
}
fn seen(b: &Bench) -> String {
    doc(b).pages.iter().flat_map(|p| &p.texts).map(|t| &*t.shape.text).collect()
}
/// Several pages, with fields, one of a mail merge among them, and its data beside it.
fn letter(dir: &std::path::Path) -> Bench {
    let mut b = bench("Hola ");
    b.app.edit_word(|e, s| {
        let part = |t: &str| vec![Part::Text(t.into())];
        e.insert_condition(s, &Condition { op: Is::Equal, left: part(IN_CODE), right: part(IN_CODE), yes: part("resultado"), no: vec![] })
    });
    b.app.edit_word(|e, s| e.insert_merge_field(s, "Nombre"));
    b.app.paste(&format!("\n{}", (0..90).map(|i| format!("Línea {i} de {SECRET}, con texto que da la vuelta en la página y no en la ventana, que es más ancha que ella o más estrecha.\n")).collect::<String>()));
    b.app.key(Key::Home, Mods { ctrl: true, ..Default::default() }, None);
    b.paint();
    let data = dir.join("gente.csv");
    std::fs::write(&data, "Nombre;Ciudad\nAna;Vigo\nEva;Jaca\n").unwrap();
    b.action(Action::MailMerge(Oc::Open));
    let id = b.app.tabs[0].id;
    b.app.handle_event(Event::Merge(Merge::Selected(id, What::Data, data)));
    b.wait();
    b
}
/// Seen like that, and it can be told.
fn see(b: &mut Bench, codes: bool, web: bool) {
    if doc(b).sees_codes() != codes {
        b.action(Action::WriterLayout(Am::AllCodes));
    }
    if doc(b).is_web() != web {
        b.action(Action::WriterLayout(Am::WebView));
    }
    on_screen(b, codes, web);
}
fn on_screen(b: &mut Bench, codes: bool, web: bool) {
    b.paint();
    assert_eq!((seen(b).contains(IN_CODE), doc(b).pages[0].width < 590. || doc(b).pages[0].width > 600.), (codes, web), "{}", doc(b).pages[0].width);
}
const MODES: [(bool, bool); 4] = [(false, false), (true, false), (false, true), (true, true)];

fn until(b: &mut Bench, ready: impl Fn(&App) -> bool) {
    while !ready(&b.app) {
        b.wait_event();
        b.paint();
    }
}
/// What a PDF has inside, without the hour it was made.
fn without_time(pdf: &[u8]) -> Vec<Vec<u8>> {
    let has = |s: &[u8], w: &str| s.windows(w.len()).any(|x| x == w.as_bytes());
    inflated(pdf).into_iter().filter(|s| !has(s, "CreateDate") && !has(s, "CreationDate")).collect()
}

#[test]
fn it_goes_out_as_on_paper() {
    let d = testdir::TempDir::new("screen-outputs");
    let mut b = letter(d.path());
    let id = b.app.tabs[0].id;
    let mut usual: Vec<(&str, Vec<Vec<u8>>)> = vec![];
    for (k, (codes, web)) in MODES.into_iter().enumerate() {
        see(&mut b, codes, web);
        let path = |n: &str| d.path().join(format!("{k}-{n}"));
        let mut out: Vec<(&str, Vec<Vec<u8>>)> = vec![];
        let mut texts = vec![];
        let mut keep = |what: &'static str, pdf: Vec<u8>, exact: bool| {
            texts.push((what, said(&pdf)));
            out.push((what, if exact { vec![pdf] } else { without_time(&pdf) }));
        };

        assert!(b.app.export_pdf(path("a.pdf")).is_none());
        until(&mut b, |a| a.tabs[0].conversion.is_none());
        keep("pdf", std::fs::read(path("a.pdf")).unwrap(), true);

        on_screen(&mut b, codes, web);
        let mut t = b.app.basic_job(Target::Visor).unwrap();
        // The window is painted before the other thread is done with it.
        b.paint();
        t.target = Target::File(path("b.pdf"));
        compose(t, "x", &std::sync::atomic::AtomicBool::new(false)).unwrap();
        keep("printed", std::fs::read(path("b.pdf")).unwrap(), true);

        // The dialog, with its preview, and with the tags and the forms.
        on_screen(&mut b, codes, web);
        b.app.make(Action::ExportPdf);
        b.paint();
        let pages = b.app.imp.dialog.as_ref().unwrap().font.clone().unwrap();
        let preview: String = pages.ready().unwrap().iter().flat_map(|p| p.texts.iter().map(|t| format!("{} {:?} {:?}\n", t.shape.text, t.x, t.y)).chain([format!("{} {}\n", p.width, p.height)])).collect();
        assert!(!preview.contains(IN_CODE));
        let Some(WindowCommand::SaveAs { id: at, .. }) = b.app.key(Key::Enter, Mods::default(), None) else { panic!("asks for the file") };
        b.paint();
        b.app.handle_event(Event::Save(at, Some(path("c.pdf"))));
        until(&mut b, |a| a.tabs[0].conversion.is_none());
        keep("dialog", std::fs::read(path("c.pdf")).unwrap(), false);

        on_screen(&mut b, codes, web);
        b.app.make(Action::Signing(Op::ExportSigned));
        b.paint();
        let Some(WindowCommand::SaveAs { purpose, .. }) = b.app.key(Key::Enter, Mods::default(), None) else { panic!("asks for the file") };
        b.app.handle_event(purpose.answer(id, Some(path("d.pdf"))));
        b.paint();
        std::fs::write(path("yo.p12"), P12).unwrap();
        b.app.handle_event(Event::Signatures(id, Signing::Certificate(path("yo.p12"))));
        b.paint();
        for c in "prueba".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.app.make(Action::Dialog(Act::Accept));
        until(&mut b, |a| a.tabs[0].note.as_deref().is_some_and(|n| n.starts_with("Exportado y firmado")));
        keep("signed", std::fs::read(path("d.pdf")).unwrap(), false);

        on_screen(&mut b, codes, web);
        let Some(WindowCommand::Merge(Request { what, .. })) = b.action(Action::MailMerge(Oc::Generate(What::Pdf))) else { panic!("asks for the file") };
        b.app.handle_event(Event::Merge(Merge::Selected(id, what, path("e.pdf"))));
        b.wait();
        keep("merged", std::fs::read(path("e.pdf")).unwrap(), false);

        // In the preview of the merge there are the data, and that is what goes out.
        b.action(Action::MailMerge(Oc::Preview));
        assert!(seen(&b).contains("Ana") && !seen(&b).contains(IN_CODE), "{codes} {web}");
        assert!(b.app.export_pdf(path("f.pdf")).is_none());
        until(&mut b, |a| a.tabs[0].conversion.is_none());
        let f = std::fs::read(path("f.pdf")).unwrap();
        assert!(said(&f).contains("Ana"), "{codes} {web}");
        keep("previewed", f, true);
        b.action(Action::MailMerge(Oc::Preview));
        assert_eq!(doc(&b).preview_row(), None);

        on_screen(&mut b, codes, web);
        b.app.export_page_image(path("g.png"));
        for (what, t) in texts {
            assert!(t.contains("resultado") && !t.contains(IN_CODE), "{what}, codes {codes}, web {web}");
        }
        out.push(("image", vec![std::fs::read(path("g.png")).unwrap()]));
        // What goes by mail is the file: how it is seen is no change in it.
        on_screen(&mut b, codes, web);
        out.push(("mail", vec![b.app.tabs[0].bytes().unwrap()]));
        out.push(("preview", vec![preview.into_bytes()]));

        if k == 0 {
            usual = out;
            continue;
        }
        assert_eq!(out.len(), usual.len());
        for (a, z) in usual.iter().zip(&out) {
            assert!(a == z, "{}, codes {codes}, web {web}", a.0);
        }
    }
}
#[test]
fn nothing_redacted_goes_out_in_a_code() {
    let d = testdir::TempDir::new("screen-redacted");
    let mut b = letter(d.path());
    b.app.writer_layout_cmd(Am::Redact(RedactOp::All));
    set(&mut b, 0, SECRET);
    accept(&mut b);
    let check = |b: &mut Bench, more: &str| {
        let mut usual = None;
        for (codes, web) in MODES {
            see(b, codes, web);
            let (pdf, _) = pdf_of(b);
            let t = said(&pdf);
            assert!(t.contains("resultado") && t.contains(more) && t.contains("Línea 89"));
            assert!(!t.contains(IN_CODE) && !t.contains(SECRET), "codes {codes}, web {web}");
            let now = without_time(&pdf);
            assert!(*usual.get_or_insert_with(|| now.clone()) == now, "codes {codes}, web {web}");
        }
        see(b, false, false);
    };
    check(&mut b, "");
    // What is marked is in the code of another field too, that shows something else.
    b.app.edit_word(|e, s| {
        let part = |t: &str| vec![Part::Text(t.into())];
        e.insert_condition(s, &Condition { op: Is::Equal, left: part(SECRET), right: part("nadie"), yes: vec![], no: part("otra cosa") })
    });
    check(&mut b, "otra cosa");
}
