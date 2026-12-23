//! Charts of BIFF: the substream after the object, a tree of records between BEGIN and END,
//! translated to a DrawingML chart part.
use ooxml::light_sort::LightSort as _;
use super::{formula, Records, Value, Workbook};
use crate::reading::{u16_, u32_, L};
use crate::write::{num, xml_escape};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Records of a chart, depth of them, series and points: more is a broken file.
const MAX_RECORDS: usize = 200_000;
const MAX_DEPTH: usize = 40;
const MAX_SERIES: usize = 256;
const MAX_POINTS: usize = 32_000;
/// Points of all the series of a chart.
const MAX_TOTAL: usize = 400_000;

#[derive(Debug, Default)]
struct Rec<'a> {
    t: u16,
    d: &'a [u8],
    v: Vec<Rec<'a>>,
}
impl<'a> Rec<'a> {
    fn all(&self, t: u16) -> impl Iterator<Item = &Rec<'a>> {
        self.v.iter().filter(move |r| r.t == t)
    }
    fn get(&self, t: u16) -> Option<&Rec<'a>> {
        self.all(t).next()
    }
    fn u16(&self, i: usize) -> u16 {
        u16_(self.d, i)
    }
    fn f64(&self, i: usize) -> Option<f64> {
        L::at(self.d, i).f64().filter(|v| v.is_finite())
    }
}

