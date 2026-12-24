//! Charts and objects with a document inside are handled with the mouse and the keys as the rest: in the
//! text, in a note, and in merged cells.
use super::super::tests::Bench;
use super::handling_tests::*;
use super::tools_tests::{bench, vw};
use super::*;

fn chart(b: &mut Bench) {
    use ooxml::chart::{data, preset};
    let g = preset::sample(0, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
    let book = data::book(&data::table(&g).rows).unwrap();
    b.app.edit_word(|e, s| e.insert_chart(s, &g, book));
    b.paint();
}
fn embedded(b: &mut Bench) {
    let png = crate::clip::encode_png(&image::RgbaImage::new(8, 4)).unwrap();
    let f = ooxml::embedded::by_ext("xlsx").unwrap();
    let (sheet, _) = crate::embedded::blank(ooxml::embedded::Kind::Sheet).unwrap();
    b.app.edit_word(|e, s| e.insert_embedded(s, sheet, &f, png, (120., 60.)));
    b.paint();
}
/// Three paragraphs, and the cursor in the first, in a note, in a cell, or in one that joins four.
fn placed(place: &str) -> Bench {
    let mut b = bench("");
    b.app.edit_word(|e, s| e.paste_text(s, "first\nsecond\nthird"));
    let start = vw(&mut b).editor().unwrap().start();
    vw(&mut b).go_to_pos((start, start));
    match place {
        "note" => {
            b.app.edit_word(|e, s| e.insert_note(s, false));
        }
        "cell" | "merged" => {
            b.app.edit_word(|e, s| e.insert_table(s, 3, 3));
        }
        _ => {}
    }
    if place == "merged" {
        let first = vw(&mut b).cursor_pos().unwrap();
        for _ in 0..4 { b.app.key(Key::Tab, NO, None); }
        let last = vw(&mut b).cursor_pos().unwrap();
        vw(&mut b).go_to_pos((first, last));
        b.app.edit_word(|e, s| e.merge_cells(s));
    }
    b.paint();
    b
}
fn close(a: [i32; 4], b: [i32; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 2)
}
const PLACES: [&str; 4] = ["text", "note", "cell", "merged"];

#[test]
fn one_in_line_is_handled_wherever_it_is() {
    for place in PLACES {
        for (what, put) in [("chart", chart as fn(&mut Bench)), ("object", embedded)] {
            let name = format!("{what} in {place}");
            let mut b = placed(place);
            put(&mut b);
            let o = all(&mut b)[0];
            // Small, so that there is room for more.
            b.app.edit_word(|e, s| e.object_size(s, o.id, 100., 60.));
            b.app.leave_chosen(vec![]);
            b.paint();
            let o = all(&mut b)[0];
            let p = at(&mut b, o, 0.5, 0.5);
            click(&mut b, p, NO);
            let [c] = chosen(&mut b)[..] else { panic!("{name}: not chosen") };
            assert!(close(c, [c[0], c[1], 100, 60]), "{name}: {c:?}");
            let p = at(&mut b, o, 1., 1.);
            drag(&mut b, p, (20., 10.), NO, false);
            let c = chosen(&mut b)[0];
            assert!(close(c, [c[0], c[1], 120, 70]), "{name}: {c:?}");
            // Its paragraph is the one that is aligned.
            b.app.make(Action::HAlign(1));
            b.paint();
            let e = vw(&mut b).editor().unwrap();
            assert_eq!(e.paragraph(o.position.p).unwrap().prop.align, document::Align::Center, "{name}");
            assert_eq!(chosen(&mut b).len(), 1, "{name}");
            key(&mut b, Key::Char('d'), CTRL);
            assert_eq!((all(&mut b).len(), chosen(&mut b).len()), (2, 1), "{name}");
            saved(&mut b);
            key(&mut b, Key::Delete, NO);
            assert_eq!(all(&mut b).len(), 1, "{name}");
            for _ in 0..2 { b.app.make(Action::Undo); }
            b.paint();
            assert_eq!(all(&mut b).len(), 1, "{name}");
            saved(&mut b);
        }
    }
}
/// It goes where it is left, also in a note and in a cell, whose text it is placed from.
#[test]
fn a_floating_one_goes_where_it_is_left() {
    for place in PLACES {
        for (what, put) in [("chart", chart as fn(&mut Bench)), ("object", embedded)] {
            let name = format!("{what} in {place}");
            let mut b = placed(place);
            put(&mut b);
            let id = all(&mut b)[0].id;
            b.app.choose_object(id);
            b.app.object_cmd(Am::Wrap(1));
            b.app.edit_word(|e, s| e.object_size(s, id, 60., 40.));
            b.app.leave_chosen(vec![]);
            b.paint();
            let o = all(&mut b)[0];
            assert!(o.floating, "{name}");
            let from = boxes(&mut b)[0];
            let p = at(&mut b, o, 0.5, 0.5);
            drag(&mut b, p, (45., 8.), NO, false);
            // The foot of the page grows upwards, and a cell keeps what it has inside.
            let down = |v: [i32; 4]| if place == "note" { [v[0], 0, v[2], v[3]] } else { v };
            let to = chosen(&mut b)[0];
            assert!(close(down(to), down([from[0] + 45, from[1] + 8, 60, 40])), "{name}: {from:?} {to:?}");
            key(&mut b, Key::Left, NO);
            let left = chosen(&mut b)[0];
            assert!(left[0] < to[0] && left[0] >= from[0], "{name}: {to:?} {left:?}");
            key(&mut b, Key::Char('d'), CTRL);
            assert_eq!((all(&mut b).len(), chosen(&mut b).len()), (2, 1), "{name}");
            let new = chosen(&mut b)[0];
            assert!((new[0] - left[0] - 18).abs() <= 2, "{name}: {left:?} {new:?}");
            key(&mut b, Key::Tab, NO);
            assert_ne!(chosen(&mut b), [new], "{name}");
            saved(&mut b);
            key(&mut b, Key::Delete, NO);
            assert_eq!(boxes(&mut b).len(), 1, "{name}");
            // Each is one step.
            for _ in 0..4 { b.app.make(Action::Undo); }
            b.paint();
            assert_eq!(boxes(&mut b), [from], "{name}");
            saved(&mut b);
        }
    }
}
/// The edge that a merged cell covers is not there to be dragged; the ones that are seen are.
#[test]
fn a_covered_column_edge_is_not_dragged() {
    let mut b = placed("merged");
    let v = vw(&mut b);
    let t = v.pages[0].tables[0].clone();
    let mut rows: Vec<f32> = t.cells.iter().map(|c| c.bbox[1]).collect();
    rows.sort_by(f32::total_cmp);
    rows.dedup();
    let edge = |b: &mut Bench, k: usize, row: usize| {
        let v = vw(b);
        let [x, y, ..] = v.to_screen(0, [t.bbox[0] + t.borders[k], rows[row] + 4., 0., 0.]);
        v.column_border(x, y).map(|c| c.k)
    };
    assert_eq!([edge(&mut b, 1, 0), edge(&mut b, 1, 1), edge(&mut b, 1, 2)], [None, None, Some(1)]);
    assert_eq!([edge(&mut b, 2, 0), edge(&mut b, 2, 1), edge(&mut b, 3, 0)], [Some(2), Some(2), Some(3)]);
}
