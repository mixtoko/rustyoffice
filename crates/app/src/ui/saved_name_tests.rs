use super::super::tests::Bench;
use super::*;
use document::edit::FieldKind;

fn bench(slides: bool) -> Bench {
    let mut b = Bench::new();
    if slides {
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        b.paint();
        let View::Slides(v) = &mut b.app.tabs[0].view else { panic!() };
        let e = v.editor.as_mut().unwrap();
        let id = e.insert_text_box(0, [100., 300., 600., 50.]).unwrap();
        let z = ::presentation::edit::BodyPos::default();
        e.insert_field(0, id, 0, z, z, ::presentation::edit::TextField::File, &[]).unwrap();
    } else {
        b.app.new_document();
        b.app.edit_word(|e, s| e.insert_field_of_kind(s, FieldKind::FileName, 1, 1));
    }
    b.paint();
    b
}
/// The parts of a file, one after the other.
fn text(path: &Path) -> String {
    let mut q = ooxml::Package::from_bytes(std::fs::read(path).unwrap()).unwrap();
    ["word/document.xml", "ppt/slides/slide1.xml", "content.xml"].iter().filter_map(|n| q.part(n).ok()).map(|b| String::from_utf8(b.to_vec()).unwrap()).collect()
}
/// What the open document says.
fn seen(b: &mut Bench) -> String {
    match &mut b.app.tabs[0].view {
        View::Word(v) => v.editor().unwrap().doc.field_data.path.as_deref().unwrap_or_default().rsplit(['/', '\\']).next().unwrap().to_string(),
        View::Slides(v) => v.editor.as_mut().unwrap().draw(0, &mut Fonts::default()).unwrap().0.text(),
        _ => panic!(),
    }
}

/// Saved with another name, the file has it from the first time; a copy says its own name, and what is open
/// goes on saying the one it has.
#[test]
fn a_file_says_the_name_it_is_saved_with() {
    for (slides, own, other) in [(false, "docx", "odt"), (true, "pptx", "odp")] {
        let d = testdir::TempDir::new("saved-name");
        std::fs::create_dir_all(&d).unwrap();
        let mut b = bench(slides);
        let id = b.app.tabs[0].id;
        let save = |b: &mut Bench, name: &str| {
            let path = d.join(name);
            b.app.save_to(id, path.clone());
            b.app.finish_saving();
            b.paint();
            text(&path)
        };
        for name in [format!("first.{own}"), format!("second.{own}"), format!("third.{other}"), format!("fourth.{own}")] {
            let t = save(&mut b, &name);
            assert!(t.contains(&name), "{name}: {t}");
            assert!(!["first.", "second.", "third."].iter().any(|n| !name.starts_with(n) && t.contains(n)), "{name}: {t}");
            assert!(seen(&mut b).contains(&name));
        }
        let now = format!("fourth.{own}");
        for name in [format!("copy.{own}"), format!("copy.{other}")] {
            let path = d.join(&name);
            b.app.save_copy_to(id, path.clone());
            b.app.finish_saving();
            b.paint();
            let t = text(&path);
            assert!(t.contains(&name) && !t.contains("fourth"), "{name}: {t}");
            assert!(seen(&mut b).contains(&now) && !b.app.tabs[0].is_modified());
        }
        b.app.export_pdf(d.join("printed.pdf"));
        assert!(seen(&mut b).contains(&now));
        // It could not be written: it is still the one it was.
        b.app.save_to(id, d.join("nowhere").join(format!("lost.{own}")));
        assert!(seen(&mut b).contains(&now));
        let t = save(&mut b, &now);
        assert!(t.contains(&now) && !t.contains("copy.") && !t.contains("lost."), "{t}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
/// An RTF is made before it is asked what it leaves out.
#[test]
fn also_an_rtf() {
    let d = testdir::TempDir::new("saved-name-rtf");
    std::fs::create_dir_all(&d).unwrap();
    let mut b = bench(false);
    let id = b.app.tabs[0].id;
    let docx = d.join("letter.docx");
    b.app.save_to(id, docx);
    b.app.finish_saving();
    let path = d.join("other.rtf");
    b.app.save_copy_to(id, path.clone());
    b.app.finish_saving();
    let t = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
    assert!(t.contains("other.rtf") && !t.contains("letter.docx"), "{t}");
    assert!(seen(&mut b).contains("letter.docx"));
    let _ = std::fs::remove_dir_all(&d);
}
