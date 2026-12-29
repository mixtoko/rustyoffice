//! Drawing shapes of a text document: from ODT to DOCX and back without losing any.
use super::model::{Block, Figure, Ins};
use super::tests::{odt, well_formed};
use super::*;
use crate::slides::model::{DashStyle, Fill, Kind, Shape};

const STYLES: &str = r##"<draw:gradient draw:name="G1" draw:style="linear" draw:start-color="#ff0000" draw:end-color="#ffff00" draw:angle="0deg"/><draw:marker draw:name="Arrow" svg:viewBox="0 0 20 30" svg:d="M10 0l-10 30h20z"/><draw:stroke-dash draw:name="D1" draw:style="rect" draw:dots1="1" draw:dots1-length="0.3cm" draw:distance="0.1cm"/>"##;
const AUTOS: &str = r##"<style:style style:name="g1" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#88cc88" draw:stroke="solid" svg:stroke-color="#006600" svg:stroke-width="0.07cm" style:wrap="parallel" style:horizontal-pos="from-left" style:horizontal-rel="paragraph" style:vertical-pos="from-top" style:vertical-rel="paragraph"/></style:style>
<style:style style:name="g2" style:family="graphic"><style:graphic-properties draw:fill="gradient" draw:fill-gradient-name="G1" draw:stroke="none"/></style:style>
<style:style style:name="g3" style:family="graphic"><style:graphic-properties draw:stroke="dash" draw:stroke-dash="D1" svg:stroke-color="#ff00ff" draw:marker-end="Arrow" draw:marker-end-width="0.3cm"/></style:style>
<style:style style:name="B" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style>"##;
const BODY: &str = r#"<text:p>uno<draw:ellipse text:anchor-type="paragraph" draw:style-name="g1" draw:name="Oval" svg:x="2cm" svg:y="1cm" svg:width="4cm" svg:height="2cm"><text:p>dentro <text:span text:style-name="B">negrita</text:span></text:p></draw:ellipse></text:p>
<draw:rect text:anchor-type="page" text:anchor-page-number="1" draw:style-name="g2" svg:x="3cm" svg:y="9cm" svg:width="3cm" svg:height="3cm"/>
<text:p>dos<draw:line text:anchor-type="paragraph" draw:style-name="g3" svg:x1="1cm" svg:y1="3cm" svg:x2="5cm" svg:y2="1cm"><text:p/></draw:line></text:p>
<text:p>tres<draw:g text:anchor-type="paragraph" draw:style-name="g1"><draw:rect draw:style-name="g1" svg:x="1cm" svg:y="1cm" svg:width="2cm" svg:height="1cm"><text:p>del grupo</text:p></draw:rect><draw:g><draw:circle draw:style-name="g1" svg:x="4cm" svg:y="1cm" svg:width="1cm" svg:height="1cm"/><draw:frame svg:x="4cm" svg:y="3cm" svg:width="1cm" svg:height="1cm"><draw:image xlink:href="Pictures/a.png"/></draw:frame></draw:g></draw:g></text:p>
<text:p>cuatro<draw:custom-shape text:anchor-type="as-char" draw:style-name="g1" svg:width="2cm" svg:height="1cm"><draw:enhanced-geometry svg:viewBox="0 0 100 100" draw:type="non-primitive" draw:enhanced-path="M 0 100 L 50 0 100 100 Z N"/></draw:custom-shape></text:p>
<text:p>cinco<draw:polygon text:anchor-type="paragraph" draw:style-name="g1" svg:x="0cm" svg:y="0cm" svg:width="2cm" svg:height="2cm" svg:viewBox="0 0 20 20" draw:points="0,0 20,0 10,20"/></text:p>"#;

fn figures(d: &model::Doc) -> Vec<&Figure> {
    fn walk<'a>(b: &'a [Block], v: &mut Vec<&'a Figure>) {
        for x in b {
            if let Block::P(p) = x {
                for i in &p.ins {
                    if let Ins::Figure(f) = i {
                        v.push(f);
                        f.texts.iter().for_each(|t| walk(&t.1, v));
                    }
                }
            }
        }
    }
    let mut v = vec![];
    d.sections.iter().for_each(|s| walk(&s.blocks, &mut v));
    v
}
fn text(f: &Figure) -> String {
    let mut s = String::new();
    for b in f.texts.iter().flat_map(|t| &t.1) {
        if let Block::P(p) = b {
            for i in &p.ins {
                if let Ins::Text { t, .. } = i {
                    s += t;
                }
            }
        }
    }
    s
}
fn count(f: &Shape) -> usize {
    match &f.kind {
        Kind::Group(v) => v.iter().map(count).sum(),
        _ => 1,
    }
}

