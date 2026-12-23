//! The rulers with the mouse, in a whole window.
use super::super::tests::Bench;
use super::*;
use document::edit::ParaChange;

const TALL: f32 = ruler::SIZE_R;

fn bench() -> Bench {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    for c in "Hola".chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.paint();
    b
}
fn vw(b: &mut Bench) -> &mut WordView {
    b.app.vw_layout().expect("a document")
}
/// Left, right and first line indents, and the tab stops.
fn paragraph(b: &mut Bench) -> ([f32; 3], Vec<f32>) {
    let v = vw(b);
    let p = v.current_selection().unwrap().0.p;
    v.with_editor(|e| e.paragraph(p).map(|q| ([q.prop.left, q.prop.right, q.prop.first_line].map(f32::round), q.prop.tabs.iter().map(|t| t.pos.round()).collect()))).flatten().unwrap()
}
fn drag(b: &mut Bench, from: (f32, f32), to: (f32, f32)) {
    // Two in a row are not a double click.
    b.app.writer_layout.ruler.forget_click();
    b.app.move_to(from.0, from.1);
    b.app.press(from.0, from.1, Mods { ctrl: true, ..Default::default() }, 1);
    b.app.move_to((from.0 + to.0) / 2., (from.1 + to.1) / 2.);
    b.paint();
    b.app.move_to(to.0, to.1);
    b.paint();
    b.app.release(to.0, to.1);
    b.paint();
}
/// Where a point of the page is across the window, and the top of the ruler.
fn at(b: &mut Bench, v: f32) -> (f32, f32) {
    let r = vw(b).ruled_page().unwrap();
    (r.x + v * r.k, b.app.content[1] - TALL)
}

#[test]
fn dragging_is_one_undo_step() {
    let mut b = bench();
    let r = vw(&mut b).ruled_page().unwrap();
    let k = r.k;
    let (left, top) = at(&mut b, r.margin[3]);
    assert_eq!(paragraph(&mut b), ([0.; 3], vec![]));
    // All the lines, then only the first one.
    drag(&mut b, (left, top + 17.), (left + 72. * k, top + 17.));
    assert_eq!(paragraph(&mut b).0, [72., 0., 0.]);
    drag(&mut b, (left + 72. * k, top + 4.), (left + 90. * k, top + 4.));
    assert_eq!(paragraph(&mut b).0, [72., 0., 18.]);
    // A click puts a tab stop; dragged, it moves; off the ruler, it goes away.
    drag(&mut b, (left + 200. * k, top + 6.), (left + 200. * k, top + 6.));
    assert_eq!(paragraph(&mut b).1, [200.]);
    drag(&mut b, (left + 200. * k, top + 6.), (left + 240. * k, top + 6.));
    assert_eq!(paragraph(&mut b).1, [240.]);
    drag(&mut b, (left + 240. * k, top + 6.), (left + 240. * k, top + 90.));
    assert!(paragraph(&mut b).1.is_empty());
    for tabs in [vec![240.], vec![200.], vec![]] {
        b.app.make(Action::Undo);
        assert_eq!(paragraph(&mut b), ([72., 0., 18.], tabs));
    }
    b.app.make(Action::Undo);
    assert_eq!(paragraph(&mut b).0, [72., 0., 0.]);
    b.app.make(Action::Undo);
    assert_eq!(paragraph(&mut b).0, [0.; 3]);
}

#[test]
fn margins_of_the_page() {
    let mut b = bench();
    let r = vw(&mut b).ruled_page().unwrap();
    let (left, top) = at(&mut b, r.margin[3]);
    drag(&mut b, (left - 7., top + 6.), (left - 7. - 36. * r.k, top + 6.));
    let x = b.app.content[0] - TALL / 2.;
    let y = r.y + r.margin[0] * r.k;
    drag(&mut b, (x, y - 5.), (x, y - 5. - 18. * r.k));
    let m = vw(&mut b).ruled_page().unwrap().margin;
    assert!((m[3] - r.margin[3] + 36.).abs() < 1. && (m[0] - r.margin[0] + 18.).abs() < 1., "{m:?}");
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(vw(&mut b).ruled_page().unwrap().margin, r.margin);
}

#[test]
fn esc_leaves_it_as_it_was() {
    let mut b = bench();
    let r = vw(&mut b).ruled_page().unwrap();
    let (left, top) = at(&mut b, r.margin[3]);
    b.app.move_to(left, top + 17.);
    b.app.press(left, top + 17., Mods::default(), 1);
    b.app.move_to(left + 80., top + 17.);
    b.paint();
    b.key(Key::Esc, false);
    b.app.release(left + 80., top + 17.);
    assert_eq!(paragraph(&mut b).0, [0.; 3]);
}