/// Where the values of a series come from.
#[derive(Debug, Clone, Default)]
struct Source {
    formula: Option<String>,
    /// Sheet and rows and columns, when it is a range of this workbook.
    area: Option<(usize, [u16; 4])>,
    /// What the chart itself keeps.
    kept: BTreeMap<usize, Value>,
    text: Option<String>,
}
#[derive(Debug, Clone, Default)]
struct Look {
    /// `Some(None)` is to have none; `None` is automatic.
    fill: Option<Option<u32>>,
    line: Option<Option<(u32, i32, &'static str)>>,
    marker: Option<(u16, u32)>,
    smooth: bool,
    explosion: u16,
    labels: u16,
}
#[derive(Debug, Clone, Default)]
struct Series {
    name: Source,
    values: Source,
    categories: Source,
    bubbles: Source,
    look: Look,
    points: Vec<(u16, Look)>,
    group: u16,
    trends: Vec<String>,
    errors: Vec<(u8, u8, f64)>,
}
#[derive(Debug, Clone, Default)]
struct Title {
    text: String,
    rpr: String,
}
#[derive(Debug, Clone, Default)]
struct Axis {
    there: bool,
    title: Option<Title>,
    format: Option<String>,
    /// Position of the labels and marks: BIFF values.
    tick: Option<(u8, u8, u8)>,
    major: bool,
    minor: bool,
    reversed: bool,
    log: bool,
    limits: [Option<f64>; 4],
    /// Where the other axis crosses this one.
    cross: Option<f64>,
    cross_max: bool,
    between: bool,
    skip: (u16, u16),
}
#[derive(Debug, Clone, Default)]
struct Group {
    /// Index that the series name.
    id: u16,
    kind: u16,
    flags: u16,
    /// The first two numbers of the kind: overlap and gap, angle and hole, size of the bubbles.
    a: i16,
    b: u16,
    vary: bool,
    secondary: bool,
    three_d: Option<(i16, i16)>,
    hi_low: bool,
    drop: bool,
    up_down: bool,
}
#[derive(Debug, Clone, Default)]
pub(crate) struct Chart {
    title: Option<Title>,
    series: Vec<Series>,
    /// Draws what is in hidden rows and columns.
    hidden: bool,
    groups: Vec<Group>,
    /// Horizontal and vertical of the primary axes, and then of the secondary ones.
    axes: [[Axis; 2]; 2],
    legend: Option<u8>,
    area: Look,
    plot: Look,
    blanks: u8,
    pub warnings: Vec<&'static str>,
}

/// Reads a chart substream: `it` is after its BOF, and ends after its EOF.
pub(crate) fn read(l: &Workbook, it: &mut Records) -> Option<Chart> {
    let mut stack: Vec<Vec<Rec>> = vec![vec![]];
    let (mut n, mut extra) = (0, 0);
    while let Some((t, d)) = it.next() {
        n += 1;
        match t {
            0x000A => break,
            _ if n > MAX_RECORDS => continue,
            0x1033 if stack.len() < MAX_DEPTH => stack.push(vec![]),
            0x1033 => extra += 1,
            0x1034 if extra > 0 => extra -= 1,
            0x1034 => {
                if stack.len() > 1 {
                    let v = stack.pop()?;
                    if let Some(r) = stack.last_mut().and_then(|s| s.last_mut()) {
                        r.v = v;
                    }
                }
            }
            _ => stack.last_mut()?.push(Rec { t, d, v: vec![] }),
        }
    }
    while stack.len() > 1 {
        let v = stack.pop()?;
        if let Some(r) = stack.last_mut().and_then(|s| s.last_mut()) {
            r.v = v;
        }
    }
    let top = Rec { v: stack.pop()?, ..Default::default() };
    let c = top.get(0x1002)?;
    let hidden = c.get(0x1044).is_some_and(|s| s.d.len() >= 2 && s.u16(0) & 2 == 0);
    let mut r = Chart { area: look(c.get(0x1032)), hidden, blanks: c.get(0x1044).map_or(0, |s| s.d.get(2).copied().unwrap_or(0)), ..Default::default() };
    // Which chart series each series of the file is: trend lines and error bars are series too.
    let mut index: Vec<Option<usize>> = vec![];
    let mut later = vec![];
    for s in c.all(0x1003).take(MAX_SERIES) {
        if let Some(p) = s.get(0x104A) {
            index.push(None);
            later.push((p.u16(0), s));
            continue;
        }
        index.push(Some(r.series.len()));
        r.series.push(series(l, s));
    }
    for (p, s) in later {
        let Some(o) = (p as usize).checked_sub(1).and_then(|p| *index.get(p)?).and_then(|i| r.series.get_mut(i)) else { continue };
        if let Some(t) = s.get(0x104B) {
            o.trends.extend(trend(t));
        } else if let Some(e) = s.get(0x105B) {
            match (e.d.first(), e.d.get(1), e.f64(4)) {
                (Some(d), Some(k), Some(v)) if *k != 4 => o.errors.push((*d, *k, v)),
                _ => r.warnings.push("algunas barras de error de los gráficos no se traducen"),
            }
        }
    }
    // The values kept in the chart: a table for each kind, with a column for each series.
    let mut kind = 0;
    let mut total = 0;
    for x in &top.v {
        if x.t == 0x1065 {
            kind = x.u16(0);
        }
        let value = match x.t {
            0x0203 => x.f64(6).map(Value::Num),
            0x0204 => l.string(&mut L::at(x.d, 6), true).map(Value::Text),
            _ => None,
        };
        let (point, col) = (x.u16(0) as usize, x.u16(2) as usize);
        if let (Some(v), Some(s)) = (value, index.get(col).copied().flatten().and_then(|i| r.series.get_mut(i))) {
            total += 1;
            if point < MAX_POINTS && total < MAX_TOTAL {
                match kind {
                    1 => s.values.kept.insert(point, v),
                    2 => s.categories.kept.insert(point, v),
                    3 => s.bubbles.kept.insert(point, v),
                    _ => None,
                };
            }
        }
    }
    for (k, p) in c.all(0x1041).take(2).enumerate() {
        if k == 0 {
            r.plot = look(p.get(0x1032));
        }
        for a in p.all(0x101D) {
            if let Some(x) = r.axes[k].get_mut(a.u16(0) as usize) {
                *x = axis(l, a);
            }
        }
        for t in p.all(0x1025) {
            match t.get(0x1027).map(|o| o.u16(0)) {
                Some(2) => r.axes[k][1].title = title(l, t),
                Some(3) => r.axes[k][0].title = title(l, t),
                _ => {}
            }
        }
        for g in p.all(0x1014) {
            let Some(kind) = g.v.iter().find(|x| matches!(x.t, 0x1017..=0x101B | 0x103E..=0x1040)) else { continue };
            let flags = kind.u16(match kind.t {
                0x1017 | 0x1019 | 0x101B => 4,
                _ => 0,
            });
            let line = |k: u16| g.all(0x101C).any(|x| x.u16(0) == k);
            r.groups.push(Group {
                id: g.u16(18),
                kind: kind.t,
                flags,
                a: kind.u16(0) as i16,
                b: kind.u16(2),
                vary: g.u16(16) & 1 != 0,
                secondary: k == 1,
                three_d: g.get(0x103A).map(|x| (x.u16(0) as i16, x.u16(2) as i16)),
                hi_low: line(1),
                drop: line(0),
                up_down: g.get(0x103D).is_some(),
            });
            if let Some(x) = g.get(0x1015) {
                r.legend = Some(x.d.get(16).copied().unwrap_or(3));
            }
        }
    }
    // Loose texts: the title, and the labels of series and points.
    for t in c.all(0x1025) {
        let Some(o) = t.get(0x1027) else { continue };
        match o.u16(0) {
            1 => r.title = title(l, t),
            4 => {
                let g = t.u16(24);
                if let Some(s) = index.get(o.u16(2) as usize).copied().flatten().and_then(|i| r.series.get_mut(i)).filter(|_| g & 0x40 == 0) {
                    let labels = (g >> 2 & 1) | (g >> 12 & 1) << 1 | (g >> 11 & 1) << 2 | (g >> 14 & 1) << 4 | (g >> 13 & 1) << 5;
                    if o.u16(4) == 0xFFFF {
                        s.look.labels |= labels;
                    } else if let Some(p) = s.points.iter_mut().find(|p| p.0 == o.u16(4)) {
                        p.1.labels |= labels;
                    } else if s.points.len() < MAX_POINTS {
                        s.points.push((o.u16(4), Look { labels, ..Default::default() }));
                    }
                }
            }
            _ => {}
        }
    }
    for s in &mut r.series {
        s.points.light_sort_by_key(|p| p.0);
    }
    if r.groups.is_empty() {
        r.groups.push(Group { kind: 0x1017, b: 150, ..Default::default() });
    }
    Some(r)
}

/// Line and fill of a frame, a series or a point.
fn look(r: Option<&Rec>) -> Look {
    let Some(r) = r else { return Look::default() };
    let rgb = |v: u32| (v & 0xFF) << 16 | (v & 0xFF00) | (v >> 16 & 0xFF);
    let mut o = Look::default();
    if let Some(x) = r.get(0x1007).filter(|x| x.d.len() >= 10 && x.u16(8) & 1 == 0) {
        const DASHES: [&str; 9] = ["solid", "dash", "sysDot", "dashDot", "lgDashDotDot", "", "solid", "solid", "solid"];
        let width = match x.u16(6) as i16 {
            i16::MIN..=-1 => 3_175,
            0 => 9_525,
            1 => 19_050,
            _ => 28_575,
        };
        let dash = DASHES.get(x.u16(4) as usize).copied().unwrap_or("solid");
        o.line = Some((!dash.is_empty()).then(|| (rgb(u32_(x.d, 0)), width, dash)));
    }
    if let Some(x) = r.get(0x100A).filter(|x| x.d.len() >= 12 && x.u16(10) & 1 == 0) {
        o.fill = Some((x.u16(8) != 0).then(|| rgb(u32_(x.d, 0))));
    }
    if let Some(x) = r.get(0x1009).filter(|x| x.d.len() >= 10 && (x.u16(10) & 1 == 0 || x.u16(8) == 0)) {
        o.marker = Some((x.u16(8), rgb(u32_(x.d, 4))));
    }
    o.smooth = r.get(0x105D).is_some_and(|x| x.u16(0) & 1 != 0);
    o.explosion = r.get(0x100B).map_or(0, |x| x.u16(0).min(400));
    o.labels = r.get(0x100C).map_or(0, |x| x.u16(0) & 0x37);
    o
}

fn source(l: &Workbook, r: &Rec) -> Source {
    let n = r.u16(6) as usize;
    let x = r.d.get(8..8 + n).unwrap_or(&[]);
    if r.d.get(1) != Some(&2) || x.is_empty() {
        return Source::default();
    }
    let mut o = Source { formula: formula::translate(l, x, &[], (0, 0), false), ..Default::default() };
    if l.biff8 && matches!(x[0] & 0x1F, 0x1A | 0x1B) && x[0] >= 0x20 {
        let area = x[0] & 0x1F == 0x1B;
        if let Some((book, a, b)) = l.externals.get(u16_(x, 1) as usize) {
            if a == b && *a >= 0 && l.workbooks.get(*book as usize).is_some_and(|w| w.0) && x.len() == if area { 11 } else { 7 } {
                let column = |i: usize| u16_(x, i) & 0xFF;
                let r = if area { [u16_(x, 3), u16_(x, 5), column(7), column(9)] } else { [u16_(x, 3), u16_(x, 3), column(5), column(5)] };
                o.area = Some((*a as usize, r));
            }
        }
    }
    o
}

fn series(l: &Workbook, s: &Rec) -> Series {
    let mut o = Series { group: s.get(0x1045).map_or(0, |g| g.u16(0)), ..Default::default() };
    let mut last = 0;
    for x in &s.v {
        match x.t {
            0x1051 => {
                last = x.d.first().copied().unwrap_or(0);
                let v = source(l, x);
                match last {
                    0 => o.name = v,
                    1 => o.values = v,
                    2 => o.categories = v,
                    _ => o.bubbles = v,
                }
            }
            0x100D if last == 0 => o.name.text = l.string(&mut L::at(x.d, 2), false),
            0x1006 => {
                let k = look(Some(x));
                if x.u16(0) == 0xFFFF {
                    o.look = k;
                } else if o.points.len() < MAX_POINTS {
                    o.points.push((x.u16(0), k));
                }
            }
            _ => {}
        }
    }
    o
}

fn trend(t: &Rec) -> Option<String> {
    let order = *t.d.get(1)?;
    let kind = match t.d.first()? {
        0 if order <= 1 => "linear",
        0 => "poly",
        1 => "exp",
        2 => "log",
        3 => "power",
        4 => "movingAvg",
        _ => return None,
    };
    let mut o = format!("<c:trendline><c:trendlineType val=\"{kind}\"/>");
    if kind == "poly" {
        let _ = write!(o, "<c:order val=\"{}\"/>", order.clamp(2, 6));
    }
    if kind == "movingAvg" {
        let _ = write!(o, "<c:period val=\"{}\"/>", order.max(2));
    }
    for (tag, i) in [("forward", 12), ("backward", 20)] {
        if let Some(v) = t.f64(i).filter(|v| *v > 0.) {
            let _ = write!(o, "<c:{tag} val=\"{v}\"/>");
        }
    }
    if let Some(v) = t.f64(2) {
        let _ = write!(o, "<c:intercept val=\"{v}\"/>");
    }
    let on = |i: usize| t.d.get(i).is_some_and(|v| *v != 0) as u8;
    let _ = write!(o, "<c:dispRSqr val=\"{}\"/><c:dispEq val=\"{}\"/></c:trendline>", on(11), on(10));
    Some(o)
}

fn title(l: &Workbook, t: &Rec) -> Option<Title> {
    if t.u16(24) & 0x40 != 0 {
        return None;
    }
    let text = l.string(&mut L::at(t.get(0x100D)?.d, 2), false)?;
    if text.trim().is_empty() {
        return None;
    }
    let mut rpr = String::from("<a:rPr");
    let font = t.get(0x1026).and_then(|f| l.fonts.get(f.u16(0) as usize));
    if let Some(f) = font {
        let _ = write!(rpr, " sz=\"{}\" b=\"{}\" i=\"{}\"", (f.height as u32 * 5).clamp(100, 400_000), f.bold as u8, f.italic as u8);
    }
    rpr.push('>');
    if let Some(c) = font.and_then(|f| l.color(f.color)) {
        let _ = write!(rpr, "<a:solidFill><a:srgbClr val=\"{c:06X}\"/></a:solidFill>");
    }
    rpr.push_str("</a:rPr>");
    Some(Title { text, rpr })
}

fn axis(l: &Workbook, a: &Rec) -> Axis {
    let mut o = Axis { there: true, between: true, ..Default::default() };
    if let Some(r) = a.get(0x1020) {
        let g = r.u16(6);
        (o.between, o.cross_max, o.reversed) = (g & 1 != 0, g & 2 != 0, g & 4 != 0);
        o.cross = Some(r.u16(0) as f64).filter(|c| *c > 1.);
        o.skip = (r.u16(2), r.u16(4));
    }
    if let Some(r) = a.get(0x101F) {
        let g = r.u16(40);
        o.log = g & 0x20 != 0;
        let v = |k: usize| r.f64(8 * k).filter(|_| g >> k & 1 == 0).map(|v| if o.log && k != 2 && k != 3 { 10f64.powf(v) } else { v }).filter(|v| v.is_finite());
        o.limits = [v(0), v(1), v(2).filter(|v| *v > 0.), v(3).filter(|v| *v > 0.)];
        o.cross = v(4);
        (o.reversed, o.cross_max) = (g & 0x40 != 0, g & 0x80 != 0);
    }
    o.tick = a.get(0x101E).filter(|t| t.d.len() >= 3).map(|t| (t.d[0], t.d[1], t.d[2]));
    for x in a.all(0x1021) {
        match x.u16(0) {
            1 => o.major = true,
            2 => o.minor = true,
            _ => {}
        }
    }
    let id = a.get(0x104E).map_or(0, |f| f.u16(0));
    o.format = if id == 0 { None } else { l.formats.iter().find(|f| f.0 == id).map(|f| f.1.clone()).or_else(|| builtin(id)) };
    o
}
/// The formats that BIFF does not write out.
fn builtin(id: u16) -> Option<String> {
    Some(match id {
        1 => "0",
        2 => "0.00",
        3 => "#,##0",
        4 => "#,##0.00",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        14 => "m/d/yyyy",
        15 => "d-mmm-yy",
        16 => "d-mmm",
        17 => "mmm-yy",
        20 => "h:mm",
        21 => "h:mm:ss",
        _ => return None,
    }.into())
}

fn esc(s: &str) -> String {
    let mut o = String::new();
    xml_escape(&mut o, s);
    o
}
fn srgb(c: u32) -> String {
    format!("<a:solidFill><a:srgbClr val=\"{c:06X}\"/></a:solidFill>")
}

/// The value of a cell as the chart keeps it.
fn plain(l: &Workbook, v: &Value) -> Option<Value> {
    match v {
        Value::Num(n) => Some(Value::Num(*n)),
        Value::Sst(i) => Some(Value::Text(l.sst.get(*i as usize)?.text.clone())),
        Value::Text(t) => Some(Value::Text(t.clone())),
        Value::Bool(b) => Some(Value::Num(*b as u8 as f64)),
        Value::Formula(f) => match &f.result {
            Value::Formula(_) => None,
            v => plain(l, v),
        },
        _ => None,
    }
}

impl Source {
    fn is_empty(&self) -> bool {
        self.formula.is_none() && self.kept.is_empty() && self.text.is_none()
    }
    /// Number of points and their values: those of the cells if they are in this workbook.
    fn points(&self, l: &Workbook, budget: &mut usize) -> (usize, BTreeMap<usize, Value>) {
        if let Some((h, [f0, f1, c0, c1])) = self.area {
            if let Some(h) = l.sheets.get(h).filter(|_| f0 <= f1 && c0 <= c1) {
                let columns = (c1 - c0) as usize + 1;
                let n = ((f1 - f0) as usize + 1) * columns;
                let n = n.min(MAX_POINTS);
                let mut m = BTreeMap::new();
                let start = h.cells.partition_point(|c| c.f < f0);
                for c in h.cells[start..].iter().take_while(|c| c.f <= f1).filter(|c| c.c >= c0 && c.c <= c1) {
                    let i = (c.f - f0) as usize * columns + (c.c - c0) as usize;
                    if i >= n || *budget == 0 {
                        break;
                    }
                    if let Some(v) = plain(l, &c.v) {
                        *budget -= 1;
                        m.insert(i, v);
                    }
                }
                return (n, m);
            }
        }
        (self.kept.keys().next_back().map_or(0, |k| k + 1), self.kept.clone())
    }
    /// `strRef`, `numRef` or the literal values.
    fn xml(&self, o: &mut String, l: &Workbook, text: bool, budget: &mut usize) {
        let (n, m) = self.points(l, budget);
        let kind = if text { "str" } else { "num" };
        match &self.formula {
            Some(f) => {
                let _ = write!(o, "<c:{kind}Ref><c:f>{}</c:f><c:{kind}Cache>", esc(f));
            }
            None => {
                let _ = write!(o, "<c:{kind}Lit>");
            }
        }
        if !text {
            o.push_str("<c:formatCode>General</c:formatCode>");
        }
        let _ = write!(o, "<c:ptCount val=\"{n}\"/>");
        for (i, v) in m {
            let mut x = String::new();
            match v {
                Value::Num(v) => num(&mut x, v),
                Value::Text(t) if text => xml_escape(&mut x, &t),
                _ => continue,
            }
            let _ = write!(o, "<c:pt idx=\"{i}\"><c:v>{x}</c:v></c:pt>");
        }
        match &self.formula {
            Some(_) => {
                let _ = write!(o, "</c:{kind}Cache></c:{kind}Ref>");
            }
            None => {
                let _ = write!(o, "</c:{kind}Lit>");
            }
        }
    }
    fn has_text(&self, l: &Workbook) -> bool {
        self.points(l, &mut MAX_POINTS.clone()).1.values().any(|v| matches!(v, Value::Text(_)))
    }
}

fn labels(o: &mut String, g: u16) {
    let on = |k: u16| (g >> k & 1) as u8;
    let _ = write!(o, "<c:showLegendKey val=\"0\"/><c:showVal val=\"{}\"/><c:showCatName val=\"{}\"/><c:showSerName val=\"0\"/><c:showPercent val=\"{}\"/><c:showBubbleSize val=\"{}\"/>", on(0), on(4) | on(2), on(1) | on(2), on(5));
}

fn outline(o: &mut String, line: Option<(u32, i32, &str)>) {
    match line {
        Some((c, w, d)) => {
            let _ = write!(o, "<a:ln w=\"{w}\">{}<a:prstDash val=\"{d}\"/></a:ln>", srgb(c));
        }
        None => o.push_str("<a:ln><a:noFill/></a:ln>"),
    }
}
fn frame(o: &mut String, k: &Look) {
    if k.fill.is_none() && k.line.is_none() {
        return;
    }
    o.push_str("<c:spPr>");
    match k.fill {
        Some(Some(c)) => o.push_str(&srgb(c)),
        Some(None) => o.push_str("<a:noFill/>"),
        None => {}
    }
    if let Some(x) = k.line {
        outline(o, x);
    }
    o.push_str("</c:spPr>");
}
fn title_xml(o: &mut String, t: &Title) {
    o.push_str("<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/>");
    for line in t.text.split(['\n', '\r']) {
        let _ = write!(o, "<a:p><a:r>{}<a:t>{}</a:t></a:r></a:p>", t.rpr, esc(line));
    }
    o.push_str("</c:rich></c:tx><c:overlay val=\"0\"/></c:title>");
}

impl Chart {
    pub(crate) fn xml(&self, l: &Workbook) -> String {
        let mut o = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><c:roundedCorners val=\"0\"/><c:chart>");
        match &self.title {
            Some(t) => title_xml(&mut o, t),
            None => o.push_str("<c:autoTitleDeleted val=\"1\"/>"),
        }
        if let Some((rot, elev)) = self.groups.iter().find_map(|g| g.three_d) {
            let _ = write!(o, "<c:view3D><c:rotX val=\"{}\"/><c:rotY val=\"{}\"/></c:view3D>", elev.clamp(-90, 90), rot.rem_euclid(360));
        }
        o.push_str("<c:plotArea><c:layout/>");
        let mut budget = MAX_TOTAL;
        let mut used = [false; 2];
        for g in &self.groups {
            let mine: Vec<(usize, &Series)> = self.series.iter().enumerate().filter(|(_, s)| s.group == g.id || (self.groups.len() == 1)).collect();
            if mine.is_empty() && self.groups.len() > 1 {
                continue;
            }
            used[g.secondary as usize] |= g.kind != 0x1019;
            self.group(&mut o, l, g, &mine, &mut budget);
        }
        for k in 0..2 {
            if used[k] {
                self.axes(&mut o, k);
            }
        }
        frame(&mut o, &self.plot);
        o.push_str("</c:plotArea>");
        if let Some(p) = self.legend {
            let p = match p {
                0 => "b",
                1 => "tr",
                2 => "t",
                4 => "l",
                _ => "r",
            };
            let _ = write!(o, "<c:legend><c:legendPos val=\"{p}\"/><c:overlay val=\"0\"/></c:legend>");
        }
        let _ = write!(o, "<c:plotVisOnly val=\"{}\"/><c:dispBlanksAs val=\"{}\"/></c:chart>", !self.hidden as u8, ["gap", "zero", "span"].get(self.blanks as usize).unwrap_or(&"gap"));
        frame(&mut o, &self.area);
        o.push_str("</c:chartSpace>");
        o
    }

