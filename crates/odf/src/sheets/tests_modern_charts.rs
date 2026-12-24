//! The charts of Office 2016: in an ODS they are drawn with the usual kinds, and stay what they are.
use super::{from_xlsx, to_xlsx};
use ooxml::Package;
use spreadsheet::objects::{CHARTS, MODERN};
use spreadsheet::{edit::Editor, Content, Range, Workbook};

fn opened(b: &[u8]) -> Workbook {
    Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap()
}
fn charts(l: &Workbook) -> Vec<ooxml::chart::Chart> {
    l.sheets[0].objects.iter().filter_map(|o| if let Content::Chart(g) = &o.content { Some((**g).clone()) } else { None }).collect()
}
/// A workbook with one of each kind.
fn book() -> Vec<u8> {
    let mut q = spreadsheet::blank::template("Datos");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let t = [["Mes", "Ventas \"netas\" & <más>"], ["M1", "20"], ["M2", "-30"], ["M3", "40"], ["M4", "50"]];
    e.write(&mut l, 0, t.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
    for k in 0..MODERN.len() {
        e.insert_chart(&mut l, 0, Range::read("A1:B5").unwrap(), CHARTS.len() + k).unwrap();
    }
    e.bytes(&l).unwrap()
}

#[test]
fn they_go_to_an_ods_and_come_back() {
    let x = book();
    let was = charts(&opened(&x));
    let o = from_xlsx(&x).unwrap();
    let mut q = Package::from_bytes(o.bytes.clone()).unwrap();
    // What LibreOffice sees: a chart with its data.
    for k in 1..=MODERN.len() {
        let c = String::from_utf8(q.part(&format!("Chart {k}/content.xml")).unwrap()).unwrap();
        // Its whiskers would be out of the axis, that does not count them.
        assert_eq!(c.contains("chart:minimum=\"-30\""), k - 1 == ooxml::chart::modern::BOXES, "{c}");
        assert!(c.contains("local-table") && c.contains("chart:series") && c.contains("ro:modern=\""), "{c}");
    }
    let b = to_xlsx(&o.bytes).unwrap();
    testdir::package::check("modern charts", &b.bytes);
    assert_eq!(charts(&opened(&b.bytes)), was);
    // Someone else changed what it says there: it is the chart that is seen, or none, but never half of one.
    for (from, to) in [("cx:chartSpace", "cx:other"), ("ro:modern=\"", "ro:modern=\"&lt;x>"), ("layoutId=&quot;", "layoutId=&quot;x")] {
        let mut q = Package::from_bytes(o.bytes.clone()).unwrap();
        for k in 1..=MODERN.len() {
            let n = format!("Chart {k}/content.xml");
            let c = String::from_utf8(q.part(&n).unwrap()).unwrap().replace(from, to);
            q.set(&n, c.into_bytes());
        }
        let v = charts(&opened(&to_xlsx(&q.write().unwrap()).unwrap().bytes));
        assert_eq!(v.len(), MODERN.len(), "{from}");
        assert!(v.iter().all(|g| g.modern.is_none() && g.series().next().is_some()), "{from}");
    }
}
