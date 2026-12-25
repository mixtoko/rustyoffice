use super::*;
use crate::pivot::tests::workbook;
use crate::Content;
use ooxml::text_edit::{self as text, BodyPos};
use ooxml::Package;

const PART: &str = "xl/drawings/drawing1.xml";
const OLD: &str = "OLD PICTURE";

fn math(s: &str) -> String {
    format!("<a14:m xmlns:a14=\"{}\"><m:oMath xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"><m:f><m:num><m:r><a:rPr sz=\"1800\" i=\"1\"/><m:t>{s}</m:t></m:r></m:num><m:den><m:r><m:t>2</m:t></m:r></m:den></m:f></m:oMath></a14:m>", math_run::SPACE_A14)
}
fn sp(id: u32, inside: &str) -> String {
    format!("<xdr:sp macro=\"\" textlink=\"\"><xdr:nvSpPr><xdr:cNvPr id=\"{id}\" name=\"Box {id}\"/><xdr:cNvSpPr txBox=\"1\"/></xdr:nvSpPr><xdr:spPr><a:xfrm rot=\"600000\" flipH=\"1\"><a:off x=\"952500\" y=\"952500\"/><a:ext cx=\"1905000\" cy=\"952500\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr><xdr:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr sz=\"1800\"/><a:t>Mean </a:t></a:r>{inside}<a:r><a:t> end</a:t></a:r></a:p></xdr:txBody></xdr:sp>")
}
fn pair(own: &str) -> String {
    format!("<mc:AlternateContent xmlns:mc=\"{}\"><mc:Choice xmlns:a14=\"{}\" Requires=\"a14\">{own}</mc:Choice><mc:Fallback>{}</mc:Fallback></mc:AlternateContent>", math_run::SPACE_MC, math_run::SPACE_A14, sp(2, &format!("<a:r><a:t>{OLD}</a:t></a:r>")))
}
fn group(inside: &str) -> String {
    format!("<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id=\"9\" name=\"Group\"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x=\"952500\" y=\"952500\"/><a:ext cx=\"3810000\" cy=\"1905000\"/><a:chOff x=\"952500\" y=\"952500\"/><a:chExt cx=\"3810000\" cy=\"1905000\"/></a:xfrm></xdr:grpSpPr>{inside}</xdr:grpSp>")
}
/// A workbook whose drawing has those things, each in its anchor.
fn file(v: &[String]) -> Vec<u8> {
    let (mut l, mut e) = workbook(&["1;2", "3;4"]);
    e.insert_shape(&mut l, 0, [0., 0., 50., 50.], &Shape::new("rect")).unwrap();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let corner = |k: &str, c: u32| format!("<xdr:{k}><xdr:col>{c}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{c}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:{k}>");
    let all: String = v.iter().map(|x| format!("<xdr:twoCellAnchor>{}{}{x}<xdr:clientData/></xdr:twoCellAnchor>", corner("from", 1), corner("to", 5))).collect();
    q.set(PART, format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<xdr:wsDr xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\">{all}</xdr:wsDr>").into_bytes());
    q.write().unwrap()
}
fn open(b: &[u8]) -> (Workbook, Editor) {
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    (l, Editor::from_package(q).unwrap())
}
fn drawing(e: &mut Editor, l: &Workbook) -> String {
    let b = e.bytes(l).unwrap();
    testdir::package::check("equations over the cells", &b);
    String::from_utf8(Package::from_bytes(b).unwrap().part(PART).unwrap()).unwrap()
}
fn write(e: &mut Editor, l: &mut Workbook, k: usize, member: usize, f: impl FnOnce(&mut Tree, &mut Elem, &str)) {
    let mut t = e.take_text(l, 0, k, member).unwrap();
    let mut b = t.root.clone();
    let pre = text::pre(&b);
    f(&mut t, &mut b, &pre);
    e.put_text(l, 0, k, member, &b, &[]).unwrap();
}
fn types(e: &mut Editor, l: &mut Workbook, k: usize, member: usize) {
    write(e, l, k, member, |t, b, pre| _ = text::write(t, b, BodyPos::default(), "New ", &[], pre));
}

