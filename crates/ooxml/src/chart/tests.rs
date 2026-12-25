//! Reading, writing and changing charts.
use super::*;
use crate::xml::Node;

#[test]
fn bars() {
    let x = r#"<c:chartSpace><c:chart><c:title><c:tx><c:rich><a:p><a:r><a:t>Gastos</a:t></a:r></a:p></c:rich></c:tx></c:title>
    <c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="stacked"/><c:ser><c:tx><c:strRef><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>Luz</c:v></c:pt></c:strCache></c:strRef></c:tx>
    <c:spPr><a:solidFill><a:schemeClr val="accent2"/></a:solidFill></c:spPr>
    <c:cat><c:strRef><c:strCache><c:ptCount val="2"/><c:pt idx="0"><c:v>Ene</c:v></c:pt><c:pt idx="1"><c:v>Feb</c:v></c:pt></c:strCache></c:strRef></c:cat>
    <c:val><c:numRef><c:numCache><c:formatCode>0.0</c:formatCode><c:ptCount val="2"/><c:pt idx="1"><c:v>4.5</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser></c:barChart>
    <c:valAx><c:scaling><c:max val="10"/></c:scaling></c:valAx></c:plotArea><c:legend><c:legendPos val="b"/></c:legend></c:chart></c:chartSpace>"#;
    let g = read(&Node::read(x.as_bytes()).unwrap(), &Theme::default());
    assert_eq!(g.title.as_deref(), Some("Gastos"));
    assert_eq!((g.legend, g.y.max), (Some(Pos::Bottom), Some(10.)));
    let gr = &g.groups[0];
    assert_eq!((gr.kind, gr.grouping), (Kind::Bars { horizontal: false }, Grouping::Yes));
    let s = &gr.series[0];
    assert_eq!((s.name.as_str(), s.color), ("Luz", Some(0xED7D31)));
    assert_eq!((&s.categories[..], &s.values[..]), (&["Ene".to_string(), "Feb".into()][..], &[None, Some(4.5)][..]));
}

fn sample(kind: Kind) -> Chart {
    let xy = kind.is_xy();
    let s = |i: usize| Series {
        name: format!("S{i} & <co>"),
        color: Some(0x102030 + i as u32),
        categories: if xy { vec![] } else { ["ene", "feb", "mar"].map(String::from).to_vec() },
        xs: if xy { vec![1., 2.5, 4.] } else { vec![] },
        values: vec![Some(3. + i as f64), None, Some(-1.5)],
        sizes: if kind == Kind::Bubbles { vec![1., 2., 3.] } else { vec![] },
        line: true,
        refs: [Some(format!("Sheet1!${}$1", [ 'B', 'C', 'D', 'E'][i])), Some("Sheet1!$A$2:$A$4".into()), Some(format!("'Año 1'!${}$2:$B$4", ['B', 'C', 'D', 'E'][i]))],
        size_ref: (kind == Kind::Bubbles).then(|| "Sheet1!$F$2:$F$4".into()),
        ..Default::default()
    };
    Chart { groups: vec![Group { kind, series: (0..if kind == Kind::Stock { 3 } else { 2 }).map(s).collect(), vary: kind.is_round(), markers: kind == Kind::Dispersion, ..Default::default() }], y: Axis { grid: !kind.is_round(), ..Default::default() }, ..Default::default() }
}
const KINDS: [Kind; 11] = [Kind::Bars { horizontal: false }, Kind::Bars { horizontal: true }, Kind::Lines, Kind::Area, Kind::Circular { stub: false }, Kind::Circular { stub: true }, Kind::Dispersion, Kind::Bubbles, Kind::Radar { filled: false }, Kind::Radar { filled: true }, Kind::Stock];

