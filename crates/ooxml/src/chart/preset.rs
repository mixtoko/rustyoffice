//! The kinds of chart that are offered, and going from one to another.
use super::*;

pub const COLUMNS: usize = 0;
pub const BARS: usize = 1;
pub const LINES: usize = 2;
pub const AREAS: usize = 3;
pub const PIE: usize = 4;
pub const SCATTER: usize = 5;
pub const RING: usize = 6;
pub const RADAR: usize = 7;
pub const BUBBLES: usize = 8;
pub const STOCK: usize = 9;
/// Columns with the last series as a line.
pub const COMBINED: usize = 10;
pub const SURFACE: usize = 11;
pub const COUNT: usize = 12;

/// The offered kind closest to that of the chart.
pub fn kind_of(g: &Chart) -> usize {
    // Those of Office 2016 go after the rest.
    if let Some(m) = &g.modern {
        return COUNT + modern::index_of(m);
    }
    let kinds: Vec<Kind> = g.groups.iter().map(|q| q.kind).collect();
    if kinds.contains(&Kind::Lines) && kinds.iter().any(|k| matches!(k, Kind::Bars { .. })) {
        return COMBINED;
    }
    match kinds.first() {
        Some(Kind::Bars { horizontal: true }) => BARS,
        Some(Kind::Lines) => LINES,
        Some(Kind::Area) => AREAS,
        Some(Kind::Circular { stub: false }) => PIE,
        Some(Kind::Circular { stub: true }) => RING,
        Some(Kind::Dispersion) => SCATTER,
        Some(Kind::Bubbles) => BUBBLES,
        Some(Kind::Radar { .. }) => RADAR,
        Some(Kind::Stock) => STOCK,
        Some(Kind::Surface { .. }) => SURFACE,
        _ => COLUMNS,
    }
}

/// A group of that kind as a new chart has it, without series.
fn group(kind: usize) -> Group {
    let (kind, grouping) = match kind {
        BARS => (Kind::Bars { horizontal: true }, Grouping::No),
        LINES => (Kind::Lines, Grouping::No),
        AREAS => (Kind::Area, Grouping::Yes),
        PIE => (Kind::Circular { stub: false }, Grouping::No),
        RING => (Kind::Circular { stub: true }, Grouping::No),
        SCATTER => (Kind::Dispersion, Grouping::No),
        BUBBLES => (Kind::Bubbles, Grouping::No),
        RADAR => (Kind::Radar { filled: false }, Grouping::No),
        STOCK => (Kind::Stock, Grouping::No),
        SURFACE => (Kind::Surface { wire: false }, Grouping::No),
        _ => (Kind::Bars { horizontal: false }, Grouping::No),
    };
    Group { kind, grouping, gap: if matches!(kind, Kind::Bars { .. }) { 80 } else { 150 }, markers: matches!(kind, Kind::Dispersion | Kind::Radar { .. }), vary: kind.is_round(), tilt: (kind == Kind::Surface { wire: false }).then_some(15.), angle: if kind == (Kind::Surface { wire: false }) { 20. } else { 0. }, ..Default::default() }
}

