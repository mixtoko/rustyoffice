//! Every control of the dialogs of slides and drawings, changed one at a time: what was chosen has
//! to be there when the dialog opens again, and when the document is saved in each format and
//! opened again.
use super::super::dialog::{Act, Ctl, Open, Value};
use super::objects::{obj, OpO};
use super::stroke::DrawCmd;
use super::*;
use crate::ui::tests::Bench;

type Make = fn(&mut Bench) -> usize;
struct Case {
    name: &'static str,
    make: Make,
    open: Action,
    /// The control with the pages, and how many there are.
    pages: Option<(u8, u16)>,
    /// Controls that are orders, not something the document has.
    orders: &'static [u8],
    /// The button of that dialog that opens this one over it.
    button: Option<u8>,
}
fn tool(c: DrawCmd) -> Action {
    Action::Impress(Op::Drawing(OpD::Tool(c)))
}
fn extra(o: OpX) -> Action {
    Action::Impress(Op::Extra(o))
}
/// Something made on the first slide: its place among the shapes.
fn with(b: &mut Bench, drawing: bool, f: impl FnOnce(&mut Editor) -> u32) -> usize {
    if drawing { b.app.new_drawing() } else { b.app.new_presentation() }
    b.app.prepare_slides().unwrap();
    let v = b.app.slides().unwrap();
    let id = f(v.editor.as_mut().unwrap());
    b.paint();
    b.app.slides().unwrap().shapes().iter().position(|s| s.id == id).unwrap()
}
const BOX: [f32; 4] = [100., 100., 200., 100.];
fn shape(b: &mut Bench) -> usize {
    with(b, false, |e| {
        let id = e.insert_shape(0, 0, BOX).unwrap();
        e.write(0, id, 0, BodyPos::default(), BodyPos::default(), "One two", &[]).unwrap();
        id
    })
}
fn round(b: &mut Bench) -> usize {
    with(b, false, |e| e.insert_geometry(0, "Round", "roundRect", BOX).unwrap())
}
fn text_box(b: &mut Bench) -> usize {
    with(b, false, |e| {
        let id = e.insert_text_box(0, BOX).unwrap();
        e.write(0, id, 0, BodyPos::default(), BodyPos::default(), "One two", &[]).unwrap();
        id
    })
}
fn drawn(b: &mut Bench) -> usize {
    with(b, true, |e| {
        let id = e.insert_shape(0, 0, BOX).unwrap();
        e.write(0, id, 0, BodyPos::default(), BodyPos::default(), "One two", &[]).unwrap();
        id
    })
}
fn line(b: &mut Bench) -> usize {
    with(b, false, |e| e.insert_line(0, (100., 100.), (300., 200.), ["none"; 2], [None; 2]).unwrap())
}
fn measure(b: &mut Bench) -> usize {
    with(b, true, |e| e.insertar_cota(0, (100., 100.), (300., 100.)).unwrap())
}
fn picture(b: &mut Bench) -> usize {
    with(b, false, |e| e.insert_image(0, render::image_write::fast_png(&[0x66; 8 * 8 * 4], 8, 8).unwrap(), "png", 200, 200).unwrap())
}
fn table(b: &mut Bench) -> usize {
    with(b, false, |e| e.insert_table(0, 3, 3).unwrap())
}
fn sound(b: &mut Bench) -> usize {
    with(b, false, |e| e.insert_media(0, b"ID3".to_vec(), "mp3", "audio/mpeg", "song.mp3", render::image_write::fast_png(&[0x66; 8 * 8 * 4], 8, 8).unwrap(), (60., 60.)).unwrap())
}
fn animated(b: &mut Bench) -> usize {
    with(b, false, |e| {
        let id = e.insert_shape(0, 0, BOX).unwrap();
        e.write(0, id, 0, BodyPos::default(), BodyPos::default(), "One two", &[]).unwrap();
        e.set_effect(0, &[id], Some((presentation::animation::Effect::Fade, false))).unwrap();
        id
    })
}
fn cases() -> Vec<Case> {
    let format = || obj(OpO::Format(0));
    let c = |name, make: Make, open, pages, orders| Case { name, make, open, pages, orders, button: None };
    vec![
        c("format of a shape", shape, format(), Some((1, 4)), &[55, 56]),
        c("format of a round one", round, format(), Some((1, 4)), &[55, 56]),
        c("format of a text box", text_box, format(), Some((1, 4)), &[55, 56]),
        c("format of a drawn shape", drawn, format(), Some((1, 4)), &[55, 56]),
        c("format of a line", line, format(), Some((1, 4)), &[55, 56]),
        c("format of a picture", picture, format(), Some((1, 4)), &[55, 56]),
        c("format of a table", table, format(), Some((1, 4)), &[55, 56]),
        c("line of a shape", shape, tool(DrawCmd::LineDialog), None, &[]),
        c("line of a line", line, tool(DrawCmd::LineDialog), None, &[]),
        c("line of a picture", picture, tool(DrawCmd::LineDialog), None, &[]),
        c("line of a drawn shape", drawn, tool(DrawCmd::LineDialog), None, &[]),
        c("area", shape, tool(DrawCmd::AreaDialog), None, &[]),
        c("area of a drawn shape", drawn, tool(DrawCmd::AreaDialog), None, &[]),
        c("dimension line", measure, tool(DrawCmd::MeasureDialog), None, &[]),
        c("names", shape, tool(DrawCmd::NamesDialog), None, &[]),
        c("names of a drawn shape", drawn, tool(DrawCmd::NamesDialog), None, &[]),
        c("page", drawn, tool(DrawCmd::PageDialog), None, &[]),
        c("paragraph", shape, obj(OpO::Paragraph), Some((21, 3)), &[]),
        c("paragraph of a drawn shape", drawn, obj(OpO::Paragraph), Some((21, 3)), &[]),
        c("letters", shape, Action::Dialog(Act::Open(Open::Letters)), None, &[]),
        c("letters of a drawn shape", drawn, Action::Dialog(Act::Open(Open::Letters)), None, &[]),
        c("click", shape, obj(OpO::ClickAction), None, &[]),
        c("transition", shape, extra(OpX::TransitionOptions), None, &[13]),
        c("show settings", shape, extra(OpX::ShowSettings), None, &[28, 29]),
        // Those of the cells are changes to make: which borders, and whether the fill changes.
        c("table", table, obj(OpO::TableDialog(0)), Some((1, 2)), &[18, 20, 22]),
        c("header and footer", shape, Action::Impress(Op::Master(super::master::OpP::Footer)), Some((1, 2)), &[]),
        c("header and footer of a drawing", drawn, Action::Impress(Op::Master(super::master::OpP::Footer)), Some((1, 2)), &[]),
        c("sound", sound, extra(OpX::MediaOptions), None, &[]),
        c("animations", animated, extra(OpX::AnimationPane), None, &[10, 11, 18, 20, 21, 22, 23, 24, 25, 26, 27]),
        Case { button: Some(26), ..c("effect", animated, extra(OpX::AnimationPane), None, &[37, 38]) },
        c("properties", shape, Action::Herr(super::super::tools::Hr::Properties), None, &[]),
    ]
}

