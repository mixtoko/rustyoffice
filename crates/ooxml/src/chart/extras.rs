//! What charts have less often: the table of data under them, units of the numbers of an axis,
//! labels written by hand or taken from cells, categories with several levels and what only ODF has.
use super::write::{self as w, fill};
use super::*;
use crate::tree::escape;
use std::fmt::Write;

pub const C15: &str = "http://schemas.microsoft.com/office/drawing/2012/chart";
/// Of the labels: that they show the texts of some cells.
pub const LABEL_URI: &str = "{CE6537A1-D6FC-4f65-9D91-7224C49458BB}";
/// Of a series: which cells.
pub const CELLS_URI: &str = "{02D57815-91ED-43cb-92C2-25804820EDAC}";
/// Longest label written by hand, and how many pieces it has.
const MAX_TEXT: usize = 2_000;
const MAX_BITS: usize = 50;
/// Labels written one by one for the points of a series.
const MAX_WRITTEN: usize = 5_000;
/// Levels of categories over the first one.
const MAX_LEVELS: usize = 5;
/// Texts of the cells of labels and of the levels of categories, in all the series of a chart.
pub const MAX_TEXTS: usize = 100_000;
/// What the numbers of an axis may be divided by.
const UNITS: std::ops::RangeInclusive<f64> = 1e-15..=1e15;

