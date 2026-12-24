//! The charts of Office 2016: what is read, what is worked out from it and what is written.
use super::modern::{closing, five_numbers, index_of, nth, set, steps, tree, write, Bins, BOXES, COUNT, NAMESPACE};
use super::*;
use crate::xml::Node;

fn parsed(x: &[u8]) -> Chart {
    read(&Node::read(x).unwrap(), &Theme::default())
}
fn values(v: &[f64]) -> Vec<Option<f64>> {
    v.iter().copied().map(Some).collect()
}
fn sample(m: Modern) -> Chart {
    let t = |v: [&str; 4]| v.map(String::from).to_vec();
    let one = |name: &str, col: char, v: [f64; 4]| Series {
        name: name.into(),
        categories: t(["ene", "feb", "mar & co", "abr"]),
        values: values(&v),
        refs: [Some(format!("Datos!${col}$1")), Some("Datos!$A$2:$A$5".into()), Some(format!("Datos!${col}$2:${col}$5"))],
        ..Default::default()
    };
    let mut g = Chart { title: Some("Año <1>".into()), legend: Some(Pos::Bottom), groups: vec![Group { series: vec![one("S1", 'B', [10., -4., 3., 9.]), one("S2", 'C', [1., 2., 3., 4.])], ..Default::default() }], ..Default::default() };
    set(&mut g, m);
    g
}
/// The values of the series that are seen, and their names.
fn seen(g: &Chart) -> Vec<(String, Vec<Option<f64>>)> {
    g.plain().series().filter(|s| !s.hollow).map(|s| (s.name.clone(), s.values.clone())).collect()
}