    fn group(&self, o: &mut String, l: &Workbook, g: &Group, mine: &[(usize, &Series)], budget: &mut usize) {
        let on = |k: u16| g.flags >> k & 1 != 0;
        let three = g.three_d.is_some();
        let bubble = g.kind == 0x101B && on(0);
        let tag = match g.kind {
            0x1017 if three => "bar3DChart",
            0x1017 => "barChart",
            0x101A if three => "area3DChart",
            0x101A => "areaChart",
            0x1019 if g.b > 0 => "doughnutChart",
            0x1019 if three => "pie3DChart",
            0x1019 => "pieChart",
            0x101B if bubble => "bubbleChart",
            0x101B => "scatterChart",
            0x103E | 0x1040 => "radarChart",
            _ => "lineChart",
        };
        let grouping = |stacked: bool, percent: bool, no: &'static str| if percent { "percentStacked" } else if stacked { "stacked" } else { no };
        let _ = write!(o, "<c:{tag}>");
        match g.kind {
            0x1017 => {
                let _ = write!(o, "<c:barDir val=\"{}\"/><c:grouping val=\"{}\"/>", if on(0) { "bar" } else { "col" }, grouping(on(1), on(2), "clustered"));
            }
            0x101A => {
                let _ = write!(o, "<c:grouping val=\"{}\"/>", grouping(on(0), on(1), "standard"));
            }
            0x101B if !bubble => o.push_str("<c:scatterStyle val=\"lineMarker\"/>"),
            0x103E | 0x1040 => {
                let _ = write!(o, "<c:radarStyle val=\"{}\"/>", if g.kind == 0x1040 { "filled" } else { "marker" });
            }
            0x1019 | 0x101B => {}
            _ => {
                let _ = write!(o, "<c:grouping val=\"{}\"/>", if g.kind == 0x1018 { grouping(on(0), on(1), "standard") } else { "standard" });
            }
        }
        let _ = write!(o, "<c:varyColors val=\"{}\"/>", g.vary as u8);
        for (i, s) in mine {
            self.series_xml(o, l, g, *i, s, budget);
        }
        let axes = if g.secondary { [3, 4] } else { [1, 2] };
        match g.kind {
            0x1017 => {
                let _ = write!(o, "<c:gapWidth val=\"{}\"/>", g.b.min(500));
                if !three {
                    let _ = write!(o, "<c:overlap val=\"{}\"/>", (-(g.a as i32)).clamp(-100, 100));
                }
            }
            0x1019 => {
                if !three || g.b > 0 {
                    let _ = write!(o, "<c:firstSliceAng val=\"{}\"/>", (g.a as u16) % 360);
                }
                if g.b > 0 {
                    let _ = write!(o, "<c:holeSize val=\"{}\"/>", g.b.clamp(10, 90));
                }
            }
            0x101B if bubble => {
                let _ = write!(o, "<c:bubbleScale val=\"{}\"/>", (g.a as u16).min(300));
            }
            0x101B | 0x101A | 0x103E | 0x1040 => {}
            _ => {
                for (there, tag) in [(g.drop, "dropLines"), (g.hi_low, "hiLowLines")] {
                    if there {
                        let _ = write!(o, "<c:{tag}/>");
                    }
                }
                if g.up_down {
                    o.push_str("<c:upDownBars><c:gapWidth val=\"150\"/><c:upBars/><c:downBars/></c:upDownBars>");
                }
                o.push_str("<c:marker val=\"1\"/>");
            }
        }
        if g.kind != 0x1019 {
            let _ = write!(o, "<c:axId val=\"{}\"/><c:axId val=\"{}\"/>", axes[0], axes[1]);
            if tag == "bar3DChart" {
                o.push_str("<c:axId val=\"0\"/>");
            }
        }
        let _ = write!(o, "</c:{tag}>");
    }

