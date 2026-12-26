//! The first thing done with the mouse after scrolling away, in a file just opened and in one
//! already changed: what is seen stays still, and it is done where the mouse is.
use super::tests::Bench;
use super::*;

pub(super) const HOWS: [&str; 6] = ["click", "double", "right", "shift", "drag", "menu"];

/// Does one of them at a place.
pub(super) fn gesture(b: &mut Bench, how: &str, (x, y): (f32, f32)) {
    let shift = Mods { shift: how == "shift", ..Default::default() };
    b.app.move_to(x, y);
    match how {
        "right" => {
            b.app.right_click(x, y);
            b.paint();
            b.app.key(Key::Esc, Mods::default(), None);
        }
        "menu" => drop(b.app.make(Action::Bold)),
        "double" => {
            for n in 1..=2 {
                b.app.press(x, y, shift, n);
                b.app.release(x, y);
            }
        }
        _ => {
            b.app.press(x, y, shift, 1);
            if how == "drag" {
                b.app.move_to(x + 6., y);
                b.app.move_to(x + 24., y);
                b.app.release(x + 24., y);
            } else {
                b.app.release(x, y);
            }
        }
    }
    b.paint();
}
/// What the wheel sends with Ctrl: whole notches of a mouse, or a touchpad, that leaves the zoom between two steps.
const AS_IT_IS: &[f64] = &[];
const NEAR: &[f64] = &[-60.; 3];
const FAR: &[f64] = &[60.; 5];
/// 113 %.
const A_BIT_NEAR: &[f64] = &[-11., -20., -10.];
/// 225 %.
const VERY_NEAR: &[f64] = &[-90.; 3];
const ZOOMS: [&[f64]; 5] = [AS_IT_IS, NEAR, FAR, A_BIT_NEAR, VERY_NEAR];
fn zoomed(b: &mut Bench, zoom: &[f64]) {
    for d in zoom {
        b.app.wheel(0., *d, Mods { ctrl: true, ..Default::default() });
        b.paint();
    }
}
/// Where what is seen is, to tell whether it has moved.
pub(super) fn seen(b: &mut Bench) -> Vec<f32> {
    match b.app.view() {
        Some(View::Word(v)) => vec![v.origin(0).0, v.origin(0).1, v.k()],
        Some(View::Sheet(v)) => {
            let far = v.bbox(::spreadsheet::Range::read("AZ900").unwrap());
            vec![far[0], far[1], far[2], v.idx as f32]
        }
        Some(View::Slides(v)) => vec![v.current as f32, v.position.k, v.position.ox, v.position.oy, v.scroll_off],
        _ => vec![],
    }
}
/// What has moved, if anything: the most that a figure has changed.
pub(super) fn moved(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0., f32::max)
}

/// A text with a table, an equation, a picture and a note in the middle.
fn text_file() -> Vec<u8> {
    use ::document::edit::{Editor, TextPos};
    let p = |s: &str| format!("<w:p><w:r><w:t>{s}</w:t></w:r></w:p>");
    let line = |i: usize| p(&format!("Line {i} of the text"));
    let cell = |s: &str| format!("<w:tc><w:tcPr><w:tcW w:w=\"3000\" w:type=\"dxa\"/></w:tcPr>{}</w:tc>", p(s));
    let mut body: String = (0..150).map(line).collect();
    body += &format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"3000\"/><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr>{}{}</w:tr></w:tbl>", cell("InTable"), cell("Other"));
    body += "<w:p><m:oMath xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"><m:r><m:t>Equation</m:t></m:r></m:oMath></w:p>";
    body += &p("Picture");
    body += &p("Noted");
    body += &(150..400).map(line).collect::<String>();
    let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    let (a, z) = (x.find("<w:body>").unwrap() + 8, x.find("<w:sectPr").unwrap());
    q.set("word/document.xml", format!("{}{body}{}", &x[..a], &x[z..]).into_bytes());
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    let find = |e: &Editor, s: &str| {
        let mut p = e.start().p;
        while e.logical(p) != s {
            p = e.neighbor(p, 1).unwrap();
        }
        TextPos { p, i: s.len() as u32 }
    };
    let s = find(&e, "Noted");
    e.insert_note((s, s), false).unwrap();
    let s = find(&e, "Picture");
    let png = crate::clip::encode_png(&image::RgbaImage::from_pixel(90, 60, image::Rgba([200, 30, 30, 255]))).unwrap();
    e.insert_picture((s, s), png, None, "png", 90, 60).unwrap();
    e.bytes().unwrap()
}

