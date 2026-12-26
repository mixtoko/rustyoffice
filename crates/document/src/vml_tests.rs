//! Old drawings, ink and the line around the letters.
use crate::edit::*;
use crate::index_tests::part;
use crate::*;

const NS: &str = "xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\" xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\" xmlns:wpc=\"http://schemas.microsoft.com/office/word/2010/wordprocessingCanvas\"";

/// A document with these paragraphs, open for writing.
fn with(body: &str) -> Editor {
    let mut e = Editor::blank();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    let at = x.find("<w:body>").unwrap() + 8;
    q.set("word/document.xml", format!("{}{}{}", &x[..at], body, &x[at..]).replacen("<w:document ", &format!("<w:document {NS} "), 1).into_bytes());
    Editor::new(q.write().unwrap()).unwrap()
}
fn pict(x: &str) -> String {
    format!("<w:p><w:r><w:t>before</w:t></w:r><w:r><w:pict>{x}</w:pict></w:r></w:p>")
}
fn objects(d: &Document) -> Vec<Object> {
    let mut v = vec![];
    all_paragraphs(d, &mut |p| v.extend(p.chunks.iter().filter_map(|c| if let RunContent::Object(o) = &c.content { Some((**o).clone()) } else { None })));
    v
}
fn one(x: &str) -> Object {
    let v = objects(&with(&pict(x)).doc);
    assert_eq!(v.len(), 1, "{x}");
    v.into_iter().next().unwrap()
}

#[test]
fn lines_and_outlines_are_seen() {
    let o = one("<v:line from=\"0,0\" to=\"100pt,20pt\" strokecolor=\"blue\" strokeweight=\"2pt\"/>");
    assert_eq!((o.width, o.height, o.anchor.is_none()), (100., 20., true));
    assert!(matches!(o.drawing, Drawing::Line { thickness: 2., color: 0xFF, rise: false }), "{:?}", o.drawing);
    // Flat, going up, and in its place on the page.
    assert_eq!(one("<v:line from=\"0,5pt\" to=\"80pt,5pt\"/>").height, 0.);
    let o = one("<v:line style=\"position:absolute;margin-left:3pt;z-index:1\" from=\"10pt,30pt\" to=\"60pt,5pt\"/>");
    assert!(matches!(&o.drawing, Drawing::Art(a) if a.flip == (false, true) && a.geometry.attr("prst") == Some("line")), "{:?}", o.drawing);
    let a = o.anchor.unwrap();
    assert_eq!((a.h.1, a.v.1), (Place::Offset(13.), Place::Offset(5.)));
    let o = one("<v:shape style=\"width:80pt;height:40pt\" coordsize=\"100,100\" path=\"m0,0l100,50,0,100xe\" fillcolor=\"green\" strokecolor=\"#800000\"/>");
    let Drawing::Art(a) = &o.drawing else { panic!("{:?}", o.drawing) };
    assert!(matches!(a.fill, Some(art::Fill::Solid(0x008000, _))) && a.line.as_ref().is_some_and(|l| l.color == 0x800000) && a.geometry.is("custGeom"));
    assert!(matches!(one("<v:polyline points=\"0,0,30pt,10pt,60pt,0\" filled=\"f\"/>"), Object { width: 60., height: 10., drawing: Drawing::Art(_), .. }));
    // Nothing to see, or not to be seen.
    for x in ["<v:rect/>", "<v:line from=\"0,0\" to=\"0,0\"/>", "<v:rect style=\"width:9pt;height:9pt;visibility:hidden\"/>"] {
        assert!(objects(&with(&pict(x)).doc).is_empty(), "{x}");
    }
}
#[test]
fn boxes_have_their_own_line() {
    let text = "<v:textbox inset=\"1pt,2pt,,4pt\"><w:txbxContent><w:p><w:r><w:t>inside</w:t></w:r></w:p></w:txbxContent></v:textbox>";
    let o = one(&format!("<v:rect style=\"width:120pt;height:40pt;v-text-anchor:middle\" fillcolor=\"#fc0\" strokecolor=\"red\" strokeweight=\"3pt\">{text}</v:rect>"));
    let Drawing::Rect { blocks, background: Some(0xFFCC00), border: Some((3., 0xFF0000)), margin, vertical: Vertical::Center, .. } = &o.drawing else { panic!("{:?}", o.drawing) };
    assert_eq!((blocks.len(), *margin), (1, [2., 7.2, 4., 1.]));
    assert!(matches!(one(&format!("<v:shape type=\"#_x0000_t202\" stroked=\"f\" filled=\"f\" style=\"width:9pt;height:9pt\">{text}</v:shape>")).drawing, Drawing::Rect { background: None, border: None, .. }));
    let Drawing::Art(a) = one(&format!("<v:roundrect style=\"width:90pt;height:40pt\">{text}</v:roundrect>")).drawing else { panic!() };
    assert!(matches!(a.inside.as_deref(), Some(Drawing::Rect { blocks, .. }) if blocks.len() == 1));
    // It is written in, as any other box.
    let mut e = with(&pict(&format!("<v:roundrect style=\"width:90pt;height:40pt\">{text}</v:roundrect>")));
    let mut p = 0;
    all_paragraphs(&e.doc, &mut |x| if x.text() == "inside" { p = x.id });
    let at = TextPos { p, i: 6 };
    e.write((at, at), " it", &[]).unwrap();
    assert!(part(&mut e, "word/document.xml").contains("inside it"));
}
#[test]
fn groups_and_canvases() {
    let o = one("<v:group style=\"width:100pt;height:50pt\" coordsize=\"200,100\" coordorigin=\"100,0\"><v:line from=\"100,0\" to=\"300,100\"/><v:oval style=\"left:200;top:50;width:100;height:50\"/><v:rect style=\"width:0;height:5\"/></v:group>");
    let Drawing::Group(v) = &o.drawing else { panic!() };
    assert_eq!(v.iter().map(|x| x.0).collect::<Vec<_>>(), [[0., 0., 100., 50.], [50., 25., 50., 25.]]);
    let shape = "<wps:wsp><wps:spPr><a:xfrm><a:off x=\"127000\" y=\"0\"/><a:ext cx=\"254000\" cy=\"127000\"/></a:xfrm><a:prstGeom prst=\"ellipse\"/></wps:spPr></wps:wsp>";
    let e = with(&format!("<w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"1270000\" cy=\"635000\"/><a:graphic><a:graphicData><wpc:wpc><wpc:bg/>{shape}</wpc:wpc></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"));
    assert!(matches!(&objects(&e.doc)[0].drawing, Drawing::Group(v) if v.len() == 1 && v[0].0 == [10., 0., 20., 10.]));
}
/// The type of a shape is in the first drawing that uses it: also when only the other is read again.
#[test]
fn a_paragraph_read_alone_knows_the_types() {
    let kind = "<v:shapetype id=\"_x0000_t900\" coordsize=\"100,100\" path=\"m0,0l100,50,0,100xe\"/>";
    let s = "<v:shape type=\"#_x0000_t900\" style=\"width:40pt;height:40pt\"/>";
    let mut e = with(&format!("{}{}", pict(&format!("{kind}{s}")), pict(s)));
    let before = objects(&e.doc);
    assert!(matches!(&before[1].drawing, Drawing::Art(a) if a.geometry.is("custGeom")));
    let mut p = 0;
    all_paragraphs(&e.doc, &mut |x| if x.text().contains("before") { p = x.id });
    let at = TextPos { p, i: 2 };
    e.write((at, at), "x", &[]).unwrap();
    assert_eq!(format!("{:?}", objects(&e.doc)[1].drawing), format!("{:?}", before[1].drawing));
}
#[test]
fn ink_shows_its_picture() {
    let frame = |x: &str| format!("<w:drawing><wp:inline><wp:extent cx=\"1270000\" cy=\"635000\"/><a:graphic><a:graphicData>{x}</a:graphicData></a:graphic></wp:inline></w:drawing>");
    let picture = frame("<pic:pic><pic:blipFill><a:blip r:embed=\"none\"/></pic:blipFill></pic:pic>");
    let ink = frame("<w14:contentPart xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\" r:id=\"rId9\"/>");
    let mut e = with(&format!("<w:p><w:r><mc:AlternateContent><mc:Choice Requires=\"wpi\">{ink}</mc:Choice><mc:Fallback>{picture}</mc:Fallback></mc:AlternateContent></w:r><w:r><w:t>after</w:t></w:r></w:p>"));
    // The picture of this one is lost, but it is what was looked for.
    assert!(matches!(&objects(&e.doc)[0].drawing, Drawing::Stub(s) if s == &ooxml::word("Imagen no encontrada")));
    // Writing beside it keeps both; deleting it, takes both.
    let mut p = 0;
    all_paragraphs(&e.doc, &mut |x| if x.text().contains("after") { p = x.id });
    let len = objects(&e.doc).len() as u32 * RunContent::Object(objects(&e.doc)[0].clone().into()).len() as u32;
    e.write((TextPos { p, i: len + 5 }, TextPos { p, i: len + 5 }), "!", &[]).unwrap();
    assert!(part(&mut e, "word/document.xml").contains("contentPart"));
    e.delete((TextPos { p, i: 0 }, TextPos { p, i: len })).unwrap();
    let x = part(&mut e, "word/document.xml");
    assert!(!x.contains("contentPart") && !x.contains("pic:pic") && x.contains("after!"), "{x}");
}

