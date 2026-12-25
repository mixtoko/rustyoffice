use super::*;
use crate::chart::{edit, preset, write};
use crate::xml::Node;

fn sample(kind: usize) -> Chart {
    preset::sample(kind, &["a", "b", "c"], &["w", "x", "y", "z"], &Theme::default())
}
fn read_again(g: &Chart) -> Chart {
    read(&Node::read(write::write(g, None).as_bytes()).unwrap(), &Theme::default())
}

/// Each style and each palette is the one said to be on, and also after saving and opening.
#[test]
fn what_is_put_is_what_there_is() {
    for kind in 0..preset::COUNT {
        for i in 0..STYLES.len() {
            let mut g = sample(kind);
            let accents = g.colors.clone();
            style(i, &accents).put(&mut g);
            for g in [&g, &read_again(&g)] {
                let on: Vec<usize> = (0..STYLES.len()).filter(|k| style(*k, &accents).is_on(g)).collect();
                assert!(on.contains(&i) && (on.len() == 1 || g.groups[0].kind.is_round()), "kind {kind}, style {i}: {on:?}");
            }
        }
        // Neither has series with a colour.
        if matches!(sample(kind).groups[0].kind, Kind::Surface { .. } | Kind::Stock) {
            continue;
        }
        for i in 0..PALETTES.len() {
            let mut g = sample(kind);
            let colors = palette(i, &g.colors);
            paint(&mut g, &colors);
            let g = read_again(&g);
            let on = palette_of(&g).unwrap();
            assert_eq!(palette(on, &g.colors)[0], colors[0], "kind {kind}, palette {i}");
        }
    }
}
/// Over a chart that already is in a file: what the change does not touch stays, and going back
/// leaves the same colours.
#[test]
fn a_chart_of_a_file_is_dressed_and_undressed() {
    let mut g = sample(0);
    g.title = Some("T".into());
    g.title_font.color = Some(0x112233);
    let xml = write::write(&g, None).replace("<c:gapWidth val=\"80\"/>", "<c:gapWidth val=\"77\"/>");
    let open = |b: &[u8]| read(&Node::read(b).unwrap(), &Theme::default());
    let was = open(xml.as_bytes());
    let mut now = was.clone();
    let dark = style(7, &now.colors);
    dark.put(&mut now);
    let colors = palette(10, &now.colors);
    paint(&mut now, &colors);
    let b = edit::update(xml.as_bytes(), &now, &Theme::default()).unwrap();
    let again = open(&b);
    assert!(dark.is_on(&again) && palette_of(&again) == Some(10) && again.title_font.color.is_none(), "{}", String::from_utf8_lossy(&b));
    assert_eq!(again.groups[0].gap, 77);
    assert_eq!(again.series().map(|s| s.values.clone()).collect::<Vec<_>>(), was.series().map(|s| s.values.clone()).collect::<Vec<_>>());
    let back = open(&edit::update(&b, &was, &Theme::default()).unwrap());
    assert_eq!((back.area, back.wall, back.title_font.color, back.y.grid), (was.area, was.wall, was.title_font.color, was.y.grid));
    assert_eq!(back.series().map(|s| s.color).collect::<Vec<_>>(), was.series().map(|s| s.color).collect::<Vec<_>>());
}
/// The kinds of Office 2016: each branch with a colour, and what goes down apart from what goes up.
#[test]
fn the_modern_kinds_too() {
    for (i, m) in [Modern::Treemap, Modern::Sunburst].into_iter().enumerate() {
        let mut g = sample(0);
        g.groups[0].series.truncate(1);
        let s = &mut g.groups[0].series[0];
        s.levels = vec![vec!["p".into(), String::new(), "q".into(), String::new()]];
        g.modern = Some(m);
        let colors = palette(10, &g.colors);
        paint(&mut g, &colors);
        let s = &g.groups[0].series[0];
        assert_eq!((0..4).map(|k| s.point_color(k).unwrap()).collect::<Vec<_>>(), [colors[0], colors[0], colors[1], colors[1]], "{i}");
        assert!(modern::tree(s).iter().all(|b| b.own_color(s).is_some()));
    }
    let mut g = sample(0);
    g.groups[0].series.truncate(1);
    g.groups[0].series[0].values = vec![Some(3.), Some(-1.), Some(2.), Some(4.)];
    g.modern = Some(Modern::Waterfall { totals: vec![3], links: true });
    let colors = palette(1, &g.colors);
    paint(&mut g, &colors);
    let s = &g.groups[0].series[0];
    assert_eq!((s.color, s.point_color(0), s.point_color(1), s.point_color(3)), (Some(colors[0]), None, Some(colors[1]), Some(colors[2])));
}
#[test]
fn an_empty_chart_is_no_trouble() {
    let mut g = Chart::default();
    style(5, &[]).put(&mut g);
    paint(&mut g, &palette(4, &[]));
    assert_eq!(palette_of(&g), None);
}