/// Where a text is seen, on its first letters.
fn place_of(b: &Bench, s: &str) -> Option<(f32, f32)> {
    let Some(View::Word(v)) = b.app.view() else { return None };
    let [_, y0, _, h] = b.app.content;
    (0..v.pages.len()).find_map(|i| {
        let t = v.pages[i].texts.iter().find(|t| t.shape.text.contains(s))?;
        let (ox, oy) = v.origin(i);
        Some((ox + (t.x + 8.) * v.k(), oy + (t.y + t.h / 2.) * v.k())).filter(|p| p.1 > y0 + 20. && p.1 < y0 + h - 20.)
    })
}

#[test]
fn in_a_text() {
    let file = text_file();
    let mut bad = vec![];
    for changed in [false, true] {
        for on in ["InTable", "Equation", "Picture", "Noted", "picture"] {
            for how in HOWS {
                let mut b = Bench::new();
                b.open("gestures.docx", &file);
                if changed {
                    b.app.key(Key::Char('x'), Mods::default(), Some("x"));
                    b.paint();
                }
                b.app.move_to(450., 400.);
                let mark = if matches!(on, "picture" | "Equation") { "Picture" } else { on };
                let at = (0..400).find_map(|_| {
                    b.app.wheel(0., 120., Mods::default());
                    b.paint();
                    place_of(&b, mark)
                });
                let Some(mut at) = at else { panic!("{mark} is not seen") };
                if on == "picture" {
                    at.0 += 80.;
                }
                if on == "Equation" {
                    // It is alone in the paragraph before, in the middle of the line.
                    let Some(View::Word(v)) = b.app.view() else { panic!() };
                    at = (v.origin(0).0 + v.pages[0].width / 2. * v.k(), at.1 - 48.);
                }
                let before = seen(&mut b);
                gesture(&mut b, how, at);
                let m = moved(&before, &seen(&mut b));
                let Some(View::Word(v)) = b.app.view() else { panic!() };
                let said = v.current_selection().map(|s| (v.editor().unwrap().logical(s.1.p), s.0 != s.1));
                println!("{changed} {on} {how}: moved {m} {said:?}");
                let there = match on {
                    "Equation" => "\u{1}",
                    "picture" => "Picture\u{1}",
                    _ => on,
                };
                let there = matches!(how, "menu" | "shift") || said.as_ref().is_some_and(|s| s.0.starts_with(there));
                if m > 1. || !there {
                    bad.push(format!("{changed} {on} {how}: {m} {said:?}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The same with the other files of text, seen from near, from far and on several pages.
#[test]
fn in_other_texts() {
    let d = testdir::TempDir::new("gesture-others");
    let mut from = Bench::new();
    from.open("others.docx", &text_file());
    let mut bad = vec![];
    for ext in ["docx", "odt", "rtf", "txt", "html", "md"] {
        let path = d.join(format!("o.{ext}"));
        from.app.convert_to(&path).unwrap();
        let file = std::fs::read(&path).unwrap();
        for zoom in ZOOMS {
            for how in HOWS {
                let mut b = Bench::new();
                b.open(&format!("o.{ext}"), &file);
                b.app.move_to(450., 400.);
                zoomed(&mut b, zoom);
                for _ in 0..4 {
                    b.app.wheel(0., 330., Mods::default());
                    b.paint();
                }
                let Some((i, at)) = (20..150).find_map(|i| Some((i, place_of(&b, &format!("{i}")).filter(|p| p.1 > 300. && p.0 < 860.)?))) else {
                    bad.push(format!("{ext} {zoom:?}: nothing seen"));
                    continue;
                };
                // Seen from so near the lines start to the left of the window: there is nothing to click on.
                let [x0, y0, w, h] = b.app.content;
                let mut at = at;
                if at.0 < x0 + 20. {
                    b.app.wheel((at.0 - x0 - 60.) as f64, 0., Mods::default());
                    b.paint();
                    at = place_of(&b, &format!("{i}")).unwrap();
                }
                assert!(at.0 > x0 && at.0 < x0 + w && at.1 > y0 && at.1 < y0 + h, "{ext} {zoom:?}: {at:?} of {:?}", b.app.content);
                let before = seen(&mut b);
                gesture(&mut b, how, at);
                let m = moved(&before, &seen(&mut b));
                let Some(View::Word(v)) = b.app.view() else { panic!() };
                let said = v.current_selection().map(|s| (v.editor().unwrap().logical(s.1.p), s.0 != s.1)).unwrap_or_default();
                println!("{ext} {zoom:?} {how} on {i}: moved {m} {said:?}");
                if m > 1. || how != "menu" && !said.0.contains(&i.to_string()) {
                    bad.push(format!("{ext} {zoom:?} {how} on {i}: {m} {said:?} at {at:?} of {:?}", b.app.content));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// A cell half under the headers: a click leaves the sheet where it is, and writing in it shows the rest of
/// the cell and no more.
#[test]
fn in_a_cell_seen_in_part() {
    for zoom in ZOOMS {
        let mut b = Bench::new();
        b.app.new_workbook();
        b.wait();
        b.app.move_to(300., 450.);
        zoomed(&mut b, zoom);
        b.app.wheel(-9000., 0., Mods::default());
        b.paint();
        let [x, y, w, h] = b.sheet_box("C4");
        let start = b.sheet_box("A4")[0];
        let hidden = w * 0.6;
        b.app.wheel((x - start + hidden) as f64, 0., Mods::default());
        b.paint();
        let place = (start + w * 0.2, y + h / 2.);
        assert_eq!(b.a_sheet().place(place.0, place.1), Some((Some(3), Some(2))), "{zoom:?}");
        let before = seen(&mut b);
        gesture(&mut b, "click", place);
        assert!(moved(&before, &seen(&mut b)) < 1., "{zoom:?}");
        assert_eq!(b.sheet_selection(), ((3, 3), (3, 2)), "{zoom:?}");
        gesture(&mut b, "double", place);
        let m = moved(&before, &seen(&mut b));
        assert!((m - hidden).abs() < 1.5, "{zoom:?}: {m} and {hidden} were hidden");
    }
}

/// A picture dropped after scrolling goes in the paragraph it falls on, without moving the page.
#[test]
fn a_picture_dropped() {
    let d = testdir::TempDir::new("gesture-drop");
    let png = d.join("a.png");
    std::fs::write(&png, crate::clip::encode_png(&image::RgbaImage::from_pixel(20, 12, image::Rgba([9, 9, 200, 255]))).unwrap()).unwrap();
    for changed in [false, true] {
        let mut b = Bench::new();
        b.open("drop.docx", &text_file());
        if changed {
            b.app.key(Key::Char('x'), Mods::default(), Some("x"));
            b.paint();
        }
        b.app.move_to(450., 400.);
        b.app.wheel(0., 900., Mods::default());
        b.paint();
        let at = (30..60).find_map(|i| Some((i, place_of(&b, &format!("{i}")).filter(|p| p.1 > 350.)?)));
        let Some((i, at)) = at else { panic!() };
        let before = seen(&mut b);
        b.app.handle_event(Event::Dropped(vec![png.clone()], Some(at)));
        b.paint();
        assert!(moved(&before, &seen(&mut b)) < 1., "{changed} {before:?} {:?}", seen(&mut b));
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let s = v.editor().unwrap().logical(v.current_selection().unwrap().1.p);
        assert!(s.replace('\u{1}', "").contains(&i.to_string()), "{changed} {i:?} {s:?}");
    }
}

#[test]
fn in_a_sheet() {
    in_sheets("xlsx", AS_IT_IS);
    in_sheets("ods", NEAR);
    in_sheets("csv", &FAR[..4]);
    in_sheets("xlsx", A_BIT_NEAR);
    in_sheets("ods", VERY_NEAR);
}
fn in_sheets(ext: &str, zoom: &[f64]) {
    let mut e = Bench::new();
    e.app.new_workbook();
    e.wait();
    let mut c = crate::clip::Memory(Some(crate::clip::Offer::new((1..=300).map(|i| format!("{i}\tb{i}\t=A{i}*2")).collect::<Vec<_>>().join("\n"), None)));
    e.app.paste_from(&mut c);
    e.paint();
    let d = testdir::TempDir::new("gesture-sheet");
    let path = d.join(format!("g.{ext}"));
    e.app.convert_to(&path).unwrap();
    let plain = std::fs::read(&path).unwrap();
    let mut bad = vec![];
    for changed in [false, true] {
        for how_is in ["plain", "frozen", "split", "hidden"] {
            for how in HOWS {
                let mut b = Bench::new();
                b.open(&format!("g.{ext}"), &plain);
                if changed {
                    b.write_and_enter("7");
                }
                match how_is {
                    "frozen" => {
                        b.cell_at("B3");
                        b.app.make(Action::Freeze);
                    }
                    "split" => {
                        b.cell_at("C6");
                        b.app.make(Action::Dialog(dialog::Act::Calc(calc_tools::CalcAct::Split)));
                    }
                    "hidden" => {
                        b.cell_at("A20:A60");
                        b.app.make(Action::Hide(true, true));
                    }
                    _ => {}
                }
                b.cell_at("A1");
                b.paint();
                b.app.move_to(300., 450.);
                zoomed(&mut b, zoom);
                b.app.wheel(0., 1200., Mods::default());
                b.app.wheel(0., 37., Mods::default());
                // The zoom keeps what is under the mouse, so from near the first columns go under what is frozen
                // or the pane on the left.
                b.app.move_to(600., 450.);
                b.app.wheel(-9000., 0., Mods::default());
                b.paint();
                let before = seen(&mut b);
                let row = b.row_under(400.);
                let place = {
                    let c = b.sheet_box(&format!("B{row}"));
                    (c[0] + 20., c[1] + c[3] / 2.)
                };
                assert!(b.a_sheet().place(place.0, place.1) == Some((Some(row - 1), Some(1))), "{ext} {how_is} {zoom:?}: B{row} is not at {place:?}");
                gesture(&mut b, how, place);
                let m = moved(&before, &seen(&mut b));
                let sel = b.sheet_selection();
                println!("{ext} {changed} {how_is} {how} row {row}: moved {m} {sel:?}");
                let there = how == "menu" || sel == ((row - 1, row - 1), (row - 1, 1));
                if m > 1. || !there && how != "shift" {
                    let after = seen(&mut b);
                    let (c, a) = (b.sheet_box(&format!("B{row}")), b.sheet_box(&format!("A{row}")));
                    bad.push(format!("{ext} {changed} {how_is} {how} {row}: {m} {sel:?} at {place:?} of {:?}, A {a:?} B {c:?} before {before:?} after {after:?}", b.app.content));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
impl Bench {
    fn write_and_enter(&mut self, s: &str) {
        for c in s.chars() {
            self.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        self.app.key(Key::Enter, Mods::default(), None);
        self.paint();
    }
    pub(super) fn cell_at(&mut self, r: &str) {
        if let Some(View::Sheet(v)) = self.app.tabs.get_mut(0).map(|t| &mut t.view) {
            v.go_to_reference(r);
        }
        self.paint();
    }
    fn a_sheet(&self) -> &SheetView {
        let Some(View::Sheet(v)) = self.app.view() else { panic!() };
        v
    }
    fn sheet_box(&self, r: &str) -> Rect {
        self.a_sheet().bbox(::spreadsheet::Range::read(r).unwrap())
    }
    /// The row, from 1, at a height of the window.
    fn row_under(&self, y: f32) -> u32 {
        (10..900).find(|r| self.sheet_box(&format!("A{r}"))[1] >= y).unwrap()
    }
    /// The first and last row chosen, from 0, and the active cell.
    fn sheet_selection(&self) -> ((u32, u32), (u32, u32)) {
        let (r, c) = self.a_sheet().selection().unwrap();
        ((r.f0, r.f1), c)
    }
}

/// Typing and pasting go where the cursor is, and it is seen again; so it is in a sheet, whose
/// frozen and split parts take the mouse each in its own place.
#[test]
fn keys_and_panes_of_a_sheet() {
    let rows = (1..=300).map(|i| format!("{i};b{i};{i}")).collect::<Vec<_>>().join("\n");
    for how in ["type", "paste", "delete"] {
        let mut b = Bench::new();
        b.open("k.csv", rows.as_bytes());
        b.app.move_to(300., 400.);
        b.app.wheel(0., 2000., Mods::default());
        b.paint();
        let far = b.sheet_box("A1")[1];
        assert!(far < 0.);
        match how {
            "type" => b.write_and_enter("77"),
            "paste" => b.app.paste_from(&mut crate::clip::Memory(Some(crate::clip::Offer::new("77".into(), None)))),
            _ => drop(b.app.key(Key::Delete, Mods::default(), None)),
        }
        b.paint();
        let v = b.a_sheet();
        assert_eq!(v.workbook.visible(&v.sheet().unwrap(), 0, 0), if how == "delete" { "" } else { "77" }, "{how}");
        println!("{how}: from {far} to {}", b.sheet_box("A1")[1]);
        if how != "delete" {
            assert!(b.sheet_box("A1")[1] > 0., "{how}");
        }
    }
    for split in [false, true] {
        let mut b = Bench::new();
        b.open("p.csv", rows.as_bytes());
        b.cell_at("C4");
        b.app.make(if split { Action::Dialog(dialog::Act::Calc(calc_tools::CalcAct::Split)) } else { Action::Freeze });
        b.paint();
        // Where it is seen in the first pane, and the wheel in the last one.
        b.app.sheet_view().unwrap().end_pane(false);
        let top = b.sheet_box("B2");
        let top = (top[0] + 5., top[1] + top[3] / 2.);
        b.app.sheet_view().unwrap().end_pane(true);
        b.app.move_to(400., 450.);
        b.app.wheel(0., 1500., Mods::default());
        b.paint();
        let places = |b: &mut Bench| {
            let l = b.a_sheet().looks()[0];
            (l.origin, l.panes.second)
        };
        let before = places(&mut b);
        gesture(&mut b, "click", top);
        assert_eq!(before, places(&mut b), "{split}");
        assert_eq!(b.a_sheet().active_pane(), (split, split));
        assert_eq!(b.sheet_selection().1, (1, 1), "{split}");
    }
}

fn picture() -> Vec<u8> {
    crate::clip::encode_png(&image::RgbaImage::from_pixel(120, 80, image::Rgba([20, 160, 60, 255]))).unwrap()
}
struct Copied;
impl crate::clip::Render for Copied {
    fn formats(&self) -> Vec<&'static str> {
        vec![crate::clip::PNG]
    }
    fn render(&self, _: &str) -> Option<Vec<u8>> {
        Some(picture())
    }
}

/// On a picture and on a chart of a sheet that were out of sight.
#[test]
fn on_what_is_over_the_cells() {
    let mut e = Bench::new();
    e.app.new_workbook();
    e.wait();
    e.app.edit(|e, v| {
        e.write(&mut v.workbook, 0, vec![(20, 0, "1".into()), (21, 0, "2".into())])?;
        e.insert_image(&mut v.workbook, 0, (60, 1), picture(), "png", (120, 80))?;
        e.insert_chart(&mut v.workbook, 0, ::spreadsheet::Range { f0: 20, c0: 0, f1: 21, c1: 0 }, 0)
    });
    let d = testdir::TempDir::new("gesture-objects");
    for ext in ["xlsx", "ods"] {
        let path = d.join(format!("o.{ext}"));
        e.app.convert_to(&path).unwrap();
        let file = std::fs::read(&path).unwrap();
        for changed in [false, true] {
            for which in 0..2 {
                for how in HOWS {
                    let mut b = Bench::new();
                    b.open(&format!("o.{ext}"), &file);
                    if changed {
                        b.write_and_enter("7");
                    }
                    b.app.move_to(300., 400.);
                    let mut at = None;
                    for _ in 0..60 {
                        at = b.a_sheet().object_box(which).filter(|c| c[1] > 220. && c[1] + 60. < 560.);
                        if at.is_some() {
                            break;
                        }
                        b.app.wheel(0., 40., Mods::default());
                        b.paint();
                    }
                    let at = at.unwrap_or_else(|| panic!("{ext} {which} is not seen"));
                    let before = seen(&mut b);
                    gesture(&mut b, how, (at[0] + 30., at[1] + 20.));
                    let m = moved(&before, &seen(&mut b));
                    let picked = b.a_sheet().selected;
                    println!("{ext} {changed} {which} {how}: moved {m} {picked:?}");
                    assert!(m < 1. && (how == "menu" || picked == Some(which)), "{ext} {changed} {which} {how}: {m} {picked:?}");
                }
            }
        }
    }
}

/// Dropped files fall where they are let go; what is pasted out of sight is brought into it.
#[test]
fn pictures_on_a_sheet() {
    let rows = (1..=300).map(|i| format!("{i};b{i};{i}")).collect::<Vec<_>>().join("\n");
    let d = testdir::TempDir::new("gesture-drop-sheet");
    let png = d.join("a.png");
    std::fs::write(&png, picture()).unwrap();
    for dropped in [true, false] {
        let mut b = Bench::new();
        b.open("k.csv", rows.as_bytes());
        b.app.move_to(300., 400.);
        b.app.wheel(0., 2000., Mods::default());
        b.paint();
        let before = seen(&mut b);
        let row = b.row_under(350.);
        let c = b.sheet_box(&format!("C{row}"));
        if dropped {
            b.app.handle_event(Event::Dropped(vec![png.clone()], Some((c[0] + 9., c[1] + 9.))));
        } else {
            b.app.paste_from(&mut crate::clip::Memory(Some(crate::clip::Offer::new(String::new(), Some(std::sync::Arc::new(Copied))))));
        }
        b.paint();
        let o = b.a_sheet().object_box(0);
        println!("{dropped}: {o:?} {c:?}");
        let o = o.expect("in sight");
        if dropped {
            assert!(moved(&before, &seen(&mut b)) < 1. && (o[0] - c[0]).abs() < 3. && (o[1] - c[1]).abs() < 3.);
        }
    }
}

/// A key, a paste and an order of the menus that writes show the place where they write.
#[test]
fn keys_and_orders_in_a_text() {
    let file = text_file();
    let mut bad = vec![];
    for changed in [false, true] {
        for how in ["type", "paste", "enter", "table", "down", "all", "copy", "undo"] {
            let mut b = Bench::new();
            b.open("k.docx", &file);
            if changed {
                b.app.key(Key::Char('x'), Mods::default(), Some("x"));
                b.paint();
            }
            b.app.move_to(450., 400.);
            b.app.wheel(0., 3000., Mods::default());
            b.paint();
            let before = seen(&mut b);
            match how {
                "type" => drop(b.app.key(Key::Char('q'), Mods::default(), Some("q"))),
                "enter" => drop(b.app.key(Key::Enter, Mods::default(), None)),
                "down" => drop(b.app.key(Key::Down, Mods::default(), None)),
                "table" => drop(b.app.make(Action::Table(2, 2))),
                "all" => drop(b.app.make(Action::All)),
                "copy" => drop(b.app.make(Action::Copy)),
                "undo" => drop(b.app.make(Action::Undo)),
                _ => b.app.paste_from(&mut crate::clip::Memory(Some(crate::clip::Offer::text("pasted")))),
            }
            b.paint();
            let y = seen(&mut b)[1];
            println!("{changed} {how}: {} to {y}", before[1]);
            // The arrows of a text just opened start from what is seen.
            let still = matches!(how, "all" | "copy") || !changed && matches!(how, "undo" | "down");
            if ((y - before[1]).abs() < 1.) != still || !still && y < 0. {
                bad.push(format!("{changed} {how}: {} to {y}", before[1]));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The wheel goes past what is written, as far as the sheet goes, and comes back.
#[test]
fn past_the_data() {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    b.app.move_to(300., 400.);
    b.app.wheel(0., 600., Mods::default());
    b.app.wheel(600., 0., Mods::default());
    b.paint();
    let c = b.sheet_box("A1");
    assert!(c[1] < -300. && c[0] < -300., "{c:?}");
    let place = (300., 400.);
    gesture(&mut b, "click", place);
    let at = b.sheet_selection().1;
    assert!(at.0 > 30 && at.1 > 9, "{at:?}");
    // Twice: the numbers of the last rows take more room beside the columns.
    for _ in 0..2 {
        b.app.wheel(1e12, 1e12, Mods::default());
        b.paint();
    }
    let c = b.sheet_box("XFD1048576");
    assert!((c[0] + c[2] - b.app.content[0] - b.app.content[2]).abs() < 2. && (c[1] + c[3] - b.app.content[1] - b.app.content[3]).abs() < 2., "{c:?} {:?}", b.app.content);
    b.app.wheel(-1e12, -1e12, Mods::default());
    b.paint();
    assert!(b.sheet_box("A1")[1] > 100.);
}
