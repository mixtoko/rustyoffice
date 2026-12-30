//! DrawingML chart part to ODF chart.
use ooxml::light_sort::LightSort as _;
use super::*;
use crate::sheets::formulas::{address_to_odf, addresses, read_ref_odf};
use crate::sheets::{col_letters, escaped, numbers, short};
use ooxml::chart::{numbers as values_of, points as texts_of};
use ooxml::theme::{tint, Color, Theme};
use std::collections::HashMap;
use std::fmt::Write;

const NS: &str = "xmlns:dr3d=\"urn:oasis:names:tc:opendocument:xmlns:dr3d:1.0\" xmlns:ro=\"urn:rustyoffice:odf\" xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:chart=\"urn:oasis:names:tc:opendocument:xmlns:chart:1.0\" xmlns:chartooo=\"http://openoffice.org/2010/chart\" xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\"";

/// Automatic styles of the chart, each one once.
#[derive(Default)]
struct Styles {
    xml: String,
    seen: HashMap<String, String>,
    codes: HashMap<String, Option<String>>,
}
impl Styles {
    /// Name of the style with those properties (`chart:…`, `draw:…` and `fo:…` attributes).
    fn name(&mut self, chart: &str, graphic: &str, text: &str, code: Option<&str>) -> String {
        // The labels have one for the percentages, and another one for the values.
        let number = |k: &str| chart.contains(&format!(" chart:data-label-number=\"{k}\""));
        let percent = number("percentage") || number("value-and-percentage") && code.is_some_and(|c| c.contains('%'));
        let which = if percent { "percentage-data" } else { "data" };
        let data = code.and_then(|c| self.format(c)).map(|d| format!(" style:{which}-style-name=\"{d}\"")).unwrap_or_default();
        let mut body = String::new();
        for (tag, v) in [("chart", chart), ("graphic", graphic), ("text", text)] {
            if let Some((attrs, inside)) = v.split_once('\0') {
                let _ = write!(body, "<style:{tag}-properties{attrs}>{inside}</style:{tag}-properties>");
            } else if !v.is_empty() {
                let _ = write!(body, "<style:{tag}-properties{v}/>");
            }
        }
        let k = format!("{data}>{body}");
        if let Some(n) = self.seen.get(&k) {
            return n.clone();
        }
        let n = format!("ch{}", self.seen.len() + 1);
        let _ = write!(self.xml, "<style:style style:name=\"{n}\" style:family=\"chart\"{k}</style:style>");
        self.seen.insert(k, n.clone());
        n
    }
    fn format(&mut self, code: &str) -> Option<String> {
        if let Some(n) = self.codes.get(code) {
            return n.clone();
        }
        let name = format!("N{}", self.codes.len() + 1);
        let r = numbers::style(&name, code).map(|x| {
            self.xml += &x;
            name
        });
        self.codes.insert(code.into(), r.clone());
        r
    }
}

struct Series<'a> {
    kind: Kind,
    secondary: bool,
    n: &'a Node,
    /// Its group: what it does not say about labels and markers.
    group: &'a Node,
    unlisted: bool,
}

/// A column of the local table.
struct Column {
    title: String,
    title_range: Option<String>,
    range: Option<String>,
    cells: Cells,
}
enum Cells {
    Texts(Vec<Option<String>>),
    Numbers(Vec<Option<f64>>),
}
impl Cells {
    fn len(&self) -> usize {
        match self {
            Cells::Texts(v) => v.len(),
            Cells::Numbers(v) => v.len(),
        }
    }
}

struct W<'a> {
    theme: &'a Theme,
    st: Styles,
    data: Data<'a>,
    table: Vec<Column>,
    ranges: Vec<String>,
    /// How many names the points have that are in no cell.
    names_apart: Option<usize>,
    /// The levels over the categories, from the nearest.
    levels: Vec<Vec<String>>,
    /// Texts of cells and of levels that may still be read, and bytes of fields to write.
    texts: usize,
    fields: std::rc::Rc<std::cell::Cell<usize>>,
    /// Text of the whole chart: what each element does not say.
    text: Option<&'a Node>,
}

/// The axis of the categories of a group.
fn main_axis<'a>(area: &'a Node, group: &Node) -> Option<&'a Node> {
    let ids: Vec<&str> = group.all_items("axId").filter_map(|a| a.attr("val")).collect();
    area.children.iter().filter(|a| a.is("catAx") || a.is("dateAx")).find(|a| val(a, "axId").is_some_and(|i| ids.contains(&i)))
}
/// Points of size in an ODF measure.
fn cm(pt: f64) -> String {
    format!("{}cm", short(pt / 72. * 2.54))
}
fn hex(c: Color) -> String {
    format!("#{:06x}", c & 0xFF_FFFF)
}
fn kind(n: &Node) -> Option<Kind> {
    Some(match &*n.name {
        "barChart" | "bar3DChart" => Kind::Bar,
        "lineChart" | "line3DChart" => Kind::Line,
        "areaChart" | "area3DChart" => Kind::Area,
        "pieChart" | "pie3DChart" | "ofPieChart" => Kind::Pie,
        "doughnutChart" => Kind::Ring,
        "scatterChart" => Kind::Scatter,
        "bubbleChart" => Kind::Bubble,
        "radarChart" if val(n, "radarStyle") == Some("filled") => Kind::FilledRadar,
        "radarChart" => Kind::Radar,
        "stockChart" => Kind::Stock,
        _ => return None,
    })
}
fn class(k: Kind) -> &'static str {
    match k {
        Kind::Bar => "chart:bar",
        Kind::Line => "chart:line",
        Kind::Area => "chart:area",
        Kind::Pie => "chart:circle",
        Kind::Ring => "chart:ring",
        Kind::Scatter => "chart:scatter",
        Kind::Bubble => "chart:bubble",
        Kind::Radar => "chart:radar",
        Kind::FilledRadar => "chart:filled-radar",
        Kind::Stock => "chart:stock",
    }
}
fn val<'a>(n: &'a Node, k: &str) -> Option<&'a str> {
    n.child(k)?.attr("val")
}
/// A boolean child; `None` if it is not there.
fn flag(n: &Node, k: &str) -> Option<bool> {
    n.child(k).map(Node::active)
}
/// `c:f` of a reference, wherever its values are.
fn formula(n: &Node) -> Option<&str> {
    let r = ["strRef", "numRef", "multiLvlStrRef"].iter().find_map(|k| n.child(k))?;
    r.child("f").map(|f| f.text.trim()).filter(|f| !f.is_empty())
}

