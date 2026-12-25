//! Charts with volume: what a file says is read, and written again without touching the rest.
use super::*;

fn of(b: &[u8]) -> Chart {
    read(&Node::read(b).unwrap(), &Theme::default())
}
fn update(b: &[u8], g: &Chart) -> Vec<u8> {
    edit::update(b, g, &Theme::default()).unwrap()
}
fn text(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).unwrap()
}
/// As Excel writes them.
fn file(tag: &str, before: &str, after: &str, view: &str, third: u32) -> Vec<u8> {
    let point = |v: u32| format!("<c:val><c:numRef><c:f>H!$B$1:$B$3</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"3\"/><c:pt idx=\"0\"><c:v>{v}</c:v></c:pt><c:pt idx=\"2\"><c:v>4</c:v></c:pt></c:numCache></c:numRef></c:val>");
    let one = |i: u32, own: &str| format!("<c:ser><c:idx val=\"{i}\"/><c:order val=\"{i}\"/><c:spPr><a:solidFill><a:srgbClr val=\"10203{i}\"/></a:solidFill><a:sp3d/></c:spPr>{}{own}</c:ser>", point(i + 1));
    let deep = if third > 0 { "<c:serAx><c:axId val=\"3\"/><c:scaling/><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:crossAx val=\"1\"/></c:serAx>" } else { "" };
    let own = if tag == "bar3DChart" { "<c:shape val=\"cone\"/>" } else { "" };
    format!("<c:chartSpace xmlns:c=\"{}\" xmlns:a=\"{}\"><c:chart><c:view3D>{view}</c:view3D><c:floor><c:thickness val=\"0\"/><c:spPr><a:solidFill><a:srgbClr val=\"AABBCC\"/></a:solidFill></c:spPr></c:floor><c:backWall><c:thickness val=\"0\"/><c:spPr><a:noFill/></c:spPr></c:backWall><c:plotArea><c:layout/><c:{tag}>{before}<c:varyColors val=\"0\"/>{}{}{after}<c:axId val=\"1\"/><c:axId val=\"2\"/><c:axId val=\"{third}\"/></c:{tag}><c:catAx><c:axId val=\"1\"/><c:scaling/><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:crossAx val=\"2\"/><c:lblOffset val=\"77\"/></c:catAx><c:valAx><c:axId val=\"2\"/><c:scaling/><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:crossAx val=\"1\"/></c:valAx>{deep}</c:plotArea></c:chart></c:chartSpace>", write::NAMESPACE, write::DML, one(0, ""), one(1, own)).into_bytes()
}

#[test]
fn what_a_file_says() {
    let b = file("bar3DChart", "<c:barDir val=\"col\"/><c:grouping val=\"standard\"/>", "<c:gapWidth val=\"60\"/><c:gapDepth val=\"40\"/><c:shape val=\"cylinder\"/>", "<c:rotX val=\"-12\"/><c:hPercent val=\"80\"/><c:rotY val=\"200\"/><c:depthPercent val=\"300\"/><c:rAngAx val=\"0\"/><c:perspective val=\"70\"/>", 3);
    let g = of(&b);
    let q = &g.groups[0];
    let s = q.solid.clone().unwrap();
    assert!(g.warnings.is_empty() && q.kind == Kind::Bars { horizontal: false });
    assert_eq!((q.tilt, q.angle, q.gap), (Some(-12.), 200., 60));
    assert_eq!((s.body, s.gap_depth, s.deep, s.square, s.perspective, s.height, s.depth), (Body::Cylinder, 40, true, false, 70, Some(80), 300));
    assert_eq!((s.floor.fill, s.wall.fill), (AxisLine::Color(0xAABBCC), AxisLine::None));
    assert_eq!((q.series[0].body, q.series[1].body, q.series[0].color), (None, Some(Body::Cone), Some(0x102030)));
    // Accepting without changing anything leaves the file as it was.
    assert_eq!(update(&b, &g), b);
    // And made from nothing it says the same.
    let mut n = of(write::write(&g, None).as_bytes());
    n.series_mut().zip(g.series()).for_each(|(a, b)| a.origin = b.origin);
    assert_eq!((&n.groups[0].solid, n.groups[0].tilt, n.groups[0].angle, n.groups[0].series[1].body), (&q.solid, q.tilt, q.angle, Some(Body::Cone)));
    // Lines are ribbons, always one behind another; without a view, the usual one.
    let l = file("line3DChart", "<c:grouping val=\"standard\"/>", "<c:gapDepth val=\"0\"/>", "", 3);
    let g = of(&l);
    let s = g.groups[0].solid.clone().unwrap();
    assert!(s.deep && s.gap_depth == 0 && g.groups[0].series.iter().all(|s| s.line));
    assert_eq!((g.groups[0].tilt, g.groups[0].angle, g.groups[0].series[1].color), (Some(15.), 20., Some(0x102031)));
    let a = of(&file("area3DChart", "<c:grouping val=\"stacked\"/>", "", "<c:rotX val=\"1e999\"/><c:rAngAx val=\"1\"/><c:perspective val=\"-5\"/><c:depthPercent val=\"9e9\"/>", 0));
    let s = a.groups[0].solid.clone().unwrap();
    assert!(!s.deep && s.square && s.depth == 2000 && s.perspective == 0 && a.groups[0].tilt.unwrap().is_finite());
}

