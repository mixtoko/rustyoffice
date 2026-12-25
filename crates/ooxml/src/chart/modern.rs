//! The kinds of chart that Office added in 2016 (`cx:chartSpace`): waterfall, funnel, histogram,
//! Pareto, box and whisker, treemap and sunburst. Their data are read as those of any other, and
//! `plain` works out, from them, a chart of the usual kinds that looks the same: that is what is
//! drawn, and what is saved in the formats that do not have them.
use super::write as w;
use super::*;
use crate::tree::{escape, insert, Child, Elem, Tree};
use crate::Error;
use std::borrow::Cow;
use std::collections::HashMap;

/// Bytes of the names of the categories, in all the series of a chart.
const MAX_TEXT: usize = 16 << 20;
/// Bars that a histogram may have, slices of a sunburst and rows of a box chart.
const MOST: usize = 500;

#[derive(Debug, Clone, PartialEq)]
pub enum Modern {
    /// Each value goes on from where the one before ended; `totals` start from zero.
    Waterfall { totals: Vec<usize>, links: bool },
    Funnel,
    /// How many values there are in each interval.
    Histogram(Bins),
    /// From the greatest to the least, with the part of the whole they add up to. By categories,
    /// or by intervals.
    Pareto(Option<Bins>),
    Boxes { inclusive: bool, mean: bool, mean_line: bool, points: bool, outliers: bool },
    Treemap,
    Sunburst,
}
/// The intervals of a histogram: as wide as it says, as many as it says, or as many as it needs.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Bins {
    pub width: Option<f64>,
    pub count: Option<usize>,
    /// Everything up to the first one goes together, and everything over the second one.
    pub under: Option<f64>,
    pub over: Option<f64>,
    /// `[a, b)` and not `(a, b]`.
    pub left: bool,
}

/// Excel does not write where the data of these charts is, but the name of a hidden name that says it.
pub const OWN_NAME: &str = "_xlchart.";
pub fn is_own_name(n: &str) -> bool {
    n.get(..OWN_NAME.len()).is_some_and(|s| s.eq_ignore_ascii_case(OWN_NAME))
}
/// The part with the references that `of` gives instead of the names, and which name each one was.
/// `None` if there are none.
pub fn without_names(part: &[u8], of: &dyn Fn(&str) -> Option<String>) -> Option<(Vec<u8>, HashMap<String, String>)> {
    let s = std::str::from_utf8(part).ok()?;
    if !s.contains(NAMESPACE) || !names_in(s).any(|n| !n.contains('!')) {
        return None;
    }
    let mut a = Tree::read(part).ok()?;
    let mut were = HashMap::new();
    a.root.walk_mut(&mut |e| {
        if e.is("f") && e.elems().next().is_none() {
            let n = e.text().trim().to_string();
            if let Some(r) = (!n.contains('!')).then(|| of(&n)).flatten() {
                e.set_text(&r);
                were.entry(r).or_insert(n);
            }
        }
    });
    (!were.is_empty()).then(|| (a.write(), were))
}
/// The names again, where their references are still there.
pub fn with_names(part: Vec<u8>, were: &HashMap<String, String>) -> Result<Vec<u8>, Error> {
    let mut a = Tree::read(&part)?;
    let mut any = false;
    a.root.walk_mut(&mut |e| {
        if let Some(n) = e.is("f").then(|| were.get(e.text().trim())).flatten() {
            e.set_text(n);
            any = true;
        }
    });
    Ok(if any { a.write() } else { part })
}
/// What is written in the `f` of a part, without reading it whole.
pub fn names_in(part: &str) -> impl Iterator<Item = &str> {
    part.split('<').filter_map(|x| {
        let (tag, text) = x.split_once('>')?;
        let name = tag.split([' ', '\t', '\r', '\n']).next()?;
        (name.rsplit(':').next()? == "f" && !tag.ends_with('/')).then(|| text.trim())
    })
}
const LAYOUTS: [&str; 6] = ["waterfall", "funnel", "clusteredColumn", "boxWhisker", "treemap", "sunburst"];
/// Which chart parts can be drawn. Of a map, or of whatever comes after, what the file has for the
/// programs that do not know it has to be shown.
#[derive(Default)]
pub struct Known(HashMap<String, bool>);
impl Known {
    pub fn shows(&mut self, part: &str, read: impl FnOnce() -> Option<Vec<u8>>) -> bool {
        if let Some(k) = self.0.get(part) {
            return *k;
        }
        let k = read().is_some_and(|b| {
            let s = String::from_utf8_lossy(&b);
            !s.contains(NAMESPACE) || s.split("layoutId=").skip(1).any(|x| LAYOUTS.iter().any(|l| x.get(1..).is_some_and(|x| x.strip_prefix(l).is_some_and(|x| x.starts_with(['"', '\''])))))
        });
        self.0.insert(part.into(), k);
        k
    }
}

pub fn is_modern(n: &Node) -> bool {
    n.is("chartSpace") && n.child("chartData").is_some()
}

fn yes(v: Option<&str>) -> bool {
    matches!(v, Some("1" | "true"))
}
/// A number as an attribute or as the text of the element.
fn number(n: &Node, k: &str) -> Option<f64> {
    let e = n.child(k)?;
    e.attr("val").unwrap_or(&e.text).trim().parse::<f64>().ok().filter(|x| x.is_finite())
}
fn said(tx: &Node) -> Option<String> {
    if tx.child("rich").is_some() {
        return Some(dml_text(tx).trim().to_string()).filter(|s| !s.is_empty());
    }
    Some(tx.path(&["txData", "v"])?.text.trim().to_string()).filter(|s| !s.is_empty())
}
fn source(e: &Node) -> Option<String> {
    e.child("f").map(|f| f.text.trim().to_string()).filter(|f| !f.is_empty())
}
/// The points of a level, by position, up to the last one there is. Several series may have the same
/// data: `left` are the places for all of them.
fn level<'a>(l: &'a Node, left: &mut usize) -> Vec<Option<&'a str>> {
    let mut v = vec![];
    for p in l.all_items("pt") {
        let Some(i) = p.num::<usize>("idx").filter(|i| *i < MAX_POINTS && *i < v.len() + *left) else { continue };
        if i >= v.len() {
            *left -= i + 1 - v.len();
            v.resize(i + 1, None);
        }
        v[i] = Some(p.text.as_ref());
    }
    v
}
fn label_place(p: Option<&str>) -> Option<LabelPos> {
    Some(match p? {
        "ctr" => LabelPos::Center,
        "inEnd" => LabelPos::InsideEnd,
        "inBase" => LabelPos::InsideBase,
        "outEnd" => LabelPos::Outside,
        "t" => LabelPos::Top,
        "b" => LabelPos::Bottom,
        "l" => LabelPos::Left,
        "r" => LabelPos::Right,
        _ => return None,
    })
}
fn labels(d: &Node, theme: &Theme) -> Labels {
    let v = d.child("visibility");
    let shown = |k: &str| v.is_some_and(|v| yes(v.attr(k)));
    let format = d.child("numFmt").filter(|f| !yes(f.attr("sourceLinked"))).and_then(|f| f.attr("formatCode"));
    Labels {
        value: v.is_none_or(|v| v.attr("value").is_none_or(|x| yes(Some(x)))),
        category: shown("categoryName"),
        series: shown("seriesName"),
        pos: label_place(d.attr("pos")),
        format: format.map(Into::into),
        separator: d.child("separator").map(|s| s.text.to_string()).filter(|s| !s.is_empty() && s.len() < 20),
        font: Font::of(d, theme),
        ..Default::default()
    }
}
fn axis(a: &Node, theme: &Theme) -> Axis {
    let scale = a.child("valScaling");
    let limit = |k: &str| scale.and_then(|s| s.num::<f64>(k)).filter(|x| x.is_finite());
    let marks = |k: &str| match a.child(k).map(|m| m.attr("type")) {
        Some(Some("in")) => Marks::In,
        Some(Some("cross")) => Marks::Cross,
        Some(Some("none")) | None => Marks::None,
        _ => Marks::Out,
    };
    let percent = a.child("units").and_then(|u| u.attr("unit")) == Some("percentage");
    Axis {
        title: a.child("title").and_then(|t| t.child("tx")).and_then(said),
        title_font: a.child("title").map(|t| Font::of(t, theme)).unwrap_or_default(),
        font: Font::of(a, theme),
        min: limit("min"),
        max: limit("max"),
        step: limit("majorUnit").filter(|v| *v > 0.),
        minor_step: limit("minorUnit").filter(|v| *v > 0.),
        format: a.child("numFmt").and_then(|f| f.attr("formatCode")).filter(|c| *c != "General").map(Into::into).or(percent.then(|| "0%".into())),
        linked: a.child("numFmt").is_some_and(|f| yes(f.attr("sourceLinked")) && f.attr("formatCode").is_some_and(|c| c != "General")),
        grid: a.child("majorGridlines").is_some(),
        minor_grid: a.child("minorGridlines").is_some(),
        grid_color: a.path(&["majorGridlines", "spPr", "ln", "solidFill"]).and_then(|f| theme.color_dml(f)),
        hidden: yes(a.attr("hidden")),
        ticks: if a.child("tickLabels").is_some() { Ticks::Next } else { Ticks::None },
        marks: marks("majorTickMarks"),
        minor_marks: marks("minorTickMarks"),
        line: painted(a.path(&["spPr", "ln"]), theme),
        ..Default::default()
    }
}
fn bins(b: &Node) -> Bins {
    let limit = |k: &str| b.num::<f64>(k).filter(|x| x.is_finite());
    Bins {
        width: number(b, "binSize").filter(|w| *w > 0.),
        count: number(b, "binCount").filter(|n| *n >= 1.).map(|n| n.min(MOST as f64) as usize),
        under: limit("underflow"),
        over: limit("overflow"),
        left: b.attr("intervalClosed") == Some("l"),
    }
}

