use super::*;
use crate::clip::{Memory, Offer};
use crate::ui::tests::Bench;

fn bench() -> Bench {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    b.paint();
    b
}
fn count(b: &mut Bench) -> (usize, usize) {
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    e.ensure_masters();
    (e.num(), e.masters().iter().filter(|m| m.class == MasterKind::Master).count())
}
/// A folder of its own for the files of a test.
fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("rustyoffice-deck-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut o = vec![];
    image::write_buffer_with_format(&mut std::io::Cursor::new(&mut o), &vec![90; (w * h * 3) as usize], w, h, image::ExtendedColorType::Rgb8, image::ImageFormat::Png).unwrap();
    o
}

/// The fonts a document carries go with its tab, however many are opened and closed, and the
/// texts of those still open are not measured again.
#[test]
fn fonts_go_with_their_document() {
    use pdf_import::hostile::{embedded_font, squares, EMBEDDED};
    let c = pdf_import::to_odg(embedded_font(&squares(30), "FontFile2", "", EMBEDDED), None, &Default::default()).unwrap();
    let p = odf::slides::to_pptx(&c.odg).unwrap().bytes;
    let d = testdir::TempDir::new("own-fonts");
    let file = d.path().join("a.pptx");
    std::fs::write(&file, p).unwrap();
    // Changed, so that it is drawn with the fonts of the window.
    let open = |b: &mut Bench| {
        b.app.tabs.iter_mut().for_each(|t| t.path = d.path().join("other.pptx"));
        b.app.open(file.clone());
        b.wait();
        b.app.prepare_slides().unwrap();
        b.app.make(Action::Impress(super::super::Op::Duplicate));
        b.wait();
    };
    let mut b = Bench::new();
    open(&mut b);
    let first: Vec<_> = b.app.fonts.own().iter().map(|c| c.key).collect();
    assert!(!first.is_empty(), "its font is used");
    let text = b.app.fonts.own()[0].clone();
    let shape = b.app.fonts.shape_text(&text, "abc");
    let mut closed = vec![];
    for _ in 0..5 {
        open(&mut b);
        closed.extend(b.app.fonts.own().iter().filter(|c| !first.contains(&c.key)).map(std::sync::Arc::downgrade));
        b.app.close(1);
        b.wait();
        assert_eq!(b.app.fonts.own().iter().map(|c| c.key).collect::<Vec<_>>(), first);
    }
    assert!(closed.len() >= 5 && closed.iter().all(|c| c.strong_count() == 0), "{:?}", closed.iter().map(|c| c.strong_count()).collect::<Vec<_>>());
    assert!(std::sync::Arc::ptr_eq(&shape, &b.app.fonts.shape_text(&text, "abc")));
}
#[test]
fn ranges_of_slides() {
    assert_eq!(parse_range("1-3, 5", 6), Some(vec![0, 1, 2, 4]));
    assert_eq!(parse_range("3-1;2", 6), Some(vec![2, 1, 0]));
    assert_eq!((parse_range("7", 6), parse_range("a", 6), parse_range("0-2", 6), parse_range("", 6)), (None, None, None, Some(vec![])));
    assert_eq!(write_range(&[0, 1, 2, 4]), "1-3, 5");
}
#[test]
fn slides_from_another_file() {
    let d = folder("import");
    let mut e = Editor::blank();
    e.new_slide(Some(0), 1).unwrap();
    e.new_slide(Some(1), 1).unwrap();
    e.set_theme(3).unwrap();
    for ext in ["pptx", "odp"] {
        let b = e.bytes().unwrap();
        let path = d.join(format!("other.{ext}"));
        std::fs::write(&path, if ext == "odp" { odf::slides::from_pptx(&b).unwrap().bytes } else { b }).unwrap();
        for design in [true, false] {
            let mut b = bench();
            let Some(WindowCommand::Files(id, FilesFor::Slides)) = b.app.make(deck(DeckCmd::Import)) else { panic!("asks for a file") };
            b.app.slides_files(id, FilesFor::Slides, vec![path.clone()]);
            b.paint();
            // What is not there is not accepted.
            for bad in ["", "9", "a"] {
                b.app.dialog.as_mut().unwrap().set(RANGE, bad);
                b.app.dialog_action(Act::Accept);
                assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()), "{bad}");
            }
            b.app.dialog_action(Act::Cancel);
            b.paint();
            assert_eq!(count(&mut b), (1, 1));
            b.app.slides_files(id, FilesFor::Slides, vec![path.clone()]);
            b.paint();
            // The second one is left out in the list.
            b.app.dialog_action(Act::Choose(LIST, 1));
            assert_eq!(b.app.dialog.as_ref().unwrap().text(RANGE), "1, 3");
            if !design {
                b.app.dialog_action(Act::Toggle(DESIGN));
            }
            b.app.dialog_action(Act::Accept);
            assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
            b.paint();
            let n = count(&mut b);
            assert_eq!(n.0, 3);
            assert_eq!(n.1 > 1, design, "{ext}");
            assert_eq!(b.app.slides().unwrap().picked(), [1, 2]);
            b.app.make(Action::Undo);
            b.paint();
            assert_eq!(count(&mut b), (1, 1));
        }
    }
    // What is not a presentation is said, and nothing changes.
    let bad = d.join("bad.pptx");
    std::fs::write(&bad, b"nothing").unwrap();
    let mut b = bench();
    b.app.open_import(&bad);
    assert!(b.app.dialog.is_none() && b.app.tabs[b.app.current].note.is_some());
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn slides_go_to_another_window() {
    let mut a = bench();
    a.app.make(Action::Impress(Op::New(1)));
    a.app.make(Action::Impress(Op::Master(OpP::Theme(4))));
    a.paint();
    let v = a.app.slides().unwrap();
    v.sel.clear();
    (v.extra.picked, v.current) = (vec![0, 1], 1);
    let Some(WindowCommand::Copy(s)) = a.app.make(Action::Copy) else { panic!("nothing copied") };
    let o = Offer::new(s, a.app.take_extra());
    let mut b = bench();
    b.app.paste_from(&mut Memory(Some(o.clone())));
    b.paint();
    assert_eq!(count(&mut b), (3, 2));
    b.app.paste_from(&mut Memory(Some(o.clone())));
    assert_eq!(count(&mut b), (5, 2), "the design came with the first ones");
    let mut c = bench();
    c.app.make(Action::PasteValues);
    c.app.paste_from(&mut Memory(Some(o)));
    assert_eq!(count(&mut c), (3, 1), "with the design there is");
    assert!(!c.app.values_only);
    // Damaged bytes do nothing.
    assert_eq!(b.app.paste_slides_from(&[MAGIC, b"xx"].concat()), Some(false));
    assert_eq!(b.app.paste_slides_from(b"xx"), None);
}
#[test]
fn masters_in_their_view() {
    let mut b = bench();
    b.app.make(deck(DeckCmd::NewMaster));
    b.paint();
    assert_eq!(count(&mut b), (1, 2));
    assert!(b.app.slides().unwrap().in_master());
    b.app.make(deck(DeckCmd::RenameMaster));
    b.app.dialog.as_mut().unwrap().set(NAME, "Mine");
    b.app.dialog_action(Act::Accept);
    b.paint();
    assert!(b.app.slides().unwrap().master_status().unwrap().contains("Mine"));
    b.app.make(deck(DeckCmd::MasterMenu));
    b.paint();
    // Undone while it is in view: another one is shown.
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(count(&mut b), (1, 1));
    let v = b.app.slides().unwrap();
    assert!(v.master_status().is_some());
    b.app.make(Action::Redo);
    b.app.make(deck(DeckCmd::CopyMaster));
    b.paint();
    assert_eq!(count(&mut b), (1, 3));
    b.app.make(deck(DeckCmd::DeleteMaster));
    b.paint();
    assert_eq!(count(&mut b), (1, 2));
}
#[test]
fn fields_pictures_albums_and_summary() {
    let d = folder("album");
    let mut b = bench();
    let shapes = |b: &mut Bench| b.app.slides().unwrap().shapes().len();
    let n = shapes(&mut b);
    b.app.make(deck(DeckCmd::Field(2)));
    b.paint();
    assert_eq!(shapes(&mut b), n + 1);
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(shapes(&mut b), n);
    // While writing, it goes where the cursor is.
    b.app.make(Action::Impress(Op::TextBox));
    b.paint();
    b.app.make(deck(DeckCmd::Field(0)));
    b.paint();
    assert_eq!(shapes(&mut b), n + 1);
    let v = b.app.slides().unwrap();
    assert!(v.text.as_ref().unwrap().cur.i >= 8);
    v.leave_text();
    // Another picture.
    let files: Vec<PathBuf> = (0..3).map(|k| d.join(format!("p{k}.png"))).collect();
    for f in &files {
        std::fs::write(f, png(40, 20)).unwrap();
    }
    b.app.make(deck(DeckCmd::ChangePicture));
    assert!(b.app.tabs[b.app.current].note.is_some());
    let id = b.app.tabs[b.app.current].id;
    b.app.slides_image(id, files[0].clone());
    b.paint();
    let shape = b.app.slides().unwrap().sel[0];
    let Some(WindowCommand::Image(_)) = b.app.make(deck(DeckCmd::ChangePicture)) else { panic!("asks for a file") };
    std::fs::write(&files[1], png(30, 30)).unwrap();
    b.app.slides_image(id, files[1].clone());
    b.paint();
    let v = b.app.slides().unwrap();
    let c = v.shape(shape).unwrap().bbox;
    assert!((c[2] - c[3]).abs() < 0.1, "square now: {c:?}");
    // An SVG goes as a picture of its shapes, not as new shapes.
    let svg = d.join("a.svg");
    std::fs::write(&svg, r##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="20"><rect width="80" height="20" fill="#ff0000"/></svg>"##).unwrap();
    let n = shapes(&mut b);
    b.app.make(deck(DeckCmd::ChangePicture));
    b.app.slides_image(id, svg);
    b.paint();
    assert_eq!(shapes(&mut b), n);
    let c = b.app.slides().unwrap().shape(shape).unwrap().bbox;
    assert!(c[2] > c[3] * 3., "{c:?}");
    // An album.
    b.app.slides_files(id, FilesFor::Album, files.clone());
    b.app.dialog_action(Act::Cancel);
    assert_eq!(count(&mut b).0, 1);
    for (k, slides) in [(0, 3), (2, 1)] {
        b.app.slides_files(id, FilesFor::Album, files.clone());
        b.app.dialog_action(Act::Choose(PER_SLIDE, k));
        b.app.dialog_action(Act::Accept);
        b.paint();
        assert_eq!((count(&mut b).0, shapes(&mut b)), (1 + slides, 3 / slides));
        b.app.make(Action::Undo);
        b.paint();
        assert_eq!(count(&mut b).0, 1);
    }
    b.app.slides_files(id, FilesFor::Album, files);
    b.app.dialog_action(Act::Choose(PER_SLIDE, 1));
    b.app.dialog_action(Act::Toggle(NAMES));
    b.app.dialog_action(Act::Accept);
    b.paint();
    assert_eq!(count(&mut b).0, 3);
    assert_eq!(shapes(&mut b), 4, "two pictures and their names");
    b.app.make(Action::Undo);
    assert_eq!(count(&mut b).0, 1);
    b.app.make(deck(DeckCmd::Summary));
    assert_eq!(count(&mut b).0, 1, "no slide has a title");
    std::fs::remove_dir_all(d).unwrap();
}

/// Pages of a PDF go into another one opened as a drawing: the way to join them.
#[test]
fn pages_of_another_pdf() {
    let d = testdir::TempDir::new("deck-pages");
    let (a, z) = (d.join("a.pdf"), d.join("z.pdf"));
    std::fs::write(&a, include_bytes!("../../../../pdf_import/tests/fixtures/libreoffice-draw.pdf")).unwrap();
    std::fs::write(&z, include_bytes!("../../../../pdf_import/tests/fixtures/libreoffice-form.pdf")).unwrap();
    let mut b = Bench::new();
    b.app.open(a.clone());
    b.wait();
    b.paint();
    let n = b.app.slides().unwrap().num();
    let Some(WindowCommand::Files(id, FilesFor::Pages)) = b.app.make(deck(DeckCmd::Pages)) else { panic!("asks for a file") };
    b.app.slides_files(id, FilesFor::Pages, vec![z.clone()]);
    b.wait_for(|e| matches!(e, Event::Pages(..)));
    b.paint();
    assert_eq!(b.app.dialog.as_ref().unwrap().text(RANGE), "1");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
    b.paint();
    assert_eq!(b.app.slides().unwrap().num(), n + 1);
    assert_eq!(b.app.slides().unwrap().picked(), [1]);
    // Whole when saved as a drawing, with the fonts it came with.
    let bytes = b.app.slides().unwrap().editor.as_mut().unwrap().bytes().unwrap();
    let (odg, _) = crate::formats::for_saving(&d.join("a.odg"), &a, bytes).unwrap();
    let back = odf::slides::to_pptx(&odg).unwrap();
    let mut e = Editor::new(back.bytes).unwrap();
    assert_eq!(e.num(), n + 1);
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let parts: Vec<String> = q.names().map(String::from).collect();
    let xml: Vec<String> = parts.iter().filter(|p| p.starts_with("ppt/slides/slide") && p.ends_with(".xml")).map(|p| String::from_utf8(q.part(p).unwrap()).unwrap()).collect();
    let pres = String::from_utf8(q.part("ppt/presentation.xml").unwrap()).unwrap();
    assert!(xml.iter().any(|x| x.contains("Ada")), "{xml:#?}");
    for f in xml.iter().flat_map(|x| x.split("typeface=\"").skip(1)).filter_map(|s| s.split('"').next()).filter(|f| f.contains("(PDF")) {
        assert!(pres.contains(&format!("typeface=\"{f}\"")), "{f} is not in the file");
    }
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(b.app.slides().unwrap().num(), n);
    // What cannot be read is said; and a dialog opened meanwhile is left alone.
    let bad = d.join("bad.pdf");
    std::fs::write(&bad, b"nothing").unwrap();
    b.app.slides_files(id, FilesFor::Pages, vec![bad]);
    b.wait_for(|e| matches!(e, Event::Pages(..)));
    assert!(b.app.dialog.is_none() && b.app.tabs[b.app.current].note.is_some());
    b.app.slides_files(id, FilesFor::Pages, vec![z]);
    b.app.make(deck(DeckCmd::GoTo));
    assert!(b.app.dialog.is_some());
    b.wait_for(|e| matches!(e, Event::Pages(..)));
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.text(RANGE).is_empty()) && b.app.tabs[b.app.current].note.is_some());
}
/// The slides are seen in small, drawn as they come into view; the arrows go along them and the space marks.
#[test]
fn slides_to_choose_are_seen() {
    let d = testdir::TempDir::new("deck-previews");
    let mut e = Editor::blank();
    for k in 1..60 {
        e.new_slide(Some(k - 1), 1).unwrap();
    }
    let path = d.join("other.pptx");
    std::fs::write(&path, e.bytes().unwrap()).unwrap();
    let mut b = bench();
    b.app.open_import(&path);
    b.app.dialog.as_mut().unwrap().focus = LIST;
    let pictures = |b: &mut Bench| {
        let t = b.app.theme();
        let mut o = vec![];
        b.app.paint_dialog(&mut o, 1100., 800., t);
        let v: Vec<_> = o.iter().filter_map(|c| if let Command::Image { data, .. } = c { Some(data.clone()) } else { None }).collect();
        (v, o.iter().filter(|c| matches!(c, Command::Clip { .. })).count())
    };
    assert_eq!(pictures(&mut b).0.len(), 0, "the window does not wait for them");
    let all = |b: &mut Bench, n: usize| {
        for _ in 0..40 {
            if pictures(b).0.len() >= n {
                break;
            }
            b.wait_for(|e| matches!(e, Event::Painted));
        }
        pictures(b).0
    };
    let first = all(&mut b, 9);
    assert!(first.len() == 9, "{}: only those in view", first.len());
    assert!(first.iter().all(|p| p.starts_with(b"\x89PNG")));
    let key = |b: &mut Bench, k: Key| {
        b.app.dialog_key(k, Mods::default(), (k == Key::Char(' ')).then_some(" "));
        pictures(b);
        b.app.dialog.as_ref().unwrap().choice(LIST)
    };
    let all_of_them = b.app.dialog.as_ref().unwrap().text(RANGE).to_string();
    let mut at = vec![];
    for k in [Key::Right, Key::Down, Key::Left, Key::End, Key::Up, Key::Home] {
        at.push(key(&mut b, k));
    }
    assert_eq!(at, [1, 4, 3, 59, 56, 0]);
    assert_eq!(b.app.dialog.as_ref().unwrap().text(RANGE), all_of_them, "going along them changes nothing");
    key(&mut b, Key::Right);
    key(&mut b, Key::Char(' '));
    assert_eq!(b.app.dialog.as_ref().unwrap().text(RANGE), "1, 3-60");
    // Far away there are others, and the first ones are still there.
    key(&mut b, Key::End);
    assert_eq!(all(&mut b, 6).len(), 6, "the last two rows");
    b.app.dialog.as_mut().unwrap().set(RANGE, "60");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    assert_eq!(count(&mut b).0, 2);
}
#[test]
fn an_album_goes_in_the_order_of_its_numbers() {
    let mut v = ["Beach 10.jpg", "beach 2.jpg", "beach 007.jpg", "alps.jpg", "beach.jpg", "beach 99999999999999999999999.jpg"];
    v.sort_by_cached_key(|n| in_order(n));
    assert_eq!(v, ["alps.jpg", "beach 2.jpg", "beach 007.jpg", "Beach 10.jpg", "beach 99999999999999999999999.jpg", "beach.jpg"]);
}