#[test]
fn changed_and_the_rest_stays() {
    let b = file("bar3DChart", "<c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>", "<c:gapWidth val=\"60\"/><c:shape val=\"box\"/>", "<c:rotX val=\"15\"/><c:rotY val=\"20\"/><c:rAngAx val=\"1\"/>", 0);
    let mut g = of(&b);
    let q = &mut g.groups[0];
    (q.tilt, q.angle) = (Some(30.), 50.);
    let s = q.solid.as_mut().unwrap();
    (s.square, s.deep, s.body, s.perspective) = (false, true, Body::Pyramid, 90);
    let new = update(&b, &g);
    let t = text(&new);
    for x in ["<c:rotX val=\"30\"/>", "<c:rotY val=\"50\"/>", "<c:rAngAx val=\"0\"/><c:perspective val=\"90\"/>", "<c:shape val=\"pyramid\"/>", "<c:grouping val=\"standard\"/>", "<c:axId val=\"555555\"/>", "<c:lblOffset val=\"77\"/>", "AABBCC", "<a:sp3d/>"] {
        assert!(t.contains(x), "{x}: {t}");
    }
    assert!(t.matches("<c:serAx>").count() == 1 && !t.contains("depthPercent"), "{t}");
    let r = of(&new);
    assert_eq!((&r.groups[0].solid, r.groups[0].tilt), (&g.groups[0].solid, Some(30.)));
    // Back to groups of columns: the axis of the series goes.
    let mut g = r;
    g.groups[0].solid.as_mut().unwrap().deep = false;
    let t = text(&update(&new, &g));
    assert!(!t.contains("serAx") && t.contains("<c:grouping val=\"clustered\"/>") && t.contains("<c:axId val=\"0\"/>") && t.contains("<c:lblOffset val=\"77\"/>"), "{t}");
    // Flat, and with volume again.
    g.set_solid(false);
    let flat = update(&new, &g);
    let t = text(&flat);
    assert!(t.contains("<c:barChart>") && t.contains("</c:barChart>") && !t.contains("3D") && !t.contains("shape") && !t.contains("gapDepth") && !t.contains("serAx") && t.matches("<c:axId").count() == 4, "{t}");
    assert!(t.contains("<c:gapWidth val=\"60\"/><c:overlap val=\"0\"/>") && t.contains("<c:lblOffset val=\"77\"/>"), "{t}");
    let mut g = of(&flat);
    assert!(!g.is_solid() && g.can_be_solid());
    g.set_solid(true);
    let t = text(&update(&flat, &g));
    assert!(t.contains("<c:bar3DChart>") && t.contains("<c:rAngAx val=\"1\"/>") && !t.contains("overlap") && t.contains("<c:gapWidth val=\"60\"/><c:shape val=\"box\"/>"), "{t}");
}

/// Office takes for broken a chart with volume with marks, trend lines or places of labels.
#[test]
fn a_line_with_all_becomes_a_ribbon() {
    let labels = Labels { value: true, pos: Some(LabelPos::Top), ..Default::default() };
    let s = Series { name: "a".into(), values: vec![Some(1.), Some(2.)], line: true, color: Some(0x123456), labels: labels.clone(), point_labels: vec![(1, Some(labels))], marker: Some(Marker::default()), trends: vec![Trend::new(TrendKind::Linear)], ..Default::default() };
    let g = Chart { groups: vec![Group { kind: Kind::Lines, markers: true, series: vec![s], ..Default::default() }], ..Default::default() };
    let b = write::write(&g, None).into_bytes();
    assert!(["dLblPos", "<c:marker>", "trendline"].iter().all(|k| text(&b).contains(k)));
    let mut g = of(&b);
    g.set_solid(true);
    for t in [text(&update(&b, &g)), write::write(&g, None)] {
        assert!(["dLblPos", "marker", "trendline", "smooth"].iter().all(|k| !t.contains(k)), "{t}");
        assert!(t.contains("<c:line3DChart>") && t.contains("<c:showVal val=\"1\"/>") && t.contains("serAx"), "{t}");
        let r = of(t.as_bytes());
        assert_eq!(r.series().next().unwrap().color, Some(0x123456));
        // Its colour is that of the ribbon.
        let mut c = r.clone();
        c.series_mut().next().unwrap().color = Some(0xABCDEF);
        assert_eq!(of(&update(t.as_bytes(), &c)).series().next().unwrap().color, Some(0xABCDEF));
        c.set_solid(false);
        let flat = of(&update(t.as_bytes(), &c));
        assert!(!flat.is_solid() && flat.groups[0].kind == Kind::Lines);
        assert_eq!(flat.series().next().unwrap().color, Some(0xABCDEF));
    }
}

#[test]
fn another_kind_keeps_the_volume() {
    let mut g = preset::sample(preset::COLUMNS, &["a", "b", "c"], &["1", "2", "3", "4"], &Theme::default());
    g.set_solid(true);
    g.groups[0].angle = 33.;
    for k in [preset::BARS, preset::LINES, preset::AREAS] {
        preset::set_kind(&mut g, k);
        assert!(g.groups[0].solid.is_some() && g.groups[0].angle == 33., "{k}");
        let r = of(write::write(&g, None).as_bytes());
        assert_eq!((preset::kind_of(&r), &r.groups[0].solid), (k, &g.groups[0].solid));
    }
    preset::set_kind(&mut g, preset::PIE);
    assert!(g.groups[0].is_cake() && g.groups[0].solid.is_none());
    preset::set_kind(&mut g, preset::COLUMNS);
    assert!(g.groups[0].solid.is_some());
    // Nets, points and combined ones have none.
    for k in [preset::RADAR, preset::SCATTER, preset::COMBINED] {
        let mut g = g.clone();
        preset::set_kind(&mut g, k);
        assert!(!g.is_solid() && (k == preset::COMBINED || !g.can_be_solid()), "{k}");
    }
}