fn check(d: &model::Doc, from: &str) {
    let f = figures(d);
    assert_eq!(f.len(), 6, "{from}");
    let oval = f.iter().find(|x| x.shape.name == "Oval").unwrap_or_else(|| panic!("{from}: oval"));
    assert!(matches!(&oval.shape.kind, Kind::Geom { prst, .. } if prst == "ellipse"), "{from}: {:?}", oval.shape.kind);
    assert_eq!(text(oval), "dentro negrita", "{from}");
    assert!(matches!(oval.shape.fill, Some(Fill::Solid(c)) if c.rgb == 0x88CC88), "{from}");
    let a = oval.anchor.as_ref().expect("anchored");
    assert!((a.x - 56.7).abs() < 0.5 && (a.y - 28.35).abs() < 0.5, "{from}: {} {}", a.x, a.y);
    assert!(f.iter().any(|x| matches!(&x.shape.fill, Some(Fill::Gradient(g)) if g.stops.len() == 2)), "{from}");
    let line = f.iter().find_map(|x| x.shape.line.as_ref().filter(|l| l.color.is_some_and(|c| c.rgb == 0xFF00FF))).expect("line");
    assert!(line.dash != DashStyle::Solid && line.end.is_some(), "{from}: {line:?}");
    let g = f.iter().find(|x| matches!(x.shape.kind, Kind::Group(_))).expect("group");
    assert_eq!((count(&g.shape), text(g).as_str()), (3, "del grupo"), "{from}");
    assert_eq!(f.iter().filter(|x| matches!(x.shape.kind, Kind::Custom(_))).count(), 2, "{from}");
    assert_eq!(f.iter().filter(|x| x.anchor.is_none()).count(), 1, "{from}");
}

#[test]
fn shapes_survive_both_formats() {
    let b = odt(STYLES, AUTOS, BODY, "");
    check(&odt_read::read(&b).unwrap(), "odt");
    let d = to_docx(&b).unwrap();
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
    well_formed(&d.bytes);
    check(&docx_read::read(&d.bytes).unwrap(), "docx");
    let o = from_docx(&d.bytes).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    well_formed(&o.bytes);
    check(&odt_read::read(&o.bytes).unwrap(), "odt again");
    // And they do not move or change with each saving.
    let again = from_docx(&to_docx(&o.bytes).unwrap().bytes).unwrap();
    let (x, y) = (odt_read::read(&o.bytes).unwrap(), odt_read::read(&again.bytes).unwrap());
    let place = |d: &model::Doc| figures(d).iter().map(|f| (f.shape.bbox.w / 1000, f.shape.bbox.h / 1000, f.anchor.as_ref().map(|a| (a.x.round(), a.y.round())))).collect::<Vec<_>>();
    assert_eq!(place(&x), place(&y));
}