fn open(b: &mut Bench, c: &Case, k: usize, page: u16) -> bool {
    b.app.prepare_slides().unwrap();
    b.paint();
    let v = b.app.slides().unwrap();
    v.text = None;
    v.sel = v.shapes().get(k).map(|s| s.id).into_iter().collect();
    b.app.open_without_button(c.open);
    b.paint();
    if b.app.dialog.is_none() {
        return false;
    }
    if let Some(k) = c.button {
        b.app.dialog_action(Act::Button(k));
        b.paint();
    }
    if let Some((id, _)) = c.pages {
        b.app.dialog_action(Act::Choose(id, page));
        b.paint();
    }
    true
}
fn values(b: &Bench) -> Vec<Value> {
    b.app.dialog.as_ref().unwrap().values()
}
fn change(b: &mut Bench, id: u8, a: &Change) {
    match a {
        Change::Do(a) => b.app.dialog_action(*a),
        Change::Write(s) => b.app.dialog.as_mut().unwrap().set(id, s),
    }
    b.paint();
}
#[derive(Clone, Debug)]
enum Change {
    Do(Act),
    Write(String),
}
/// Whether every choice is tried, and not only one or two of each list.
fn all() -> bool {
    std::env::var_os("DIALOG").is_some()
}
/// What can be done to a control.
fn changes(v: &Value) -> Vec<Change> {
    let mut o = each_change(v);
    if !all() {
        let n = o.len();
        let mut k = 0;
        o.retain(|_| {
            k += 1;
            k == 2 || k == n
        });
    }
    o
}
fn each_change(v: &Value) -> Vec<Change> {
    match v.kind {
        Ctl::Check => vec![Change::Do(Act::Toggle(v.id))],
        Ctl::Combo => (0..v.options).map(|k| Change::Do(Act::Choose(v.id, k as u16))).collect(),
        Ctl::Color => vec![Change::Do(Act::Color(v.id, Some(0x123456)))],
        Ctl::Text => match super::super::dialog::number(&v.now) {
            Some(n) => vec![Change::Write(super::objects::trim(n as f32 + 1.)), Change::Write(super::objects::trim((n as f32 * 1.5 + 0.35).min(99.)))],
            None => vec![Change::Write("3".into()), Change::Write("Año «1» & <b>".into())],
        },
        _ => vec![],
    }
}
/// Numbers are rounded when they are shown.
fn same(a: &str, b: &str, by: f64) -> bool {
    let n = super::super::dialog::number;
    a == b || matches!((n(a), n(b)), (Some(x), Some(y)) if (x - y).abs() < by)
}
/// What is there again in another way, because the document says it so.
fn by_design(c: &Case, w: &Value, got: &str, ext: &str) -> bool {
    let n = super::super::dialog::number;
    let kind = c.name.split(" of ").next().unwrap_or_default();
    match (kind, w.id) {
        // Whole numbers: columns, and the parts of a hundred.
        ("format", 27 | 42 | 46 | 51) | ("line", 13) | ("area", 13 | 23 | 60 | 61) | ("show settings", 16) | ("paragraph", 18) => same(&w.now, got, 0.51),
        // With this off, a text in the middle of its line is in the middle of the shape too; and one without text is so in ODF.
        ("format", 29) => ext != "again",
        // A turned line is two points in ODF, in hundredths of a millimetre.
        ("format", 10 | 12) if c.name.ends_with("line") => same(&w.now, got, 0.1),
        // A picture that keeps its proportions, with the other side written.
        ("format", 12 | 13) if c.name.ends_with("picture") => ext == "again",
        // Its turn is in where its ends are; and one column has nothing beside it.
        ("format", 11 | 13 | 14) if c.name.ends_with("line") => ext == "odp" && same(&w.now, got, 1.01),
        ("format", 28) => got == "0",
        ("effect", 31) => same(&w.now, got, 0.51),
        // The first of a slide begins by itself also with the one before or after it.
        ("sound", 10) => ext == "again",
        // Nothing written shows nothing; and which slides have it is what is asked for each time.
        ("header and footer", 14 | 16) => ext == "again",
        // It has the seconds of now.
        ("header and footer", 18 | 32) => w.now.matches(':').count() == 2 && got.matches(':').count() == 2,
        ("letters", 97) => same(&w.now, got, 0.51),
        ("letters", 62) => same(&w.now, got, 0.06),
        // The colour of an underline that is not there.
        ("letters", 73) => got == "None",
        // The bullets and the numbers bring their own; «Multiple 1» is «Single».
        ("paragraph", 14) => n(&w.now) == Some(0.),
        ("paragraph", 15) => ext == "again" && w.now == crate::lang::tr("Como las demás"),
        // A row is as high as its text and its margins need.
        ("table", 61) => ext == "again" && n(got) > n(&w.now),
        ("table", 25) => w.now == crate::lang::tr("Sin cambios"),
        // That of the next one.
        ("paragraph", 28) => ext == "again",
        ("paragraph", 10) => w.now == crate::lang::tr("Múltiple"),
        ("page", 11) => w.now == crate::lang::tr("Personalizado"),
        // An address that was not written, and one as it is written on the web.
        ("click", 40) => ext == "again",
        ("click", 2) => got.replace("%20", " ") == w.now,
        // From the first one is all of them.
        ("show settings", 10) => ext == "again",
        // The unit of the only one is that of the drawing.
        ("dimension line", 12) => got.contains(&format!("({})", w.now)) || w.now.contains(&format!("({got})")),
        _ => false,
    }
}
/// A text with the time of now in it, `6:05:47 PM`, without its figures: the clock goes on between
/// two looks.
fn still(s: &str) -> String {
    let b = s.as_bytes();
    let digit = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    if !(1..b.len()).any(|i| b[i] == b':' && digit(i - 1) && digit(i + 1) && digit(i + 2)) {
        return s.into();
    }
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '0'..='9' if o.ends_with('#') => {}
            '0'..='9' => o.push('#'),
            c => o.push(c),
        }
    }
    o
}
#[test]
fn the_clock_goes_on() {
    assert_eq!(still("6:05:47 PM"), still("6:05:48 PM"));
    assert_eq!(still("9:59"), still("10:00"));
    assert!(["18:05:47", "6:05 PM", "6:05:47 AM", "24/12/2026"].iter().all(|t| still(t) != still("6:05:47 PM")));
    assert_eq!(still("16:9"), "16:9");
}
fn apart(c: &Case, want: &[Value], got: &[Value], ext: &str) -> Vec<String> {
    let mut o = vec![];
    for w in want.iter().filter(|w| !c.orders.contains(&w.id)) {
        match got.iter().find(|g| g.id == w.id) {
            Some(g) if same(&w.now, &g.now, 0.021) || still(&w.now) == still(&g.now) || by_design(c, w, &g.now, ext) => {}
            Some(g) => o.push(format!("{} «{}» → «{}»", w.id, w.now, g.now)),
            // What goes with something that turned out to be another thing.
            None if ext == "again" => {}
            None => o.push(format!("{} «{}» gone", w.id, w.now)),
        }
    }
    o
}