fn parsed(b: &[u8]) -> Chart {
    read(&Node::read(b).unwrap(), &Theme::default())
}
/// What does not depend on how it was made: series numbers and what the file spells out.
fn plain(g: &Chart) -> Chart {
    let mut g = g.clone();
    g.colors = vec![];
    for q in &mut g.groups {
        let (kind, markers) = (q.kind, q.markers);
        g.x.reversed &= !matches!(kind, Kind::Radar { .. });
        for s in &mut q.series {
            s.origin = None;
            if kind.is_round() {
                s.point_colors.clear();
                s.color = None;
            }
            // What the group does, said or not.
            if s.marker == Some(Marker { symbol: Symbol::None, ..Default::default() }) && !markers {
                s.marker = None;
            }
            // Neither line nor marks: there is nowhere to keep the colour.
            if !s.line && s.marker.is_none() && !markers {
                s.color = None;
            }
            if s.marker == Some(Marker::default()) && markers {
                s.marker = None;
            }
            s.width = s.width.or(kind.is_line().then_some(2.25));
        }
        if q.grouping != Grouping::No && matches!(kind, Kind::Bars { .. }) {
            q.overlap = 100;
        }
    }
    for a in [&mut g.x, &mut g.y, &mut g.y2] {
        a.format = a.format.take().or(Some("General".into()));
        a.grid_color = None;
    }
    g
}
#[track_caller]
fn same(a: &Chart, b: &Chart) {
    let (a, b) = (format!("{:#?}", plain(a)), format!("{:#?}", plain(b)));
    if let Some((i, (x, y))) = a.lines().zip(b.lines()).enumerate().find(|(_, (x, y))| x != y) {
        let near: Vec<&str> = a.lines().skip(i.saturating_sub(6)).take(6).collect();
        panic!("{x} / {y}, after {}", near.join("\n"));
    }
    assert_eq!(a.len(), b.len());
}
/// All that can be asked of that kind.
fn full(kind: Kind) -> Chart {
    let mut g = sample(kind);
    g.title = Some("Uno\nDos & <tres>".into());
    g.legend = Some(Pos::Left);
    (g.blanks, g.hidden_cells) = (Blanks::Span, true);
    g.font = Font { size: Some(9.), color: Some(0x112233), ..Default::default() };
    g.area = Look { fill: AxisLine::None, line: AxisLine::Color(0x123456) };
    g.wall = Look { fill: AxisLine::Color(0xFFFFCC), line: AxisLine::None };
    g.groups[0].series[1].unlisted = !kind.is_round();
    let font = |i: u32| Font { name: Some(format!("F{i} & Co")), size: Some(10.5 + i as f32), bold: Some(i % 2 == 0), italic: Some(true), color: Some(i) };
    (g.title_font, g.legend_font) = (font(1), font(2));
    let q = &mut g.groups[0];
    if kind.stacks() {
        q.grouping = Grouping::Pct;
    }
    if matches!(kind, Kind::Bars { .. }) {
        q.gap = 40;
    }
    if kind.is_round() {
        (q.angle, q.counterclockwise) = (90., true);
        (q.series[0].explosion, q.series[0].point_explosion) = (5, vec![(2, 30)]);
    } else {
        g.x = Axis { title: Some("X".into()), title_font: font(3), font: font(4), turn: Some(45.), reversed: true, format: Some("0.0".into()), grid: true, ticks: Ticks::Low, cross: Some(-1.), marks: Marks::Out, line: AxisLine::Color(0x778899), ..Default::default() };
        g.y = Axis { title: Some("Y".into()), title_font: Font { bold: Some(false), ..Default::default() }, font: font(5), turn: Some(0.), min: Some(-2.), max: Some(100.), step: Some(20.), log: Some(10.), format: Some("0%".into()), grid: true, minor_grid: true, minor_step: Some(5.), marks: Marks::In, minor_marks: Marks::Cross, line: AxisLine::None, units: Some(Units { by: 1e6, shown: true, text: Some("M€".into()) }), ..Default::default() };
    }
    if kind == (Kind::Circular { stub: true }) {
        (q.hole, q.inwards) = (70, true);
    }
    q.candles = matches!(kind, Kind::Stock | Kind::Lines);
    (q.drops, q.spans) = (matches!(kind, Kind::Lines | Kind::Area), kind == Kind::Lines);
    q.step = if kind == Kind::Lines { Step::CenterX } else { Step::No };
    if matches!(kind, Kind::Bars { .. } | Kind::Lines | Kind::Area) {
        g.table = Some(DataTable { vertical: false, font: font(8), ..Default::default() });
        for s in &mut q.series {
            s.levels = vec![vec!["T1".into(), String::new(), "T2".into()]];
        }
    }
    let s = &mut q.series[1];
    s.labels = Labels { value: true, percent: kind.is_round(), category: true, series: true, key: true, cells: !kind.is_round(), text: vec![], pos: matches!(kind, Kind::Bars { .. } | Kind::Lines).then_some(LabelPos::Center), format: Some("0.00".into()), separator: Some("; ".into()), font: font(6) };
    s.point_labels = vec![(0, None), (2, Some(Labels { value: true, font: font(7), text: vec![Bit::Text("Por <mí>\nsolo ".into()), Bit::Value, Bit::Text(" y ".into()), Bit::Cell], ..Default::default() }))];
    if !kind.is_round() {
        (s.label_cells, s.label_ref) = (vec!["a & b".into(), String::new(), "c".into()], Some("Sheet1!$H$2:$H$4".into()));
    }
    if kind.is_line() {
        (s.dashed, s.width) = (true, Some(1.));
    }
    if write::has_marks(kind) {
        s.marker = Some(Marker { symbol: Symbol::Diamond, size: Some(9.), color: Some(0x445566) });
    }
    if write::has_smooth(kind) {
        s.smooth = true;
    }
    if !kind.is_round() {
        s.point_colors = vec![(1, 0xABCDEF)];
    }
    if write::has_trends(kind) {
        s.trends = vec![Trend { name: Some("T".into()), forward: 2., backward: 0.5, intercept: Some(1.), equation: true, r2: true, color: Some(0xFF), ..Trend::new(TrendKind::Poly(3)) }, Trend::new(TrendKind::Moving(3)), Trend { name: Some("M & m".into()), color: Some(0xAA), ..Trend::new(TrendKind::Mean) }];
        s.errors = vec![ErrorBars { horizontal: false, plus: true, minus: false, cap: false, size: ErrorSize::Percent(5.), color: Some(0x595959) }];
        if kind.is_xy() {
            s.errors.push(ErrorBars { horizontal: true, plus: true, minus: true, cap: true, size: ErrorSize::Custom(vec![Some(1.), None], vec![Some(2.)]), color: Some(1) });
        }
    }
    g
}