pub fn read(n: &Node, theme: &Theme) -> Chart {
    let mut g = Chart { colors: theme.colors[4..10].to_vec(), area: look(n.child("spPr"), theme), font: Font::of(n, theme), ..Default::default() };
    let Some((c, area)) = n.child("chart").and_then(|c| Some((c, c.child("plotArea")?))) else { return g };
    if let Some(t) = c.child("title") {
        g.title = t.child("tx").and_then(said);
        g.title_ref = t.path(&["tx", "txData"]).and_then(source).filter(|_| g.title.is_some());
        g.title_font = Font::of(t, theme);
    }
    g.no_title = c.child("title").is_none();
    if let Some(l) = c.child("legend") {
        g.legend_font = Font::of(l, theme);
        g.legend = Some(match l.attr("pos") {
            Some("l") => Pos::Left,
            Some("t") => Pos::Top,
            Some("b") => Pos::Bottom,
            _ => Pos::Right,
        });
    }
    let Some(region) = area.child("plotAreaRegion") else { return g };
    g.wall = look(region.path(&["plotSurface", "spPr"]), theme);
    let axes: Vec<&Node> = area.all_items("axis").collect();
    let mut values = axes.iter().filter(|a| a.child("valScaling").is_some());
    if let Some(a) = axes.iter().find(|a| a.child("catScaling").is_some()) {
        g.x = axis(a, theme);
    }
    if let Some(a) = values.next() {
        g.y = axis(a, theme);
    }
    if let Some(a) = values.next() {
        g.y2 = axis(a, theme);
    }
    let pareto = region.all_items("series").any(|s| s.attr("layoutId") == Some("paretoLine") && !yes(s.attr("hidden")));
    let data: Vec<&Node> = n.child("chartData").into_iter().flat_map(|d| d.all_items("data")).collect();
    let mut q = Group { gap: axes.iter().find_map(|a| a.child("catScaling")?.num::<f64>("gapWidth")).map_or(50, |w| (w * 100.).clamp(0., 500.) as u32), ..Default::default() };
    let (mut left, mut texts, mut bytes) = (MAX_ALL, MAX_ALL, MAX_TEXT);
    for (i, s) in region.all_items("series").enumerate() {
        if q.series.len() >= MAX_SERIES || left == 0 {
            break;
        }
        let layout = s.child("layoutPr");
        let part = |k: &str| layout.and_then(|l| l.child(k));
        let seen = |k: &str, usual: bool| part("visibility").and_then(|v| v.attr(k)).map_or(usual, |v| yes(Some(v)));
        let kind = match s.attr("layoutId").unwrap_or("") {
            "waterfall" => Modern::Waterfall { totals: part("subtotals").into_iter().flat_map(|t| t.all_items("idx")).filter_map(|x| x.num::<usize>("val")).take(MAX_POINTS).collect(), links: seen("connectorLines", true) },
            "funnel" => Modern::Funnel,
            "clusteredColumn" => {
                let b = part("binning").map(bins);
                if pareto { Modern::Pareto(b) } else { Modern::Histogram(b.unwrap_or_default()) }
            }
            "boxWhisker" => Modern::Boxes {
                inclusive: part("statistics").and_then(|t| t.attr("quartileMethod")) == Some("inclusive"),
                mean: seen("meanMarker", true),
                mean_line: seen("meanLine", false),
                points: seen("nonoutliers", false),
                outliers: seen("outliers", true),
            },
            "treemap" => Modern::Treemap,
            "sunburst" => Modern::Sunburst,
            "paretoLine" => continue,
            _ => {
                g.warnings.push("gráfico de un tipo no compatible".into());
                continue;
            }
        };
        if yes(s.attr("hidden")) {
            continue;
        }
        g.modern.get_or_insert(kind);
        let of = s.child("dataId").and_then(|d| d.attr("val"));
        let d = data.iter().find(|d| d.attr("id") == of);
        let text = d.and_then(|d| d.child("strDim"));
        let amount = d.and_then(|d| d.all_items("numDim").find(|x| x.attr("type") != Some("colorVal")));
        let mut level_text = |l: &Node| {
            let short = |t: Option<&str>| {
                let t = t.filter(|t| t.len() <= bytes).unwrap_or("");
                bytes -= t.len();
                t.to_string()
            };
            level(l, &mut texts).into_iter().map(short).collect::<Vec<_>>()
        };
        let mut names = text.into_iter().flat_map(|t| t.all_items("lvl")).take(8).map(&mut level_text);
        let categories = names.next().unwrap_or_default();
        let values: Vec<Option<f64>> = amount.and_then(|x| x.child("lvl")).map(|l| level(l, &mut left).into_iter().map(|t| t?.trim().parse().ok().filter(|x: &f64| x.is_finite())).collect()).unwrap_or_default();
        let shown = s.child("dataLabels");
        let mut point_labels: Vec<(usize, Option<Labels>)> = shown.into_iter().flat_map(|d| d.children.iter()).filter_map(|e| {
            let i = e.num::<usize>("idx").filter(|i| *i < MAX_POINTS)?;
            Some((i, if e.is("dataLabel") { Some(labels(e, theme)) } else if e.is("dataLabelHidden") { None } else { return None }))
        }).collect();
        point_labels.light_sort_by_key(|p| p.0);
        let mut point_colors: Vec<(usize, Color)> = s.all_items("dataPt").filter_map(|p| Some((p.num::<usize>("idx").filter(|i| *i < MAX_POINTS)?, color_of(p.child("spPr"), theme)?))).collect();
        point_colors.light_sort_by_key(|p| p.0);
        q.series.push(Series {
            name: s.child("tx").and_then(said).unwrap_or_default(),
            color: color_of(s.child("spPr"), theme),
            point_colors,
            categories,
            levels: names.collect(),
            values,
            labels: shown.map(|d| labels(d, theme)).unwrap_or_default(),
            point_labels,
            refs: [s.path(&["tx", "txData"]).and_then(source), text.and_then(source), amount.and_then(source)],
            origin: Some(i),
            ..Default::default()
        });
    }
    if q.series.iter().all(|s| s.values.is_empty()) {
        g.warnings.push("gráfico sin datos guardados".into());
    }
    g.groups.push(q);
    g
}

impl Chart {
    /// The same chart with the usual kinds, if it is one of these.
    pub fn plain(&self) -> Cow<'_, Chart> {
        let Some(m) = &self.modern else { return Cow::Borrowed(self) };
        let mut g = Chart { modern: None, groups: vec![], ..self.clone() };
        let none = Series::default();
        let q = self.groups.first();
        let s = q.and_then(|q| q.series.first()).unwrap_or(&none);
        let gap = q.map_or(50, |q| q.gap);
        g.no_title |= g.title.is_none();
        // Their names are always at the bottom, also with values under zero.
        if g.x.ticks == Ticks::Next {
            g.x.ticks = Ticks::Low;
        }
        match m {
            Modern::Waterfall { totals, links } => {
                waterfall(&mut g, s, gap, totals);
                if *links {
                    g.groups[0].links = steps(s, totals).iter().map(|x| x.1).collect();
                }
            }
            Modern::Funnel => funnel(&mut g, s, gap),
            Modern::Histogram(b) => {
                let (names, count) = b.count(&s.values);
                columns(&mut g, s, gap, names, count);
            }
            Modern::Pareto(b) => pareto(&mut g, s, gap, b.as_ref()),
            Modern::Boxes { .. } => boxes(&mut g, q.map_or(&[][..], |q| &q.series), gap, m),
            Modern::Treemap | Modern::Sunburst => sunburst(&mut g, s),
        }
        // What is computed is in no cell.
        for s in g.series_mut() {
            (s.refs, s.origin) = ([None, None, None], None);
        }
        Cow::Owned(g)
    }
}

/// Columns of one series, with what the original one looked like.
fn columns(g: &mut Chart, s: &Series, gap: u32, categories: Vec<String>, values: Vec<Option<f64>>) {
    let one = Series { categories, values, levels: vec![], ..s.clone() };
    g.groups.push(Group { gap, series: vec![one], ..Default::default() });
}

/// Something from `a` to `b` in a pile that starts at zero: what goes over it and under it.
fn split(a: f64, b: f64) -> (f64, f64) {
    let (lo, hi) = (a.min(b), a.max(b));
    ((hi.max(0.) - lo.max(0.)), (lo.min(0.) - hi.min(0.)))
}