#[test]
fn all_go_and_come() {
    for k in 0..COUNT {
        let mut g = sample(nth(k, Some(3)));
        g.legend = Some(Pos::Top);
        let x = write(&g);
        let r = parsed(x.as_bytes());
        assert_eq!((index_of(r.modern.as_ref().unwrap()), &r.title, r.legend), (k, &g.title, Some(Pos::Top)), "{x}");
        assert_eq!(r.modern, g.modern);
        let (a, b) = (&r.groups[0].series[0], &g.groups[0].series[0]);
        assert_eq!((&a.name, &a.values, &a.refs[0], &a.refs[2]), (&b.name, &b.values, &b.refs[0], &b.refs[2]), "{x}");
        assert_eq!(a.categories.is_empty(), k == 2);
        assert_eq!(r.series().count(), if k == BOXES { 2 } else { 1 });
        // Nothing changes when nothing is changed.
        assert_eq!(edit::update(x.as_bytes(), &r, &Theme::default()).unwrap(), x.as_bytes());
        // It is always possible to draw it.
        assert!(r.plain().modern.is_none() && r.plain().series().count() > 0);
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    }
}
#[test]
fn a_waterfall_goes_on_from_the_one_before() {
    let mut g = sample(Modern::Waterfall { totals: vec![3], links: true });
    g.groups[0].series[0].values = values(&[10., -4., -9., 5.]);
    assert_eq!(steps(&g.groups[0].series[0], &[3]), [(0., 10.), (10., 6.), (6., -3.), (0., 5.)]);
    let names = |g: &Chart| g.plain().series().filter(|s| !s.unlisted).map(|s| s.name.clone()).collect::<Vec<_>>();
    let words = ["Aumento", "Disminución", "Total"].map(|w| crate::word(w).to_string());
    assert_eq!(names(&g), words);
    let v = seen(&g);
    assert_eq!(v[0].1, [Some(10.), None, None, None]);
    // The third one goes from over zero to under it.
    assert_eq!((v[1].1[1], v[1].1[2], v[2].1[2]), (Some(4.), Some(6.), Some(-3.)));
    assert_eq!(v[3].1[3], Some(5.));
    assert_eq!(g.plain().groups[0].links.len(), 4);
}
#[test]
fn intervals_of_a_histogram() {
    let v = values(&[1., 2., 2., 3., 5., 8., 13.]);
    let count = |b: Bins| {
        let (n, c) = b.count(&v);
        (n.join(" "), c.into_iter().map(|x| x.unwrap() as usize).collect::<Vec<_>>())
    };
    assert_eq!(count(Bins { width: Some(4.), ..Default::default() }), ("[1; 5] (5; 9] (9; 13]".into(), vec![5, 1, 1]));
    assert_eq!(count(Bins { width: Some(4.), left: true, ..Default::default() }), ("[1; 5) [5; 9) [9; 13]".into(), vec![4, 2, 1]));
    assert_eq!(count(Bins { count: Some(2), ..Default::default() }).1, [5, 2]);
    assert_eq!(count(Bins { width: Some(3.), under: Some(2.), over: Some(8.), ..Default::default() }), ("≤ 2 (2; 5] (5; 8] > 8".into(), vec![3, 2, 1, 1]));
    // All of them are always in one.
    for b in [Bins::default(), Bins { width: Some(1e-300), ..Default::default() }, Bins { width: Some(1e300), ..Default::default() }, Bins { count: Some(500), ..Default::default() }, Bins { under: Some(50.), over: Some(-1.), ..Default::default() }] {
        let c = b.count(&v).1;
        assert_eq!(c.iter().flatten().sum::<f64>(), 7., "{b:?}");
        assert!(c.len() <= 502);
    }
    assert!(Bins::default().count(&[]).0.is_empty() && Bins::default().count(&values(&[f64::MAX, f64::MIN])).0.is_empty());
    assert_eq!(Bins::default().count(&values(&[4., 4.])).1, [Some(2.)]);
}
#[test]
fn a_pareto_goes_from_the_greatest_to_the_least() {
    let mut g = sample(Modern::Pareto(None));
    let s = &mut g.groups[0].series[0];
    (s.categories, s.values) = (["a", "b", "a", "c"].map(String::from).to_vec(), values(&[1., 5., 2., 2.]));
    let p = g.plain();
    let all: Vec<_> = p.series().collect();
    assert_eq!((&all[0].categories[..], &all[0].values[..]), (&["b", "a", "c"].map(String::from)[..], &values(&[5., 3., 2.])[..]));
    assert_eq!(all[1].values, values(&[0.5, 0.8, 1.]));
    assert!(p.groups[1].secondary);
}
#[test]
fn five_numbers_of_a_box() {
    let v = vec![1., 2., 3., 4., 5., 6., 7., 50.];
    let b = five_numbers(v.clone(), false).unwrap();
    assert_eq!((b.quarter, b.half, b.three, b.low, b.high, b.mean, &b.far[..]), (2.25, 4.5, 6.75, 1., 7., 9.75, &[50.][..]));
    let b = five_numbers(v, true).unwrap();
    assert_eq!((b.quarter, b.half, b.three), (2.75, 4.5, 6.25));
    assert!(five_numbers(vec![], true).is_none());
    let b = five_numbers(vec![3.], false).unwrap();
    assert_eq!((b.low, b.half, b.high), (3., 3., 3.));
}
#[test]
fn a_tree_of_categories() {
    let t = |v: [&str; 4]| v.map(String::from).to_vec();
    let s = Series { categories: t(["a", "b", "c", "d"]), levels: vec![t(["X", "", "Y", ""])], values: values(&[1., 2., 7., -3.]), ..Default::default() };
    let v = tree(&s);
    let all: Vec<_> = v.iter().map(|b| (b.name.as_str(), b.size, b.inside.iter().map(|c| (c.name.as_str(), c.size)).collect::<Vec<_>>())).collect();
    // The greatest first, and what is not over zero has no room.
    assert_eq!(all, [("Y", 7., vec![("c", 7.)]), ("X", 3., vec![("b", 2.), ("a", 1.)])]);
}
#[test]
fn changes_leave_the_rest() {
    let mut g = sample(nth(0, Some(3)));
    g.groups[0].series[0].labels.value = true;
    let extra = "<cx:extLst><cx:ext uri=\"{X}\"><y xmlns=\"urn:y\"/></cx:ext></cx:extLst>";
    let x = write(&g)
        .replace("</cx:layoutPr>", &format!("{extra}</cx:layoutPr>"))
        .replace("formatCode=\"General\"", "formatCode=\"0.0 €\"")
        .replace("</cx:data>", "<cx:numDim type=\"colorVal\"><cx:f>Datos!$F$2:$F$5</cx:f></cx:numDim></cx:data><cx:externalData r:id=\"rId9\"/>")
        .replace("<cx:plotAreaRegion>", "<cx:plotAreaRegion><cx:plotSurface><cx:spPr><a:solidFill><a:srgbClr val=\"010203\"/></a:solidFill></cx:spPr></cx:plotSurface>");
    let old = parsed(x.as_bytes());
    let change = |f: &dyn Fn(&mut Chart)| {
        let mut n = old.clone();
        f(&mut n);
        let r = String::from_utf8(edit::update(x.as_bytes(), &n, &Theme::default()).unwrap()).unwrap();
        for k in [extra, "0.0 €", "colorVal", "rId9", "010203"] {
            assert!(r.contains(k), "{k}: {r}");
        }
        assert_eq!(parsed(r.as_bytes()), n, "{r}");
        r
    };
    change(&|g| g.title = Some("Otro\ntítulo".into()));
    change(&|g| g.modern = Some(Modern::Waterfall { totals: vec![0, 3], links: false }));
    change(&|g| g.groups[0].series[0].values[1] = Some(7.5));
    change(&|g| g.groups[0].series[0].categories[1] = "otra".into());
    change(&|g| g.groups[0].series[0].point_colors = vec![(1, 0x112233), (3, 0x445566)]);
    change(&|g| g.groups[0].series[0].color = Some(0x112233));
    change(&|g| g.groups[0].series[0].labels.value = false);
    change(&|g| (g.y.max, g.y.min) = (Some(20.), Some(-2.)));
    change(&|g| g.y.title = Some("Euros".into()));
    change(&|g| (g.y.grid, g.y.grid_color) = (false, None));
    change(&|g| g.legend = None);
    change(&|g| g.groups[0].gap = 120);
    // Another prefix, or none, for the same.
    let bare = x.replace("<cx:", "<").replace("</cx:", "</").replace("xmlns:cx=", "xmlns=");
    let mut n = parsed(bare.as_bytes());
    assert_eq!(n, old);
    (n.title, n.groups[0].series[0].values[0]) = (Some("Z".into()), None);
    let r = edit::update(bare.as_bytes(), &n, &Theme::default()).unwrap();
    assert_eq!(parsed(&r), n, "{}", String::from_utf8_lossy(&r));
    // To another of these kinds.
    let mut n = old.clone();
    set(&mut n, nth(5, Some(3)));
    assert_eq!(parsed(&edit::update(x.as_bytes(), &n, &Theme::default()).unwrap()).modern, Some(Modern::Treemap));
}
/// A file of a few KB does not ask for more: many series with the same data, caches that say to be
/// long, and long names.
#[test]
fn greedy_ones_have_limits() {
    let data = format!("<cx:data id=\"0\"><cx:strDim type=\"cat\">{}</cx:strDim><cx:numDim type=\"val\"><cx:lvl ptCount=\"100000\"><cx:pt idx=\"99999\">1</cx:pt></cx:lvl></cx:numDim></cx:data>", format!("<cx:lvl ptCount=\"100000\"><cx:pt idx=\"0\">{}</cx:pt><cx:pt idx=\"99999\">b</cx:pt></cx:lvl>", "g".repeat(200_000)).repeat(8));
    for kind in ["waterfall", "funnel", "clusteredColumn", "boxWhisker", "treemap", "sunburst"] {
        let series = format!("<cx:series layoutId=\"{kind}\"><cx:tx><cx:txData><cx:v>{}</cx:v></cx:txData></cx:tx><cx:dataLabels><cx:visibility seriesName=\"1\" categoryName=\"1\" value=\"1\"/></cx:dataLabels><cx:dataId val=\"0\"/></cx:series>", "n".repeat(2_000)).repeat(250);
        let x = format!("<cx:chartSpace xmlns:cx=\"{NAMESPACE}\"><cx:chartData>{data}</cx:chartData><cx:chart><cx:plotArea><cx:plotAreaRegion>{series}</cx:plotAreaRegion></cx:plotArea></cx:chart></cx:chartSpace>");
        let n = Node::read(x.as_bytes()).unwrap();
        let t = testdir::CpuTimer::start();
        let g = read(&n, &Theme::default());
        let places = g.series().map(|s| s.values.len() + s.categories.len() + s.levels.iter().map(Vec::len).sum::<usize>()).sum::<usize>();
        let bytes = g.series().flat_map(|s| s.categories.iter().chain(s.levels.iter().flatten())).map(String::len).sum::<usize>();
        assert!(places <= 800_000 && bytes <= 16 << 20, "{kind} {places} {bytes}");
        let p = g.plain();
        assert!(p.series().count() < 1_000, "{kind}");
        assert!(t.elapsed().as_millis() < 1_500, "{kind} {:?}", t.elapsed());
    }
}

