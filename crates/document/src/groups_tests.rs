//! Shapes and pictures in groups.
use crate::edit::*;
use crate::index_tests::{editor_with, p, part, texts};
use crate::{Drawing, Place, RunContent};

fn objects(e: &Editor) -> Vec<(u32, crate::Object)> {
    let mut v = vec![];
    for s in &e.doc.sections {
        crate::paragraphs(&s.blocks, &mut |q| {
            let mut i = 0;
            for t in &q.chunks {
                if let RunContent::Object(o) = &t.content {
                    v.push((e.object_at(TextPos { p: q.id, i }).unwrap(), (**o).clone()));
                }
                i += t.content.len() as u32;
            }
        });
    }
    v
}
/// The start of the first paragraph of the body, not that of a shape in it.
fn first(e: &Editor) -> TextPos {
    let crate::Block::Paragraph(p) = &e.doc.sections[0].blocks[0] else { panic!() };
    TextPos { p: p.id, i: 0 }
}
fn shape(e: &mut Editor, text: &str, x: f32, y: f32) -> u32 {
    let s = first(e);
    let f = NewShape { kind: ShapeKind::Ellipse, fill: Some(0xFF0000), shape_outline: None, text: text.into(), width: 50., height: 30., x: Some(x), y };
    let before: Vec<u32> = objects(e).iter().map(|o| o.0).collect();
    e.insert_shape((s, s), &f).unwrap();
    objects(e).iter().map(|o| o.0).find(|i| !before.contains(i)).unwrap()
}
fn group(o: &crate::Object) -> &[([f32; 4], Drawing)] {
    let Drawing::Group(v) = &o.drawing else { panic!("no es un grupo: {:?}", o.drawing) };
    v
}
const PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0D, b'I', b'D', b'A', b'T', 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0, 5, 0, 1, 0xFF, 0x56, 0xC7, 0x2F, 0x0D, 0, 0,
    0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82,
];

#[test]
fn together_scaled_and_apart() {
    let mut e = editor_with(&["a", "b"].map(p).concat());
    let (a, b) = (shape(&mut e, "uno", 100., 10.), shape(&mut e, "dos", 200., 60.));
    e.set_alt_text((first(&e), first(&e)), b, "la segunda").unwrap();
    let before = part(&mut e, "word/document.xml");
    let crate::Block::Paragraph(q) = &e.doc.sections[0].blocks[1] else { panic!() };
    let target = q.id;
    let s = (first(&e), first(&e));
    let (s, g) = e.group_objects(s, &[(a, [100., 110., 50., 30.]), (b, [200., 160., 50., 30.])], target, 90.).unwrap();
    let v = objects(&e);
    assert_eq!((v.len(), v[0].0), (1, g));
    assert!(e.is_group(g) && (v[0].1.width, v[0].1.height) == (150., 80.));
    let boxes: Vec<[f32; 4]> = group(&v[0].1).iter().map(|x| x.0).collect();
    assert_eq!(boxes, [[0., 0., 50., 30.], [100., 50., 50., 30.]]);
    let f = e.frame_position(g).unwrap();
    assert_eq!((f.h.1, f.v.1), (Place::Offset(100.), Place::Offset(20.)));
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("<wps:cNvPr id=") && x.contains("descr=\"la segunda\"") && x.matches("<w:drawing").count() == 1, "{x}");
    // Its text is still there to be written.
    assert_eq!(texts(&e).iter().filter(|t| *t == "uno" || *t == "dos").count(), 2);
    // As a whole, twice as big.
    let s = e.object_size(s, g, 300., 160.).unwrap();
    assert_eq!(group(&objects(&e)[0].1)[1].0, [200., 100., 100., 60.]);
    let (_, ids) = e.ungroup_object(s, g, (100., 110.), target, 90.).unwrap();
    let v = objects(&e);
    assert_eq!(v.iter().map(|o| o.0).collect::<Vec<_>>(), ids);
    assert!(v.iter().all(|o| (o.1.width, o.1.height) == (100., 60.)));
    let f = e.frame_position(ids[1]).unwrap();
    assert_eq!((f.h.1, f.v.1), (Place::Offset(300.), Place::Offset(120.)));
    assert_eq!(e.object_info(ids[1]).unwrap().alt_text, "la segunda");
    assert!(!part(&mut e, "word/document.xml").contains("cNvPr"));
    for _ in 0..3 {
        e.undo(false);
    }
    assert_eq!(part(&mut e, "word/document.xml"), before, "un paso cada orden");
}

