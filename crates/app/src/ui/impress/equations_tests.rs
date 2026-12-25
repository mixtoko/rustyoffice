use super::*;
use crate::ui::tests::Bench;
use document::equations::syntax;
use crate::clip::Source as _;

const ALT: Mods = Mods { ctrl: false, shift: false, alt: true };
fn write(b: &mut Bench, s: &str) {
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
}
/// The equations of the slide, in order: where each is on the screen, and what it says.
fn equations(b: &mut Bench) -> Vec<((f32, f32), String)> {
    b.paint();
    let v = b.app.slides().unwrap();
    let i = v.current;
    let mut o = vec![];
    for f in v.shapes().to_vec() {
        for t in f.text.iter().chain(f.cells.iter().map(|c| &c.text)) {
            for k in t.checkpoints.iter().filter(|k| k.is_equation()) {
                let e = v.editor.as_mut().unwrap().equation_at(i, t.body, BodyPos { p: k.para, i: k.begin }).unwrap();
                o.push((v.to_screen(Some(&f), (k.x + k.shape.width * k.size / 2., k.y + k.h / 2.)), syntax::write(&e.root)));
            }
        }
    }
    o
}
fn says(b: &mut Bench) -> Vec<String> {
    equations(b).into_iter().map(|e| e.1).collect()
}
fn accept(b: &mut Bench, s: &str) {
    assert!(b.app.equation.is_some());
    b.app.field(FieldId::Equation).unwrap().all();
    b.app.paste(s);
    b.paint();
    b.app.key(Key::Enter, Mods::default(), None);
    assert!(b.app.equation.is_none());
}
fn twice(b: &mut Bench, p: (f32, f32)) {
    b.app.press(p.0, p.1, Mods::default(), 1);
    b.app.release(p.0, p.1);
    b.app.press(p.0, p.1, Mods::default(), 2);
    b.app.release(p.0, p.1);
}

