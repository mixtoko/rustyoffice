//! Conditional formatting.
use crate::styles::Dxf;
use crate::parse::Expr;
use crate::eval::{compare, compile, today, cell_value, Ctx, Value};
use crate::rules::Definition;
use crate::{Sheet, Workbook, Range, Kind};
use ooxml::theme::{mix, Color};
use ooxml::xml::Node;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Debug)]
enum Threshold {
    Min,
    Max,
    Num(f64),
    Pct(f64),
    Percentile(f64),
    Formula(Expr),
}
#[derive(Clone, Debug)]
enum Class {
    Comparison(String, Vec<Expr>),
    Expression(Expr),
    /// Operation and text in lower case.
    Text(String, String),
    Blanks(bool),
    Errors(bool),
    Duplicates(bool),
    TopBottom { n: f64, pct: bool, bottom: bool },
    Media { over: bool, same: bool },
    TimePeriod(String),
    ColorScale(Vec<(Threshold, Color)>),
    Bar(Threshold, Threshold, Color),
    /// Set (in `rules::ICONS`), thresholds with whether equal values count, reversed and without the value.
    Icons { icon_set: u8, thresholds: Vec<(Threshold, bool)>, reverse: bool, only: bool },
}
#[derive(Debug, Default)]
struct Summary {
    sorted: Vec<f64>,
    repeated: HashMap<String, u32>,
}
#[derive(Clone, Debug)]
pub struct CfRule {
    pub ranges: Vec<Range>,
    /// Without a kind, the rule is not understood: it is kept but not applied.
    class: Option<Class>,
    pub dxf: Option<usize>,
    priority: i64,
    stop: bool,
    /// Number of the rule in the sheet XML, to copy it as it is when saving.
    pub order: u32,
    pub def: Definition,
    summary: Arc<OnceLock<Summary>>,
}
#[derive(Clone, Debug, Default)]
pub struct Effect {
    pub dxf: Dxf,
    /// Fraction of the width, and color.
    pub bar: Option<(f32, Color)>,
    /// Icon set and which icon, from the lowest to the highest.
    pub icon: Option<(u8, u8)>,
    /// Only the icon, without the value.
    pub no_value: bool,
}

fn key(v: &Value) -> Option<String> {
    match v {
        Value::Num(n) => Some(format!("n{n}")),
        Value::Txt(t) => Some(format!("t{}", t.to_lowercase())),
        Value::Log(b) => Some(format!("l{b}")),
        _ => None,
    }
}

