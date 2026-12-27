//! Create, change and remove conditional formatting rules.
//! Rules that are not touched are copied as they are from the XML; new ones are written here.
use crate::conditional::{self, CfRule};
use crate::edit::{err, Editor, R};
use crate::dump::{around, insert, ORDER};
use crate::{letters, Workbook, Range};
use ooxml::tree::{escape, Elem, Child};
use ooxml::theme::{picked::sml_text, Color};
use ooxml::xml::Node;
use std::sync::Arc;

/// What a rule says, in the form in which it is edited.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Definition {
    /// Type in the XML: `cellIs`, `expression`, `containsText`, `top10`, `colorScale`, `iconSet`…
    pub kind: String,
    /// Operator of `cellIs`, or the period of `timePeriod`.
    pub operator: String,
    pub formulas: Vec<String>,
    pub text: String,
    /// How many, in top and bottom rules.
    pub range: f64,
    pub pct: bool,
    pub bottom: bool,
    /// In above/below average rules.
    pub over: bool,
    pub same: bool,
    /// How many standard deviations away from the average, or none.
    pub deviations: u32,
    /// Colors of the scale (two or three) or of the bar (one).
    pub colors: Vec<Color>,
    /// Name of the icon set, like `3TrafficLights1`.
    pub icons: String,
    /// Those chosen one by one instead, each with its set and its number in it.
    pub own_icons: Vec<(String, u8)>,
    pub reverse: bool,
    /// Only the icon or the bar, without the value.
    pub icon_only: bool,
    pub stop: bool,
    /// Where each colour of the scale is, the two ends of the bar, or where each icon starts.
    /// Without any, the usual ones.
    pub limits: Vec<Limit>,
    /// What a bar has besides its colour.
    pub bar: Option<Bar>,
}

/// A point of the values of a rule.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Limit {
    /// `min`, `max`, `autoMin`, `autoMax`, `num`, `percent`, `percentile` or `formula`.
    pub kind: String,
    /// A number, or a formula in English.
    pub value: String,
    /// The icon starts past that value, not at it.
    pub past: bool,
}
impl Limit {
    pub fn new(kind: &str, value: &str) -> Limit {
        Limit { kind: kind.into(), value: value.into(), past: false }
    }
    pub(crate) fn read(c: &Node) -> Limit {
        let kind = c.attr("type").unwrap_or("num");
        let value = c.attr("val").or(c.child("f").map(|f| f.text.trim())).unwrap_or("");
        Limit { kind: kind.into(), value: if has_value(kind) { value.into() } else { String::new() }, past: c.attr("gte").is_some_and(|g| g == "0" || g == "false") }
    }
    fn xml(&self, pre: &str) -> String {
        // The automatic ends are only for the extension.
        let kind = match &*self.kind {
            "autoMin" => "min",
            "autoMax" => "max",
            k => k,
        };
        let value = if has_value(kind) { format!(" val=\"{}\"", escape(self.value.trim_start_matches('='))) } else { String::new() };
        format!("<{pre}cfvo type=\"{}\"{value}{}/>", escape(kind), if self.past { " gte=\"0\"" } else { "" })
    }
    fn xml_extended(&self) -> String {
        let past = if self.past { " gte=\"0\"" } else { "" };
        if !has_value(&self.kind) {
            return format!("<x14:cfvo type=\"{}\"{past}/>", escape(&self.kind));
        }
        format!("<x14:cfvo type=\"{}\"{past}><xm:f>{}</xm:f></x14:cfvo>", escape(&self.kind), escape(self.value.trim_start_matches('=')))
    }
}
/// Whether a limit of that kind says a number or a formula.
pub fn has_value(kind: &str) -> bool {
    !matches!(kind, "min" | "max" | "autoMin" | "autoMax")
}
/// Where the axis of a data bar goes.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum AxisPlace {
    #[default]
    Automatic,
    Middle,
    /// None: the negatives go to the right too.
    None,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub negative: Color,
    pub axis: Color,
    pub place: AxisPlace,
    pub gradient: bool,
    /// Shortest and longest, as a percentage of the cell.
    pub length: [f64; 2],
    /// The negatives are like the rest: their colour is that of the bar.
    pub alike: bool,
    /// What is not edited here, as it came: attributes, and the colours of the borders.
    pub kept: [String; 3],
}
impl Default for Bar {
    fn default() -> Bar {
        Bar { negative: 0xFF0000, axis: 0, place: AxisPlace::Automatic, gradient: true, length: [0., 100.], alike: false, kept: Default::default() }
    }
}
impl Bar {
    /// Takes from the twin of a bar what is not edited.
    pub(crate) fn keep(&mut self, e: &Node) {
        let mut all = String::new();
        for k in ["border", "direction", "negativeBarBorderColorSameAsPositive"] {
            if let Some(v) = e.attr(k) {
                all += &format!(" {k}=\"{}\"", escape(v));
            }
        }
        let color = |n: &str| {
            let Some(c) = e.child(n) else { return String::new() };
            let mut s = format!("<x14:{n}");
            for k in ["auto", "indexed", "rgb", "theme", "tint"] {
                if let Some(v) = c.attr(k) {
                    s += &format!(" {k}=\"{}\"", escape(v));
                }
            }
            s + "/>"
        };
        self.alike = e.attr("negativeBarColorSameAsPositive").is_some_and(|x| x == "1" || x == "true");
        self.kept = [all, color("borderColor"), color("negativeBorderColor")];
    }
}
const X14: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";
const XM: &str = "http://schemas.microsoft.com/office/excel/2006/main";
/// The extension of a sheet with its conditional formats.
const EXTENSION: &str = "{78C0D931-6437-407d-A8EE-F0AAD7539E65}";

/// Format of a rule: what goes into the `dxf`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Format {
    pub fill: Option<Color>,
    pub color: Option<Color>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
}

/// A rule of the new list.
#[derive(Clone, Debug)]
pub struct NewRule {
    pub ranges: Vec<Range>,
    pub source: RuleSource,
}
#[derive(Clone, Debug)]
pub enum RuleSource {
    /// The existing one, by its order number in the file.
    Equals(u32),
    New(Definition, Option<Format>),
    /// The existing one on other cells: its formulas are seen from the first of them.
    Moved(u32),
    /// Like another, maybe of another sheet, with the format it has in the list of the workbook.
    Like(Box<Definition>, Option<usize>),
}

const MAX_LIMITS: usize = 8;