#[test]
fn all_that_is_written_is_read() {
    for kind in KINDS {
        for g in [sample(kind), full(kind)] {
            let b = write::write(&g, Some("rId1"));
            let t = crate::tree::Tree::read(b.as_bytes()).unwrap();
            assert_eq!(t.root.child("externalData").and_then(|e| e.attr("id")).as_deref(), Some("rId1"));
            same(&parsed(b.as_bytes()), &g);
        }
    }
}
#[test]
fn any_change_ends_as_asked() {
    // Every pair of kinds, plain and with everything.
    for a in KINDS {
        for (from, whole) in [(sample(a), false), (full(a), true)] {
            let part = write::write(&from, None).into_bytes();
            let old = parsed(&part);
            assert_eq!(edit::update(&part, &old, &Theme::default()).unwrap(), part);
            for b in KINDS {
                let mut new = if whole { full(b) } else { sample(b) };
                for (s, o) in new.series_mut().zip(old.series()) {
                    s.origin = o.origin;
                }
                let r = edit::update(&part, &new, &Theme::default()).unwrap();
                same(&parsed(&r), &new);
                // Back again, from the result.
                let mut back = from.clone();
                back.series_mut().enumerate().for_each(|(i, s)| s.origin = Some(i).filter(|i| *i < new.series().count()));
                same(&parsed(&edit::update(&r, &back, &Theme::default()).unwrap()), &back);
            }
        }
    }
}
#[test]
fn a_change_keeps_what_is_not_understood() {
    let g = full(Kind::Bars { horizontal: false });
    let x = write::write(&g, Some("rId1")).replace("<c:roundedCorners val=\"0\"/>", "<c:roundedCorners val=\"1\"/><c:style val=\"7\"/>").replace("<c:invertIfNegative val=\"0\"/>", "<c:invertIfNegative val=\"1\"/>").replace("<c:layout/>", "<c:layout><c:mine/></c:layout>").replacen("<a:rPr lang=\"en-US\" sz=\"1150\" b=\"0\" i=\"1\">", "<a:rPr lang=\"en-US\" b=\"1\" sz=\"3000\" u=\"sng\">", 1);
    let mut n = parsed(x.as_bytes());
    n.title = Some("Otro".into());
    n.groups[0].series[0].color = Some(0xFF0000);
    n.groups[0].series[1].values = vec![Some(8.)];
    n.y.max = None;
    (n.legend, n.legend_font) = (None, Font::default());
    // Without a legend, nothing is left out of it.
    n.groups[0].series[1].unlisted = false;
    let r = String::from_utf8(edit::update(x.as_bytes(), &n, &Theme::default()).unwrap()).unwrap();
    same(&parsed(r.as_bytes()), &n);
    for k in ["<c:style val=\"7\"/>", "<c:mine/>", "b=\"1\" sz=\"3000\" u=\"sng\">", "<c:externalData r:id=\"rId1\">"] {
        assert!(r.contains(k), "{k}\n{r}");
    }
    assert_eq!(r.matches("<c:invertIfNegative val=\"1\"/>").count(), 2);
    // With other prefixes.
    let other = x.replace("c:", "").replace("xmlns:c=", "xmlns=").replace("xmlnsxmlns", "xmlns");
    let mut n = parsed(other.as_bytes());
    n.groups[0].series[0].labels.value = true;
    n.groups[0].kind = Kind::Lines;
    n.x.title = Some("eje".into());
    let r = String::from_utf8(edit::update(other.as_bytes(), &n, &Theme::default()).unwrap()).unwrap();
    assert!(!r.contains("<c:") && r.contains("<lineChart>"), "{r}");
    assert_eq!(parsed(r.as_bytes()).groups[0].kind, Kind::Lines);
}
#[test]
fn second_axis_and_mixed_kinds() {
    let g = sample(Kind::Bars { horizontal: false });
    let part = write::write(&g, None).into_bytes();
    let mut n = parsed(&part);
    let s = n.groups[0].series.pop().unwrap();
    n.groups.push(Group { kind: Kind::Lines, secondary: true, series: vec![s], ..Default::default() });
    n.y2 = Axis { title: Some("Otra".into()), max: Some(9.), at_end: true, ..Default::default() };
    let r = edit::update(&part, &n, &Theme::default()).unwrap();
    let m = parsed(&r);
    same(&m, &n);
    assert_eq!(String::from_utf8_lossy(&r).matches("Ax>").count(), 8);
    let mut n = m.clone();
    n.y2.log = Some(2.);
    let r = edit::update(&r, &n, &Theme::default()).unwrap();
    same(&parsed(&r), &n);
    // And without it.
    let q = n.groups.pop().unwrap();
    n.groups[0].series.extend(q.series);
    n.y2 = Axis::default();
    let r = edit::update(&r, &n, &Theme::default()).unwrap();
    let mut m = parsed(&r);
    assert_eq!((m.groups.len(), String::from_utf8_lossy(&r).matches("Ax>").count()), (1, 4));
    m.groups[0].series.remove(0);
    assert_eq!(parsed(&edit::update(&r, &m, &Theme::default()).unwrap()).groups[0].series.len(), 1);
}
#[test]
fn table_there_and_back() {
    for kind in KINDS {
        let mut g = sample(kind);
        let t = data::table(&g);
        assert_eq!(t.rows.len(), 4);
        data::apply(&mut g, &t, "Hoja 'x'");
        assert_eq!(data::table(&g), t);
        let first = if kind.is_xy() { 1 } else { 0 };
        assert_eq!(t.columns.len(), [1 + g.series().count(), 5][(kind == Kind::Bubbles) as usize], "{kind:?} {first}");
        assert_eq!(g.groups[0].series[0].refs[2].as_deref(), Some("'Hoja ''x'''!$B$2:$B$4"));
    }
    // One column less, and one more.
    let mut g = sample(Kind::Bars { horizontal: false });
    let mut t = data::table(&g);
    t.columns.remove(1);
    t.columns.push(data::Column::Values(2));
    t.rows.iter_mut().enumerate().for_each(|(i, r)| {
        r.remove(1);
        r.push(if i == 0 { data::Value::Text("Nueva".into()) } else { data::Value::Number(i as f64) });
    });
    data::apply(&mut g, &t, data::SHEET);
    let names: Vec<_> = g.series().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["S1 & <co>", "Nueva"]);
    assert_eq!(g.groups[0].series[1].values, [Some(1.), Some(2.), Some(3.)]);
    let u = data::transposed(&t).unwrap();
    assert_eq!((u.columns.len(), u.rows.len()), (4, 3));
    assert_eq!(data::transposed(&u).unwrap().rows, t.rows);
    let b = data::book(&t.rows).unwrap();
    assert!(crate::Package::from_bytes(b).unwrap().exists("xl/worksheets/sheet1.xml"));
}
/// The legend names what it leaves out by its position: it moves with its series, and the letters
/// of the others and what is said of the trend lines stay.
#[test]
fn series_out_of_the_legend() {
    let mut g = sample(Kind::Bars { horizontal: false });
    g.legend = Some(Pos::Right);
    let third = g.groups[0].series[0].clone();
    g.groups[0].series.push(third);
    g.groups[0].series[1].unlisted = true;
    let part = write::write(&g, None);
    let trend = "<c:legendEntry><c:idx val=\"3\"/><c:delete val=\"1\"/></c:legendEntry>";
    let letters = "<c:legendEntry><c:idx val=\"2\"/><c:txPr><a:bodyPr/><a:p/></c:txPr></c:legendEntry>";
    let part = part.replacen("<c:overlay val=\"0\"/>", &format!("{letters}{trend}<c:overlay val=\"0\"/>"), 1);
    let g = parsed(part.as_bytes());
    assert_eq!(g.series().map(|s| s.unlisted).collect::<Vec<_>>(), [false, true, false]);
    let change = |f: &dyn Fn(&mut Chart)| {
        let mut n = g.clone();
        f(&mut n);
        let b = edit::update(part.as_bytes(), &n, &Theme::default()).unwrap();
        let s = String::from_utf8(b.clone()).unwrap();
        let ids: Vec<String> = s.split("<c:legendEntry>").skip(1).map(|x| x.split('"').nth(1).unwrap().to_string()).collect();
        (parsed(&b).series().map(|s| s.unlisted).collect::<Vec<_>>(), ids.join(" "), s.contains("<c:txPr><a:bodyPr/><a:p/></c:txPr>"))
    };
    // Without the first one, all of them are one before.
    assert_eq!(change(&|n| drop(n.groups[0].series.remove(0))), (vec![true, false], "0 1 2".into(), true));
    assert_eq!(change(&|n| n.groups[0].series.swap(0, 1)), (vec![true, false, false], "0 2 3".into(), true));
    assert_eq!(change(&|n| n.groups[0].series[1].unlisted = false), (vec![false; 3], "2 3".into(), true));
    assert_eq!(change(&|n| n.groups[0].series[0].unlisted = true), (vec![true, true, false], "0 1 2 3".into(), true));
    // As slices, the numbers would be of other things.
    assert_eq!(change(&|n| n.groups[0].kind = Kind::Circular { stub: false }).1, "");
}
#[test]
fn hostile_parts() {
    let many: String = (0..2_000).map(|i| format!("<c:ser><c:idx val=\"{i}\"/><c:val><c:numLit><c:ptCount val=\"4000000000\"/><c:pt idx=\"99999\"><c:v>1e999</c:v></c:pt></c:numLit></c:val><c:dPt><c:idx val=\"4000000000\"/><c:explosion val=\"9\"/></c:dPt></c:ser>")).collect();
    let x = format!("<c:chartSpace><c:chart><c:plotArea><c:barChart>{many}<c:gapWidth val=\"-9e99\"/><c:overlap val=\"nan\"/></c:barChart><c:valAx><c:scaling><c:logBase val=\"0\"/><c:min val=\"inf\"/></c:scaling><c:majorUnit val=\"-1\"/></c:valAx></c:plotArea></c:chart></c:chartSpace>");
    let mut g = parsed(x.as_bytes());
    assert!(g.series().count() <= MAX_SERIES && g.series().map(|s| s.values.len()).sum::<usize>() <= MAX_ALL);
    assert_eq!((g.y.min, g.y.step, g.groups[0].gap), (None, None, 0));
    g.y.min = Some(3.);
    g.groups[0].series.truncate(2);
    let r = edit::update(x.as_bytes(), &g, &Theme::default()).unwrap();
    assert_eq!(parsed(&r).y.min, Some(3.));
    for x in ["<x/>", "<c:chartSpace/>", "<c:chartSpace><c:chart/></c:chartSpace>", "<c:chartSpace><c:chart><c:plotArea><c:pieChart/></c:plotArea></c:chart></c:chartSpace>"] {
        let g = parsed(x.as_bytes());
        let _ = edit::update(x.as_bytes(), &Chart { title: Some("a".into()), groups: full(Kind::Lines).groups, ..g }, &Theme::default());
    }
}
#[test]
fn from_any_kind_to_any_other() {
    let theme = Theme::default();
    for a in 0..preset::COUNT {
        let g = preset::sample(a, &["A", "B", "C"], &["1", "2", "3", "4"], &theme);
        assert_eq!(preset::kind_of(&g), a);
        let part = write::write(&g, None).into_bytes();
        let old = parsed(&part);
        same(&old, &{
            let mut g = g.clone();
            write::fill_colors(&mut g);
            g
        });
        for b in 0..preset::COUNT {
            let mut n = old.clone();
            preset::set_kind(&mut n, b);
            assert!(n.series().count() > 0 && n.series().all(|s| s.values.len() == 4), "{a} {b}");
            let r = parsed(&edit::update(&part, &n, &theme).unwrap());
            let few = n.series().count() < 3;
            let kind = match b {
                preset::COMBINED if n.groups.len() == 1 => preset::COLUMNS,
                // Office does not admit it.
                preset::STOCK if few => preset::LINES,
                b => b,
            };
            assert_eq!(preset::kind_of(&r), kind, "{a} {b}");
            assert!(r.series().zip(n.series()).all(|(x, y)| x.values == y.values && x.refs == y.refs && x.xs == y.xs && x.categories == y.categories && x.sizes == y.sizes), "{a} {b}");
        }
    }
    let mut g = preset::sample(0, &["A", "B", "C"], &["1", "2", "3", "4"], &theme);
    for k in [0, 0, 0, 7] {
        preset::set_secondary(&mut g, k, true);
    }
    let names = |g: &Chart| g.groups.iter().map(|q| (q.secondary, q.series.iter().map(|s| s.name.clone()).collect::<String>())).collect::<Vec<_>>();
    assert_eq!(names(&g), [(false, "C".into()), (true, "AB".into())]);
    let m = parsed(write::write(&g, None).as_bytes());
    assert_eq!(names(&m), names(&g));
    preset::set_secondary(&mut g, 1, false);
    preset::set_secondary(&mut g, 2, false);
    assert_eq!(names(&g), [(false, "CAB".into())]);
}