/// How it goes up and down: from where to where each column goes.
pub fn steps(s: &Series, totals: &[usize]) -> Vec<(f64, f64)> {
    let all: std::collections::HashSet<usize> = totals.iter().copied().collect();
    let mut at = 0.;
    s.values.iter().enumerate().map(|(i, v)| {
        let from = if all.contains(&i) { 0. } else { at };
        at = from + v.unwrap_or(0.);
        (from, at)
    }).collect()
}
fn waterfall(g: &mut Chart, s: &Series, gap: u32, totals: &[usize]) {
    let steps = steps(s, totals);
    let n = steps.len();
    let mut totals = totals.to_vec();
    totals.light_sort_by_key(|x| *x);
    // Up, down and total: the colours of the first, second and third, as Excel does.
    let of = |i: usize| if totals.binary_search(&i).is_ok() { 2 } else if s.values[i].unwrap_or(0.) < 0. { 1 } else { 0 };
    let names = [ooxml_word(0), ooxml_word(1), ooxml_word(2)];
    let column = |f: &dyn Fn(usize) -> f64| (0..n).map(|i| Some(f(i)).filter(|v| *v != 0.)).collect::<Vec<_>>();
    let empty = |v: &[Option<f64>]| v.iter().all(Option::is_none);
    let labels: std::collections::HashMap<usize, &Option<Labels>> = s.point_labels.iter().map(|p| (p.0, &p.1)).collect();
    let mut out = vec![];
    // What is under each piece is not seen.
    for up in [true, false] {
        let v = column(&|i| if up { steps[i].0.min(steps[i].1).max(0.) } else { steps[i].0.max(steps[i].1).min(0.) });
        if !empty(&v) {
            out.push(Series { values: v, hollow: true, unlisted: true, ..Default::default() });
        }
    }
    for (k, name) in names.iter().enumerate() {
        let piece = |i: usize| if of(i) == k { split(steps[i].0, steps[i].1) } else { (0., 0.) };
        let (over, under) = (column(&|i| piece(i).0), column(&|i| piece(i).1));
        let both = [&over, &under].map(|v| !empty(v));
        for (v, other) in [(over, false), (under, both[0])] {
            if empty(&v) && (other || both[1] || !(0..n).any(|i| of(i) == k)) {
                continue;
            }
            // The label says what was there, once: on what goes over zero, if anything does.
            let own = |i: usize| labels.get(&i).map_or(Some(&s.labels), |l| l.as_ref()).filter(|l| l.any());
            let point_labels = (0..n).filter(|i| of(*i) == k).filter(|i| if other { piece(*i).0 == 0. } else { v[*i].is_some() }).take(2_000).filter_map(|i| {
                let l = own(i)?;
                Some((i, Some(written_label(l, s, i))))
            }).collect();
            out.push(Series {
                name: name.clone(),
                color: Some(g.palette(k)),
                point_colors: s.point_colors.iter().filter(|p| p.0 < n && of(p.0) == k).copied().collect(),
                values: v,
                unlisted: other,
                point_labels,
                ..Default::default()
            });
        }
    }
    if let Some(f) = out.first_mut() {
        f.categories = s.categories.clone();
        f.levels = s.levels.clone();
    }
    for o in out.iter_mut().skip(1) {
        o.categories = s.categories.clone();
    }
    g.groups.push(Group { gap, overlap: 100, grouping: Grouping::Yes, series: out, ..Default::default() });
}
fn ooxml_word(k: usize) -> String {
    match k {
        0 => crate::word("Aumento").to_string(),
        1 => crate::word("Disminución").to_string(),
        _ => crate::word("Total").to_string(),
    }
}
/// A label that says the number of the data, and not that of the piece that is drawn.
fn written_label(l: &Labels, s: &Series, i: usize) -> Labels {
    let v = s.values.get(i).copied().flatten().unwrap_or(0.);
    let mut v = match l.format.as_deref().map(Format::parse) {
        Some(f) => f.number(v, false).text.to_string(),
        None => Format::parse("General").number(v, false).text.to_string(),
    };
    if !l.value {
        v.clear();
    }
    // No more is drawn, and the same name may be in many labels.
    let short = |t: &str| t.chars().take(200).collect::<String>();
    let parts = [l.series.then(|| short(&s.name)), l.category.then(|| s.categories.get(i).map(|t| short(t)).unwrap_or_default()), Some(v)];
    let text = parts.into_iter().flatten().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(l.separator.as_deref().unwrap_or(", "));
    Labels { value: true, category: false, series: false, text: vec![Bit::Text(text)], pos: l.pos.filter(|p| *p != LabelPos::Outside), ..l.clone() }
}

fn funnel(g: &mut Chart, s: &Series, gap: u32) {
    let most = s.values.iter().flatten().fold(0f64, |a, v| a.max(v.abs()));
    let side = s.values.iter().map(|v| Some((most - v.unwrap_or(0.).abs()) / 2.)).collect();
    let categories = s.categories.clone();
    let blank = Series { categories, values: side, hollow: true, unlisted: true, ..Default::default() };
    // It is the first one, whatever goes before it to hold it.
    let mut seen = Series { values: s.values.iter().map(|v| v.map(f64::abs)).collect(), levels: vec![], color: Some(s.color.unwrap_or_else(|| g.palette(0))), ..s.clone() };
    if seen.labels.any() && seen.labels.pos.is_none() {
        seen.labels.pos = Some(LabelPos::Center);
    }
    g.x.reversed = true;
    (g.y.hidden, g.y.grid, g.y.min, g.y.max) = (true, false, Some(0.), Some(most).filter(|m| *m > 0.));
    g.groups.push(Group { kind: Kind::Bars { horizontal: true }, gap, overlap: 100, grouping: Grouping::Yes, series: vec![blank, seen], ..Default::default() });
}

impl Bins {
    /// The names of the intervals and how many values there are in each.
    pub fn count(&self, v: &[Option<f64>]) -> (Vec<String>, Vec<Option<f64>>) {
        let v: Vec<f64> = v.iter().flatten().copied().collect();
        let (lo, hi) = v.iter().fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
        if v.is_empty() || !(hi - lo).is_finite() {
            return (vec![], vec![]);
        }
        let n = v.len() as f64;
        let under = self.under.filter(|u| *u >= lo);
        let over = self.over.filter(|o| *o < hi && under.is_none_or(|u| u < *o));
        let (from, to) = (under.unwrap_or(lo), over.unwrap_or(hi));
        // Scott's rule, as Excel says it does.
        let width = self.width.or(self.count.map(|c| (to - from) / c.saturating_sub(under.is_some() as usize + over.is_some() as usize).max(1) as f64)).unwrap_or_else(|| {
            let mean = v.iter().sum::<f64>() / n;
            let deviation = (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.).max(1.)).sqrt();
            let w = 3.49 * deviation / n.cbrt();
            // With two digits, as it writes them.
            let p = 10f64.powf(w.log10().floor() - 1.);
            if w > 0. && p > 0. { (w / p).round() * p } else { 0. }
        });
        let width = if width.is_finite() && width > 0. { width } else { 1. };
        let bars = (((to - from) / width - 1e-9).ceil().max(1.)).min(MOST as f64) as usize;
        let edge = |i: usize| from + i as f64 * width;
        let mut count = vec![0.; bars];
        let (mut below, mut above) = (0., 0.);
        for x in v {
            if under.is_some_and(|u| if self.left { x < u } else { x <= u }) {
                below += 1.;
            } else if over.is_some_and(|o| if self.left { x >= o } else { x > o }) {
                above += 1.;
            } else {
                let at = (x - from) / width;
                let k = if self.left { (at + 1e-9).floor() } else { (at - 1e-9).ceil() - 1. };
                count[(k.max(0.) as usize).min(bars - 1)] += 1.;
            }
        }
        // As many digits as it takes to tell one from the next.
        let digits = (1 - width.log10().floor() as i32).clamp(0, 10) as usize;
        let t = |x: f64| {
            let s = format!("{x:.digits$}");
            let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
            let s = if s == "-0" { "0" } else { s };
            Format::parse("General").number(s.parse().unwrap_or(x), false).text.to_string()
        };
        let mut names = vec![];
        let mut out = vec![];
        if let Some(u) = under {
            names.push(format!("{} {}", if self.left { "<" } else { "≤" }, t(u)));
            out.push(Some(below));
        }
        for (i, c) in count.into_iter().enumerate() {
            // The first one, or the last, has both ends.
            let (a, b) = if self.left { ('[', if i + 1 == bars && over.is_none() { ']' } else { ')' }) } else { (if i == 0 && under.is_none() { '[' } else { '(' }, ']') };
            let end = over.filter(|_| i + 1 == bars).unwrap_or(edge(i + 1));
            names.push(format!("{a}{}; {}{b}", t(edge(i)), t(end)));
            out.push(Some(c));
        }
        if let Some(o) = over {
            names.push(format!("{} {}", if self.left { "≥" } else { ">" }, t(o)));
            out.push(Some(above));
        }
        (names, out)
    }
}

fn pareto(g: &mut Chart, s: &Series, gap: u32, b: Option<&Bins>) {
    let mut v: Vec<(String, f64)> = match b {
        Some(b) => {
            let (names, count) = b.count(&s.values);
            names.into_iter().zip(count).map(|(n, c)| (n, c.unwrap_or(0.))).collect()
        }
        None => {
            // The same category twice counts together.
            let mut at = std::collections::HashMap::new();
            let mut v: Vec<(String, f64)> = vec![];
            for (i, x) in s.values.iter().enumerate() {
                let n = s.categories.get(i).cloned().unwrap_or_else(|| (i + 1).to_string());
                let k = *at.entry(n.clone()).or_insert_with(|| {
                    v.push((n, 0.));
                    v.len() - 1
                });
                v[k].1 += x.unwrap_or(0.);
            }
            v
        }
    };
    v.light_sort_by(|a, b| b.1.total_cmp(&a.1));
    let whole: f64 = v.iter().map(|x| x.1.max(0.)).sum();
    let mut sum = 0.;
    let part = v.iter().map(|x| {
        sum += x.1.max(0.);
        Some(if whole > 0. { sum / whole } else { 0. })
    }).collect();
    let names: Vec<String> = v.iter().map(|x| x.0.clone()).collect();
    let line = Series { name: "%".into(), color: Some(g.palette(1)), categories: names.clone(), values: part, line: true, unlisted: true, marker: Some(Marker { symbol: Symbol::None, ..Default::default() }), ..Default::default() };
    columns(g, s, gap, names, v.into_iter().map(|x| Some(x.1)).collect());
    g.groups[0].series[0].point_colors.clear();
    g.groups[0].series[0].point_labels.clear();
    (g.y2.min, g.y2.max) = (Some(0.), Some(1.));
    g.y2.format.get_or_insert_with(|| "0%".into());
    g.groups.push(Group { kind: Kind::Lines, secondary: true, series: vec![line], ..Default::default() });
}