/// Reads a `conditionalFormatting` block; whatever is not understood goes to `warnings`.
pub fn read(n: &Node, color: &dyn Fn(&Node) -> Option<Color>, warnings: &mut Vec<String>, order: &mut u32) -> Vec<CfRule> {
    let ranges = Range::list(n.attr("sqref").unwrap_or(""));
    let mut v = vec![];
    if ranges.is_empty() {
        return v;
    }
    for r in n.all_items("cfRule") {
        *order += 1;
        let formulas: Vec<&str> = r.all_items("formula").map(|f| f.text.trim()).collect();
        let on = |k: &str, d: bool| r.attr(k).map_or(d, |x| x == "1" || x == "true");
        let threshold = |c: &Node| {
            let t = c.attr("val").unwrap_or("0");
            let num = t.parse::<f64>();
            Some(match c.attr("type")? {
                "min" | "autoMin" => Threshold::Min,
                "max" | "autoMax" => Threshold::Max,
                "percent" => Threshold::Pct(num.ok()?),
                "percentile" => Threshold::Percentile(num.ok()?),
                _ => match num {
                    Ok(x) => Threshold::Num(x),
                    Err(_) => Threshold::Formula(compile(t)?),
                },
            })
        };
        let kind = r.attr("type").unwrap_or("");
        let class = (|| {
            Some(match kind {
                "cellIs" => Class::Comparison(
                    r.attr("operator")?.into(),
                    formulas.iter().map(|f| compile(f)).collect::<Option<Vec<_>>>().filter(|v| !v.is_empty())?,
                ),
                "expression" => Class::Expression(compile(formulas.first()?)?),
                "containsText" | "notContainsText" | "beginsWith" | "endsWith" => match r.attr("text") {
                    Some(t) => Class::Text(kind.into(), t.to_lowercase()),
                    None => Class::Expression(compile(formulas.first()?)?),
                },
                "containsBlanks" => Class::Blanks(true),
                "notContainsBlanks" => Class::Blanks(false),
                "containsErrors" => Class::Errors(true),
                "notContainsErrors" => Class::Errors(false),
                "duplicateValues" => Class::Duplicates(true),
                "uniqueValues" => Class::Duplicates(false),
                "top10" => Class::TopBottom {
                    n: r.num("rank").unwrap_or(10.),
                    pct: on("percent", false),
                    bottom: on("bottom", false),
                },
                "aboveAverage" if r.attr("stdDev").is_none() => {
                    Class::Media { over: on("aboveAverage", true), same: on("equalAverage", false) }
                }
                "timePeriod" => Class::TimePeriod(r.attr("timePeriod")?.into()),
                "colorScale" => {
                    let e = r.child("colorScale")?;
                    let u: Vec<_> = e.all_items("cfvo").map(threshold).collect::<Option<_>>()?;
                    let c: Vec<_> = e.all_items("color").map(color).collect::<Option<_>>()?;
                    if u.len() < 2 || u.len() != c.len() {
                        return None;
                    }
                    Class::ColorScale(u.into_iter().zip(c).collect())
                }
                "dataBar" => {
                    let e = r.child("dataBar")?;
                    let mut u = e.all_items("cfvo").map(threshold);
                    Class::Bar(u.next()??, u.next()??, color(e.child("color")?)?)
                }
                "iconSet" => {
                let e = r.child("iconSet")?;
                let name = e.attr("iconSet").unwrap_or("3TrafficLights1");
                let icon_set = crate::rules::ICONS.iter().position(|x| x.0 == name)? as u8;
                let thresholds: Vec<_> = e.all_items("cfvo").map(|c| Some((threshold(c)?, c.attr("gte").is_none_or(|g| g == "1" || g == "true")))).collect::<Option<_>>()?;
                if thresholds.len() != crate::rules::ICONS[icon_set as usize].1 as usize {
                    return None;
                }
                let no = |k: &str| e.attr(k).is_some_and(|x| x == "0" || x == "false");
                Class::Icons { icon_set, thresholds, reverse: !no("reverse") && e.attr("reverse").is_some(), only: no("showValue") }
            }
            _ => return None,
            })
        })();
        if class.is_none() {
            warnings.push("regla de formato condicional no compatible".into());
        }
        v.push(CfRule {
            ranges: ranges.clone(),
            class,
            order: *order - 1,
            def: Definition::read(r, color),
            dxf: r.num("dxfId"),
            priority: r.num("priority").unwrap_or(i64::MAX),
            stop: on("stopIfTrue", false),
            summary: Default::default(),
        });
    }
    v
}

pub fn sort(v: &mut [CfRule]) {
    v.sort_by_key(|r| r.priority);
}