/// Icon sets with their number of icons. The last `NEW_ICONS` go in the extension of the sheet.
pub const ICONS: [(&str, u8); 20] = [
    ("3Arrows", 3),
    ("3ArrowsGray", 3),
    ("3Flags", 3),
    ("3TrafficLights1", 3),
    ("3TrafficLights2", 3),
    ("3Signs", 3),
    ("3Symbols", 3),
    ("3Symbols2", 3),
    ("4Arrows", 4),
    ("4ArrowsGray", 4),
    ("4RedToBlack", 4),
    ("4Rating", 4),
    ("4TrafficLights", 4),
    ("5Arrows", 5),
    ("5ArrowsGray", 5),
    ("5Rating", 5),
    ("5Quarters", 5),
    ("3Stars", 3),
    ("3Triangles", 3),
    ("5Boxes", 5),
];
const NEW_ICONS: usize = 3;
/// The icons chosen one by one in a set: from which each one is, and its number there.
pub(crate) fn own_icons(e: &Node) -> Vec<(String, u8)> {
    if !e.attr("custom").is_some_and(|x| x == "1" || x == "true") {
        return vec![];
    }
    e.all_items("cfIcon").take(MAX_LIMITS).map(|x| (x.attr("iconSet").unwrap_or("NoIcons").into(), x.num("iconId").unwrap_or(0))).collect()
}
pub fn icons_of(name: &str) -> u8 {
    ICONS.iter().find(|x| x.0 == name).map_or(match name.as_bytes().first() {
        Some(b'4') => 4,
        Some(b'5') => 5,
        _ => 3,
    }, |x| x.1)
}