    fn series_xml(&self, o: &mut String, l: &Workbook, g: &Group, i: usize, s: &Series, budget: &mut usize) {
        let xy = g.kind == 0x101B;
        let bubble = xy && g.flags & 1 != 0;
        let round = g.kind == 0x1019;
        let by_line = !matches!(g.kind, 0x1017 | 0x1019 | 0x101A | 0x1040) && !bubble;
        // The automatic colours are the last ones of the palette: 8 for fills and 8 for lines.
        let automatic = |i: usize| l.palette.get(if by_line { 24 } else { 16 } + i % 8).copied().unwrap_or(0x99_99FF);
        let _ = write!(o, "<c:ser><c:idx val=\"{i}\"/><c:order val=\"{i}\"/>");
        if s.name.formula.is_some() {
            o.push_str("<c:tx>");
            s.name.xml(o, l, true, budget);
            o.push_str("</c:tx>");
        } else if let Some(t) = &s.name.text {
            let _ = write!(o, "<c:tx><c:v>{}</c:v></c:tx>", esc(t));
        }
        let shape = |o: &mut String, k: &Look, i: usize, base: &Look| {
            o.push_str("<c:spPr>");
            if !by_line {
                match k.fill.or(base.fill) {
                    Some(None) => o.push_str("<a:noFill/>"),
                    c => o.push_str(&srgb(c.flatten().unwrap_or_else(|| automatic(i)))),
                }
            }
            match k.line.or(base.line) {
                Some(x) => outline(o, x),
                None if by_line => outline(o, Some((automatic(i), 9_525, "solid"))),
                None => {}
            }
            o.push_str("</c:spPr>");
        };
        if !(round && g.vary) || s.look.fill.is_some() {
            shape(o, &s.look, i, &Look::default());
        }
        if g.kind == 0x1017 || bubble {
            o.push_str("<c:invertIfNegative val=\"0\"/>");
        }
        if round && s.look.explosion > 0 {
            let _ = write!(o, "<c:explosion val=\"{}\"/>", s.look.explosion);
        }
        if by_line {
            const SYMBOLS: [&str; 10] = ["none", "square", "diamond", "triangle", "x", "star", "dash", "dash", "circle", "plus"];
            match s.look.marker {
                Some((0, _)) => o.push_str("<c:marker><c:symbol val=\"none\"/></c:marker>"),
                Some((k, c)) => {
                    let _ = write!(o, "<c:marker><c:symbol val=\"{}\"/><c:size val=\"5\"/><c:spPr>{}</c:spPr></c:marker>", SYMBOLS.get(k as usize).unwrap_or(&"square"), srgb(c));
                }
                None => {}
            }
        }
        // A pie in several colours says those of its points, since the file has no theme.
        let mut points: BTreeMap<usize, Look> = ooxml::light_sort::small_map(s.points.iter().map(|(i, k)| (*i as usize, k.clone())));
        if g.vary && (round || g.kind == 0x1017) && s.look.fill.is_none() && (round || self.series.len() == 1) {
            let n = s.values.points(l, &mut MAX_POINTS.clone()).0;
            for i in 0..n.min(100) {
                points.entry(i).or_default();
            }
        }
        for (i, k) in points.iter().filter(|(_, k)| k.labels == 0 || k.fill.is_some() || k.line.is_some()) {
            let _ = write!(o, "<c:dPt><c:idx val=\"{i}\"/>");
            if g.kind == 0x1017 || bubble {
                o.push_str("<c:invertIfNegative val=\"0\"/>");
            }
            o.push_str("<c:bubble3D val=\"0\"/>");
            if round && k.explosion > 0 {
                let _ = write!(o, "<c:explosion val=\"{}\"/>", k.explosion);
            }
            shape(o, k, *i, &s.look);
            o.push_str("</c:dPt>");
        }
        if s.look.labels != 0 || s.points.iter().any(|p| p.1.labels != 0) {
            o.push_str("<c:dLbls>");
            for (i, k) in s.points.iter().filter(|p| p.1.labels != 0) {
                let _ = write!(o, "<c:dLbl><c:idx val=\"{i}\"/>");
                labels(o, k.labels);
                o.push_str("</c:dLbl>");
            }
            labels(o, s.look.labels);
            o.push_str("</c:dLbls>");
        }
        if !round && !matches!(g.kind, 0x103E | 0x1040) {
            s.trends.iter().for_each(|t| o.push_str(t));
            for (dir, plus) in [("x", 1u8), ("y", 3)] {
                let find = |d: u8| s.errors.iter().find(|e| e.0 == d);
                let (a, b) = (find(plus), find(plus + 1));
                let Some((_, kind, v)) = a.or(b) else { continue };
                if dir == "x" && !xy {
                    continue;
                }
                let side = if a.is_some() && b.is_some() { "both" } else if a.is_some() { "plus" } else { "minus" };
                let kind = match kind {
                    1 => "percentage",
                    2 => "fixedVal",
                    3 => "stdDev",
                    _ => "stdErr",
                };
                let _ = write!(o, "<c:errBars><c:errDir val=\"{dir}\"/><c:errBarType val=\"{side}\"/><c:errValType val=\"{kind}\"/><c:noEndCap val=\"0\"/><c:val val=\"{v}\"/></c:errBars>");
            }
        }
        if !s.categories.is_empty() {
            let tag = if xy { "xVal" } else { "cat" };
            let _ = write!(o, "<c:{tag}>");
            s.categories.xml(o, l, s.categories.has_text(l), budget);
            let _ = write!(o, "</c:{tag}>");
        }
        let tag = if xy { "yVal" } else { "val" };
        let _ = write!(o, "<c:{tag}>");
        s.values.xml(o, l, false, budget);
        let _ = write!(o, "</c:{tag}>");
        if bubble && !s.bubbles.is_empty() {
            o.push_str("<c:bubbleSize>");
            s.bubbles.xml(o, l, false, budget);
            o.push_str("</c:bubbleSize>");
        }
        if by_line && !matches!(g.kind, 0x103E | 0x1040) {
            let _ = write!(o, "<c:smooth val=\"{}\"/>", s.look.smooth as u8);
        }
        o.push_str("</c:ser>");
    }