/// A shape in the text of another one says its gradient where all the document finds it.
#[test]
fn shapes_inside_shapes_keep_their_gradients() {
    let rect = |style: &str, inside: &str| format!(r#"<draw:rect text:anchor-type="paragraph" draw:style-name="{style}" svg:x="1cm" svg:y="1cm" svg:width="3cm" svg:height="3cm"><text:p>{inside}</text:p></draw:rect>"#);
    let styles = STYLES.to_string() + &STYLES[..STYLES.find("<draw:marker").unwrap()].replace("G1", "G2").replace("ff0000", "0000ff");
    let autos = AUTOS.to_string() + r#"<style:style style:name="g4" style:family="graphic"><style:graphic-properties draw:fill="gradient" draw:fill-gradient-name="G2"/></style:style>"#;
    let b = odt(&styles, &autos, &format!("<text:p>{}</text:p>", rect("g4", &(rect("g2", "") + &rect("g4", "")))), "");
    let mut d = odt_read::read(&b).unwrap();
    // It is written with what it has inside.
    let all = figures(&d);
    assert_eq!(all.len(), 3);
    let colours = |d: &model::Doc| figures(d).iter().map(|f| format!("{:?}", f.shape.fill)).collect::<Vec<_>>();
    let before = colours(&d);
    d = odt_read::read(&odt_write::write(&d).unwrap()).unwrap();
    assert_eq!(colours(&d), before);
    assert!(before[0] != before[1] && before[0] == before[2]);
}

#[test]
fn the_view_draws_them() {
    let d = to_docx(&odt(STYLES, AUTOS, BODY, "")).unwrap();
    let mut q = ooxml::Package::from_bytes(d.bytes).unwrap();
    let part = q.primary().unwrap();
    let n = q.xml(&part).unwrap();
    let d = document::Document::read(&mut q, &part, &n, &mut Default::default()).unwrap();
    let (mut objects, mut texts) = (vec![], vec![]);
    document::paragraphs(&d.sections[0].blocks, &mut |p| {
        texts.push(p.text());
        objects.extend(p.chunks.iter().filter_map(|c| if let document::RunContent::Object(o) = &c.content { Some(format!("{:?}", o.drawing)) } else { None }));
    });
    assert_eq!(objects.len(), 6);
    assert!(objects.iter().any(|o| o.contains("Gradient")) && objects.iter().any(|o| o.contains("Triangle")));
    assert!(texts.iter().any(|t| t == "del grupo") && texts.iter().any(|t| t == "dentro negrita"));
}

#[test]
fn hostile_shapes() {
    let deep = format!("<text:p>{}<draw:rect/>{}</text:p>", "<draw:g>".repeat(150), "</draw:g>".repeat(150));
    let odd = r#"<text:p><draw:rect svg:width="-1e30cm" svg:height="NaNcm" svg:x="1e300cm"/><draw:line/><draw:g/><draw:custom-shape draw:style-name="nada"><draw:enhanced-geometry draw:enhanced-path="M L Z Z"/></draw:custom-shape><draw:frame><draw:image/></draw:frame></text:p>"#;
    for b in [deep.as_str(), odd] {
        if let Ok(d) = to_docx(&odt("", AUTOS, b, "")) {
            well_formed(&d.bytes);
            well_formed(&from_docx(&d.bytes).unwrap().bytes);
        }
    }
}

/// A file of LibreOffice and the DOCX it comes from.
#[test]
fn shapes_of_other_programs() {
    let odt = include_bytes!("../../tests/fixtures/shapes.odt");
    let docx = include_bytes!("../../tests/fixtures/shapes.docx");
    let (from_odt, from_docx_) = (odt_read::read(odt).unwrap(), docx_read::read(docx).unwrap());
    for d in [&from_odt, &from_docx_] {
        assert!(d.warnings.is_empty(), "{:?}", d.warnings);
        let (n, texts) = d.shapes();
        assert_eq!(n, 10, "with the picture inside the group");
        assert_eq!(texts, ["G text", "In the ellipse", "Rect text", "Star", "second"]);
    }
    let again = odt_read::read(&from_docx(&to_docx(odt).unwrap().bytes).unwrap().bytes).unwrap();
    assert_eq!(again.shapes(), from_odt.shapes());
}

/// A group made here is still one in ODT, with everything in its place.
#[test]
fn groups_go_and_come_back() {
    use document::edit::{Editor, NewShape, ShapeKind, TextPos};
    let groups = |e: &Editor| {
        let mut v = vec![];
        document::paragraphs(&e.doc.sections[0].blocks, &mut |p| {
            for c in &p.chunks {
                if let document::RunContent::Object(o) = &c.content {
                    if let document::Drawing::Group(g) = &o.drawing {
                        v.push((o.width.round(), o.height.round(), g.iter().map(|x| x.0.map(f32::round)).collect::<Vec<_>>(), o.anchor.is_some()));
                    }
                }
            }
        });
        v
    };
    let mut e = Editor::blank();
    let s = e.start();
    let first = e.write((s, s), "texto", &[]).unwrap().0.p;
    let s = (TextPos { p: first, i: 0 }, TextPos { p: first, i: 0 });
    let mut items = vec![];
    for (i, x) in [100., 200.].into_iter().enumerate() {
        let f = NewShape { kind: ShapeKind::Ellipse, fill: Some(0xFF0000), shape_outline: None, text: format!("t{i}"), width: 60., height: 30., x: Some(x), y: 10. };
        e.insert_shape(s, &f).unwrap();
        items.push((e.object_at(s.0).unwrap(), [x, 80. + 40. * i as f32, 60., 30.]));
    }
    let (s, g) = e.group_objects(s, &items, first, 70.).unwrap();
    e.object_size(s, g, 320., 140.).unwrap();
    let before = groups(&e);
    assert_eq!(before, [(320., 140., vec![[0., 0., 120., 60.], [200., 80., 120., 60.]], true)]);
    let r = from_docx(&e.bytes().unwrap()).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    if let Ok(p) = std::env::var("GROUP_ODT") {
        std::fs::write(&p, &r.bytes).unwrap();
        std::fs::write(format!("{p}.docx"), e.bytes().unwrap()).unwrap();
    }
    let x = String::from_utf8(ooxml::Package::from_bytes(r.bytes.clone()).unwrap().part("content.xml").unwrap().to_vec()).unwrap();
    assert_eq!(x.matches("<draw:g").count(), 1);
    let mut e = Editor::new(to_docx(&r.bytes).unwrap().bytes).unwrap();
    assert_eq!(groups(&e), before);
    // And it can be taken apart.
    let mut at = None;
    document::paragraphs(&e.doc.sections[0].blocks, &mut |p| at = at.or((0..9).find_map(|i| e.object_at(TextPos { p: p.id, i })).map(|g| (p.id, g))));
    let (p, g) = at.unwrap();
    let s = (TextPos { p, i: 0 }, TextPos { p, i: 0 });
    assert_eq!(e.ungroup_object(s, g, (100., 80.), p, 70.).unwrap().1.len(), 2);
}

/// Fontwork of LibreOffice is WordArt in Word, with the paint of the shape on its letters.
#[test]
fn fontwork_goes_and_comes_back() {
    let autos = r##"<style:style style:name="f1" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#c9211e" draw:stroke="solid" svg:stroke-color="#000000" svg:stroke-width="0.03cm" style:wrap="none" style:horizontal-pos="from-left" style:horizontal-rel="paragraph" style:vertical-pos="from-top" style:vertical-rel="paragraph"/></style:style>"##;
    let body = r#"<text:p>uno<draw:custom-shape text:anchor-type="paragraph" draw:style-name="f1" draw:name="Arte" svg:x="1cm" svg:y="1cm" svg:width="8cm" svg:height="3cm"><text:p>Onda</text:p><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:text-path="true" draw:text-path-mode="path" draw:text-path-scale="path" draw:type="fontwork-wave" draw:modifiers="2700 10800"/></draw:custom-shape></text:p>"#;
    let b = odt("", autos, body, "");
    let d = to_docx(&b).unwrap();
    well_formed(&d.bytes);
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&d.bytes)).unwrap();
    let mut x = String::new();
    std::io::Read::read_to_string(&mut z.by_name("word/document.xml").unwrap(), &mut x).unwrap();
    assert!(x.contains("<a:prstTxWarp prst=\"textWave1\">") && x.contains("<w14:textFill><w14:solidFill><w14:srgbClr w14:val=\"C9211E\"/>") && x.contains("<w14:textOutline"), "{x}");
    // Word draws it bent.
    let mut q = ooxml::Package::from_bytes(d.bytes.clone()).unwrap();
    let part = q.primary().unwrap();
    let n = q.xml(&part).unwrap();
    let doc = document::Document::read(&mut q, &part, &n, &mut Default::default()).unwrap();
    let mut warps = vec![];
    document::paragraphs(&doc.sections[0].blocks, &mut |p| {
        for c in &p.chunks {
            if let document::RunContent::Object(o) = &c.content {
                if let document::Drawing::Art(a) = &o.drawing {
                    warps.extend(a.warp.as_ref().map(|w| (w.preset.clone(), a.fill.is_some())));
                }
            }
        }
    });
    assert_eq!(warps, [("textWave1".to_string(), true)]);
    // And back to fontwork, with its paint on the shape again.
    let o = from_docx(&d.bytes).unwrap();
    well_formed(&o.bytes);
    let back = odt_read::read(&o.bytes).unwrap();
    let f = figures(&back);
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].shape.text.as_ref().and_then(|t| t.warp.as_ref()).map(|w| w.preset.as_str()), Some("textWave1"));
    assert!(matches!(f[0].shape.fill, Some(Fill::Solid(c)) if c.rgb == 0xC9211E), "{:?}", f[0].shape.fill);
    assert_eq!(text(f[0]), "Onda");
    // The watermarks are still watermarks.
    let mark = r#"<text:p><draw:custom-shape text:anchor-type="paragraph" draw:name="PowerPlusWaterMarkObject1" draw:style-name="f1" svg:width="15cm" svg:height="4cm"><text:p>BORRADOR</text:p><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:text-path="true" draw:type="fontwork-plain-text"/></draw:custom-shape></text:p>"#;
    let w = odt_read::read(&odt("", autos, mark, "")).unwrap();
    assert!(figures(&w).is_empty());
}

