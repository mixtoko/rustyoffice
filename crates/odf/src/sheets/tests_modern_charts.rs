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
        assert!(c.contains("local-table") && c.contains("chart:series") && c.contains("ro:modern=\""), "{k}");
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
/// One chart in hundreds of frames is converted once, and each of them shows it.
#[test]
fn many_frames_with_the_same_chart() {
    let mut q = Package::from_bytes(from_xlsx(&book()).unwrap().bytes).unwrap();
    let c = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
    // The first one, that is of Office 2016, and a usual one.
    let i = c.find("<draw:frame").unwrap();
    let j = i + c[i..].find("</draw:frame>").unwrap() + "</draw:frame>".len();
    assert!(c[i..j].contains("Chart 1"));
    let usual = c[i..j].replace("Chart 1", "Usual");
    q.set("content.xml", (c[..j].to_string() + &c[i..j].repeat(200) + &usual.repeat(200) + &c[j..]).into_bytes());
    q.set("Usual/content.xml", crate::chart::sample_object().into_bytes());
    let t = testdir::CpuTimer::start();
    let x = to_xlsx(&q.write().unwrap()).unwrap().bytes;
    testdir::package::check("frames with the same chart", &x);
    assert!(t.elapsed().as_millis() < 3_000, "{:?}", t.elapsed());
    let q = Package::from_bytes(x.clone()).unwrap();
    assert_eq!(q.names().filter(|n| n.starts_with("xl/charts/")).count(), MODERN.len() + 1);
    let v = charts(&opened(&x));
    assert_eq!((v.len(), v.iter().filter(|g| g.modern == v[0].modern).count(), v.iter().filter(|g| g.modern.is_none()).count()), (MODERN.len() + 400, 201, 200));
}
fn parts(b: &[u8]) -> Vec<(String, Vec<u8>)> {
    testdir::package::parts(b).unwrap()
}
/// As Excel leaves it: a hidden name says where the data is, and there is no copy of it.
#[test]
fn those_of_excel_have_their_data() {
    let was = book();
    let mut v = parts(&was);
    assert!(testdir::charts::like_excel(&mut v) > 0);
    let mut q = Package::from_bytes(was.clone()).unwrap();
    v.into_iter().filter(|p| p.0.starts_with("xl/")).for_each(|(n, b)| q.set(&n, b));
    let x = q.write().unwrap();
    let ready = spreadsheet::for_ods(&x).unwrap().unwrap();
    let o = from_xlsx(&ready).unwrap().bytes;
    let c = String::from_utf8(Package::from_bytes(o.clone()).unwrap().part("content.xml").unwrap()).unwrap();
    assert!(!c.contains("_xlchart"));
    let plain = from_xlsx(&was).unwrap().bytes;
    for k in 1..=MODERN.len() {
        let n = format!("Chart {k}/content.xml");
        let of = |b: &[u8]| String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(&n).unwrap()).unwrap();
        assert_eq!(of(&o), of(&plain), "{k}");
    }
    assert_eq!(charts(&opened(&to_xlsx(&o).unwrap().bytes)), charts(&opened(&was)));
}
/// More values than fit next to the chart: they are read again from their cells.
#[test]
fn a_histogram_of_many_values_is_still_one() {
    let mut q = spreadsheet::blank::template("Datos");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    const N: u32 = 95_000;
    e.write(&mut l, 0, (0..N).map(|f| (f, 0, if f == 0 { "Peso".into() } else { (f * 7919 % 1000).to_string() })).collect()).unwrap();
    e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 9, c1: 0 }, CHARTS.len() + 2).unwrap();
    // They are too many to choose them here, but not for who makes the file elsewhere.
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let part = "xl/charts/chartex1.xml";
    let s = String::from_utf8(q.part(part).unwrap()).unwrap();
    let (i, j) = (s.find("<cx:lvl").unwrap(), s.find("</cx:numDim>").unwrap());
    q.set(part, format!("{}{}", &s[..i], &s[j..]).replace("$A$10", &format!("$A${N}")).into_bytes());
    let x = q.write().unwrap();
    let l = opened(&x);
    let was = l.drawn_chart(&charts(&l)[0], 0);
    assert_eq!(was.series().next().unwrap().values.len(), N as usize - 1);
    let o = from_xlsx(&spreadsheet::for_ods(&x).unwrap().unwrap()).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let l = opened(&to_xlsx(&o.bytes).unwrap().bytes);
    let g = charts(&l).remove(0);
    assert_eq!(g.modern, was.modern);
    assert_eq!(l.drawn_chart(&g, 0).series().next().unwrap().values, was.series().next().unwrap().values);
}
/// The limit is for a chart that many frames show, not for many big charts.
#[test]
fn each_of_many_big_charts_is_saved() {
    let mut q = spreadsheet::blank::template("Datos");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    const N: u32 = 9_000;
    e.write(&mut l, 0, (0..N).flat_map(|f| [(f, 0, f.to_string()), (f, 1, if f == 0 { "Peso".into() } else { (f * 7919 % 1000).to_string() })]).collect()).unwrap();
    for k in 0..40 {
        e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: N - 1 - k, c1: 1 }, 2).unwrap();
    }
    let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    assert_eq!(parts(&o.bytes).iter().filter(|p| p.0.starts_with("Chart ") && p.0.ends_with("/content.xml")).count(), 40);
}
/// Hundreds of frames of one chart that says a lot of what it is.
#[test]
fn what_a_chart_is_is_read_once() {
    let mut q = Package::from_bytes(from_xlsx(&book()).unwrap().bytes).unwrap();
    let c = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
    let i = c.find("<draw:frame").unwrap();
    let j = i + c[i..].find("</draw:frame>").unwrap() + "</draw:frame>".len();
    q.set("content.xml", (c[..j].to_string() + &c[i..j].repeat(450) + &c[j..]).into_bytes());
    let n = "Chart 1/content.xml";
    let s = String::from_utf8(q.part(n).unwrap()).unwrap();
    let at = s.find("&lt;/cx:lvl").unwrap();
    q.set(n, format!("{}{}{}", &s[..at], "&lt;cx:pt idx=&quot;1&quot;>1&lt;/cx:pt>".repeat(60_000), &s[at..]).into_bytes());
    let b = q.write().unwrap();
    let t = testdir::CpuTimer::start();
    let x = to_xlsx(&b).unwrap().bytes;
    assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
    assert_eq!(charts(&opened(&x)).len(), MODERN.len() + 450);
}
/// Two frames of an ODS with the same object: one of them is changed, and both are saved.
#[test]
fn a_shared_chart_is_changed_in_one_frame_only() {
    let mut q = Package::from_bytes(from_xlsx(&book()).unwrap().bytes).unwrap();
    let c = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
    let i = c.find("<draw:frame").unwrap();
    let j = i + c[i..].find("</draw:frame>").unwrap() + "</draw:frame>".len();
    q.set("content.xml", (c[..j].to_string() + &c[i..j] + &c[j..]).into_bytes());
    let x = to_xlsx(&q.write().unwrap()).unwrap().bytes;
    let mut l = opened(&x);
    let mut e = Editor::from_package(Package::from_bytes(x).unwrap()).unwrap();
    let was = charts(&l);
    let two: Vec<usize> = (0..was.len()).filter(|k| was[*k] == was[0]).collect();
    assert_eq!(two.len(), 2);
    // One of another family, and one of the same.
    for kind in [2, CHARTS.len() + 1] {
        let mut g = was[two[1]].clone();
        ooxml::chart::preset::set_kind(&mut g, kind);
        e.set_chart(&mut l, 0, two[1], &g).unwrap();
        let b = e.bytes(&l).unwrap();
        for v in [charts(&opened(&b)), charts(&opened(&to_xlsx(&from_xlsx(&b).unwrap().bytes).unwrap().bytes))] {
            assert_eq!(v.len(), was.len());
            assert_eq!(v[two[0]].modern, was[two[0]].modern, "{kind}");
            assert_eq!(ooxml::chart::preset::kind_of(&v[two[1]]), kind);
        }
        e.undo(&mut l, false).unwrap();
        let v = charts(&opened(&to_xlsx(&from_xlsx(&e.bytes(&l).unwrap()).unwrap().bytes).unwrap().bytes));
        assert_eq!((v.len(), &v[two[0]].modern, &v[two[1]].modern), (was.len(), &was[two[0]].modern, &was[two[1]].modern));
    }
}
