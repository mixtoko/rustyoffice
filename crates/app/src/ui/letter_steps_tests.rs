//! Larger and smaller letters: each one goes a step from its own size, in the four applications.
use super::tests::Bench;
use super::*;
use document::edit::CharFormat;
use ooxml::text_edit::{BodyPos, TextFormat};

fn type_in(b: &mut Bench, t: &str) {
    for c in t.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
}
/// The sizes of a part of the file, in order.
fn sizes(b: &mut Bench, part: &str, attr: &str) -> Vec<String> {
    let i = b.app.current;
    let mut q = ooxml::Package::from_bytes(b.app.tabs[i].bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part(part).unwrap()).unwrap();
    x.split(attr).skip(1).map(|s| s[..s.find('"').unwrap()].to_string()).collect()
}

#[test]
fn in_a_text() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.app.edit_word(|e, s| e.paste_text(s, "Title\nplain and big"));
    b.app.edit_word(|e, s| {
        let (a, c) = (e.start(), e.final_());
        e.format_value((a, document::edit::TextPos { i: e.len(a.p), ..a }), &[CharFormat::Size(18.)])?;
        e.format_value((document::edit::TextPos { i: 10, ..c }, c), &[CharFormat::Size(28.)])?;
        Ok(s)
    });
    b.app.make(Action::All);
    let now = |b: &Bench| {
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let mut o = vec![];
        document::paragraphs(&v.editor().unwrap().doc.sections[0].blocks, &mut |p| o.extend(p.chunks.iter().map(|c| c.prop.size)));
        o
    };
    let first = now(&b);
    assert_eq!((first[0], first.last()), (18., Some(&28.)));
    b.app.make(Action::Size(1));
    let more: Vec<f32> = first.iter().map(|s| ooxml::letter_sizes::step(*s, 1)).collect();
    assert_eq!(now(&b), more);
    assert!(more[0] == 20. && more[1] == 12. && more[2] == 32., "{more:?}");
    b.app.make(Action::Size(-1));
    assert_eq!(now(&b), first);
    b.app.make(Action::Undo);
    assert_eq!(now(&b), more);
    b.app.make(Action::Undo);
    assert_eq!(now(&b), first);
    // With nothing chosen, what is typed next: twice, two steps.
    b.key(Key::End, true);
    type_in(&mut b, " ");
    b.app.make(Action::Size(1));
    b.app.make(Action::Size(1));
    type_in(&mut b, "x");
    assert_eq!(now(&b).last(), Some(&36.));
}

#[test]
fn in_cells() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.app.paste("One\tTwo\n");
    let go = |b: &mut Bench, a: &str| b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read(a).unwrap());
    go(&mut b, "B1");
    b.app.make(Action::SetSize(240));
    let size = |b: &mut Bench, c: u32| {
        let v = b.app.sheet_view().unwrap();
        let s = &v.workbook.styles;
        s.font(s.style(v.workbook.sheets[0].style(0, c))).size
    };
    go(&mut b, "A1:B1");
    let first = [size(&mut b, 0), size(&mut b, 1)];
    b.app.make(Action::Size(1));
    assert_eq!([size(&mut b, 0), size(&mut b, 1)], [12., 28.]);
    b.app.make(Action::Size(-1));
    assert_eq!([size(&mut b, 0), size(&mut b, 1)], first);
    b.app.make(Action::Undo);
    assert_eq!([size(&mut b, 0), size(&mut b, 1)], [12., 28.]);
}

#[test]
fn in_shapes_of_a_sheet() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.paint();
    b.app.edit(|e, v| e.insert_shape(&mut v.workbook, 0, [80., 60., 250., 80.], &::spreadsheet::shapes::Shape { text: "One\nTwo".into(), ..::spreadsheet::shapes::Shape::new("rect") }));
    b.paint();
    b.app.sheet_view().unwrap().pick(vec![::spreadsheet::objects_many::Item::Object(0)]);
    b.paint();
    b.key(Key::Enter, false);
    b.paint();
    assert!(b.app.writes_in_shape());
    // The second line, written, is larger than the first one.
    b.key(Key::Home, true);
    b.app.key(Key::Down, Mods::default(), None);
    b.app.key(Key::End, Mods { shift: true, ..Default::default() }, None);
    b.paint();
    b.app.make(Action::SetSize(240));
    b.paint();
    b.key(Key::Char('a'), true);
    b.app.make(Action::Size(1));
    b.paint();
    b.key(Key::Esc, false);
    b.paint();
    let part = "xl/drawings/drawing1.xml";
    let v = sizes(&mut b, part, " sz=\"");
    assert!(v.contains(&"1200".into()) && v.contains(&"2800".into()) && !v.contains(&"2400".into()), "{v:?}");
    // The whole shape.
    b.app.sheet_view().unwrap().pick(vec![::spreadsheet::objects_many::Item::Object(0)]);
    b.paint();
    b.app.make(Action::Size(-1));
    let v = sizes(&mut b, part, " sz=\"");
    assert!(v.contains(&"1100".into()) && v.contains(&"2400".into()) && !v.contains(&"2800".into()), "{v:?}");
}

#[test]
fn in_a_slide() {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    let v = b.app.slides().unwrap();
    let e = v.editor.as_mut().unwrap();
    let id = e.insert_shape(0, 0, [100., 100., 300., 200.]).unwrap();
    let (body, end) = e.write(0, id, 0, BodyPos::default(), BodyPos::default(), "small large\nlast", &[]).unwrap();
    e.format_value(0, id, body, BodyPos { p: 0, i: 6 }, BodyPos { p: 0, i: 11 }, &TextFormat::Size(36.)).unwrap();
    assert_eq!(end.p, 1);
    v.sel = vec![id];
    b.paint();
    let first = sizes(&mut b, "ppt/slides/slide1.xml", " sz=\"");
    b.app.make(Action::Size(1));
    b.paint();
    let now = sizes(&mut b, "ppt/slides/slide1.xml", " sz=\"");
    assert!(now.contains(&"2000".into()) && now.contains(&"4800".into()) && !now.contains(&"3600".into()), "{first:?} {now:?}");
    b.app.make(Action::Undo);
    assert_eq!(sizes(&mut b, "ppt/slides/slide1.xml", " sz=\""), first);
}
