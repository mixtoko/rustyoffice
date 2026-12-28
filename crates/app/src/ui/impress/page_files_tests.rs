use super::super::deck::{deck, DeckCmd};
use super::*;
use crate::ui::tests::Bench;

/// A drawing of `n` pages, each with a text that says which one it is.
fn pages(n: usize) -> Bench {
    let mut b = Bench::new();
    b.app.new_drawing();
    b.paint();
    b.app.with_slides(|v, _| {
        let e = v.editor.as_mut().unwrap();
        for i in 0..n {
            if i > 0 {
                e.new_slide(Some(i - 1), 0)?;
            }
            let id = e.insert_shape(i, 0, [50., 50., 200., 60.])?;
            e.write(i, id, 0, Default::default(), Default::default(), &format!("Leaf{}", i + 1), &[])?;
        }
        Ok(())
    });
    b.paint();
    b
}
/// What the pages of a PDF say.
fn leaves(f: &Path) -> Vec<String> {
    let c = pdf_import::to_odg(std::fs::read(f).unwrap(), None, &Default::default()).unwrap();
    let x = odf::slides::to_pptx(&c.odg).unwrap().bytes;
    let mut e = Editor::new(x).unwrap();
    (0..e.num()).map(|i| e.draw(i, &mut Fonts::default()).unwrap().0.text().trim().to_string()).collect()
}