/// A piece of a label written by hand.
#[derive(Debug, Clone, PartialEq)]
pub enum Bit {
    Text(String),
    Value,
    Category,
    Series,
    Percent,
    /// The text of the cell of that point.
    Cell,
}
/// The data under the chart, with the categories as headers.
#[derive(Debug, Clone, PartialEq)]
pub struct DataTable {
    pub horizontal: bool,
    pub vertical: bool,
    pub outline: bool,
    /// The colour of each series beside its name.
    pub keys: bool,
    pub font: Font,
}
impl Default for DataTable {
    fn default() -> Self {
        DataTable { horizontal: true, vertical: true, outline: true, keys: true, font: Font::default() }
    }
}
/// What the numbers of an axis are divided by.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Units {
    /// 1000 for thousands.
    pub by: f64,
    /// It is written beside the axis.
    pub shown: bool,
    /// Instead of its usual name.
    pub text: Option<String>,
}
/// How a line goes from one point to the next, if it goes by steps. Only ODF has them.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Step {
    #[default]
    No,
    /// Across and then up, up and then across, or halfway (across or up).
    Start,
    End,
    CenterX,
    CenterY,
}
impl Step {
    pub const NAMES: [(Step, &'static str); 4] = [(Step::Start, "step-start"), (Step::End, "step-end"), (Step::CenterX, "step-center-x"), (Step::CenterY, "step-center-y")];
    pub fn name(self) -> Option<&'static str> {
        Self::NAMES.iter().find(|x| x.0 == self).map(|x| x.1)
    }
    pub fn named(n: &str) -> Step {
        Self::NAMES.iter().find(|x| x.1 == n).map_or(Step::No, |x| x.0)
    }
}
impl Units {
    pub const NAMES: [(&'static str, f64); 9] = [("hundreds", 1e2), ("thousands", 1e3), ("tenThousands", 1e4), ("hundredThousands", 1e5), ("millions", 1e6), ("tenMillions", 1e7), ("hundredMillions", 1e8), ("billions", 1e9), ("trillions", 1e12)];
    /// How the files call it.
    pub fn name(&self) -> Option<&'static str> {
        Self::NAMES.iter().find(|x| x.1 == self.by).map(|x| x.0)
    }
    pub fn named(n: &str) -> Option<f64> {
        Self::NAMES.iter().find(|x| x.0 == n).map(|x| x.1)
    }
    /// What is written beside the axis.
    pub fn label(&self) -> String {
        let usual = || {
            use crate::word;
            match self.name() {
                Some("hundreds") => word("Cientos").into(),
                Some("thousands") => word("Miles").into(),
                Some("tenThousands") => word("Decenas de miles").into(),
                Some("hundredThousands") => word("Cientos de miles").into(),
                Some("millions") => word("Millones").into(),
                Some("tenMillions") => word("Decenas de millones").into(),
                Some("hundredMillions") => word("Cientos de millones").into(),
                Some("billions") => word("Miles de millones").into(),
                Some(_) => word("Billones").into(),
                None => format!("x {}", crate::format::general(self.by, 8)),
            }
        };
        self.text.clone().unwrap_or_else(usual)
    }
}

// ---------- Reading ----------

pub fn units(a: &Node) -> Option<Units> {
    let d = a.child("dispUnits")?;
    let by = val(d, "builtInUnit").map_or_else(|| num(d, "custUnit"), Units::named).filter(|v| UNITS.contains(v))?;
    let l = d.child("dispUnitsLbl");
    Some(Units { by, shown: l.is_some(), text: title(l) })
}
pub fn data_table(area: &Node, theme: &Theme) -> Option<DataTable> {
    let t = area.child("dTable")?;
    Some(DataTable { horizontal: on(t, "showHorzBorder"), vertical: on(t, "showVertBorder"), outline: on(t, "showOutline"), keys: on(t, "showKeys"), font: Font::of(t, theme) })
}
fn extension<'a>(e: &'a Node, uri: &str) -> Option<&'a Node> {
    e.child("extLst")?.children.iter().find(|x| x.is("ext") && x.attr("uri").is_some_and(|u| u.eq_ignore_ascii_case(uri)))
}
/// Whether those labels show the texts of some cells.
pub fn shows_cells(d: &Node) -> bool {
    extension(d, LABEL_URI).is_some_and(|e| on(e, "showDataLabelsRange"))
}
/// The texts of a cache by position, up to the last one there is, whatever it says that there are.
/// `left`: how many places may still be made.
fn texts(c: &Node, left: &mut usize) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for p in c.all_items("pt") {
        let Some(i) = p.num::<usize>("idx").filter(|i| *i < MAX_POINTS && *i < v.len() + *left) else { continue };
        if i >= v.len() {
            *left -= i + 1 - v.len();
            v.resize(i + 1, String::new());
        }
        v[i] = p.child("v").map(|t| t.text.clone()).unwrap_or_default();
    }
    v
}
/// As many as there are of something else, if there is room.
pub fn pad(v: &mut Vec<String>, n: usize, left: &mut usize) {
    if let Some(more) = n.checked_sub(v.len()).filter(|m| !v.is_empty() && m <= left) {
        *left -= more;
        v.resize(n, String::new());
    }
}
/// The cells the labels of a series take their texts from, and those texts.
pub fn label_cells(s: &Node, left: &mut usize) -> (Option<String>, Vec<String>) {
    let Some(r) = extension(s, CELLS_URI).and_then(|e| e.child("datalabelsRange")) else { return (None, vec![]) };
    let f = r.child("f").map(|f| f.text.trim().to_string()).filter(|f| !f.is_empty());
    let Some(c) = r.child("dlblRangeCache") else { return (f, vec![]) };
    (f, texts(c, left))
}
/// What somebody wrote in a label.
pub fn written(d: &Node) -> Vec<Bit> {
    let Some(tx) = d.child("tx") else { return vec![] };
    let Some(rich) = tx.child("rich") else {
        let s = name(tx);
        return if s.is_empty() { vec![] } else { vec![Bit::Text(s.chars().take(MAX_TEXT).collect())] };
    };
    let mut v: Vec<Bit> = vec![];
    let mut left = MAX_TEXT;
    let mut add = |b: Bit| {
        let Bit::Text(t) = b else {
            if v.len() < MAX_BITS {
                v.push(b);
            }
            return;
        };
        let t: String = t.chars().take(left).collect();
        left -= t.chars().count();
        if let Some(Bit::Text(a)) = v.last_mut() {
            a.push_str(&t);
        } else if !t.is_empty() && v.len() < MAX_BITS {
            v.push(Bit::Text(t));
        }
    };
    for (i, p) in rich.all_items("p").enumerate() {
        if i > 0 {
            add(Bit::Text("\n".into()));
        }
        for r in &p.children {
            match &*r.name {
                "br" => add(Bit::Text("\n".into())),
                "r" => add(Bit::Text(r.child("t").map(|t| t.text.clone()).unwrap_or_default())),
                "fld" => add(match r.attr("type").unwrap_or("") {
                    "VALUE" | "YVALUE" => Bit::Value,
                    "CATEGORYNAME" | "XVALUE" => Bit::Category,
                    "SERIESNAME" => Bit::Series,
                    "PERCENTAGE" => Bit::Percent,
                    "CELLRANGE" => Bit::Cell,
                    _ => Bit::Text(r.child("t").map(|t| t.text.clone()).unwrap_or_default()),
                }),
                _ => {}
            }
        }
    }
    v
}
/// The pieces that some labels have, if they are written one by one: Office does it when they
/// show cells.
fn spelled(l: &Labels) -> Vec<Bit> {
    let sep = l.separator.as_deref().unwrap_or("; ");
    let on = [(l.cells, Bit::Cell), (l.series, Bit::Series), (l.category, Bit::Category), (l.value, Bit::Value), (l.percent, Bit::Percent)];
    let mut v = vec![];
    for (_, b) in on.into_iter().filter(|x| x.0) {
        if !v.is_empty() {
            v.push(Bit::Text(sep.into()));
        }
        v.push(b);
    }
    v
}
/// Labels that only spell out what their flags say are like the others.
pub fn tidy(s: &mut Series) {
    let all = s.labels.clone();
    for l in s.point_labels.iter_mut().filter_map(|p| p.1.as_mut()) {
        if l.cells && spelled(l) == l.text {
            l.text.clear();
        }
    }
    if all.cells {
        // Without letters of its own it has those of the series.
        let same = |l: &Labels| *l == all || l.font.is_empty() && Labels { font: all.font.clone(), ..l.clone() } == all;
        s.point_labels.retain(|p| !p.1.as_ref().is_some_and(same));
    }
}
/// The levels of the categories over the first one, from the nearest.
pub fn levels(c: &Node, left: &mut usize) -> Vec<Vec<String>> {
    let Some(cache) = c.find("multiLvlStrCache") else { return vec![] };
    cache.all_items("lvl").skip(1).take(MAX_LEVELS).map(|l| texts(l, left)).collect()
}
/// What only ODF has, in a series or in a group.
pub fn own<'a>(e: &'a Node, tag: &str) -> Option<&'a Node> {
    extension(e, ODF_URI)?.child(tag)
}
pub fn mean(s: &Node, theme: &Theme) -> Option<Trend> {
    let m = own(s, "mean")?;
    let color = m.path(&["ln", "solidFill"]).and_then(|f| theme.color_dml(f));
    Some(Trend { name: m.attr("name").map(Into::into), color, ..Trend::new(TrendKind::Mean) })
}