impl CfRule {
    /// The data has changed: what was summarized is no longer valid.
    pub(crate) fn forget(&mut self) {
        self.summary = Default::default();
    }
    fn summary(&self, l: &Workbook, h: &Sheet) -> &Summary {
        self.summary.get_or_init(|| {
            let mut r = Summary::default();
            let dup = matches!(self.class, Some(Class::Duplicates(_)));
            for g in &self.ranges {
                for (f, c) in h.in_range(*g) {
                    if dup {
                        if let Some(k) = key(&cell_value(l, h, f, c.col as u32)) {
                            *r.repeated.entry(k).or_default() += 1;
                        }
                    } else if c.kind == Kind::Num {
                        r.sorted.push(f64::from_bits(c.datum));
                    }
                }
            }
            r.sorted.sort_by(f64::total_cmp);
            r
        })
    }
    fn threshold(&self, u: &Threshold, r: &Summary, x: &Ctx) -> f64 {
        let o = &r.sorted;
        let (a, b) = (o.first().copied().unwrap_or(0.), o.last().copied().unwrap_or(0.));
        match u {
            Threshold::Min => a,
            Threshold::Max => b,
            Threshold::Num(n) => *n,
            Threshold::Pct(p) => a + (b - a) * p / 100.,
            Threshold::Percentile(p) => {
                let k = (p / 100.).clamp(0., 1.) * o.len().saturating_sub(1) as f64;
                let (i, f) = (k.floor() as usize, k.fract());
                let y = |i: usize| o.get(i).or(o.last()).copied().unwrap_or(0.);
                y(i) + (y(i + 1) - y(i)) * f
            }
            Threshold::Formula(e) => x.eval(e).num().unwrap_or(0.),
        }
    }
}