/// Office 2007 and the programs that imitate it write neither `smooth` nor `roundedCorners`.
#[test]
fn lines_that_do_not_say_it_are_smooth() {
    for (rounded, smooth, expected) in [("<c:roundedCorners val=\"0\"/>", "", true), ("", "", false), ("<c:roundedCorners val=\"0\"/>", "<c:smooth val=\"0\"/>", false), ("", "<c:smooth val=\"1\"/>", true)] {
        let x = format!("<c:chartSpace>{rounded}<c:chart><c:plotArea><c:lineChart><c:ser><c:val><c:numLit><c:pt idx=\"0\"><c:v>1</c:v></c:pt></c:numLit></c:val>{smooth}</c:ser></c:lineChart></c:plotArea></c:chart></c:chartSpace>");
        assert_eq!(parsed(x.as_bytes()).groups[0].series[0].smooth, expected, "{rounded} {smooth}");
    }
}

/// Only what changes of the letters is written, in every piece of the text.
#[test]
fn letters_keep_what_they_had() {
    let mut theme = Theme::default();
    theme.minor = "Menor".into();
    let around = "<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><c:chart><c:title><c:tx><c:rich><a:bodyPr rot=\"5\"/><a:p><a:pPr algn=\"l\"><a:defRPr sz=\"2000\" b=\"1\"/></a:pPr><a:r><a:rPr u=\"sng\"><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/><a:ea typeface=\"E\"/></a:rPr><a:t>Uno</a:t></a:r><a:r><a:rPr i=\"1\" b=\"0\"/><a:t>dos</a:t></a:r></a:p></c:rich></c:tx></c:title><c:plotArea><c:barChart><c:ser><c:dLbls><c:dLbl><c:idx val=\"0\"/><c:layout><c:mine/></c:layout><c:showVal val=\"1\"/></c:dLbl><c:spPr/><c:txPr><a:bodyPr rot=\"9\"/><a:p><a:pPr><a:defRPr sz=\"900\"/></a:pPr></a:p></c:txPr><c:showVal val=\"1\"/><c:showLeaderLines val=\"1\"/></c:dLbls><c:val><c:numLit><c:pt idx=\"0\"><c:v>1</c:v></c:pt></c:numLit></c:val></c:ser><c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart><c:catAx><c:axId val=\"1\"/><c:crossAx val=\"2\"/></c:catAx><c:valAx><c:axId val=\"2\"/><c:crossAx val=\"1\"/></c:valAx></c:plotArea><c:legend><c:legendPos val=\"r\"/><c:legendEntry><c:idx val=\"1\"/><c:delete val=\"1\"/></c:legendEntry></c:legend></c:chart></c:chartSpace>";
    let of = |b: &[u8]| read(&Node::read(b).unwrap(), &theme);
    let mut g = of(around.as_bytes());
    assert_eq!(g.title_font, Font { name: Some("Menor".into()), size: Some(20.), bold: Some(true), italic: None, color: Some(0xFF0000) });
    assert_eq!(g.groups[0].series[0].labels.font.size, Some(9.));
    g.title_font.size = Some(14.);
    g.title_font.color = None;
    g.legend_font.italic = Some(true);
    g.x.font.name = Some("Otra".into());
    g.groups[0].series[0].labels.font.bold = Some(true);
    g.font.size = Some(11.);
    (g.x.turn, g.y.turn) = (Some(-30.), Some(90.));
    let r = String::from_utf8(edit::update(around.as_bytes(), &g, &theme).unwrap()).unwrap();
    assert_eq!(of(r.as_bytes()), g, "{r}");
    for k in ["<a:bodyPr rot=\"5\"/>", "algn=\"l\"", "u=\"sng\"", "<a:latin typeface=\"+mn-lt\"/><a:ea typeface=\"E\"/>", "i=\"1\" b=\"0\"", "<c:mine/>", "<a:bodyPr rot=\"9\"/>", "<c:showLeaderLines val=\"1\"/>", "<c:legendEntry>", "<c:crossAx val=\"2\"/></c:catAx>"] {
        assert!(r.contains(k), "{k}\n{r}");
    }
    assert!(!r.contains("sz=\"2000\"") && !r.contains("FF0000"));
    // And back to saying nothing.
    g.title_font = Font::default();
    g.x.font = Font::default();
    g.x.turn = None;
    let r = edit::update(r.as_bytes(), &g, &theme).unwrap();
    assert_eq!(of(&r), g);
}

