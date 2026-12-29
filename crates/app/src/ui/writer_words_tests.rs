//! Words chosen with the mouse and the keyboard, cut and pasted; what is seen after a break, under a
//! wrong word and in the gallery of styles.
use super::tests::Bench;
use super::*;
use crate::clip::{Memory, Offer};
use crate::word_view::spelling::misspelling_spans;
use document::edit::{NewShape, ShapeKind, TextPos};
use writer_layout::Am;

fn doc(t: &str) -> Bench {
    let mut b = Bench::new();
    b.app.spell.rev.lock().unwrap().with_dictionary("es-ES", crate::word_view::spelling::tests::dictionary());
    b.app.spell.autocorrect = true;
    b.app.make(Action::NewDocument);
    b.app.edit_word(|e, s| e.write(s, t, &[]));
    b.paint();
    b
}
fn vw(b: &mut Bench) -> &mut WordView {
    b.app.text_view().expect("a document")
}
fn text(b: &mut Bench) -> String {
    let e = vw(b).editor().unwrap();
    e.logical(e.start().p)
}
fn choose(b: &mut Bench, from: u32, to: u32) {
    b.app.edit_word(|e, _| {
        let p = e.start().p;
        Ok((TextPos { p, i: from }, TextPos { p, i: to }))
    });
}
/// Double click on the middle of what the page says first.
fn double_click(b: &mut Bench, word: &str) {
    b.paint();
    let v = vw(b);
    let (q, i) = v.pages[0].texts.iter().enumerate().find_map(|(q, t)| Some((q, t.shape.text.find(word)?))).expect("the word");
    let (g, k) = (&v.pages[0], v.k());
    let t = &g.texts[q];
    let x = t.x + t.shape.x_of(i + 1) * t.size;
    let o = v.origin(0);
    let (x, y) = (o.0 + x * k, o.1 + (t.y + t.h / 2.) * k);
    b.app.move_to(x, y);
    b.app.press(x, y, Mods::default(), 2);
    b.app.release(x, y);
    b.paint();
}
fn take(b: &mut Bench, a: Action) -> Memory {
    let Some(WindowCommand::Copy(s)) = b.app.make(a) else { panic!("nothing copied") };
    b.paint();
    Memory(Some(Offer::new(s, b.app.take_extra())))
}

#[test]
fn a_double_click_takes_the_word_alone() {
    let mut b = doc("El gato, (azul) corre l'aigua.");
    for w in ["gato", "azul", "corre", "aigua"] {
        double_click(&mut b, w);
        let now = vw(&mut b).copy();
        assert_eq!(now, if w == "aigua" { "l'aigua" } else { w });
    }
    // And the arrows.
    choose(&mut b, 3, 3);
    b.app.key(Key::Right, Mods { ctrl: true, shift: true, alt: false }, None);
    b.paint();
    assert_eq!(vw(&mut b).copy(), "gato");
}

/// By the way that the window takes, which is the one of the clipboard; in one step each.
#[test]
fn a_word_cut_and_pasted_has_its_spaces() {
    let mut b = doc("Uno dos tres");
    double_click(&mut b, "dos");
    let mut m = take(&mut b, Action::Cut);
    assert_eq!(text(&mut b), "Uno tres");
    choose(&mut b, 8, 8);
    b.app.paste_from(&mut m);
    assert_eq!(text(&mut b), "Uno tres dos");
    b.app.make(Action::Undo);
    assert_eq!(text(&mut b), "Uno tres");
    // Inside a word nothing is put.
    choose(&mut b, 1, 1);
    b.app.paste_from(&mut m);
    assert_eq!(text(&mut b), "Udosno tres");
    // In another document, too.
    let mut o = doc("casa");
    o.app.paste_from(&mut m);
    assert_eq!(text(&mut o), "casa dos");
    // Half a word is not a word.
    choose(&mut b, 0, 2);
    let mut m = take(&mut b, Action::Copy);
    let mut o = doc("casa");
    o.app.paste_from(&mut m);
    assert_eq!(text(&mut o), "casaUd");
}

#[test]
fn a_deleted_word_leaves_one_space() {
    for k in [Key::Delete, Key::Backspace] {
        let mut b = doc("Uno dos tres");
        double_click(&mut b, "dos");
        b.key(k, false);
        assert_eq!(text(&mut b), "Uno tres");
        b.app.make(Action::Undo);
        assert_eq!(text(&mut b), "Uno dos tres");
        // Not if it is turned off.
        b.app.spell.auto.rules.word_spaces = false;
        double_click(&mut b, "dos");
        b.key(k, false);
        assert_eq!(text(&mut b), "Uno  tres");
    }
}

