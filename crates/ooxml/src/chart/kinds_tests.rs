//! Axes of dates and the pies that are not only a circle.
use super::*;
use crate::xml::Node;

const NS: &str = "xmlns:c=\"c\" xmlns:a=\"a\" xmlns:r=\"r\"";
fn chart(body: &str) -> Vec<u8> {
    format!("<c:chartSpace {NS}><c:chart>{body}<c:plotVisOnly val=\"1\"/></c:chart></c:chartSpace>").into_bytes()
}
fn of(b: &[u8]) -> Chart {
    read(&Node::read(b).unwrap(), &Default::default())
}
fn series(days: &[f64], code: &str) -> String {
    let p = |v: &[f64]| v.iter().enumerate().map(|(i, v)| format!("<c:pt idx=\"{i}\"><c:v>{v}</c:v></c:pt>")).collect::<String>();
    let n = days.len();
    let v: Vec<f64> = (1..=n).map(|i| i as f64).collect();
    format!("<c:ser><c:idx val=\"0\"/><c:order val=\"0\"/><c:cat><c:numRef><c:f>H!$A$1:$A${n}</c:f><c:numCache><c:formatCode>{code}</c:formatCode><c:ptCount val=\"{n}\"/>{}</c:numCache></c:numRef></c:cat><c:val><c:numRef><c:f>H!$B$1:$B${n}</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"{n}\"/>{}</c:numCache></c:numRef></c:val></c:ser>", p(days), p(&v))
}
fn columns(days: &[f64], code: &str, axis: &str, more: &str) -> Vec<u8> {
    chart(&format!("<c:plotArea><c:barChart><c:barDir val=\"col\"/>{}<c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart><c:{axis}><c:axId val=\"1\"/><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:crossAx val=\"2\"/>{more}</c:{axis}><c:valAx><c:axId val=\"2\"/><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:crossAx val=\"1\"/></c:valAx></c:plotArea>", series(days, code)))
}