/// Changing one thing of an error bar or of the line of an axis leaves the rest of it.
#[test]
fn error_bars_from_cells_and_lines_with_a_style_keep_the_rest() {
    let x = r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><c:chart><c:plotArea><c:lineChart><c:grouping val="standard"/><c:ser><c:idx val="0"/><c:order val="0"/>
    <c:errBars><c:errDir val="y"/><c:errBarType val="both"/><c:errValType val="cust"/><c:noEndCap val="0"/><c:plus><c:numRef><c:f>S!$C$1:$C$2</c:f></c:numRef></c:plus><c:minus><c:numRef><c:f>S!$D$1:$D$2</c:f><c:numCache><c:ptCount val="2"/><c:pt idx="0"><c:v>1</c:v></c:pt></c:numCache></c:numRef></c:minus><c:spPr><a:ln w="31750"><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill><a:prstDash val="dash"/></a:ln></c:spPr></c:errBars>
    <c:val><c:numRef><c:f>S!$B$1:$B$2</c:f><c:numCache><c:ptCount val="2"/><c:pt idx="0"><c:v>3</c:v></c:pt><c:pt idx="1"><c:v>4</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser><c:axId val="1"/><c:axId val="2"/></c:lineChart>
    <c:catAx><c:axId val="1"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:axPos val="l"/><c:spPr><a:ln w="38100" cap="rnd"><a:solidFill><a:srgbClr val="00FF00"/></a:solidFill><a:prstDash val="dash"/><a:headEnd type="oval"/><a:tailEnd type="triangle"/></a:ln></c:spPr><c:crossAx val="1"/></c:valAx></c:plotArea></c:chart></c:chartSpace>"#;
    let old = parsed(x.as_bytes());
    let change = |f: &dyn Fn(&mut Chart)| {
        let mut n = old.clone();
        f(&mut n);
        let r = edit::update(x.as_bytes(), &n, &Theme::default()).unwrap();
        (String::from_utf8(r.clone()).unwrap(), parsed(&r), n)
    };
    for k in 0..3 {
        let (r, back, n) = change(&|g| {
            let e = &mut g.groups[0].series[0].errors[0];
            match k {
                0 => e.color = Some(0xFF),
                1 => (e.plus, e.minus) = (true, false),
                _ => e.cap = false,
            }
        });
        for t in ["<c:f>S!$C$1:$C$2</c:f>", "<c:f>S!$D$1:$D$2</c:f>", "w=\"31750\"", "<a:prstDash val=\"dash\"/>"] {
            assert!(r.contains(t), "{k}: {t}: {r}");
        }
        assert_eq!(back.groups[0].series[0].errors, n.groups[0].series[0].errors, "{k}");
    }
    let ends = ["<a:prstDash val=\"dash\"/>", "<a:headEnd type=\"oval\"/>", "<a:tailEnd type=\"triangle\"/>", "w=\"38100\""];
    for line in [AxisLine::Color(0x123456), AxisLine::None, AxisLine::Automatic] {
        let (r, back, _) = change(&|g| g.y.line = line);
        assert!(ends.iter().all(|t| r.contains(t)), "{line:?}: {r}");
        assert_eq!(back.y.line, line);
    }
}