/// The ODF address of an Excel reference (`(A,B)` too), as LibreOffice writes it: with the sheet
/// at both ends.
fn address(f: &str, sheet: &str) -> Option<String> {
    let f = f.trim_start_matches('=').trim();
    let f = f.strip_prefix('(').and_then(|f| f.strip_suffix(')')).unwrap_or(f);
    let (mut v, mut quoted, mut from) = (vec![], false, 0);
    for (i, c) in f.char_indices() {
        match c {
            '\'' => quoted = !quoted,
            ',' if !quoted => {
                v.push(&f[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    v.push(&f[from..]);
    let v: Option<Vec<String>> = v
        .into_iter()
        .map(|a| {
            let mut r = read_ref_odf(&address_to_odf(a)?).ok()?;
            if r.sheet.is_none() {
                r.sheet = Some(sheet.into());
            }
            if r.sheet2.is_some() && r.sheet2 != r.sheet {
                return None;
            }
            let one = |p: crate::sheets::formulas::Point| crate::sheets::formulas::Ref { sheet: r.sheet.clone(), sheet2: None, a: p, b: None }.odf();
            Some(format!("{}:{}", one(r.a), one(r.b.unwrap_or(r.a))))
        })
        .collect();
    Some(v?.join(" "))
}

/// The ODF chart of a chart part, drawn at `size` points; `None` if it has no kind that ODF has.
pub(crate) fn from_ooxml(part: &Node, theme: &Theme, data: Data, size: (f64, f64)) -> Option<Object> {
    if ooxml::chart::modern::is_modern(part) {
        // ODF has none of these: it goes as the chart it looks like, with its own data, and next
        // to it what it is.
        let mut g = ooxml::chart::read(part, theme);
        // One we do not know: whatever goes instead of it in the file is better than nothing at all.
        g.modern.as_ref()?;
        let like = g.plain().into_owned();
        let like = Node::read_chart(ooxml::chart::write::write(&like, None).as_bytes()).ok()?;
        let mut o = from_ooxml(&like, theme, Data::Own, size)?;
        {
            let cells = data != Data::Own;
            if !cells {
                // Its workbook stays behind: it is made again from what the chart has.
                g.title_ref = None;
                for s in g.groups.iter_mut().flat_map(|q| &mut q.series) {
                    (s.refs, s.size_ref) = (Default::default(), None);
                }
            }
            let said = |g: &ooxml::chart::Chart| {
                let x = ooxml::chart::modern::write(g);
                Some(x.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;").replace('\r', "&#13;").replace('\n', "&#10;").replace('\t', "&#9;")).filter(|x| x.len() <= super::MAX_CHART_XML / 4)
            };
            let x = said(&g).or_else(|| {
                if !cells {
                    return None;
                }
                // The points that are in the cells are read from there again.
                for s in g.groups.iter_mut().flat_map(|q| &mut q.series) {
                    if s.refs[2].is_some() {
                        s.values.clear();
                    }
                    if s.refs[1].is_some() {
                        s.categories.clear();
                        s.levels.clear();
                    }
                }
                said(&g)
            });
            match x {
                Some(x) => o.xml = o.xml.replacen("<chart:chart ", &format!("<chart:chart ro:modern=\"{x}\" "), 1),
                None => o.lessened = true,
            }
        }
        return Some(o);
    }
    let ch = part.child("chart")?;
    let area = ch.child("plotArea")?;
    if area.children.iter().any(|g| g.is("surfaceChart") || g.is("surface3DChart")) {
        // ODF has no surfaces: each of its series goes as a line, and next to them what they are.
        let mut g = ooxml::chart::read(part, theme);
        let q = g.groups.iter_mut().find(|q| matches!(q.kind, ooxml::chart::Kind::Surface { .. }))?;
        let said = super::surface_said(q);
        (q.kind, q.tilt, q.angle) = (ooxml::chart::Kind::Lines, None, 0.);
        g.groups.retain(|q| q.kind == ooxml::chart::Kind::Lines);
        let like = Node::read_chart(ooxml::chart::write::write(&g, None).as_bytes()).ok()?;
        let mut o = from_ooxml(&like, theme, data, size)?;
        o.xml = o.xml.replacen("<chart:chart ", &format!("<chart:chart ro:surface=\"{said}\" "), 1);
        return Some(o);
    }
    let groups: Vec<(Kind, &Node)> = area.children.iter().filter_map(|g| Some((kind(g)?, g))).take(64).collect();
    let &(base, first) = groups.first()?;
    // Lines come first in some files, but in ODF the columns rule.
    let base = if base == Kind::Line && groups.iter().any(|g| g.0 == Kind::Bar) { Kind::Bar } else { base };
    let value_axis = |g: &Node| {
        let ids: Vec<&str> = g.all_items("axId").filter_map(|a| a.attr("val")).collect();
        area.all_items("valAx").filter(|a| val(a, "axId").is_some_and(|i| ids.contains(&i))).last()
    };
    let main = value_axis(first);
    let mut series: Vec<Series> = vec![];
    // Those the legend leaves out, by their position among all.
    let gone: std::collections::HashSet<usize> = ch.child("legend").iter().flat_map(|l| l.all_items("legendEntry")).filter(|e| flag(e, "delete").unwrap_or(false)).filter_map(|e| val(e, "idx")?.trim().parse().ok()).collect();
    let mut before = 0;
    for (k, g) in &groups {
        let first = before;
        before += g.all_items("ser").count();
        if k.is_round() != base.is_round() || k.is_xy() != base.is_xy() {
            continue;
        }
        let secondary = !k.is_round() && matches!((main, value_axis(g)), (Some(a), Some(b)) if !std::ptr::eq(a, b));
        let of: Vec<&Node> = g.all_items("ser").collect();
        // Office: open, high, low, close. ODF: open, low, high, close.
        let order: &[usize] = match (k, of.len()) {
            (Kind::Stock, 4) => &[0, 2, 1, 3],
            (Kind::Stock, 3) => &[1, 0, 2],
            _ => &[],
        };
        for i in 0..of.len() {
            if series.len() < MAX_SERIES {
                let n = order.get(i).copied().unwrap_or(i);
                series.push(Series { kind: *k, secondary, n: of[n], group: g, unlisted: !k.is_round() && gone.contains(&(first + n)) });
            }
        }
    }
    // If a series does not say where its values are, or does it with a name, the whole chart
    // carries its data: ODF does not mix both things. Nor when it says the places of its points or the size of
    // its bubbles with cells that are gone.
    let gone = |s: &Series, h| {
        let places = s.n.child("xVal").filter(|x| !only_texts(x));
        let sizes = s.n.child("bubbleSize").filter(|z| s.kind == Kind::Bubble && formula(z).is_some());
        [places, sizes].into_iter().flatten().any(|n| formula(n).is_none_or(|f| address(f, h).is_none()) && !values_of(n).is_empty())
    };
    let data = match data {
        Data::Sheets(h) if !series.iter().any(|s| gone(s, h)) && series.iter().all(|s| s.n.child("val").or(s.n.child("yVal")).and_then(formula).is_some_and(|f| address(f, h).is_some())) && !series.is_empty() => data,
        _ => Data::Own,
    };
    let mut w = W { theme, st: Styles::default(), data, table: vec![], ranges: vec![], names_apart: None, levels: vec![], texts: ooxml::chart::extras::MAX_TEXTS, fields: std::rc::Rc::new(extras::FIELDS_TEXT.into()), text: part.child("txPr") };
    w.table.push(Column { title: String::new(), title_range: None, range: None, cells: Cells::Texts(vec![]) });
    let mut x = String::new();

    // Chart area.
    let sp = part.child("spPr");
    let mut g = w.fill(sp, Some(0xFF_FFFF));
    g += &match sp.and_then(|s| s.child("ln")) {
        Some(_) => w.line(sp, None),
        None if sp.is_none() => " draw:stroke=\"solid\" svg:stroke-color=\"#d9d9d9\"".into(),
        None => " draw:stroke=\"none\"".into(),
    };
    let text = w.font(None, 10.);
    // What nobody said is not what LibreOffice has when nobody says it: on the way back, neither.
    let unsaid: Vec<&str> = [(" fo:color=", "color"), (" fo:font-family=", "font")].into_iter().filter(|k| !text.contains(k.0)).map(|k| k.1).collect();
    let unsaid = if unsaid.is_empty() { String::new() } else { format!(" ro:unsaid=\"{}\"", unsaid.join(" ")) };
    let style = w.st.name("", &g, &text, None);
    let side = |v: f64, usual: f64| if (1. ..=20_000.).contains(&v) { v } else { usual };
    let size = (side(size.0, 450.), side(size.1, 250.));
    let href = if matches!(w.data, Data::Sheets(_)) { ".." } else { "." };
    // A pivot chart: LibreOffice names its pivot table.
    let pivot = part.path(&["pivotSource", "name"]).map(|n| n.text.rsplit('!').next().unwrap_or("").trim().to_string()).filter(|n| !n.is_empty());
    let pivot = pivot.map(|n| format!(" loext:data-pilot-source=\"{}\"", n.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;"))).unwrap_or_default();
    let split = if first.is("ofPieChart") {
        let s = ooxml::chart::Split::read(first);
        let gap = first.child("gapWidth").and_then(|g| g.num::<u32>("val")).unwrap_or(150).min(500);
        let values = series.first().and_then(|s| s.n.child("val")).map(values_of).unwrap_or_default();
        let n = s.among(&values).iter().filter(|x| **x).count();
        // LibreOffice only knows how many of the last ones.
        let told = s.told(gap);
        let more = if told == format!("pos;{n};75;100;1") { String::new() } else { format!(" ro:split=\"{told}\"") };
        format!(" loext:sub-{}=\"true\" loext:split-position=\"{n}\"{more}", if s.bar { "bar" } else { "pie" })
    } else {
        String::new()
    };
    let _ = write!(x, "<chart:chart svg:width=\"{}\" svg:height=\"{}\" xlink:href=\"{href}\" xlink:type=\"simple\" chart:class=\"{}\" chart:style-name=\"{style}\"{split}{pivot}{unsaid}>", cm(size.0), cm(size.1), class(base));

    // Title: a single series lends its name if nobody removed it.
    let single = series.len() == 1 && groups.len() == 1;
    match ch.child("title") {
        Some(t) => {
            let own = title_text(t).or_else(|| single.then(|| series[0].n.child("tx").map(name_of)).flatten());
            if let Some(s) = own {
                x += &w.title(&s, Some(t), 18., false);
            }
        }
        None if single && !flag(ch, "autoTitleDeleted").unwrap_or(false) => {
            if let Some(s) = series[0].n.child("tx").map(name_of).filter(|s| !s.is_empty()) {
                x += &w.title(&s, None, 18., false);
            }
        }
        None => {}
    }
    if let Some(l) = ch.child("legend") {
        let pos = match val(l, "legendPos").unwrap_or("r") {
            "l" => "start",
            "t" => "top",
            "b" => "bottom",
            "tr" => "top-end",
            _ => "end",
        };
        let g = w.looks(l.child("spPr"));
        let text = w.font(l.child("txPr"), 10.);
        let style = w.st.name(" chart:auto-position=\"true\"", &g, &text, None);
        let _ = write!(x, "<chart:legend chart:legend-position=\"{pos}\" chart:style-name=\"{style}\"/>");
    }

    // Plot area.
    let mut p = String::new();
    let is = |k: &str, v: &str| groups.iter().any(|g| val(g.1, k) == Some(v));
    if is("barDir", "bar") {
        p += " chart:vertical=\"true\"";
    }
    let stack = groups.iter().filter(|g| g.0 == base).find_map(|g| val(g.1, "grouping"));
    match stack {
        Some("stacked") => p += " chart:stacked=\"true\"",
        Some("percentStacked") => p += " chart:stacked=\"true\" chart:percentage=\"true\"",
        _ => {}
    }
    if groups.iter().any(|g| g.1.name.contains("3D")) {
        p += " chart:three-dimensional=\"true\"";
    }
    let volume = matches!(&*first.name, "bar3DChart" | "line3DChart" | "area3DChart").then(|| ooxml::chart::read(part, theme)).and_then(|g| g.groups.into_iter().find(|q| q.solid.is_some())).and_then(|q| Some((q.tilt.unwrap_or(15.) as f64, q.angle as f64, q.solid?)));
    if let Some((_, _, s)) = &volume {
        let _ = write!(p, " chart:deep=\"{}\" chart:right-angled-axes=\"{}\" chart:solid-type=\"{}\"", s.deep, s.square, super::solid::type_of(s.body));
    }
    if base == Kind::Stock && first.child("upDownBars").is_some() {
        p += " chart:japanese-candle-stick=\"true\"";
    }
    if series.iter().any(|s| s.kind.is_line() && !s.group.is("line3DChart") && flag(s.n, "smooth").unwrap_or(part.child("roundedCorners").is_some())) {
        p += " chart:interpolation=\"cubic-spline\"";
    } else if let Some(s) = extras::steps(groups.iter().map(|g| g.1)) {
        let _ = write!(p, " chart:interpolation=\"{s}\"");
    }
    p += &extras::between(groups.iter().map(|g| g.1));
    p += &groups.iter().find(|g| g.1.is("bubbleChart")).map(|g| extras::bubbles(g.1)).unwrap_or_default();
    if base.is_round() {
        let turned = if first.is("pie3DChart") { ch.path(&["view3D", "rotY"]) } else { first.child("firstSliceAng") };
        let a = turned.and_then(|a| a.num::<f64>("val")).filter(|a| a.is_finite()).unwrap_or(0.);
        let _ = write!(p, " chart:angle-offset=\"{}\"", (90. - a).rem_euclid(360.).round() as i64);
        // ODF has rings with one hole only.
        if let Some(h) = first.child("holeSize").and_then(|h| h.num::<u32>("val")).filter(|h| (1..=90).contains(h) && *h != 50) {
            let _ = write!(p, " ro:hole-size=\"{h}\"");
        }
    }
    let blanks = val(ch, "dispBlanksAs").and_then(|v| to_left(BLANKS, v)).unwrap_or("leave-gap");
    let _ = write!(p, " chart:include-hidden-cells=\"{}\" chart:auto-position=\"true\" chart:auto-size=\"true\" chart:treat-empty-cells=\"{blanks}\"", !flag(ch, "plotVisOnly").unwrap_or(true));
    let style = w.st.name(&p, "", "", None);
    if let Some(t) = area.child("dTable").filter(|_| !base.is_round()) {
        let on = |k: &str| flag(t, k).unwrap_or(false);
        let props = format!(" loext:show-horizontal-border=\"{}\" loext:show-vertical-border=\"{}\" loext:show-outline=\"{}\" loext:show-keys=\"{}\"", on("showHorzBorder"), on("showVertBorder"), on("showOutline"), on("showKeys"));
        let text = w.font(t.child("txPr"), 10.);
        let own = w.st.name(&props, "", &text, None);
        let _ = write!(x, "<loext:data-table chart:style-name=\"{own}\"/>");
    }
    let seen = if first.is("pie3DChart") {
        let (s, c) = ch.path(&["view3D", "rotX"]).and_then(|r| r.num::<f64>("val")).filter(|r| r.is_finite()).unwrap_or(30.).clamp(10., 90.).to_radians().sin_cos();
        format!(" dr3d:transform=\"matrix (1 0 0 0 {} {} 0 {} {} 0cm 0cm 0cm)\"", number(s), number(-c), number(c), number(s))
    } else {
        volume.as_ref().map(|(tilt, turn, s)| super::solid::scene(*tilt, *turn, s) + &super::solid::said(s)).unwrap_or_default()
    };
    let _ = write!(x, "<chart:plot-area chart:style-name=\"{style}\"{seen}>");
    if volume.is_some() {
        // The light of LibreOffice, that is another one if nobody says it.
        x += "<dr3d:light dr3d:diffuse-color=\"#808080\" dr3d:direction=\"(0 0 1)\" dr3d:enabled=\"false\" dr3d:specular=\"true\"/><dr3d:light dr3d:diffuse-color=\"#666666\" dr3d:direction=\"(0.2 0.4 1)\" dr3d:enabled=\"true\" dr3d:specular=\"false\"/>";
    }

    // Categories: those of the first series that has them. Texts for the X of some points too.
    let cat = series.iter().find_map(|s| if base.is_xy() { s.n.child("xVal").filter(|x| only_texts(x)) } else { s.n.child("cat") });
    let mut categories = None;
    if let Some(c) = cat {
        let v = texts_of(c);
        categories = match w.data {
            Data::Sheets(h) => formula(c).and_then(|f| address(f, h)),
            Data::Own if v.is_empty() => None,
            Data::Own => Some(format!("local-table.$A$2:.$A${}", v.len() + 1)),
        };
        // Its cells are gone, or it never had any: only here is it known which ones they were.
        w.names_apart = (categories.is_none() && !v.is_empty()).then(|| v.len());
        w.levels = ooxml::chart::extras::levels(c, &mut w.texts);
        // Dates are numbers, for whoever puts them in their place.
        let days = main_axis(area, first).filter(|a| a.is("dateAx") || a.is("catAx") && flag(a, "auto") == Some(true)).map(|_| values_of(c)).filter(|d| d.len() == v.len() && d.iter().any(Option::is_some) && !base.is_xy());
        w.table[0].cells = match days {
            Some(d) if c.find("formatCode").is_some_and(|f| ooxml::chart::dates::of_days(&f.text)) || main_axis(area, first).is_some_and(|a| a.is("dateAx")) => Cells::Numbers(d),
            _ => Cells::Texts(v),
        };
        w.table[0].range = categories.clone();
        w.ranges.extend(categories.iter().cloned());
    }
    w.axes(&mut x, area, base, first, main, &series, categories.as_deref());
    for (i, s) in series.iter().enumerate() {
        w.series(&mut x, i, s, base, series.len());
    }
    let of_wall = ["backWall", "sideWall"].iter().filter(|_| volume.is_some()).find_map(|k| ch.path(&[k, "spPr"]));
    let wall = w.looks(of_wall.or(area.child("spPr")));
    let style = w.st.name("", &wall, "", None);
    let _ = write!(x, "<chart:wall chart:style-name=\"{style}\"/>");
    if volume.is_some() {
        let look = w.looks(ch.path(&["floor", "spPr"]));
        let style = w.st.name("", &look, "", None);
        let _ = write!(x, "<chart:floor chart:style-name=\"{style}\"/>");
    }
    x += "</chart:plot-area>";
    w.local_table(&mut x);
    x += "</chart:chart>";
    let mut ranges: Vec<String> = vec![];
    if matches!(w.data, Data::Sheets(_)) {
        for r in w.ranges {
            if !ranges.contains(&r) {
                ranges.push(r);
            }
        }
    }
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-content {NS} office:version=\"1.3\"><office:automatic-styles>{}</office:automatic-styles><office:body><office:chart>{x}</office:chart></office:body></office:document-content>",
        w.st.xml
    );
    Some(Object { xml, ranges, styles: String::new(), lessened: false })
}

/// What the reader left written about a chart that came from ODF: `counterclockwise` or `inwards`.
fn mark(area: &Node, name: &str) -> bool {
    let ext = area.children.iter().filter_map(|g| g.child("extLst")).flat_map(|l| l.all_items("ext"));
    ext.filter(|e| e.attr("uri") == Some(URI)).filter_map(|e| e.child("chart")).any(|c| c.attr(name) == Some("1"))
}
/// Whether what should be numbers are names.
pub(super) fn only_texts(n: &Node) -> bool {
    values_of(n).iter().all(Option::is_none) && texts_of(n).iter().flatten().any(|t| !t.is_empty())
}
/// Name of a series: literal, or the copy of its cell.
pub(super) fn name_of(t: &Node) -> String {
    match t.child("v") {
        Some(v) => v.text.trim().to_string(),
        None => texts_of(t).into_iter().flatten().collect::<Vec<_>>().join(" "),
    }
}
fn title_text(t: &Node) -> Option<String> {
    let t = t.child("tx")?;
    let s = if t.child("rich").is_some() { ooxml::chart::dml_text(t) } else { name_of(t) };
    Some(s.trim().to_string()).filter(|s| !s.is_empty())
}

impl W<'_> {
    // ---------- Styles ----------

    fn color(&self, fill: &Node) -> Option<(Color, f64)> {
        self.theme.color_alpha(fill, None)
    }
    /// `draw:fill` and its colour.
    fn fill(&self, sp: Option<&Node>, default: Option<Color>) -> String {
        let of = |c: Color, a: f64| {
            let alpha = if a < 1. { format!(" draw:opacity=\"{}%\"", crate::percent(a as f64)) } else { String::new() };
            format!(" draw:fill=\"solid\" draw:fill-color=\"{}\"{alpha}", hex(c))
        };
        if let Some(s) = sp {
            if s.child("noFill").is_some() {
                return " draw:fill=\"none\"".into();
            }
            let c = s.child("solidFill").and_then(|f| self.color(f));
            // Gradients and patterns, with their first colour.
            let c = c.or_else(|| s.path(&["gradFill", "gsLst", "gs"]).and_then(|f| self.color(f))).or_else(|| s.path(&["pattFill", "fgClr"]).and_then(|f| self.color(f)));
            if let Some((c, a)) = c {
                return of(c, a);
            }
        }
        default.map(|c| of(c, 1.)).unwrap_or_default()
    }
    /// `draw:stroke` and the rest of the line.
    fn line(&self, sp: Option<&Node>, default: Option<Color>) -> String {
        let l = sp.and_then(|s| s.child("ln"));
        if l.is_some_and(|l| l.child("noFill").is_some()) {
            return " draw:stroke=\"none\"".into();
        }
        let Some((c, a)) = l.and_then(|l| l.child("solidFill")).and_then(|f| self.color(f)).or(default.map(|c| (c, 1.))) else { return String::new() };
        let dash = l.and_then(|l| val(l, "prstDash")).is_some_and(|d| d != "solid");
        // A dash without a style of its own is drawn solid, but it is read back as a dash.
        let mut o = format!(" draw:stroke=\"{}\" svg:stroke-color=\"{}\"", if dash { "dash" } else { "solid" }, hex(c));
        if let Some(w) = l.and_then(|l| l.num::<f64>("w")).filter(|w| *w > 0. && *w < 2e7) {
            let _ = write!(o, " svg:stroke-width=\"{}\"", cm(w / 12_700.));
        }
        if a < 1. {
            let _ = write!(o, " svg:stroke-opacity=\"{}%\"", crate::percent(a as f64));
        }
        o
    }
    /// Fill and line of an element that without them has none.
    fn looks(&self, sp: Option<&Node>) -> String {
        let f = self.fill(sp, None);
        let l = self.line(sp, None);
        format!("{}{}", if f.is_empty() { " draw:fill=\"none\"" } else { &f }, if l.is_empty() { " draw:stroke=\"none\"" } else { &l })
    }
    /// Text properties of an element: its own, or those of the chart.
    fn font(&self, own: Option<&Node>, size: f64) -> String {
        // The run comes after the defaults, and says more.
        let of = |n: &Node| -> Vec<Node> { n.find("defRPr").into_iter().chain(n.find("r").and_then(|r| r.child("rPr"))).cloned().collect() };
        let mut v: Vec<Node> = self.text.map(of).into_iter().flatten().collect();
        let common = v.len();
        v.extend(own.map(of).into_iter().flatten());
        let last = |k: &str| v.iter().rev().find_map(|n| n.attr(k));
        let points = |v: &[Node]| v.iter().rev().find_map(|n| n.attr("sz")).and_then(|s| s.parse::<f64>().ok()).filter(|s| (100. ..=40_000.).contains(s)).map(|s| s / 100.);
        // A title is larger than the rest unless it says its size.
        let said = points(&v[common..]).or(points(&v[..common]).map(|s| if size > 10. { s * 1.2 } else { s }));
        let mut o = format!(" fo:font-size=\"{0}pt\" style:font-size-asian=\"{0}pt\" style:font-size-complex=\"{0}pt\"", short(said.unwrap_or(size)));
        // It goes with the size of the chart: small ones have smaller letters.
        if said.is_none() {
            o += " ro:font-size=\"auto\"";
        }
        if let Some(b) = last("b") {
            o += if matches!(b, "1" | "true") { " fo:font-weight=\"bold\"" } else { " fo:font-weight=\"normal\"" };
        }
        if last("i").is_some_and(|i| matches!(i, "1" | "true")) {
            o += " fo:font-style=\"italic\"";
        }
        if let Some((c, _)) = v.iter().rev().find_map(|n| n.child("solidFill")).and_then(|f| self.color(f)) {
            let _ = write!(o, " fo:color=\"{}\"", hex(c));
        }
        let name = v.iter().rev().find_map(|n| n.child("latin")).and_then(|l| l.attr("typeface")).map(|f| match f {
            "+mn-lt" => &*self.theme.minor,
            "+mj-lt" => &*self.theme.major,
            f => f,
        });
        if let Some(f) = name.filter(|f| !f.starts_with('+') && !f.is_empty()) {
            let _ = write!(o, " fo:font-family=\"{}\"", escaped(&format!("'{}'", ooxml::theme::font_name(f).replace('\'', ""))));
        }
        o
    }
    fn rotation(n: Option<&Node>) -> Option<i64> {
        let r = n?.find("bodyPr")?.num::<f64>("rot").filter(|r| r.is_finite())? / 60_000.;
        // -1000 degrees is how Office says "automatic".
        (r.abs() <= 90. && r != 0.).then(|| (-r).rem_euclid(360.).round() as i64)
    }
    fn title(&mut self, s: &str, n: Option<&Node>, size: f64, upright: bool) -> String {
        let t = n.map(|n| n.child("tx").filter(|t| t.child("rich").is_some()).or(n.child("txPr")).unwrap_or(n));
        let mut text = self.font(t, size);
        // Office makes bold the titles that do not say it.
        if !text.contains(" fo:font-weight=") {
            text += " fo:font-weight=\"bold\"";
        }
        let turn = Self::rotation(t).unwrap_or(if upright { 90 } else { 0 });
        let g = self.looks(n.and_then(|n| n.child("spPr")));
        let style = self.st.name(&format!(" chart:auto-position=\"true\" style:rotation-angle=\"{turn}\""), &g, &text, None);
        let p: String = s.lines().take(20).map(|l| format!("<text:p>{}</text:p>", escaped(l))).collect();
        format!("<chart:title chart:style-name=\"{style}\">{p}</chart:title>")
    }

    // ---------- Axes ----------

    #[allow(clippy::too_many_arguments)]
    fn axes(&mut self, x: &mut String, area: &Node, base: Kind, first: &Node, main: Option<&Node>, series: &[Series], categories: Option<&str>) {
        let ids: Vec<&str> = first.all_items("axId").filter_map(|a| a.attr("val")).collect();
        let mine = |a: &&Node| val(a, "axId").is_some_and(|i| ids.contains(&i));
        let is_main = |a: &Node| main.is_some_and(|m| std::ptr::eq(m, a));
        let horizontal = area.children.iter().filter(|a| matches!(&*a.name, "catAx" | "dateAx" | "valAx")).filter(mine).find(|a| !is_main(a));
        self.axis(x, area, "x", "primary-x", horizontal, base, None, categories);
        self.axis(x, area, "y", "primary-y", main, base, series.iter().find(|s| !s.secondary && s.kind == Kind::Bar).map(|s| s.group), None);
        if let Some(s) = series.iter().find(|s| s.secondary) {
            let ids: Vec<&str> = s.group.all_items("axId").filter_map(|a| a.attr("val")).collect();
            let other = area.all_items("valAx").filter(|a| val(a, "axId").is_some_and(|i| ids.contains(&i))).last();
            self.axis(x, area, "y", "secondary-y", other, base, series.iter().find(|s| s.secondary && s.kind == Kind::Bar).map(|s| s.group), None);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn axis(&mut self, x: &mut String, area: &Node, dimension: &str, name: &str, n: Option<&Node>, base: Kind, bars: Option<&Node>, categories: Option<&str>) {
        let v = |k: &str| n.and_then(|n| val(n, k));
        let scale = |k: &str| finite(n.and_then(|n| n.child("scaling")).and_then(|s| val(s, k)));
        let gone = n.is_some_and(|n| flag(n, "delete").unwrap_or(false));
        let round = base.is_round();
        let mut p = format!(" chart:display-label=\"{}\"", !gone && v("tickLblPos") != Some("none"));
        // LibreOffice hides the labels of an axis that is not visible; one without a line has none
        // in its style.
        if gone || round {
            p += " chart:visible=\"false\"";
        }
        for (k, c) in [("min", "minimum"), ("max", "maximum")] {
            if let Some(m) = scale(k) {
                let _ = write!(p, " chart:{c}=\"{}\"", number(m));
            }
        }
        let dated = n.is_some_and(|n| n.is("dateAx"));
        if let Some(step) = finite(v("majorUnit")).filter(|s| *s > 0. && !dated) {
            let _ = write!(p, " chart:interval-major=\"{}\"", number(step));
            if let Some(m) = finite(v("minorUnit")).filter(|m| *m > 0.) {
                let _ = write!(p, " chart:interval-minor-divisor=\"{}\"", (step / m).round().clamp(1., 1000.) as i64);
            }
        }
        let _ = write!(p, " chart:logarithmic=\"{}\"", scale("logBase").is_some());
        // Round charts turn clockwise, which ODF says as a reversed axis.
        // The angle is that of the values in a pie, and that of the categories in a net.
        let clockwise = match (dimension, base) {
            ("x", Kind::Radar | Kind::FilledRadar) => !mark(area, "counterclockwise"),
            ("x", Kind::Ring) => mark(area, "inwards"),
            ("y", _) => round && !mark(area, "counterclockwise"),
            _ => false,
        };
        let _ = write!(p, " chart:reverse-direction=\"{}\"", clockwise || n.and_then(|n| n.child("scaling")).and_then(|s| val(s, "orientation")) == Some("maxMin"));
        for (e, major, usual) in [("majorTickMark", "major", "cross"), ("minorTickMark", "minor", "cross")] {
            let m = v(e).unwrap_or(if n.is_some() { usual } else { "none" });
            let _ = write!(p, " chart:tick-marks-{major}-inner=\"{}\" chart:tick-marks-{major}-outer=\"{}\"", matches!(m, "in" | "cross"), matches!(m, "out" | "cross"));
        }
        match v("tickLblPos") {
            Some("low") => p += " chart:axis-label-position=\"outside-start\"",
            Some("high") => p += " chart:axis-label-position=\"outside-end\"",
            _ => {}
        }
        match (finite(v("crossesAt")), v("crosses")) {
            (Some(at), _) => {
                let _ = write!(p, " chart:axis-position=\"{}\"", number(at));
            }
            (_, Some("max")) => p += " chart:axis-position=\"end\"",
            (_, Some("min")) => p += " chart:axis-position=\"start\"",
            _ => p += " chart:axis-position=\"0\"",
        }
        if dimension == "x" && matches!(base, Kind::Line | Kind::Area) {
            // Said by the axis of the values, which crosses this one.
            let id = v("axId");
            let on_marks = area.all_items("valAx").find(|a| id.is_some() && val(a, "crossAx") == id).and_then(|a| val(a, "crossBetween")) == Some("midCat");
            let _ = write!(p, " loext:major-origin=\"{}\"", if on_marks { "0" } else { "0.5" });
        }
        if let Some(b) = bars {
            let num = |k: &str| b.child(k).and_then(|g| g.num::<i64>("val"));
            let _ = write!(p, " chart:gap-width=\"{}\" chart:overlap=\"{}\"", num("gapWidth").unwrap_or(150).clamp(0, 500), num("overlap").unwrap_or(0).clamp(-100, 100));
        }
        p += &n.map(extras::units).unwrap_or_default();
        p += &n.map(extras::axis).unwrap_or_default();
        let format = n.and_then(|n| n.child("numFmt"));
        // The cells of a chart with its own data say no format, and LibreOffice would follow them.
        let own = matches!(self.data, Data::Own) && format.and_then(|f| f.attr("formatCode")).is_some_and(|c| c != "General");
        let linked = !own && format.is_none_or(|f| matches!(f.attr("sourceLinked"), Some("1" | "true")));
        let _ = write!(p, " chart:link-data-style-to-source=\"{linked}\"");
        if let Some(r) = Self::rotation(n.and_then(|n| n.child("txPr"))) {
            let _ = write!(p, " style:rotation-angle=\"{r}\"");
        }
        let line = self.line(n.and_then(|n| n.child("spPr")), Some(0xB3_B3B3));
        let text = self.font(n.and_then(|n| n.child("txPr")), 10.);
        let style = self.st.name(&p, &line, &text, format.and_then(|f| f.attr("formatCode")));
        let kind = match n {
            Some(a) if a.is("dateAx") => " chartooo:axis-type=\"date\"",
            Some(a) if a.is("catAx") && flag(a, "auto") == Some(false) => " chartooo:axis-type=\"text\"",
            _ => "",
        };
        let _ = write!(x, "<chart:axis chart:dimension=\"{dimension}\" chart:name=\"{name}\" chart:style-name=\"{style}\"{kind}>");
        if dated {
            let mut o = v("baseTimeUnit").and_then(ooxml::chart::Span::named).map(|u| format!(" chart:base-time-unit=\"{}\"", u.name())).unwrap_or_default();
            for (k, step, unit) in [("major", "majorUnit", "majorTimeUnit"), ("minor", "minorUnit", "minorTimeUnit")] {
                if let Some(s) = finite(v(step)).filter(|s| *s > 0.) {
                    let u = v(unit).and_then(ooxml::chart::Span::named).unwrap_or(ooxml::chart::Span::Days);
                    let _ = write!(o, " chart:{k}-interval-value=\"{}\" chart:{k}-interval-unit=\"{}\"", number(s), u.name());
                }
            }
            let _ = write!(x, "<chartooo:date-scale{o}/>");
        }
        if let Some((t, s)) = n.and_then(|n| n.child("title")).and_then(|t| Some((t, title_text(t)?))) {
            let upright = val(n.unwrap_or(t), "axPos").is_some_and(|p| matches!(p, "l" | "r"));
            *x += &self.title(&s, Some(t), 10., upright);
        }
        if let Some(c) = categories {
            let _ = write!(x, "<chart:categories table:cell-range-address=\"{}\"/>", escaped(c));
        } else if let Some(n) = self.names_apart.filter(|_| name == "primary-x") {
            let _ = write!(x, "<chart:categories ro:cells=\"local-table.$A$2:.$A${}\"/>", n + 1);
        }
        for (e, class) in [("majorGridlines", "major"), ("minorGridlines", "minor")] {
            if let Some(g) = n.and_then(|n| n.child(e)) {
                let line = self.line(g.child("spPr"), Some(0xD9_D9D9));
                let style = self.st.name("", &line, "", None);
                let _ = write!(x, "<chart:grid chart:style-name=\"{style}\" chart:class=\"{class}\"/>");
            }
        }
        *x += "</chart:axis>";
    }

    // ---------- Series ----------

    /// The colour a series or a point gets without one of its own.
    fn automatic(&self, i: usize) -> Color {
        let c = self.theme.colors[4 + i % 6];
        match i / 6 % 3 {
            0 => c,
            1 => tint(c, -0.4),
            _ => tint(c, 0.4),
        }
    }

    /// Adds a column to the table and returns the address of its values, and that of its title.
    fn column(&mut self, n: &Node, title: Option<&Node>) -> Option<(String, Option<String>)> {
        let cells = Cells::Numbers(values_of(n));
        let text = title.map(name_of).unwrap_or_default();
        let (range, title_range) = match self.data {
            Data::Sheets(h) => (formula(n).and_then(|f| address(f, h)), title.and_then(formula).and_then(|f| address(f, h))),
            Data::Own => {
                let c = col_letters(self.table.len() as u32);
                (Some(format!("local-table.${c}$2:.${c}${}", cells.len().clamp(1, MAX_ROWS) + 1)), title.map(|_| format!("local-table.${c}$1")))
            }
        };
        self.ranges.extend(range.iter().chain(&title_range).cloned());
        self.table.push(Column { title: text, title_range: title_range.clone(), range: range.clone(), cells });
        Some((range?, title_range))
    }

    fn series(&mut self, x: &mut String, i: usize, s: &Series, base: Kind, total: usize) {
        let n = s.n;
        let sp = n.child("spPr");
        let color = self.automatic(n.child("idx").and_then(|v| v.num::<usize>("val")).filter(|v| *v < 10_000).unwrap_or(i));
        let mut p = String::new();
        let mut g;
        let mut has_marker = false;
        if s.group.is("line3DChart") {
            // What is seen of a ribbon is its fill, and there it is its line.
            let ln = sp.and_then(|s| s.path(&["ln", "solidFill"]));
            let c = sp.and_then(|s| s.child("solidFill")).or(ln).and_then(|f| self.color(f)).map_or(color, |c| c.0);
            g = format!(" draw:stroke=\"solid\" svg:stroke-color=\"{0}\" draw:fill-color=\"{0}\"", hex(c));
        } else if s.kind.is_line() {
            let own = sp.and_then(|s| s.path(&["ln", "solidFill"])).and_then(|f| self.color(f)).map(|c| c.0);
            let m = n.child("marker");
            let marker = m.and_then(|m| m.path(&["spPr", "solidFill"])).and_then(|f| self.color(f)).map(|c| c.0);
            g = self.line(sp, Some(own.or(marker).unwrap_or(color)));
            let _ = write!(g, " draw:fill-color=\"{}\"", hex(marker.or(own).unwrap_or(color)));
            let shown = match s.kind {
                Kind::Line => flag(s.group, "marker").unwrap_or(false),
                Kind::Radar => val(s.group, "radarStyle") == Some("marker"),
                Kind::Stock => false,
                _ => true,
            };
            let symbol = m.and_then(|m| val(m, "symbol"));
            match symbol {
                Some("none") => p += " chart:symbol-type=\"none\"",
                Some(k) if to_left(SYMBOLS, k).is_some() => {
                    let _ = write!(p, " chart:symbol-type=\"named-symbol\" chart:symbol-name=\"{}\"", to_left(SYMBOLS, k).unwrap_or("square"));
                    has_marker = true;
                }
                _ if shown || m.is_some() && symbol.is_some() => {
                    // Automatic: each series the one it is seen with.
                    let _ = write!(p, " chart:symbol-type=\"named-symbol\" chart:symbol-name=\"{}\"", AUTOMATIC[i % AUTOMATIC.len()]);
                    has_marker = true;
                }
                _ => p += " chart:symbol-type=\"none\"",
            }
            if has_marker {
                let size = m.and_then(|m| m.child("size")).and_then(|z| z.num::<f64>("val")).filter(|z| (1. ..=100.).contains(z)).unwrap_or(7.);
                let _ = write!(p, " chart:symbol-width=\"{0}\" chart:symbol-height=\"{0}\"", cm(size));
            }
        } else {
            g = self.fill(sp, Some(color));
            let l = self.line(sp, None);
            g += if l.is_empty() { " draw:stroke=\"none\"" } else { &l };
        }
        if let Some(e) = n.child("explosion").and_then(|e| e.num::<u32>("val")).filter(|e| *e > 0) {
            let _ = write!(p, " chart:pie-offset=\"{}\"", e.min(400));
        }
        let labels = n.child("dLbls").or(s.group.child("dLbls"));
        let (lp, code) = labels.map(|l| label(l, s.kind)).unwrap_or_default();
        p += &lp;
        if !s.kind.is_round() && ooxml::chart::extras::mean(n, self.theme).is_some() {
            p += " chart:mean-value=\"true\"";
        }
        if let Some(b) = val(n, "shape").or(val(s.group, "shape")).and_then(ooxml::chart::Body::named).filter(|_| s.group.is("bar3DChart")) {
            let _ = write!(p, " chart:solid-type=\"{}\"", super::solid::type_of(b));
        }
        let own = labels.and_then(|l| l.child("txPr"));
        let text = self.font(own, 10.);
        let unsaid = unsaid_color(own, &text);
        let style = self.st.name(&p, &g, &text, code.as_deref());

        // Values, and the numbers of the other axes.
        let title = n.child("tx");
        let mut domains = vec![];
        // What only we know how to read.
        let mut sizes = String::new();
        let blank = Node::default();
        let values = if base.is_xy() {
            let xs = n.child("xVal").filter(|v| !only_texts(v) && (!values_of(v).is_empty() || formula(v).is_some()));
            let ys = n.child("yVal").unwrap_or(&blank);
            let size = n.child("bubbleSize").filter(|_| s.kind == Kind::Bubble);
            if let Some(size) = size {
                domains.extend(self.column(ys, None));
                domains.extend(xs.and_then(|v| self.column(v, None)));
                // Sizes that are in no cell cannot be named, and without them there is no series.
                let typed = matches!(self.data, Data::Sheets(_)) && formula(size).is_none();
                if typed {
                    let v: Vec<String> = ooxml::chart::numbers(size).into_iter().take(1_000).map(|v| v.map_or("-".into(), |v| v.to_string())).collect();
                    sizes = format!(" ro:sizes=\"{}\"", v.join(" "));
                }
                self.column(if typed { ys } else { size }, title)
            } else {
                domains.extend(xs.and_then(|v| self.column(v, None)));
                self.column(ys, title)
            }
        } else {
            self.column(n.child("val").unwrap_or(&blank), title)
        };
        let Some((values, name)) = values else { return };
        let _ = write!(x, "<chart:series chart:style-name=\"{style}\"{unsaid}{sizes} chart:values-cell-range-address=\"{}\"", escaped(&values));
        if let Some(l) = name {
            let _ = write!(x, " chart:label-cell-address=\"{}\"", escaped(&l));
        } else if let Some(t) = title.map(name_of).filter(|t| !t.is_empty()) {
            let _ = write!(x, " loext:label-string=\"{}\"", escaped(&t));
        }
        let _ = write!(x, " chart:class=\"{}\"{}>", if s.kind == Kind::Ring { "chart:circle" } else { class(s.kind) }, if s.secondary { " chart:attached-axis=\"secondary-y\"" } else { " chart:attached-axis=\"primary-y\"" });
        if s.unlisted && !(total == 1 && flag(s.group, "varyColors").unwrap_or(false)) {
            x.pop();
            *x += " loext:hide-legend=\"true\">";
        }
        for (d, _) in domains {
            let _ = write!(x, "<chart:domain table:cell-range-address=\"{}\"/>", escaped(&d));
        }
        if !s.kind.is_round() {
            if let Some(m) = ooxml::chart::extras::mean(n, self.theme) {
                let line = format!(" draw:stroke=\"solid\" svg:stroke-color=\"{}\"", hex(m.color.unwrap_or(0x59_5959)));
                let style = self.st.name("", &line, "", None);
                let name = m.name.map(|n| format!(" ro:name=\"{}\"", escaped(&n))).unwrap_or_default();
                let _ = write!(x, "<chart:mean-value chart:style-name=\"{style}\"{name}/>");
            }
            for t in n.all_items("trendline").take(8) {
                self.trend(x, t);
            }
            for e in n.all_items("errBars").take(2) {
                self.errors(x, e);
            }
        }
        self.data_points(x, s, total == 1);
        *x += "</chart:series>";
    }

    fn data_points<'n>(&mut self, x: &mut String, s: &Series<'n>, single: bool) {
        let n = s.n;
        let mut count = self.table.last().map_or(0, |c| c.cells.len());
        if let (0, Data::Sheets(h)) = (count, self.data) {
            // Other programs do not write the values, which are in the cells.
            count = n.child("val").or(n.child("yVal")).and_then(formula).and_then(|f| address(f, h)).map_or(0, |r| super::read::cells_of(&r));
        }
        let count = count.min(MAX_ROWS);
        // Each slice has its colour, and so do the columns of a chart that varies them.
        let varied = s.kind.is_round() || single && s.kind == Kind::Bar && flag(s.group, "varyColors").unwrap_or(false);
        let labels = n.child("dLbls");
        let by_index = |n: Option<&'n Node>, k: &'static str| -> HashMap<usize, &'n Node> {
            n.into_iter().flat_map(|n| n.children.iter().filter(move |c| c.is(k))).filter_map(|p| Some((p.child("idx")?.num("val")?, p))).filter(|p| p.0 < count).take(5_000).collect()
        };
        let (looks, texts) = (by_index(Some(n), "dPt"), by_index(labels, "dLbl"));
        let mut own: Vec<usize> = looks.keys().chain(texts.keys()).copied().collect();
        if varied {
            own.extend(0..count.min(1_000));
        }
        own.light_sort();
        own.dedup();
        let (range, cells) = ooxml::chart::extras::label_cells(n, &mut self.texts);
        let said = extras::Said::new(n, cells, self.fields.clone());
        let mut next = 0;
        let skip = |x: &mut String, k: usize| {
            if k > 0 {
                let _ = write!(x, "<chart:data-point chart:repeated=\"{k}\"/>");
            }
        };
        for at in own {
            skip(x, at - next);
            next = at + 1;
            let p = looks.get(&at);
            let sp = p.and_then(|p| p.child("spPr"));
            let mut g = String::new();
            if s.kind.is_line() {
                g += &self.line(sp, None);
                if let Some((c, _)) = p.and_then(|p| p.path(&["marker", "spPr", "solidFill"])).and_then(|f| self.color(f)) {
                    let _ = write!(g, " draw:fill-color=\"{}\"", hex(c));
                }
            } else {
                // A series in one colour may give it to all its slices.
                let own = n.path(&["spPr", "solidFill"]).filter(|_| !s.kind.is_round() || !flag(s.group, "varyColors").unwrap_or(true));
                let default = (varied && own.is_none()).then(|| self.automatic(at));
                g += &self.fill(sp, default);
                g += &self.line(sp, None);
            }
            let mut c = String::new();
            if let Some(e) = p.and_then(|p| p.child("explosion")).and_then(|e| e.num::<u32>("val")) {
                let _ = write!(c, " chart:pie-offset=\"{}\"", e.min(400));
            }
            let mut text = String::new();
            let (mut code, mut unsaid) = (None, "");
            if let Some(l) = texts.get(&at) {
                let (a, f) = label(l, s.kind);
                c += &a;
                code = f;
                let own = l.child("txPr").or(labels.and_then(|l| l.child("txPr")));
                text = self.font(own, 10.);
                unsaid = unsaid_color(own, &text);
            }
            let own = texts.get(&at).and_then(|l| extras::data_label(l, at, range.as_deref(), &|b| said.of(b, at)));
            if g.is_empty() && c.is_empty() && own.is_none() {
                skip(x, 1);
                continue;
            }
            let style = self.st.name(&c, &g, &text, code.as_deref());
            let _ = match own {
                Some(l) => write!(x, "<chart:data-point chart:style-name=\"{style}\"{unsaid}>{l}</chart:data-point>"),
                None => write!(x, "<chart:data-point chart:style-name=\"{style}\"{unsaid}/>"),
            };
        }
        skip(x, count - next.min(count));
    }

    fn trend(&mut self, x: &mut String, t: &Node) {
        let Some(k) = val(t, "trendlineType").and_then(|k| to_left(TRENDS, k)) else { return };
        let mut p = format!(" chart:regression-type=\"{k}\"");
        if let Some(n) = t.child("name").map(|n| n.text.trim()).filter(|n| !n.is_empty()) {
            let _ = write!(p, " chart:regression-name=\"{}\"", escaped(n));
        }
        for (e, a) in [("order", "max-degree"), ("period", "period"), ("forward", "extrapolate-forward"), ("backward", "extrapolate-backward")] {
            if let Some(v) = finite(val(t, e)) {
                let _ = write!(p, " loext:regression-{a}=\"{}\"", number(v));
            }
        }
        if let Some(v) = finite(val(t, "intercept")) {
            let _ = write!(p, " loext:regression-force-intercept=\"true\" loext:regression-intercept-value=\"{}\"", number(v));
        }
        let line = self.line(t.child("spPr"), Some(0x59_5959));
        let style = self.st.name(&p, &line, "", None);
        let (eq, r2) = (flag(t, "dispEq").unwrap_or(false), flag(t, "dispRSqr").unwrap_or(false));
        let _ = write!(x, "<chart:regression-curve chart:style-name=\"{style}\">");
        if eq || r2 {
            let _ = write!(x, "<chart:equation chart:display-equation=\"{eq}\" chart:display-r-square=\"{r2}\"/>");
        }
        *x += "</chart:regression-curve>";
    }

    fn errors(&mut self, x: &mut String, e: &Node) {
        let v = finite(val(e, "val")).unwrap_or(1.);
        let mut p = match val(e, "errValType").unwrap_or("fixedVal") {
            "fixedVal" => format!(" chart:error-category=\"constant\" chart:error-lower-limit=\"{0}\" chart:error-upper-limit=\"{0}\"", number(v)),
            "percentage" => format!(" chart:error-category=\"percentage\" chart:error-percentage=\"{}\"", number(v)),
            // ODF has only one of them on each side.
            "stdDev" => format!(" chart:error-category=\"standard-deviation\"{}", if v == 1. { String::new() } else { format!(" ro:error-times=\"{}\"", number(v)) }),
            "stdErr" => " chart:error-category=\"standard-error\"".into(),
            _ => {
                let mut p = " chart:error-category=\"cell-range\"".to_string();
                for (k, side) in [("plus", "upper"), ("minus", "lower")] {
                    if let Some((r, _)) = e.child(k).and_then(|n| self.column(n, None)) {
                        let _ = write!(p, " chart:error-{side}-range=\"{}\"", escaped(&r));
                    }
                }
                p
            }
        };
        let bars = val(e, "errBarType").unwrap_or("both");
        let _ = write!(p, " chart:error-upper-indicator=\"{}\" chart:error-lower-indicator=\"{}\"", bars != "minus", bars != "plus");
        if flag(e, "noEndCap").unwrap_or(false) {
            p += " ro:error-caps=\"false\"";
        }
        let line = self.line(e.child("spPr"), Some(0x59_5959));
        let style = self.st.name(&p, &line, "", None);
        let _ = write!(x, "<chart:error-indicator chart:style-name=\"{style}\" chart:dimension=\"{}\"/>", if val(e, "errDir") == Some("x") { "x" } else { "y" });
    }

    // ---------- Data ----------

    fn local_table(&self, x: &mut String) {
        let cols = &self.table;
        let rows = cols.iter().map(|c| c.cells.len()).max().unwrap_or(0).min(MAX_ROWS).min(MAX_CELLS / cols.len().max(1));
        *x += "<table:table table:name=\"local-table\"><table:table-header-columns><table:table-column/></table:table-header-columns><table:table-columns>";
        if cols.len() > 1 {
            let _ = write!(x, "<table:table-column table:number-columns-repeated=\"{}\"/>", cols.len() - 1);
        }
        *x += "</table:table-columns><table:table-header-rows><table:table-row>";
        // Where each column comes from: that is how it is found when it is read back.
        let origin = |x: &mut String, r: &Option<String>| {
            if let (Data::Sheets(_), Some(r)) = (self.data, r) {
                let _ = write!(x, "<draw:g><svg:desc>{}</svg:desc></draw:g>", escaped(&addresses(r).join(" ")));
            }
        };
        for c in cols {
            let _ = write!(x, "<table:table-cell office:value-type=\"string\"><text:p>{}</text:p>", escaped(&c.title));
            origin(x, &c.title_range);
            *x += "</table:table-cell>";
        }
        *x += "</table:table-row></table:table-header-rows><table:table-rows>";
        let mut groups = vec![];
        for f in 0..rows {
            *x += "<table:table-row>";
            for (k, c) in cols.iter().enumerate() {
                match &c.cells {
                    Cells::Texts(v) if k == 0 && !self.levels.is_empty() => {
                        let _ = write!(x, "<table:table-cell office:value-type=\"string\">{}", extras::category(v.get(f).and_then(|t| t.as_deref()).unwrap_or(""), &self.levels, &mut groups, f));
                    }
                    Cells::Texts(v) => {
                        let t = v.get(f).and_then(|t| t.as_deref()).map(escaped);
                        // Without categories they are numbered.
                        let t = t.unwrap_or_else(|| if v.is_empty() { (f + 1).to_string() } else { String::new() });
                        let _ = write!(x, "<table:table-cell office:value-type=\"string\"><text:p>{t}</text:p>");
                    }
                    Cells::Numbers(v) => match v.get(f).copied().flatten() {
                        Some(v) => {
                            let _ = write!(x, "<table:table-cell office:value-type=\"float\" office:value=\"{0}\"><text:p>{0}</text:p>", number(v));
                        }
                        None => *x += "<table:table-cell office:value-type=\"float\" office:value=\"NaN\"><text:p>NaN</text:p>",
                    },
                }
                if f == 0 {
                    origin(x, &c.range);
                }
                *x += "</table:table-cell>";
            }
            *x += "</table:table-row>";
        }
        *x += "</table:table-rows></table:table>";
    }
}

/// Labels with the colour of the whole chart, which over a bar or a slice are seen in the one that is
/// read there: for LibreOffice it has to be written, and on the way back it is nobody's choice.
fn unsaid_color(own: Option<&Node>, text: &str) -> &'static str {
    if text.contains(" fo:color=") && own.is_none_or(|t| t.find("solidFill").is_none()) { " ro:unsaid=\"color\"" } else { "" }
}

/// Properties of the data labels, and their number format.
fn label(l: &Node, kind: Kind) -> (String, Option<String>) {
    let on = |k: &str| flag(l, k).unwrap_or(false) && !flag(l, "delete").unwrap_or(false);
    let number = match (on("showVal"), on("showPercent")) {
        (true, true) => "value-and-percentage",
        (true, false) => "value",
        (false, true) => "percentage",
        _ => "none",
    };
    let (category, series, symbol) = (on("showCatName"), on("showSerName"), on("showLegendKey"));
    let mut p = format!(" chart:data-label-number=\"{number}\" chart:data-label-text=\"{category}\" chart:data-label-symbol=\"{symbol}\" chart:data-label-series=\"{series}\"");
    if number == "none" && !category && !series {
        return (p, None);
    }
    let pos = match val(l, "dLblPos") {
        Some("ctr") => "center",
        Some("inEnd") => "inside",
        Some("inBase") => "near-origin",
        Some("outEnd") => "outside",
        Some("bestFit") => "avoid-overlap",
        Some("t") => "top",
        Some("b") => "bottom",
        Some("l") => "left",
        Some("r") => "right",
        _ => match kind {
            Kind::Line | Kind::Scatter | Kind::Bubble | Kind::Stock => "right",
            _ => "",
        },
    };
    if !pos.is_empty() {
        let _ = write!(p, " chart:label-position=\"{pos}\"");
    }
    let format = l.child("numFmt").filter(|f| !matches!(f.attr("sourceLinked"), Some("1" | "true"))).and_then(|f| f.attr("formatCode")).map(String::from);
    let _ = write!(p, " chart:link-data-style-to-source=\"{}\"", format.is_none());
    if let Some(s) = l.child("separator").map(|s| s.text.as_str()).filter(|s| !s.is_empty() && s.len() < 20) {
        let s = if s.contains('\n') { "<text:line-break/>".to_string() } else { escaped(s) };
        let _ = write!(p, "\0<chart:label-separator><text:p>{s}</text:p></chart:label-separator>");
    }
    (p, format)
}