impl Definition {
    /// Reads the rule so it can be edited.
    pub(crate) fn read(r: &Node, color: &dyn Fn(&Node) -> Option<Color>) -> Definition {
        let on = |k: &str, d: bool| r.attr(k).map_or(d, |x| x == "1" || x == "true");
        let kind = r.attr("type").unwrap_or("").to_string();
        let mut d = Definition {
            operator: r.attr("operator").or(r.attr("timePeriod")).unwrap_or("").into(),
            formulas: r.all_items("formula").map(|f| crate::arrays::known_names(f.text.trim().into())).collect(),
            text: r.attr("text").unwrap_or("").into(),
            range: r.num("rank").unwrap_or(10.),
            pct: on("percent", false),
            bottom: on("bottom", false),
            over: on("aboveAverage", true),
            same: on("equalAverage", false),
            deviations: r.num("stdDev").unwrap_or(0),
            stop: on("stopIfTrue", false),
            ..Default::default()
        };
        match kind.as_str() {
            "colorScale" | "dataBar" => {
                if let Some(e) = r.child(&kind) {
                    d.colors = e.all_items("color").filter_map(color).collect();
                    d.limits = e.all_items("cfvo").take(MAX_LIMITS).map(Limit::read).collect();
                    d.icon_only = kind == "dataBar" && e.attr("showValue").is_some_and(|x| x == "0" || x == "false");
                }
            }
            "iconSet" => {
                if let Some(e) = r.child("iconSet") {
                    d.icons = e.attr("iconSet").unwrap_or("3TrafficLights1").into();
                    d.limits = e.all_items("cfvo").take(MAX_LIMITS).map(Limit::read).collect();
                    d.reverse = e.attr("reverse").is_some_and(|x| x == "1" || x == "true");
                    d.icon_only = e.attr("showValue").is_some_and(|x| x == "0" || x == "false");
                    d.own_icons = own_icons(e);
                }
            }
            _ => {}
        }
        d.kind = kind;
        d
    }
    /// The same rule when its first cell is another, that many rows and columns away.
    pub(crate) fn seen_from(&self, df: i64, dc: i64) -> Definition {
        let mut d = self.clone();
        d.formulas.iter_mut().for_each(|f| *f = crate::functions::shift(f, df, dc));
        d
    }
    /// Equivalent formula that Excel also writes, with the top-left cell.
    fn own_formula(&self, (f, c): (u32, u32)) -> Option<String> {
        let a = format!("{}{}", letters(c), f + 1);
        let t = format!("\"{}\"", self.text.replace('"', "\"\""));
        Some(match self.kind.as_str() {
            "containsText" => format!("NOT(ISERROR(SEARCH({t},{a})))"),
            "notContainsText" => format!("ISERROR(SEARCH({t},{a}))"),
            "beginsWith" => format!("LEFT({a},LEN({t}))={t}"),
            "endsWith" => format!("RIGHT({a},LEN({t}))={t}"),
            "containsBlanks" => format!("LEN(TRIM({a}))=0"),
            "notContainsBlanks" => format!("LEN(TRIM({a}))>0"),
            "containsErrors" => format!("ISERROR({a})"),
            "notContainsErrors" => format!("NOT(ISERROR({a}))"),
            "timePeriod" => match self.operator.as_str() {
                "today" => format!("FLOOR({a},1)=TODAY()"),
                "yesterday" => format!("FLOOR({a},1)=TODAY()-1"),
                "tomorrow" => format!("FLOOR({a},1)=TODAY()+1"),
                "last7Days" => format!("AND(TODAY()-FLOOR({a},1)<=6,FLOOR({a},1)<=TODAY())"),
                "thisWeek" => format!("AND(TODAY()-ROUNDDOWN({a},0)<=WEEKDAY(TODAY())-1,ROUNDDOWN({a},0)-TODAY()<=7-WEEKDAY(TODAY()))"),
                "lastWeek" => format!("AND(TODAY()-ROUNDDOWN({a},0)>=(WEEKDAY(TODAY())),TODAY()-ROUNDDOWN({a},0)<(WEEKDAY(TODAY())+7))"),
                "nextWeek" => format!("AND(ROUNDDOWN({a},0)-TODAY()>(7-WEEKDAY(TODAY())),ROUNDDOWN({a},0)-TODAY()<(15-WEEKDAY(TODAY())))"),
                "thisMonth" => format!("AND(MONTH({a})=MONTH(TODAY()),YEAR({a})=YEAR(TODAY()))"),
                "lastMonth" => format!("AND(MONTH({a})=MONTH(EDATE(TODAY(),0-1)),YEAR({a})=YEAR(EDATE(TODAY(),0-1)))"),
                "nextMonth" => format!("AND(MONTH({a})=MONTH(EDATE(TODAY(),0+1)),YEAR({a})=YEAR(EDATE(TODAY(),0+1)))"),
                _ => return None,
            },
            _ => return None,
        })
    }
    /// Its limits, or the usual ones if they are not `n`: from the lowest to the highest value, with
    /// the middle one in the middle, or icons with the same room.
    pub fn limits(&self, n: usize) -> Vec<Limit> {
        if self.limits.len() == n {
            return self.limits.clone();
        }
        match (&*self.kind, n) {
            ("iconSet", _) => (0..n).map(|i| Limit::new("percent", &(i * 100 / n).to_string())).collect(),
            ("dataBar", _) if self.bar.is_some() => vec![Limit::new("autoMin", ""), Limit::new("autoMax", "")],
            (_, 3) => vec![Limit::new("min", ""), Limit::new("percentile", "50"), Limit::new("max", "")],
            _ => vec![Limit::new("min", ""), Limit::new("max", "")],
        }
    }
    /// The twin rule of a bar, with what Excel 2007 did not have.
    fn twin_xml(&self, id: &str, ranges: &str) -> Option<String> {
        let b = self.bar.as_ref().filter(|_| self.kind == "dataBar")?;
        let place = match b.place {
            AxisPlace::Automatic => "automatic",
            AxisPlace::Middle => "middle",
            AxisPlace::None => "none",
        };
        let limits: String = self.limits(2).iter().map(Limit::xml_extended).collect();
        let shown = if self.icon_only { " showValue=\"0\"" } else { "" };
        let [all, border, negative_border] = &b.kept;
        let (alike, negative) = if b.alike && self.colors.first() == Some(&b.negative) {
            (" negativeBarColorSameAsPositive=\"1\"", String::new())
        } else {
            ("", format!("<x14:negativeFillColor{}/>", sml_text(b.negative)))
        };
        Some(format!(
            "<x14:conditionalFormatting xmlns:x14=\"{X14}\" xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"><x14:cfRule type=\"dataBar\" id=\"{id}\"><x14:dataBar minLength=\"{}\" maxLength=\"{}\"{shown} gradient=\"{}\" axisPosition=\"{place}\"{alike}{all}>{limits}{border}{negative}{negative_border}<x14:axisColor{}/></x14:dataBar></x14:cfRule><xm:sqref>{ranges}</xm:sqref></x14:conditionalFormatting>",
            b.length[0].clamp(0., 100.) as u32,
            b.length[1].clamp(0., 100.) as u32,
            b.gradient as u8,
            sml_text(b.axis)
        ))
    }
    /// Whether it only goes in the extension of the sheet.
    fn is_outside(&self) -> bool {
        self.kind == "iconSet" && (!self.own_icons.is_empty() || ICONS[ICONS.len() - NEW_ICONS..].iter().any(|x| x.0 == self.icons))
    }
    /// The rule as the extension has it, without its cells.
    fn xml_outside(&self, id: &str) -> String {
        let mut e = format!("<x14:cfRule xmlns:x14=\"{X14}\" xmlns:xm=\"{XM}\" type=\"iconSet\" id=\"{id}\"><x14:iconSet iconSet=\"{}\"", escape(&self.icons));
        for (k, on) in [(" reverse=\"1\"", self.reverse), (" showValue=\"0\"", self.icon_only), (" custom=\"1\"", !self.own_icons.is_empty())] {
            if on {
                e += k;
            }
        }
        e += ">";
        self.limits(icons_of(&self.icons) as usize).iter().for_each(|l| e += &l.xml_extended());
        for (s, i) in &self.own_icons {
            e += &format!("<x14:cfIcon iconSet=\"{}\" iconId=\"{i}\"/>", escape(s));
        }
        e + "</x14:iconSet></x14:cfRule>"
    }
    /// The rule in XML, with its priority and its format. `twin`: the one with the rest of a bar.
    pub fn xml(&self, pre: &str, dxf: Option<usize>, priority: usize, anchor: (u32, u32), twin: Option<&str>) -> String {
        let mut a = format!(" type=\"{}\"", escape(&self.kind));
        let with_format = !matches!(self.kind.as_str(), "colorScale" | "dataBar" | "iconSet");
        if let (Some(d), true) = (dxf, with_format) {
            a += &format!(" dxfId=\"{d}\"");
        }
        a += &format!(" priority=\"{priority}\"");
        if self.stop && with_format {
            a += " stopIfTrue=\"1\"";
        }
        let mut inside = String::new();
        let formula = |s: &str| format!("<{pre}formula>{}</{pre}formula>", escape(s.trim_start_matches('=')));
        match self.kind.as_str() {
            "cellIs" => {
                a += &format!(" operator=\"{}\"", escape(&self.operator));
                let n = if matches!(self.operator.as_str(), "between" | "notBetween") { 2 } else { 1 };
                for f in self.formulas.iter().take(n) {
                    inside += &formula(f);
                }
            }
            "expression" => inside += &formula(self.formulas.first().map_or("FALSE", |s| s.as_str())),
            "containsText" | "notContainsText" | "beginsWith" | "endsWith" => {
                let op = match self.kind.as_str() {
                    "containsText" => "containsText",
                    "notContainsText" => "notContains",
                    "beginsWith" => "beginsWith",
                    _ => "endsWith",
                };
                a += &format!(" operator=\"{op}\" text=\"{}\"", escape(&self.text));
            }
            "timePeriod" => a += &format!(" timePeriod=\"{}\"", escape(&self.operator)),
            "top10" => {
                a += &format!(" rank=\"{}\"", self.range.clamp(1., 1000.) as u32);
                if self.pct {
                    a += " percent=\"1\"";
                }
                if self.bottom {
                    a += " bottom=\"1\"";
                }
            }
            "aboveAverage" => {
                if !self.over {
                    a += " aboveAverage=\"0\"";
                }
                if self.same {
                    a += " equalAverage=\"1\"";
                }
                if self.deviations > 0 {
                    a += &format!(" stdDev=\"{}\"", self.deviations);
                }
            }
            "colorScale" => {
                let c = &self.colors;
                let cfvo: String = self.limits(c.len().clamp(2, 3)).iter().map(|l| l.xml(pre)).collect();
                let colors: String = c.iter().take(3).map(|k| format!("<{pre}color{}/>", sml_text(*k))).collect();
                inside += &format!("<{pre}colorScale>{cfvo}{colors}</{pre}colorScale>");
            }
            "dataBar" => {
                let k = self.colors.first().copied().unwrap_or(0x638EC6);
                let cfvo: String = self.limits(2).iter().map(|l| l.xml(pre)).collect();
                let shown = if self.icon_only { " showValue=\"0\"" } else { "" };
                inside += &format!("<{pre}dataBar{shown}>{cfvo}<{pre}color{}/></{pre}dataBar>", sml_text(k));
                if let Some(id) = twin {
                    inside += &format!("<{pre}extLst><{pre}ext uri=\"{{B025F937-C7B1-47D3-B67F-A62EFF666E3E}}\" xmlns:x14=\"{X14}\"><x14:id>{id}</x14:id></{pre}ext></{pre}extLst>");
                }
            }
            "iconSet" => {
                let n = icons_of(&self.icons) as u32;
                let mut e = format!("<{pre}iconSet iconSet=\"{}\"", escape(&self.icons));
                if self.reverse {
                    e += " reverse=\"1\"";
                }
                if self.icon_only {
                    e += " showValue=\"0\"";
                }
                e += ">";
                self.limits(n as usize).iter().for_each(|l| e += &l.xml(pre));
                inside += &format!("{e}</{pre}iconSet>");
            }
            _ => {}
        }
        if let Some(f) = self.own_formula(anchor) {
            inside += &formula(&f);
        }
        if inside.is_empty() {
            format!("<{pre}cfRule{a}/>")
        } else {
            format!("<{pre}cfRule{a}>{inside}</{pre}cfRule>")
        }
    }
}

/// Identifier of the twin rule in the Excel 2010 extension, if it has one.
fn twin(e: &Elem) -> Option<String> {
    let mut id = None;
    e.walk(&mut |x| {
        if x.is("id") && id.is_none() {
            id = Some(x.text().trim().to_string());
        }
    });
    id.filter(|s| !s.is_empty())
}

fn sqref(v: &[Range]) -> String {
    v.iter().map(|r| r.a1()).collect::<Vec<_>>().join(" ")
}

