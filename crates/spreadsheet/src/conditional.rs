//! Conditional formatting.
use ooxml::light_sort::LightSort as _;
use crate::styles::Dxf;
use crate::parse::Expr;
use crate::eval::{compare, compile, today, cell_value, Cache, Ctx, Value};
use crate::rules::{AxisPlace, Definition, Limit};
use crate::{Sheet, Workbook, Range, Kind};
use ooxml::theme::{mix, Color};
use ooxml::xml::Node;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Debug)]
enum Threshold {
    Min,
    Max,
    /// The minimum, or zero if it is above.
    AutoMin,
    AutoMax,
    Num(f64),
    Pct(f64),
    Percentile(f64),
    /// The same two, with a number that is calculated.
    PctOf(Expr),
    PercentileOf(Expr),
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
    /// `off`: so many standard deviations away from it.
    Media { over: bool, same: bool, off: f64 },
    TimePeriod(String),
    ColorScale(Vec<(Threshold, Color)>),
    Bar(Box<Bar>),
    /// Set (in `rules::ICONS`), thresholds with whether equal values count, reversed and without the value.
    /// `own`: those chosen one by one, where there are; without one, no icon.
    Icons { icon_set: u8, thresholds: Vec<(Threshold, bool)>, reverse: bool, only: bool, own: Vec<Option<(u8, u8)>> },
}
/// A data bar. Those of Excel 2010 and of ODF have an axis, with the negatives to its left.
#[derive(Clone, Debug)]
struct Bar {
    /// Of the rule of the Excel 2010 extension with the rest.
    id: Option<String>,
    ends: [Threshold; 2],
    color: Color,
    negative: Color,
    axis: Color,
    place: Axis,
    gradient: bool,
    /// Shortest and longest, as fractions of the width.
    length: [f64; 2],
    /// Without the value.
    only: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Axis {
    None,
    Automatic,
    Middle,
}
/// The bar of a cell, in fractions of its width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarDrawn {
    pub from: f32,
    /// Before `from` for a negative.
    pub to: f32,
    pub color: Color,
    /// Towards white at its end.
    pub gradient: bool,
    /// Colour of the line at `from`.
    pub axis: Option<Color>,
}
#[derive(Debug, Default)]
struct Summary {
    sorted: Vec<f64>,
    /// Sum of all of them.
    sum: f64,
    /// Their standard deviation, as that of all there is.
    deviation: f64,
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
    pub bar: Option<BarDrawn>,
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

fn threshold(c: &Node) -> Option<Threshold> {
    // The extension has it in an element.
    let t = c.attr("val").or(c.child("f").map(|f| f.text.trim())).unwrap_or("0");
    let num = t.parse::<f64>();
    Some(match c.attr("type")? {
        "min" => Threshold::Min,
        "max" => Threshold::Max,
        "autoMin" => Threshold::AutoMin,
        "autoMax" => Threshold::AutoMax,
        "percent" => match num {
            Ok(x) => Threshold::Pct(x),
            Err(_) => Threshold::PctOf(compile(t)?),
        },
        "percentile" => match num {
            Ok(x) => Threshold::Percentile(x),
            Err(_) => Threshold::PercentileOf(compile(t)?),
        },
        _ => match num {
            Ok(x) => Threshold::Num(x),
            Err(_) => Threshold::Formula(compile(t)?),
        },
    })
}

/// What the `extLst` of the sheet says of the data bars already read.
pub fn extended(ext: &Node, rules: &mut [CfRule], color: &dyn Fn(&Node) -> Option<Color>) {
    if !rules.iter().any(|r| matches!(&r.class, Some(Class::Bar(b)) if b.id.is_some())) {
        return;
    }
    let mut twins: HashMap<String, Node> = HashMap::new();
    ext.walk(&mut |x| {
        if let (true, Some(id), Some(b)) = (x.is("cfRule"), x.attr("id"), x.child("dataBar")) {
            twins.insert(id.to_string(), b.clone());
        }
    });
    for r in rules {
        let Some(Class::Bar(b)) = &mut r.class else { continue };
        let Some(e) = b.id.as_ref().and_then(|i| twins.get(i)) else { continue };
        let on = |k: &str, d: bool| e.attr(k).map_or(d, |x| x == "1" || x == "true");
        for (end, c) in b.ends.iter_mut().zip(e.all_items("cfvo")) {
            *end = threshold(c).unwrap_or(end.clone());
        }
        let one = |k: &str| e.child(k).and_then(color);
        b.color = one("fillColor").unwrap_or(b.color);
        b.negative = if on("negativeBarColorSameAsPositive", false) { b.color } else { one("negativeFillColor").unwrap_or(b.negative) };
        b.axis = one("axisColor").unwrap_or(b.axis);
        b.place = match e.attr("axisPosition") {
            Some("none") => Axis::None,
            Some("middle") => Axis::Middle,
            _ => Axis::Automatic,
        };
        b.gradient = on("gradient", true);
        b.length = lengths(e);
        r.def.limits = e.all_items("cfvo").take(2).map(Limit::read).collect();
        r.def.colors = vec![b.color];
        let place = match b.place {
            Axis::None => AxisPlace::None,
            Axis::Middle => AxisPlace::Middle,
            Axis::Automatic => AxisPlace::Automatic,
        };
        let mut bar = crate::rules::Bar { negative: b.negative, axis: b.axis, place, gradient: b.gradient, length: b.length.map(|v| (v * 100.).round()), ..Default::default() };
        bar.keep(e);
        r.def.bar = Some(bar);
    }
}
fn lengths(e: &Node) -> [f64; 2] {
    let v = |k: &str, d: f64| e.num::<f64>(k).unwrap_or(d).clamp(0., 100.) / 100.;
    [v("minLength", 10.), v("maxLength", 90.)]
}
impl Bar {
    /// The bar of a value between `a` and `b`, which are those of the ends.
    fn draw(&self, y: f64, a: f64, b: f64) -> BarDrawn {
        let [short, long] = self.length;
        let along = |t: f64| short + t.clamp(0., 1.) * (long - short);
        let part = |v: f64, whole: f64| if whole > 0. { v / whole } else { 1. };
        let zero = match self.place {
            _ if a >= 0. => 0.,
            Axis::None => 0.,
            _ if b <= 0. => 1.,
            Axis::Automatic => -a / (b - a),
            Axis::Middle => 0.5,
        };
        let mut o = BarDrawn { from: zero as f32, to: 0., color: self.color, gradient: self.gradient, axis: (zero > 0. && zero < 1.).then_some(self.axis) };
        if y < 0. {
            o.color = self.negative;
        }
        // In the middle, both sides have the same scale.
        let (a, b) = if zero == 0.5 && self.place == Axis::Middle { (a.min(-b), b.max(-a)) } else { (a, b) };
        let end = if self.place == Axis::None {
            along(if b > a { (y - a) / (b - a) } else { 1. })
        } else if y < 0. {
            let first = b.min(0.);
            zero - zero * along(part(first - y, first - a))
        } else if y == 0. {
            zero
        } else {
            let first = a.max(0.);
            zero + (1. - zero) * along(part(y - first, b - first))
        };
        o.to = end as f32;
        o
    }
}

/// Reads a `conditionalFormatting` block; whatever is not understood goes to `warnings`.
pub fn read(n: &Node, color: &dyn Fn(&Node) -> Option<Color>, warnings: &mut Vec<String>, order: &mut u32) -> Vec<CfRule> {
    some(n, n.attr("sqref").unwrap_or(""), &|_| true, color, warnings, order)
}
/// The rules that are only in the extension of a sheet: the icons that Excel 2007 did not have. They
/// are numbered after the others, as `Editor::conditional` does.
pub fn outside(ext: &Node, color: &dyn Fn(&Node) -> Option<Color>, warnings: &mut Vec<String>, order: &mut u32) -> Vec<CfRule> {
    let mut v = vec![];
    ext.walk(&mut |x| {
        if let (true, Some(s)) = (x.is("conditionalFormatting"), x.child("sqref")) {
            v.extend(some(x, &s.text, &|r| r.attr("type") == Some("iconSet"), color, warnings, order));
        }
    });
    v
}
fn some(n: &Node, sqref: &str, which: &dyn Fn(&Node) -> bool, color: &dyn Fn(&Node) -> Option<Color>, warnings: &mut Vec<String>, order: &mut u32) -> Vec<CfRule> {
    let ranges = Range::list(sqref);
    let mut v = vec![];
    if ranges.is_empty() {
        *order += n.all_items("cfRule").filter(|r| which(r)).count() as u32;
        return v;
    }
    for r in n.all_items("cfRule").filter(|r| which(r)) {
        *order += 1;
        let own: Vec<String> = r.all_items("formula").map(|f| crate::arrays::known_names(f.text.trim().into())).collect();
        let formulas: Vec<&str> = own.iter().map(|f| f.as_str()).collect();
        let on = |k: &str, d: bool| r.attr(k).map_or(d, |x| x == "1" || x == "true");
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
                "aboveAverage" => Class::Media { over: on("aboveAverage", true), same: on("equalAverage", false), off: r.num::<u32>("stdDev").unwrap_or(0) as f64 },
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
                    let mut id = None;
                    r.child("extLst").inspect(|x| x.walk(&mut |x| id = id.take().or(x.is("id").then(|| x.text.trim().to_string()))));
                    let color = color(e.child("color")?)?;
                    Class::Bar(Box::new(Bar { id, ends: [u.next()??, u.next()??], color, negative: 0xFF0000, axis: 0, place: Axis::None, gradient: true, length: lengths(e), only: e.attr("showValue").is_some_and(|x| x == "0" || x == "false") }))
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
                let own = crate::rules::own_icons(e).into_iter().map(|(s, i)| {
                    let k = crate::rules::ICONS.iter().position(|x| x.0 == s)?;
                    (i < crate::rules::ICONS[k].1).then_some((k as u8, i))
                });
                Class::Icons { icon_set, thresholds, reverse: !no("reverse") && e.attr("reverse").is_some(), only: no("showValue"), own: own.collect() }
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
    v.light_sort_by_key(|r| r.priority);
}

impl CfRule {
    pub(crate) fn is_known(&self) -> bool {
        self.class.is_some()
    }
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
                        if h.no_value.contains(&(f, c.col as u32)) {
                            continue;
                        }
                        if let Some(k) = key(&cell_value(l, h, f, c.col as u32)) {
                            *r.repeated.entry(k).or_default() += 1;
                        }
                    } else if c.kind == Kind::Num {
                        r.sorted.push(f64::from_bits(c.datum));
                    }
                }
            }
            r.sorted.sort_by(f64::total_cmp);
            r.sum = r.sorted.iter().sum();
            if matches!(self.class, Some(Class::Media { off, .. }) if off > 0.) {
                let n = r.sorted.len() as f64;
                r.deviation = (r.sorted.iter().map(|x| (x - r.sum / n).powi(2)).sum::<f64>() / n).sqrt();
            }
            r
        })
    }
    fn threshold(&self, u: &Threshold, r: &Summary, x: &Ctx) -> f64 {
        let o = &r.sorted;
        let (a, b) = (o.first().copied().unwrap_or(0.), o.last().copied().unwrap_or(0.));
        match u {
            Threshold::Min => a,
            Threshold::Max => b,
            Threshold::AutoMin => a.min(0.),
            Threshold::AutoMax => b.max(0.),
            Threshold::Num(n) => *n,
            Threshold::Pct(p) => a + (b - a) * p / 100.,
            Threshold::Percentile(p) => {
                let k = (p / 100.).clamp(0., 1.) * o.len().saturating_sub(1) as f64;
                let (i, f) = (k.floor() as usize, k.fract());
                let y = |i: usize| o.get(i).or(o.last()).copied().unwrap_or(0.);
                y(i) + (y(i + 1) - y(i)) * f
            }
            Threshold::PctOf(e) => self.threshold(&Threshold::Pct(x.known(e).num().unwrap_or(0.)), r, x),
            Threshold::PercentileOf(e) => self.threshold(&Threshold::Percentile(x.known(e).num().unwrap_or(0.)), r, x),
            Threshold::Formula(e) => x.known(e).num().unwrap_or(0.),
        }
    }
}