// ---------- Writing ----------

pub fn units_part(u: &Units) -> String {
    let by = u.name().map_or_else(|| format!("<c:custUnit val=\"{}\"/>", u.by), |n| format!("<c:builtInUnit val=\"{n}\"/>"));
    let label = match &u.text {
        _ if !u.shown => String::new(),
        Some(t) => format!("<c:dispUnitsLbl>{}</c:dispUnitsLbl>", w::title_text(t, None, &Font::default())),
        None => "<c:dispUnitsLbl/>".into(),
    };
    format!("<c:dispUnits>{by}{label}</c:dispUnits>")
}
pub fn table_part(t: &DataTable) -> String {
    let f = |k: &str, v: bool| format!("<c:{k} val=\"{}\"/>", v as u8);
    format!("<c:dTable>{}{}{}{}<c:spPr><a:noFill/><a:ln w=\"9525\">{}</a:ln></c:spPr>{}</c:dTable>", f("showHorzBorder", t.horizontal), f("showVertBorder", t.vertical), f("showOutline", t.outline), f("showKeys", t.keys), fill(0xD9D9D9), t.font.text_format())
}
/// The text of a label, with fields for what is not written by hand.
pub fn text_part(v: &[Bit], font: &Font, at: usize) -> String {
    let run = font.run("rPr", " lang=\"en-US\"");
    let mut o = String::from("<c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p>");
    if !font.is_empty() {
        let _ = write!(o, "<a:pPr>{}</a:pPr>", font.run("defRPr", ""));
    }
    for (k, b) in v.iter().enumerate() {
        let (kind, shown) = match b {
            Bit::Text(t) => {
                for (i, l) in t.split('\n').enumerate() {
                    if i > 0 {
                        o += "<a:br/>";
                    }
                    if !l.is_empty() {
                        let _ = write!(o, "<a:r>{run}<a:t>{}</a:t></a:r>", escape(l));
                    }
                }
                continue;
            }
            Bit::Value => ("VALUE", "[VALUE]"),
            Bit::Category => ("CATEGORYNAME", "[CATEGORY NAME]"),
            Bit::Series => ("SERIESNAME", "[SERIES NAME]"),
            Bit::Percent => ("PERCENTAGE", "[PERCENTAGE]"),
            Bit::Cell => ("CELLRANGE", "[CELLRANGE]"),
        };
        let _ = write!(o, "<a:fld id=\"{{{:08X}-{k:04X}-4000-8000-00000000C15A}}\" type=\"{kind}\">{run}<a:pPr/><a:t>{shown}</a:t></a:fld>", at + 1);
    }
    o + "<a:endParaRPr lang=\"en-US\"/></a:p></c:rich></c:tx>"
}
/// The extension that says that some labels show cells.
pub fn cells_ext(point: bool) -> String {
    let fields = if point { "<c15:dlblFieldTable/>" } else { "" };
    format!("<c:extLst><c:ext uri=\"{LABEL_URI}\" xmlns:c15=\"{C15}\">{fields}<c15:showDataLabelsRange val=\"1\"/></c:ext></c:extLst>")
}
/// The points whose labels have to be written one by one because they show cells.
pub fn one_by_one(s: &Series) -> Vec<(usize, Option<Labels>)> {
    let mut v = s.point_labels.clone();
    if s.labels.cells {
        let own: std::collections::HashSet<usize> = v.iter().map(|p| p.0).collect();
        v.extend((0..s.values.len().min(MAX_WRITTEN)).filter(|i| !own.contains(i)).map(|i| (i, Some(s.labels.clone()))));
    }
    v
}
/// What is written in a label, as pieces. Nothing if its flags are enough.
pub fn pieces(l: &Labels) -> Vec<Bit> {
    if l.text.is_empty() && l.cells { spelled(l) } else { l.text.clone() }
}
fn points_part<'a>(v: impl Iterator<Item = &'a str>, n: usize) -> String {
    let mut o = format!("<c:ptCount val=\"{n}\"/>");
    for (i, t) in v.enumerate().filter(|x| !x.1.is_empty()) {
        let _ = write!(o, "<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", escape(t));
    }
    o
}
/// The extensions of a series, each with its address.
pub fn series_exts(s: &Series) -> Vec<(&'static str, String)> {
    let mut v = vec![];
    if s.label_ref.is_some() || !s.label_cells.is_empty() {
        let f = s.label_ref.as_deref().map(|f| format!("<c15:f>{}</c15:f>", escape(f))).unwrap_or_default();
        let n = s.label_cells.len();
        v.push((CELLS_URI, format!("<c:ext uri=\"{CELLS_URI}\" xmlns:c15=\"{C15}\"><c15:datalabelsRange>{f}<c15:dlblRangeCache>{}</c15:dlblRangeCache></c15:datalabelsRange></c:ext>", points_part(s.label_cells.iter().map(|t| &**t), n))));
    }
    if let Some(m) = s.trends.iter().find(|t| t.kind == TrendKind::Mean) {
        let name = m.name.as_deref().map(|n| format!(" name=\"{}\"", escape(n))).unwrap_or_default();
        let color = m.color.map(|c| format!("<a:ln>{}</a:ln>", fill(c))).unwrap_or_default();
        v.push((ODF_URI, format!("<c:ext uri=\"{ODF_URI}\" xmlns:ro=\"{ODF_URI}\"><ro:mean{name}>{color}</ro:mean></c:ext>")));
    }
    v
}
/// Categories with several levels.
pub fn levels_part(s: &Series, f: &str) -> String {
    let n = s.categories.len();
    let lvl = |v: &[String]| {
        let p = points_part(v.iter().map(|t| &**t), 0);
        format!("<c:lvl>{}</c:lvl>", p.split_once("/>").map_or("", |x| x.1))
    };
    let all: String = std::iter::once(&s.categories).chain(&s.levels).map(|v| lvl(v)).collect();
    format!("<c:multiLvlStrRef><c:f>{}</c:f><c:multiLvlStrCache><c:ptCount val=\"{n}\"/>{all}</c:multiLvlStrCache></c:multiLvlStrRef>", escape(f))
}