#[test]
fn which_axes_are_of_dates() {
    let v = [45_660., 45_658., 45_700.];
    let dated = |code: &str, axis: &str, more: &str| of(&columns(&v, code, axis, more)).dates().is_some();
    assert!(dated("dd/mm/yyyy", "dateAx", "<c:auto val=\"1\"/>"));
    assert!(dated("dd/mm/yyyy", "catAx", "<c:auto val=\"1\"/>"));
    assert!(!dated("dd/mm/yyyy", "catAx", "<c:auto val=\"0\"/>"));
    assert!(!dated("General", "catAx", "<c:auto val=\"1\"/>"));
    assert!(dated("General", "dateAx", "<c:auto val=\"0\"/>"));
}
#[test]
fn dates_go_in_their_order() {
    let g = of(&columns(&[45_660., 45_658., 45_700.], "dd/mm/yyyy", "dateAx", "<c:auto val=\"1\"/>"));
    let d = g.by_date().unwrap();
    let s = d.series().next().unwrap();
    assert_eq!(s.dates, [Some(45_658.), Some(45_660.), Some(45_700.)]);
    assert_eq!(s.values, [Some(2.), Some(1.), Some(3.)]);
    // As they are in the file, they stay.
    assert_eq!(g.series().next().unwrap().values, [Some(1.), Some(2.), Some(3.)]);
}
#[test]
fn spans_of_time() {
    // The 31st of January, a month later, is not in March.
    assert_eq!(Span::Months.after(45_688., 1), Some(45_716.));
    assert_eq!(Span::Years.after(45_658., 1), Some(46_023.));
    assert_eq!(Span::Days.after(45_658., 3), Some(45_661.));
    assert_eq!(Span::Months.place(45_716.) - Span::Months.place(45_688.), 1);
    for v in [f64::NAN, f64::INFINITY, -1e300, 1e300, 0., 60., 2_958_465.] {
        for s in Span::ALL {
            let _ = (s.place(v), s.after(v, i64::MAX), s.after(v, i64::MIN), s.after(v, 1));
        }
    }
}
#[test]
fn an_axis_of_dates_is_changed_and_goes_back() {
    let b = columns(&[45_658., 45_660., 45_700.], "dd/mm/yyyy", "dateAx", "<c:auto val=\"1\"/><c:lblOffset val=\"100\"/><c:baseTimeUnit val=\"days\"/>");
    let mut g = of(&b);
    assert_eq!(edit::update(&b, &g, &Default::default()).unwrap(), b);
    g.x.time = Time { how: How::Dates, base: Some(Span::Months), step: Some(Span::Years), minor: None };
    g.x.step = Some(2.);
    let new = edit::update(&b, &g, &Default::default()).unwrap();
    let s = String::from_utf8(new.clone()).unwrap();
    assert!(s.contains("<c:auto val=\"0\"/><c:lblOffset val=\"100\"/><c:baseTimeUnit val=\"months\"/><c:majorUnit val=\"2\"/><c:majorTimeUnit val=\"years\"/>"), "{s}");
    let r = of(&new);
    assert_eq!((r.x.time.clone(), r.x.step), (g.x.time.clone(), g.x.step));
    // Taken for texts it is an axis of categories, without what only one of dates has.
    g.x.time.how = How::Texts;
    g.x.step = None;
    g.series_mut().for_each(|s| s.dates.clear());
    let texts = edit::update(&new, &g, &Default::default()).unwrap();
    let s = String::from_utf8(texts.clone()).unwrap();
    assert!(s.contains("<c:catAx>") && s.contains("</c:catAx>") && !s.contains("dateAx") && !s.contains("TimeUnit"), "{s}");
    assert!(of(&texts).dates().is_none());
}
/// The hidden categories of the second pair count the days as the ones that are seen.
#[test]
fn the_second_axis_is_of_dates_too() {
    let mut g = of(&columns(&[45_658., 45_660., 45_700.], "dd/mm/yyyy", "dateAx", "<c:auto val=\"1\"/>"));
    let mut q = g.groups[0].clone();
    (q.kind, q.secondary) = (Kind::Lines, true);
    q.series.iter_mut().for_each(|s| (s.origin, s.line) = (None, true));
    g.groups.push(q);
    g.x.time.base = Some(Span::Days);
    let one = columns(&[45_658., 45_660., 45_700.], "dd/mm/yyyy", "dateAx", "<c:auto val=\"1\"/>");
    for b in [write::write(&g, None).into_bytes(), edit::update(&one, &g, &Default::default()).unwrap()] {
        let s = String::from_utf8(b.clone()).unwrap();
        assert!(s.matches("<c:dateAx>").count() == 2 && s.matches("</c:dateAx>").count() == 2 && !s.contains("catAx"), "{s}");
        let mut r = of(&b);
        assert_eq!(edit::update(&b, &r, &Default::default()).unwrap(), b);
        // What the first one counts, the second one too.
        (r.x.time.base, r.x.min) = (Some(Span::Months), Some(45_600.));
        let new = edit::update(&b, &r, &Default::default()).unwrap();
        let s = String::from_utf8(new.clone()).unwrap();
        assert!(s.matches("<c:baseTimeUnit val=\"months\"/>").count() == 2 && s.matches("<c:min val=\"45600\"/>").count() == 2, "{s}");
        let mut r = of(&new);
        (r.x.time.how, r.x.min) = (How::Texts, None);
        r.series_mut().for_each(|s| s.dates.clear());
        let s = String::from_utf8(edit::update(&new, &r, &Default::default()).unwrap()).unwrap();
        assert!(s.matches("<c:catAx>").count() == 2 && !s.contains("dateAx") && !s.contains("TimeUnit"), "{s}");
    }
}
#[test]
fn a_new_chart_with_dates() {
    let mut g = of(&columns(&[45_658., 45_660.], "dd/mm/yyyy", "dateAx", "<c:auto val=\"1\"/>"));
    g.x.time.base = Some(Span::Days);
    let b = write::write(&g, None);
    let s = String::from_utf8_lossy(b.as_ref()).to_string();
    assert!(s.contains("<c:dateAx>") && s.contains("<c:formatCode>dd/mm/yyyy</c:formatCode>") && s.contains("baseTimeUnit"), "{s}");
    let r = of(b.as_ref());
    assert_eq!(r.series().next().unwrap().dates, [Some(45_658.), Some(45_660.)]);
    assert_eq!(r.x.time, g.x.time);
}

