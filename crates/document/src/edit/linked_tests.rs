use super::*;
use crate::edit::objects::{NewShape, ShapeKind};

fn at(e: &Editor) -> Selection {
    (e.start(), e.start())
}
/// A document with `n` text boxes, each in a paragraph, the first one with some text.
fn boxes(n: usize) -> (Editor, Vec<u32>) {
    let mut e = Editor::blank();
    let s = at(&e);
    e.write(s, "body", &[]).unwrap();
    let mut v = vec![];
    for i in 0..n {
        let s = (e.final_body(), e.final_body());
        let s = e.split(s).unwrap();
        let f = NewShape { kind: ShapeKind::TextBox, fill: None, shape_outline: None, text: if i == 0 { "one\ntwo".into() } else { String::new() }, width: 100., height: 30., x: None, y: 0. };
        let s = e.insert_shape(s, &f).unwrap();
        v.push(e.object_at(TextPos { p: s.0.p, i: s.0.i - 1 }).unwrap());
    }
    (e, v)
}
impl Editor {
    /// End of the last paragraph that is not in a box.
    fn final_body(&self) -> TextPos {
        let Some(Block::Paragraph(p)) = self.doc.sections[0].blocks.last() else { panic!() };
        TextPos { p: p.id, i: self.len(p.id) }
    }
    fn chain(&self) -> Vec<(u32, u32, u32)> {
        let mut v: Vec<_> = self.shapes().iter().filter_map(|s| s.link.map(|l| (l.id, l.seq, s.drawing))).collect();
        v.sort_unstable();
        v
    }
}
fn all_text(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    e.doc.sections.iter().for_each(|s| paragraphs(&s.blocks, &mut |p| v.push(p.text())));
    v.retain(|t| !t.trim().is_empty() && t != "\u{1}");
    v
}
fn reopened(e: &mut Editor) -> Editor {
    Editor::new(e.bytes().unwrap()).unwrap()
}

#[test]
fn link_edit_save_and_unlink() {
    let (mut e, v) = boxes(4);
    assert_eq!(e.box_links(v[0]), BoxLinks { free: true, ..Default::default() });
    let s = at(&e);
    e.link_boxes(s, v[0], v[1]).unwrap();
    e.link_boxes(s, v[1], v[2]).unwrap();
    assert_eq!(e.chain(), [(1, 0, v[0]), (1, 1, v[1]), (1, 2, v[2])]);
    assert_eq!(e.box_links(v[1]), BoxLinks { free: false, goes_on: true, comes_from: true });
    // One that goes on already, one that is linked, itself, and one with text.
    assert!(e.link_boxes(s, v[0], v[3]).is_err() && e.link_boxes(s, v[3], v[1]).is_err() && e.link_boxes(s, v[3], v[3]).is_err() && e.link_boxes(s, v[3], v[0]).is_err());
    assert!(e.link_boxes(s, v[2], v[0]).is_err(), "never in a circle");
    // The text is seen and changed from any of them.
    assert_eq!(e.shape_text(v[2]).as_deref(), Some("one\ntwo"));
    e.set_shape_text(s, v[2], "one\ntwo\nthree").unwrap();
    let mut p = 0;
    paragraphs(&e.doc.sections[0].blocks, &mut |q| if q.text() == "two" { p = q.id });
    assert!(e.in_linked_box(p) && !e.in_linked_box(e.start().p));
    e.write((TextPos { p, i: 3 }, TextPos { p, i: 3 }), "!", &[]).unwrap();
    let r = reopened(&mut e);
    assert_eq!((r.chain().len(), all_text(&r)), (3, all_text(&e)));
    assert!(all_text(&r).contains(&"two!".into()) && r.doc.linked_boxes);
    // In two, and back.
    e.unlink_box(s, v[0]).unwrap();
    assert_eq!(e.chain(), [(2, 0, v[1]), (2, 1, v[2])]);
    assert_eq!(e.shape_text(v[2]).as_deref(), Some(""));
    assert_eq!(e.shape_text(v[0]).as_deref(), Some("one\ntwo!\nthree"));
    e.undo(false).unwrap();
    assert_eq!(e.chain().len(), 3);
    e.undo(true).unwrap();
    e.unlink_box(s, v[1]).unwrap();
    assert!(e.chain().is_empty() && !e.doc.linked_boxes && e.unlink_box(s, v[1]).is_err());
    let n = all_text(&e).len();
    assert_eq!(all_text(&reopened(&mut e)).len(), n);
}