    fn axes(&self, o: &mut String, k: usize) {
        let g = self.groups.iter().find(|g| g.secondary == (k == 1) && g.kind != 0x1019);
        let xy = g.is_some_and(|g| g.kind == 0x101B);
        let horizontal = g.is_some_and(|g| g.kind == 0x1017 && g.flags & 1 != 0);
        let radar = g.is_some_and(|g| matches!(g.kind, 0x103E | 0x1040));
        for w in 0..2 {
            let (a, other) = (&self.axes[k][w], &self.axes[k][1 - w]);
            let (id, crossed) = (2 * k + w + 1, 2 * k + 2 - w);
            let value = xy || w == 1;
            let tag = if value { "valAx" } else { "catAx" };
            let _ = write!(o, "<c:{tag}><c:axId val=\"{id}\"/><c:scaling>");
            if a.log {
                o.push_str("<c:logBase val=\"10\"/>");
            }
            let _ = write!(o, "<c:orientation val=\"{}\"/>", if a.reversed { "maxMin" } else { "minMax" });
            for (tag, v) in [("max", a.limits[1]), ("min", a.limits[0])] {
                if let Some(v) = v {
                    let _ = write!(o, "<c:{tag} val=\"{v}\"/>");
                }
            }
            let side = match (w == 0, horizontal, k) {
                (true, false, _) => "b",
                (true, true, 0) | (false, false, 0) => "l",
                (false, true, 0) => "b",
                (false, true, _) => "t",
                _ => "r",
            };
            let _ = write!(o, "</c:scaling><c:delete val=\"{}\"/><c:axPos val=\"{side}\"/>", !a.there as u8);
            if a.major || (radar && a.there) {
                o.push_str("<c:majorGridlines/>");
            }
            if a.minor {
                o.push_str("<c:minorGridlines/>");
            }
            if let Some(t) = &a.title {
                title_xml(o, t);
            }
            let _ = write!(o, "<c:numFmt formatCode=\"{}\" sourceLinked=\"{}\"/>", esc(a.format.as_deref().unwrap_or("General")), a.format.is_none() as u8);
            let mark = |v: u8| ["none", "in", "out", "cross"].get(v as usize).copied().unwrap_or("out");
            let (major, minor, label) = a.tick.unwrap_or((2, 0, 3));
            let _ = write!(o, "<c:majorTickMark val=\"{}\"/><c:minorTickMark val=\"{}\"/><c:tickLblPos val=\"{}\"/><c:crossAx val=\"{crossed}\"/>", mark(major), mark(minor), ["none", "low", "high", "nextTo"].get(label as usize).unwrap_or(&"nextTo"));
            match other.cross {
                _ if other.cross_max => o.push_str("<c:crosses val=\"max\"/>"),
                Some(v) => {
                    let _ = write!(o, "<c:crossesAt val=\"{v}\"/>");
                }
                None => o.push_str("<c:crosses val=\"autoZero\"/>"),
            }
            if value {
                let _ = write!(o, "<c:crossBetween val=\"{}\"/>", if xy || !other.between { "midCat" } else { "between" });
                for (tag, v) in [("majorUnit", a.limits[2]), ("minorUnit", a.limits[3])] {
                    if let Some(v) = v.filter(|_| !a.log) {
                        let _ = write!(o, "<c:{tag} val=\"{v}\"/>");
                    }
                }
            } else {
                o.push_str("<c:auto val=\"1\"/><c:lblAlgn val=\"ctr\"/><c:lblOffset val=\"100\"/>");
                for (tag, v) in [("tickLblSkip", a.skip.0), ("tickMarkSkip", a.skip.1)] {
                    if v > 1 {
                        let _ = write!(o, "<c:{tag} val=\"{v}\"/>");
                    }
                }
                o.push_str("<c:noMultiLvlLbl val=\"0\"/>");
            }
            let _ = write!(o, "</c:{tag}>");
        }
    }
}
