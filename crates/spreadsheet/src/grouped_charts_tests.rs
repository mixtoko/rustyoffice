//! Charts inside a group: seen, changed, saved and taken out of it again.
use crate::edit::Editor;
use crate::objects::CHARTS;
use crate::shapes::Shape;
use crate::{ChartAt, Content, Range, Workbook};

fn read(b: Vec<u8>) -> Workbook {
    Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap()
}
/// A group with a shape, a chart and one of Office 2016.
fn book() -> (Workbook, Editor) {
    let mut q = crate::blank::template("Datos");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let t = [["Mes", "Ventas"], ["M1", "20"], ["M2", "-30"], ["M3", "40"]];
    e.write(&mut l, 0, t.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
    e.insert_shape(&mut l, 0, [20., 20., 100., 30.], &Shape { text: "T".into(), ..Shape::new("rect") }).unwrap();
    let r = Range::read("A1:B4").unwrap();
    for k in [0, CHARTS.len()] {
        e.insert_chart(&mut l, 0, r, k).unwrap();
    }
    let g = e.group_items(&mut l, 0, &[0, 1, 2]).unwrap();
    assert_eq!((g, l.sheets[0].objects.len()), (0, 1));
    (l, e)
}
fn titles(l: &Workbook) -> Vec<(Option<usize>, bool, Option<String>)> {
    l.sheets[0].charts().map(|(k, g)| (k.member, g.modern.is_some(), g.title.clone())).collect()
}

#[test]
fn seen_changed_and_saved() {
    let (mut l, mut e) = book();
    let first = titles(&l);
    assert_eq!(first.iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), [(Some(1), false), (Some(2), true)]);
    assert_eq!(titles(&read(e.bytes(&l).unwrap())), first);
    assert_eq!(l.sheets[0].only_chart(0), None);
    // Each one is changed without the other, in one step.
    for (member, title) in [(1, "Uno"), (2, "Dos")] {
        let at = ChartAt { object: 0, member: Some(member) };
        let mut g = (**l.sheets[0].chart(at).unwrap()).clone();
        (g.title, g.title_ref) = (Some(title.into()), None);
        e.set_chart(&mut l, 0, at, &g).unwrap();
        let b = e.bytes(&l).unwrap();
        testdir::package::check("grouped charts", &b);
        let now = titles(&read(b));
        assert_eq!(now, titles(&l));
        assert_eq!(now[member - 1].2.as_deref(), Some(title));
    }
    assert_eq!(titles(&l).iter().map(|t| t.2.as_deref()).collect::<Vec<_>>(), [Some("Uno"), Some("Dos")]);
    e.undo(&mut l, false).unwrap();
    e.undo(&mut l, false).unwrap();
    assert_eq!(titles(&l), first);
}
#[test]
fn from_one_family_to_the_other() {
    let (mut l, mut e) = book();
    let size = |l: &Workbook| {
        let Content::Group(g) = &l.sheets[0].objects[0].content else { panic!() };
        g.members.iter().map(|m| m.0.map(|v| (v * 1000.).round())).collect::<Vec<_>>()
    };
    let before = size(&l);
    for (member, other) in [(1, 2), (2, 1)] {
        let at = ChartAt { object: 0, member: Some(member) };
        let g = (**l.sheets[0].chart(ChartAt { object: 0, member: Some(other) }).unwrap()).clone();
        e.set_chart(&mut l, 0, at, &g).unwrap();
        let m = read(e.bytes(&l).unwrap());
        assert_eq!(titles(&m), titles(&l));
        assert_eq!(size(&m), before);
    }
}
#[test]
fn cells_and_sheets_are_followed() {
    let (mut l, mut e) = book();
    e.write(&mut l, 0, vec![(1, 1, "77".into())]).unwrap();
    let m = read(e.bytes(&l).unwrap());
    for (_, g) in m.sheets[0].charts() {
        assert_eq!(m.refreshed_chart(g, 0).series().next().unwrap().values[0], Some(77.));
    }
    e.rename(&mut l, 0, "Otra").unwrap();
    for (_, g) in l.sheets[0].charts() {
        assert!(g.series().next().unwrap().refs[2].as_deref().unwrap().contains("Otra"));
    }
}
#[test]
fn out_of_the_group() {
    let (mut l, mut e) = book();
    let v = e.ungroup_item(&mut l, 0, 0).unwrap();
    assert_eq!(v, [0, 1, 2]);
    let kinds = |l: &Workbook| l.sheets[0].objects.iter().map(|o| matches!(&o.content, Content::Chart(g) if g.modern.is_some()) as u8 + matches!(o.content, Content::Chart(_)) as u8).collect::<Vec<_>>();
    assert_eq!(kinds(&l), [0, 1, 2]);
    assert_eq!(kinds(&read(e.bytes(&l).unwrap())), [0, 1, 2]);
}
/// A group with ten times as many charts does not take a hundred times more to be saved.
#[test]
fn many_in_a_group() {
    let b = crate::blank::template("H").write().unwrap();
    let read = |b: &[u8]| crate::Workbook::from_package(&mut ooxml::Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap();
    let (mut l, mut e) = (read(&b), crate::edit::Editor::new(b, false).unwrap());
    e.write(&mut l, 0, vec![(0, 0, "x".into()), (0, 1, "y".into()), (1, 0, "a".into()), (1, 1, "3".into())]).unwrap();
    for _ in 0..2 {
        e.insert_chart(&mut l, 0, crate::Range::read("A1:B2").unwrap(), 0).unwrap();
    }
    e.group_items(&mut l, 0, &[0, 1]).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let d = String::from_utf8(q.part("xl/drawings/drawing1.xml").unwrap().to_vec()).unwrap();
    let (a, z) = (d.find("<xdr:graphicFrame").unwrap(), d.find("</xdr:graphicFrame>").unwrap() + "</xdr:graphicFrame>".len());
    q.set("xl/drawings/drawing1.xml", format!("{}{}{}", &d[..a], d[a..z].repeat(1_900), &d[z..]).into_bytes());
    let b = q.write().unwrap();
    let (mut l, mut e) = (read(&b), crate::edit::Editor::new(b, false).unwrap());
    assert_eq!(l.sheets[0].charts().count(), 1_901);
    let t = testdir::CpuTimer::start();
    e.write(&mut l, 0, vec![(1, 1, "4".into())]).unwrap();
    let new = e.bytes(&l).unwrap();
    assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
    assert_eq!(read(&new).sheets[0].charts().count(), 1_901);
}
