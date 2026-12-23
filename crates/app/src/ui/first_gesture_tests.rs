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
                b.app.move_to(x + 6., y + 1.);
                b.app.move_to(x + 24., y + 2.);
                b.app.release(x + 24., y + 2.);
            } else {
                b.app.release(x, y);
            }
        }
    }
    b.paint();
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
                let mark = if on == "picture" { "Picture" } else { on };
                let at = (0..400).find_map(|_| {
                    b.app.wheel(0., 120., Mods::default());
                    b.paint();
                    place_of(&b, mark)
                });
                let Some(mut at) = at else { panic!("{mark} is not seen") };
                if on == "picture" {
                    at.0 += 80.;
                }
                let before = seen(&mut b);
                gesture(&mut b, how, at);
                let m = moved(&before, &seen(&mut b));
                let Some(View::Word(v)) = b.app.view() else { panic!() };
                let said = v.current_selection().map(|s| (v.editor().unwrap().logical(s.1.p), s.0 != s.1));
                println!("{changed} {on} {how}: moved {m} {said:?}");
                if m > 1. {
                    bad.push(format!("{changed} {on} {how}: {m}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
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
        assert!(s.contains(&i.to_string()), "{changed} {i} {s}");
    }
}

#[test]
fn in_a_sheet() {
    let mut e = Bench::new();
    e.app.new_workbook();
    e.wait();
    let mut c = crate::clip::Memory(Some(crate::clip::Offer::new((1..=300).map(|i| format!("{i}\tb{i}\t=A{i}*2")).collect::<Vec<_>>().join("\n"), None)));
    e.app.paste_from(&mut c);
    e.paint();
    let d = testdir::TempDir::new("gesture-sheet");
    let path = d.join("g.xlsx");
    e.app.convert_to(&path).unwrap();
    let plain = std::fs::read(&path).unwrap();
    let mut bad = vec![];
    for changed in [false, true] {
        for how_is in ["plain", "frozen", "split", "hidden"] {
            for how in HOWS {
                let mut b = Bench::new();
                b.open("g.xlsx", &plain);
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
                b.app.wheel(0., 1200., Mods::default());
                b.app.wheel(0., 37., Mods::default());
                b.paint();
                let before = seen(&mut b);
                let row = b.row_under(400.);
                let place = {
                    let c = b.sheet_box(&format!("B{row}"));
                    (c[0] + 20., c[1] + c[3] / 2.)
                };
                gesture(&mut b, how, place);
                let m = moved(&before, &seen(&mut b));
                let sel = b.sheet_selection();
                println!("{changed} {how_is} {how} row {row}: moved {m} {sel:?}");
                let there = how == "menu" || sel.0 .1 >= row - 1 && sel.1 .0 == row - 1;
                if m > 1. || !there && how != "shift" {
                    bad.push(format!("{changed} {how_is} {how} {row}: {m} {sel:?}"));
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
    fn cell_at(&mut self, r: &str) {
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