#[test]
fn hidden_it_takes_nothing() {
    let mut b = bench();
    let on = b.app.content;
    let rulers = |b: &Bench| b.app.areas.iter().filter(|a| matches!(a.1, Action::WriterLayout(Am::Ruler(_) | Am::RulerTab))).count();
    assert_eq!(rulers(&b), 3);
    b.app.writer_layout_cmd(Am::Rulers);
    b.paint();
    assert_eq!(rulers(&b), 0);
    assert_eq!(b.app.content, [on[0] - TALL, on[1] - TALL, on[2] + TALL, on[3] + TALL]);
    b.app.writer_layout_cmd(Am::Rulers);
    b.paint();
    assert_eq!(b.app.content, on);
}

#[test]
fn in_a_column_it_counts_from_the_column() {
    let mut b = bench();
    b.app.edit_word(|e, s| e.paragraph_format(s, &ParaChange { left: Some(20.), ..Default::default() }, None));
    b.paint();
    let v = vw(&mut b);
    let mut r = v.ruled_page().unwrap();
    let w = r.width - r.margin[1] - r.margin[3];
    assert_eq!(v.ruled_box(&r, 1, 36., &[], false), Some((r.margin[3], r.margin[3] + w)));
    // In the second of two columns.
    let (p, _, y) = r.cursor.unwrap();
    r.cursor = Some((p, r.margin[3] + w * 0.75, y));
    let (a, z) = v.ruled_box(&r, 2, 36., &[], false).unwrap();
    assert!((a - (r.margin[3] + w / 2. + 18.)).abs() < 0.1 && (z - r.margin[3] - w).abs() < 0.1, "{a} {z}");
}

#[test]
fn follows_the_zoom_and_the_pages_side_by_side() {
    use crate::word_view::Fit;
    let mut b = bench();
    for _ in 0..3 {
        b.app.make(Action::PageBreak);
    }
    b.paint();
    vw(&mut b).set_fit(Fit::Width);
    b.paint();
    let width = b.app.content[2];
    let r = vw(&mut b).ruled_page().unwrap();
    assert!(r.width * r.k <= width && r.width * r.k > width - 60., "the page fills what the rulers leave: {} of {width}", r.width * r.k);
    // Without rulers there is more room, and the page takes it.
    b.app.make(Action::WriterLayout(Am::Rulers));
    b.paint();
    assert!(vw(&mut b).ruled_page().unwrap().k > r.k);
    b.app.make(Action::WriterLayout(Am::Rulers));
    b.paint();
    assert_eq!(vw(&mut b).ruled_page().unwrap().k, r.k);
    // Two in a row: the ruler goes over the page with the cursor, the fourth, on the right.
    vw(&mut b).set_fit(Fit::Pages(2));
    b.paint();
    for c in "Hola".chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.paint();
    let r = vw(&mut b).ruled_page().unwrap();
    let middle = b.app.content[0] + b.app.content[2] / 2.;
    assert!(r.page_idx == 3 && r.x > middle, "{r:?}");
    let (left, top) = at(&mut b, r.margin[3]);
    drag(&mut b, (left, top + 17.), (left + 72. * r.k, top + 17.));
    assert_eq!(paragraph(&mut b).0, [72., 0., 0.]);
}

/// On an even page the inner margin is on the right, and what is dragged leaves out the gutter.
#[test]
fn margins_of_facing_pages() {
    let mut b = bench();
    b.app.key(Key::Enter, Mods { ctrl: true, ..Default::default() }, None);
    b.app.writer_layout_cmd(Am::PageFormat);
    let d = b.app.writer_layout.dialog.as_mut().unwrap();
    for (i, v) in [(6, "3"), (7, "2"), (13, "1")] {
        if let dialog::Value::Length(c, ..) = &mut d.fields[i].1 {
            *c = crate::ui::TextField::new(v);
        }
    }
    d.fields[14].1 = dialog::Value::Check(true);
    b.app.writer_layout_cmd(Am::Accept);
    b.paint();
    const CM: f32 = 72. / 2.54;
    let near = |a: f32, b: f32| (a - b).abs() < 0.6;
    let v = vw(&mut b);
    assert!(near(v.pages[0].margin[3], 4. * CM) && near(v.pages[1].margin[3], 2. * CM) && near(v.pages[1].margin[1], 4. * CM), "{:?}", v.pages[1].margin);
    let r = v.ruled_page().unwrap();
    assert_eq!((r.page_idx, r.margin), (1, v.pages[1].margin));
    // The right side of the second page: the inner margin, a centimetre wider.
    let (right, top) = at(&mut b, r.width - r.margin[1]);
    drag(&mut b, (right + 7., top + 6.), (right + 7. - CM * r.k, top + 6.));
    let s = vw(&mut b).section().unwrap();
    assert!(near(s.margin[3], 5. * CM) && near(s.gutter, CM) && near(s.margin[1], 2. * CM), "{:?} {}", s.margin, s.gutter);
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    b.paint();
    let v = vw(&mut b);
    assert!(!v.document().unwrap().mirrored && v.section().unwrap().gutter == 0.);
}