/// Every change of the dialogs called like that, and what is not there again.
fn every_change(only: &str) -> Vec<String> {
    let mut wrong = vec![];
    for c in cases().iter().filter(|c| c.name.contains(only)) {
        for page in 0..c.pages.map_or(1, |p| p.1) {
            let mut b = Bench::new();
            let k = (c.make)(&mut b);
            if !open(&mut b, c, k, page) {
                wrong.push(format!("[{}] does not open: {:?}", c.name, b.app.tabs[b.app.current].note));
                continue;
            }
            let first = values(&b);
            // What shows only after another change goes with it.
            let mut queue: Vec<Vec<(u8, Change)>> = first.iter().filter(|v| !c.orders.contains(&v.id)).flat_map(|v| changes(v).into_iter().map(|x| vec![(v.id, x)])).collect();
            while let Some(path) = queue.pop() {
                let mut b = Bench::new();
                let k = (c.make)(&mut b);
                open(&mut b, c, k, page);
                for (id, x) in &path {
                    change(&mut b, *id, x);
                }
                let want = values(&b);
                if path.len() == 1 {
                    for v in want.iter().filter(|v| first.iter().all(|f| f.id != v.id)) {
                        queue.extend(changes(v).into_iter().map(|x| [path.clone(), vec![(v.id, x)]].concat()));
                    }
                }
                b.app.dialog_action(Act::Accept);
                if c.button.is_some() {
                    b.app.dialog_action(Act::Cancel);
                }
                if b.app.dialog.is_some() {
                    continue;
                }
                let said = format!("[{} {page}] {path:?}", c.name);
                let mut say = |s: &str, v: Vec<String>| {
                    if !v.is_empty() {
                        wrong.push(format!("{said} {s}: {}", v.join("; ")));
                    }
                };
                if !open(&mut b, c, k, page) {
                    say("does not open again", vec![String::new()]);
                    continue;
                }
                let again = values(&b);
                say("again", apart(c, &want, &again, "again"));
                b.app.dialog_action(Act::Cancel);
                let d = testdir::TempDir::new("dialog-values");
                let drawing = b.app.slides().unwrap().is_drawing();
                for ext in if drawing { &["odg"][..] } else { &["pptx", "odp"] } {
                    let p = d.path().join(format!("a.{ext}"));
                    b.app.save_to(b.app.tabs[b.app.current].id, p.clone());
                    if let Some(got) = from_file(&p, c, k, page) {
                        say(ext, apart(c, &again, &got, ext));
                    } else {
                        say(ext, vec!["not opened".into()]);
                    }
                }
            }
        }
    }
    wrong
}
fn from_file(p: &Path, c: &Case, k: usize, page: u16) -> Option<Vec<Value>> {
    if !p.exists() {
        return None;
    }
    let mut n = Bench::new();
    n.app.open(p.to_path_buf());
    n.wait();
    open(&mut n, c, k, page).then(|| values(&n))
}

