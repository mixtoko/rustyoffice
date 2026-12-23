//! What is copied before it is saved: each part of the copy must say what it is, and be there.
//! PowerPoint calls a presentation damaged if a chart is said to be plain XML.
use interop::strict::check;
use ooxml::parts::{add_part, edit};
use ooxml::Package;
use presentation::edit::{ClippedChart, Editor};
use render::Fonts;
use testdir::package::parts;

const DOCUMENT: &str = "application/vnd.openxmlformats-officedocument.";

fn count(b: &[u8], folder: &str) -> usize {
    parts(b).unwrap().iter().filter(|p| p.0.starts_with(folder) && !p.0.contains("_rels")).count()
}
fn chart() -> (ooxml::chart::Chart, Vec<u8>) {
    let g = ooxml::chart::preset::sample(0, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
    let b = ooxml::chart::data::book(&ooxml::chart::data::table(&g).rows).unwrap();
    (g, b)
}
/// Saved as PPTX and as ODP, and back from it.
fn whole(what: &str, e: &mut Editor) -> Vec<u8> {
    let b = e.bytes().unwrap_or_else(|x| panic!("{what}: {x}"));
    check(what, &b);
    let odp = odf::slides::from_pptx(&b).unwrap().bytes;
    check(&format!("{what}, in ODP"), &odp);
    check(&format!("{what}, back from ODP"), &odf::slides::to_pptx(&odp).unwrap().bytes);
    b
}

/// A slide with a chart that has its styles, as PowerPoint writes them, and a SmartArt.
fn with_styles_and_diagram() -> Vec<u8> {
    let mut e = Editor::blank();
    let (g, b) = chart();
    e.insert_chart(0, &g, b, &mut Fonts::default()).unwrap();
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let find = |q: &Package, dir: &str| q.names().find(|n| n.starts_with(dir) && n.ends_with(".xml")).unwrap().to_string();
    let (chart, slide) = (find(&q, "ppt/charts/"), find(&q, "ppt/slides/"));
    for (name, kind, content) in [("style1", "chartStyle", "application/vnd.ms-office.chartstyle+xml"), ("colors1", "chartColorStyle", "application/vnd.ms-office.chartcolorstyle+xml")] {
        add_part(&mut q, &chart, &format!("ppt/charts/{name}.xml"), b"<a/>".to_vec(), &format!("http://schemas.microsoft.com/office/2011/relationships/{kind}"), content).unwrap();
    }
    let mut ids = vec![];
    for (name, kind) in [("data", "Data"), ("layout", "Layout"), ("quickStyle", "Style"), ("colors", "Colors")] {
        let rel = if kind == "Style" { "diagramQuickStyle".to_string() } else { format!("diagram{kind}") };
        ids.push(add_part(&mut q, &slide, &format!("ppt/diagrams/{name}1.xml"), b"<a/>".to_vec(), &rel, &format!("{DOCUMENT}drawingml.diagram{kind}+xml")).unwrap());
    }
    edit(&mut q, &slide, |a| {
        let x = format!(
            "<p:graphicFrame xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><p:nvGraphicFramePr><p:cNvPr id=\"90\" name=\"D\"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"900000\" cy=\"900000\"/></p:xfrm><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\"><dgm:relIds xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\" r:dm=\"{}\" r:lo=\"{}\" r:qs=\"{}\" r:cs=\"{}\"/></a:graphicData></a:graphic></p:graphicFrame>",
            ids[0], ids[1], ids[2], ids[3]
        );
        let e = a.from_text(&x);
        a.root.child_mut("cSld").and_then(|c| c.child_mut("spTree")).unwrap().children.push(ooxml::tree::Child::E(e));
        Ok(())
    })
    .unwrap();
    let b = q.write().unwrap();
    check("the origin", &b);
    b
}

/// Copies of copies, all in the slides: nothing was saved between them.
fn copy_everything(what: &str, e: &mut Editor) {
    let mut f = Fonts::default();
    let n = e.num();
    let all: Vec<usize> = (0..n).collect();
    e.duplicate_slides(&all).unwrap();
    whole(&format!("{what}: slides"), e);
    for i in 0..n {
        e.duplicate(i * 2).unwrap();
    }
    whole(&format!("{what}: slides of copies"), e);
    // Shapes, inside of it and through the clipboard of the system.
    let mut other = Editor::blank();
    for i in 0..e.num().min(2 * n) {
        let shapes: Vec<(u32, [f32; 4])> = e.draw(i, &mut f).unwrap().1.iter().map(|s| (s.id, s.bbox)).collect();
        let Ok(c) = e.copy(i, &shapes) else { continue };
        e.paste(i, &c).unwrap_or_else(|x| panic!("{what}: {x}"));
        // What was pasted, copied in turn.
        let shapes: Vec<(u32, [f32; 4])> = e.draw(i, &mut f).unwrap().1.iter().map(|s| (s.id, s.bbox)).collect();
        let c = e.copy(i, &shapes).unwrap();
        e.paste(0, &c).unwrap();
        if let Ok(b) = e.clip_bytes(i, &c) {
            let _ = other.paste_bytes(0, &b);
        }
    }
    whole(&format!("{what}: shapes"), e);
    whole(&format!("{what}: shapes in another"), &mut other);
    // Slides to another file and from it to a third, with their design and without.
    for design in [true, false] {
        let mut b = Editor::blank();
        let n = e.num();
        b.import_slides(e, &(0..n).collect::<Vec<_>>(), 1, design).unwrap();
        let mut c = Editor::blank();
        let n = b.num();
        c.import_slides(&mut b, &(0..n).collect::<Vec<_>>(), 1, design).unwrap();
        whole(&format!("{what}: taken to another, design {design}"), &mut b);
        whole(&format!("{what}: and to a third, design {design}"), &mut c);
    }
    // The master, and its copy.
    e.ensure_masters();
    let first = e.copy_master(presentation::edit::MASTER).unwrap();
    e.copy_master(first).unwrap();
    whole(&format!("{what}: masters"), e);
}

#[test]
fn slides_copied_before_saving() {
    copy_everything("new", &mut interop::slides::unsaved());
}
#[test]
fn slides_of_powerpoint_copied() {
    let mut e = Editor::new(with_styles_and_diagram()).unwrap();
    copy_everything("styles and SmartArt", &mut e);
    let b = e.bytes().unwrap();
    assert!(count(&b, "ppt/diagrams/") >= 8 && count(&b, "ppt/charts/") >= 3, "{:?}", parts(&b).unwrap().iter().map(|p| &p.0).collect::<Vec<_>>());
}

/// The copy stayed in the file without the workbook it shared with the first one.
#[test]
fn a_chart_and_its_copy_deleted() {
    let mut e = Editor::blank();
    let mut f = Fonts::default();
    let (g, book) = chart();
    let id = e.insert_chart(0, &g, book, &mut f).unwrap();
    let c = e.copy(0, &[(id, [0., 0., 300., 200.])]).unwrap();
    let copy = e.paste(0, &c).unwrap()[0];
    let charts = |b: &[u8]| (count(b, "ppt/charts/chart"), count(b, "ppt/embeddings/"));
    assert_eq!(charts(&e.bytes().unwrap()), (2, 1));
    e.delete_shapes(0, &[id]).unwrap();
    let one = e.bytes().unwrap();
    check("the first one deleted", &one);
    assert_eq!(charts(&one), (1, 1));
    e.delete_shapes(0, &[copy]).unwrap();
    let none = e.bytes().unwrap();
    check("both deleted", &none);
    assert_eq!(charts(&none), (0, 0));
    e.undo(false);
    let back = e.bytes().unwrap();
    check("and back", &back);
    assert_eq!(charts(&back), (1, 1));
    // Also one that was in the file.
    let mut e = Editor::new(back).unwrap();
    let id = e.draw(0, &mut f).unwrap().1.iter().map(|s| s.id).collect::<Vec<_>>().into_iter().find(|s| e.is_chart(0, *s)).unwrap();
    e.delete_shapes(0, &[id]).unwrap();
    let none = e.bytes().unwrap();
    check("the one of the file deleted", &none);
    assert_eq!(charts(&none), (0, 0));
}

/// A shape and a chart with their slide duplicated, and a master copied twice, saved by 0.4.4:
/// the copies had no content type.
#[test]
fn what_0_4_4_saved_wrong_is_put_right() {
    let old = include_bytes!("fixtures/untyped-parts-0.4.4.pptx").to_vec();
    let before = testdir::package::problems(&old);
    assert!(before.iter().any(|p| p.contains("charts/chart2.xml")) && before.iter().any(|p| p.contains("slideMaster3")), "{before:?}");
    let mut f = Fonts::default();
    let mut e = Editor::new(old.clone()).unwrap();
    // Its shapes are read, and are drawn as in the slide it was copied from.
    let draw = |e: &mut Editor, i, f: &mut Fonts| format!("{:?}", e.draw(i, f).unwrap().0.commands.len());
    assert_eq!(draw(&mut e, 0, &mut f), draw(&mut e, 1, &mut f));
    assert!(!e.is_modified(), "opening it changes nothing");
    let (shape, body) = e.draw(0, &mut f).unwrap().1.iter().find_map(|s| Some((s.id, s.text.as_ref()?.body))).unwrap();
    let p = presentation::edit::BodyPos { p: 0, i: 0 };
    e.write(0, shape, body, p, p, "Hola", &[]).unwrap();
    let b = e.bytes().unwrap();
    check("saved again", &b);
    // Only the list and the slide are other.
    let new: std::collections::HashMap<_, _> = parts(&b).unwrap().into_iter().collect();
    let other: Vec<String> = parts(&old).unwrap().into_iter().filter(|(n, d)| new.get(n) != Some(d)).map(|p| p.0).collect();
    assert_eq!(other, ["[Content_Types].xml", "ppt/slides/slide1.xml"]);
}

#[test]
fn charts_go_between_the_programs() {
    let (g, book) = chart();
    // From a workbook to a slide, and from there duplicated and to a document.
    let mut q = spreadsheet::blank::template("A");
    let mut l = spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut s = spreadsheet::edit::Editor::from_package(q).unwrap();
    let xml = ooxml::chart::write::write(&g, None).into_bytes();
    s.paste_chart(&mut l, 0, (0, 0), (100., 100.), &xml, "Data", None).unwrap();
    s.copy_sheet(&mut l, 0).unwrap();
    s.copy_sheet(&mut l, 1).unwrap();
    let b = s.bytes(&l).unwrap();
    check("sheets with a chart copied", &b);
    check("the same in ODS", &odf::sheets::from_xlsx(&b).unwrap().bytes);
    let clip = ClippedChart { xml, book, size: (200., 100.), description: None };
    let mut e = Editor::blank();
    e.paste_bytes(0, &clip.bytes()).unwrap();
    e.duplicate(0).unwrap();
    e.duplicate(1).unwrap();
    let b = whole("a chart of a workbook", &mut e);
    assert_eq!(count(&b, "ppt/charts/"), 3);
    let mut d = document::edit::Editor::blank();
    for _ in 0..2 {
        let at = (d.start(), d.start());
        d.paste_chart(at, &clip.xml, &clip.book, clip.size, None).unwrap();
        let last = d.doc.sections.iter().flat_map(|s| &s.blocks).filter_map(|b| if let document::Block::Paragraph(p) = b { Some(p.id) } else { None }).last().unwrap();
        let (a, z) = (d.start(), document::edit::TextPos { p: last, i: d.len(last) });
        let c = d.copy((a, z)).unwrap();
        d.paste((z, z), &c).unwrap();
    }
    let b = d.bytes().unwrap();
    check("a document with charts copied", &b);
    check("the same in ODT", &odf::text::from_docx(&b).unwrap().bytes);
}