/// A line chart that starts on the axis goes on so after changing something else, and another does not begin to.
#[test]
fn lines_from_the_axis_stay_there() {
    for (said, there) in [("midCat", true), ("between", false)] {
        let x = write::write(&sample(Kind::Lines), None).replace("<c:crossBetween val=\"between\"/>", &format!("<c:crossBetween val=\"{said}\"/>"));
        let old = parsed(x.as_bytes());
        assert_eq!(old.from_the_axis(), there);
        assert!(write::write(&old, None).contains(&format!("<c:crossBetween val=\"{said}\"/>")));
        let new = Chart { title: Some("Otro".into()), ..old };
        assert_eq!(parsed(&edit::update(x.as_bytes(), &new, &Theme::default()).unwrap()).from_the_axis(), there);
    }
}
/// What LibreOffice leaves in an XLSX: ribbons with a black hairline, and stock charts that say
/// nothing of the lines that it does not draw.
#[test]
fn ribbons_and_stock_charts_of_libreoffice() {
    let ser = |sp: &str| format!("<c:ser><c:idx val=\"0\"/><c:order val=\"0\"/>{sp}<c:val><c:numRef><c:numCache><c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>4</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser>");
    let chart = |kind: &str, sp: &str| format!("<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><c:chart><c:plotArea><c:{kind}>{}</c:{kind}></c:plotArea></c:chart></c:chartSpace>", ser(sp));
    let line = |w: &str| format!("<c:spPr><a:solidFill><a:srgbClr val=\"004586\"/></a:solidFill><a:ln{w}><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill></a:ln></c:spPr>");
    let ribbon = chart("line3DChart", &line(" w=\"0\""));
    let of = |x: &str| parsed(x.as_bytes()).groups[0].series[0].clone();
    // A ribbon has the colour of its sides, and a line, that of its line.
    assert_eq!([of(&ribbon).color, of(&chart("line3DChart", &line(""))).color, of(&chart("lineChart", &line(" w=\"0\""))).color], [Some(0x4586), Some(0x4586), Some(0)]);
    // Another colour is seen when read again.
    let mut g = parsed(ribbon.as_bytes());
    g.groups[0].series[0].color = Some(0xFF0000);
    let r = String::from_utf8(edit::update(ribbon.as_bytes(), &g, &Theme::default()).unwrap()).unwrap();
    assert_eq!(of(&r).color, Some(0xFF0000), "{r}");
    assert_eq!([of(&chart("stockChart", "")).line, of(&chart("stockChart", &line(""))).line, of(&chart("lineChart", "")).line], [false, true, true]);
}
/// A cache is as long as its last point, not as it says, and all of a chart have a limit.
#[test]
fn caches_do_not_make_room_for_what_is_not_there() {
    let far = |i: usize| format!("<c:lvl><c:pt idx=\"{i}\"><c:v>a</c:v></c:pt></c:lvl>").repeat(6);
    let cells = |i: usize| format!("<c:extLst><c:ext uri=\"{}\"><c15:datalabelsRange><c15:dlblRangeCache><c:ptCount val=\"100000\"/><c:pt idx=\"{i}\"><c:v>b</c:v></c:pt></c15:dlblRangeCache></c15:datalabelsRange></c:ext></c:extLst>", extras::CELLS_URI);
    let chart = |i: usize| {
        let ser = format!("<c:ser><c:cat><c:multiLvlStrRef><c:multiLvlStrCache><c:ptCount val=\"100000\"/>{}</c:multiLvlStrCache></c:multiLvlStrRef></c:cat><c:val><c:numLit><c:ptCount val=\"1\"/></c:numLit></c:val>{}</c:ser>", far(i), cells(i));
        parsed(format!("<c:chartSpace xmlns:c=\"c\" xmlns:c15=\"e\"><c:chart><c:plotArea><c:barChart>{}</c:barChart></c:plotArea></c:chart></c:chartSpace>", ser.repeat(200)).as_bytes())
    };
    let places = |g: &Chart| g.series().map(|s| s.label_cells.len() + s.levels.iter().map(Vec::len).sum::<usize>()).sum::<usize>();
    let g = chart(99_999);
    assert_eq!(g.series().count(), 200);
    assert!(places(&g) <= extras::MAX_TEXTS, "{}", places(&g));
    assert!(g.series().map(|s| s.categories.capacity()).sum::<usize>() <= 400_000);
    // What is really there is read.
    let g = chart(1);
    assert!(g.series().take(1).all(|s| s.label_cells == ["", "b"] && s.levels.len() == 5));
}
/// The extension of the texts of the labels may have other things in it, and they stay.
#[test]
fn what_else_is_in_an_extension_stays() {
    let other = "<c15:categoryFilterExceptions><c15:categoryFilterException><c15:sqref>Datos!$A$3</c15:sqref></c15:categoryFilterException></c15:categoryFilterExceptions>";
    let stranger = "<c:ext uri=\"{11111111-2222-3333-4444-555555555555}\"><x:y xmlns:x=\"urn:x\" z=\"1\"/></c:ext>";
    let own = |inner: &str| format!("<c:extLst><c:ext uri=\"{}\" xmlns:c15=\"{}\">{inner}</c:ext>{stranger}</c:extLst>", extras::CELLS_URI, extras::C15);
    let range = "<c15:datalabelsRange><c15:f>Datos!$C$2:$C$3</c15:f><c15:dlblRangeCache><c:ptCount val=\"2\"/><c:pt idx=\"0\"><c:v>uno</c:v></c:pt></c15:dlblRangeCache></c15:datalabelsRange>";
    let part = |inner: &str| format!("<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><c:chart><c:plotArea><c:lineChart><c:grouping val=\"standard\"/><c:ser><c:idx val=\"0\"/><c:order val=\"0\"/><c:val><c:numRef><c:f>Datos!$B$2:$B$3</c:f><c:numCache><c:ptCount val=\"2\"/><c:pt idx=\"0\"><c:v>4</c:v></c:pt></c:numCache></c:numRef></c:val><c:smooth val=\"0\"/>{}</c:ser></c:lineChart></c:plotArea></c:chart></c:chartSpace>", own(inner));
    let update = |x: &str, f: &dyn Fn(&mut Chart)| {
        let mut g = parsed(x.as_bytes());
        // As the dialog leaves it.
        let t = data::table(&g);
        data::apply(&mut g, &t, data::SHEET);
        f(&mut g);
        String::from_utf8(edit::update(x.as_bytes(), &g, &Theme::default()).unwrap()).unwrap()
    };
    let both = part(&format!("{other}{range}"));
    let mean = |g: &mut Chart| g.groups[0].series[0].trends.push(Trend::new(TrendKind::Mean));
    let changes: [(&str, &dyn Fn(&mut Chart)); 5] = [
        ("title", &|g| g.title = Some("Otro".into())),
        ("texts", &|g| g.groups[0].series[0].label_cells = vec!["dos".into(), "tres".into()]),
        ("mean", &mean),
        ("kind", &|g| preset::set_kind(g, preset::RING)),
        ("no texts", &|g| {
            let s = &mut g.groups[0].series[0];
            (s.label_ref, s.label_cells) = (None, vec![]);
        }),
    ];
    for (name, f) in changes {
        let r = update(&both, f);
        assert_ne!(r, both, "{name}");
        if name != "kind" {
            assert!(r.contains("Datos!$A$3") && r.contains(other), "{name}: {r}");
            assert!(r.contains("urn:x"), "{name}: {r}");
        }
        let s = parsed(r.as_bytes()).groups[0].series[0].clone();
        assert_eq!(s.label_ref.is_some(), name != "no texts", "{name}: {r}");
        assert_eq!(r.matches(extras::CELLS_URI).count(), 1, "{name}: {r}");
    }
    assert!(update(&both, changes[1].1).contains("dos"));
    // With nothing else in it, the extension goes; the mean goes and comes alone.
    let r = update(&part(range), changes[4].1);
    assert!(!r.contains(extras::CELLS_URI) && r.contains("urn:x"), "{r}");
    let with = update(&both, &mean);
    let without = update(&with, &|g| g.groups[0].series[0].trends.clear());
    assert!(with.contains("ro:mean") && !without.contains("ro:mean") && without.contains(other) && without.contains("uno"), "{without}");
}
#[test]
fn units_out_of_reason_are_not_read() {
    for (by, there) in [("1000", true), ("1e-300", false), ("1e300", false), ("-5", false), ("NaN", false)] {
        let x = format!("<c:chartSpace xmlns:c=\"c\"><c:chart><c:plotArea><c:barChart/><c:valAx><c:axId val=\"2\"/><c:dispUnits><c:custUnit val=\"{by}\"/></c:dispUnits></c:valAx></c:plotArea></c:chart></c:chartSpace>");
        assert_eq!(parsed(x.as_bytes()).y.units.is_some(), there, "{by}");
    }
}

