use super::*;
use crate::ui::tests::Bench;

fn three() -> Bench {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.prepare_slides().unwrap();
    b.app.make(Action::Impress(Op::New(1)));
    b.app.make(Action::Impress(Op::New(1)));
    b.paint();
    b
}

#[test]
fn from_the_menu_to_the_file() {
    let d = testdir::TempDir::new("film-dialog");
    std::fs::create_dir_all(d.path()).unwrap();
    let mut b = three();
    let id = b.app.tabs[b.app.current].id;
    let set = |b: &mut Bench, id: u8, s: &str| b.app.dialog.as_mut().unwrap().set(id, s);
    b.app.make(Action::Impress(Op::Master(OpP::Film)));
    b.paint();
    assert_eq!(b.app.dialog.as_ref().unwrap().text(SLIDES), "1-3");
    // What is out of place is said, and nothing is asked.
    for (field, bad, good) in [(WIDTH, "4000", "200"), (HOLD, "0", "0,5"), (SLIDES, "7", "1, 3")] {
        set(&mut b, field, bad);
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.as_ref().unwrap().note.is_some(), "{field}");
        set(&mut b, field, good);
    }
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    let Some(WindowCommand::SaveAs { name, purpose, .. }) = b.app.show_command() else { panic!("asks where") };
    assert!(name.ends_with(".gif") && purpose == SavePurpose::Film && b.app.show_command().is_none());
    // Without its extension it gets it, and what is there already is not replaced without asking.
    let file = d.path().join("a.gif");
    std::fs::write(&file, b"before").unwrap();
    b.app.handle_event(purpose.answer(id, Some(d.path().join("a"))));
    assert!(b.app.prompt.is_some() && !b.app.is_loading());
    b.app.reply(b.app.prompt.as_ref().unwrap().buttons[1].1.clone());
    b.wait();
    let im = image::open(&file).unwrap();
    assert_eq!((im.width(), im.height()), (200, 113));
    let t = &b.app.tabs[b.app.current];
    assert!(t.note.as_ref().unwrap().contains("a.gif") && t.filming.is_none() && t.conversion.is_none());
    assert!(!t.is_modified() || t.path.as_os_str().is_empty());
}

#[test]
fn pictures_have_their_own_size_and_it_can_be_stopped() {
    let d = testdir::TempDir::new("film-dialog-steps");
    std::fs::create_dir_all(d.path()).unwrap();
    let mut b = three();
    let id = b.app.tabs[b.app.current].id;
    b.app.make(Action::Impress(Op::Master(OpP::Film)));
    b.app.dialog_action(Act::Choose(WHAT, 2));
    b.paint();
    assert_eq!(b.app.dialog.as_ref().unwrap().text(WIDTH), "1920");
    b.app.dialog.as_mut().unwrap().set(WIDTH, "300");
    b.app.dialog_action(Act::Choose(WHAT, 1));
    assert_eq!(b.app.dialog.as_ref().unwrap().text(WIDTH), "300");
    b.app.dialog_action(Act::Accept);
    let Some(WindowCommand::SaveAs { purpose, .. }) = b.app.show_command() else { panic!("asks where") };
    b.app.handle_event(purpose.answer(id, Some(d.path().join("p.png"))));
    b.wait();
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 3);
    assert!(b.app.tabs[b.app.current].note.as_ref().unwrap().contains('3'));
    // Stopped at once: it says so.
    b.app.make(Action::Impress(Op::Master(OpP::Film)));
    b.app.dialog_action(Act::Accept);
    let Some(WindowCommand::SaveAs { purpose, .. }) = b.app.show_command() else { panic!("asks where") };
    b.app.handle_event(purpose.answer(id, Some(d.path().join("b.gif"))));
    b.app.make(Action::Cancel);
    b.wait();
    assert!(b.app.tabs[b.app.current].note.as_ref().unwrap().contains("cancelada") || d.path().join("b.gif").exists());
    // A name not given leaves nothing waiting.
    b.app.make(Action::Impress(Op::Master(OpP::Film)));
    b.app.dialog_action(Act::Accept);
    let Some(WindowCommand::SaveAs { purpose, .. }) = b.app.show_command() else { panic!("asks where") };
    b.app.handle_event(purpose.answer(id, None));
    assert!(!b.app.is_loading() && b.app.show_command().is_none());
}

#[test]
fn a_video_from_its_own_order() {
    let d = testdir::TempDir::new("film-dialog-video");
    std::fs::create_dir_all(d.path()).unwrap();
    let mut b = three();
    let id = b.app.tabs[b.app.current].id;
    b.app.make(Action::Impress(Op::Master(OpP::Video)));
    b.paint();
    assert_eq!(b.app.dialog.as_ref().unwrap().text(WIDTH), "1920");
    b.app.dialog.as_mut().unwrap().set(WIDTH, "201");
    b.app.dialog.as_mut().unwrap().set(HOLD, "0,5");
    b.app.dialog_action(Act::Choose(RATE, 0));
    b.app.dialog_action(Act::Accept);
    let Some(WindowCommand::SaveAs { name, purpose, .. }) = b.app.show_command() else { panic!("asks where") };
    assert!(name.ends_with(".mp4"));
    b.app.handle_event(purpose.answer(id, Some(d.path().join("a"))));
    b.wait();
    // Even sizes, and fifteen frames a second for a second and a half.
    let s = std::fs::read_to_string(d.path().join("a.mp4")).unwrap();
    assert!(s.starts_with("200x112 15 false Mp4") || s.starts_with("202x114 15 false Mp4") || s.starts_with("202x112 15 false Mp4"), "{s}");
    let frames: u64 = crate::movie::tests::read(&d.path().join("a.mp4")).0.iter().map(|f| f.0).sum();
    assert!((22..=23).contains(&frames), "{frames}");
    assert!(b.app.tabs[b.app.current].note.as_ref().unwrap().contains("a.mp4"));
}
