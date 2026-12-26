use super::*;
use crate::ui::dialog::Act;
use crate::ui::impress::{DrawCmd, Op, OpD, OpP};
use crate::ui::tests::Bench;

fn put(d: &Path, names: &[&str]) {
    for n in names {
        std::fs::write(d.join(n), b"mine").unwrap();
    }
}
fn mine(d: &Path, name: &str) -> bool {
    std::fs::read(d.join(name)).is_ok_and(|b| b == b"mine")
}
fn folder(name: &str) -> testdir::TempDir {
    let d = testdir::TempDir::new(name);
    std::fs::create_dir_all(d.path()).unwrap();
    d
}
/// Presses a button of what is asked.
fn answer(b: &mut Bench, k: usize) {
    let a = b.app.prompt.as_ref().expect("asks").buttons[k].1.clone();
    b.app.reply(a);
}

#[test]
fn only_the_names_that_can_be_written() {
    let d = folder("numbered");
    put(&d, &["a.png", "a-1.png", "a-3.png", "a-4.png", "a-2-1.png", "a-2-x.png", "a-0.png", "a--1.png", "a-01.png", "a-1.jpg", "b-1.png", "a-3-2-1.png", "ba-1.png", "a-99999999999999999999999.png"]);
    let n = |path: &str, clicks: bool| Numbered { path: d.join(path), ext: "png".into(), pages: vec![2, 0, 1], clicks }.there().into_iter().collect::<Vec<_>>();
    assert_eq!(n("a.png", false), [(0, 0), (2, 0)]);
    assert_eq!(n("a.png", true), [(0, 0), (1, 1), (2, 0)]);
    // A name that ends in a number itself.
    assert_eq!(n("a-2.png", true), [(0, 0)]);
    assert_eq!(n("c.png", true), []);
    assert_eq!(Numbered { path: d.join("none/a.png"), ext: "png".into(), pages: vec![0], clicks: true }.there().len(), 0);
}

impl Bench {
    /// Exports the slide in view as a PNG, or `all` of them, with what the dialog proposes.
    pub(in crate::ui) fn export_png(&mut self, all: bool) -> Option<WindowCommand> {
        assert!(self.app.make(Action::Impress(if all { Op::Master(OpP::PngAll) } else { Op::ExportPng })).is_none());
        self.app.dialog_action(Act::Accept);
        assert!(self.app.dialog.is_none());
        self.app.show_command()
    }
}

/// Two slides, and an export of all of them asked for in one of the three ways.
fn asked(way: usize) -> (Bench, SavePurpose) {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.prepare_slides().unwrap();
    b.app.make(Action::Impress(Op::New(1)));
    b.paint();
    let o = ask(&mut b, way);
    (b, o)
}
fn ask(b: &mut Bench, way: usize) -> SavePurpose {
    let o = match way {
        0 => b.export_png(true),
        1 => {
            b.app.make(Action::Impress(Op::Drawing(OpD::Tool(DrawCmd::ImageDialog))));
            b.app.dialog_action(Act::Choose(10, 1));
            b.app.dialog_action(Act::Accept);
            b.app.show_command()
        }
        _ => {
            b.app.make(Action::Impress(Op::Master(OpP::Film)));
            b.app.dialog_action(Act::Choose(10, 1));
            b.app.dialog.as_mut().unwrap().set(12, "200");
            b.app.dialog_action(Act::Accept);
            b.app.show_command()
        }
    };
    let Some(WindowCommand::SaveAs { purpose, .. }) = o else { panic!("asks where") };
    purpose
}

#[test]
fn those_that_are_there_are_not_written_over_without_asking() {
    for way in 0..3 {
        let d = folder(&format!("numbered-{way}"));
        // The third one is of no slide, and neither slide has clicks.
        put(&d, &["p-1.png", "p-2.png", "p-3.png", "p-1-1.png"]);
        let (mut b, purpose) = asked(way);
        let id = b.app.tabs[b.app.current].id;
        b.app.handle_event(purpose.answer(id, Some(d.join("p.png"))));
        let q = b.app.prompt.as_ref().expect("asks");
        assert!(q.text.contains("2 ") && q.text.contains("p.png"), "{}", q.text);
        assert!(q.buttons[0].1 == Action::Cancelled && !b.app.is_loading());
        // Enter does not lose them, and nothing is left waiting.
        answer(&mut b, 0);
        b.wait();
        assert!(["p-1.png", "p-2.png"].iter().all(|n| mine(&d, n)), "{way}");
        // The slide in view alone, after having given up all of them.
        let Some(WindowCommand::SaveAs { purpose, .. }) = b.export_png(false) else { panic!("asks where") };
        b.app.handle_event(purpose.answer(id, Some(d.join("one.png"))));
        b.wait();
        assert!(d.join("one.png").exists() && !d.join("one-1.png").exists() && b.app.prompt.is_none(), "{way}");
        // And yes.
        let purpose = ask(&mut b, way);
        b.app.handle_event(purpose.answer(id, Some(d.join("p.png"))));
        answer(&mut b, 1);
        b.wait();
        assert!(b.app.prompt.is_none());
        assert!(!mine(&d, "p-1.png") && !mine(&d, "p-2.png") && mine(&d, "p-3.png") && mine(&d, "p-1-1.png"), "{way}: {:?}", b.app.tabs[b.app.current].note);
        // With other names nothing is asked, though there is one with the name as it was typed.
        let purpose = ask(&mut b, way);
        put(&d, &["q.png"]);
        b.app.handle_event(purpose.answer(id, Some(d.join(if way == 2 { "q" } else { "q.png" }))));
        b.wait();
        assert!(b.app.prompt.is_none() && mine(&d, "q.png") && d.join("q-2.png").exists(), "{way}");
    }
}

#[test]
fn the_one_that_the_chooser_asked_about_is_not_asked_again() {
    let d = folder("numbered-asked");
    put(&d, &["p-1.png"]);
    let (mut b, purpose) = asked(0);
    let id = b.app.tabs[b.app.current].id;
    b.app.handle_event(purpose.answer(id, Some(d.join("p-1.png"))));
    assert!(b.app.prompt.is_none() && !mine(&d, "p-1.png") && d.join("p-2.png").exists());
}

/// The name proposed was cleared and another typed: it is still a picture, and not the document saved again.
#[test]
fn a_name_without_an_extension() {
    let d = folder("numbered-bare");
    put(&d, &["photos-1.png", "one.png"]);
    let (mut b, purpose) = asked(0);
    let id = b.app.tabs[b.app.current].id;
    let title = b.app.tabs[b.app.current].title.clone();
    b.app.handle_event(purpose.answer(id, Some(d.join("photos"))));
    answer(&mut b, 1);
    b.wait();
    assert!(!mine(&d, "photos-1.png") && d.join("photos-2.png").exists());
    // The one in view, over one that the chooser has not asked about: its name was another.
    let Some(WindowCommand::SaveAs { purpose, .. }) = b.export_png(false) else { panic!("asks where") };
    b.app.handle_event(purpose.answer(id, Some(d.join("one"))));
    answer(&mut b, 0);
    assert!(mine(&d, "one.png"));
    let Some(WindowCommand::SaveAs { purpose, .. }) = b.export_png(false) else { panic!("asks where") };
    b.app.handle_event(purpose.answer(id, Some(d.join("version 2.5"))));
    b.wait();
    assert!(d.join("version 2.5.png").exists() && b.app.prompt.is_none());
    assert_eq!(b.app.tabs[b.app.current].title, title);
}