#[test]
fn a_new_one_goes_in_a_box_and_opens_with_two_clicks() {
    for drawing in [false, true] {
        let mut b = Bench::new();
        if drawing {
            b.app.new_drawing();
        } else {
            b.app.new_presentation();
        }
        b.paint();
        let shapes = b.app.slides().unwrap().shapes().len();
        b.app.key(Key::Char('='), ALT, None);
        accept(&mut b, "{a} over {b}");
        let v = equations(&mut b);
        assert_eq!((v.len(), v[0].1.as_str(), b.app.slides().unwrap().sel.len()), (1, "a over b", 1));
        // Chosen, the menu opens it, and so do two clicks on it.
        b.app.make(Action::Equation);
        assert_eq!(b.app.equation.as_ref().unwrap().field.text, "a over b");
        b.app.key(Key::Esc, Mods::default(), None);
        b.app.slides().unwrap().sel.clear();
        twice(&mut b, v[0].0);
        assert_eq!(b.app.equation.as_ref().map(|p| p.field.text.clone()).as_deref(), Some("a over b"));
        accept(&mut b, "sqrt{2}");
        assert_eq!(says(&mut b), ["sqrt{2}"]);
        b.app.make(Action::Undo);
        assert_eq!(says(&mut b), ["a over b"]);
        // Left as it was, there is nothing else to undo.
        b.app.slides().unwrap().leave_text();
        twice(&mut b, v[0].0);
        b.app.key(Key::Enter, Mods::default(), None);
        b.app.make(Action::Undo);
        assert!(says(&mut b).is_empty() && b.app.slides().unwrap().shapes().len() == shapes);
    }
}
#[test]
fn among_letters_it_is_one_of_them() {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.impress_op(Op::TextBox);
    b.paint();
    write(&mut b, "Sea ");
    // With Shift over the 0, as in the keyboards that have it there.
    b.app.key(Key::Char('0'), Mods { shift: true, ..ALT }, None);
    accept(&mut b, "x^2");
    write(&mut b, " fin");
    assert_eq!(says(&mut b), ["x^2"]);
    b.press_key(Key::Char('a'), true, false);
    let said = b.app.slides().unwrap().selected_text().unwrap();
    assert!(said.starts_with("Sea x") && said.ends_with(" fin") && !said.contains('\u{1}'), "{said}");
    let (id, body) = b.app.slides().unwrap().text.as_ref().map(|t| (t.shape, t.body)).unwrap();
    // What a screen reader gets, and where the cursor is in it.
    b.press_key(Key::End, false, false);
    let s = b.app.slides().unwrap().access_slide().shape.unwrap();
    assert_eq!((s.id, s.lines[0].0.as_str(), s.sel.unwrap().1), (id, said.as_str(), (0, said.len())));
    // It takes a size and a colour as the letters do, and is deleted as one.
    let lines = |b: &mut Bench| b.app.slides().unwrap().editor.as_mut().unwrap().lines_of(0, body).unwrap();
    assert_eq!(lines(&mut b), ["Sea \u{1} fin"]);
    for _ in 0..4 {
        b.press_key(Key::Left, false, false);
    }
    b.press_key(Key::Backspace, false, false);
    assert_eq!(lines(&mut b), ["Sea  fin"]);
    b.app.make(Action::Undo);
    assert_eq!(says(&mut b), ["x^2"]);
}
#[test]
fn not_in_a_master() {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.make(Action::Impress(Op::Mode(2)));
    b.paint();
    b.app.make(Action::Equation);
    if b.app.equation.is_some() {
        accept(&mut b, "x");
        assert!(says(&mut b).is_empty() && b.app.tabs[b.app.current].note.is_some());
    }
}
/// What a copy of all that is being written leaves in the clipboard.
fn copied(b: &mut Bench) -> crate::clip::Memory {
    b.paint();
    b.app.make(Action::All);
    let Some(WindowCommand::Copy(s)) = b.app.make(Action::Copy) else { panic!("nothing copied") };
    crate::clip::Memory(Some(crate::clip::Offer::new(s, b.app.take_extra())))
}
#[test]
fn from_a_document_to_a_slide_and_back() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    write(&mut b, "Sea ");
    b.app.make(Action::Equation);
    accept(&mut b, "sqrt{x} over 2");
    write(&mut b, " fin");
    let mut c = copied(&mut b);
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.impress_op(Op::TextBox);
    b.app.paste_from(&mut c);
    write(&mut b, "al");
    assert_eq!(says(&mut b), ["{sqrt{x}} over 2"]);
    let lines = |b: &mut Bench| {
        let v = b.app.slides().unwrap();
        let (i, body) = (v.current, v.text.as_ref().unwrap().body);
        v.editor.as_mut().unwrap().lines_of(i, body).unwrap()
    };
    assert_eq!(lines(&mut b), ["Sea \u{1} final"]);
    let mut c = copied(&mut b);
    // It was a single step.
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    assert!(says(&mut b).is_empty());
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    b.app.paste_from(&mut c);
    let again = copied(&mut b);
    let html = crate::clip::Source::html(&mut { again }).unwrap();
    assert!(html.contains("<m:oMath>") && html.contains("<m:rad>") && html.contains("Sea ") && html.contains(" final"), "{html}");
}
/// The font of the equations is put by the programs, and nobody misses it.
#[test]
fn their_font_is_not_said_to_be_missing() {
    for (slides, name) in [(true, "font-of-equations.pptx"), (false, "font-of-equations.docx")] {
        let mut b = Bench::new();
        if slides {
            b.app.new_presentation();
        } else {
            b.app.make(Action::NewDocument);
        }
        b.paint();
        b.app.make(Action::Equation);
        accept(&mut b, "a over b");
        let p = testdir::shared_file(name);
        std::fs::write(&p, b.app.tabs[0].bytes().unwrap()).unwrap();
        let mut q = ooxml::Package::open(&p).unwrap();
        let names: Vec<String> = q.names().filter(|n| n.ends_with(".xml")).map(String::from).collect();
        let all: Vec<String> = names.iter().map(|n| String::from_utf8_lossy(&q.part(n).unwrap()).into_owned()).collect();
        assert!(all.iter().any(|x| x.contains("Cambria Math") && x.contains("oMath")), "{name}");
        let mut b = Bench::new();
        b.app.open(p);
        b.wait();
        assert!(b.app.tabs[0].warnings.iter().all(|w| !w.contains("Cambria")), "{name}: {:?}", b.app.tabs[0].warnings);
    }
}
/// A text document with one equation and nothing else, chosen and copied.
fn alone(before: &str, after: &str) -> crate::clip::Memory {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    write(&mut b, before);
    b.app.make(Action::Equation);
    accept(&mut b, "a^2+b^2");
    write(&mut b, after);
    b.press_key(Key::Home, false, true);
    b.paint();
    let Some(WindowCommand::Copy(s)) = b.app.make(Action::Copy) else { panic!("nothing copied") };
    crate::clip::Memory(Some(crate::clip::Offer::new(s, b.app.take_extra())))
}
#[test]
fn one_alone_goes_from_a_document_to_the_others() {
    for (before, after) in [("", ""), (" ", " ")] {
        let mut c = alone(before, after);
        assert!(c.text().is_some_and(|t| t.contains('a') && t.contains('b')), "{:?}", c.text());
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        let shapes = b.app.slides().unwrap().shapes().len();
        b.app.paste_from(&mut c);
        assert_eq!(says(&mut b), ["a^2 + b^2"]);
        // In a box, which is chosen, and in a step.
        assert_eq!((b.app.slides().unwrap().shapes().len(), b.app.slides().unwrap().sel.len()), (shapes + 1, 1));
        b.app.make(Action::Undo);
        assert_eq!((says(&mut b).len(), b.app.slides().unwrap().shapes().len()), (0, shapes));
        // Where something is being written, it goes there.
        b.app.impress_op(Op::TextBox);
        b.paint();
        write(&mut b, "Sea ");
        b.app.paste_from(&mut c);
        assert_eq!((says(&mut b), b.app.slides().unwrap().shapes().len()), (vec!["a^2 + b^2".into()], shapes + 1));
        let mut b = Bench::new();
        b.app.new_workbook();
        b.wait();
        b.paint();
        b.app.paste_from(&mut c);
        b.paint();
        assert_eq!(b.app.sheet_view().unwrap().sheet().unwrap().objects.len(), 1);
        b.app.make(Action::Equation);
        assert_eq!(b.app.equation.as_ref().unwrap().field.text, "a^2 + b^2");
        // And to another document.
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.paint();
        b.app.paste_from(&mut c);
        assert!(copied(&mut b).html().unwrap().contains("<m:sSup>"));
    }
}
#[test]
fn a_picture_chosen_as_text_is_copied() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    b.app.paste_image(crate::clip::encode_png(&image::RgbaImage::from_pixel(40, 20, image::Rgba([200, 2, 3, 255]))).unwrap());
    b.paint();
    b.press_key(Key::End, true, false);
    b.press_key(Key::Home, true, true);
    b.paint();
    assert_eq!(b.app.selected_object_id(), None);
    let Some(WindowCommand::Copy(t)) = b.app.make(Action::Copy) else { panic!("nothing copied") };
    let mut c = crate::clip::Memory(Some(crate::clip::Offer::new(t, b.app.take_extra())));
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    let shapes = b.app.slides().unwrap().shapes().len();
    b.app.paste_from(&mut c);
    b.paint();
    assert_eq!(b.app.slides().unwrap().shapes().len(), shapes + 1);
}
/// All that is in a document, as it is copied: `make` writes it.
fn whole(make: impl Fn(&mut Bench)) -> crate::clip::Memory {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    make(&mut b);
    copied(&mut b)
}
fn picture(b: &mut Bench, r: u8) {
    b.app.paste_image(crate::clip::encode_png(&image::RgbaImage::from_pixel(40, 20, image::Rgba([r, 2, 3, 255]))).unwrap());
    b.paint();
    b.app.leave_chosen(vec![]);
    b.press_key(Key::End, true, false);
}
fn objects(b: &mut Bench) -> usize {
    b.paint();
    b.app.sheet_view().unwrap().sheet().unwrap().objects.len()
}
#[test]
fn several_equations_together() {
    let mut c = whole(|b| {
        for (i, e) in ["a+b", "sqrt{x}", "c over d"].into_iter().enumerate() {
            if i == 2 {
                b.press_key(Key::Enter, false, false);
            }
            b.app.make(Action::Equation);
            accept(b, e);
        }
    });
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    let shapes = b.app.slides().unwrap().shapes().len();
    b.app.paste_from(&mut c);
    assert_eq!((says(&mut b), b.app.slides().unwrap().shapes().len()), (vec!["a + b".into(), "sqrt{x}".into(), "c over d".into()], shapes + 1));
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    b.app.paste_from(&mut c);
    assert_eq!(objects(&mut b), 3);
    let v = b.app.sheet_view().unwrap().sheet().unwrap();
    let at: Vec<_> = (0..3).map(|k| v.item_box(::spreadsheet::objects_many::Item::Object(k)).unwrap()).collect();
    assert!(at.windows(2).all(|w| w[1][1] + 0.5 >= w[0][1] + w[0][3]), "{at:?}");
    // In one step.
    b.app.make(Action::Undo);
    assert_eq!(objects(&mut b), 0);
}
#[test]
fn several_pictures_together() {
    let mut c = whole(|b| [200, 100, 50].into_iter().for_each(|r| picture(b, r)));
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    let shapes = b.app.slides().unwrap().shapes().len();
    b.app.paste_from(&mut c);
    b.paint();
    assert_eq!(b.app.slides().unwrap().shapes().len(), shapes + 3);
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    b.app.paste_from(&mut c);
    // Several shapes go to a sheet as a group.
    assert_eq!(objects(&mut b), 1);
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    b.app.paste_from(&mut c);
    b.paint();
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    assert_eq!(v.pages[0].objects.len(), 3);
}
/// Equations and pictures with no letters: whole in a document, and where they cannot be it is said.
#[test]
fn what_cannot_be_there_is_said() {
    let mut c = whole(|b| {
        picture(b, 9);
        b.app.make(Action::Equation);
        accept(b, "a+b");
    });
    for sheet in [false, true] {
        let mut b = Bench::new();
        if sheet {
            b.app.new_workbook();
            b.wait();
        } else {
            b.app.new_presentation();
        }
        b.paint();
        b.app.paste_from(&mut c);
        assert!(b.app.tabs[b.app.current].note.is_some(), "{sheet}");
    }
}