impl Editor {
    /// Changes the whole list of rules of a sheet; undone in one step.
    pub fn conditional(&mut self, l: &mut Workbook, i: usize, new_items: Vec<NewRule>) -> R<()> {
        if i >= l.sheets.len() {
            return Err("No existe esa hoja".into());
        }
        if l.sheets[i].protected {
            return Err("La hoja está protegida".into());
        }
        // The ranges that a rule of the file has are not counted.
        let many = |r: &NewRule| r.ranges.len() > 1000 && !matches!(r.source, RuleSource::Equals(_) | RuleSource::Moved(_));
        if new_items.len() > 10_000 || new_items.iter().any(|r| r.ranges.is_empty() || many(r)) {
            return Err("Rango no válido".into());
        }
        let focus = (i, new_items.first().and_then(|r| r.ranges.first().copied()).unwrap_or(Range::single(0, 0)));
        self.whole(l, focus, |s, l| {
            s.dump_around(l)?;
            // Formats first, since they change styles.xml.
            let mut dxf = vec![None; new_items.len()];
            for (k, r) in new_items.iter().enumerate() {
                match &r.source {
                    RuleSource::New(d, f) => {
                        s.theme_for(d.colors.iter().copied().chain(d.bar.iter().flat_map(|b| [b.negative, b.axis])))?;
                        if let Some(f) = f {
                            s.theme_for([f.color, f.fill].into_iter().flatten())?;
                            dxf[k] = Some(s.dxf(l, f)?);
                        }
                    }
                    RuleSource::Like(_, d) => dxf[k] = *d,
                    _ => {}
                }
            }
            let part = s.parts[i].clone();
            let x = crate::chunks::text(&s.package.part(&part).map_err(err)?).map_err(err)?;
            let mut ext_list = None;
            let (n, nodes) = around(
                &x,
                |a, pre| {
                    let mut old: Vec<(Elem, Elem, Vec<Range>)> = vec![];
                    for b in a.root.elems().filter(|e| e.is("conditionalFormatting")) {
                        let ranges = Range::list(&b.attr("sqref").unwrap_or_default());
                        for r in b.elems().filter(|e| e.is("cfRule")) {
                            old.push((r.clone(), b.childless(), ranges.clone()));
                        }
                    }
                    a.root.remove("conditionalFormatting");
                    // After them, those that are only in the extension: they are put again below.
                    let inside = old.len();
                    if let Some(ext) = a.root.child_mut("extLst") {
                        outside(ext, &mut old);
                    }
                    let mut again: Vec<(Elem, Option<Elem>, String)> = vec![];
                    let mut used = vec![false; old.len()];
                    let mut blocks: Vec<(Vec<Range>, Option<Elem>, Vec<Elem>)> = vec![];
                    let mut changing: Vec<(String, String)> = vec![];
                    let mut fresh_twins: Vec<String> = vec![];
                    let taken: std::collections::HashSet<String> = old.iter().filter_map(|x| twin(&x.0).or_else(|| x.0.attr("id"))).collect();
                    let mut number = 0u64;
                    for (k, r) in new_items.iter().enumerate() {
                        let anchor = (r.ranges.iter().map(|g| g.f0).min().unwrap_or(0), r.ranges.iter().map(|g| g.c0).min().unwrap_or(0));
                        let new;
                        let (mut e, attrs) = match &r.source {
                            RuleSource::Equals(o) | RuleSource::Moved(o) => {
                                let Some(v) = old.get(*o as usize) else { continue };
                                used[*o as usize] = true;
                                new = *o as usize >= inside;
                                if v.2 != r.ranges {
                                    if let Some(g) = twin(&v.0) {
                                        changing.push((g, sqref(&r.ranges)));
                                    }
                                }
                                let mut e = a.copy(&v.0);
                                if matches!(r.source, RuleSource::Moved(_)) {
                                    let (from, to) = (crate::carried_rules::corner(&v.2), crate::carried_rules::corner(&r.ranges));
                                    for f in e.elems_mut().filter(|f| f.is("formula") && from != to) {
                                        let t = crate::functions::shift(&f.text(), to.0 as i64 - from.0 as i64, to.1 as i64 - from.1 as i64);
                                        f.set_text(&t);
                                    }
                                }
                                (e, (new || v.2 == r.ranges).then(|| v.1.clone()))
                            }
                            RuleSource::New(..) | RuleSource::Like(..) => {
                                let d = match &r.source {
                                    RuleSource::Like(d, _) => d,
                                    RuleSource::New(d, _) => d,
                                    _ => continue,
                                };
                                let id = loop {
                                    number += 1;
                                    let id = format!("{{00000000-0000-4000-9000-{number:012X}}}");
                                    if !taken.contains(&id) {
                                        break id;
                                    }
                                };
                                new = d.is_outside();
                                let own = d.twin_xml(&id, &sqref(&r.ranges));
                                let text = if new { d.xml_outside(&id) } else { d.xml(pre, dxf[k], k + 1, anchor, own.is_some().then_some(&*id)) };
                                let e = a.from_text(&text);
                                fresh_twins.extend(own);
                                (e, None)
                            }
                        };
                        e.set_attr("priority", &(k + 1).to_string());
                        if new {
                            again.push((e, attrs, sqref(&r.ranges)));
                            continue;
                        }
                        match blocks.last_mut() {
                            Some(b) if b.0 == r.ranges => b.2.push(e),
                            _ => blocks.push((r.ranges.clone(), attrs, vec![e])),
                        }
                    }
                    let mut nodes = vec![];
                    for (ranges, attrs, rules) in blocks {
                        // The previous block, if it is the same range, with whatever it had.
                        let mut b = match attrs {
                            Some(t) => a.copy(&t),
                            None => {
                                let mut b = a.new(&format!("{pre}conditionalFormatting"));
                                b.set_attr("sqref", &sqref(&ranges));
                                b
                            }
                        };
                        b.children = rules.into_iter().map(Child::E).collect();
                        nodes.push(b.to_node());
                        insert(&mut a.root, b, ORDER);
                    }
                    // The twins of the rules that go away are not needed; those of the ones that move are moved.
                    let outside: Vec<String> = old.iter().zip(&used).filter(|x| !*x.1).filter_map(|x| twin(&x.0.0)).collect();
                    for (e, block, cells) in again {
                        let mut b = match block {
                            Some(b) => a.copy(&b),
                            None => a.from_text(&format!("<x14:conditionalFormatting xmlns:x14=\"{X14}\" xmlns:xm=\"{XM}\"/>")),
                        };
                        let mut cf = a.from_text(&format!("<xm:sqref xmlns:xm=\"{XM}\"/>"));
                        cf.set_text(&cells);
                        b.children = vec![Child::E(e), Child::E(cf)];
                        crate::slicers_edit::add_to_extension(a, EXTENSION, ("x14", X14), "conditionalFormattings", b);
                    }
                    if !outside.is_empty() || !changing.is_empty() || old.len() > inside {
                        if let Some(ext) = a.root.child_mut("extLst") {
                            twins(ext, &outside, &changing);
                        }
                    }
                    for t in &fresh_twins {
                        crate::slicers_edit::add_extension(a, EXTENSION, ("x14", X14), "conditionalFormattings", t);
                    }
                    ext_list = a.root.child_mut("extLst").map(|e| e.to_node());
                    Ok(nodes)
                },
                |f, _, o| {
                    o.push_str(f);
                    Ok(())
                },
            )
            .map_err(err)?;
            s.package.set(&part, n.into_bytes());
            let est = l.styles.clone();
            let mut order = 0;
            let mut v: Vec<CfRule> = vec![];
            for b in &nodes {
                v.extend(conditional::read(b, &|c| est.color(c), &mut vec![], &mut order));
            }
            if let Some(e) = &ext_list {
                conditional::extended(e, &mut v, &|c| est.color(c));
                v.extend(conditional::outside(e, &|c| est.color(c), &mut vec![], &mut order));
            }
            conditional::sort(&mut v);
            Arc::make_mut(&mut l.sheets[i]).conditional = v;
            Ok(())
        })
    }
    /// Format of a rule in the `dxfs` list. Returns its number.
    fn dxf(&mut self, l: &mut Workbook, f: &Format) -> R<usize> {
        self.with_dxfs(l, |t| t.dxf(f))
    }
    /// Adds something to the `dxfs` list and reads the styles again if it was not there.
    pub(crate) fn with_dxfs(&mut self, l: &mut Workbook, f: impl FnOnce(&mut crate::stylize::Sheets) -> R<usize>) -> R<usize> {
        let t = self.table_styles()?;
        let n = f(t)?;
        if t.is_modified {
            t.is_modified = false;
            let (p, b) = (t.part.clone(), t.tree.write());
            l.styles = Arc::new(l.styles.again(&t.tree.root.to_node()));
            self.package.set(&p, b);
        }
        Ok(n)
    }
}