/// Changes the kind of the whole chart. The data stays, and what the new kind also has.
pub fn set_kind(g: &mut Chart, kind: usize) {
    if let Some(k) = kind.checked_sub(COUNT) {
        let total = g.series().next().and_then(|s| modern::closing(&s.values));
        return modern::set(g, modern::nth(k, total));
    }
    if g.modern.take().is_some() {
        g.y2 = Axis::default();
    }
    let had = g.groups.iter().find(|q| q.solid.is_some() || q.is_cake()).map(|q| (q.solid.clone(), q.tilt, q.angle));
    let old: Vec<(Kind, Series)> = std::mem::take(&mut g.groups).into_iter().flat_map(|q| q.series.into_iter().map(move |s| (q.kind, s))).collect();
    let mut first = group(kind);
    let new = first.kind;
    if let Some((solid, tilt, angle)) = had {
        if Solid::fits(new) && kind != COMBINED {
            (first.tilt, first.angle) = if solid.is_some() { (tilt, angle) } else { (Some(Solid::SEEN.0), Solid::SEEN.1) };
            let bars = matches!(new, Kind::Bars { .. }) && old.iter().all(|x| matches!(x.0, Kind::Bars { .. }));
            let solid = solid.unwrap_or_default();
            first.solid = Some(Solid { deep: if bars { solid.deep } else { new == Kind::Lines }, ..solid });
        } else if kind == PIE {
            (first.tilt, first.angle) = if solid.is_some() { (Some(30.), 0.) } else { (tilt, angle) };
        }
    }
    let flat = first.solid.is_none();
    if new.is_round() || new.is_xy() || matches!(new, Kind::Radar { .. } | Kind::Surface { .. }) {
        g.table = None;
    }
    let was_round = old.iter().any(|(k, _)| k.is_round());
    let mut series: Vec<Series> = vec![];
    for (from, mut s) in old {
        let sizes = std::mem::take(&mut s.sizes);
        let size_ref = s.size_ref.take();
        if new.is_xy() && !from.is_xy() {
            // Numbers written as categories are still numbers.
            let n = s.values.len();
            let xs: Vec<Option<f64>> = (0..n).map(|i| s.categories.get(i)?.trim().parse().ok().filter(|x: &f64| x.is_finite())).collect();
            s.xs = if n > 0 && xs.iter().all(Option::is_some) { xs.into_iter().flatten().collect() } else { (1..=n).map(|i| i as f64).collect() };
            s.categories.clear();
            if !std::mem::take(&mut s.levels).is_empty() {
                s.refs[1] = None;
            }
        } else if !new.is_xy() && from.is_xy() {
            s.categories = s.xs.drain(..).map(|x| crate::format::general(x, 8)).collect();
        }
        if from.is_round() && !new.is_round() {
            s.point_colors.clear();
            s.color = None;
        }
        if new.is_round() {
            s.color = s.color.filter(|_| !from.is_round());
        }
        if new.is_line() != from.is_line() {
            s.width = None;
            s.dashed = false;
        }
        (s.explosion, s.point_explosion) = if new.is_round() { (s.explosion, s.point_explosion) } else { (0, vec![]) };
        s.line = new != Kind::Dispersion && new != Kind::Stock || from == new && s.line;
        if !write::has_marks(new) || new == Kind::Stock || from == Kind::Stock {
            s.marker = (new == Kind::Stock).then_some(Marker { symbol: Symbol::None, ..Default::default() });
        }
        if !write::has_smooth(new) {
            s.smooth = false;
        }
        if !write::has_trends(new) || !flat {
            s.trends.clear();
            s.errors.clear();
        }
        if !new.is_xy() {
            s.errors.retain(|e| !e.horizontal);
        }
        if new.is_round() != from.is_round() {
            s.labels.percent &= new.is_round();
            s.labels.value |= s.labels.any() && !s.labels.percent;
            s.point_labels.clear();
        }
        s.labels.pos = None;
        s.point_labels.iter_mut().filter_map(|p| p.1.as_mut()).for_each(|l| l.pos = None);
        let (x, r) = (s.categories.clone(), s.refs[1].clone());
        series.push(s);
        // The sizes of the bubbles are one more series, and the other way round.
        if from == Kind::Bubbles && new != Kind::Bubbles && size_ref.is_some() && series.len() < MAX_SERIES {
            series.push(Series { name: String::new(), values: sizes.into_iter().map(Some).collect(), xs: series.last().map(|s| s.xs.clone()).unwrap_or_default(), categories: x, refs: [None, r, size_ref], line: new != Kind::Dispersion && new != Kind::Stock, ..Default::default() });
        } else if let (Some(s), Kind::Bubbles) = (series.last_mut(), new) {
            (s.sizes, s.size_ref) = (sizes, size_ref);
        }
    }
    if new == Kind::Bubbles && series.iter().all(|s| s.sizes.is_empty()) {
        let mut o: Vec<Series> = vec![];
        for (i, s) in series.into_iter().enumerate() {
            match o.last_mut().filter(|_| i % 2 == 1) {
                Some(l) => {
                    l.sizes = s.values.iter().map(|v| v.unwrap_or(0.)).collect();
                    l.size_ref = s.refs[2].clone();
                }
                None => o.push(s),
            }
        }
        o.iter_mut().filter(|s| s.sizes.is_empty()).for_each(|s| s.sizes = vec![1.; s.values.len()]);
        series = o;
    }
    g.groups = vec![first];
    if kind == COMBINED && series.len() > 1 {
        let mut last = series.split_off(series.len() - 1);
        last.iter_mut().for_each(|s| s.line = true);
        g.groups.push(Group { series: last, ..group(LINES) });
    }
    g.groups[0].series = series;
    if new.is_round() {
        (g.x, g.y) = Default::default();
    } else if was_round {
        g.y.grid = true;
    }
    if new.is_round() && g.legend.is_none() {
        g.legend = Some(Pos::Bottom);
    }
    if !g.groups.iter().any(|q| q.secondary) {
        g.y2 = Axis::default();
    }
}