#[test]
fn what_is_chosen_is_there_again() {
    let wrong = every_change(&std::env::var("DIALOG").unwrap_or_default());
    assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.join("\n"));
}

/// What there is no half of is refused with its decimals: it was rounded, and nothing said it.
#[test]
fn numbers_without_halves_are_not_rounded() {
    // The case, the field, and what has to be marked for it to be there.
    for (name, id, first) in [("format of a shape", 46, None), ("format of a text box", 27, None), ("show settings", 16, Some(Act::Toggle(12)))] {
        let c = cases().into_iter().find(|c| c.name == name).unwrap();
        let mut found = false;
        for page in 0..c.pages.map_or(1, |p| p.1) {
            let mut b = Bench::new();
            let k = (c.make)(&mut b);
            assert!(open(&mut b, &c, k, page));
            if let Some(a) = first {
                change(&mut b, id, &Change::Do(a));
            }
            if !values(&b).iter().any(|v| v.id == id) {
                continue;
            }
            found = true;
            for (typed, refused) in [("2,5", true), ("3", false)] {
                change(&mut b, id, &Change::Write(typed.into()));
                b.app.dialog_action(Act::Accept);
                b.paint();
                let note = b.app.dialog.as_ref().and_then(|d| d.note.clone());
                assert_eq!(note.as_deref(), refused.then_some("Escribe un número entero"), "{name} {id} {typed}");
            }
        }
        assert!(found, "{name} {id}");
    }
}