#[test]
fn read_changed_and_left_as_they_were() {
    let own = pair(&sp(2, &math("a+b")));
    let b = file(&[own.clone(), pair(&sp(3, &math("c"))), sp(4, "")]);
    let (mut l, mut e) = open(&b);
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    let Content::Shape(s) = &l.sheets[0].objects[0].content else { panic!("{:?}", l.sheets[0].objects[0]) };
    assert!(math_run::inside_node(&s.written.as_ref().unwrap().body) && !s.text.contains(OLD));
    let was = drawing(&mut e, &l);
    // Something else changes: they stay to the last byte.
    e.move_object(&mut l, 0, 2, [300., 300., 90., 50.]).unwrap();
    let now = drawing(&mut e, &l);
    assert!(now != was && now.contains(&own) && now.matches(OLD).count() == 2, "{now}");
    // The words around one of them: only that one has another picture, or the letters.
    types(&mut e, &mut l, 0, 0);
    let now = drawing(&mut e, &l);
    assert!(now.contains("New Mean") && now.matches(OLD).count() == 1 && now.matches("Requires=\"a14\"").count() == 2, "{now}");
    let instead = now.split("Fallback").nth(1).unwrap();
    assert!(instead.contains("New Mean") && instead.contains(">a+b2<") && !instead.contains("oMath"), "{instead}");
    // It does not depend on how many times it is saved, and it is read as it is written.
    assert_eq!(drawing(&mut e, &l), now);
    for _ in 0..2 {
        e.undo(&mut l, false);
    }
    assert_eq!(drawing(&mut e, &l), was);
}
#[test]
fn without_equations_there_is_no_pair() {
    let (mut l, mut e) = open(&file(&[pair(&sp(2, &math("a")))]));
    write(&mut e, &mut l, 0, 0, |t, b, pre| _ = text::delete(t, b, BodyPos { p: 0, i: 5 }, BodyPos { p: 0, i: 6 }, pre));
    let now = drawing(&mut e, &l);
    assert!(!now.contains("AlternateContent") && !now.contains(OLD) && now.contains("Mean "), "{now}");
    let (l2, _) = open(&e.bytes(&l).unwrap());
    assert!(matches!(l2.sheets[0].objects[0].content, Content::Shape(_)));
}
#[test]
fn in_groups() {
    for g in [group(&(sp(5, "") + &pair(&sp(2, &math("a"))))), pair(&group(&(sp(5, "") + &sp(2, &math("a")))))] {
        let (mut l, mut e) = open(&file(&[g]));
        let Content::Group(v) = &l.sheets[0].objects[0].content else { panic!("{:?}", l.warnings) };
        assert_eq!(v.members.len(), 2);
        types(&mut e, &mut l, 0, 1);
        let now = drawing(&mut e, &l);
        assert!(now.matches("New Mean").count() == 2 && now.contains("oMath") && !now.contains(OLD), "{now}");
        // Moved, taken apart and together again.
        e.move_object(&mut l, 0, 0, [30., 30., 500., 300.]).unwrap();
        let parts = e.ungroup_item(&mut l, 0, 0).unwrap();
        assert_eq!(parts.len(), 2);
        let now = drawing(&mut e, &l);
        assert_eq!((now.matches("<xdr:twoCellAnchor").count(), now.matches("Requires=\"a14\"").count()), (2, 1), "{now}");
        e.group_items(&mut l, 0, &parts).unwrap();
        let now = drawing(&mut e, &l);
        assert_eq!((now.matches("<xdr:twoCellAnchor").count(), now.matches("Requires=\"a14\"").count()), (1, 1), "{now}");
        for _ in 0..4 {
            e.undo(&mut l, false);
        }
        assert!(drawing(&mut e, &l).contains(OLD));
    }
}
#[test]
fn copied_turned_and_with_another_look() {
    let (mut l, mut e) = open(&file(&[pair(&sp(2, &math("a")))]));
    let s = e.loose_shape(&l, 0, 0).expect("it can be copied");
    assert!(s.xml.contains("oMath") && !s.xml.contains(OLD), "{}", s.xml);
    // In another workbook.
    let (mut l2, mut e2) = workbook(&["1"]);
    e2.paste_shape(&mut l2, 0, (2, 2), &s, "Data").unwrap();
    let now = drawing(&mut e2, &l2);
    assert!(now.contains("Requires=\"a14\"") && now.contains("oMath"), "{now}");
    e.turn_shape(&mut l, 0, 0, 45.).unwrap();
    e.format_shapes(&mut l, 0, &[0], &[text::TextFormat::Size(30.)], &[], None).unwrap();
    let Content::Shape(old) = l.sheets[0].objects[0].content.clone() else { panic!() };
    e.change_shape(&mut l, 0, 0, &Shape { fill: Some(0x00FF00), ..(*old).clone() }).unwrap();
    let now = drawing(&mut e, &l);
    let (own, instead) = now.split_once("Fallback").unwrap();
    for x in [own, instead] {
        assert!(x.contains("rot=\"2700000\"") && x.contains("sz=\"3000\"") && x.contains("00FF00"), "{x}");
    }
}
#[test]
fn many_do_not_cost_more_each() {
    let time = |n: u32| {
        let (mut l, mut e) = open(&file(&(0..n).map(|k| pair(&sp(k + 2, &math("a")))).collect::<Vec<_>>()));
        types(&mut e, &mut l, 0, 0);
        let c = testdir::CpuTimer::start();
        for _ in 0..3 {
            e.pair_equations(&l);
        }
        c.elapsed()
    };
    let (few, many) = (time(100), time(1000));
    assert!(many < few * 40 + std::time::Duration::from_millis(200), "{few:?} {many:?}");
}
#[test]
fn the_sheet_is_copied_with_them() {
    let (mut l, mut e) = open(&file(&[pair(&sp(2, &math("a"))), sp(4, "")]));
    e.copy_sheet(&mut l, 0).unwrap();
    let b = e.bytes(&l).unwrap();
    testdir::package::check("a sheet with equations", &b);
    let has = |o: &Object| matches!(&o.content, Content::Shape(s) if s.written.as_ref().is_some_and(|w| math_run::inside_node(&w.body)));
    for h in &open(&b).0.sheets {
        assert_eq!(h.objects.iter().map(has).collect::<Vec<_>>(), [true, false]);
    }
}
#[test]
fn what_is_seen_stays_named_while_something_else_changes() {
    // The picture of the pair is only named by what the other programs see.
    let own = pair(&sp(2, &math("a"))).replace("<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr><xdr:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr sz=\"1800\"/><a:t>Mean </a:t></a:r><a:r><a:t>OLD", "<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:blipFill><a:blip xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:embed=\"rId7\"/><a:stretch><a:fillRect/></a:stretch></a:blipFill></xdr:spPr><xdr:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr sz=\"1800\"/><a:t>Mean </a:t></a:r><a:r><a:t>OLD");
    assert!(own.contains("rId7"));
    let mut q = Package::from_bytes(file(&[own, sp(4, "")])).unwrap();
    q.set("xl/drawings/_rels/drawing1.xml.rels", format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId7\" Type=\"{REL}/image\" Target=\"../media/image1.png\"/></Relationships>").into_bytes());
    q.set("xl/media/image1.png", png());
    let kinds = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
    if !kinds.contains("\"png\"") {
        q.set("[Content_Types].xml", kinds.replacen("<Default", "<Default Extension=\"png\" ContentType=\"image/png\"/><Default", 1).into_bytes());
    }
    let (mut l, mut e) = open(&q.write().unwrap());
    e.remove_object(&mut l, 0, 1).unwrap();
    let mut now = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    assert!(now.part("xl/media/image1.png").is_ok());
    // Changed, that one is not used any more.
    types(&mut e, &mut l, 0, 0);
    drawing(&mut e, &l);
}
fn png() -> Vec<u8> {
    vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10]
}
#[test]
fn a_file_full_of_them_is_read_and_written_in_time() {
    let c = testdir::CpuTimer::start();
    // Many, one that is huge, and groups inside of groups.
    let huge = math("a").replace("<m:r><m:t>2</m:t></m:r>", &"<m:r><m:t>2</m:t></m:r>".repeat(60_000));
    let deep = (0..60).fold(pair(&sp(2, &math("a"))), |x, k| if k % 2 == 0 { group(&x) } else { pair(&group(&x)) });
    for v in [vec![pair(&sp(2, &math("a"))); 3000], vec![sp(2, &math("a")); 3000], vec![pair(&sp(2, &huge))], vec![sp(2, &math("a").repeat(5000))], vec![deep]] {
        let (mut l, mut e) = open(&file(&v));
        let n = l.sheets[0].objects.len();
        if n > 0 && e.take_text(&l, 0, n - 1, 0).is_ok() {
            types(&mut e, &mut l, n - 1, 0);
        }
        e.bytes(&l).unwrap();
    }
    assert!(c.elapsed().as_secs() < 20, "{:?}", c.elapsed());
}