fn pie(tag: &str, before: &str, after: &str, view: &str) -> Vec<u8> {
    chart(&format!("{view}<c:plotArea><c:{tag}>{before}<c:varyColors val=\"1\"/>{}{after}</c:{tag}></c:plotArea>", series(&[1., 2., 3., 4., 5., 6., 7.], "General")))
}
#[test]
fn which_slices_go_apart() {
    let of = |after: &str| {
        let g = of(&pie("ofPieChart", "<c:ofPieType val=\"bar\"/>", after, ""));
        let q = &g.groups[0];
        let s = q.split.clone().unwrap();
        assert!(s.bar);
        s.of(&q.series[0]).iter().enumerate().filter(|x| *x.1).map(|x| x.0).collect::<Vec<_>>()
    };
    assert_eq!(of(""), [4, 5, 6]);
    assert_eq!(of("<c:splitType val=\"pos\"/><c:splitPos val=\"2\"/>"), [5, 6]);
    assert_eq!(of("<c:splitType val=\"pos\"/><c:splitPos val=\"99\"/>"), [0, 1, 2, 3, 4, 5, 6]);
    assert_eq!(of("<c:splitType val=\"val\"/><c:splitPos val=\"3\"/>"), [0, 1]);
    assert_eq!(of("<c:splitType val=\"percent\"/><c:splitPos val=\"8\"/>"), [0, 1]);
    assert_eq!(of("<c:splitType val=\"cust\"/><c:custSplit><c:secondPiePt val=\"6\"/><c:secondPiePt val=\"1\"/></c:custSplit>"), [1, 6]);
}
#[test]
fn a_pie_with_another_one_is_changed() {
    let b = pie("ofPieChart", "<c:ofPieType val=\"pie\"/>", "<c:gapWidth val=\"100\"/><c:splitType val=\"cust\"/><c:custSplit><c:secondPiePt val=\"1\"/></c:custSplit><c:secondPieSize val=\"75\"/><c:serLines><c:spPr><a:ln w=\"3175\"/></c:spPr></c:serLines>", "");
    let mut g = of(&b);
    assert_eq!(edit::update(&b, &g, &Default::default()).unwrap(), b);
    g.groups[0].split = Some(Split { bar: true, apart: Apart::Last(3), size: 50, lines: true });
    let s = String::from_utf8(edit::update(&b, &g, &Default::default()).unwrap()).unwrap();
    assert!(s.contains("<c:ofPieType val=\"bar\"/>") && s.contains("<c:splitType val=\"pos\"/><c:splitPos val=\"3\"/><c:secondPieSize val=\"50\"/><c:serLines><c:spPr><a:ln w=\"3175\"/>") && !s.contains("custSplit"), "{s}");
    assert_eq!(of(s.as_bytes()).groups[0].split, g.groups[0].split);
    // And it is a pie alone again, or one in 3D.
    g.groups[0].split = None;
    let s = String::from_utf8(edit::update(&b, &g, &Default::default()).unwrap()).unwrap();
    assert!(s.contains("<c:pieChart>") && !s.contains("splitType"), "{s}");
    g.groups[0].tilt = Some(40.);
    let cake = edit::update(s.as_bytes(), &g, &Default::default()).unwrap();
    let s = String::from_utf8(cake.clone()).unwrap();
    assert!(s.contains("<c:view3D><c:rotX val=\"40\"/><c:rotY val=\"0\"/>") && s.contains("<c:pie3DChart>"), "{s}");
    assert_eq!(of(&cake).groups[0].tilt, Some(40.));
    g.groups[0].tilt = None;
    let s = String::from_utf8(edit::update(&cake, &g, &Default::default()).unwrap()).unwrap();
    assert!(s.contains("<c:pieChart>") && !s.contains("view3D"), "{s}");
}
#[test]
fn what_is_said_of_a_split() {
    for s in [Split::default(), Split { bar: true, apart: Apart::Points(vec![1, 4]), size: 30, lines: false }, Split { apart: Apart::Percent(7.5), ..Default::default() }] {
        assert_eq!(Split::heard(&s.told(120), s.bar), Some((s, 120)));
    }
    for s in ["", ";;;;", "pos;-1;75;100;1", "pos;99999999999999999999;75;1;1", "val;NaN;75;1;1", "val;1;x;1;1"] {
        assert_eq!(Split::heard(s, false), None, "{s}");
    }
}