/// The five numbers of a box, its mean and what is too far from it.
pub struct FiveNumbers {
    pub low: f64,
    pub quarter: f64,
    pub half: f64,
    pub three: f64,
    pub high: f64,
    pub mean: f64,
    pub far: Vec<f64>,
}
pub fn five_numbers(mut v: Vec<f64>, inclusive: bool) -> Option<FiveNumbers> {
    v.light_sort_by(f64::total_cmp);
    let n = v.len();
    if n == 0 {
        return None;
    }
    let at = |q: f64| {
        let k = if inclusive { q * (n - 1) as f64 } else { (q * (n + 1) as f64 - 1.).clamp(0., (n - 1) as f64) };
        let i = k.floor() as usize;
        v[i] + (v[(i + 1).min(n - 1)] - v[i]) * (k - i as f64)
    };
    let (quarter, half, three) = (at(0.25), at(0.5), at(0.75));
    let reach = 1.5 * (three - quarter);
    let near = |x: &f64| *x >= quarter - reach && *x <= three + reach;
    let inside = || v.iter().copied().filter(|x| near(x));
    Some(FiveNumbers {
        low: inside().next().unwrap_or(quarter).min(quarter),
        high: inside().next_back().unwrap_or(three).max(three),
        mean: v.iter().sum::<f64>() / n as f64,
        far: v.iter().copied().filter(|x| !near(x)).collect(),
        quarter,
        half,
        three,
    })
}
fn boxes(g: &mut Chart, all: &[Series], gap: u32, m: &Modern) {
    let Modern::Boxes { inclusive, mean, mean_line, points, outliers } = *m else { return };
    // Each category with a box for each series.
    let mut names: Vec<&str> = vec![];
    let mut seen = std::collections::HashSet::new();
    for s in all {
        for i in 0..s.values.len() {
            let n = s.categories.get(i).map_or("", String::as_str);
            if names.len() < MOST && seen.insert(n) {
                names.push(n);
            }
        }
    }
    if all.is_empty() {
        return;
    }
    let several = all.len() > 1;
    let (mut categories, mut outer, mut found) = (vec![], vec![], vec![]);
    let mut by: Vec<std::collections::HashMap<&str, Vec<f64>>> = all.iter().map(|s| {
        let mut h = std::collections::HashMap::<&str, Vec<f64>>::new();
        for (i, v) in s.values.iter().enumerate() {
            if let Some(v) = v {
                h.entry(s.categories.get(i).map_or("", String::as_str)).or_default().push(*v);
            }
        }
        h
    }).collect();
    for n in &names {
        for (k, s) in all.iter().enumerate() {
            if found.len() >= MOST {
                break;
            }
            categories.push(if several { s.name.clone() } else { n.to_string() });
            outer.push(if k == 0 { n.to_string() } else { String::new() });
            let v = by[k].remove(n).unwrap_or_default();
            found.push((k, five_numbers(v.clone(), inclusive), v));
        }
    }
    let n = found.len();
    let color = |k: usize| all[k].color.unwrap_or_else(|| g.palette(k));
    let colors: Vec<(usize, Color)> = found.iter().enumerate().map(|(i, f)| (i, color(f.0))).collect();
    let column = |f: &dyn Fn(&FiveNumbers) -> f64| found.iter().map(|x| x.1.as_ref().map(f)).collect::<Vec<Option<f64>>>();
    let mut piles = vec![];
    // Over zero the boxes are piled from the bottom, and under it from the top.
    let hidden = |v| Series { values: v, hollow: true, unlisted: true, ..Default::default() };
    let shown = |v| Series { values: v, point_colors: colors.clone(), color: Some(color(0)), edge: Some(0x404040), unlisted: true, ..Default::default() };
    piles.push(hidden(column(&|b| b.quarter.max(0.))));
    piles.push(shown(column(&|b| split(b.quarter, b.half).0)));
    piles.push(shown(column(&|b| split(b.half, b.three).0)));
    if found.iter().any(|f| f.1.as_ref().is_some_and(|b| b.quarter < 0.)) {
        piles.push(hidden(column(&|b| b.three.min(0.))));
        piles.push(shown(column(&|b| split(b.half, b.three).1)));
        piles.push(shown(column(&|b| split(b.quarter, b.half).1)));
    }
    let whisker = |v: Vec<Option<f64>>, up: bool, size: Vec<Option<f64>>| Series {
        values: v,
        unlisted: true,
        color: Some(0x404040),
        marker: Some(Marker { symbol: Symbol::None, ..Default::default() }),
        errors: vec![ErrorBars { horizontal: false, plus: up, minus: !up, cap: true, size: if up { ErrorSize::Custom(size, vec![]) } else { ErrorSize::Custom(vec![], size) }, color: Some(0x404040) }],
        ..Default::default()
    };
    let mut lines = vec![whisker(column(&|b| b.three), true, column(&|b| b.high - b.three)), whisker(column(&|b| b.quarter), false, column(&|b| b.quarter - b.low))];
    // LibreOffice does not make room for the ends of the whiskers unless there is something there.
    for v in [column(&|b| b.high), column(&|b| b.low)] {
        lines.push(Series { hollow: true, errors: vec![], ..whisker(v, true, vec![]) });
    }
    let dots = |v: Vec<Option<f64>>, symbol: Symbol| Series { values: v, unlisted: true, color: Some(0x404040), marker: Some(Marker { symbol, size: Some(5.), color: None }), ..Default::default() };
    if mean {
        lines.push(dots(column(&|b| b.mean), Symbol::X));
    }
    if mean_line && !several && n > 1 {
        lines.push(Series { line: true, marker: Some(Marker { symbol: Symbol::None, ..Default::default() }), ..dots(column(&|b| b.mean), Symbol::None) });
    }
    let mut loose: Vec<Vec<f64>> = found.iter().map(|(_, b, v)| {
        let Some(b) = b else { return vec![] };
        let mut o = if outliers { b.far.clone() } else { vec![] };
        if points {
            o.extend(v.iter().filter(|x| **x >= b.low && **x <= b.high));
        }
        o
    }).collect();
    for _ in 0..40 {
        let v: Vec<Option<f64>> = loose.iter_mut().map(Vec::pop).collect();
        if v.iter().all(Option::is_none) {
            break;
        }
        lines.push(dots(v, Symbol::Circle));
    }
    for (i, s) in piles.iter_mut().chain(&mut lines).enumerate() {
        s.categories = categories.clone();
        if several && i == 0 {
            s.levels = vec![outer.clone()];
        }
    }
    debug_assert!(categories.len() == n);
    // One of each series for the legend.
    g.groups.push(Group { gap, overlap: 100, grouping: Grouping::Yes, series: piles, ..Default::default() });
    g.groups.push(Group { kind: Kind::Lines, markers: true, series: lines, ..Default::default() });
    if !several {
        g.legend = None;
    }
}

/// A leaf or a branch of a treemap or a sunburst: its name, what it adds up to, which of the
/// first ones it hangs from and those that hang from it.
#[derive(Debug, Default)]
pub struct Branch {
    pub name: String,
    pub size: f64,
    /// The point it is, if it is one.
    pub point: Option<usize>,
    pub inside: Vec<Branch>,
}
impl Branch {
    /// The colour of its point or, if it has several inside, of the first of them with one.
    pub fn own_color(&self, s: &Series) -> Option<Color> {
        self.point.and_then(|p| s.point_color(p)).or_else(|| self.inside.iter().find_map(|b| b.own_color(s)))
    }
}
/// The categories by levels, as a tree. Each level says a name only where it changes.
pub fn tree(s: &Series) -> Vec<Branch> {
    let mut out: Vec<Branch> = vec![];
    let mut now: Vec<String> = vec![];
    for (i, v) in s.values.iter().enumerate().take(MOST * 4) {
        let mut path: Vec<String> = vec![];
        let mut new = false;
        // From the root to the leaf.
        for (k, l) in s.levels.iter().rev().enumerate() {
            let t = l.get(i).map_or("", String::as_str);
            if !t.is_empty() {
                new |= now.get(k).is_none_or(|n| n != t);
                path.push(t.to_string());
            } else {
                path.push(if new { String::new() } else { now.get(k).cloned().unwrap_or_default() });
            }
        }
        now = path.clone();
        path.push(s.categories.get(i).cloned().unwrap_or_default());
        while path.last().is_some_and(String::is_empty) {
            path.pop();
        }
        let size = v.unwrap_or(0.).max(0.);
        if size <= 0. {
            continue;
        }
        if path.is_empty() {
            path.push((i + 1).to_string());
        }
        let mut at = &mut out;
        let last = path.len() - 1;
        for (k, name) in path.into_iter().enumerate() {
            let j = match at.iter().position(|b| b.name == name && k < last) {
                Some(j) => j,
                None => {
                    at.push(Branch { name, point: (k == last).then_some(i), ..Default::default() });
                    at.len() - 1
                }
            };
            at[j].size += size;
            at = &mut at[j].inside;
        }
    }
    sort(&mut out);
    out
}
/// The greatest ones first, as Office does.
fn sort(v: &mut [Branch]) {
    v.light_sort_by(|a, b| b.size.total_cmp(&a.size));
    for b in v {
        sort(&mut b.inside);
    }
}