#[test]
fn a_page_turns_in_a_drawing_only() {
    let mut b = pages(2);
    let (w, h) = b.app.slides().unwrap().sizes();
    b.app.make(deck(DeckCmd::TurnPage(true)));
    b.paint();
    let v = b.app.slides().unwrap();
    assert_eq!((v.sizes(), v.size_of(1)), ((h, w), (w, h)));
    let s = &v.shapes()[0];
    assert!((s.rotation - 90.).abs() < 0.1 && (s.bbox[0] + 100. - (h - 80.)).abs() < 1. && (s.bbox[1] + 30. - 150.).abs() < 1., "{:?}", s.bbox);
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(b.app.slides().unwrap().sizes(), (w, h));
    b.app.new_presentation();
    b.paint();
    let before = b.app.slides().unwrap().sizes();
    b.app.make(deck(DeckCmd::TurnPage(true)));
    assert_eq!(b.app.slides().unwrap().sizes(), before);
}
#[test]
fn some_pages_to_a_pdf_or_a_drawing() {
    let dir = testdir::TempDir::new("page-files-one");
    let mut b = pages(4);
    b.app.make(deck(DeckCmd::Extract));
    b.paint();
    b.app.dialog.as_mut().unwrap().fields.insert(RANGE, crate::text_field::TextField::new("3-2, 9"));
    b.app.make(Action::Dialog(Act::Accept));
    assert!(b.app.dialog.as_ref().unwrap().note.is_some());
    b.app.dialog.as_mut().unwrap().fields.insert(RANGE, crate::text_field::TextField::new("3-2"));
    b.app.make(Action::Dialog(Act::Accept));
    assert!(b.app.dialog.is_none());
    let Some(WindowCommand::SaveAs { id, name, .. }) = b.app.show_command() else { panic!("no chooser") };
    assert!(name.ends_with(" 3-2.pdf"), "{name}");
    let f = dir.join("two.pdf");
    b.app.handle_event(Event::Save(id, Some(f.clone())));
    b.wait_for(|e| matches!(e, Event::Pdf(..)));
    assert_eq!(leaves(&f), ["Leaf3", "Leaf2"]);
    // What was chosen is not kept for the next one.
    assert!(b.app.imp.pending.is_none() && b.app.show_command().is_none());
    b.app.make(deck(DeckCmd::Extract));
    b.app.dialog.as_mut().unwrap().fields.insert(RANGE, crate::text_field::TextField::new("4"));
    b.app.make(Action::Dialog(Act::Choose(WHERE, 1)));
    b.app.make(Action::Dialog(Act::Accept));
    b.paint();
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().unwrap().note);
    assert_eq!((b.app.tabs.len(), b.app.current), (2, 1));
    let v = b.app.slides().unwrap();
    assert!(v.is_drawing() && v.num() == 1);
    assert_eq!(v.editor.as_mut().unwrap().draw(0, &mut Fonts::default()).unwrap().0.text().trim(), "Leaf4");
    assert!(b.app.tabs[1].is_modified(), "it is nowhere yet");
}
#[test]
fn split_in_several_that_write_over_nothing() {
    let dir = testdir::TempDir::new("page-files-several");
    let mut b = pages(10);
    let base = b.app.tabs[0].title.clone();
    let there = dir.join(format!("{base} 01-04.pdf"));
    std::fs::write(&there, "mine").unwrap();
    let split = |b: &mut Bench, groups: Option<&str>| {
        b.app.make(deck(DeckCmd::Split));
        b.paint();
        match groups {
            Some(g) => {
                b.app.make(Action::Dialog(Act::Choose(HOW, 1)));
                b.app.dialog.as_mut().unwrap().fields.insert(GROUPS, crate::text_field::TextField::new(g));
            }
            None => _ = b.app.dialog.as_mut().unwrap().fields.insert(EVERY, crate::text_field::TextField::new("4")),
        }
        b.paint();
        b.app.make(Action::Dialog(Act::Accept));
        let Some(WindowCommand::Files(id, FilesFor::Parts)) = b.app.show_command() else { panic!("no chooser") };
        assert!(b.app.show_command().is_none());
        b.app.handle_event(Event::Files(id, FilesFor::Parts, vec![dir.to_path_buf()]));
        b.wait_for(|e| matches!(e, Event::Parts(..)));
        assert!(b.app.tabs[0].conversion.is_none());
    };
    split(&mut b, None);
    assert_eq!(std::fs::read(&there).unwrap(), b"mine");
    assert_eq!(leaves(&dir.join(format!("{base} 01-04 (2).pdf"))), ["Leaf1", "Leaf2", "Leaf3", "Leaf4"]);
    assert_eq!(leaves(&dir.join(format!("{base} 09-10.pdf"))), ["Leaf9", "Leaf10"]);
    split(&mut b, Some("7; 1-2"));
    assert_eq!(leaves(&dir.join(format!("{base} 07.pdf"))), ["Leaf7"]);
    assert_eq!(leaves(&dir.join(format!("{base} 01-02.pdf"))), ["Leaf1", "Leaf2"]);
    assert_eq!(std::fs::read_dir(&*dir).unwrap().count(), 6);
    // Nothing senseless is made.
    for (k, bad) in [(EVERY, "0"), (EVERY, "x"), (GROUPS, ""), (GROUPS, "1-99")] {
        let d = Split { n: 10, groups: k == GROUPS, secret: false };
        b.app.open_dialog(Box::new(d), vec![(k, bad.into())], k);
        b.app.make(Action::Dialog(Act::Accept));
        assert!(b.app.dialog.take().unwrap().note.is_some() && b.app.show_command().is_none(), "{bad}");
    }
}
/// Hidden pages are chosen like the others, alone too.
#[test]
fn hidden_pages_come_out_if_chosen() {
    let dir = testdir::TempDir::new("page-files-hidden");
    let mut b = pages(4);
    b.app.with_slides(|v, _| v.editor.as_mut().unwrap().hide(1, true));
    let base = b.app.tabs[0].title.clone();
    for (range, want) in [("1-3", vec!["Leaf1", "Leaf2", "Leaf3"]), ("2", vec!["Leaf2"])] {
        b.app.make(deck(DeckCmd::Extract));
        b.app.dialog.as_mut().unwrap().fields.insert(RANGE, crate::text_field::TextField::new(range));
        b.app.make(Action::Dialog(Act::Accept));
        let Some(WindowCommand::SaveAs { id, .. }) = b.app.show_command() else { panic!("no chooser") };
        let f = dir.join("some.pdf");
        b.app.handle_event(Event::Save(id, Some(f.clone())));
        b.wait_for(|e| matches!(e, Event::Pdf(..)));
        assert_eq!(leaves(&f), want);
        std::fs::remove_file(f).unwrap();
    }
    // In another drawing it is still hidden, and still there.
    b.app.pages_in_a_drawing(&[1, 2]).unwrap();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    assert_eq!((e.num(), e.hidden(0), e.hidden(1)), (2, true, false));
    b.app.choose(0);
    let id = b.app.tabs[0].id;
    b.app.slides().unwrap().extra.pages_out = Some(PagesOut::Asked(vec![vec![0], vec![1], vec![2, 3]]));
    b.app.write_parts(id, dir.to_path_buf());
    b.wait_for(|e| matches!(e, Event::Parts(..)));
    assert_eq!(leaves(&dir.join(format!("{base} 2.pdf"))), ["Leaf2"]);
    assert_eq!(leaves(&dir.join(format!("{base} 3-4.pdf"))), ["Leaf3", "Leaf4"]);
}
/// A file that takes the name while the PDF is made stays, and what fails says how far it went.
#[test]
fn what_appears_meanwhile_is_not_written_over() {
    let dir = testdir::TempDir::new("page-files-race");
    let mut b = pages(2);
    let job = |b: &mut Bench, v: Vec<usize>| {
        let mut t = b.app.job_of_all().unwrap();
        t.choice = Choice::List(v);
        t
    };
    let stop = AtomicBool::new(false);
    std::fs::write(dir.join("x.pdf"), "mine").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(dir.join("nowhere"), dir.join("x (2).pdf")).unwrap();
    let t = job(&mut b, vec![0]);
    let f = write_part(t, "x", &dir, "x", &stop).unwrap();
    assert_eq!(leaves(&f), ["Leaf1"]);
    assert_eq!(std::fs::read(dir.join("x.pdf")).unwrap(), b"mine");
    assert!(!dir.join("nowhere").exists());
    // One that fails leaves nothing.
    let before = std::fs::read_dir(&*dir).unwrap().count();
    let t = job(&mut b, vec![77]);
    assert!(write_part(t, "x", &dir, "y", &stop).is_err());
    assert_eq!(std::fs::read_dir(&*dir).unwrap().count(), before);
    let id = b.app.tabs[0].id;
    b.app.slides().unwrap().extra.pages_out = Some(PagesOut::Asked(vec![vec![0], vec![77], vec![1]]));
    b.app.write_parts(id, dir.to_path_buf());
    b.wait_for(|e| matches!(e, Event::Parts(..)));
    let note = b.app.tabs[0].note.clone().unwrap();
    assert!(note.contains("Guardados: 1 de 3"), "{note}");
}
/// The name of a file says its pages, and not only from the first to the last one.
#[test]
fn a_name_says_which_pages_there_are() {
    let said = |r: &str, n| said(&parse_range(r, n).unwrap(), n);
    assert_eq!([said("1,3-5", 7), said("2, 6", 7), said("2-4", 7), said("3", 7), said("1-7", 7)], ["1,3-5", "2,6", "2-4", "3", "1-7"]);
    // In the order they were asked for, and with the digits that put the files in order.
    assert_eq!([said("5-3, 7", 7), said("1,3-5", 12), said("4,3", 7)], ["5-3,7", "01,03-05", "4-3"]);
    let odd: Vec<String> = (1..100).step_by(2).map(|k| k.to_string()).collect();
    let s = said(&odd.join(","), 100);
    assert!(s.starts_with("001,003,005,") && s.ends_with('…') && s.len() < 45, "{s}");
    for v in [vec![0, 2, 3], (0..500).step_by(3).collect()] {
        for base in ["siete", &"ñ".repeat(200)] {
            let s = name_of(base, &v, 500);
            assert!(s.contains(" 001,00") && s.len() < 235 && crate::platform::rules::file_name(&s, true) == s, "{s}");
        }
    }
}
