//! What charts have less often: labels written by hand or taken from cells, categories with
//! several levels, units of the numbers of an axis, the data under the chart… `ro:` are those that
//! ODF has no word for.
use super::*;
use crate::sheets::escaped;
use ooxml::chart::{extras, Bit, Font, Series, Step, Units};
use std::fmt::Write;

/// What a field of a label is, in the files written here.
const FIELDS: [(Bit, &str); 5] = [(Bit::Value, "value"), (Bit::Category, "category"), (Bit::Series, "series"), (Bit::Percent, "percentage"), (Bit::Cell, "cell")];
/// What joins the points of a category, and how each thing is called at each side.
const BETWEEN: [(&str, &str); 3] = [("drop-lines", "dropLines"), ("high-low-lines", "hiLowLines"), ("up-down-bars", "upDownBars")];

// ---------- From ODF ----------

/// The levels of a category, from the outermost one.
pub(super) fn cell_levels(c: &Node) -> Vec<String> {
    let Some(l) = c.child("list") else { return vec![] };
    l.all_items("list-item").take(6).map(|i| i.children.iter().filter(|p| p.is("p")).map(read::text).collect::<Vec<_>>().join(" ")).collect()
}
/// The levels of some categories, as a cache with that reference.
pub(super) fn levels_part(cells: &[&[String]], f: &str) -> Option<String> {
    let deep = cells.iter().map(|c| c.len()).max().filter(|n| *n > 1)?;
    // The nearest to the axis is the last one of each cell.
    let level = |k: usize| cells.iter().map(|c| c.len().checked_sub(k + 1).and_then(|i| c.get(i)).cloned().unwrap_or_default()).collect::<Vec<_>>();
    let s = Series { categories: level(0), levels: (1..deep).map(level).collect(), ..Default::default() };
    Some(extras::levels_part(&s, f))
}
/// The label of a point written by hand, and the range of the cells it takes its text from.
pub(super) struct Label {
    pub bits: Vec<Bit>,
    pub cells: Option<String>,
    /// The text of the cell of this point.
    pub text: String,
}
pub(super) fn label(p: &Node) -> Option<Label> {
    let l = p.child("data-label")?;
    let mut r = Label { bits: vec![], cells: l.attr("data-labels-cell-range").map(str::trim).filter(|f| !f.is_empty()).map(String::from), text: String::new() };
    let bits = &mut r.bits;
    let mut add = |b: Bit| {
        if let (Some(Bit::Text(a)), Bit::Text(b)) = (bits.last_mut(), &b) {
            a.push_str(b);
        } else if bits.len() < 50 {
            bits.push(b);
        }
    };
    let mut cell = None;
    for (i, q) in l.all_items("p").take(20).enumerate() {
        if i > 0 {
            add(Bit::Text("\n".into()));
        }
        if !q.text.is_empty() {
            add(Bit::Text(q.text.chars().take(2_000).collect()));
        }
        for h in &q.children {
            let t = match &*h.name {
                "line-break" => "\n".to_string(),
                _ => read::text(h),
            };
            let field = h.attr("ro:field").and_then(|f| FIELDS.iter().find(|x| x.1 == f)).map(|x| x.0.clone());
            // LibreOffice does not say which piece is that of the cell: the first one.
            match field.or((r.cells.is_some() && cell.is_none() && h.is("span")).then_some(Bit::Cell)) {
                Some(Bit::Cell) => {
                    cell = Some(t);
                    add(Bit::Cell);
                }
                Some(b) => add(b),
                None => add(Bit::Text(t)),
            }
        }
    }
    r.text = cell.unwrap_or_default();
    (!r.bits.is_empty()).then_some(r)
}
/// `c:tx` of a label.
pub(super) fn label_part(l: &Label, at: usize) -> String {
    extras::text_part(&l.bits, &Font::default(), at)
}
/// What goes after everything else in a series.
pub(super) fn series_part(cells: Option<(String, Vec<String>)>, mean: Option<(Option<String>, Option<u32>)>) -> String {
    let mut s = Series::default();
    if let Some((f, v)) = cells {
        (s.label_ref, s.label_cells) = (Some(f), v);
    }
    if let Some((name, color)) = mean {
        s.trends = vec![ooxml::chart::Trend { name, color, ..ooxml::chart::Trend::new(ooxml::chart::TrendKind::Mean) }];
    }
    let v: String = extras::series_exts(&s).into_iter().map(|x| x.1).collect();
    if v.is_empty() { v } else { format!("<c:extLst>{v}</c:extLst>") }
}
/// `c:dispUnits` from the properties of an axis.
pub(super) fn units_part(p: Option<&Node>) -> String {
    let a = |k: &str| p.and_then(|p| p.attr(k));
    let by = a("ro:display-units-by").and_then(|v| v.parse::<f64>().ok()).or_else(|| Units::named(a("display-units-built-in-unit")?)).filter(|v| v.is_finite() && *v > 0.);
    let Some(by) = by.filter(|_| a("display-units") != Some("false")) else { return String::new() };
    extras::units_part(&Units { by, shown: a("ro:display-units-label") != Some("false"), text: a("ro:display-units-text").map(String::from) })
}
/// What joins the points of a category, in a group of lines or areas.
pub(super) fn between_part(plot: Option<&Node>, lines: bool) -> String {
    let on = |k: &str| plot.and_then(|p| p.attr(k)) == Some("true");
    BETWEEN.iter().filter(|x| on(&format!("ro:{}", x.0)) && (lines || x.0 == "drop-lines")).map(|x| if x.1 == "upDownBars" { "<c:upDownBars><c:gapWidth val=\"150\"/><c:upBars/><c:downBars/></c:upDownBars>".to_string() } else { format!("<c:{}/>", x.1) }).collect()
}
pub(super) fn step(plot: Option<&Node>) -> Option<&'static str> {
    Step::named(plot?.attr("interpolation")?).name()
}