/// Which object goes over which, and the text that is not checked, there and back.
#[test]
fn depth_and_unchecked_text() {
    use document::edit::{CharFormat, Depth, Editor, NewShape, ShapeKind, TextPos};
    let mut e = Editor::blank();
    let s = e.start();
    let (_, end) = e.write((s, s), "ls -la y texto", &[]).unwrap();
    e.format_value((e.start(), TextPos { i: 6, ..end }), &[CharFormat::Language("zxx".into())]).unwrap();
    for fill in 1..=3 {
        let s = (e.start(), e.start());
        e.insert_shape(s, &NewShape { kind: ShapeKind::Rectangle, fill: Some(fill), shape_outline: None, text: String::new(), width: 50., height: 50., x: Some(100.), y: 0. }).unwrap();
    }
    // Where the objects of a paragraph are, and how deep.
    fn objects(p: &document::Paragraph) -> Vec<(TextPos, u32)> {
        let (mut v, mut i) = (vec![], 0);
        for c in &p.chunks {
            if let document::RunContent::Object(o) = &c.content {
                v.push((TextPos { p: p.id, i }, o.anchor.as_ref().unwrap().depth));
            }
            i += c.content.len() as u32;
        }
        v
    }
    // Colours from the one behind to the one in front.
    fn order(e: &Editor) -> Vec<u32> {
        let mut v = vec![];
        document::paragraphs(&e.doc.sections[0].blocks, &mut |p| {
            for (at, c) in objects(p) {
                let id = e.object_at(at).unwrap();
                v.push((c, e.object_info(id).unwrap().fill.unwrap()));
            }
        });
        v.sort();
        v.into_iter().map(|x| x.1).collect()
    }
    fn unchecked(e: &Editor) -> String {
        let mut s = String::new();
        document::paragraphs(&e.doc.sections[0].blocks, &mut |p| {
            for c in p.chunks.iter().filter(|c| c.prop.lang == document::lang::NO_PROOFING) {
                if let document::RunContent::Text(t) = &c.content {
                    s += t;
                }
            }
        });
        s
    }
    let mut first = 0;
    document::paragraphs(&e.doc.sections[0].blocks, &mut |p| {
        for (at, _) in objects(p) {
            let id = e.object_at(at).unwrap();
            if e.object_info(id).unwrap().fill == Some(1) {
                first = id;
            }
        }
    });
    let s = (e.start(), e.start());
    e.object_depth(s, first, Depth::Front).unwrap();
    assert_eq!((order(&e), unchecked(&e).as_str()), (vec![2, 3, 1], "ls -la"));
    let o = from_docx(&e.bytes().unwrap()).unwrap().bytes;
    well_formed(&o);
    let back = Editor::new(to_docx(&o).unwrap().bytes).unwrap();
    assert_eq!((order(&back), unchecked(&back).as_str()), (vec![2, 3, 1], "ls -la"));
}

#[test]
fn the_alternative_text_of_a_group_stays() {
    let rect = r#"<draw:rect draw:style-name="g1" svg:x="1cm" svg:y="1cm" svg:width="2cm" svg:height="1cm"/>"#;
    let body = format!(r#"<text:p>uno<draw:g text:anchor-type="paragraph" draw:style-name="g1"><svg:title>Plan</svg:title><svg:desc>Two &amp; more</svg:desc>{rect}<draw:g draw:style-name="g1"><svg:desc>Inside</svg:desc>{rect}{rect}</draw:g></draw:g><draw:g text:anchor-type="paragraph" draw:style-name="g1"><svg:title>Only a title</svg:title>{rect}</draw:g></text:p>"#);
    let docx = to_docx(&odt("", AUTOS, &body, "")).unwrap().bytes;
    let back = from_docx(&docx).unwrap().bytes;
    let part = |b: &[u8], n: &str| String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap().to_vec()).unwrap();
    let (x, c) = (part(&docx, "word/document.xml"), part(&back, "content.xml"));
    for t in ["Two &amp; more", "Inside", "Only a title"] {
        assert!(x.contains(&format!("descr=\"{t}\"")), "{t}: {x}");
        assert!(c.contains(&format!("<svg:desc>{t}</svg:desc>")), "{t}: {c}");
    }
}