/// Combined effect of all the rules on a cell.
pub fn effect(l: &Workbook, h: &Sheet, f: u32, c: u32) -> Option<Effect> {
    effect_with(l, h, f, c, None)
}
/// The same for many cells: what their formulas look up is indexed in `cache`, which is good for
/// as long as the workbook does not change.
pub fn effect_with(l: &Workbook, h: &Sheet, f: u32, c: u32, cache: Option<&Cache>) -> Option<Effect> {
    let mut out: Option<Effect> = None;
    let no_value = h.no_value.contains(&(f, c));
    for r in &h.conditional {
        let Some(class) = &r.class else { continue };
        if !r.ranges.iter().any(|g| g.contains(f, c)) {
            continue;
        }
        let base = (
            r.ranges.iter().map(|g| g.f0).min().unwrap_or(0),
            r.ranges.iter().map(|g| g.c0).min().unwrap_or(0),
        );
        let lacking = std::cell::Cell::new(false);
        let mut x = Ctx::new(l, h, (f, c), base);
        (x.cache, x.lacking) = (cache, Some(&lacking));
        // Without a result it is not known what it is: only a formula of its own can say.
        if no_value && !matches!(class, Class::Expression(_)) {
            continue;
        }
        let v = cell_value(l, h, f, c);
        let num = if let Value::Num(n) = v { Some(n) } else { None };
        let matches = match class {
            Class::Comparison(op, e) => {
                use std::cmp::Ordering::*;
                let a = x.known(&e[0]);
                let ca = compare(&v, &a);
                match op.as_str() {
                    "equal" => ca == Some(Equal),
                    "notEqual" => ca.is_some_and(|o| o != Equal),
                    // An empty cell is a 0 also here, as in Excel and LibreOffice.
                    "lessThan" => ca == Some(Less),
                    "lessThanOrEqual" => matches!(ca, Some(Less | Equal)),
                    "greaterThan" => ca == Some(Greater),
                    "greaterThanOrEqual" => matches!(ca, Some(Greater | Equal)),
                    "between" | "notBetween" if e.len() > 1 => {
                        let cb = compare(&v, &x.known(&e[1]));
                        let inside = matches!(ca, Some(Greater | Equal)) && matches!(cb, Some(Less | Equal));
                        inside == (op == "between") && ca.is_some()
                    }
                    _ => false,
                }
            }
            Class::Expression(e) => x.known(e).as_bool(),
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
            Class::Media { over, same, off } => num.is_some_and(|y| {
                let s = r.summary(l, h);
                let m = s.sum / s.sorted.len() as f64 + if *over { off * s.deviation } else { -off * s.deviation };
                *same && *off == 0. && y == m || if *over { y > m } else { y < m }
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
            Class::Bar(b) => {
                if let Some(y) = num {
                    let s = r.summary(l, h);
                    let [lo, hi] = [0, 1].map(|k| r.threshold(&b.ends[k], s, &x));
                    if lo.is_finite() && hi.is_finite() {
                        let e = out.get_or_insert_with(Default::default);
                        if e.bar.is_none() {
                            e.bar = Some(b.draw(y, lo, hi));
                            e.no_value |= b.only;
                        }
                    }
                }
                continue;
            }
            Class::Icons { icon_set, thresholds, reverse, only, own } => {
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
                        let i = if *reverse { n - 1 - k } else { k };
                        e.icon = own.get(i as usize).copied().unwrap_or(Some((*icon_set, i)));
                        e.no_value |= *only;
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
            e.underline = e.underline.or(d.underline);
            e.strike = e.strike.or(d.strike);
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