/// Combined effect of all the rules on a cell.
pub fn effect(l: &Workbook, h: &Sheet, f: u32, c: u32) -> Option<Effect> {
    let mut out: Option<Effect> = None;
    for r in &h.conditional {
        let Some(class) = &r.class else { continue };
        if !r.ranges.iter().any(|g| g.contains(f, c)) {
            continue;
        }
        let base = (
            r.ranges.iter().map(|g| g.f0).min().unwrap_or(0),
            r.ranges.iter().map(|g| g.c0).min().unwrap_or(0),
        );
        let x = Ctx::new(l, h, (f, c), base);
        let v = cell_value(l, h, f, c);
        let num = if let Value::Num(n) = v { Some(n) } else { None };
        let matches = match class {
            Class::Comparison(op, e) => {
                use std::cmp::Ordering::*;
                let a = x.eval(&e[0]);
                let ca = compare(&v, &a);
                let is_blank = v == Value::Empty;
                match op.as_str() {
                    "equal" => ca == Some(Equal),
                    "notEqual" => ca.is_some_and(|o| o != Equal),
                    _ if is_blank => false,
                    "lessThan" => ca == Some(Less),
                    "lessThanOrEqual" => matches!(ca, Some(Less | Equal)),
                    "greaterThan" => ca == Some(Greater),
                    "greaterThanOrEqual" => matches!(ca, Some(Greater | Equal)),
                    "between" | "notBetween" if e.len() > 1 => {
                        let cb = compare(&v, &x.eval(&e[1]));
                        let inside = matches!(ca, Some(Greater | Equal)) && matches!(cb, Some(Less | Equal));
                        inside == (op == "between") && ca.is_some()
                    }
                    _ => false,
                }
            }
            Class::Expression(e) => x.eval(e).as_bool(),
            Class::Text(op, t) => {
                let y = h.cell(f, c).map(|k| l.text(h, k).formatted.text.to_lowercase()).unwrap_or_default();
                match op.as_str() {
                    "containsText" => y.contains(t),
                    "notContainsText" => !y.contains(t),
                    "beginsWith" => y.starts_with(t),
                    _ => y.ends_with(t),
                }
            }
            Class::Blanks(b) => {
                let is_blank = match &v {
                    Value::Empty => true,
                    Value::Txt(t) => t.trim().is_empty(),
                    _ => false,
                };
                is_blank == *b
            }
            Class::Errors(b) => v.is_error() == *b,
            Class::Duplicates(b) => {
                key(&v).is_some_and(|k| (r.summary(l, h).repeated.get(&k).copied().unwrap_or(0) > 1) == *b)
            }
            Class::TopBottom { n, pct, bottom } => num.is_some_and(|y| {
                let o = &r.summary(l, h).sorted;
                let k = if *pct { (o.len() as f64 * n / 100.).floor() } else { *n }.max(1.) as usize;
                let k = k.min(o.len());
                k > 0 && if *bottom { y <= o[k - 1] } else { y >= o[o.len() - k] }
            }),
            Class::Media { over, same } => num.is_some_and(|y| {
                let o = &r.summary(l, h).sorted;
                let m = o.iter().sum::<f64>() / o.len() as f64;
                *same && y == m || if *over { y > m } else { y < m }
            }),
            Class::TimePeriod(p) => num.is_some_and(|y| {
                let d = y.floor() - today(l.f1904);
                match p.as_str() {
                    "today" => d == 0.,
                    "yesterday" => d == -1.,
                    "tomorrow" => d == 1.,
                    "last7Days" => (-6. ..=0.).contains(&d),
                    "thisMonth" | "lastMonth" | "nextMonth" => {
                        let m = |s: f64| {
                            let z = ooxml::format::date(s.clamp(0., 3e6) as i64, l.f1904);
                            z.0 * 12 + z.1 as i64
                        };
                        let k = m(y.floor()) - m(today(l.f1904));
                        k == match p.as_str() {
                            "thisMonth" => 0,
                            "lastMonth" => -1,
                            _ => 1,
                        }
                    }
                    "thisWeek" | "lastWeek" | "nextWeek" => {
                        // Week from Monday to Sunday
                        let s = |s: f64| ((s + if l.f1904 { 4. } else { 5. }) / 7.).floor();
                        let k = s(y.floor()) - s(today(l.f1904));
                        k == match p.as_str() {
                            "thisWeek" => 0.,
                            "lastWeek" => -1.,
                            _ => 1.,
                        }
                    }
                    _ => false,
                }
            }),
            Class::ColorScale(p) => {
                if let Some(y) = num {
                    let s = r.summary(l, h);
                    let u: Vec<f64> = p.iter().map(|q| r.threshold(&q.0, s, &x)).collect();
                    let k = (1..u.len()).find(|k| y <= u[*k]).unwrap_or(u.len() - 1);
                    let d = u[k] - u[k - 1];
                    let t = if d == 0. { (y >= u[k]) as u8 as f64 } else { (y - u[k - 1]) / d };
                    let e = out.get_or_insert_with(Default::default);
                    e.dxf.fill.get_or_insert(mix(p[k - 1].1, p[k].1, t));
                }
                continue;
            }
            Class::Bar(a, b, col) => {
                if let Some(y) = num {
                    let s = r.summary(l, h);
                    let mut a0 = r.threshold(a, s, &x);
                    if matches!(a, Threshold::Min) {
                        a0 = a0.min(0.);
                    }
                    let b0 = r.threshold(b, s, &x);
                    let t = if b0 > a0 { ((y - a0) / (b0 - a0)).clamp(0., 1.) } else { 0. };
                    out.get_or_insert_with(Default::default).bar.get_or_insert((t as f32, *col));
                }
                continue;
            }
            Class::Icons { icon_set, thresholds, reverse, only } => {
                if let Some(y) = num {
                    let s = r.summary(l, h);
                    // The first threshold does not count: the icon is that of the last one passed.
                    let k = thresholds.iter().skip(1).take_while(|(u, same)| {
                        let t = r.threshold(u, s, &x);
                        if *same { y >= t } else { y > t }
                    });
                    let k = k.count() as u8;
                    let n = thresholds.len() as u8;
                    let e = out.get_or_insert_with(Default::default);
                    if e.icon.is_none() {
                        e.icon = Some((*icon_set, if *reverse { n - 1 - k } else { k }));
                        e.no_value = *only;
                    }
                }
                continue;
            }
        };
        if !matches {
            continue;
        }
        if let Some(d) = r.dxf.and_then(|i| l.styles.dxf.get(i)) {
            let e = &mut out.get_or_insert_with(Default::default).dxf;
            e.fill = e.fill.or(d.fill);
            e.color = e.color.or(d.color);
            e.bold = e.bold.or(d.bold);
            e.italic = e.italic.or(d.italic);
            e.underline |= d.underline;
            e.strike |= d.strike;
            if e.border.is_none() {
                e.border = d.border.clone();
            }
        }
        if r.stop {
            break;
        }
    }
    out
}