/// A surface is kept with everything it has, also when it is changed, and goes to another kind and back.
#[test]
fn surfaces_are_changed() {
    let theme = Theme::default();
    let g = preset::sample(preset::SURFACE, &["A", "B", "C"], &["a", "b", "c", "d"], &theme);
    let x = write::write(&g, None);
    let r = read(&Node::read(x.as_bytes()).unwrap(), &theme);
    assert_eq!((preset::kind_of(&r), r.groups[0].tilt, r.groups[0].angle, r.warnings.len()), (preset::SURFACE, Some(15.), 20., 0));
    assert!(x.contains("<c:surface3DChart><c:wireframe val=\"0\"/>") && x.contains("<c:serAx>") && x.matches("<c:axId").count() == 6, "{x}");
    // As Excel writes it, with things that are not known here.
    let theirs = x.replace("<c:bandFmts></c:bandFmts>", "<c:bandFmts><c:bandFmt><c:idx val=\"1\"/><c:spPr><a:solidFill><a:srgbClr val=\"102030\"/></a:solidFill><a:sp3d/></c:spPr></c:bandFmt></c:bandFmts>").replace("<c:serAx>", "<c:serAx><!--mine-->");
    let r = read(&Node::read(theirs.as_bytes()).unwrap(), &theme);
    assert_eq!(r.groups[0].bands, [(1, 0x102030)]);
    let to = |from: &str, g: &Chart| String::from_utf8(edit::update(from.as_bytes(), g, &theme).unwrap()).unwrap();
    assert_eq!(to(&theirs, &r), theirs);
    let mut n = r.clone();
    n.title = Some("T".into());
    n.groups[0].series[1].values[2] = Some(9.);
    n.groups[0].series[1].labels.value = true;
    let s = to(&theirs, &n);
    let m = read(&Node::read(s.as_bytes()).unwrap(), &theme);
    assert!(s.contains("<a:sp3d/>") && s.contains("serAx") && !s.contains("dLbls"), "{s}");
    assert_eq!((m.title.as_deref(), m.groups[0].series[1].values[2]), (Some("T"), Some(9.)));
    // From above, only its lines, another kind and back.
    n.groups[0].kind = Kind::Surface { wire: true };
    (n.groups[0].tilt, n.groups[0].angle) = (Some(90.), 0.);
    let s = to(&theirs, &n);
    let m = read(&Node::read(s.as_bytes()).unwrap(), &theme);
    assert!(s.contains("<c:surfaceChart><c:wireframe val=\"1\"/>") && s.contains("<c:rotX val=\"90\"/>") && s.contains("102030"), "{s}");
    assert_eq!(m.groups[0].kind, Kind::Surface { wire: true });
    let mut c = m.clone();
    preset::set_kind(&mut c, preset::COLUMNS);
    let s = to(&s, &c);
    assert!(!s.contains("serAx") && !s.contains("view3D") && s.contains("barChart") && s.matches("<c:axId").count() == 4, "{s}");
    let mut b = read(&Node::read(s.as_bytes()).unwrap(), &theme);
    preset::set_kind(&mut b, preset::SURFACE);
    let s = to(&s, &b);
    let b = read(&Node::read(s.as_bytes()).unwrap(), &theme);
    assert!(s.matches("<c:axId").count() == 6 && s.contains("serAx"), "{s}");
    assert_eq!((preset::kind_of(&b), b.series().count()), (preset::SURFACE, 3));
}

/// The names of a chart are not made again without end for each of its series.
#[test]
fn long_names_and_many_series() {
    let theme = Theme::default();
    let (n, long) = (16_000, "x".repeat(100));
    let points = |t: &str| (0..n).map(|i| format!("<cx:pt idx=\"{i}\">{t}</cx:pt>")).collect::<String>();
    let level = format!("<cx:lvl ptCount=\"{n}\">{}</cx:lvl>", points(&long));
    let data: String = (1..256).map(|k| format!("<cx:data id=\"{k}\"><cx:numDim type=\"size\"><cx:lvl ptCount=\"1\"><cx:pt idx=\"0\">1</cx:pt></cx:lvl></cx:numDim></cx:data>")).collect();
    let series: String = (0..256).map(|k| format!("<cx:series layoutId=\"sunburst\"><cx:dataId val=\"{k}\"/></cx:series>")).collect();
    let x = format!(
        "<cx:chartSpace xmlns:cx=\"{}\"><cx:chartData><cx:data id=\"0\"><cx:strDim type=\"cat\">{}</cx:strDim><cx:numDim type=\"size\"><cx:lvl ptCount=\"{n}\">{}</cx:lvl></cx:numDim></cx:data>{data}</cx:chartData><cx:chart><cx:plotArea><cx:plotAreaRegion>{series}</cx:plotAreaRegion></cx:plotArea></cx:chart></cx:chartSpace>",
        modern::NAMESPACE,
        level.repeat(6),
        points("1")
    );
    let mut g = read(&Node::read(x.as_bytes()).unwrap(), &theme);
    let t = data::table(&g);
    data::apply(&mut g, &t, data::SHEET);
    let all: usize = g.series().flat_map(|s| s.levels.iter().chain([&s.categories])).flatten().map(|t| t.len()).sum();
    assert!(g.series().count() == 256 && g.series().next().unwrap().levels.len() == 5 && all < 48 << 20, "{all}");
    assert!(g.series().last().unwrap().refs[1].is_some());
}