#[test]
fn deleting_boxes_keeps_the_text() {
    let (mut e, v) = boxes(4);
    let s = at(&e);
    for i in 0..3 {
        e.link_boxes(s, v[i], v[i + 1]).unwrap();
    }
    let t = all_text(&e);
    e.delete_object(s, v[1]).unwrap();
    assert_eq!(e.chain(), [(1, 0, v[0]), (1, 1, v[2]), (1, 2, v[3])]);
    e.delete_object(s, v[0]).unwrap();
    assert_eq!((e.chain(), all_text(&e)), (vec![(1, 0, v[2]), (1, 1, v[3])], t.clone()));
    e.undo(false).unwrap();
    assert_eq!((e.chain().len(), all_text(&e)), (3, t.clone()));
    e.undo(false).unwrap();
    assert_eq!((e.chain().len(), all_text(&e)), (4, t));
}

#[test]
fn copies_have_chains_of_their_own() {
    let (mut e, v) = boxes(2);
    let s = at(&e);
    e.link_boxes(s, v[0], v[1]).unwrap();
    let all = e.copy((e.start(), e.final_body())).unwrap();
    let end = (e.final_body(), e.final_body());
    e.paste(end, &all).unwrap();
    let c = e.chain();
    assert_eq!(c.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(), [(1, 0), (1, 1), (2, 0), (2, 1)]);
    assert_eq!((c[0].2, c[1].2), (v[0], v[1]));
    // Only the second one: it is a box like any other.
    let p = e.paragraph_of(v[1]).unwrap();
    let one = e.copy((TextPos { p, i: 0 }, TextPos { p, i: 1 })).unwrap();
    let end = (e.final_body(), e.final_body());
    e.paste(end, &one).unwrap();
    assert_eq!(e.chain(), c);
    // The first one, erased as text: the other is left alone and empty.
    let p = e.paragraph_of(v[0]).unwrap();
    e.delete((TextPos { p, i: 0 }, TextPos { p, i: 1 })).unwrap();
    assert_eq!(e.chain().iter().map(|x| x.0).collect::<Vec<_>>(), [2, 2]);
}

#[test]
fn merged_copies_have_chains_of_their_own() {
    let (mut e, v) = boxes(3);
    let s = at(&e);
    e.link_boxes(s, v[0], v[1]).unwrap();
    e.link_boxes(s, v[1], v[2]).unwrap();
    e.insert_merge_field(s, "Name").unwrap();
    let d = crate::merge::Data::new_ones([vec!["Name".to_string()], vec!["Ann".into()], vec!["Bob".into()]]);
    let b = e.merge_template().unwrap().generate(&d, &[0, 1], &mut |_| true).unwrap();
    let r = Editor::new(b).unwrap();
    assert_eq!(r.chain().iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(), [(1000, 0), (1000, 1), (1000, 2), (1001, 0), (1001, 1), (1001, 2)]);
}

/// The text of a chain is all in its first box: covering another one takes it away as well.
#[test]
fn a_covered_box_does_not_give_its_text_to_the_next() {
    let (mut e, v) = boxes(4);
    let s = at(&e);
    e.link_boxes(s, v[0], v[1]).unwrap();
    e.link_boxes(s, v[1], v[2]).unwrap();
    // Any of them: the first, one in the middle and the last. The fourth is on its own.
    for (marked, stays) in [(0, false), (1, false), (2, false), (3, true)] {
        let mut d = e.doc.clone();
        let mut n = 0;
        for b in &mut d.sections[0].blocks {
            let Block::Paragraph(p) = b else { panic!() };
            for t in p.chunks.iter_mut().filter(|t| matches!(t.content, RunContent::Object(_))) {
                if n == marked {
                    Arc::make_mut(&mut t.prop).background = Some(crate::redact::MARK);
                }
                n += 1;
            }
        }
        assert_eq!(n, 4);
        let r = crate::redact::redact(&d);
        let said = format!("{:?}", r.doc.sections);
        assert_eq!((said.contains("two"), said.contains("body")), (stays, true), "{marked}");
        assert_eq!(r.covered, if stays { 1 } else { 3 }, "{marked}");
    }
}
