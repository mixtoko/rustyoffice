use super::*;
use crate::{charts::draw_new, Fonts};
use ooxml::chart::{preset, Axis, Group, Kind, Labels, Pos, Series, Trend, TrendKind};

const SIZE: (f32, f32) = (400., 300.);

fn sample(kind: usize) -> Chart {
    let mut g = preset::sample(kind, &["North", "South", "East"], &["one", "two", "three", "four"], &Default::default());
    g.title = Some("Sales".into());
    g
}
fn of(g: &Chart) -> Parts {
    parts(g, SIZE, 1., 0., &mut Fonts::default())
}
fn middle(b: Bounds) -> P {
    ((b[0] + b[2]) / 2., (b[1] + b[3]) / 2.)
}

/// Whatever the kind is, asking changes nothing of what is drawn, and each part is found where it is.
#[test]
fn every_kind_has_parts() {
    for kind in 0..preset::COUNT + ooxml::chart::modern::COUNT {
        let g = sample(kind);
        let f = &mut Fonts::default();
        let noted = super::super::make(&g, [0., 0., SIZE.0, SIZE.1], 1., 0., true, f);
        assert_eq!(format!("{:?}", noted.cmds), format!("{:?}", draw_new(&g, 0., 0., SIZE.0, SIZE.1, f)), "{kind}");
        let p = of(&g);
        let v = p.list();
        assert!(v.contains(&Part::Area) && v.contains(&Part::Title(Which::Chart)), "{kind}: {v:?}");
        assert_eq!(p.at(2., 298., 4.), Some(Part::Area), "{kind}");
        for part in &v {
            let m = p.marked(*part);
            assert!(!m.lines.is_empty() || !m.grips.is_empty(), "{kind}: {part:?}");
            assert!(p.bounds(*part).is_some(), "{kind}: {part:?}");
        }
        let series = g.series().count();
        for part in &v {
            if let Part::Series(s) = part {
                assert!(*s < series, "{kind}: {part:?}");
                assert!(p.points(*part).iter().all(|i| *i < g.series().nth(*s).unwrap().values.len()), "{kind}: {part:?}");
            }
        }
        let (x, y) = middle(p.bounds(Part::Title(Which::Chart)).unwrap());
        assert_eq!(p.at(x, y, 4.), Some(Part::Title(Which::Chart)), "{kind}");
    }
}

#[test]
fn what_is_under_the_mouse() {
    let mut g = sample(preset::COLUMNS);
    g.legend = Some(Pos::Right);
    g.y.grid = true;
    g.x.title = Some("Quarter".into());
    g.groups[0].series[1].labels = Labels { value: true, ..Default::default() };
    g.groups[0].series[0].trends = vec![Trend::new(TrendKind::Linear)];
    let p = of(&g);
    for (s, i) in [(0, 0), (1, 2), (2, 3)] {
        let b = p.bounds(Part::Point(s, i)).unwrap();
        // Low in the bar, away from the line of the trend.
        assert_eq!(p.at((b[0] + b[2]) / 2., b[3] - 3., 0.), Some(Part::Point(s, i)));
        let m = p.marked(Part::Point(s, i));
        assert_eq!((m.lines.len(), m.lines[0].0.len(), m.grips.len()), (1, 4, 4));
    }
    assert_eq!(p.marked(Part::Series(1)).lines.len(), 4);
    let label = middle(p.bounds(Part::Label(1, 3)).unwrap());
    assert_eq!(p.at(label.0, label.1, 4.), Some(Part::Label(1, 3)));
    assert_eq!(p.marked(Part::Labels(1)).lines.len(), 4);
    // Also between two of its entries, or of its names.
    let b = p.bounds(Part::Legend).unwrap();
    for y in 0..=20 {
        assert_eq!(p.at(b[2] - 1., b[1] + (b[3] - b[1]) * y as f32 / 20., 2.), Some(Part::Legend));
    }
    for k in [0, 1] {
        let (x, y) = middle(p.bounds(Part::Axis(k)).unwrap());
        assert_eq!(p.at(if k == 1 { p.bounds(Part::Axis(1)).unwrap()[0] + 2. } else { x }, y, 2.), Some(Part::Axis(k)));
    }
    let wall = p.bounds(Part::Wall).unwrap();
    assert!((0..30).any(|i| p.at(wall[2] - 1., wall[1] + i as f32, 0.) == Some(Part::Wall)));
    assert!((0..60).any(|i| p.at(wall[2] - 1., wall[1] + i as f32, 3.) == Some(Part::Grid(1))));
    let v = p.list();
    let all = [Part::Area, Part::Title(Which::Chart), Part::Legend, Part::Wall, Part::Axis(0), Part::Title(Which::X), Part::Axis(1), Part::Grid(1), Part::Series(0), Part::Trend(0), Part::Series(1), Part::Labels(1), Part::Series(2)];
    assert_eq!(v, all);
    assert_eq!(p.at(-20., 10., 4.), None);
}

/// On a line the nearest of its points, whatever order their dates put them in.
#[test]
fn points_of_a_line_by_their_date() {
    let dates = vec![Some(45_003.), Some(45_001.), None, Some(45_002.)];
    let s = Series { values: vec![Some(3.), Some(1.), Some(9.), Some(2.)], dates, date_format: "dd/mm".into(), categories: vec!["c".into(), "a".into(), String::new(), "b".into()], line: true, ..Default::default() };
    let g = Chart { groups: vec![Group { kind: Kind::Lines, series: vec![s], ..Default::default() }], x: Axis::default(), ..Default::default() };
    let p = of(&g);
    assert_eq!(p.points(Part::Series(0)), [0, 1, 3]);
    let at = [1, 3, 0].map(|i| middle(p.bounds(Part::Point(0, i)).unwrap()));
    assert!(at[0].0 < at[1].0 && at[1].0 < at[2].0 && at[0].1 > at[2].1, "{at:?}");
    assert_eq!(p.at(at[1].0 - 3., at[1].1, 5.), Some(Part::Point(0, 3)));
    assert_eq!(p.marked(Part::Series(0)).grips.len(), 3);
}

#[test]
fn thousands_of_points() {
    let s = Series { values: (0..50_000).map(|i| Some((i % 100) as f64)).collect(), line: true, ..Default::default() };
    for kind in [Kind::Lines, Kind::Bars { horizontal: false }] {
        let p = of(&Chart { groups: vec![Group { kind, series: vec![s.clone()], ..Default::default() }], ..Default::default() });
        let m = p.marked(Part::Series(0));
        assert!(m.lines.len() <= MOST_LINES && m.grips.len() <= MOST_GRIPS);
        assert!(matches!(p.at(200., 200., 4.), Some(Part::Point(0, _))));
    }
}

#[test]
fn the_edge_of_a_body() {
    let v = hull(vec![(0., 0.), (4., 0.), (2., 1.), (4., 4.), (0., 4.), (1., 3.)]);
    assert_eq!(v.len(), 4);
    assert!(holds(&v, (3.9, 3.9)) && !holds(&v, (4.1, 2.)));
    assert_eq!(far((0., 0.), (10., 0.), (12., 0.)), 2.);
}