// ---------- To ODF ----------

pub(super) fn units(n: &Node) -> String {
    let Some(u) = extras::units(n) else { return String::new() };
    let mut o = " loext:display-units=\"true\"".to_string();
    let _ = match u.name() {
        Some(n) => write!(o, " loext:display-units-built-in-unit=\"{n}\""),
        None => write!(o, " ro:display-units-by=\"{}\"", u.by),
    };
    if !u.shown {
        o += " ro:display-units-label=\"false\"";
    }
    if let Some(t) = &u.text {
        let _ = write!(o, " ro:display-units-text=\"{}\"", escaped(t));
    }
    o
}
/// Of all the groups of lines and areas.
pub(super) fn between<'a>(groups: impl Iterator<Item = &'a Node> + Clone) -> String {
    BETWEEN.iter().filter(|x| groups.clone().any(|g| (g.is("lineChart") || g.is("areaChart")) && g.child(x.1).is_some())).map(|x| format!(" ro:{}=\"true\"", x.0)).collect()
}
pub(super) fn steps<'a>(mut groups: impl Iterator<Item = &'a Node>) -> Option<&'static str> {
    groups.find_map(|g| Step::named(extras::own(g, "chart")?.attr("step")?).name())
}
/// `chart:data-label` of a point. `of`: the text of each thing in it. `range`: where the cells are.
pub(super) fn data_label(l: &Node, i: usize, range: Option<&str>, of: &dyn Fn(&Bit) -> String) -> Option<String> {
    let bits = extras::written(l);
    if bits.is_empty() {
        return None;
    }
    let mut o = "<chart:data-label".to_string();
    if let Some(r) = range.filter(|_| bits.contains(&Bit::Cell)) {
        let _ = write!(o, " loext:data-labels-cell-range=\"{}\" loext:data-label-guid=\"{{{:08X}-0000-4000-8000-00000000C15A}}\"", escaped(r), i + 1);
    }
    o += "><text:p>";
    for b in &bits {
        match b {
            Bit::Text(t) => {
                for (k, l) in t.split('\n').enumerate() {
                    if k > 0 {
                        o += "</text:p><text:p>";
                    }
                    if !l.is_empty() {
                        let _ = write!(o, "<text:span>{}</text:span>", escaped(l));
                    }
                }
            }
            b => {
                let name = FIELDS.iter().find(|x| x.0 == *b).map_or("", |x| x.1);
                let _ = write!(o, "<text:span ro:field=\"{name}\">{}</text:span>", escaped(&of(b)));
            }
        }
    }
    Some(o + "</text:p></chart:data-label>")
}
/// What the fields of the labels of a series say. Most charts have none.
pub(super) struct Said<'a> {
    pub n: &'a Node,
    pub cells: Vec<String>,
    values: std::cell::OnceCell<(Vec<Option<f64>>, f64)>,
    across: std::cell::OnceCell<Vec<Option<String>>>,
}
impl Said<'_> {
    pub fn new(n: &Node, cells: Vec<String>) -> Said<'_> {
        Said { n, cells, values: Default::default(), across: Default::default() }
    }
    pub fn of(&self, b: &Bit, i: usize) -> String {
        let number = |v: f64| ooxml::format::general(v, 11);
        let values = || {
            self.values.get_or_init(|| {
                let v = self.n.child("val").or(self.n.child("yVal")).map(ooxml::chart::numbers).unwrap_or_default();
                let all = v.iter().flatten().map(|v| v.abs()).sum();
                (v, all)
            })
        };
        let value = || values().0.get(i).copied().flatten();
        match b {
            Bit::Text(t) => t.clone(),
            Bit::Value => value().map(number).unwrap_or_default(),
            Bit::Category => {
                let v = self.across.get_or_init(|| self.n.child("cat").or(self.n.child("xVal")).map(ooxml::chart::points).unwrap_or_default());
                v.get(i).cloned().flatten().unwrap_or_else(|| (i + 1).to_string())
            }
            Bit::Series => self.n.child("tx").map(write::name_of).unwrap_or_default(),
            Bit::Percent => value().filter(|_| values().1 > 0.).map(|v| format!("{} %", (v.abs() / values().1 * 100.).round())).unwrap_or_default(),
            Bit::Cell => self.cells.get(i).cloned().unwrap_or_default(),
        }
    }
}
/// The cell of a category with several levels.
pub(super) fn category(nearest: &str, over: &[Vec<String>], i: usize) -> String {
    let mut all: Vec<&str> = over.iter().rev().map(|l| l.get(i).map_or("", |t| t)).collect();
    all.push(nearest);
    // As a single text it has the name of its group, though only the first one says it.
    let whole: Vec<&str> = over.iter().rev().map(|l| l.iter().take(i + 1).rev().find(|t| !t.is_empty()).map_or("", |t| t)).chain([nearest]).filter(|t| !t.is_empty()).collect();
    let items: String = all.iter().map(|t| format!("<text:list-item><text:p>{}</text:p></text:list-item>", escaped(t))).collect();
    format!("<text:p>{}</text:p><text:list>{items}</text:list>", escaped(&whole.join(" ")))
}
