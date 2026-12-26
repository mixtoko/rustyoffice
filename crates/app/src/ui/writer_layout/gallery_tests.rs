//! Every shape of the gallery, in ODT and back.
use crate::ui::impress::SHAPE_LIBRARY;
use document::edit::{Editor, NewShape, ShapeKind, TextPos};
use document::{Drawing, RunContent};

/// What is drawn of a shape, without its text, and the text.
fn look(d: &Drawing) -> (String, String) {
    let inside = |b: &[document::Block]| {
        let mut t = String::new();
        document::paragraphs(b, &mut |p| t += &p.text());
        t
    };
    // Centimetres in ODF do not give the same hundredths.
    let edge = |b: &Option<(f32, u32)>| b.map(|b| ((b.0 * 10.).round(), b.1));
    match d {
        Drawing::Rect { blocks, background, border, ellipse, .. } => (format!("{ellipse} {background:?} {:?}", edge(border)), inside(blocks)),
        Drawing::Figure { geometry, background, border, inside: i, .. } => (format!("{geometry} {background:?} {:?}", edge(border)), i.as_ref().map_or(String::new(), |i| look(i).1)),
        Drawing::Line { thickness, color, rise } => (format!("{rise} {:?}", edge(&Some((*thickness, *color)))), String::new()),
        // It is as tall as its text.
        Drawing::Grows(d) => {
            let (kind, text) = look(d);
            (format!("grows {kind}"), text)
        }
        x => (format!("{x:?}"), String::new()),
    }
}
fn drawn(e: &Editor) -> Vec<(String, [f32; 2], String)> {
    let mut v = vec![];
    for s in &e.doc.sections {
        document::paragraphs(&s.blocks, &mut |p| {
            for c in &p.chunks {
                let RunContent::Object(o) = &c.content else { continue };
                let (kind, text) = look(&o.drawing);
                v.push((kind, [o.width, o.height], text));
            }
        });
    }
    v
}
fn all() -> Vec<ShapeKind> {
    let usual = [ShapeKind::Rectangle, ShapeKind::Rounded, ShapeKind::Ellipse, ShapeKind::Arrow, ShapeKind::Line, ShapeKind::TextBox];
    SHAPE_LIBRARY.iter().flat_map(|g| g.1).map(|s| ShapeKind::Preset(s.1)).chain(usual).collect()
}
fn gallery() -> Editor {
    let mut e = Editor::blank();
    for (i, g) in all().into_iter().enumerate() {
        let p = e.doc.sections[0].blocks.iter().rev().find_map(|b| if let document::Block::Paragraph(p) = b { Some(p.id) } else { None }).unwrap();
        let s = TextPos { p, i: 0 };
        let f = NewShape { kind: g, fill: Some(0x4472C4), shape_outline: Some((1., 0x2F528F)), text: format!("t{i}"), width: 90., height: 60., x: Some(80.), y: 5. };
        let s = e.insert_shape((s, s), &f).unwrap();
        e.split(s).unwrap();
    }
    e
}

#[test]
fn every_shape_goes_to_odt_and_back() {
    // Set `GALLERY_ODT` to look at both files in another program.
    let mut e = gallery();
    let before = drawn(&e);
    let names = all();
    assert_eq!(before.len(), names.len());
    let r = odf::text::from_docx(&e.bytes().unwrap()).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    if let Ok(p) = std::env::var("GALLERY_ODT") {
        std::fs::write(&p, &r.bytes).unwrap();
        std::fs::write(format!("{p}.docx"), e.bytes().unwrap()).unwrap();
    }
    let e = Editor::new(odf::text::to_docx(&r.bytes).unwrap().bytes).unwrap();
    let after = drawn(&e);
    assert_eq!(after.len(), names.len());
    let bad: Vec<String> = names.iter().zip(before.iter().zip(&after)).filter(|(_, (a, b))| a.2 != b.2 || (0..2).any(|k| (a.1[k] - b.1[k]).abs() > 0.5) || a.0 != b.0).map(|(n, (a, b))| format!("{n:?}: {:?} {:?}\n   {}\n   {}", a.1, b.1, a.0.chars().take(400).collect::<String>(), b.0.chars().take(400).collect::<String>())).collect();
    assert!(bad.is_empty(), "{} de {}:\n{}", bad.len(), names.len(), bad.join("\n"));
}
