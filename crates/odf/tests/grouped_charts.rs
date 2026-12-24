//! Charts inside a group: they go to ODF and come back in it, where they were.
use ooxml::chart::{preset, Chart};
use ooxml::Package;

fn sample() -> Chart {
    preset::sample(preset::COLUMNS, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default())
}

#[test]
fn in_a_sheet() {
    use spreadsheet::{edit::Editor, shapes::Shape, Content, Range, Workbook};
    let read = |b: &[u8]| Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap();
    let b = spreadsheet::blank::template("H").write().unwrap();
    let (mut l, mut e) = (read(&b), Editor::new(b, false).unwrap());
    e.write(&mut l, 0, vec![(0, 0, "x".into()), (0, 1, "y".into()), (1, 0, "a".into()), (1, 1, "3".into())]).unwrap();
    e.insert_shape(&mut l, 0, [10., 10., 90., 30.], &Shape::new("rect")).unwrap();
    // One of always and one of Office 2016.
    for k in [0, spreadsheet::objects::CHARTS.len()] {
        e.insert_chart(&mut l, 0, Range::read("A1:B2").unwrap(), k).unwrap();
    }
    e.group_items(&mut l, 0, &[0, 1, 2]).unwrap();
    let boxes = |l: &Workbook| {
        let h = &l.sheets[0];
        let Content::Group(g) = &h.objects[0].content else { panic!("not a group") };
        let to = spreadsheet::objects::bbox(h, &h.objects[0].anchor).map(|v| v as f32);
        g.placed(to).map(|(b, c)| (b.map(|v| v.round() as i32), matches!(&*c, Content::Chart(_)))).collect::<Vec<_>>()
    };
    let x = e.bytes(&l).unwrap();
    let before = boxes(&read(&x));
    assert_eq!(before.iter().map(|b| b.1).collect::<Vec<_>>(), [false, true, true]);
    let o = odf::sheets::from_xlsx(&x).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let back = boxes(&read(&odf::sheets::to_xlsx(&o.bytes).unwrap().bytes));
    for (a, b) in before.iter().zip(&back) {
        assert!(a.1 == b.1 && a.0.iter().zip(b.0).all(|(x, y)| (x - y).abs() <= 1), "{before:?} {back:?}");
    }
    assert_eq!(before.len(), back.len());
}