/// What Office added to the labels after the format was made is not lost when they change.
#[test]
fn labels_that_change_keep_their_extensions() {
    let theme = Theme::default();
    let x = "<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><c:chart><c:plotArea><c:lineChart><c:ser><c:dLbls><c:showVal val=\"1\"/><c:extLst><c:ext uri=\"{CE6537A1-D6FC-4f65-9D91-7224C49458BB}\" xmlns:c15=\"http://schemas.microsoft.com/office/drawing/2012/chart\"><c15:showDataLabelsRange val=\"0\"/><c15:showLeaderLines val=\"1\"/></c:ext><c:ext uri=\"{other}\"><mine xmlns=\"m\"/></c:ext></c:extLst></c:dLbls><c:val><c:numLit><c:pt idx=\"0\"><c:v>1</c:v></c:pt></c:numLit></c:val></c:ser><c:axId val=\"1\"/><c:axId val=\"2\"/></c:lineChart><c:catAx><c:axId val=\"1\"/><c:crossAx val=\"2\"/></c:catAx><c:valAx><c:axId val=\"2\"/><c:crossAx val=\"1\"/></c:valAx></c:plotArea></c:chart></c:chartSpace>";
    let g = read(&Node::read(x.as_bytes()).unwrap(), &theme);
    for cells in [false, true] {
        let mut n = g.clone();
        let s = &mut n.groups[0].series[0];
        s.labels.category = true;
        s.labels.cells = cells;
        if cells {
            s.label_ref = Some("A!$A$1".into());
        }
        let t = String::from_utf8(edit::update(x.as_bytes(), &n, &theme).unwrap()).unwrap();
        assert!(t.contains("<c15:showLeaderLines val=\"1\"/>") && t.contains("<mine xmlns=\"m\"/>") && t.contains("<c:showCatName val=\"1\"/>"), "{t}");
        assert_eq!((t.matches("{CE6537A1").count(), t.contains("showDataLabelsRange val=\"1\"")), (1 + cells as usize, cells), "{t}");
        n.groups[0].series[0].labels = Default::default();
        n.groups[0].series[0].label_ref = None;
        let t = String::from_utf8(edit::update(t.as_bytes(), &n, &theme).unwrap()).unwrap();
        assert!(!t.contains("showLeaderLines"), "{t}");
    }
}