fn type_in(b: &mut Bench, t: &str) {
    for c in t.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.paint();
}
/// What is written in the place of a word has the space that went with it, also with the clipboard and with the changes tracked.
#[test]
fn another_word_in_the_place_of_one() {
    for tracked in [false, true] {
        for how in [Action::Backspace, Action::Cut] {
            let mut b = doc("Uno dos tres");
            if tracked {
                b.app.make(Action::Writer(writer::Extra::Track));
            }
            // Without what is struck out.
            let seen = |b: &mut Bench| {
                let mut t = String::new();
                document::paragraphs(&vw(b).document().unwrap().sections[0].blocks, &mut |p| {
                    for r in p.chunks.iter().filter(|r| r.prop.change.as_ref().is_none_or(|v| v.kind != document::RevisionKind::Deleted)) {
                        if let document::RunContent::Text(s) = &r.content {
                            t += s;
                        }
                    }
                });
                t
            };
            double_click(&mut b, "dos");
            b.app.make(how);
            b.paint();
            assert_eq!(seen(&mut b), "Uno tres", "{tracked}");
            type_in(&mut b, "X");
            type_in(&mut b, "Y");
            assert_eq!(seen(&mut b), "Uno XY tres", "{tracked} {how:?}");
            b.app.make(Action::Undo);
            assert_eq!(seen(&mut b), "Uno tres", "{tracked}");
            b.app.make(Action::Undo);
            assert_eq!(seen(&mut b), "Uno dos tres", "{tracked}");
        }
    }
    // Pasted, too; and not after going elsewhere and coming back.
    let mut m = Memory(Some(Offer::new("pan".into(), None)));
    let mut b = doc("Uno dos tres");
    double_click(&mut b, "dos");
    b.key(Key::Delete, false);
    b.app.paste_from(&mut m);
    assert_eq!(text(&mut b), "Uno pan tres");
    let mut b = doc("Uno dos tres");
    double_click(&mut b, "dos");
    b.key(Key::Delete, false);
    b.key(Key::Left, false);
    b.key(Key::Right, false);
    type_in(&mut b, "X");
    assert!(["UnoX tres", "Uno Xtres"].contains(&text(&mut b).as_str()), "{}", text(&mut b));
}
/// The space is chosen too with Ctrl+Shift+Right: what comes next is apart, whether the words are deleted, cut or written
/// over.
#[test]
fn words_chosen_with_the_arrows_leave_their_space() {
    for how in [Some(Key::Delete), Some(Key::Backspace), None] {
        // Typing over what comes next begins after the first letter if a word is chosen.
        for over in [false, how.is_some()] {
            let mut b = doc("Uno dos tres");
            b.app.habits.overtype = over;
            choose(&mut b, 4, 4);
            b.app.key(Key::Right, Mods { ctrl: true, shift: true, alt: false }, None);
            b.paint();
            assert_eq!(vw(&mut b).copy(), "dos ");
            if let Some(k) = how {
                b.key(k, false);
            }
            type_in(&mut b, "pan");
            assert_eq!(text(&mut b), "Uno pan tres", "{how:?} {over}");
            if how.is_some() {
                type_in(&mut b, " y sal ");
                assert_eq!(text(&mut b), "Uno pan y sal tres", "{how:?} {over}");
            }
        }
    }
    let mut b = doc("Uno dos tres");
    choose(&mut b, 4, 8);
    b.app.paste_word("pan", false);
    assert_eq!(text(&mut b), "Uno pan tres");
}
/// Going back letter by letter over what was written where a word was leaves what there was.
#[test]
fn what_was_typed_in_the_place_of_a_word_goes_back() {
    let mut b = doc("Uno dos tres");
    double_click(&mut b, "dos");
    b.key(Key::Delete, false);
    type_in(&mut b, "nuevo");
    for _ in 0..5 {
        b.key(Key::Backspace, false);
    }
    assert_eq!(text(&mut b), "Uno tres");
    type_in(&mut b, "pan ");
    assert_eq!(text(&mut b), "Uno pan tres");
    type_in(&mut b, "duro");
    assert_eq!(text(&mut b), "Uno pan duro tres");
    // All that is taken back at once.
    b.app.make(Action::Undo);
    assert_eq!(text(&mut b), "Uno tres");
    // What is corrected on the way does not make it forget.
    type_in(&mut b, "a --> \"b\" c");
    assert_eq!(text(&mut b), "Uno a → “b” c tres");
}
#[test]
fn a_box_goes_once_with_its_word() {
    let mut b = doc("hola mundo fin");
    b.app.edit_word(|e, _| {
        let at = TextPos { p: e.start().p, i: 7 };
        e.insert_shape((at, at), &NewShape { kind: ShapeKind::TextBox, fill: None, shape_outline: Some((0.75, 0)), text: "caja".into(), width: 100., height: 50., x: Some(50.), y: 60. })
    });
    b.paint();
    double_click(&mut b, "ndo");
    let mut m = take(&mut b, Action::Cut);
    b.app.paste_from(&mut m);
    assert_eq!((text(&mut b).matches('\u{1}').count(), text(&mut b).replace('\u{1}', "")), (1, "hola mundo fin".to_string()));
    let mut q = ooxml::Package::from_bytes(b.app.tabs[b.app.current].bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap();
    assert_eq!(x.matches("<wp:anchor").count(), 1, "{x}");
}

/// The words marked as wrong, with the pages as they are.
fn wrong(b: &mut Bench) -> Vec<String> {
    let v = vw(b);
    let g = v.pages[0].clone();
    v.misspellings.from_page(0, &g).unwrap().iter().map(|e| e.word.clone()).collect()
}
#[test]
fn a_box_anchored_in_a_word_does_not_make_it_wrong() {
    let mut b = doc("hola mundo camion");
    assert_eq!(wrong(&mut b), ["camion"]);
    b.app.edit_word(|e, _| {
        let at = TextPos { p: e.start().p, i: 7 };
        e.insert_shape((at, at), &NewShape { kind: ShapeKind::TextBox, fill: None, shape_outline: Some((0.75, 0)), text: "hola".into(), width: 100., height: 50., x: Some(50.), y: 60. })
    });
    b.paint();
    assert!(text(&mut b).contains("mu\u{1}ndo"));
    assert_eq!(wrong(&mut b), ["camion"]);
    // And it is one word for the mouse.
    double_click(&mut b, "ndo");
    assert_eq!(vw(&mut b).copy().replace('\u{1}', ""), "mundo");
    let bytes = b.app.tabs[b.app.current].bytes().unwrap();
    let mut r = Bench::new();
    r.app.spell.rev.lock().unwrap().with_dictionary("es-ES", crate::word_view::spelling::tests::dictionary());
    r.open("box.docx", &bytes);
    assert_eq!(wrong(&mut r), ["camion"]);
}

/// The page that a break begins is seen, and not only its edge.
#[test]
fn a_break_shows_the_new_page() {
    for a in [Action::PageBreak, Action::Writer(writer::Extra::SectionBreak)] {
        let mut b = doc("Uno");
        for page in 1..3 {
            b.app.make(a);
            b.paint();
            let v = vw(&mut b);
            assert_eq!(v.cursor_page(), page + 1);
            // In a window of 600.
            let top = v.origin(page).1;
            assert!((150.0..350.).contains(&top), "{top}");
        }
    }
}

#[test]
fn the_wave_is_next_to_the_letters() {
    let below = |lines: f32| {
        let mut b = doc("camion");
        b.app.edit_word(|e, s| e.paragraphs_with(s, &document::edit::ParaFormat::LineSpacing(lines)));
        b.paint();
        let v = vw(&mut b);
        let g = v.pages[0].clone();
        let e = v.misspellings.from_page(0, &g).unwrap()[0].clone();
        let t = &g.texts[misspelling_spans(&g, &e)[0].0];
        let base = g.commands.iter().find_map(|c| if let Command::Text { y, shape, .. } = c { Arc::ptr_eq(shape, &t.shape).then_some(*y) } else { None }).unwrap();
        let mut wave = None;
        crate::word_view::spelling::paint_in(&mut v.misspellings, 0, &g, &|_| false, 1., &mut |_, c| {
            if let Command::Polygon { points, .. } = &c {
                wave = points.iter().map(|p| p.1).reduce(f32::min);
            }
        });
        wave.expect("a wave") - base
    };
    let one = below(1.);
    for lines in [1.5, 2., 3.] {
        assert!((below(lines) - one).abs() < 1.5, "{lines}: {} {one}", below(lines));
    }
}

/// A document just opened says how its styles look, before anything is changed.
#[test]
fn the_gallery_has_its_letters_from_the_start() {
    let bytes = doc("Uno").app.tabs[0].bytes().unwrap();
    let mut b = Bench::new();
    b.open("styles.docx", &bytes);
    let v = vw(&mut b);
    assert!(!v.is_editing());
    let sizes: Vec<f32> = v.first_looks.iter().map(|l| l.1.size).collect();
    assert!(sizes.len() == 8 && sizes[1] > sizes[0], "{sizes:?}");
}

#[test]
fn cells_are_aligned_from_the_ribbon() {
    let mut b = doc("");
    b.app.edit_word(|e, s| e.insert_table(s, 2, 2));
    b.paint();
    let on = |b: &mut Bench| [0, 1, 2].map(|k| b.app.menus_state(Action::WriterLayout(Am::Cells(1, k)), &mut None).0 == Some(true));
    assert_eq!(on(&mut b), [true, false, false]);
    b.app.make(Action::WriterLayout(Am::Cells(1, 1)));
    assert_eq!(on(&mut b), [false, true, false], "the button is seen pressed");
    let x = b.app.tabs[0].bytes().unwrap();
    let mut q = ooxml::Package::from_bytes(x).unwrap();
    let n = q.xml("word/document.xml").unwrap();
    assert!(format!("{n:?}").contains("vAlign"));
}

#[test]
fn what_stands_alone_begins_with_a_capital() {
    use crate::lang::sentence;
    assert_eq!(sentence("el documento está protegido"), "El documento está protegido");
    assert_eq!(sentence("informe.docx no se puede leer"), "informe.docx no se puede leer");
    assert_eq!(sentence(""), "");
}
/// The way of the clipboard, as the window does it: the sideways page goes with its chapter, here and
/// not to another document.
#[test]
fn a_chapter_cut_and_pasted_keeps_its_page() {
    let mut b = doc("Uno");
    for t in ["Dos", "dos", "Tres"] {
        b.app.edit_word(|e, s| e.split(s).and_then(|s| e.write(s, t, &[])));
    }
    let at = |e: &document::edit::Editor, t: &str| {
        let mut p = e.start().p;
        while e.logical(p) != t {
            p = e.neighbor(p, 1).expect("the text");
        }
        TextPos { p, i: 0 }
    };
    let pages = |b: &mut Bench| {
        let d = vw(b).document().unwrap();
        let mut v = vec![];
        for s in &d.sections {
            let mut t = vec![];
            document::paragraphs(&s.blocks, &mut |p| t.push(p.text()));
            v.push((s.width > s.height, t.join("/")));
        }
        v
    };
    let told = |v: &[(bool, &str)]| v.iter().map(|x| (x.0, x.1.to_string())).collect::<Vec<_>>();
    b.app.edit_word(|e, _| e.turned_page((at(e, "Dos"), at(e, "dos"))));
    b.app.edit_word(|e, _| {
        let s = at(e, "Dos");
        e.set_header_text((s, s), false, &document::edit::HeaderText { zones: ["ancha".into(), String::new(), String::new()], ..Default::default() })
    });
    let was = pages(&mut b);
    assert_eq!(was, told(&[(false, "Uno"), (true, "Dos/dos"), (false, "Tres")]));
    b.app.edit_word(|e, _| Ok((at(e, "Dos"), at(e, "Tres"))));
    b.paint();
    let mut m = take(&mut b, Action::Cut);
    assert_eq!(pages(&mut b), told(&[(false, "Uno"), (false, "Tres")]));
    b.app.edit_word(|e, _| {
        let s = at(e, "Uno");
        Ok((s, s))
    });
    b.app.paste_from(&mut m);
    b.paint();
    assert_eq!(pages(&mut b), told(&[(true, "Dos/dos"), (false, "Uno"), (false, "Tres")]));
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    assert_eq!(pages(&mut b), was);
    // In another document only its text.
    let mut o = doc("");
    o.app.paste_from(&mut m);
    assert_eq!(pages(&mut o).iter().map(|p| p.0).collect::<Vec<_>>(), [false]);
}