const NAMES: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart""#;
const GROUP: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// A document with a group that has a shape and as many charts.
fn docx(charts: usize) -> Vec<u8> {
    let xfrm = |p: &str, x: usize, y: usize, w: usize, h: usize| format!("<{p}:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/>");
    let shape = format!("<wps:wsp><wps:cNvPr id=\"3\" name=\"S\"/><wps:cNvSpPr/><wps:spPr>{}</a:xfrm><a:prstGeom prst=\"ellipse\"><a:avLst/></a:prstGeom></wps:spPr><wps:bodyPr/></wps:wsp>", xfrm("a", 0, 0, 900_000, 300_000));
    let frame = |i: usize| format!("<wpg:graphicFrame><wpg:cNvPr id=\"{}\" name=\"G\"/><wpg:cNvFrPr/>{}</wpg:xfrm><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:chart r:id=\"c{i}\"/></a:graphicData></a:graphic></wpg:graphicFrame>", i + 4, xfrm("wpg", 1_000_000 * i, 400_000, 900_000, 1_600_000));
    let frames: String = (0..charts).map(frame).collect();
    let w = 1_000_000 * charts.max(1);
    let group = format!("<wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr>{}<a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"{w}\" cy=\"2000000\"/></a:xfrm></wpg:grpSpPr>{shape}{frames}</wpg:wgp>", xfrm("a", 0, 0, w, 2_000_000));
    let body = format!("<w:document {NAMES}><w:body><w:p><w:r><mc:AlternateContent><mc:Choice Requires=\"wpg\"><w:drawing><wp:inline><wp:extent cx=\"{w}\" cy=\"2000000\"/><wp:docPr id=\"2\" name=\"Group\"/><a:graphic><a:graphicData uri=\"{GROUP}\">{group}</a:graphicData></a:graphic></wp:inline></w:drawing></mc:Choice></mc:AlternateContent></w:r></w:p></w:body></w:document>");
    let rels: String = (0..charts).map(|i| format!("<Relationship Id=\"c{i}\" Type=\"{REL}/chart\" Target=\"charts/chart{i}.xml\"/>")).collect();
    let rels = format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rels}</Relationships>");
    let root = format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"r\" Type=\"{REL}/officeDocument\" Target=\"word/document.xml\"/></Relationships>");
    let types = "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>";
    let chart = ooxml::chart::write::write(&sample(), None);
    let names: Vec<String> = (0..charts).map(|i| format!("word/charts/chart{i}.xml")).collect();
    let mut v = vec![("[Content_Types].xml", types), ("_rels/.rels", root.as_str()), ("word/document.xml", body.as_str()), ("word/_rels/document.xml.rels", rels.as_str())];
    v.extend(names.iter().map(|n| (n.as_str(), chart.as_str())));
    Package::new(&v).write().unwrap()
}
/// The boxes of what a group has, and whether each one is a chart.
fn inside(e: &document::edit::Editor) -> Vec<([i32; 4], bool)> {
    let mut v = vec![];
    document::paragraphs(&e.doc.sections[0].blocks, &mut |p| {
        for c in &p.chunks {
            if let document::RunContent::Object(o) = &c.content {
                let document::Drawing::Group(g) = &o.drawing else { panic!("{:?}", o.drawing) };
                v.extend(g.iter().map(|x| (x.0.map(|v| v.round() as i32), matches!(x.1, document::Drawing::Chart(_)))));
            }
        }
    });
    v
}

#[test]
fn in_a_document() {
    use document::edit::Editor;
    for n in [1, 2] {
        let x = docx(n);
        let before = inside(&Editor::new(x.clone()).unwrap());
        assert_eq!(before.iter().filter(|b| b.1).count(), n);
        let o = odf::text::from_docx(&x).unwrap();
        assert!(o.warnings.is_empty(), "{:?}", o.warnings);
        let mut q = Package::from_bytes(o.bytes.clone()).unwrap();
        let content = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
        assert_eq!((content.matches("<draw:g").count(), content.matches("<draw:object ").count()), (1, n));
        let back = odf::text::to_docx(&o.bytes).unwrap();
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        testdir::package::check("grouped chart", &back.bytes);
        let e = Editor::new(back.bytes).unwrap();
        assert_eq!(inside(&e), before);
    }
}

/// The only chart of a group is changed there, without touching the rest.
#[test]
fn changed_in_a_document() {
    use document::edit::{Editor, TextPos};
    let object = |e: &Editor| {
        let document::Block::Paragraph(p) = &e.doc.sections[0].blocks[0] else { panic!() };
        e.object_at(TextPos { p: p.id, i: 0 }).unwrap()
    };
    let mut e = Editor::new(docx(2)).unwrap();
    let id = object(&e);
    assert!(!e.is_chart(id));
    let mut e2 = Editor::new(docx(1)).unwrap();
    std::mem::swap(&mut e, &mut e2);
    let id = object(&e);
    assert!(e.is_chart(id));
    let (before, mut g) = (inside(&e), e.chart(id).unwrap().0);
    g.title = Some("New".into());
    let s = e.start();
    e.set_chart((s, s), id, &g, None).unwrap();
    let mut again = Editor::new(e.bytes().unwrap()).unwrap();
    let id = object(&again);
    assert_eq!(again.chart(id).unwrap().0.title.as_deref(), Some("New"));
    assert_eq!(inside(&again), before);
    e.undo(false);
    let id = object(&e);
    assert_eq!(e.chart(id).unwrap().0.title, None);
}
