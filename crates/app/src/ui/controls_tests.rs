//! The controls over the cells: a click on them, and how they look.
use super::data::DataAction;
use super::data_tools::Tool;
use super::tests::Bench;
use super::*;
use ::spreadsheet::controls::{Control, Kind};

fn book() -> Vec<u8> {
    let mut q = ::spreadsheet::blank::template("Hoja1");
    let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    q.set("xl/worksheets/sheet1.xml", s.replace("</worksheet>", &format!("<legacyDrawing xmlns:r=\"{r}\" r:id=\"v\"/></worksheet>")).into_bytes());
    q.set("xl/worksheets/_rels/sheet1.xml.rels", format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"v\" Type=\"{r}/vmlDrawing\" Target=\"../drawings/v.vml\"/></Relationships>").into_bytes());
    let kinds = [("Checkbox", "<x:FmlaLink>$F$1</x:FmlaLink>"), ("Radio", ""), ("Button", ""), ("Label", ""), ("GBox", ""), ("Drop", "<x:FmlaRange>$F$1:$F$3</x:FmlaRange><x:Sel>1</x:Sel>"), ("List", "<x:FmlaRange>$F$1:$F$3</x:FmlaRange><x:Sel>2</x:Sel>"), ("Spin", ""), ("Scroll", ""), ("Edit", "")];
    let shapes: String = kinds.iter().enumerate().map(|(i, (k, more))| format!("<v:shape id=\"_x0000_s{i}\"><v:textbox><div>{k}</div></v:textbox><x:ClientData ObjectType=\"{k}\"><x:Anchor>1, 0, {0}, 0, 3, 0, {1}, 0</x:Anchor>{more}</x:ClientData></v:shape>", i * 2 + 1, i * 2 + 2)).collect();
    q.set("xl/drawings/v.vml", format!("<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\">{shapes}</xml>").into_bytes());
    q.write().unwrap()
}

#[test]
fn a_click_on_each_one() {
    let dir = testdir::TempDir::new("controls-ui");
    std::fs::write(dir.join("a.xlsx"), book()).unwrap();
    let mut b = Bench::new();
    b.app.open(dir.join("a.xlsx"));
    b.wait();
    b.paint();
    let area = |b: &Bench, k: u16| b.app.areas.iter().find(|a| a.1 == Action::Data(DataAction::Tool(Tool::Control(k)))).map(|a| a.0);
    // A text and a box take no click.
    assert_eq!([0, 1, 2, 3, 4, 5, 6].map(|k| area(&b, k).is_some()), [true, true, true, false, false, true, true]);
    let cell = |b: &mut Bench| {
        let v = b.app.sheet_view().unwrap();
        v.workbook.visible(&v.workbook.sheets[0], 0, 5)
    };
    for t in ["VERDADERO", "FALSO"] {
        let c = area(&b, 0).unwrap();
        b.click(c[0] + 5., c[1] + 5.);
        b.paint();
        assert_eq!(cell(&mut b), t);
    }
    let c = area(&b, 2).unwrap();
    b.click(c[0] + 5., c[1] + 5.);
    assert!(b.app.tabs[0].note.as_deref().unwrap_or_default().contains("macros"));
    // Undoing takes the cell back.
    b.key(Key::Char('z'), true);
    assert_eq!(cell(&mut b), "VERDADERO");
}