fn sunburst(g: &mut Chart, s: &Series) {
    let t = tree(s);
    let mut rings: Vec<Vec<(String, f64, Option<Color>)>> = vec![vec![]; s.levels.len() + 1];
    fn go(v: &[Branch], k: usize, color: &dyn Fn(usize, &Branch) -> Color, of: Option<Color>, rings: &mut [Vec<(String, f64, Option<Color>)>]) {
        for (i, b) in v.iter().enumerate() {
            let c = of.unwrap_or_else(|| color(i, b));
            let Some(r) = rings.get_mut(k) else { return };
            r.push((b.name.clone(), b.size, Some(c)));
            if b.inside.is_empty() {
                // Nothing further out.
                rings[k + 1..].iter_mut().for_each(|r| r.push((String::new(), b.size, None)));
            } else {
                go(&b.inside, k + 1, color, Some(c), rings);
            }
        }
    }
    let first = |i: usize, b: &Branch| b.own_color(s).unwrap_or_else(|| g.palette(i));
    go(&t, 0, &first, None, &mut rings);
    rings.retain(|r| r.iter().any(|x| x.2.is_some()));
    let label = |i: usize, name: &str, size: f64| {
        let l = s.labels.clone();
        let value = l.value.then(|| written_label(&Labels { category: false, series: false, ..l.clone() }, &Series { values: vec![Some(size)], ..Default::default() }, 0)).and_then(|l| if let Some(Bit::Text(t)) = l.text.first() { Some(t.clone()) } else { None });
        let text = [l.category.then(|| name.to_string()), value].into_iter().flatten().collect::<Vec<_>>().join(l.separator.as_deref().unwrap_or(", "));
        (i, Some(Labels { value: true, category: false, series: false, text: vec![Bit::Text(text)], pos: None, ..l }))
    };
    let series: Vec<Series> = rings.iter().map(|r| Series {
        name: s.name.clone(),
        categories: r.iter().map(|x| x.0.clone()).collect(),
        values: r.iter().map(|x| Some(x.1)).collect(),
        point_colors: r.iter().enumerate().filter_map(|(i, x)| Some((i, x.2?))).collect(),
        hollow_points: r.iter().enumerate().filter(|x| x.1 .2.is_none()).map(|x| x.0).collect(),
        point_labels: if s.labels.any() { r.iter().enumerate().filter(|x| x.1 .2.is_some()).map(|(i, x)| label(i, &x.0, x.1)).collect() } else { vec![] },
        ..Default::default()
    }).collect();
    let several = series.len() > 1;
    // What the legend lists are the slices of the first ring.
    g.groups.push(Group { kind: Kind::Circular { stub: several }, vary: true, hole: if several { 15 } else { 0 }, series, ..Default::default() });
}

// ---------- Writing ----------

pub const NAMESPACE: &str = "http://schemas.microsoft.com/office/drawing/2014/chartex";
pub const CONTENT_TYPE: &str = "application/vnd.ms-office.chartex+xml";
/// The kind of its relationship.
pub const RELATIONSHIP: &str = "http://schemas.microsoft.com/office/2014/relationships/chartEx";
/// What a program has to know to show each kind, for the choice in the drawing.
pub fn needs(m: &Modern) -> (&'static str, &'static str) {
    match m {
        Modern::Funnel => ("cx2", "http://schemas.microsoft.com/office/drawing/2015/10/21/chartex"),
        _ => ("cx1", "http://schemas.microsoft.com/office/drawing/2015/9/8/chartex"),
    }
}
/// What goes in a drawing where another chart would have its `graphicFrame`: that `frame` for the
/// programs that know these, and a text for the rest. `p` is the prefix of the drawing.
pub fn alternate(m: &Modern, p: &str, frame: &str, size: (i64, i64)) -> String {
    let (short, uri) = needs(m);
    let text = escape(&crate::word("Este gráfico no está disponible en esta versión de Excel.")).to_string();
    format!(
        "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:{short}=\"{uri}\" Requires=\"{short}\">{frame}</mc:Choice><mc:Fallback><{p}:sp macro=\"\" textlink=\"\"><{p}:nvSpPr><{p}:cNvPr id=\"0\" name=\"\"/><{p}:cNvSpPr><a:spLocks noTextEdit=\"1\"/></{p}:cNvSpPr></{p}:nvSpPr><{p}:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:solidFill><a:prstClr val=\"white\"/></a:solidFill><a:ln w=\"1\"><a:solidFill><a:prstClr val=\"green\"/></a:solidFill></a:ln></{p}:spPr><{p}:txBody><a:bodyPr vertOverflow=\"clip\" horzOverflow=\"clip\"/><a:lstStyle/><a:p><a:r><a:rPr lang=\"es\" sz=\"1100\"/><a:t>{text}</a:t></a:r></a:p></{p}:txBody></{p}:sp></mc:Fallback></mc:AlternateContent>",
        size.0, size.1
    )
}
/// That `shown`, and `plain` for the programs that do not know these charts.
pub fn either(m: &Modern, shown: &str, plain: &str) -> String {
    let (short, uri) = needs(m);
    format!("<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:{short}=\"{uri}\" Requires=\"{short}\">{shown}</mc:Choice><mc:Fallback>{plain}</mc:Fallback></mc:AlternateContent>")
}
/// The same with the elements: `shown` for the programs that know these charts, and `plain`, that
/// has one that looks the same, for the rest.
pub fn choice(a: &mut Tree, m: &Modern, shown: Elem, plain: Elem) -> Elem {
    let mut e = a.from_text(&either(m, "", ""));
    for (k, x) in [("Choice", shown), ("Fallback", plain)] {
        if let Some(c) = e.child_mut(k) {
            c.children.push(Child::E(x));
        }
    }
    e
}
const CHART: &[&str] = &["title", "plotArea", "legend", "extLst"];
const SERIES: &[&str] = &["tx", "spPr", "valueColors", "valueColorPositions", "dataPt", "dataLabels", "dataId", "layoutPr", "axisId", "extLst"];

fn num(v: f64) -> String {
    format!("{v}")
}
const LAYOUT: &[&str] = &["parentLabelLayout", "regionLabelLayout", "visibility", "aggregation", "binning", "geography", "statistics", "subtotals", "extLst"];
const AXIS: &[&str] = &["catScaling", "valScaling", "title", "units", "majorGridlines", "minorGridlines", "majorTickMarks", "minorTickMarks", "tickLabels", "numFmt", "spPr", "txPr", "extLst"];
const LABELS: &[&str] = &["numFmt", "spPr", "txPr", "visibility", "separator", "dataLabel", "dataLabelHidden", "extLst"];
const SPACE: &[&str] = &["chartData", "chart", "spPr", "txPr", "clrMapOvr", "fmtOvrs", "printSettings", "extLst"];