/// Group and place in it of the `k`-th series.
pub fn place(g: &Chart, k: usize) -> Option<(usize, usize)> {
    let mut n = 0;
    g.groups.iter().enumerate().find_map(|(i, q)| {
        n += q.series.len();
        (k < n).then(|| (i, k + q.series.len() - n))
    })
}
/// Takes the `k`-th series to a group like `model`. Returns which one it is now.
fn regroup(g: &mut Chart, (i, j): (usize, usize), model: Group) -> usize {
    let mut s = g.groups[i].series.remove(j);
    // To find it once everything is in order.
    const MARK: &str = "\u{0}";
    let name = std::mem::replace(&mut s.name, MARK.into());
    match g.groups.iter_mut().find(|q| q.secondary == model.secondary && q.kind == model.kind) {
        Some(q) => q.series.push(s),
        None => g.groups.push(Group { series: vec![s], ..model }),
    }
    g.groups.retain(|q| !q.series.is_empty());
    // The main ones go first: that is how a file says which they are. And lines, over the rest.
    g.groups.light_sort_by_key(|q| (q.secondary, q.kind == Kind::Lines));
    let k = g.series().position(|s| s.name == MARK).unwrap_or(0);
    if let Some(s) = g.series_mut().nth(k) {
        s.name = name;
    }
    k
}
/// Measures the `k`-th series on the second axis, or on the first one again. Returns which one it
/// is now.
pub fn set_secondary(g: &mut Chart, k: usize, on: bool) -> usize {
    let Some((i, j)) = place(g, k) else { return k };
    // One series at least has to stay on the main axis.
    let q = &g.groups[i];
    if q.secondary == on || q.solid.is_some() || q.kind.is_round() || matches!(q.kind, Kind::Radar { .. } | Kind::Stock | Kind::Surface { .. }) || on && g.groups.iter().filter(|q| !q.secondary).map(|q| q.series.len()).sum::<usize>() < 2 {
        return k;
    }
    let model = Group { series: vec![], secondary: on, ..q.clone() };
    g.y2.at_end = true;
    regroup(g, (i, j), model)
}
/// Draws the `k`-th series as columns, lines or areas, whatever the others are. Returns which one
/// it is now.
pub fn set_series_kind(g: &mut Chart, k: usize, kind: Kind) -> usize {
    let mixes = |k: Kind| matches!(k, Kind::Bars { horizontal: false } | Kind::Lines | Kind::Area);
    let Some((i, j)) = place(g, k) else { return k };
    let (was, secondary) = (g.groups[i].kind, g.groups[i].secondary);
    if was == kind || g.groups[i].solid.is_some() || !mixes(was) || !mixes(kind) {
        return k;
    }
    let s = &mut g.groups[i].series[j];
    (s.width, s.dashed, s.line) = (None, false, true);
    if !write::has_marks(kind) {
        (s.marker, s.smooth) = (None, false);
    }
    s.labels.pos = None;
    let model = Group { secondary, ..group(match kind {
        Kind::Lines => LINES,
        Kind::Area => AREAS,
        _ => COLUMNS,
    }) };
    regroup(g, (i, j), Group { grouping: Grouping::No, ..model })
}

/// The letters of a new chart, that are said in the file: each program has its own when they are
/// not, and LibreOffice writes them in black and with a font that is not that of the document.
pub fn letters(theme: &Theme) -> Font {
    Font { name: Some(theme.minor.clone()).filter(|n| !n.is_empty()), color: Some(theme.chart_greys()[0]), ..Default::default() }
}
/// The vertical axis of a new chart, with its grid.
pub fn grid(theme: &Theme) -> Axis {
    let color = theme.chart_greys()[1];
    Axis { grid: true, grid_color: Some(color).filter(|c| *c != write::GRID), ..Default::default() }
}
/// A chart of that kind with some data, to start from.
pub fn sample(kind: usize, names: &[&str; 3], categories: &[&str; 4], theme: &Theme) -> Chart {
    let v = [[4.3, 2.5, 3.5, 4.5], [2.4, 4.4, 1.8, 2.8], [2., 2., 3., 5.]];
    let ohlc = [[34., 38., 36., 41.], [28., 31., 30., 35.], [32., 35., 34., 40.]];
    let xs = vec![0.7, 1.8, 2.6, 3.4];
    let alone = kind == PIE || kind >= COUNT && kind != COUNT + modern::BOXES;
    let n = if alone { 1 } else if kind == BUBBLES { 2 } else { 3 };
    let v = if kind == STOCK { ohlc } else { v };
    let series = (0..n).map(|i| Series { name: names[i].into(), categories: categories.map(String::from).to_vec(), values: v[i].iter().copied().map(Some).collect(), line: true, ..Default::default() }).collect();
    let mut g = Chart { groups: vec![Group { series, ..Default::default() }], y: grid(theme), legend: Some(Pos::Bottom), colors: theme.colors[4..10].to_vec(), font: letters(theme), ..Default::default() };
    set_kind(&mut g, kind);
    for s in g.series_mut().filter(|_| matches!(kind, SCATTER | BUBBLES)) {
        s.xs = xs.clone();
    }
    let t = data::table(&g);
    data::apply(&mut g, &t, data::SHEET);
    g
}