/// Takes out of the extension the rules that `conditional::outside` reads, in the same order.
fn outside(ext: &mut Elem, old: &mut Vec<(Elem, Elem, Vec<Range>)>) {
    ext.walk_mut(&mut |b| {
        let Some(q) = b.is("conditionalFormatting").then(|| b.child("sqref")).flatten() else { return };
        let ranges = Range::list(&q.text());
        let block = b.childless();
        b.children.retain(|c| match c {
            Child::E(r) if r.is("cfRule") && r.attr("type").as_deref() == Some("iconSet") => {
                old.push((r.clone(), block.clone(), ranges.clone()));
                false
            }
            _ => true,
        });
    });
}

/// Removes the twin rules of the deleted ones and moves those of the ones that change range.
fn twins(ext: &mut Elem, outside: &[String], changing: &[(String, String)]) {
    for e in ext.elems_mut() {
        for list in e.elems_mut().filter(|x| x.is("conditionalFormattings")) {
            for cf in list.elems_mut() {
                let ids: Vec<String> = cf.elems().filter(|r| r.is("cfRule")).filter_map(|r| r.attr("id")).collect();
                cf.children.retain(|h| !matches!(h, Child::E(r) if r.is("cfRule") && r.attr("id").is_some_and(|i| outside.contains(&i))));
                if let [only] = &ids[..] {
                    if let Some((_, s)) = changing.iter().find(|c| &c.0 == only) {
                        if let Some(q) = cf.child_mut("sqref") {
                            q.set_text(s);
                        }
                    }
                }
            }
            list.children.retain(|h| !matches!(h, Child::E(cf) if cf.is("conditionalFormatting") && cf.child("cfRule").is_none()));
        }
        e.children.retain(|h| !matches!(h, Child::E(l) if l.is("conditionalFormattings") && l.elems().next().is_none()));
    }
    ext.children.retain(|h| !matches!(h, Child::E(e) if e.is("ext") && e.elems().next().is_none()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;

    fn workbook(cf: &str) -> (Editor, Workbook) {
        let mut q = crate::blank::template("Hoja1");
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        let rows: String = (1..=6).map(|f| format!("<row r=\"{f}\"><c r=\"A{f}\"><v>{}</v></c></row>", f * 10)).collect();
        let s = s.replace("<sheetData/>", &format!("<sheetData>{rows}</sheetData>{cf}"));
        q.set("xl/worksheets/sheet1.xml", s.into_bytes());
        let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        (Editor::from_package(q).unwrap(), l)
    }
    fn reread(e: &mut Editor, l: &Workbook) -> Workbook {
        let b = e.bytes(l).unwrap();
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        Workbook::from_package(&mut q, &mut |_| {}).unwrap()
    }
    fn fill(l: &Workbook, f: u32) -> Option<Color> {
        conditional::effect(l, &l.sheets[0], f, 0).and_then(|e| e.dxf.fill)
    }

    #[test]
    fn create_change_and_remove() {
        let ext = "<extLst><ext uri=\"{78C0D931-6437-407d-A8EE-F0AAD7539E65}\" xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\"><x14:conditionalFormattings><x14:conditionalFormatting xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"><x14:cfRule type=\"dataBar\" id=\"{AAA}\"><x14:dataBar/></x14:cfRule><xm:sqref>A1:A6</xm:sqref></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>";
        let cf = format!("<conditionalFormatting sqref=\"A1:A6\"><cfRule type=\"dataBar\" priority=\"1\"><dataBar><cfvo type=\"min\"/><cfvo type=\"max\"/><color rgb=\"FF638EC6\"/></dataBar><extLst><ext uri=\"{{B025F937-C7B1-47D3-B67F-A62EFF666E3E}}\" xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\"><x14:id>{{AAA}}</x14:id></ext></extLst></cfRule></conditionalFormatting>{ext}");
        let (mut e, mut l) = workbook(&cf);
        assert_eq!(l.sheets[0].conditional.len(), 1);
        // A value rule with its own format is added, in front of the bar.
        let d = Definition { kind: "cellIs".into(), operator: "greaterThan".into(), formulas: vec!["30".into()], ..Default::default() };
        let f = Format { fill: Some(0xFFC7CE), color: Some(0x9C0006), ..Default::default() };
        let v = vec![NewRule { ranges: vec![Range::read("A1:A6").unwrap()], source: RuleSource::New(d.clone(), Some(f)) }, NewRule { ranges: vec![Range::read("A1:A6").unwrap()], source: RuleSource::Equals(0) }];
        e.conditional(&mut l, 0, v).unwrap();
        assert_eq!(l.sheets[0].conditional.len(), 2);
        assert_eq!(fill(&l, 3), Some(0xFFC7CE));
        assert_eq!(fill(&l, 1), None);
        let r = reread(&mut e, &l);
        assert_eq!(r.sheets[0].conditional.len(), 2);
        assert_eq!(fill(&r, 5), Some(0xFFC7CE));
        let read_back = &r.sheets[0].conditional[0].def;
        assert_eq!((&read_back.kind, &read_back.operator, &read_back.formulas), (&d.kind, &d.operator, &d.formulas));
        // Removing the bar also removes its twin from the extension.
        let o = l.sheets[0].conditional[0].order;
        e.conditional(&mut l, 0, vec![NewRule { ranges: vec![Range::read("A3:A5").unwrap()], source: RuleSource::Equals(o) }]).unwrap();
        let b = e.bytes(&l).unwrap();
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        assert!(!s.contains("{AAA}") && !s.contains("x14:conditionalFormattings"), "{s}");
        assert!(s.contains("sqref=\"A3:A5\""));
        let r = reread(&mut e, &l);
        assert_eq!(fill(&r, 3), Some(0xFFC7CE));
        assert_eq!(fill(&r, 5), None);
        // And it is undone.
        e.undo(&mut l, false).unwrap();
        e.undo(&mut l, false).unwrap();
        assert_eq!(l.sheets[0].conditional.len(), 1);
        let r = reread(&mut e, &l);
        assert_eq!(r.sheets[0].conditional.len(), 1);
    }

    /// An empty cell is a 0 to the rules that compare, as in Excel and LibreOffice.
    #[test]
    fn an_empty_cell_is_a_zero_to_a_rule() {
        let rule = |op: &str, f: &str| {
            let (mut e, mut l) = workbook("");
            let d = Definition { kind: "cellIs".into(), operator: op.into(), formulas: f.split(' ').map(Into::into).collect(), ..Default::default() };
            let x = Format { fill: Some(0xFFC7CE), ..Default::default() };
            e.conditional(&mut l, 0, vec![NewRule { ranges: vec![Range::read("A1:A9").unwrap()], source: RuleSource::New(d, Some(x)) }]).unwrap();
            fill(&l, 7).is_some()
        };
        for (op, f, marked) in [
            ("lessThan", "5", true),
            ("greaterThan", "-1", true),
            ("greaterThan", "5", false),
            ("equal", "0", true),
            ("between", "-1 1", true),
            ("notBetween", "-1 1", false),
        ] {
            assert_eq!(rule(op, f), marked, "{op} {f}");
        }
    }

    /// Stars, triangles, boxes and the icons chosen one by one: Excel has them only in the extension of the sheet.
    #[test]
    fn icons_of_the_extension_are_seen_and_kept() {
        let limit = |kind: &str, v: &str| format!("<x14:cfvo type=\"{kind}\"><xm:f>{v}</xm:f></x14:cfvo>");
        let rule = |i: u32, set: &str, more: &str, cells: &str| {
            format!("<x14:conditionalFormatting xmlns:xm=\"{XM}\"><x14:cfRule type=\"iconSet\" priority=\"{i}\" id=\"{{A{i}}}\"><x14:iconSet iconSet=\"{set}\"{}>{}{}{}{more}</x14:iconSet></x14:cfRule><xm:sqref>{cells}</xm:sqref></x14:conditionalFormatting>", if more.is_empty() { "" } else { " custom=\"1\"" }, limit("percent", "0"), limit("num", "30"), limit("num", "$A$5"))
        };
        let chosen = "<x14:cfIcon iconSet=\"3Flags\" iconId=\"2\"/><x14:cfIcon iconSet=\"NoIcons\" iconId=\"0\"/><x14:cfIcon iconSet=\"5Boxes\" iconId=\"4\"/>";
        let old = "<conditionalFormatting sqref=\"A1:A2\"><cfRule type=\"cellIs\" dxfId=\"0\" priority=\"3\" operator=\"greaterThan\"><formula>5</formula></cfRule></conditionalFormatting>";
        let cf = format!("{old}<extLst><ext uri=\"{EXTENSION}\" xmlns:x14=\"{X14}\"><x14:conditionalFormattings>{}{}</x14:conditionalFormattings></ext></extLst>", rule(1, "3Stars", "", "A1:A6"), rule(2, "3Arrows", chosen, "B1:B6"));
        let (mut e, mut l) = workbook(&cf);
        let place = |s: &str| ICONS.iter().position(|x| x.0 == s).unwrap() as u8;
        let seen = |l: &Workbook| (0..6).map(|f| conditional::effect(l, &l.sheets[0], f, 0).and_then(|e| e.icon)).collect::<Vec<_>>();
        let stars = |v: [u8; 6]| v.map(|i| Some((place("3Stars"), i))).to_vec();
        assert_eq!(seen(&l), stars([0, 0, 1, 1, 2, 2]));
        assert!(l.sheets[0].warnings.is_empty(), "{:?}", l.sheets[0].warnings);
        let orders = |l: &Workbook| l.sheets[0].conditional.iter().map(|c| (c.def.icons.clone(), c.order)).collect::<Vec<_>>();
        assert_eq!(orders(&l), [("3Stars".into(), 1), ("3Arrows".into(), 2), (String::new(), 0)]);
        // The chosen ones go to the cells of the stars, the rule of always is still there and there is a new one of boxes.
        let (a, b) = (vec![Range::read("A1:A6").unwrap()], vec![Range::read("C1:C6").unwrap()]);
        let boxes = Definition { kind: "iconSet".into(), range: 10., over: true, icons: "5Boxes".into(), limits: (0..5).map(|i| Limit { past: i == 1, ..Limit::new("num", &(i * 10).to_string()) }).collect(), ..Default::default() };
        let v = vec![NewRule { ranges: a.clone(), source: RuleSource::Equals(2) }, NewRule { ranges: vec![Range::read("A1:A2").unwrap()], source: RuleSource::Equals(0) }, NewRule { ranges: b, source: RuleSource::New(boxes.clone(), None) }];
        e.conditional(&mut l, 0, v).unwrap();
        let own = [Some((place("3Flags"), 2)), None, Some((place("5Boxes"), 4))];
        let expected: Vec<_> = [0, 0, 1, 1, 2, 2].map(|i: usize| own[i]).to_vec();
        for l in [&l, &reread(&mut e, &l)] {
            assert_eq!(seen(l), expected);
            let c = &l.sheets[0].conditional;
            assert_eq!(c.iter().map(|c| c.order).collect::<Vec<_>>(), [1, 0, 2]);
            assert_eq!((c[0].def.own_icons.len(), &c[1].def.kind[..], &c[2].def), (3, "cellIs", &boxes));
        }
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        assert!(!s.contains("3Stars") && !s.contains("iconSet=\"5Boxes\"><cfvo") && s.matches("x14:conditionalFormattings>").count() == 2, "{s}");
        // One like that, elsewhere, takes the icons with it; without any, nothing of them is left.
        let like = Box::new(l.sheets[0].conditional[0].def.clone());
        e.conditional(&mut l, 0, vec![NewRule { ranges: a, source: RuleSource::Like(like, None) }]).unwrap();
        assert_eq!(seen(&reread(&mut e, &l)), expected);
        e.conditional(&mut l, 0, vec![]).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        assert!(!s.contains("x14:"), "{s}");
        for _ in 0..3 {
            e.undo(&mut l, false).unwrap();
        }
        assert_eq!(seen(&l), stars([0, 0, 1, 1, 2, 2]));
    }

    #[test]
    fn limits_and_bars_write_and_read() {
        let (mut e, mut l) = workbook("");
        let def = |kind: &str| Definition { kind: kind.into(), ..Default::default() };
        let bar = Bar { negative: 0x112233, axis: 0x445566, place: AxisPlace::Middle, gradient: false, length: [5., 80.], ..Default::default() };
        let v = vec![
            Definition { colors: vec![0xFF0000, 0x00FF00], limits: vec![Limit::new("num", "20"), Limit::new("formula", "$A$4&\"\"<\"x\"")], ..def("colorScale") },
            Definition { colors: vec![0x638EC6], limits: vec![Limit::new("num", "-10"), Limit::new("percentile", "90")], bar: Some(bar), icon_only: true, ..def("dataBar") },
            Definition { colors: vec![0x638EC6], limits: vec![Limit::new("autoMin", ""), Limit::new("autoMax", "")], bar: Some(Bar::default()), ..def("dataBar") },
            Definition { icons: "3Flags".into(), limits: vec![Limit::new("percent", "0"), Limit::new("num", "30"), Limit { past: true, ..Limit::new("num", "50") }], ..def("iconSet") },
        ];
        let rules = |v: &[Definition]| v.iter().map(|d| NewRule { ranges: vec![Range::read("A1:A6").unwrap()], source: RuleSource::New(d.clone(), None) }).collect::<Vec<_>>();
        e.conditional(&mut l, 0, rules(&v)).unwrap();
        let r = reread(&mut e, &l);
        for l in [&l, &r] {
            for (d, c) in v.iter().zip(&l.sheets[0].conditional) {
                assert_eq!((&c.def.limits, &c.def.bar, c.def.icon_only, &c.def.colors), (&d.limits, &d.bar, d.icon_only, &d.colors));
            }
        }
        // The icons change where they are told: 30 is reached, 50 has to be passed.
        e.conditional(&mut l, 0, rules(&v[3..])).unwrap();
        let icons: Vec<u8> = (0..6).map(|f| conditional::effect(&l, &l.sheets[0], f, 0).unwrap().icon.unwrap().1).collect();
        assert_eq!(icons, [0, 0, 1, 1, 1, 2]);
        assert!(!String::from_utf8(ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap().part("xl/worksheets/sheet1.xml").unwrap()).unwrap().contains("x14:dataBar"));
        // Only the bar, without its number, and undone.
        e.conditional(&mut l, 0, rules(&v[1..2])).unwrap();
        assert!(conditional::effect(&l, &l.sheets[0], 2, 0).unwrap().no_value);
        e.undo(&mut l, false).unwrap();
        assert_eq!(l.sheets[0].conditional[0].def.kind, "iconSet");
    }

    /// A circular formula shows itself, and that is not a text to compare.
    #[test]
    fn cells_without_a_result_meet_nothing() {
        let (mut e, mut l) = workbook("");
        e.write(&mut l, 0, vec![(0, 1, "=B1+1".into()), (1, 1, "9".into()), (0, 2, "=DESREF(B1;0;0)".into())]).unwrap();
        assert!(l.sheets[0].no_value.contains(&(0, 1)));
        let is = |op: &str, f: &str| Definition { operator: op.into(), formulas: vec![f.into()], ..Definition { kind: "cellIs".into(), ..Default::default() } };
        let own = |f: &str| Definition { formulas: vec![f.into()], ..Definition { kind: "expression".into(), ..Default::default() } };
        let mut met = |at: &str, d: Definition| {
            let r = NewRule { ranges: vec![Range::read(at).unwrap()], source: RuleSource::New(d, Some(Format { bold: true, ..Default::default() })) };
            e.conditional(&mut l, 0, vec![r]).unwrap();
            let p = Range::read(at).unwrap();
            conditional::effect(&l, &l.sheets[0], p.f0, p.c0).is_some()
        };
        // What it reads has a result, or it has not.
        for (d, yes) in [(own("$B$2>5"), true), (own("$B$1>5"), false), (own("$B$1<>5"), false), (own("ISTEXT($B$1)"), false), (own("COUNTA($B$1:$B$2)>0"), false), (own("IF($B$2=9,TRUE,$B$1)"), true), (is("notEqual", "$B$2"), true), (is("notEqual", "$B$1"), false), (is("lessThan", "$B$1"), false)] {
            assert_eq!(met("A1", d.clone()), yes, "{:?}", d.formulas);
        }
        assert!(!met("B1", is("greaterThan", "5")) && met("B2", is("greaterThan", "5")));
        assert!(!met("B1", Definition { text: "B".into(), kind: "containsText".into(), ..Default::default() }));
        let v = |f: &str| crate::validation::Validation { ranges: vec![Range::read("A1:B2").unwrap()], class: crate::validation::Class::Own, f1: f.into(), ..Default::default() };
        let ok = |f: &str| v(f).matches(&l, &l.sheets[0], (0, 0), &crate::eval::Value::Num(1.));
        assert!(ok("$B$2>5") && !ok("$B$1>5"));
    }

    #[test]
    fn every_kind_writes_and_reads() {
        let (mut e, mut l) = workbook("");
        let def = |kind: &str| Definition { kind: kind.into(), ..Default::default() };
        let v = vec![
            Definition { operator: "between".into(), formulas: vec!["1".into(), "20".into()], ..def("cellIs") },
            Definition { formulas: vec!["MOD(A1,20)=0".into()], ..def("expression") },
            Definition { text: "4".into(), ..def("containsText") },
            Definition { operator: "today".into(), ..def("timePeriod") },
            def("duplicateValues"),
            Definition { range: 2., bottom: true, ..def("top10") },
            Definition { over: true, ..def("aboveAverage") },
            Definition { colors: vec![0xF8696B, 0xFFEB84, 0x63BE7B], ..def("colorScale") },
            Definition { colors: vec![0x638EC6], ..def("dataBar") },
            Definition { icons: "3Arrows".into(), ..def("iconSet") },
        ];
        let n = v.len();
        let r: Vec<NewRule> = v.into_iter().map(|d| NewRule { ranges: vec![Range::read("A1:A6").unwrap()], source: RuleSource::New(d, Some(Format { bold: true, ..Default::default() })) }).collect();
        e.conditional(&mut l, 0, r).unwrap();
        let r = reread(&mut e, &l);
        assert_eq!(r.sheets[0].conditional.len(), n);
        assert!(r.sheets[0].warnings.is_empty(), "{:?}", r.sheets[0].warnings);
        // 10 is between 1 and 20.
        let ef = conditional::effect(&r, &r.sheets[0], 0, 0).unwrap();
        assert_eq!(ef.dxf.bold, Some(true));
        assert!(ef.bar.is_some());
        // The highest one gets the up arrow.
        assert_eq!(conditional::effect(&r, &r.sheets[0], 5, 0).unwrap().icon.map(|i| i.1), Some(2));
        assert_eq!(conditional::effect(&r, &r.sheets[0], 0, 0).unwrap().icon.map(|i| i.1), Some(0));
    }
    /// So many deviations from the average: 2, 4, 4, 4, 5, 5, 7 and 9 have one of 2 around 5.
    #[test]
    fn away_from_the_average() {
        let (mut e, mut l) = workbook("");
        let v = ["2", "4", "4", "4", "5", "5", "7", "9"];
        e.write(&mut l, 0, v.iter().zip(0..).map(|(x, f)| (f, 0, x.to_string())).collect()).unwrap();
        for (over, deviations, rows) in [(true, 1, vec![7]), (true, 2, vec![]), (false, 1, vec![0]), (true, 0, vec![6, 7])] {
            let d = Definition { kind: "aboveAverage".into(), over, deviations, ..Default::default() };
            e.conditional(&mut l, 0, vec![NewRule { ranges: vec![Range::read("A1:A8").unwrap()], source: RuleSource::New(d.clone(), Some(Format { bold: true, ..Default::default() })) }]).unwrap();
            let r = reread(&mut e, &l);
            assert_eq!(r.sheets[0].conditional[0].def.deviations, deviations);
            let seen: Vec<u32> = (0..8).filter(|f| conditional::effect(&r, &r.sheets[0], *f, 0).is_some()).collect();
            assert_eq!(seen, rows, "{over} {deviations}");
        }
    }
    /// What a rule gathers is kept while its cells do not change, also by a formula or by undoing.
    #[test]
    fn rules_follow_the_cells() {
        let (mut e, mut l) = workbook("");
        let def = |kind: &str| Definition { kind: kind.into(), ..Default::default() };
        let t = |v: &[(u32, u32, &str)]| v.iter().map(|x| (x.0, x.1, x.2.to_string())).collect::<Vec<_>>();
        e.write(&mut l, 0, t(&[(0, 0, "1"), (1, 0, "2"), (2, 0, "3"), (3, 0, "=D1"), (4, 0, "50"), (0, 3, "4")])).unwrap();
        let r = [def("duplicateValues"), Definition { over: true, ..def("aboveAverage") }, Definition { colors: vec![0xF8696B, 0x63BE7B], ..def("colorScale") }];
        let r = r.into_iter().map(|d| NewRule { ranges: vec![Range::read("A1:A5").unwrap()], source: RuleSource::New(d, Some(Format { bold: true, ..Default::default() })) }).collect();
        e.conditional(&mut l, 0, r).unwrap();
        let check = |e: &mut crate::edit::Editor, l: &Workbook, what: &str| {
            let fresh = reread(e, l);
            for f in 0..5 {
                let of = |l: &Workbook| format!("{:?}", conditional::effect(l, &l.sheets[0], f, 0));
                assert_eq!(of(l), of(&fresh), "{what}, row {f}");
            }
            format!("{:?}", (0..5).map(|f| conditional::effect(l, &l.sheets[0], f, 0)).collect::<Vec<_>>())
        };
        let a = check(&mut e, &l, "start");
        e.write(&mut l, 0, t(&[(1, 1, "7")])).unwrap();
        assert_eq!(check(&mut e, &l, "outside"), a);
        e.write(&mut l, 0, t(&[(0, 0, "3")])).unwrap();
        let b = check(&mut e, &l, "inside");
        assert_ne!(a, b);
        e.write(&mut l, 0, t(&[(0, 3, "2")])).unwrap();
        assert_ne!(check(&mut e, &l, "by a formula"), b);
        e.undo(&mut l, false);
        assert_eq!(check(&mut e, &l, "undone"), b);
    }

    #[test]
    fn a_bar_keeps_what_is_not_edited() {
        let twin = "<x14:cfRule type=\"dataBar\" id=\"{1}\"><x14:dataBar minLength=\"0\" maxLength=\"100\" border=\"1\" direction=\"rightToLeft\" negativeBarColorSameAsPositive=\"1\" negativeBarBorderColorSameAsPositive=\"0\"><x14:cfvo type=\"autoMin\"/><x14:cfvo type=\"autoMax\"/><x14:borderColor rgb=\"FF010203\"/><x14:negativeBorderColor theme=\"4\"/><x14:axisColor rgb=\"FF000000\"/></x14:dataBar></x14:cfRule>";
        let cf = format!("<conditionalFormatting sqref=\"A1:A6\"><cfRule type=\"dataBar\" priority=\"1\"><dataBar><cfvo type=\"min\"/><cfvo type=\"max\"/><color rgb=\"FF638EC6\"/></dataBar><extLst><ext uri=\"{{B025F937-C7B1-47D3-B67F-A62EFF666E3E}}\" xmlns:x14=\"{X14}\"><x14:id>{{1}}</x14:id></ext></extLst></cfRule></conditionalFormatting><extLst><ext uri=\"{EXTENSION}\" xmlns:x14=\"{X14}\"><x14:conditionalFormattings><x14:conditionalFormatting xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\">{twin}<xm:sqref>A1:A6</xm:sqref></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>");
        let (mut e, mut l) = workbook(&cf);
        let mut d = l.sheets[0].conditional[0].def.clone();
        d.icon_only = true;
        let new = |d: &Definition| vec![NewRule { ranges: vec![Range::read("A1:A6").unwrap()], source: RuleSource::New(d.clone(), None) }];
        e.conditional(&mut l, 0, new(&d)).unwrap();
        let sheet = |e: &mut Editor, l: &Workbook| String::from_utf8(ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap().part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        let x = sheet(&mut e, &l);
        for t in ["border=\"1\"", "direction=\"rightToLeft\"", "negativeBarColorSameAsPositive=\"1\"", "negativeBarBorderColorSameAsPositive=\"0\"", "<x14:borderColor rgb=\"FF010203\"/><x14:negativeBorderColor theme=\"4\"/>"] {
            assert_eq!(x.matches(t).count(), 1, "{t}: {x}");
        }
        assert_eq!(reread(&mut e, &l).sheets[0].conditional[0].def, d);
        // The negatives with a colour of their own are no longer like the rest.
        let mut own = d.clone();
        own.bar.as_mut().unwrap().negative = 0x445566;
        e.conditional(&mut l, 0, new(&own)).unwrap();
        let x = sheet(&mut e, &l);
        assert!(x.contains("negativeFillColor rgb=\"FF445566\"") && !x.contains("negativeBarColorSameAsPositive=\"1\""), "{x}");
        assert_eq!(reread(&mut e, &l).sheets[0].conditional[0].def.bar.as_ref().unwrap().negative, 0x445566);
    }
    #[test]
    fn percentages_from_a_cell() {
        let (mut e, mut l) = workbook("");
        // A2 is 20: from 20 % on, which is 20, and from the percentile 20 on, which is also 20.
        for kind in ["percent", "percentile"] {
            let d = Definition { kind: "iconSet".into(), icons: "3Flags".into(), limits: vec![Limit::new("percent", "0"), Limit::new(kind, "$A$2"), Limit::new("max", "")], ..Default::default() };
            e.conditional(&mut l, 0, vec![NewRule { ranges: vec![Range::read("A1:A6").unwrap()], source: RuleSource::New(d, None) }]).unwrap();
            let icons: Vec<u8> = (0..6).map(|f| conditional::effect(&l, &l.sheets[0], f, 0).unwrap().icon.unwrap().1).collect();
            assert_eq!(icons, [0, 1, 1, 1, 1, 2], "{kind}");
        }
    }
}