#[test]
fn a_line_around_the_letters() {
    let mut e = with("<w:p><w:r><w:rPr><w:bdr w:val=\"double\" w:sz=\"8\" w:space=\"1\" w:color=\"FF0000\"/></w:rPr><w:t>one</w:t></w:r><w:r><w:rPr><w:u w:val=\"words\"/></w:rPr><w:t> two</w:t></w:r></w:p>");
    let looks = |e: &Editor| {
        let mut v = vec![];
        all_paragraphs(&e.doc, &mut |p| v.extend(p.chunks.iter().map(|c| (c.prop.fx.border, c.prop.underline))));
        v
    };
    let red = Side { thickness: 1., color: 0xFF0000, style: BorderStyle::Double, space: 1. };
    assert_eq!(looks(&e), [(Some(red), None), (None, Some(Underline::Words))]);
    let mut p = 0;
    all_paragraphs(&e.doc, &mut |x| if x.text().contains("one") { p = x.id });
    let at = |a, b| (TextPos { p, i: a }, TextPos { p, i: b });
    let dots = Side { thickness: 0.5, color: 0x00FF00, style: BorderStyle::Points, space: 0. };
    let brush = e.pick_format(at(0, 3)).unwrap();
    e.format_value(at(0, 3), &[CharFormat::Border(Some(dots)), CharFormat::UnderlineKind(Some(Underline::Words), Some(0xFF))]).unwrap();
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("<w:bdr w:val=\"dotted\" w:sz=\"4\" w:space=\"0\" w:color=\"00FF00\"/>") && x.contains("<w:u w:val=\"words\" w:color=\"0000FF\"/>"), "{x}");
    let again = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!(looks(&again)[0], (Some(dots), Some(Underline::Words)));
    e.brush(at(3, 7), &brush).unwrap();
    assert_eq!(looks(&e).last().unwrap().0, Some(red));
    e.format_value(at(0, 7), &[CharFormat::Border(None)]).unwrap();
    assert!(looks(&e).iter().all(|l| l.0.is_none()));
}