/// The turn of a shape, whether its text stays level, its margins and its tables go to ODT and come back.
#[test]
fn turned_text_goes_and_comes_back() {
    use document::edit::Editor;
    let table = "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w='1200'/></w:tblGrid><w:tr><w:tc><w:tcPr/><w:p><w:r><w:t>celda</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>";
    let shape = |how: &str, body: &str| {
        format!("<w:p><w:r><w:drawing><wp:anchor><wp:positionH relativeFrom='page'><wp:posOffset>1270000</wp:posOffset></wp:positionH><wp:positionV relativeFrom='page'><wp:posOffset>2540000</wp:posOffset></wp:positionV><wp:extent cx='2540000' cy='1270000'/><wp:wrapNone/><wp:docPr id='1' name='a'/><a:graphic><a:graphicData uri='http://schemas.microsoft.com/office/word/2010/wordprocessingShape'><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm {how}><a:off x='0' y='0'/><a:ext cx='2540000' cy='1270000'/></a:xfrm><a:prstGeom prst='rect'><a:avLst/></a:prstGeom></wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:t>dentro</w:t></w:r></w:p>{table}</w:txbxContent></wps:txbx><wps:bodyPr {body}/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>")
    };
    let body: String = [("rot='1800000'", ""), ("rot='5400000'", "upright='1'"), ("flipV='1'", "vert='vert270'"), ("rot='19800000' flipH='1'", "lIns='0'")].iter().map(|x| shape(x.0, x.1)).collect();
    let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    q.set("word/document.xml", format!("<w:document xmlns:w='http://schemas.openxmlformats.org/wordprocessingml/2006/main' xmlns:wp='http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing' xmlns:a='http://schemas.openxmlformats.org/drawingml/2006/main' xmlns:wps='http://schemas.microsoft.com/office/word/2010/wordprocessingShape'><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    let first = q.write().unwrap();
    let seen = |b: &[u8]| {
        let mut q = ooxml::Package::from_bytes(b.to_vec()).unwrap();
        let d = document::Document::from_package(&mut q).unwrap();
        let mut v = vec![];
        document::paragraphs(&d.sections[0].blocks, &mut |p| {
            for c in &p.chunks {
                if let document::RunContent::Object(o) = &c.content {
                    let document::Drawing::Art(a) = &o.drawing else { panic!("{:?}", o.drawing) };
                    let mut inside = &**a.inside.as_ref().unwrap();
                    if let document::Drawing::Turned(d, _) = inside {
                        inside = d;
                    }
                    let document::Drawing::Rect { blocks, margin, .. } = inside else { panic!("{inside:?}") };
                    v.push((a.rotation.round(), a.flip, a.letters, margin.map(|m| (m * 10.).round()), blocks.iter().filter(|b| matches!(b, document::Block::Table(_))).count()));
                }
            }
        });
        v
    };
    let before = seen(&first);
    assert_eq!(before.len(), 4);
    assert!(before.iter().all(|s| s.4 == 1) && before[1].2.level && before[0].3 == [36., 72., 36., 72.] && before[3].3[3] == 0.);
    let r = from_docx(&first).unwrap();
    well_formed(&r.bytes);
    assert_eq!(seen(&to_docx(&r.bytes).unwrap().bytes), before);
    // LibreOffice writes the tables of shapes with another name.
    let mut q = ooxml::Package::from_bytes(r.bytes).unwrap();
    let x = String::from_utf8(q.part("content.xml").unwrap().to_vec()).unwrap();
    q.set("content.xml", x.replace("<table:", "<loext:").replace("</table:", "</loext:").into_bytes());
    assert_eq!(seen(&to_docx(&q.write().unwrap()).unwrap().bytes), before);
}

#[test]
fn a_rectangle_nobody_has_written_in_is_still_a_shape() {
    let autos = r##"<style:style style:name="g" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#88cc88" draw:stroke="none" draw:textarea-vertical-align="top" draw:auto-grow-height="false"/></style:style>"##;
    let content = |b: &[u8]| String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part("content.xml").unwrap()).unwrap();
    let shape = |text: &str| format!(r#"<text:p>a<draw:custom-shape text:anchor-type="paragraph" draw:name="Plain" draw:style-name="g" svg:x="1cm" svg:y="1cm" svg:width="2cm" svg:height="1cm">{text}<draw:enhanced-geometry svg:viewBox="0 0 2000 1000" draw:type="rectangle" draw:enhanced-path="M 0 0 L 2000 0 2000 1000 0 1000 Z N"/></draw:custom-shape></text:p>"#);
    for text in ["", "<text:p/>"] {
        let word = to_docx(&odt("", autos, &shape(text), "")).unwrap().bytes;
        let back = from_docx(&word).unwrap().bytes;
        let content = content(&back);
        assert!(content.contains("<draw:custom-shape") && !content.contains("<draw:text-box"), "{text}: {content}");
    }
    // A text box says that it is one, also when it is empty.
    let boxed = r#"<text:p>a<draw:frame text:anchor-type="paragraph" svg:x="1cm" svg:y="1cm" svg:width="2cm" svg:height="1cm"><draw:text-box><text:p/></draw:text-box></draw:frame></text:p>"#;
    let back = from_docx(&to_docx(&odt("", "", boxed, "")).unwrap().bytes).unwrap().bytes;
    assert!(content(&back).contains("<draw:text-box"));
}

/// LibreOffice Writer leaves out what is as in every new shape: a blue fill and a line. They were not
/// seen, and saving the document wiped them.
#[test]
fn a_shape_just_drawn_in_writer_has_its_fill() {
    let common = r##"<style:default-style style:family="graphic"><style:graphic-properties svg:stroke-color="#3465a4" draw:fill-color="#729fcf" fo:wrap-option="no-wrap"/></style:default-style>"##;
    let look = |more: &str| format!(r#"<style:graphic-properties {more} draw:textarea-vertical-align="middle" style:run-through="foreground" style:wrap="run-through"/>"#);
    let autos = format!(r##"<style:style style:name="g1" style:family="graphic">{}</style:style><style:style style:name="g2" style:family="graphic">{}</style:style>"##, look(""), look("draw:fill-color=\"#90ee90\""));
    let one = |style: &str| format!(r#"<draw:rect text:anchor-type="paragraph" draw:style-name="{style}" svg:x="1cm" svg:y="1cm" svg:width="2cm" svg:height="1cm"/>"#);
    let b = odt(common, &autos, &format!("<text:p>a{}{}</text:p>", one("g1"), one("g2")), "");
    let content = |b: &[u8]| String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part("content.xml").unwrap()).unwrap();
    let word = to_docx(&b).unwrap().bytes;
    let x = content(&from_docx(&word).unwrap().bytes).to_ascii_lowercase();
    for (color, times) in [("draw:fill=\"solid\" draw:fill-color=\"#729fcf\"", 1), ("draw:fill=\"solid\" draw:fill-color=\"#90ee90\"", 1), ("svg:stroke-color=\"#3465a4\"", 2)] {
        assert_eq!(x.matches(color).count(), times, "{color}: {x}");
    }
}

/// The text drawn in Writer is a frame with the line of a shape, and a shape with a text box has the
/// style of the frames, which LibreOffice does not look at: one lost its line and the other its fill.
#[test]
fn a_drawn_text_keeps_its_line_and_a_shape_with_a_text_its_fill() {
    let common = r##"<style:default-style style:family="graphic"><style:graphic-properties svg:stroke-color="#3465a4" draw:fill-color="#729fcf"/></style:default-style><style:style style:name="Frame" style:family="graphic"><style:graphic-properties draw:fill="none" fo:border="0.06pt solid #000000"/></style:style>"##;
    let autos = r##"<style:style style:name="g1" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-width="0.1cm" draw:fill="solid" draw:fill-color="#ffff99"/></style:style><style:style style:name="g2" style:family="graphic" style:parent-style-name="Frame"><style:graphic-properties style:wrap="run-through"/></style:style>"##;
    let at = r#"text:anchor-type="paragraph" svg:x="1cm" svg:y="1cm" svg:width="2cm" svg:height="1cm""#;
    let body = format!(r#"<text:p>a<draw:frame {at} draw:style-name="g1"><draw:text-box><text:p>b</text:p></draw:text-box></draw:frame><draw:custom-shape {at} draw:style-name="g2"><text:p>c</text:p><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="rectangle" draw:enhanced-path="M 0 0 L 21600 0 21600 21600 0 21600 0 0 Z N"/></draw:custom-shape></text:p>"#);
    let word = to_docx(&odt(common, autos, &body, "")).unwrap().bytes;
    let mut p = ooxml::Package::from_bytes(from_docx(&word).unwrap().bytes).unwrap();
    let x = String::from_utf8(p.part("content.xml").unwrap().to_vec()).unwrap().to_ascii_lowercase();
    assert!(x.contains("fo:border=\"2.") && x.contains("pt solid #3465a4\""), "{x}");
    assert!(x.contains("draw:fill=\"solid\" draw:fill-color=\"#729fcf\""), "{x}");
}

/// But a frame of the text has neither, if nobody says so. In a group it is one more shape: that is how
/// LibreOffice Writer shows them.
#[test]
fn a_frame_of_the_text_has_no_fill_of_its_own() {
    let common = r##"<style:default-style style:family="graphic"><style:graphic-properties svg:stroke-color="#3465a4" draw:fill-color="#729fcf"/></style:default-style><style:style style:name="Frame" style:family="graphic"><style:graphic-properties text:anchor-type="paragraph"/></style:style>"##;
    let autos = r#"<style:style style:name="fr1" style:family="graphic" style:parent-style-name="Frame"><style:graphic-properties style:wrap="parallel"/></style:style><style:style style:name="fr2" style:family="graphic"><style:graphic-properties style:wrap="parallel"/></style:style>"#;
    let frame = |style: &str| format!(r#"<draw:frame text:anchor-type="paragraph" {style} svg:x="1cm" svg:y="1cm" svg:width="2cm" svg:height="1cm"><draw:text-box><text:p>b</text:p></draw:text-box></draw:frame>"#);
    let group = |x: &str| format!(r#"<draw:g text:anchor-type="paragraph">{x}<draw:rect draw:style-name="fr2" svg:x="4cm" svg:y="1cm" svg:width="2cm" svg:height="1cm"/></draw:g>"#);
    for (x, fills) in [(frame("draw:style-name=\"fr1\""), 0), (group(&frame("draw:style-name=\"fr2\"")), 2)] {
        let word = to_docx(&odt(common, autos, &format!("<text:p>a{x}</text:p>"), "")).unwrap().bytes;
        let d = String::from_utf8(ooxml::Package::from_bytes(word).unwrap().part("word/document.xml").unwrap()).unwrap().to_ascii_lowercase();
        assert_eq!(d.matches("729fcf").count(), fills, "{d}");
    }
}

#[test]
fn the_old_drawings_go_as_shapes() {
    let content = |x: &str| {
        let d = super::tests_roundtrip::body(&format!("<w:p><w:r><w:pict>{x}</w:pict></w:r></w:p>"));
        d.0
    };
    let c = content("<v:shape style=\"width:80pt;height:40pt\" coordsize=\"100,100\" path=\"m0,0l100,50,0,100xe\" fillcolor=\"green\" strokecolor=\"#800000\"/>");
    assert!(c.contains("<draw:custom-shape") && c.contains("draw:fill-color=\"#008000\"") && c.contains("svg:stroke-color=\"#800000\""), "{c}");
    let c = content("<v:line style=\"position:absolute;margin-left:3pt\" from=\"10pt,5pt\" to=\"60pt,5pt\" strokecolor=\"blue\"/>");
    assert!(c.contains("#0000ff") && (c.contains("<draw:line") || c.contains("<draw:custom-shape") || c.contains("<draw:path")), "{c}");
    let c = content("<v:roundrect style=\"width:90pt;height:40pt\"><v:textbox><w:txbxContent><w:p><w:r><w:t>Within</w:t></w:r></w:p></w:txbxContent></v:textbox></v:roundrect>");
    assert!(c.contains("preset-roundRect") && c.contains("Within"), "{c}");
    let c = content("<v:group style=\"width:100pt;height:50pt\" coordsize=\"200,100\"><v:oval style=\"left:100;top:50;width:100;height:50\"/><v:rect style=\"left:0;top:0;width:50;height:50\" fillcolor=\"red\"/></v:group>");
    assert!(c.contains("<draw:g") && c.contains("#ff0000") && c.contains("svg:x=\"1.7639cm\""), "{c}");
    // Nothing breaks with what is damaged.
    for x in ["<v:shape/>", "<v:line from=\"x\" to=\"1e99,2\"/>", "<v:group coordsize=\"0,-1\"><v:group><v:rect/></v:group></v:group>", "<v:polyline points=\"\"/>"] {
        content(x);
    }
}
/// A dash with lengths of its own goes to ODT and comes back the same.
#[test]
fn a_dash_of_its_own_goes_and_comes_back() {
    let part = |b: &[u8], p: &str| String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(p).unwrap()).unwrap();
    for (cap, d, sp) in [("", 600_000, 250_000), (" cap=\"rnd\"", 500_000, 200_000), (" cap=\"sq\"", 50_000, 1_250_000)] {
        let line = format!("<a:ln w=\"25400\"{cap}><a:solidFill><a:srgbClr val=\"112233\"/></a:solidFill><a:custDash><a:ds d=\"{d}\" sp=\"{sp}\"/></a:custDash></a:ln>");
        let body = format!("<w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"1800000\" cy=\"720000\"/><wp:docPr id=\"1\" name=\"S\"/><a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1800000\" cy=\"720000\"/></a:xfrm><a:prstGeom prst=\"ellipse\"><a:avLst/></a:prstGeom>{line}</wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>");
        let mut q = ooxml::Package::from_bytes(document::edit::Editor::blank().bytes().unwrap()).unwrap();
        q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><w:body>{body}</w:body></w:document>").into_bytes());
        let o = from_docx(&q.write().unwrap()).unwrap().bytes;
        let back = part(&to_docx(&o).unwrap().bytes, "word/document.xml");
        assert!(back.contains(&format!("<a:custDash><a:ds d=\"{d}\" sp=\"{sp}\"/></a:custDash>")), "{cap}: {back}\n{}", part(&o, "content.xml"));
    }
}
/// What a shape has besides a colour goes to ODT and comes back, also in a text box.
#[test]
fn rich_fills_and_effects_go_and_come_back() {
    let part = |b: &[u8], p: &str| String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(p).unwrap()).unwrap();
    let color = |c: &str| format!("<a:srgbClr val=\"{c}\"/>");
    let gradient = format!("<a:gradFill rotWithShape=\"1\"><a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"FF0000\"><a:alpha val=\"40000\"/></a:srgbClr></a:gs><a:gs pos=\"100000\">{}</a:gs></a:gsLst><a:lin ang=\"5400000\" scaled=\"0\"/></a:gradFill>", color("0000FF"));
    let pattern = format!("<a:pattFill prst=\"ltUpDiag\"><a:fgClr>{}</a:fgClr><a:bgClr>{}</a:bgClr></a:pattFill>", color("112233"), color("DDEEFF"));
    let shadow = "<a:outerShdw blurRad=\"50800\" dist=\"38100\" dir=\"2700000\" algn=\"tl\" rotWithShape=\"0\"><a:srgbClr val=\"445566\"><a:alpha val=\"40000\"/></a:srgbClr></a:outerShdw>";
    let glow = "<a:glow rad=\"101600\"><a:srgbClr val=\"778899\"><a:alpha val=\"60000\"/></a:srgbClr></a:glow>";
    let soft = "<a:softEdge rad=\"63500\"/>";
    for boxed in [false, true] {
        for (fill, effect, said) in [(&gradient, shadow, ["FF0000", "outerShdw", "445566"]), (&pattern, glow, ["112233", "a:glow", "778899"]), (&gradient, soft, ["0000FF", "gradFill", "softEdge"]),
            // One that ODF has not goes as a picture.
            (&pattern.replace("ltUpDiag", "horzBrick"), shadow, ["112233", "prst=\"horzBrick\"", "DDEEFF"])] {
            let text = if boxed { "<wps:txbx><w:txbxContent><w:p><w:r><w:t>within</w:t></w:r></w:p></w:txbxContent></wps:txbx>" } else { "" };
            let nv = if boxed { "<wps:cNvSpPr txBox=\"1\"/>" } else { "<wps:cNvSpPr/>" };
            let body = format!("<w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"1800000\" cy=\"720000\"/><wp:docPr id=\"1\" name=\"S\"/><a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><wps:wsp>{nv}<wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1800000\" cy=\"720000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{fill}<a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill></a:ln><a:effectLst>{effect}</a:effectLst></wps:spPr>{text}<wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>");
            let mut q = ooxml::Package::from_bytes(document::edit::Editor::blank().bytes().unwrap()).unwrap();
            q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><w:body>{body}</w:body></w:document>").into_bytes());
            let o = from_docx(&q.write().unwrap()).unwrap().bytes;
            let back = part(&to_docx(&o).unwrap().bytes, "word/document.xml");
            for s in said {
                assert!(back.contains(s), "{boxed} {s}: {back}\n{}", part(&o, "content.xml"));
            }
            assert_eq!(back.contains("within"), boxed);
        }
    }
}

/// What LibreOffice needs to be told so that it shows a shape with text, and the bullets, as they are.
#[test]
fn shapes_and_bullets_as_libreoffice_wants_them() {
    let shape = "<w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"1800000\" cy=\"720000\"/><wp:docPr id=\"1\" name=\"S\"/><a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1800000\" cy=\"720000\"/></a:xfrm><a:prstGeom prst=\"roundRect\"><a:avLst/></a:prstGeom></wps:spPr><wps:txbx><w:txbxContent><w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:r><w:t>a long text inside</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>";
    let item = |mark: &str| format!("<w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>{mark}</w:pPr><w:r><w:t>x</w:t></w:r></w:p>");
    let list = "<w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"●\"/><w:pPr><w:ind w:left=\"720\" w:hanging=\"360\"/></w:pPr><w:rPr><w:color w:val=\"D9622B\"/></w:rPr></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>";
    let from = super::tests_roundtrip::docx(&(shape.to_string() + &item("") + &item("<w:rPr><w:color w:val=\"D9622B\"/></w:rPr>") + "<w:p><w:r><w:t>end</w:t></w:r></w:p>"), "", "", list, "");
    let odt = from_docx(&from).unwrap().bytes;
    let part = |b: &[u8], n: &str| String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap().to_vec()).unwrap();
    let c = part(&odt, "content.xml");
    assert_eq!(c.matches("fo:wrap-option=\"wrap\"").count(), 1, "{c}");
    let default = part(&odt, "styles.xml");
    let default = default.split("<style:default-style style:family=\"paragraph\">").nth(1).unwrap().split("</style:default-style>").next().unwrap();
    assert!(default.contains("style:use-window-font-color=\"true\""), "{default}");
    // And it is nobody's colour when it comes back.
    let d = odt_read::read(&odt).unwrap();
    assert_eq!(d.default_rp.color, None);
    let bullet = (c.clone() + &part(&odt, "styles.xml")).split("<text:list-level-style-bullet text:level=\"1\"").nth(1).unwrap().split('>').next().unwrap().to_string();
    let name = bullet.split("text:style-name=\"").nth(1).unwrap_or_else(|| panic!("{bullet}")).split('"').next().unwrap();
    let all = c + &part(&odt, "styles.xml");
    let style = all.split(&format!("<style:style style:name=\"{name}\"")).nth(1).unwrap().split("</style:style>").next().unwrap();
    assert!(style.contains("fo:color=\"#d9622b\"") || style.contains("fo:color=\"#D9622B\""), "{style}");

    let rtf = String::from_utf8(to_rtf(&from, &mut |_, _| None).unwrap().bytes).unwrap();
    // LibreOffice takes the first type and Word the last.
    let types: Vec<&str> = rtf.split("{\\sn shapeType}{\\sv ").skip(1).map(|s| s.split('}').next().unwrap()).collect();
    assert_eq!(types, ["202", "2"], "{rtf}");
    let inside = rtf.split("{\\shptxt ").nth(1).unwrap().split("}}").next().unwrap();
    assert!(inside.trim_end().ends_with("\\par"), "{inside}");
    let painted = rtf.split("{\\cf").skip(1).filter(|s| s.split('}').next().unwrap().ends_with("\\par")).count();
    assert_eq!(painted, 1, "only where the end of the paragraph does not have it already: {rtf}");
}