/// Any of them without a single series is drawn and written, if only as nothing.
/// The ends of the whiskers are among the values, for whoever does not count the error bars.
#[test]
fn room_for_the_whiskers() {
    let mut g = sample(nth(BOXES, Some(3)));
    g.groups[0].series = vec![Series { values: values(&[5., 6.5, 7., 3., 8., 9., 4.5, 6., 6.2, 7.7, 5.5, 2., 10., 6.8]), ..Default::default() }];
    let lines = &g.plain().groups[1];
    for end in [2., 10.] {
        assert!(lines.series.iter().any(|s| s.hollow && !s.line && s.unlisted && s.values == [Some(end)]), "{end}");
    }
}
/// What is not seen, and only holds the rest, does not take the first colour.
#[test]
fn the_first_one_has_the_first_colour() {
    for k in 0..COUNT {
        for two in [false, true] {
            let mut g = sample(nth(k, Some(3)));
            if !two {
                g.groups[0].series.truncate(1);
            }
            let p = g.plain();
            let (i, s) = p.series().enumerate().find(|x| !x.1.hollow).unwrap();
            assert_eq!(s.point_color(0).or(s.color).unwrap_or_else(|| p.palette(i)), g.palette(0), "{k} {two}");
        }
    }
    // One that was chosen stays.
    let mut g = sample(Modern::Funnel);
    g.groups[0].series[0].color = Some(0x123456);
    assert!(g.plain().series().any(|s| !s.hollow && s.color == Some(0x123456)));
}
#[test]
fn without_series() {
    for k in 0..COUNT {
        for groups in [vec![], vec![Group::default()]] {
            let g = Chart { modern: Some(nth(k, None)), groups, ..Default::default() };
            assert!(g.plain().modern.is_none());
            write(&g);
        }
    }
}
#[test]
fn labels_keep_what_is_not_touched() {
    let mut g = sample(nth(0, Some(3)));
    let red = Font { color: Some(0xFF_0000), bold: Some(true), ..Default::default() };
    let s = &mut g.groups[0].series[0];
    s.labels = Labels { value: true, pos: Some(LabelPos::Top), format: Some("0.0".into()), separator: Some("; ".into()), font: red.clone(), ..Default::default() };
    s.point_labels = vec![(1, Some(Labels { category: true, pos: Some(LabelPos::Center), ..Default::default() })), (2, None)];
    let x = write(&g);
    let r = parsed(x.as_bytes());
    let (a, b) = (&r.groups[0].series[0], &g.groups[0].series[0]);
    assert_eq!((a.labels.pos, &a.labels.format, &a.labels.separator, a.labels.font.color, a.labels.font.bold), (b.labels.pos, &b.labels.format, &b.labels.separator, Some(0xFF_0000), Some(true)), "{x}");
    assert_eq!((a.point_labels.len(), a.point_labels[1].1.is_none(), a.point_labels[0].1.as_ref().map(|l| (l.category, l.value, l.pos))), (2, true, Some((true, false, Some(LabelPos::Center)))), "{x}");
    // Something that we do not know, and a change of the names alone.
    let x = x.replacen("<cx:visibility", "<cx:spPr><a:noFill/></cx:spPr><cx:visibility", 1);
    let r = parsed(x.as_bytes());
    let mut n = r.clone();
    n.groups[0].series[0].labels.category = true;
    let y = String::from_utf8(edit::update(x.as_bytes(), &n, &Theme::default()).unwrap()).unwrap();
    // Written the same way.
    let same = |x: String| String::from_utf8(crate::tree::Tree::read(x.as_bytes()).unwrap().write()).unwrap();
    assert_eq!(same(y), same(x.replacen("categoryName=\"0\"", "categoryName=\"1\"", 1)));
    // One of the points alone.
    n = r.clone();
    n.groups[0].series[0].point_labels.remove(1);
    let y = String::from_utf8(edit::update(x.as_bytes(), &n, &Theme::default()).unwrap()).unwrap();
    assert_eq!(same(y), same(x.replacen("<cx:dataLabelHidden idx=\"2\"/>", "", 1)));
}
#[test]
fn a_new_part_has_the_looks() {
    let mut g = sample(nth(0, Some(3)));
    g.area.fill = AxisLine::Color(0x11_2233);
    g.wall.fill = AxisLine::Color(0x44_5566);
    g.legend_font.color = Some(0x77_8899);
    let r = parsed(write(&g).as_bytes());
    assert_eq!((&r.area.fill, &r.wall.fill, r.legend_font.color), (&g.area.fill, &g.wall.fill, g.legend_font.color));
}
/// Only what the others add up to is a total: the last month of a year is one more step.
#[test]
fn a_waterfall_ends_in_a_total_if_it_adds_up() {
    let of = |v: &[f64]| closing(&v.iter().copied().map(Some).collect::<Vec<_>>());
    assert_eq!([of(&[100., -30., 45., 115.]), of(&[0.1, 0.2, 0.3]), of(&[100., -30., 45., 15.])], [Some(3), Some(2), None]);
    // Two equal ones are two steps, and nothing is not a total.
    assert_eq!([of(&[5., 5.]), of(&[5., 0., 5.]), of(&[]), closing(&[Some(1.), Some(2.), None])], [None; 4]);
}