/// A small file can say hundreds of long series: they are moved to their new place, not copied.
#[test]
fn a_chart_with_many_long_series_changes_its_kind() {
    use std::fmt::Write;
    let points = |f: &dyn Fn(usize) -> String| (0..600).fold(String::new(), |mut o, i| {
        let _ = write!(o, "<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", f(i));
        o
    });
    let (c, v) = (points(&|i| format!("Cat {i}")), points(&|i| format!("{}.5", i * 7)));
    let mut x = format!("<c:chartSpace xmlns:c=\"{}\" xmlns:a=\"{}\"><c:chart><c:plotArea><c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>", write::NAMESPACE, write::DML);
    for k in 0..MAX_SERIES {
        let _ = write!(x, "<c:ser><c:idx val=\"{k}\"/><c:order val=\"{k}\"/><c:cat><c:strRef><c:f>S!$A$1:$A$600</c:f><c:strCache><c:ptCount val=\"600\"/>{c}</c:strCache></c:strRef></c:cat><c:val><c:numRef><c:f>S!$B$1:$B$600</c:f><c:numCache><c:formatCode>0.0</c:formatCode><c:ptCount val=\"600\"/>{v}</c:numCache></c:numRef></c:val></c:ser>");
    }
    x += "<c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart><c:catAx><c:axId val=\"1\"/></c:catAx><c:valAx><c:axId val=\"2\"/></c:valAx></c:plotArea></c:chart></c:chartSpace>";
    let g = read(&Node::read(x.as_bytes()).unwrap(), &Theme::default());
    for kind in [preset::LINES, preset::RING, preset::BUBBLES] {
        let mut n = g.clone();
        preset::set_kind(&mut n, kind);
        // The same one twice is also twice in the file.
        let twice = n.groups[0].series[3].clone();
        n.groups[0].series[4] = twice;
        let b = edit::update(x.as_bytes(), &n, &Theme::default()).unwrap();
        let r = read(&Node::read(&b).unwrap(), &Theme::default());
        let all: Vec<_> = r.series().collect();
        // Bubbles take the numbers of one for the size of another.
        assert_eq!(all.len(), n.series().count());
        assert!(all.len() >= MAX_SERIES / 2);
        assert!(all.iter().all(|s| s.values.len() == 600 && s.values[599] == Some(4193.5)));
    }
}