pub(super) fn tool(t: Tool) -> Action {
    Action::Data(DataAction::Tool(t))
}
fn cell(b: &mut Bench, f: u32, c: u32) -> String {
    let v = b.app.sheet_view().unwrap();
    v.workbook.visible(&v.workbook.sheets[0], f, c)
}
fn area(b: &Bench, k: u16) -> Rect {
    b.app.areas.iter().find(|a| a.1 == tool(Tool::Control(k))).unwrap().0
}
fn drag(b: &mut Bench, from: (f32, f32), to: (f32, f32), ctrl: bool) {
    drag_with(b, from, to, Mods { ctrl, ..Default::default() });
}
pub(super) fn drag_with(b: &mut Bench, from: (f32, f32), to: (f32, f32), m: Mods) {
    b.paint();
    b.app.move_to(from.0, from.1);
    b.app.press(from.0, from.1, m, 1);
    for k in 1..=4 {
        let at = |a: f32, z: f32| a + (z - a) * k as f32 / 4.;
        b.app.move_to(at(from.0, to.0), at(from.1, to.1));
        b.paint();
    }
    b.app.release(to.0, to.1);
    b.paint();
}
/// A new book with five words in F1:F5 and one control, made from its dialog, in the cell B2.
fn with(kind: Kind, source: &str, link: &str) -> Bench {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    b.app.edit(|e, v| {
        e.write(&mut v.workbook, 0, ["uno", "dos", "tres", "cuatro", "cinco", "seis", "siete"].iter().zip(0..).map(|(t, f)| (f, 5, t.to_string())).collect())?;
        v.choose(::spreadsheet::Range::single(1, 1));
        Ok(())
    });
    let n = ::spreadsheet::controls::KINDS.iter().position(|k| *k == kind).unwrap();
    b.action(tool(Tool::Menu(super::data_tools::Group::Controls)));
    b.action(tool(Tool::NewControl(n as u8)));
    b.key(Key::Enter, false);
    let d = b.app.dialog.as_mut().expect("the dialog");
    if !source.is_empty() {
        d.set(3, source);
    }
    d.set(2, link);
    b.paint();
    b.key(Key::Enter, false);
    if b.app.dialog.is_some() {
        b.app.key(Key::Enter, Mods { ctrl: true, ..Default::default() }, None);
        b.paint();
    }
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
    b
}
#[test]
fn a_list_with_the_mouse_and_the_keys() {
    let mut b = with(Kind::List, "F1:F7", "H1");
    b.key(Key::Esc, false);
    let c = area(&b, 0);
    let row = |n: f32| (c[0] + 10., c[1] + 1. + 17. * n + 8.);
    b.click(row(2.).0, row(2.).1);
    assert_eq!(cell(&mut b, 0, 7), "3");
    // The arrows move the lines, not what is chosen; and a click on the last one is that one.
    let last = ((c[3] / 17.) as u32) as f32 - 1.;
    for _ in 0..9 {
        b.click(c[0] + c[2] - 5., c[1] + c[3] - 5.);
    }
    assert_eq!(cell(&mut b, 0, 7), "3");
    b.click(row(last).0, row(last).1);
    assert_eq!(cell(&mut b, 0, 7), "7");
    // The same line is still under the mouse.
    b.click(row(last - 1.).0, row(last - 1.).1);
    assert_eq!(cell(&mut b, 0, 7), "6");
    for (k, now) in [(Key::Up, "5"), (Key::Home, "1"), (Key::Up, "1"), (Key::Down, "2"), (Key::End, "7"), (Key::PageDown, "7")] {
        b.key(k, false);
        assert_eq!(cell(&mut b, 0, 7), now, "{k:?}");
    }
    // One step each.
    for now in ["2", "1", "5"] {
        b.key(Key::Char('z'), true);
        assert_eq!(cell(&mut b, 0, 7), now);
    }
    // After Esc the arrows are of the cells.
    b.key(Key::Esc, false);
    b.key(Key::Down, false);
    assert_eq!(cell(&mut b, 0, 7), "5");
}
#[test]
fn a_list_with_several() {
    let mut b = with(Kind::List, "F1:F7", "");
    b.key(Key::Esc, false);
    b.app.edit(|e, v| {
        let c = Control { multi: true, ..v.workbook.sheets[0].controls[0].clone() };
        e.remove_control(&mut v.workbook, 0, 0)?;
        e.insert_control(&mut v.workbook, 0, c)
    });
    b.paint();
    let picked = |b: &mut Bench| b.app.sheet_view().unwrap().workbook.sheets[0].controls[0].picked.clone();
    let c = area(&b, 0);
    let row = |n: f32| (c[0] + 10., c[1] + 1. + 17. * n + 8.);
    for (n, now) in [(2., vec![3]), (0., vec![1, 3]), (2., vec![1])] {
        b.click(row(n).0, row(n).1);
        assert_eq!(picked(&mut b), now);
    }
    // The arrows go through it, and the space bar chooses.
    b.key(Key::Down, false);
    assert_eq!(picked(&mut b), [1]);
    b.key(Key::Char(' '), false);
    b.key(Key::End, false);
    b.key(Key::Enter, false);
    assert_eq!(picked(&mut b), [1, 4, 7]);
    b.key(Key::Char('z'), true);
    assert_eq!(picked(&mut b), [1, 4]);
}
#[test]
fn a_drop_down_list() {
    let mut b = with(Kind::Drop, "F1:F7", "H1");
    b.key(Key::Esc, false);
    let c = area(&b, 0);
    b.click(c[0] + 5., c[1] + 5.);
    b.action(tool(Tool::Choose(0, 4)));
    assert_eq!(cell(&mut b, 0, 7), "4");
    assert!(b.app.menu.is_none());
    // The keys choose in the closed list and open it where it is.
    b.key(Key::Down, false);
    b.key(Key::Char(' '), false);
    assert_eq!(b.app.menu.as_ref().and_then(|m| m.which), Some(4));
    b.key(Key::Down, false);
    b.key(Key::Enter, false);
    assert_eq!(cell(&mut b, 0, 7), "6");
    b.key(Key::Char('z'), true);
    assert_eq!(cell(&mut b, 0, 7), "5");
}
#[test]
fn bars() {
    let mut b = with(Kind::Scroll, "", "H1");
    b.key(Key::Esc, false);
    let c = area(&b, 0);
    let y = c[1] + c[3] / 2.;
    b.click(c[0] + c[2] - 4., y);
    assert_eq!(cell(&mut b, 0, 7), "1");
    b.click(c[0] + c[2] / 2., y);
    assert_eq!(cell(&mut b, 0, 7), "11");
    // The thumb, to the end: one step.
    b.click(c[0] + 4., y);
    let side = c[3].min(c[2] / 3.);
    let thumb = c[0] + side + 0.1 * (c[2] - 3. * side) + side / 2.;
    drag(&mut b, (thumb, y), (thumb + 500., y), false);
    assert_eq!(cell(&mut b, 0, 7), "100");
    b.key(Key::Char('z'), true);
    assert_eq!(cell(&mut b, 0, 7), "10");
    for (k, now) in [(Key::Right, "11"), (Key::PageDown, "21"), (Key::Left, "20"), (Key::Home, "0"), (Key::End, "100")] {
        b.key(k, false);
        assert_eq!(cell(&mut b, 0, 7), now, "{k:?}");
    }
    let mut b = with(Kind::Spin, "", "H1");
    b.key(Key::Esc, false);
    let c = area(&b, 0);
    for (y, now) in [(5., "1"), (5., "2"), (5., "3"), (c[3] - 5., "2"), (c[3] - 5., "1")] {
        b.click(c[0] + 5., c[1] + y);
        assert_eq!(cell(&mut b, 0, 7), now);
    }
    b.key(Key::Up, false);
    assert_eq!(cell(&mut b, 0, 7), "2");
}
#[test]
fn arranged_with_the_mouse() {
    let mut b = with(Kind::Check, "", "");
    let anchor = |b: &mut Bench| b.app.sheet_view().unwrap().sheet().unwrap().controls.first().map(|c| c.anchor);
    // A new one is ready to be moved.
    let c = area(&b, 0);
    let before = anchor(&mut b).unwrap();
    drag(&mut b, (c[0] + 30., c[1] + 8.), (c[0] + 130., c[1] + 68.), false);
    let d = area(&b, 0);
    assert!((d[0] - c[0] - 100.).abs() < 2. && (d[1] - c[1] - 60.).abs() < 2. && (d[2] - c[2]).abs() < 2., "{c:?} {d:?}");
    drag(&mut b, (d[0] + d[2], d[1] + d[3]), (d[0] + d[2] + 50., d[1] + d[3] + 20.), false);
    let e = area(&b, 0);
    assert!((e[2] - d[2] - 50.).abs() < 2. && (e[3] - d[3] - 20.).abs() < 2.);
    b.key(Key::Char('z'), true);
    b.key(Key::Char('z'), true);
    assert_eq!(anchor(&mut b).unwrap(), before);
    // A click somewhere else and it is used again; with Ctrl it is arranged, and Supr removes it.
    b.click(600., 500.);
    b.click(c[0] + 8., c[1] + 11.);
    let on = |b: &mut Bench| b.app.sheet_view().unwrap().workbook.control_state(0, 0);
    assert_eq!(on(&mut b), ::spreadsheet::controls::State::On);
    drag(&mut b, (c[0] + 30., c[1] + 8.), (c[0] + 30., c[1] + 8.), true);
    assert_eq!(on(&mut b), ::spreadsheet::controls::State::On);
    b.key(Key::Delete, false);
    assert_eq!(anchor(&mut b), None);
    b.key(Key::Char('z'), true);
    // From the keyboard alone.
    b.app.make(tool(Tool::UseControls));
    b.key(Key::Char(' '), false);
    assert_eq!(on(&mut b), ::spreadsheet::controls::State::Off);
    // Its menu.
    b.app.content_menu(c[0] + 30., c[1] + 8.);
    b.paint();
    b.action(tool(Tool::EditControl(0)));
    b.app.dialog.as_mut().expect("the dialog").set(2, "nada de nada");
    b.app.key(Key::Enter, Mods { ctrl: true, ..Default::default() }, None);
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
}