#[test]
fn a_picture_and_another_group() {
    let mut e = editor_with(&p("a"));
    let s = (first(&e), first(&e));
    e.insert_image(s, PNG.to_vec(), "png", 40, 40).unwrap();
    let i = objects(&e)[0].0;
    let a = shape(&mut e, "", 100., 0.);
    let (s, t) = ((first(&e), first(&e)), first(&e).p);
    let boxes = |a, b| [(a, [0., 0., 40., 40.]), (b, [100., 0., 50., 30.])];
    // In line with the text it cannot be.
    assert!(e.group_objects(s, &boxes(i, a), t, 0.).is_err());
    assert!(e.group_objects(s, &[(a, [0.; 4])], t, 0.).is_err());
    e.wrap(s, i, Wrapper::InFront).unwrap();
    let g = e.group_objects(s, &boxes(i, a), t, 0.).unwrap().1;
    assert!(matches!(group(&objects(&e)[0].1)[0].1, Drawing::Image { .. }));
    let c = shape(&mut e, "", 0., 100.);
    let s = (first(&e), first(&e));
    let outer = e.group_objects(s, &[(g, [0., 0., 150., 40.]), (c, [0., 100., 50., 30.])], t, 0.).unwrap().1;
    let v = objects(&e);
    let Drawing::Group(inner) = &group(&v[0].1)[0].1 else { panic!() };
    assert_eq!(inner[1].0, [100., 0., 50., 30.]);
    // Written and read again, the same.
    let b = e.bytes().unwrap();
    let boxes = |v: &[(u32, crate::Object)]| group(&v[0].1).iter().map(|x| x.0).collect::<Vec<_>>();
    assert_eq!(boxes(&objects(&Editor::new(b).unwrap())), boxes(&v));
    let (s, ids) = e.ungroup_object(s, outer, (0., 0.), t, 0.).unwrap();
    assert!(e.is_group(ids[0]) && !e.is_group(ids[1]));
    let (_, ids) = e.ungroup_object(s, ids[0], (0., 0.), t, 0.).unwrap();
    assert!(e.object_info(ids[0]).unwrap().image && e.image_data(ids[0]).is_some());
}

#[test]
fn groups_of_other_programs() {
    let ns = "xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" xmlns:x=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\" xmlns:g=\"http://schemas.microsoft.com/office/word/2010/wordprocessingGroup\"";
    let body = |more: &str| {
        format!("<w:p><w:r><mc:AlternateContent {ns}><mc:Choice Requires=\"wpg\"><w:drawing><wp:inline><wp:extent cx=\"1270000\" cy=\"1270000\"/><wp:docPr id=\"1\" name=\"G\"/><a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"u\"><g:wgp><g:cNvGrpSpPr/><g:grpSpPr><a:xfrm{more}><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"1270000\"/><a:chOff x=\"127000\" y=\"0\"/><a:chExt cx=\"2540000\" cy=\"2540000\"/></a:xfrm><a:solidFill><a:srgbClr val=\"00FF00\"/></a:solidFill></g:grpSpPr><x:wsp><x:cNvPr id=\"2\" name=\"S\"/><x:cNvSpPr/><x:spPr><a:xfrm><a:off x=\"127000\" y=\"1270000\"/><a:ext cx=\"254000\" cy=\"254000\"/></a:xfrm><a:prstGeom prst=\"rect\"/><a:grpFill/></x:spPr><x:bodyPr/></x:wsp></g:wgp></a:graphicData></a:graphic></wp:inline></w:drawing></mc:Choice><mc:Fallback/></mc:AlternateContent></w:r></w:p>")
    };
    let mut e = editor_with(&body(""));
    let g = objects(&e)[0].0;
    let s = (first(&e), first(&e));
    let t = first(&e).p;
    let (_, ids) = e.ungroup_object(s, g, (10., 20.), t, 20.).unwrap();
    let i = e.object_info(ids[0]).unwrap();
    assert_eq!((i.width, i.height, i.fill, i.wrapper), (10., 10., Some(0x00FF00), Wrapper::InFront));
    let f = e.frame_position(ids[0]).unwrap();
    assert_eq!((f.h.1, f.v.1), (Place::Offset(10.), Place::Offset(50.)));
    // The prefixes are declared where they are now.
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("xmlns:x=") && !x.contains("AlternateContent"), "{x}");
    let mut e = editor_with(&body(" rot=\"5400000\""));
    let g = objects(&e)[0].0;
    assert!(e.ungroup_object((first(&e), first(&e)), g, (0., 0.), first(&e).p, 0.).is_err());
}

/// With other text wrap, the frame of a picture lost the prefixes it declared: Word and LibreOffice did not open the file.
#[test]
fn a_picture_keeps_its_prefixes_when_wrapped() {
    let mut e = editor_with(&p("a"));
    let s = first(&e);
    e.insert_picture((s, s), PNG.to_vec(), None, "png", 10, 10).unwrap();
    let id = objects(&e)[0].0;
    for w in [Wrapper::Square, Wrapper::Inline, Wrapper::InFront, Wrapper::Inline] {
        e.wrap((s, s), id, w).unwrap();
        testdir::package::check(&format!("{w:?}"), &e.bytes().unwrap());
    }
}
#[test]
fn the_text_of_a_shape_is_escaped() {
    let mut e = editor_with(&p("a"));
    let id = shape(&mut e, "", 10., 10.);
    let s = first(&e);
    e.set_shape_text((s, s), id, "a & <b>").unwrap();
    testdir::package::check("shape", &e.bytes().unwrap());
    assert_eq!(e.shape_text(id).as_deref(), Some("a & <b>"));
}