fn written(t: &str, own: &Font, base: &Font, around: &str) -> String {
    let run = own.over(base).run("rPr", " lang=\"es\"");
    let lines: String = t.lines().map(|l| format!("<a:p><a:pPr algn=\"ctr\"/><a:r>{run}<a:t>{}</a:t></a:r></a:p>", escape(l))).collect();
    format!("<cx:title{around}><cx:tx><cx:rich><a:bodyPr/><a:lstStyle/>{lines}</cx:rich></cx:tx></cx:title>")
}
fn title(g: &Chart) -> Option<String> {
    let f = Font { size: g.title_font.size.or(g.font.size.map(|s| s * 1.2)), ..g.title_font.clone() };
    Some(written(g.title.as_deref()?, &f, &g.font, " pos=\"t\" align=\"ctr\" overlay=\"0\""))
}
fn letters(f: &Font) -> Option<String> {
    (!f.is_empty()).then(|| format!("<cx:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr>{}</a:pPr></a:p></cx:txPr>", f.run("defRPr", "")))
}
fn limits(a: &Axis) -> [(&'static str, Option<f64>); 4] {
    [("max", a.max), ("min", a.min), ("majorUnit", a.step), ("minorUnit", a.minor_step)]
}
fn grid(a: &Axis) -> Option<String> {
    a.grid.then(|| format!("<cx:majorGridlines><cx:spPr><a:ln w=\"9525\">{}</a:ln></cx:spPr></cx:majorGridlines>", w::fill(a.grid_color.unwrap_or(0xD9D9D9))))
}
fn axis_format(a: &Axis) -> Option<String> {
    a.format.as_ref().map(|f| format!("<cx:numFmt formatCode=\"{}\" sourceLinked=\"{}\"/>", escape(f), a.linked as u8))
}
fn mark(k: &str, m: Marks) -> Option<String> {
    let kind = match m {
        Marks::None => return None,
        Marks::In => "in",
        Marks::Cross => "cross",
        _ => "out",
    };
    Some(format!("<cx:{k} type=\"{kind}\"/>"))
}
fn axis_line(a: &Axis) -> String {
    looks(&Look { line: a.line, ..Default::default() })
}
/// An axis; that of the categories has the room between them.
fn an_axis(a: &Axis, id: usize, gap: Option<u32>, base: &Font) -> String {
    let scale = match gap {
        Some(g) => format!("<cx:catScaling gapWidth=\"{}\"/>", num(g as f64 / 100.)),
        None => format!("<cx:valScaling{}/>", limits(a).iter().filter_map(|(k, v)| Some(format!(" {k}=\"{}\"", num((*v)?)))).collect::<String>()),
    };
    let title = a.title.as_deref().map(|t| written(t, &a.title_font, base, "")).unwrap_or_default();
    let units = if id == 2 { "<cx:units unit=\"percentage\"/>" } else { "" };
    let minor = if a.minor_grid { "<cx:minorGridlines/>" } else { "" };
    let format = axis_format(a).filter(|_| id < 2).unwrap_or_default();
    let marks = mark("majorTickMarks", a.marks).unwrap_or_default() + &mark("minorTickMarks", a.minor_marks).unwrap_or_default();
    let names = if a.ticks == Ticks::None { "" } else { "<cx:tickLabels/>" };
    let line = axis_line(a);
    format!("<cx:axis id=\"{id}\"{}>{scale}{title}{units}{}{minor}{marks}{names}{format}{line}{}</cx:axis>", if a.hidden { " hidden=\"1\"" } else { "" }, grid(a).unwrap_or_default(), letters(&a.font).unwrap_or_default())
}
fn legend(p: Pos, font: &Font) -> String {
    format!("<cx:legend pos=\"{}\" align=\"ctr\" overlay=\"0\">{}</cx:legend>", match p { Pos::Left => "l", Pos::Top => "t", Pos::Bottom => "b", Pos::Right => "r" }, letters(font).unwrap_or_default())
}
fn place_name(p: LabelPos) -> &'static str {
    match p {
        LabelPos::Center => "ctr",
        LabelPos::InsideEnd => "inEnd",
        LabelPos::InsideBase => "inBase",
        LabelPos::Outside | LabelPos::Best => "outEnd",
        LabelPos::Top => "t",
        LabelPos::Bottom => "b",
        LabelPos::Left => "l",
        LabelPos::Right => "r",
    }
}
fn visibility(l: &Labels) -> [(&'static str, bool); 3] {
    [("seriesName", l.series), ("categoryName", l.category), ("value", l.value)]
}
/// What some labels say, of a series or of a point: their element is `tag`.
fn some_labels(l: &Labels, tag: &str, more: &str) -> String {
    let format = l.format.as_ref().map(|f| format!("<cx:numFmt formatCode=\"{}\" sourceLinked=\"0\"/>", escape(f))).unwrap_or_default();
    let separator = l.separator.as_ref().map(|t| format!("<cx:separator>{}</cx:separator>", escape(t))).unwrap_or_default();
    let pos = l.pos.map(|p| format!(" pos=\"{}\"", place_name(p))).unwrap_or_default();
    let shown: String = visibility(l).iter().map(|(k, v)| format!(" {k}=\"{}\"", *v as u8)).collect();
    format!("<cx:{tag}{pos}{more}>{format}{}<cx:visibility{shown}/>{separator}", letters(&l.font).unwrap_or_default())
}
fn point_label(i: usize, l: Option<&Labels>) -> String {
    match l {
        Some(l) => some_labels(l, "dataLabel", &format!(" idx=\"{i}\"")) + "</cx:dataLabel>",
        None => format!("<cx:dataLabelHidden idx=\"{i}\"/>"),
    }
}
fn data_labels(s: &Series) -> Option<String> {
    if !s.labels.any() && s.point_labels.iter().all(|p| p.1.is_none()) {
        return None;
    }
    // Those of the points, and after them the ones that are not there.
    let of = |shown: bool| s.point_labels.iter().filter(|p| p.1.is_some() == shown).map(|p| point_label(p.0, p.1.as_ref())).collect::<String>();
    Some(some_labels(&s.labels, "dataLabels", "") + &of(true) + &of(false) + "</cx:dataLabels>")
}
/// The labels of a series with what is other than before: the rest stays.
fn relabel(make: &mut dyn FnMut(&str) -> Elem, e: &mut Elem, old: &Series, new: &Series) {
    let (o, n) = (&old.labels, &new.labels);
    if visibility(o) != visibility(n) {
        match e.child_mut("visibility") {
            Some(v) => visibility(n).iter().for_each(|(k, x)| v.set_attr(k, if *x { "1" } else { "0" })),
            None => insert(e, make(&format!("<cx:visibility{}/>", visibility(n).iter().map(|(k, v)| format!(" {k}=\"{}\"", *v as u8)).collect::<String>())), LABELS),
        }
    }
    if o.pos != n.pos {
        match n.pos {
            Some(p) => e.set_attr("pos", place_name(p)),
            None => e.remove_attr("pos"),
        }
    }
    if o.format != n.format {
        put(make, e, "numFmt", n.format.as_ref().map(|f| format!("<cx:numFmt formatCode=\"{}\" sourceLinked=\"0\"/>", escape(f))), LABELS);
    }
    if o.separator != n.separator {
        put(make, e, "separator", n.separator.as_ref().map(|t| format!("<cx:separator>{}</cx:separator>", escape(t))), LABELS);
    }
    if o.font != n.font {
        put(make, e, "txPr", letters(&n.font), LABELS);
    }
    if old.point_labels != new.point_labels {
        let was: std::collections::HashMap<usize, &Option<Labels>> = old.point_labels.iter().map(|p| (p.0, &p.1)).collect();
        let now: std::collections::HashMap<usize, &Option<Labels>> = new.point_labels.iter().map(|p| (p.0, &p.1)).collect();
        e.children.retain(|x| match x {
            Child::E(x) if x.is("dataLabel") || x.is("dataLabelHidden") => x.attr("idx").and_then(|i| i.parse::<usize>().ok()).is_none_or(|i| was.get(&i) == now.get(&i)),
            _ => true,
        });
        for (i, l) in new.point_labels.iter().filter(|p| was.get(&p.0) != Some(&&p.1)) {
            insert(e, make(&point_label(*i, l.as_ref())), LABELS);
        }
    }
}
/// What is behind the bars.
fn surface(g: &Chart) -> Option<String> {
    Some(looks(&g.wall)).filter(|w| !w.is_empty()).map(|w| format!("<cx:plotSurface>{w}</cx:plotSurface>"))
}
fn looks(k: &Look) -> String {
    w::look(k).replace("<c:spPr>", "<cx:spPr>").replace("</c:spPr>", "</cx:spPr>")
}
fn binning(b: &Bins) -> String {
    let limit = |k: &str, v: Option<f64>| v.map(|v| format!(" {k}=\"{}\"", num(v))).unwrap_or_default();
    let size = b.width.map(|v| format!("<cx:binSize val=\"{}\"/>", num(v))).or(b.count.map(|n| format!("<cx:binCount val=\"{n}\"/>"))).unwrap_or_default();
    format!("<cx:binning intervalClosed=\"{}\"{}{}>{size}</cx:binning>", if b.left { 'l' } else { 'r' }, limit("underflow", b.under), limit("overflow", b.over))
}
fn layout(m: &Modern) -> Option<String> {
    let body = match m {
        Modern::Waterfall { totals, links } => format!("<cx:visibility connectorLines=\"{}\"/><cx:subtotals>{}</cx:subtotals>", *links as u8, totals.iter().map(|t| format!("<cx:idx val=\"{t}\"/>")).collect::<String>()),
        Modern::Histogram(b) | Modern::Pareto(Some(b)) => binning(b),
        Modern::Pareto(None) => "<cx:aggregation/>".into(),
        Modern::Boxes { inclusive, mean, mean_line, points, outliers } => format!("<cx:visibility meanLine=\"{}\" meanMarker=\"{}\" nonoutliers=\"{}\" outliers=\"{}\"/><cx:statistics quartileMethod=\"{}\"/>", *mean_line as u8, *mean as u8, *points as u8, *outliers as u8, if *inclusive { "inclusive" } else { "exclusive" }),
        Modern::Treemap => "<cx:parentLabelLayout val=\"banner\"/>".into(),
        Modern::Funnel | Modern::Sunburst => return None,
    };
    Some(format!("<cx:layoutPr>{body}</cx:layoutPr>"))
}
fn text(s: &Series) -> Option<String> {
    let f = s.refs[0].as_ref().map(|f| format!("<cx:f>{}</cx:f>", escape(f))).unwrap_or_default();
    (!s.name.is_empty() || !f.is_empty()).then(|| format!("<cx:tx><cx:txData>{f}<cx:v>{}</cx:v></cx:txData></cx:tx>", escape(&s.name)))
}
/// The data of a series. A reference that goes along a row says so.
fn data(s: &Series, i: usize, size: bool, names: bool) -> String {
    let f = |r: &Option<String>, levels: usize| r.as_ref().map(|r| {
        let row = along_a_row(r, levels);
        format!("<cx:f{}>{}</cx:f>", if row { " dir=\"row\"" } else { "" }, escape(r))
    }).unwrap_or_default();
    let level = |v: &[String]| format!("<cx:lvl ptCount=\"{}\">{}</cx:lvl>", v.len(), v.iter().enumerate().filter(|x| !x.1.is_empty()).map(|(i, t)| format!("<cx:pt idx=\"{i}\">{}</cx:pt>", escape(t))).collect::<String>());
    let mut o = format!("<cx:data id=\"{i}\">");
    // Without texts there may still be where they are: Excel does not always keep a copy.
    if names && (!s.categories.is_empty() || s.refs[1].is_some()) {
        let first = if s.categories.is_empty() { String::new() } else { level(&s.categories) };
        o += &format!("<cx:strDim type=\"cat\">{}{first}{}</cx:strDim>", f(&s.refs[1], 1 + s.levels.len()), s.levels.iter().map(|l| level(l)).collect::<String>());
    }
    let points: String = s.values.iter().enumerate().filter_map(|(i, v)| Some(format!("<cx:pt idx=\"{i}\">{}</cx:pt>", num((*v)?)))).collect();
    let points = if s.values.is_empty() && s.refs[2].is_some() { String::new() } else { format!("<cx:lvl ptCount=\"{}\" formatCode=\"General\">{points}</cx:lvl>", s.values.len()) };
    o + &format!("<cx:numDim type=\"{}\">{}{points}</cx:numDim></cx:data>", if size { "size" } else { "val" }, f(&s.refs[2], 1))
}
/// Whether the points of a range go from left to right.
fn along_a_row(r: &str, levels: usize) -> bool {
    let cells = r.rsplit('!').next().unwrap_or(r).replace('$', "");
    let Some((a, b)) = cells.split_once(':') else { return false };
    let row = |c: &str| c.trim_start_matches(|c: char| c.is_ascii_alphabetic()).parse::<usize>().ok();
    let letters = |c: &str| c.chars().take_while(char::is_ascii_alphabetic).fold(0usize, |n, c| n.saturating_mul(26).saturating_add(c.to_ascii_uppercase() as usize - 64));
    let (Some(f0), Some(f1)) = (row(a), row(b)) else { return false };
    let (rows, cols) = (f1.abs_diff(f0) + 1, letters(b).abs_diff(letters(a)) + 1);
    rows == levels && cols > rows
}
fn all_data(g: &Chart, m: &Modern) -> String {
    let size = matches!(m, Modern::Treemap | Modern::Sunburst);
    let names = named(m);
    g.series().take(count(m)).enumerate().map(|(i, s)| data(s, i, size, names)).collect()
}
/// Whether it shows the categories.
fn named(m: &Modern) -> bool {
    !matches!(m, Modern::Histogram(_) | Modern::Pareto(Some(_)))
}
/// How many series each kind shows.
fn count(m: &Modern) -> usize {
    if matches!(m, Modern::Boxes { .. }) { MAX_SERIES } else { 1 }
}

/// A new part.
pub fn write(g: &Chart) -> String {
    let Some(m) = &g.modern else { return String::new() };
    let id = match m {
        Modern::Waterfall { .. } => "waterfall",
        Modern::Funnel => "funnel",
        Modern::Histogram(_) | Modern::Pareto(_) => "clusteredColumn",
        Modern::Boxes { .. } => "boxWhisker",
        Modern::Treemap => "treemap",
        Modern::Sunburst => "sunburst",
    };
    let own = |n: usize| format!("{{{:08X}-0000-4000-8000-000000000000}}", n + 1);
    let mut series: String = g.series().take(count(m)).enumerate().map(|(i, s)| {
        let looks = s.color.map(|c| format!("<cx:spPr>{}</cx:spPr>", w::fill(c))).unwrap_or_default();
        let points: String = s.point_colors.iter().map(|(i, c)| a_point(*i, *c)).collect();
        format!("<cx:series layoutId=\"{id}\" uniqueId=\"{}\">{}{looks}{points}{}<cx:dataId val=\"{i}\"/>{}</cx:series>", own(i), text(s).unwrap_or_default(), data_labels(s).unwrap_or_default(), layout(m).unwrap_or_default())
    }).collect();
    let mut axes = String::new();
    if !matches!(m, Modern::Treemap | Modern::Sunburst) {
        axes += &an_axis(&g.x, 0, Some(g.groups.first().map_or(50, |q| q.gap)), &g.font);
        if *m != Modern::Funnel {
            axes += &an_axis(&g.y, 1, None, &g.font);
        }
    }
    if matches!(m, Modern::Pareto(_)) {
        series += &format!("<cx:series layoutId=\"paretoLine\" ownerIdx=\"0\" uniqueId=\"{}\"><cx:axisId val=\"2\"/></cx:series>", own(1));
        axes += &an_axis(&Axis { min: g.y2.min.or(Some(0.)), max: g.y2.max.or(Some(1.)), ..g.y2.clone() }, 2, None, &g.font);
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<cx:chartSpace xmlns:a=\"{}\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:cx=\"{NAMESPACE}\"><cx:chartData>{}</cx:chartData><cx:chart>{}<cx:plotArea><cx:plotAreaRegion>{wall}{series}</cx:plotAreaRegion>{axes}</cx:plotArea>{}</cx:chart>{area}{letters}</cx:chartSpace>",
        w::DML,
        all_data(g, m),
        title(g).unwrap_or_default(),
        g.legend.map(|p| legend(p, &g.legend_font)).unwrap_or_default(),
        letters = letters(&g.font).unwrap_or_default(),
        area = looks(&g.area),
        wall = surface(g).unwrap_or_default(),
    )
}

fn a_point(i: usize, c: Color) -> String {
    format!("<cx:dataPt idx=\"{i}\"><cx:spPr>{}</cx:spPr></cx:dataPt>", w::fill(c))
}

/// The data of a series with other categories and values: the rest of what they say stays.
fn renew(e: &mut Elem, new: &Elem, names: bool) {
    let is = |x: &Child, k: &str| matches!(x, Child::E(x) if x.is(k) && x.attr("type").as_deref() != Some("colorVal"));
    for k in ["strDim", "numDim"] {
        let at = e.children.iter().position(|x| is(x, k));
        let Some(mut n) = new.child(k).cloned() else {
            if let Some(i) = at {
                e.children.remove(i);
            }
            continue;
        };
        match at.map(|i| &mut e.children[i]) {
            Some(Child::E(o)) => {
                if let Some(t) = o.attr("type") {
                    n.set_attr("type", &t);
                }
                let format = o.child("lvl").and_then(|l| l.attr("formatCode")).map(|f| f.to_string());
                if let (Some(f), Some(l)) = (format, n.child_mut("lvl")) {
                    l.set_attr("formatCode", &f);
                }
                *o = n;
            }
            _ if names || k == "numDim" => insert(e, n, &["strDim", "numDim", "extLst"]),
            _ => {}
        }
    }
}
/// Another one in its place, or none.
fn put(make: &mut dyn FnMut(&str) -> Elem, e: &mut Elem, tag: &str, s: Option<String>, order: &[&str]) {
    e.remove(tag);
    if let Some(s) = s {
        insert(e, make(&s), order);
    }
}

/// The part with what `new` says: only what differs is written.
pub(super) fn update(part: &[u8], new: &Chart, theme: &Theme) -> Result<Vec<u8>, Error> {
    let mut a = Tree::read(part)?;
    let old = read(&a.root.to_node(), theme);
    if old == *new {
        return Ok(part.to_vec());
    }
    let (Some(ma), Some(mb)) = (&old.modern, &new.modern) else { return Err(Error::Corrupt("este gráfico no se puede cambiar".into())) };
    let known: Vec<usize> = new.series().filter_map(|s| s.origin).collect();
    // Another kind, or other series: there is little to keep.
    if std::mem::discriminant(ma) != std::mem::discriminant(mb) || known.len() != new.series().count() || known != old.series().filter_map(|s| s.origin).collect::<Vec<_>>() {
        return Ok(write(new).into_bytes());
    }
    let mut root = std::mem::replace(&mut a.root, Elem::new(0, ""));
    let prefix = root.prefix().to_string();
    let mut make = |s: &str| {
        let end = s.find(['>', '/', ' ']).unwrap_or(s.len());
        let mut e = a.from_text(&format!("{} xmlns:cx=\"{NAMESPACE}\" xmlns:a=\"{}\"{}", &s[..end], w::DML, &s[end..]));
        e.remove_attr("xmlns:cx");
        if prefix != "cx" {
            e.walk_mut(&mut |x| {
                if let Some(n) = x.name.strip_prefix("cx:") {
                    x.name = if prefix.is_empty() { n.into() } else { format!("{prefix}:{n}").into() };
                }
            });
        }
        e
    };
    fn whole(s: &Series) -> (&[Option<String>], &[String], &[Vec<String>], &[Option<f64>]) {
        (&s.refs[1..], &s.categories, &s.levels, &s.values)
    }
    // Which data each series takes.
    let ids: Vec<Option<String>> = root.child("chart").and_then(|c| c.child("plotArea")?.child("plotAreaRegion")).into_iter().flat_map(Elem::elems).filter(|e| e.is("series")).map(|e| Some(e.child("dataId")?.attr("val")?.to_string())).collect();
    for (o, n) in old.series().zip(new.series()).filter(|(o, n)| whole(o) != whole(n)) {
        let id = o.origin.and_then(|i| ids.get(i)?.as_deref());
        let place = root.child_mut("chartData").and_then(|d| d.elems_mut().find(|e| e.is("data") && e.attr("id").as_deref() == id));
        let Some(place) = place.filter(|_| id.is_some()) else { return Ok(write(new).into_bytes()) };
        renew(place, &make(&data(n, 0, matches!(mb, Modern::Treemap | Modern::Sunburst), true)), named(mb));
    }
    if old.font != new.font {
        put(&mut make, &mut root, "txPr", letters(&new.font), SPACE);
    }
    if old.area != new.area {
        put(&mut make, &mut root, "spPr", Some(looks(&new.area)).filter(|x| !x.is_empty()), SPACE);
    }
    if let Some(c) = root.child_mut("chart") {
        if old.wall != new.wall {
            if let Some(r) = c.child_mut("plotArea").and_then(|p| p.child_mut("plotAreaRegion")) {
                put(&mut make, r, "plotSurface", surface(new), &["plotSurface", "series", "extLst"]);
            }
        }
        if (&old.title, old.no_title, &old.title_font) != (&new.title, new.no_title, &new.title_font) {
            put(&mut make, c, "title", title(new), CHART);
        }
        if old.legend != new.legend {
            match (c.child_mut("legend"), new.legend) {
                (Some(l), Some(p)) => l.set_attr("pos", match p { Pos::Left => "l", Pos::Top => "t", Pos::Bottom => "b", Pos::Right => "r" }),
                (_, p) => put(&mut make, c, "legend", p.map(|p| legend(p, &new.legend_font)), CHART),
            }
        }
        if let Some(l) = c.child_mut("legend").filter(|_| old.legend_font != new.legend_font) {
            put(&mut make, l, "txPr", letters(&new.legend_font), &["spPr", "txPr", "extLst"]);
        }
        // The first axis of categories and the first two of values, as they are read.
        let mut values = [(&old.y, &new.y), (&old.y2, &new.y2)].into_iter();
        let mut across = Some((&old.x, &new.x));
        let gap = |g: &Chart| g.groups.first().map(|q| q.gap);
        for e in c.child_mut("plotArea").into_iter().flat_map(Elem::elems_mut).filter(|e| e.is("axis")) {
            let category = e.child("catScaling").is_some();
            let Some((o, n)) = (if category { across.take() } else { values.next() }) else { continue };
            if category && gap(&old) != gap(new) {
                if let Some(x) = e.child_mut("catScaling") {
                    x.set_attr("gapWidth", &num(gap(new).unwrap_or(50) as f64 / 100.));
                }
            }
            if let Some(x) = e.child_mut("valScaling") {
                for ((k, a), (_, b)) in limits(o).into_iter().zip(limits(n)).filter(|(a, b)| a.1 != b.1) {
                    let _ = a;
                    match b {
                        Some(b) => x.set_attr(k, &num(b)),
                        None => x.remove_attr(k),
                    }
                }
            }
            if (&o.title, &o.title_font) != (&n.title, &n.title_font) {
                put(&mut make, e, "title", n.title.as_deref().map(|t| written(t, &n.title_font, &new.font, "")), AXIS);
            }
            if (o.grid, o.grid_color) != (n.grid, n.grid_color) {
                put(&mut make, e, "majorGridlines", grid(n), AXIS);
            }
            if o.minor_grid != n.minor_grid {
                put(&mut make, e, "minorGridlines", n.minor_grid.then(|| "<cx:minorGridlines/>".into()), AXIS);
            }
            if (&o.format, o.linked) != (&n.format, n.linked) {
                put(&mut make, e, "numFmt", axis_format(n), AXIS);
            }
            for (k, a, b) in [("majorTickMarks", o.marks, n.marks), ("minorTickMarks", o.minor_marks, n.minor_marks)] {
                if a != b {
                    put(&mut make, e, k, mark(k, b), AXIS);
                }
            }
            if (o.ticks == Ticks::None) != (n.ticks == Ticks::None) {
                put(&mut make, e, "tickLabels", (n.ticks != Ticks::None).then(|| "<cx:tickLabels/>".into()), AXIS);
            }
            if o.line != n.line {
                put(&mut make, e, "spPr", Some(axis_line(n)).filter(|x| !x.is_empty()), AXIS);
            }
            if o.font != n.font {
                put(&mut make, e, "txPr", letters(&n.font), AXIS);
            }
            if o.hidden != n.hidden {
                e.set_attr("hidden", if n.hidden { "1" } else { "0" });
            }
        }
        let region = c.child_mut("plotArea").and_then(|p| p.child_mut("plotAreaRegion"));
        let all: Vec<&mut Elem> = region.into_iter().flat_map(Elem::elems_mut).filter(|e| e.is("series")).collect();
        for (i, e) in all.into_iter().enumerate() {
            let (Some(o), Some(n)) = (old.series().find(|s| s.origin == Some(i)), new.series().find(|s| s.origin == Some(i))) else { continue };
            if (&o.name, &o.refs[0]) != (&n.name, &n.refs[0]) {
                put(&mut make, e, "tx", text(n), SERIES);
            }
            if o.color != n.color {
                put(&mut make, e, "spPr", n.color.map(|c| format!("<cx:spPr>{}</cx:spPr>", w::fill(c))), SERIES);
            }
            if o.point_colors != n.point_colors {
                for (i, c) in &n.point_colors {
                    if o.point_colors.binary_search_by_key(i, |p| p.0).is_ok_and(|k| o.point_colors[k].1 == *c) {
                        continue;
                    }
                    let id = i.to_string();
                    e.children.retain(|x| !matches!(x, Child::E(x) if x.is("dataPt") && x.attr("idx").as_deref() == Some(&id)));
                    insert(e, make(&a_point(*i, *c)), SERIES);
                }
                let left: std::collections::HashSet<String> = n.point_colors.iter().map(|p| p.0.to_string()).collect();
                let had: std::collections::HashSet<String> = o.point_colors.iter().map(|p| p.0.to_string()).filter(|i| !left.contains(i)).collect();
                e.children.retain(|x| !matches!(x, Child::E(x) if x.is("dataPt") && x.attr("idx").is_some_and(|i| had.contains(&*i))));
            }
            if (&o.labels, &o.point_labels) != (&n.labels, &n.point_labels) {
                match e.child_mut("dataLabels").filter(|_| data_labels(n).is_some()) {
                    Some(d) => relabel(&mut make, d, o, n),
                    None => put(&mut make, e, "dataLabels", data_labels(n), SERIES),
                }
            }
            if ma != mb {
                let l = layout(mb).map(|l| make(&l));
                match (e.child_mut("layoutPr"), l) {
                    // Each thing in its place: what else there is stays.
                    (Some(p), Some(l)) => {
                        ["visibility", "aggregation", "binning", "statistics", "subtotals"].iter().for_each(|k| {
                            p.remove(k);
                        });
                        l.elems().for_each(|x| insert(p, x.clone(), LAYOUT));
                    }
                    (_, Some(l)) => insert(e, l, SERIES),
                    (_, None) => {}
                }
            }
        }
    }
    a.root = root;
    Ok(a.write())
}

/// The chart as one of these kinds, with the data it has.
pub fn set(g: &mut Chart, m: Modern) {
    let series: Vec<Series> = std::mem::take(&mut g.groups).into_iter().flat_map(|q| q.series).map(|s| Series { name: s.name, categories: s.categories, levels: s.levels, values: s.values, refs: s.refs, labels: Labels { value: s.labels.value, category: s.labels.category, ..Default::default() }, ..Default::default() }).collect();
    let gap = if matches!(m, Modern::Histogram(_) | Modern::Pareto(_) | Modern::Funnel) { 6 } else { 50 };
    let mut q = Group { gap, series, ..Default::default() };
    if matches!(m, Modern::Treemap | Modern::Sunburst) {
        q.series.iter_mut().for_each(|s| s.labels.category = true);
    }
    if !matches!(m, Modern::Waterfall { .. } | Modern::Boxes { .. } | Modern::Treemap) {
        g.legend = None;
    }
    let plain = |a: &Axis| Axis { title: a.title.clone(), ..Default::default() };
    (g.x, g.y, g.y2) = (plain(&g.x), Axis { grid: true, ..plain(&g.y) }, Axis::default());
    g.table = None;
    g.groups = vec![q];
    g.modern = Some(m);
}
/// Those that are offered, in the order of their names.
pub const COUNT: usize = 7;
pub const BOXES: usize = 4;
/// The last point, if it is what the ones before it add up to: in a waterfall it is the total, and
/// not one more step.
pub fn closing(values: &[Option<f64>]) -> Option<usize> {
    let (last, before) = values.split_last()?;
    let (last, steps) = ((*last)?, before.iter().flatten().filter(|v| **v != 0.));
    let (n, sum, size) = steps.fold((0, 0., 0.), |(n, a, b), v| (n + 1, a + v, b + v.abs()));
    (n > 1 && (last - sum).abs() <= size * 1e-9).then_some(before.len())
}
/// One of them; `total` is the point of a waterfall that is a total.
pub fn nth(k: usize, total: Option<usize>) -> Modern {
    match k {
        0 => Modern::Waterfall { totals: total.into_iter().collect(), links: true },
        1 => Modern::Funnel,
        2 => Modern::Histogram(Bins::default()),
        3 => Modern::Pareto(None),
        4 => Modern::Boxes { inclusive: false, mean: true, mean_line: false, points: false, outliers: true },
        5 => Modern::Treemap,
        _ => Modern::Sunburst,
    }
}
pub fn index_of(m: &Modern) -> usize {
    match m {
        Modern::Waterfall { .. } => 0,
        Modern::Funnel => 1,
        Modern::Histogram(_) => 2,
        Modern::Pareto(_) => 3,
        Modern::Boxes { .. } => 4,
        Modern::Treemap => 5,
        Modern::Sunburst => 6,
    }
}
