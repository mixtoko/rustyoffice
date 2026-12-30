//! ODF chart to DrawingML chart part.
use ooxml::light_sort::LightSort as _;
use super::*;
use crate::sheets::formulas::{addresses, read_ref_odf, Ref};
use crate::sheets::{color_hex, escaped, numbers, points};
use ooxml::chart::data;
use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;
use std::fmt::Write;

/// Colours of the series that do not say theirs, those of LibreOffice.
/// The number of the axis of the series.
const SERIES_AXIS: u32 = 500_009;
const PALETTE: [&str; 12] = ["004586", "FF420E", "FFD320", "579D1C", "7E0021", "83CAFF", "314004", "AECF00", "4B1F6F", "FF950E", "C5000B", "0084D1"];

/// Bytes of text of the workbook inside a chart.
const MAX_BOOK_TEXT: usize = 64 << 20;
/// Cells of a table that are read only for the names of the series, that are in the first ones.
const MAX_NAMES: usize = 5_000;

#[derive(Default, Clone)]
struct Cell {
    /// Of a category with several, from the outermost one. Hardly any has them.
    levels: Option<Rc<Vec<String>>>,
    /// Shared by the cells of a repeated row.
    text: Rc<str>,
    value: Option<f64>,
}
/// The `local-table`: the data of the chart, or the copy of it that a spreadsheet keeps.
#[derive(Default)]
struct Table {
    rows: Vec<Vec<Cell>>,
    /// Range of the sheet each column was copied from, and where it starts.
    origins: HashMap<String, (usize, usize)>,
    /// Cells that the file has, without those that only come from repeating them.
    said: usize,
}
impl Table {
    fn read(t: &Node, mut left: usize) -> Table {
        let mut r = Table::default();
        r.collect(t, &mut left);
        r
    }
    fn collect(&mut self, t: &Node, left: &mut usize) {
        for n in &t.children {
            match &*n.name {
                "table-header-rows" | "table-rows" | "table-row-group" => self.collect(n, left),
                "table-row" => {
                    let times = n.num::<usize>("number-rows-repeated").unwrap_or(1).max(1);
                    if self.rows.len() >= MAX_ROWS || *left == 0 {
                        return;
                    }
                    let row = self.row(n, left);
                    *left = left.saturating_sub(1);
                    // An empty row repeated to the end of the table adds nothing.
                    let blank = row.iter().all(|c| c.text.is_empty() && c.value.is_none());
                    for _ in 1..if blank && times > 1_000 { 1 } else { times } {
                        if self.rows.len() + 1 >= MAX_ROWS || *left == 0 {
                            break;
                        }
                        *left = left.saturating_sub(row.len() + 1);
                        self.rows.push(row.clone());
                    }
                    self.rows.push(row);
                }
                _ => {}
            }
        }
    }
    fn row(&mut self, n: &Node, left: &mut usize) -> Vec<Cell> {
        let mut v = vec![];
        for (value, text) in n.cells() {
            if v.len() >= MAX_COLS || *left == 0 {
                return v;
            }
            *left -= 1;
            self.said += 1;
            v.push(Cell { levels: None, text: first(text).into(), value: finite(Some(value)) });
        }
        for c in n.children.iter().filter(|c| c.is("table-cell") || c.is("covered-table-cell")) {
            if let Some(d) = c.find("desc") {
                self.origins.entry(key(&d.text)).or_insert((self.rows.len(), v.len()));
            }
            self.said += 1;
            let value = c.attr("value").and_then(|x| finite(Some(x)));
            let t = c.children.iter().filter(|p| p.is("p")).map(text).collect::<Vec<_>>().join("\n");
            let t: Rc<str> = t.into();
            let levels = Some(extras::cell_levels(c)).filter(|l| l.len() > 1).map(Rc::new);
            let times = c.num::<usize>("number-columns-repeated").unwrap_or(1).max(1);
            // Cells repeated to the end of the row, empty: they are not data.
            if times > 1_000 && value.is_none() && t.is_empty() {
                break;
            }
            for _ in 0..times {
                if v.len() >= MAX_COLS || *left == 0 {
                    return v;
                }
                *left -= 1;
                v.push(Cell { levels: levels.clone(), text: t.clone(), value });
            }
        }
        v
    }
    /// The points that its series can have. The categories go again in each series, with all their levels,
    /// but each series has a cell of its own for each one: with many more points, it is that rows are repeated.
    fn most_points(&self) -> usize {
        MAX_POINTS.min(MAX_REPEATED + 8 * self.said)
    }
    fn at(&self, p: (usize, usize)) -> Option<&Cell> {
        self.rows.get(p.0)?.get(p.1)
    }
    /// Cells of the table that hold a range: one of its own, or one of a sheet that was copied.
    fn cells(&self, range: &str) -> Vec<(usize, usize)> {
        // The charts of the pivot tables of LibreOffice call their ranges by what they are.
        if let Some(what) = range.strip_prefix("PT@") {
            let Some(&(f0, c)) = self.origins.get(&key(range)) else { return vec![] };
            let last = if what.starts_with("label") { f0 + 1 } else { self.rows.len() };
            return (f0..last).take(MAX_ROWS).map(|f| (f, c)).collect();
        }
        let list = addresses(range);
        let mut v = vec![];
        for a in list.iter().take(MAX_COLS) {
            let Ok(r) = read_ref_odf(a) else { continue };
            let size = |a: Option<(u32, bool)>, b: Option<(u32, bool)>| Some((a?.0.min(b?.0) as usize, a?.0.max(b?.0) as usize));
            let b = r.b.unwrap_or(r.a);
            let (Some(rows), Some(cols)) = (size(r.a.row, b.row), size(r.a.col, b.col)) else { continue };
            if is_own(&r) {
                for f in rows.0..=rows.1.min(self.rows.len().saturating_sub(1)) {
                    for c in cols.0..=cols.1.min(MAX_COLS) {
                        if v.len() < MAX_ROWS {
                            v.push((f, c));
                        }
                    }
                }
                continue;
            }
            if let Some(&(f0, c)) = self.origins.get(&key(a)) {
                let n = (rows.1 - rows.0 + 1).saturating_mul(cols.1 - cols.0 + 1);
                v.extend((f0..self.rows.len()).take(n.min(MAX_ROWS - v.len().min(MAX_ROWS))).map(|f| (f, c)));
            }
        }
        // Several ranges copied as a single column.
        if v.is_empty() && (2..=MAX_COLS).contains(&list.len()) && !self.origins.is_empty() {
            if let Some(&(f0, c)) = self.origins.get(&key(range)) {
                v.extend((f0..self.rows.len()).map(|f| (f, c)));
            }
        }
        v
    }
}

/// How many cells there are in some ranges.
pub(super) fn cells_of(range: &str) -> usize {
    let of = |r: Ref| {
        let b = r.b.unwrap_or(r.a);
        let side = |a: Option<(u32, bool)>, b: Option<(u32, bool)>| a.zip(b).map_or(usize::MAX, |(a, b)| a.0.abs_diff(b.0) as usize + 1);
        side(r.a.row, b.row).saturating_mul(side(r.a.col, b.col))
    };
    addresses(range).into_iter().filter_map(|a| read_ref_odf(a).ok()).fold(0, |n, r| n.saturating_add(of(r)))
}
fn is_own(r: &Ref) -> bool {
    r.sheet.as_deref() == Some("local-table")
}
/// A range written always the same way, to look it up.
fn key(range: &str) -> String {
    addresses(range).into_iter().map(|a| excel(a).unwrap_or_else(|| a.to_string())).collect::<Vec<_>>().join(",")
}
/// An ODF address as an absolute Excel reference.
fn excel(a: &str) -> Option<String> {
    let mut r = read_ref_odf(a).ok()?;
    let fixed = |p: &mut crate::sheets::formulas::Point| {
        p.col = p.col.map(|c| (c.0, true));
        p.row = p.row.map(|f| (f.0, true));
    };
    fixed(&mut r.a);
    if let Some(b) = &mut r.b {
        fixed(b);
    }
    if r.sheet2 == r.sheet {
        r.sheet2 = None;
    }
    if r.b == Some(r.a) && r.sheet2.is_none() {
        r.b = None;
    }
    Some(r.excel())
}

/// Text of a paragraph, with that of its spans.
pub(super) fn text(p: &Node) -> String {
    let mut o = p.text.clone();
    for h in &p.children {
        match &*h.name {
            "line-break" => o.push('\n'),
            "tab" => o.push(' '),
            "s" => o.extend(std::iter::repeat_n(' ', h.num::<usize>("c").unwrap_or(1).min(100))),
            "span" | "a" => o.push_str(&text(h)),
            _ => {}
        }
    }
    first(&o).into()
}
/// As much of a text as is read.
fn first(t: &str) -> &str {
    t.char_indices().nth(4_000).map_or(t, |(i, _)| &t[..i])
}

struct Series<'a> {
    kind: Kind,
    secondary: bool,
    n: &'a Node,
    /// Position in the chart.
    i: usize,
}

struct R<'a> {
    styles: HashMap<&'a str, &'a Node>,
    formats: HashMap<String, Node>,
    table: Table,
    data: Data<'a>,
    /// Properties of the plot area: what the series do not say.
    plot: Option<&'a Node>,
    points_left: usize,
    /// What the points of all the charts of the file may still take, and whether this one needs
    /// some that no longer fit.
    room: usize,
    short: bool,
    /// Bytes of texts, and places for the texts of the cells of labels.
    bytes_left: usize,
    cells_left: usize,
    vertical: bool,
    /// How many series are written, and those of them that the legend leaves out.
    written: usize,
    unlisted: Vec<usize>,
    /// How the categories are written, if they are dates.
    dated: Option<String>,
    /// The slices that go to a second pie or a bar, and the room between them.
    split: Option<(ooxml::chart::Split, u32)>,
    /// What the groups of a chart with volume have after their gap, and the body of its columns.
    solid: Option<(String, ooxml::chart::Body)>,
    /// Its series go one behind another.
    deep: bool,
}

/// The chart part of an ODF chart; `None` if it is not one, or of a kind that is not known.
#[cfg(test)]
pub(crate) fn to_ooxml(doc: &Node, data: Data) -> Option<Part> {
    within(doc, data, &mut super::MAX_ROOM.clone())
}
/// The same, with what its points may take: it is left in zero if they do not fit.
pub(super) fn within(doc: &Node, data: Data, room: &mut usize) -> Option<Part> {
    let ch = doc.path(&["body", "chart", "chart"])?;
    let mut p = as_it_is(doc, ch, data, room)?;
    if data == Data::Own {
        super::link::take(ch, &mut p);
    }
    Some(p)
}
fn as_it_is(doc: &Node, ch: &Node, data: Data, room: &mut usize) -> Option<Part> {
    if let Some(x) = ch.attr("ro:modern") {
        // It comes from outside, like anything else: only if it is one of those, and whole.
        let good = ooxml::chart::carry::clean(x.as_bytes()).and_then(|b| String::from_utf8(b).ok());
        let kind = good.as_deref().and_then(super::modern);
        match (good, kind) {
            (Some(xml), Some(_)) if data != Data::Own => return Some(Part { xml, ..Default::default() }),
            (Some(xml), Some(kind)) => {
                let theme = Default::default();
                let g = ooxml::chart::read(&Node::read_chart(xml.as_bytes()).ok()?, &theme);
                if let Ok((xml, book)) = ooxml::chart::carry::linked(xml.as_bytes(), &g, &theme, "rId1") {
                    let modern = String::from_utf8(xml).ok().map(|xml| Box::new(super::ModernPart { kind, xml, book }));
                    return Some(Part { xml: ooxml::chart::write::write(&g.plain(), None), book: None, modern, link: None });
                }
            }
            _ => {}
        }
    }
    let mut p = usual(doc, ch, data, room)?;
    if let Some(x) = ch.attr("ro:surface") {
        let mut g = ooxml::chart::read(&Node::read_chart(p.xml.as_bytes()).ok()?, &Default::default());
        if super::surface_heard(&mut g, x).is_some() {
            p.xml = ooxml::chart::write::write(&g, p.book.as_ref().map(|_| "rId1"));
        }
    }
    Some(match of_libreoffice(ch) {
        Some(k) => as_modern(&p, k, data).unwrap_or(p),
        None => p,
    })
}
/// Those of Office 2016 as LibreOffice saves them, since its version 26: the place in `preset`.
fn of_libreoffice(ch: &Node) -> Option<usize> {
    const THEIRS: [&str; 7] = ["Waterfall", "Funnel", "histogram", "ClusteredColumn", "BoxWhisker", "Treemap", "Sunburst"];
    let class = ch.attr("class")?;
    let class = class.strip_prefix("ooo:com.sun.star.chart").or_else(|| ch.attr("loext:class")?.strip_prefix("loext:"))?;
    THEIRS.iter().position(|t| class.contains(t)).map(|k| ooxml::chart::preset::COUNT + k)
}
/// The chart that its data make, as one of those.
fn as_modern(p: &Part, kind: usize, data: Data) -> Option<Part> {
    use ooxml::chart::{carry, modern, preset, write};
    let theme = Default::default();
    let mut g = ooxml::chart::read(&Node::read_chart(p.xml.as_bytes()).ok()?, &theme);
    // A Pareto chart comes with its line, that has nothing.
    for q in &mut g.groups {
        q.series.retain(|s| s.values.iter().any(Option::is_some));
    }
    g.groups.retain(|q| !q.series.is_empty());
    g.series().next()?;
    preset::set_kind(&mut g, kind);
    if let Some(modern::Modern::Histogram(_)) = g.modern {
        // Its values, that it gives as the categories too.
        for s in g.series_mut() {
            s.categories.clear();
            s.refs[1] = None;
        }
    }
    let xml = modern::write(&g);
    if data != Data::Own {
        return Some(Part { xml, ..Default::default() });
    }
    let (xml, book) = carry::linked(xml.as_bytes(), &g, &theme, "rId1").ok()?;
    let modern = Box::new(super::ModernPart { kind: g.modern.clone()?, xml: String::from_utf8(xml).ok()?, book });
    Some(Part { xml: write::write(&g.plain(), None), book: None, modern: Some(modern), link: None })
}
fn usual(doc: &Node, ch: &Node, data: Data, room: &mut usize) -> Option<Part> {
    let area = ch.child("plot-area")?;
    let table = ch.child("table").map(|t| Table::read(t, if *room == 0 { MAX_NAMES } else { MAX_CELLS })).unwrap_or_default();
    let mut r = R { styles: HashMap::new(), formats: HashMap::new(), points_left: table.most_points(), table, data, plot: None, room: *room, short: false, bytes_left: MAX_CHART_XML, cells_left: ooxml::chart::extras::MAX_TEXTS, vertical: false, written: 0, unlisted: vec![], dated: None, split: None, solid: None, deep: false };
    for group in ["styles", "automatic-styles"] {
        for s in doc.child(group).iter().flat_map(|x| &x.children) {
            let Some(n) = s.attr("style:name") else { continue };
            if s.is("style") {
                r.styles.insert(n, s);
            } else if s.name.ends_with("-style") && r.formats.len() < 2_000 {
                r.formats.insert(n.into(), s.clone());
            }
        }
    }
    r.plot = r.props(area, "chart-properties");
    r.vertical = r.on("vertical");
    let class = ch.attr("class").unwrap_or("bar");
    let base = kind(class).or_else(|| of_libreoffice(ch).map(|_| Kind::Bar))?;
    let mut series: Vec<Series> = vec![];
    for n in area.all_items("series").take(MAX_SERIES) {
        // LibreOffice calls the series of a ring circles.
        let own = n.attr("class").and_then(kind).filter(|_| !base.is_round() && base != Kind::Stock);
        let own = if base == Kind::Stock && n.attr("class").and_then(kind) == Some(Kind::Bar) { Some(Kind::Bar) } else { own };
        series.push(Series { kind: own.unwrap_or(base), secondary: n.attr("attached-axis") == Some("secondary-y"), n, i: series.len() });
    }
    // Numbers against numbers cannot share the axes with categories.
    if series.iter().any(|s| s.kind.is_xy() != base.is_xy() || s.kind.is_round() != base.is_round()) {
        for s in &mut series {
            if s.kind.is_xy() != base.is_xy() || s.kind.is_round() != base.is_round() {
                s.kind = base;
            }
        }
    }
    // A pivot chart, as LibreOffice marks it: the name of its pivot table.
    let pivot = ch.attr("data-pilot-source").filter(|n| !n.is_empty()).map(|n| format!("<c:pivotSource><c:name>{}</c:name><c:fmtId val=\"0\"/></c:pivotSource>", n.replace('&', "&amp;").replace('<', "&lt;"))).unwrap_or_default();
    let mut x = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<c:chartSpace xmlns:c=\"{NAMESPACE}\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><c:roundedCorners val=\"0\"/>{pivot}<c:chart>"
    );
    // The subtitle goes with the title: Office has a single one.
    let titles: Vec<&Node> = ["title", "subtitle"].iter().filter_map(|k| ch.child(k)).collect();
    let t = r.title(&titles);
    let _ = write!(x, "{t}<c:autoTitleDeleted val=\"{}\"/>", t.is_empty() as u8);
    // Those that have volume do not go with others.
    let one = |s: &Series| (s.kind, s.secondary) == (base, false);
    let three_d = r.on("three-dimensional") && matches!(base, Kind::Pie | Kind::Bar | Kind::Line | Kind::Area) && series.iter().all(one);
    let sub = ["pie", "bar"].into_iter().find(|k| base == Kind::Pie && !three_d && ch.attr(&format!("sub-{k}")) == Some("true"));
    r.split = sub.map(|k| {
        let told = ch.attr("ro:split").and_then(|s| ooxml::chart::Split::heard(s, k == "bar"));
        let n = ch.num::<usize>("split-position").unwrap_or(2).min(10_000);
        told.unwrap_or((ooxml::chart::Split { bar: k == "bar", apart: ooxml::chart::Apart::Last(n), ..Default::default() }, 100))
    });
    if three_d && base == Kind::Pie {
        // How high it is seen from is in the matrix that turns it: its fifth number is the sine.
        let sine = area.attr("transform").and_then(|t| t.split_once('(')?.1.split_whitespace().nth(4)?.parse::<f64>().ok()).filter(|s| (0.05..=1.).contains(s));
        let _ = write!(x, "<c:view3D><c:rotX val=\"{}\"/><c:rotY val=\"{}\"/><c:rAngAx val=\"0\"/></c:view3D>", sine.map_or(30., |s| s.asin().to_degrees().round()).max(10.), r.first_angle());
    } else if three_d {
        let (view, gap, body) = super::solid::read(area, r.plot);
        x += &view;
        if let Some(f) = area.child("floor").and_then(|f| r.props(f, "graphic-properties")) {
            let _ = write!(x, "<c:floor><c:thickness val=\"0\"/>{}</c:floor>", shape(Some(f), None));
        }
        r.solid = Some((gap, body));
    }
    x += "<c:plotArea><c:layout/>";
    // One group for each kind and axis, in the order they appear.
    let mut done: Vec<(Kind, bool)> = vec![];
    for s in &series {
        let k = (s.kind, s.secondary);
        if !done.contains(&k) {
            done.push(k);
        }
    }
    if done.is_empty() {
        done.push((base, false));
    }
    // The first group sets the main axes.
    done.light_sort_by_key(|k| k.1);
    let axes: Vec<&Node> = area.all_items("axis").take(8).collect();
    let categories = axes.iter().find_map(|a| a.child("categories")).and_then(|c| c.attr("cell-range-address").or(c.attr("ro:cells")));
    r.dated = axes.iter().find(|a| a.attr("dimension") == Some("x")).filter(|_| !base.is_xy()).and_then(|a| {
        let code = r.format(a);
        let kind = a.attr("axis-type");
        (kind == Some("date") || kind != Some("text") && ooxml::chart::dates::of_days(&code)).then_some(code)
    });
    // What a series does not say is as in the first that does.
    let mut common = area.all_items("series").find(|s| s.child("domain").is_some()).into_iter().flat_map(|s| s.all_items("domain")).filter_map(|d| d.attr("cell-range-address"));
    let common = [common.next(), common.next()];
    for (kind, secondary) in &done {
        let of: Vec<&Series> = series.iter().filter(|s| (s.kind, s.secondary) == (*kind, *secondary)).collect();
        r.group(&mut x, *kind, *secondary, &of, base, categories, common, &axes, three_d);
    }
    if r.room == 0 {
        *room = 0;
    }
    if r.short {
        return None;
    }
    if !base.is_round() {
        for secondary in [false, true] {
            if done.iter().any(|d| d.1 == secondary) {
                r.axes(&mut x, base, secondary, &axes);
            }
        }
        if r.deep {
            let _ = write!(x, "<c:serAx><c:axId val=\"{SERIES_AXIS}\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:majorTickMark val=\"out\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"500001\"/><c:crosses val=\"autoZero\"/></c:serAx>");
        }
    }
    let before_look = x.len();
    if let Some(w) = area.child("wall").and_then(|w| r.props(w, "graphic-properties")).or_else(|| r.props(area, "graphic-properties")).filter(|_| !base.is_round()) {
        // LibreOffice says nothing of the line of a wall when it has none.
        x += &with_line(Some(w), None, if w.attr("stroke").is_some() { outline(Some(w), None) } else { "<a:ln><a:noFill/></a:ln>".into() });
    }
    if let Some(t) = ch.child("data-table").filter(|_| !base.is_round()) {
        let p = r.props(t, "chart-properties");
        let on = |k: &str| (p.and_then(|p| p.attr(k)) != Some("false")) as u8;
        // It goes after the axes and before the look of the area.
        let own = format!("<c:dTable><c:showHorzBorder val=\"{}\"/><c:showVertBorder val=\"{}\"/><c:showOutline val=\"{}\"/><c:showKeys val=\"{}\"/>{}</c:dTable>", on("show-horizontal-border"), on("show-vertical-border"), on("show-outline"), on("show-keys"), r.font(t, "txPr", None));
        x.insert_str(before_look, &own);
    }
    x += "</c:plotArea>";
    if let Some(l) = ch.child("legend") {
        let pos = match l.attr("legend-position").unwrap_or("end") {
            "start" | "left" => "l",
            "top" | "top-start" => "t",
            "bottom" | "bottom-start" | "bottom-end" => "b",
            "top-end" => "tr",
            _ => "r",
        };
        let gone: String = r.unlisted.iter().map(|i| format!("<c:legendEntry><c:idx val=\"{i}\"/><c:delete val=\"1\"/></c:legendEntry>")).collect();
        // Without saying anything about its outline, a legend has a thin one.
        let g = r.props(l, "graphic-properties");
        let mut looks = shape(g, None);
        if g.is_some_and(|g| g.attr("stroke").is_none() && g.attr("stroke-color").is_none()) {
            let line = "<a:ln><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill></a:ln>";
            looks = if looks.is_empty() { format!("<c:spPr>{line}</c:spPr>") } else { looks.replace("</c:spPr>", &format!("{line}</c:spPr>")) };
        }
        let _ = write!(x, "<c:legend><c:legendPos val=\"{pos}\"/>{gone}<c:overlay val=\"0\"/>{looks}{}</c:legend>", r.font(l, "txPr", None));
    }
    let hidden = r.plot.and_then(|p| p.attr("include-hidden-cells")) != Some("false");
    let blanks = r.plot.and_then(|p| p.attr("treat-empty-cells")).and_then(|v| to_right(BLANKS, v)).unwrap_or("gap");
    let _ = write!(x, "<c:plotVisOnly val=\"{}\"/><c:dispBlanksAs val=\"{blanks}\"/></c:chart>", !hidden as u8);
    x += &match r.props(ch, "graphic-properties") {
        g if g.is_none_or(|g| g.attr("fill").is_none()) => shape(g, Some("FFFFFF")),
        g => shape(g, None),
    };
    x += &r.usual_font(ch);
    // The texts of repeated cells are there many times.
    let long: usize = r.table.rows.iter().flatten().map(|c| c.text.len()).sum();
    let book = (r.data == Data::Own && !r.table.rows.is_empty() && long <= MAX_BOOK_TEXT).then(|| {
        let value = |c: &Cell| match c.value {
            Some(v) => data::Value::Number(v),
            None if c.text.is_empty() => data::Value::Blank,
            None => data::Value::Text(c.text.to_string()),
        };
        data::book(&r.table.rows.iter().map(|f| f.iter().map(value).collect()).collect::<Vec<_>>()).ok()
    });
    let book = book.flatten();
    if book.is_some() {
        x += "<c:externalData r:id=\"rId1\"><c:autoUpdate val=\"0\"/></c:externalData>";
    }
    x += "</c:chartSpace>";
    Some(Part { xml: x, book, modern: None, link: None })
}

fn kind(class: &str) -> Option<Kind> {
    Some(match class.rsplit(':').next()? {
        "bar" => Kind::Bar,
        "line" => Kind::Line,
        "area" => Kind::Area,
        "circle" => Kind::Pie,
        "ring" => Kind::Ring,
        "scatter" => Kind::Scatter,
        "bubble" => Kind::Bubble,
        "radar" => Kind::Radar,
        "filled-radar" => Kind::FilledRadar,
        "stock" => Kind::Stock,
        _ => return None,
    })
}

/// Fill and outline from `style:graphic-properties`. `fill`: the colour if none is given.
fn shape(g: Option<&Node>, fill: Option<&str>) -> String {
    with_line(g, fill, outline(g, None))
}
fn with_line(g: Option<&Node>, fill: Option<&str>, line: String) -> String {
    let a = |k: &str| g.and_then(|g| g.attr(k));
    let color = a("fill-color").and_then(color_hex).or(fill.map(String::from));
    let mut o = String::new();
    match (a("fill"), color) {
        (Some("none"), _) => o += "<a:noFill/>",
        (_, Some(c)) => o += &solid(&c, a("opacity")),
        _ => {}
    }
    o += &line;
    if o.is_empty() { o } else { format!("<c:spPr>{o}</c:spPr>") }
}
fn solid(c: &str, opacity: Option<&str>) -> String {
    let alpha = opacity.and_then(|v| v.trim().trim_end_matches('%').parse::<f64>().ok()).filter(|v| (0. ..100.).contains(v));
    match alpha {
        Some(v) => format!("<a:solidFill><a:srgbClr val=\"{c}\"><a:alpha val=\"{}\"/></a:srgbClr></a:solidFill>", (v * 1000.).round() as i64),
        None => format!("<a:solidFill><a:srgbClr val=\"{c}\"/></a:solidFill>"),
    }
}
/// `a:ln`; `color`: that of a line that must be seen even if its style says nothing.
fn outline(g: Option<&Node>, color: Option<&str>) -> String {
    let a = |k: &str| g.and_then(|g| g.attr(k));
    if a("stroke") == Some("none") {
        return "<a:ln><a:noFill/></a:ln>".into();
    }
    let Some(c) = a("stroke-color").and_then(color_hex).or(color.map(String::from)) else { return String::new() };
    let w = a("stroke-width").and_then(points).filter(|w| (0. ..200.).contains(w));
    let w = w.filter(|w| *w > 0.).map(|w| format!(" w=\"{}\"", (w * 12_700.).round() as i64)).unwrap_or_default();
    let dash = if a("stroke") == Some("dash") { "<a:prstDash val=\"dash\"/>" } else { "" };
    format!("<a:ln{w}>{}{dash}<a:round/></a:ln>", solid(&c, a("stroke-opacity")))
}

impl<'a> R<'a> {
    fn style(&self, n: &Node) -> Option<&'a Node> {
        self.styles.get(n.attr("chart:style-name").or(n.attr("style-name"))?).copied()
    }
    fn props(&self, n: &Node, which: &str) -> Option<&'a Node> {
        self.style(n)?.child(which)
    }
    fn on(&self, k: &str) -> bool {
        self.plot.and_then(|p| p.attr(k)) == Some("true")
    }
    /// A property of a series, or that of the plot area.
    fn prop(&self, n: &Node, k: &str) -> Option<&'a str> {
        self.props(n, "chart-properties").and_then(|p| p.attr(k)).or_else(|| self.plot.and_then(|p| p.attr(k)))
    }
    fn format(&self, n: &Node) -> String {
        self.style(n).and_then(|s| s.attr("data-style-name")).and_then(|d| numbers::code(d, &self.formats)).unwrap_or_else(|| "General".into())
    }

    /// `a:rPr`-like attributes and children of a text style, and the rotation of the text.
    fn run(&self, n: &Node, tag: &str) -> String {
        self.run_of(&[n], tag)
    }
    /// That of the last of some nodes, one inside the other, that says each property.
    fn run_of(&self, v: &[&Node], tag: &str) -> String {
        let v: Vec<&Node> = v.iter().rev().filter_map(|n| self.props(n, "text-properties")).collect();
        let a = |k: &str| v.iter().find_map(|t| t.attr(k));
        let mut o = format!("<a:{tag}");
        let unsaid = v.iter().find(|t| t.attr("fo:font-size").is_some()).is_some_and(|t| t.attr("ro:font-size") == Some("auto"));
        if let Some(s) = a("fo:font-size").or(a("font-size")).filter(|s| !unsaid && !s.ends_with('%')).and_then(points).filter(|s| (1. ..=400.).contains(s)) {
            let _ = write!(o, " sz=\"{}\"", (s * 100.).round() as i64);
        }
        if let Some(b) = a("font-weight") {
            let _ = write!(o, " b=\"{}\"", (b == "bold" || b.parse::<u32>().is_ok_and(|n| n >= 600)) as u8);
        }
        if let Some(i) = a("font-style") {
            let _ = write!(o, " i=\"{}\"", (i != "normal") as u8);
        }
        o.push('>');
        if let Some(c) = a("fo:color").or(a("color")).and_then(color_hex) {
            o += &solid(&c, None);
        }
        if let Some(f) = a("fo:font-family").map(|f| f.trim_matches(['\'', '"'])).filter(|f| !f.is_empty()) {
            let _ = write!(o, "<a:latin typeface=\"{}\"/>", escaped(ooxml::theme::font_name(f)));
        }
        let _ = write!(o, "</a:{tag}>");
        o
    }
    fn rotation(&self, n: &Node) -> Option<i64> {
        let g = self.props(n, "chart-properties")?.attr("rotation-angle")?.trim().parse::<f64>().ok().filter(|g| g.is_finite())?;
        // Counterclockwise from 0 to 360 on one side, clockwise from -90 to 90 on the other.
        let g = g.rem_euclid(360.);
        let g = if g > 180. { g - 360. } else { g };
        (g.abs() > 0.5 && g.abs() <= 90.).then_some((-g * 60_000.) as i64)
    }
    /// Text properties of an element without text of its own.
    fn font(&self, n: &Node, tag: &str, rotation: Option<i64>) -> String {
        let run = self.run(n, "defRPr");
        if run == "<a:defRPr></a:defRPr>" && rotation.is_none() {
            return String::new();
        }
        let rot = rotation.map(|r| format!(" rot=\"{r}\" vert=\"horz\"")).unwrap_or_default();
        format!("<c:{tag}><a:bodyPr{rot}/><a:lstStyle/><a:p><a:pPr>{run}</a:pPr><a:endParaRPr lang=\"en-US\"/></a:p></c:{tag}>")
    }
    /// That of all the texts that do not say theirs, which in LibreOffice are black.
    fn usual_font(&self, ch: &Node) -> String {
        let mut run = self.run(ch, "defRPr");
        let unsaid = |k: &str| ch.attr("ro:unsaid").is_some_and(|u| u.split(' ').any(|x| x == k));
        if !run.contains("<a:latin") && !unsaid("font") {
            run = run.replace("</a:defRPr>", "<a:latin typeface=\"Liberation Sans\"/></a:defRPr>");
        }
        if !run.contains("<a:solidFill>") && !unsaid("color") {
            run = run.replacen('>', &format!(">{}", solid("000000", None)), 1);
        }
        if run == "<a:defRPr></a:defRPr>" {
            return String::new();
        }
        format!("<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr>{run}</a:pPr><a:endParaRPr lang=\"en-US\"/></a:p></c:txPr>")
    }
    fn title(&self, v: &[&Node]) -> String {
        let mut p = String::new();
        for t in v {
            let mut left = 20;
            for q in t.all_items("p") {
                // The format of its first piece, which says more than the one of the title.
                let own: Vec<&Node> = [*t].into_iter().chain(q.child("span")).collect();
                // Office makes bold the titles that do not say it.
                // Nor do they have there the size of LibreOffice, 13 points.
                let auto = own.iter().any(|n| self.props(n, "text-properties").is_some_and(|t| t.attr("ro:font-size") == Some("auto")));
                let run = |tag: &str| {
                    let mut r = self.run_of(&own, tag);
                    for (k, usual) in [(" b=\"", " b=\"0\""), (" sz=\"", " sz=\"1300\"")] {
                        if !r.contains(k) && !(auto && k.starts_with(" sz")) {
                            r.insert_str("<a:".len() + tag.len(), usual);
                        }
                    }
                    r
                };
                for l in text(q).lines().filter(|l| !l.trim().is_empty()).take(left) {
                    left -= 1;
                    let _ = write!(p, "<a:p><a:pPr>{}</a:pPr><a:r>{}<a:t>{}</a:t></a:r></a:p>", run("defRPr"), run("rPr"), escaped(l));
                }
            }
        }
        let Some(first) = v.first().filter(|_| !p.is_empty()) else { return String::new() };
        let rot = self.rotation(first).map(|r| format!(" rot=\"{r}\" vert=\"horz\"")).unwrap_or_default();
        format!("<c:title><c:tx><c:rich><a:bodyPr{rot}/><a:lstStyle/>{p}</c:rich></c:tx><c:overlay val=\"0\"/>{}</c:title>", shape(self.props(first, "graphic-properties").filter(|g| g.attr("fill-color").is_some() || g.attr("stroke-color").is_some()), None))
    }

    // ---------- Data ----------

    /// The reference of a range as Office writes it, if it has one.
    fn address(&self, range: &str, cells: &[(usize, usize)]) -> Option<String> {
        if let Data::Sheets(_) = self.data {
            let v: Vec<String> = addresses(range).into_iter().map(|a| read_ref_odf(a).ok().filter(|r| !is_own(r)).and_then(|_| excel(a))).collect::<Option<_>>()?;
            return match v.len() {
                0 => None,
                1 => v.into_iter().next(),
                _ => Some(format!("({})", v.join(","))),
            };
        }
        // In the embedded workbook the table goes as it is, from A1.
        let (a, b) = (*cells.first()?, *cells.last()?);
        let whole = (b.0 - a.0 + 1).checked_mul(b.1.checked_sub(a.1)? + 1)? == cells.len();
        let at = |p: (usize, usize)| format!("${}${}", crate::sheets::col_letters(p.1 as u32), p.0 + 1);
        whole.then(|| if a == b { format!("{}!{}", data::SHEET, at(a)) } else { format!("{}!{}:{}", data::SHEET, at(a), at(b)) })
    }
    /// Whether the points of a range still fit. If they do not, they are read from its cells `f`.
    fn fits(&mut self, range: &str, f: Option<&str>) -> bool {
        if self.room > 0 {
            return true;
        }
        self.short |= f.is_none() || self.data == Data::Own || cells_of(range) > super::MAX_DRAWN;
        false
    }
    fn strings(&mut self, tag: &str, range: &str) -> String {
        let mut cells = self.table.cells(range);
        let f = self.address(range, &cells);
        // The names are always there: they are few.
        if tag != "tx" && !cells.is_empty() && !self.fits(range, f.as_deref()) {
            cells.clear();
        }
        if tag == "cat" && cells.iter().any(|p| self.table.at(*p).is_some_and(|c| c.levels.is_some())) {
            let v: Vec<&[String]> = cells.iter().map(|p| self.table.at(*p).and_then(|c| c.levels.as_deref()).map_or(&[][..], |v| v)).collect();
            if let Some(l) = extras::levels_part(&v, f.as_deref().unwrap_or(""), (&mut self.points_left, &mut self.bytes_left)) {
                self.room = self.room.saturating_sub(l.len());
                return format!("<c:cat>{l}</c:cat>");
            }
        }
        let mut o = format!("<c:ptCount val=\"{}\"/>", cells.len());
        for (i, p) in cells.iter().enumerate() {
            let Some(c) = self.table.at(*p) else { continue };
            let t: Cow<str> = match c.value {
                Some(v) if c.text.is_empty() => number(v).into(),
                _ => (&*c.text).into(),
            };
            if t.is_empty() || self.points_left == 0 || t.len() > self.bytes_left {
                continue;
            }
            self.points_left -= 1;
            self.bytes_left -= t.len();
            let _ = write!(o, "<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", escaped(&t));
        }
        self.room = self.room.saturating_sub(o.len());
        match f {
            Some(f) => format!("<c:{tag}><c:strRef><c:f>{}</c:f><c:strCache>{o}</c:strCache></c:strRef></c:{tag}>", escaped(&f)),
            None if tag == "tx" => {
                let t: Vec<&str> = cells.iter().filter_map(|p| self.table.at(*p)).map(|c| &*c.text).filter(|t| !t.is_empty()).collect();
                if t.is_empty() { String::new() } else { format!("<c:tx><c:v>{}</c:v></c:tx>", escaped(&t.join(" "))) }
            }
            None if cells.is_empty() => String::new(),
            None => format!("<c:{tag}><c:strLit>{o}</c:strLit></c:{tag}>"),
        }
    }
    /// From the horizontal and counterclockwise on one side, from noon and clockwise on the other.
    fn first_angle(&self) -> i64 {
        let a = self.plot.and_then(|p| p.num::<f64>("angle-offset")).filter(|a| a.is_finite()).unwrap_or(90.);
        (90. - a).rem_euclid(360.).round() as i64 % 360
    }
    /// As numbers, if they are dates.
    fn categories(&mut self, range: &str) -> String {
        if let Some(code) = &self.dated {
            let cells = self.table.cells(range);
            let mut all = cells.iter().filter_map(|p| self.table.at(*p)).filter(|c| c.value.is_some() || !c.text.is_empty() && &*c.text != "NaN").peekable();
            if all.peek().is_some() && all.all(|c| c.value.is_some() && c.levels.is_none()) {
                let code = escaped(code);
                return self.numbers("cat", range).replacen(">General<", &format!(">{code}<"), 1);
            }
        }
        self.strings("cat", range)
    }
    fn numbers(&mut self, tag: &str, range: &str) -> String {
        let mut cells = self.table.cells(range);
        let f = self.address(range, &cells);
        if !cells.is_empty() && !self.fits(range, f.as_deref()) {
            cells.clear();
        }
        let mut o = format!("<c:formatCode>General</c:formatCode><c:ptCount val=\"{}\"/>", cells.len());
        for (i, p) in cells.iter().enumerate() {
            let Some(v) = self.table.at(*p).and_then(|c| c.value) else { continue };
            if self.points_left == 0 {
                break;
            }
            self.points_left -= 1;
            // As `number` does, but straight there.
            let _ = write!(o, "<c:pt idx=\"{i}\"><c:v>{v}</c:v></c:pt>");
        }
        self.room = self.room.saturating_sub(o.len());
        match f {
            Some(f) => format!("<c:{tag}><c:numRef><c:f>{}</c:f><c:numCache>{o}</c:numCache></c:numRef></c:{tag}>", escaped(&f)),
            None => format!("<c:{tag}><c:numLit>{o}</c:numLit></c:{tag}>"),
        }
    }

    // ---------- Series ----------

    #[allow(clippy::too_many_arguments)]
    fn group(&mut self, x: &mut String, kind: Kind, secondary: bool, of: &[&Series], base: Kind, categories: Option<&str>, common: [Option<&str>; 2], axes: &[&'a Node], three_d: bool) {
        // LibreOffice leaves series without values behind those of a stock chart.
        let with: Vec<&Series> = of.iter().copied().filter(|s| kind != Kind::Stock || s.n.attr("values-cell-range-address").is_some_and(|v| !v.trim().is_empty())).collect();
        let of = if with.is_empty() { of } else { &with[..] };
        // Stacking is that of the columns when there are also lines.
        let stacks = matches!(kind, Kind::Bar | Kind::Area) || kind == Kind::Line && base == Kind::Line;
        let grouping = match (self.on("percentage"), self.on("stacked")) {
            (true, _) if stacks => "percentStacked",
            (_, true) if stacks => "stacked",
            _ if kind == Kind::Bar && !(three_d && self.on("deep")) => "clustered",
            _ => "standard",
        };
        let tag = match kind {
            Kind::Bar if three_d => "bar3DChart",
            Kind::Bar => "barChart",
            Kind::Line if three_d => "line3DChart",
            Kind::Line => "lineChart",
            Kind::Area if three_d => "area3DChart",
            Kind::Area => "areaChart",
            Kind::Pie if three_d => "pie3DChart",
            Kind::Pie if self.split.is_some() => "ofPieChart",
            Kind::Pie => "pieChart",
            Kind::Ring => "doughnutChart",
            Kind::Scatter => "scatterChart",
            Kind::Bubble => "bubbleChart",
            Kind::Radar | Kind::FilledRadar => "radarChart",
            Kind::Stock if (3..=4).contains(&of.len()) => "stockChart",
            Kind::Stock => "lineChart",
        };
        let _ = write!(x, "<c:{tag}>");
        match tag {
            "barChart" | "bar3DChart" => {
                let _ = write!(x, "<c:barDir val=\"{}\"/><c:grouping val=\"{grouping}\"/>", if self.vertical { "bar" } else { "col" });
            }
            "lineChart" | "line3DChart" | "areaChart" | "area3DChart" => {
                let _ = write!(x, "<c:grouping val=\"{grouping}\"/>");
            }
            "scatterChart" => *x += if self.smooth() { "<c:scatterStyle val=\"smoothMarker\"/>" } else { "<c:scatterStyle val=\"lineMarker\"/>" },
            "radarChart" => *x += if kind == Kind::FilledRadar { "<c:radarStyle val=\"filled\"/>" } else { "<c:radarStyle val=\"marker\"/>" },
            _ => {}
        }
        if let Some((s, _)) = self.split.as_ref().filter(|_| tag == "ofPieChart") {
            let _ = write!(x, "<c:ofPieType val=\"{}\"/>", if s.bar { "bar" } else { "pie" });
        }
        if tag != "stockChart" {
            let _ = write!(x, "<c:varyColors val=\"{}\"/>", kind.is_round() as u8);
        }
        // ODF: open, low, high, close. Office: open, high, low, close.
        let order: &[usize] = match (tag, of.len()) {
            ("stockChart", 4) => &[0, 2, 1, 3],
            ("stockChart", _) => &[1, 0, 2],
            _ => &[],
        };
        for k in 0..of.len() {
            let s = of[order.get(k).copied().unwrap_or(k)];
            self.series(x, s, kind, grouping, categories, common);
        }
        let axis_props = |r: &Self| axes.iter().find(|a| a.attr("name") == Some(if secondary { "secondary-y" } else { "primary-y" })).and_then(|a| r.props(a, "chart-properties"));
        match tag {
            "barChart" | "bar3DChart" => {
                let p = axis_props(self);
                let v = |k: &str| p.and_then(|p| p.num::<i64>(k));
                let _ = write!(x, "<c:gapWidth val=\"{}\"/>", v("gap-width").unwrap_or(100).clamp(0, 500));
                if tag == "barChart" {
                    let _ = write!(x, "<c:overlap val=\"{}\"/>", if grouping == "clustered" { v("overlap").unwrap_or(0).clamp(-100, 100) } else { 100 });
                } else {
                    let (gap, body) = self.solid.clone().unwrap_or_default();
                    let _ = write!(x, "{gap}<c:shape val=\"{}\"/>", body.name());
                }
            }
            "line3DChart" | "area3DChart" => *x += &self.solid.as_ref().map(|s| s.0.clone()).unwrap_or_default(),
            "lineChart" => {
                if kind == Kind::Line {
                    *x += &extras::between_part(self.plot, true);
                }
                *x += "<c:marker val=\"1\"/>";
            }
            "bubbleChart" => *x += &extras::bubbles_part(self.plot),
            "areaChart" => *x += &extras::between_part(self.plot, false),
            "stockChart" => {
                *x += "<c:hiLowLines/>";
                if self.on("japanese-candle-stick") {
                    *x += "<c:upDownBars><c:gapWidth val=\"100\"/></c:upDownBars>";
                }
            }
            "ofPieChart" => {
                if let Some((s, gap)) = &self.split {
                    *x += &s.part(*gap);
                }
            }
            "pieChart" | "doughnutChart" => {
                let _ = write!(x, "<c:firstSliceAng val=\"{}\"/>", self.first_angle());
                if kind == Kind::Ring {
                    let hole = self.plot.and_then(|p| p.num::<u32>("hole-size")).filter(|h| (1..=90).contains(h)).unwrap_or(50);
                    let _ = write!(x, "<c:holeSize val=\"{hole}\"/>");
                }
            }
            _ => {}
        }
        if !kind.is_round() {
            let k = 2 * secondary as u32;
            let _ = write!(x, "<c:axId val=\"{}\"/><c:axId val=\"{}\"/>", 500_001 + k, 500_002 + k);
            if three_d {
                // The axis of the series, if each one goes behind another.
                let _ = write!(x, "<c:axId val=\"{}\"/>", if grouping == "standard" { SERIES_AXIS } else { 0 });
                self.deep = grouping == "standard";
            }
        }
        // Office only turns clockwise. ODF too, but as an option.
        // Rings go from the inside out here, and either way there.
        let reversed = |d: &str| axes.iter().find(|a| a.attr("dimension") == Some(d)).and_then(|a| self.props(a, "chart-properties")).and_then(|p| p.attr("reverse-direction")) == Some("true");
        let turn = match kind {
            Kind::Radar | Kind::FilledRadar => !reversed("x"),
            k => k.is_round() && !reversed("y"),
        };
        let inwards = kind == Kind::Ring && reversed("x");
        let step = extras::step(self.plot).filter(|_| matches!(kind, Kind::Line | Kind::Scatter));
        if turn || inwards || step.is_some() {
            let _ = write!(x, "<c:extLst><c:ext uri=\"{URI}\"><ro:chart xmlns:ro=\"{URI}\"");
            for (k, _) in [("counterclockwise", turn), ("inwards", inwards)].iter().filter(|m| m.1) {
                let _ = write!(x, " {k}=\"1\"");
            }
            if let Some(s) = step {
                let _ = write!(x, " step=\"{s}\"");
            }
            *x += "/></c:ext></c:extLst>";
        }
        let _ = write!(x, "</c:{tag}>");
    }
    fn smooth(&self) -> bool {
        self.plot.and_then(|p| p.attr("interpolation")).is_some_and(|i| i != "none" && !i.starts_with("step"))
    }

    fn series(&mut self, x: &mut String, s: &Series, kind: Kind, grouping: &str, categories: Option<&str>, common: [Option<&str>; 2]) {
        let n = s.n;
        if n.attr("hide-legend") == Some("true") && !kind.is_round() {
            self.unlisted.push(self.written);
        }
        self.written += 1;
        let _ = write!(x, "<c:ser><c:idx val=\"{0}\"/><c:order val=\"{0}\"/>", s.i);
        if let Some(l) = n.attr("label-cell-address") {
            *x += &self.strings("tx", l);
        } else if let Some(l) = n.attr("label-string") {
            let _ = write!(x, "<c:tx><c:v>{}</c:v></c:tx>", escaped(l));
        }
        let g = self.props(n, "graphic-properties");
        let palette = PALETTE[s.i % PALETTE.len()];
        if kind == Kind::Line && self.solid.is_some() {
            // A ribbon: its line is what is seen of it.
            let c = g.and_then(|g| ["stroke-color", "fill-color"].iter().find_map(|k| g.attr(k).and_then(color_hex))).unwrap_or_else(|| palette.into());
            let _ = write!(x, "<c:spPr>{}</c:spPr>", solid(&c, None));
        } else if kind.is_line() {
            let fallback = g.and_then(|g| g.attr("fill-color")).and_then(color_hex).unwrap_or_else(|| palette.into());
            // Of those of a stock chart there is no line, unless they say so.
            if kind == Kind::Stock && g.is_none_or(|g| g.attr("stroke").is_none()) {
                *x += "<c:spPr><a:ln><a:noFill/></a:ln></c:spPr>";
            } else {
                let _ = write!(x, "<c:spPr>{}</c:spPr>", outline(g, Some(&fallback)));
            }
            *x += &self.marker(n, s.i, g, &fallback);
        } else {
            *x += &shape(g, Some(palette));
        }
        if matches!(kind, Kind::Bar | Kind::Bubble) {
            *x += "<c:invertIfNegative val=\"0\"/>";
        }
        let offset = |p: Option<&Node>| p.and_then(|p| p.num::<u32>("pie-offset")).filter(|o| *o > 0).map(|o| o.min(400));
        if kind.is_round() {
            if let Some(o) = offset(self.props(n, "chart-properties")) {
                let _ = write!(x, "<c:explosion val=\"{o}\"/>");
            }
        }
        // Points with something of their own.
        let mut i = 0usize;
        let (mut points, mut labels, mut count) = (String::new(), String::new(), 0);
        let mut cells: Option<(String, Vec<String>)> = None;
        let mut all_cells = true;
        for p in n.all_items("data-point") {
            let times = p.num::<usize>("repeated").unwrap_or(1).max(1);
            let own = self.style(p);
            let by_hand = extras::label(p).filter(|_| i < MAX_POINTS && count < 5_000);
            let written = by_hand.is_some();
            if let Some(l) = by_hand {
                count += 1;
                let whole = l.bits == [ooxml::chart::Bit::Cell];
                all_cells &= whole;
                let has = self.props(p, "chart-properties").is_some_and(|c| c.attr("data-label-number").is_some());
                let mut body = self.label(if has { p } else { n }, kind, grouping);
                // A text of its own is only shown if something is.
                if !["showVal", "showCatName", "showSerName", "showPercent"].iter().any(|k| body.contains(&format!("<c:{k} val=\"1\"/>"))) && !whole {
                    body = body.replace("<c:showVal val=\"0\"/>", "<c:showVal val=\"1\"/>");
                }
                let ext = if l.bits.contains(&ooxml::chart::Bit::Cell) { ooxml::chart::extras::cells_ext(true) } else { String::new() };
                let _ = write!(labels, "<c:dLbl><c:idx val=\"{i}\"/>{}{body}{ext}</c:dLbl>", extras::label_part(&l, i));
                if let Some(r) = l.cells {
                    let f = if r.contains('!') { Some(r) } else { excel(&r) };
                    let v = &mut cells.get_or_insert((f.unwrap_or_default(), vec![])).1;
                    if let Some(left) = self.cells_left.checked_sub((i + 1).saturating_sub(v.len())) {
                        self.cells_left = left;
                        v.resize((i + 1).max(v.len()), String::new());
                        v[i] = l.text;
                    }
                }
            }
            for k in 0..times {
                let (Some(st), true) = (own, count < 5_000) else { break };
                let at = i.saturating_add(k);
                if at >= MAX_POINTS {
                    break;
                }
                count += 1;
                let (g, c) = (st.child("graphic-properties"), st.child("chart-properties"));
                let looks = if kind.is_line() {
                    let l = outline(g, None);
                    let l = if l.is_empty() { l } else { format!("<c:spPr>{l}</c:spPr>") };
                    match g.and_then(|g| g.attr("fill-color")).and_then(color_hex) {
                        Some(f) => format!("<c:marker><c:spPr>{0}<a:ln>{0}</a:ln></c:spPr></c:marker><c:bubble3D val=\"0\"/>{l}", solid(&f, None)),
                        None => l,
                    }
                } else {
                    shape(g, None)
                };
                let explosion = offset(c).filter(|_| kind.is_round()).map(|o| format!("<c:explosion val=\"{o}\"/>")).unwrap_or_default();
                if !looks.is_empty() || !explosion.is_empty() {
                    let _ = match kind {
                        k if k.is_line() => write!(points, "<c:dPt><c:idx val=\"{at}\"/>{looks}</c:dPt>"),
                        k if k.is_round() => write!(points, "<c:dPt><c:idx val=\"{at}\"/><c:bubble3D val=\"0\"/>{explosion}{looks}</c:dPt>"),
                        _ => write!(points, "<c:dPt><c:idx val=\"{at}\"/><c:invertIfNegative val=\"0\"/><c:bubble3D val=\"0\"/>{looks}</c:dPt>"),
                    };
                }
                // What was written by hand is of the first one only.
                if !(written && k == 0) && c.is_some_and(|c| c.attr("data-label-number").is_some()) {
                    let _ = write!(labels, "<c:dLbl><c:idx val=\"{at}\"/>{}</c:dLbl>", self.label(p, kind, grouping));
                }
            }
            i = i.saturating_add(times);
        }
        *x += &points;
        let shown = self.label_flags(n);
        if !labels.is_empty() || shown.contains(&true) {
            let ext = if cells.is_some() && all_cells && !shown.contains(&true) { ooxml::chart::extras::cells_ext(false) } else { String::new() };
            let _ = write!(x, "<c:dLbls>{labels}{}{ext}</c:dLbls>", self.label(n, kind, grouping));
        }
        if !kind.is_round() && !matches!(kind, Kind::Radar | Kind::FilledRadar) {
            for c in n.all_items("regression-curve").take(8) {
                self.trend(x, c);
            }
            for e in n.all_items("error-indicator").take(2) {
                self.errors(x, e, kind);
            }
        }
        let values = n.attr("values-cell-range-address").unwrap_or("");
        if kind.is_xy() {
            let mut d = n.all_items("domain").filter_map(|d| d.attr("cell-range-address"));
            let (a, b) = (d.next(), d.next());
            let (a, b) = if kind == Kind::Bubble { (a.or(common[0]), b.or(common[1])) } else { (a, b) };
            let (xs, ys, size) = match (kind, a, b) {
                // Values are the size; the first domain, Y.
                (Kind::Bubble, Some(y), Some(xs)) => (Some(xs), y, Some(values)),
                (Kind::Bubble, Some(y), None) => (None, y, Some(values)),
                (_, a, _) => (a.or(common[0]), values, None),
            };
            // Without numbers for them, the points go in order: with their categories, if there are.
            match (xs, categories) {
                (Some(v), _) => *x += &self.numbers("xVal", v),
                (None, Some(c)) => *x += &self.strings("xVal", c),
                _ => {}
            }
            *x += &self.numbers("yVal", ys);
            if let Some(v) = size {
                // Sizes that are in no cell are said as those of the other axis: only if it is still so.
                match n.attr("ro:sizes").filter(|_| v == ys) {
                    Some(own) => {
                        let own: Vec<Option<f64>> = own.split(' ').take(1_000.min(self.points_left)).map(|v| v.parse().ok().filter(|v: &f64| v.is_finite())).collect();
                        self.points_left -= own.len();
                        let _ = write!(x, "<c:bubbleSize><c:numLit><c:formatCode>General</c:formatCode><c:ptCount val=\"{}\"/>", own.len());
                        for (i, v) in own.iter().enumerate().filter_map(|(i, v)| Some((i, (*v)?))) {
                            let _ = write!(x, "<c:pt idx=\"{i}\"><c:v>{v}</c:v></c:pt>");
                        }
                        *x += "</c:numLit></c:bubbleSize>";
                    }
                    None => *x += &self.numbers("bubbleSize", v),
                }
                *x += "<c:bubble3D val=\"0\"/>";
            }
        } else {
            if let Some(c) = categories {
                *x += &self.categories(c);
            }
            *x += &self.numbers("val", values);
        }
        if let Some(b) = self.solid.as_ref().filter(|_| kind == Kind::Bar).and_then(|s| Some((s.1, self.props(n, "chart-properties")?.attr("solid-type").and_then(super::solid::body)?))).filter(|(all, own)| super::solid::type_of(*all) != super::solid::type_of(*own)) {
            let _ = write!(x, "<c:shape val=\"{}\"/>", b.1.name());
        }
        if matches!(kind, Kind::Line | Kind::Scatter | Kind::Stock) && self.solid.is_none() {
            let _ = write!(x, "<c:smooth val=\"{}\"/>", self.smooth() as u8);
        }
        // LibreOffice says it in the style of the series, and its look, if it has one, apart.
        let no_mean = Node::default();
        let said = self.props(n, "chart-properties").and_then(|p| p.attr("mean-value"));
        let mean = n.child("mean-value").filter(|_| said != Some("false")).or((said == Some("true")).then_some(&no_mean));
        let mean = mean.filter(|_| !kind.is_round() && !matches!(kind, Kind::Radar | Kind::FilledRadar)).map(|m| {
            let color = self.props(m, "graphic-properties").and_then(|g| g.attr("stroke-color")).and_then(color_hex).and_then(|c| u32::from_str_radix(&c, 16).ok());
            (m.attr("ro:name").map(String::from), color)
        });
        *x += &extras::series_part(cells, mean);
        *x += "</c:ser>";
    }

    fn marker(&self, n: &Node, i: usize, g: Option<&Node>, color: &str) -> String {
        let symbol = match self.prop(n, "symbol-type").unwrap_or("none") {
            "none" => return "<c:marker><c:symbol val=\"none\"/></c:marker>".into(),
            "named-symbol" => self.prop(n, "symbol-name").and_then(|s| to_right(SYMBOLS, s)).unwrap_or("square"),
            // A picture, which LibreOffice also says of lines without marks.
            "image" => return "<c:marker><c:symbol val=\"none\"/></c:marker>".into(),
            // Automatic: each series its own.
            _ => SYMBOLS[i % 8].1,
        };
        let size = self.prop(n, "symbol-width").and_then(points).filter(|s| (1. ..=100.).contains(s)).map(|s| format!("<c:size val=\"{}\"/>", (s.round() as i64).clamp(2, 72))).unwrap_or_default();
        let fill = g.and_then(|g| g.attr("fill-color")).and_then(color_hex).unwrap_or_else(|| color.into());
        format!("<c:marker><c:symbol val=\"{symbol}\"/>{size}<c:spPr>{0}<a:ln>{0}</a:ln></c:spPr></c:marker>", solid(&fill, None))
    }

    /// Value, category, series name, percentage and key.
    fn label_flags(&self, n: &Node) -> [bool; 5] {
        let num = self.prop(n, "data-label-number").unwrap_or("none");
        let on = |k: &str| self.prop(n, k) == Some("true");
        [matches!(num, "value" | "value-and-percentage"), on("data-label-text"), on("data-label-series"), matches!(num, "percentage" | "value-and-percentage"), on("data-label-symbol")]
    }
    fn label(&self, n: &Node, kind: Kind, grouping: &str) -> String {
        let [value, category, series, percent, legend_key] = self.label_flags(n);
        let at = self.prop(n, "label-position").unwrap_or("");
        // Office rejects a place that the kind of chart does not have.
        let pos = match kind {
            Kind::Bar => match at {
                "center" => "ctr",
                "inside" => "inEnd",
                "near-origin" => "inBase",
                "top" | "outside" if grouping == "clustered" => "outEnd",
                _ => "",
            },
            Kind::Pie => match at {
                "outside" => "outEnd",
                "inside" => "inEnd",
                "center" => "ctr",
                "avoid-overlap" => "bestFit",
                _ => "",
            },
            Kind::Line | Kind::Scatter | Kind::Bubble | Kind::Stock => match at {
                "bottom" => "b",
                "left" => "l",
                "right" => "r",
                "center" => "ctr",
                // Where LibreOffice puts them if nothing says it.
                _ => "t",
            },
            _ => "",
        };
        let pos = if pos.is_empty() || self.solid.is_some() { String::new() } else { format!("<c:dLblPos val=\"{pos}\"/>") };
        let of_percent = || {
            let own = self.style(n)?.attr("percentage-data-style-name").and_then(|d| numbers::code(d, &self.formats));
            // As RustyOffice wrote it before.
            own.or_else(|| Some(self.format(n)).filter(|c| c.contains('%')))
        };
        let code = match (value, percent) {
            (_, false) => self.format(n),
            (false, true) => of_percent().unwrap_or_else(|| "General".into()),
            (true, true) => of_percent().unwrap_or_else(|| self.format(n)),
        };
        let code = if code == "General" { String::new() } else { format!("<c:numFmt formatCode=\"{}\" sourceLinked=\"0\"/>", escaped(&code)) };
        let sep = self.props(n, "chart-properties").and_then(|p| p.child("label-separator")).map(|s| s.children.iter().map(text).collect::<Vec<_>>().join("\n")).filter(|s| !s.is_empty() && s.len() < 20);
        let sep = sep.map(|s| format!("<c:separator>{}</c:separator>", escaped(&s))).unwrap_or_default();
        let mut font = self.font(n, "txPr", None);
        if n.attr("ro:unsaid") == Some("color") {
            if let (Some(a), Some(z)) = (font.find("<a:solidFill>"), font.find("</a:solidFill>")) {
                font.replace_range(a..z + "</a:solidFill>".len(), "");
            }
        }
        format!(
            "{code}{font}{pos}<c:showLegendKey val=\"{}\"/><c:showVal val=\"{}\"/><c:showCatName val=\"{}\"/><c:showSerName val=\"{}\"/><c:showPercent val=\"{}\"/><c:showBubbleSize val=\"0\"/>{sep}",
            legend_key as u8,
            value as u8,
            category as u8,
            series as u8,
            percent as u8
        )
    }

    fn trend(&self, x: &mut String, c: &Node) {
        let p = self.props(c, "chart-properties");
        let a = |k: &str| p.and_then(|p| p.attr(k));
        let Some(t) = a("regression-type").and_then(|t| to_right(TRENDS, t)) else { return };
        *x += "<c:trendline>";
        if let Some(n) = a("regression-curve-name").or(a("regression-name")).filter(|n| !n.is_empty()) {
            let _ = write!(x, "<c:name>{}</c:name>", escaped(n));
        }
        let l = outline(self.props(c, "graphic-properties"), Some("595959"));
        let _ = write!(x, "<c:spPr>{l}</c:spPr><c:trendlineType val=\"{t}\"/>");
        let num = |k: &str| finite(a(k));
        if t == "poly" {
            let _ = write!(x, "<c:order val=\"{}\"/>", num("regression-max-degree").unwrap_or(2.).clamp(2., 6.) as u32);
        }
        if t == "movingAvg" {
            let _ = write!(x, "<c:period val=\"{}\"/>", num("regression-period").unwrap_or(2.).clamp(2., 255.) as u32);
        }
        for (k, e) in [("regression-extrapolate-forward", "forward"), ("regression-extrapolate-backward", "backward")] {
            if let Some(v) = num(k).filter(|v| *v > 0.) {
                let _ = write!(x, "<c:{e} val=\"{}\"/>", number(v));
            }
        }
        if a("regression-force-intercept") == Some("true") {
            let _ = write!(x, "<c:intercept val=\"{}\"/>", number(num("regression-intercept-value").unwrap_or(0.)));
        }
        let eq = c.child("equation");
        let on = |k: &str| eq.and_then(|e| e.attr(k)) == Some("true");
        let _ = write!(x, "<c:dispRSqr val=\"{}\"/><c:dispEq val=\"{}\"/></c:trendline>", on("display-r-square") as u8, on("display-equation") as u8);
    }

    fn errors(&mut self, x: &mut String, e: &Node, kind: Kind) {
        let p = self.props(e, "chart-properties");
        let a = |k: &str| p.and_then(|p| p.attr(k));
        let (up, down) = (a("error-upper-indicator") == Some("true"), a("error-lower-indicator") == Some("true"));
        let num = |k: &str| finite(a(k));
        let (t, v) = match a("error-category") {
            Some("constant") => ("fixedVal", num("error-upper-limit").or(num("error-lower-limit"))),
            Some("percentage") => ("percentage", num("error-percentage")),
            Some("standard-deviation") => ("stdDev", Some(num("ro:error-times").filter(|v| *v > 0.).unwrap_or(1.))),
            Some("standard-error") => ("stdErr", None),
            Some("cell-range") => ("cust", None),
            _ => return,
        };
        let bars = match (up, down) {
            (true, false) => "plus",
            (false, true) => "minus",
            (true, true) => "both",
            _ => return,
        };
        let dir = if e.attr("dimension") == Some("x") { "x" } else { "y" };
        if dir == "x" && !kind.is_xy() {
            return;
        }
        *x += "<c:errBars>";
        if kind.is_xy() {
            let _ = write!(x, "<c:errDir val=\"{dir}\"/>");
        }
        let _ = write!(x, "<c:errBarType val=\"{bars}\"/><c:errValType val=\"{t}\"/><c:noEndCap val=\"{}\"/>", (a("ro:error-caps") == Some("false")) as u8);
        if t == "cust" {
            for (k, side) in [("error-upper-range", "plus"), ("error-lower-range", "minus")] {
                if let Some(r) = a(k) {
                    *x += &self.numbers(side, r);
                }
            }
        }
        if let Some(v) = v {
            let _ = write!(x, "<c:val val=\"{}\"/>", number(v));
        }
        let _ = write!(x, "<c:spPr>{}</c:spPr></c:errBars>", outline(self.props(e, "graphic-properties"), Some("595959")));
    }

    // ---------- Axes ----------

    fn axes(&self, x: &mut String, base: Kind, secondary: bool, axes: &[&'a Node]) {
        let find = |d: &str| axes.iter().filter(|a| a.attr("dimension") == Some(d)).find(|a| a.attr("name").is_some_and(|n| n.starts_with("secondary")) == secondary).copied();
        // ODF has one axis of categories for all: the second one of Office counts as it does.
        let main = axes.iter().find(|a| a.attr("dimension") == Some("x")).copied();
        let k = 2 * secondary as u32;
        let (ix, iy) = (500_001 + k, 500_002 + k);
        let sideways = self.vertical && !base.is_xy();
        let places = match (sideways, secondary) {
            (false, false) => ("b", "l"),
            (false, true) => ("t", "r"),
            (true, false) => ("l", "b"),
            (true, true) => ("r", "t"),
        };
        let tag = if base.is_xy() {
            "valAx"
        } else if find("x").or(main).is_some_and(|a| a.attr("axis-type") == Some("date")) && !matches!(base, Kind::Radar | Kind::FilledRadar) {
            "dateAx"
        } else {
            "catAx"
        };
        // Lines and areas of LibreOffice begin on the axis unless it says that its marks go between
        // the categories.
        let origin = axes.iter().find(|a| a.attr("dimension") == Some("x")).and_then(|a| self.props(a, "chart-properties")).and_then(|p| finite(p.attr("major-origin")));
        let between = match base {
            _ if base.is_xy() => false,
            Kind::Area => origin == Some(0.5),
            Kind::Line => origin.map_or(secondary, |o| o == 0.5),
            _ => true,
        };
        let from = x.len();
        self.axis(x, tag, (ix, iy), places.0, find("x"), base, secondary, between);
        if let (None, Some(main), "dateAx") = (find("x"), main, tag) {
            // From the same day to the same one, too.
            let ends = self.props(main, "chart-properties").map(|p| ["maximum", "minimum"].map(|k| finite(p.attr(k))));
            let ends = ends.filter(|e| !matches!(e, [Some(b), Some(a)] if a >= b)).unwrap_or_default();
            let said: String = ["max", "min"].iter().zip(ends).filter_map(|(k, v)| Some(format!("<c:{k} val=\"{}\"/>", number(v?)))).collect();
            let unit = main.child("date-scale").and_then(|d| d.attr("base-time-unit")).and_then(ooxml::chart::Span::named);
            let unit = unit.map(|u| format!("<c:baseTimeUnit val=\"{}\"/>", u.name())).unwrap_or_default();
            for (end, more) in [(format!("</c:{tag}>"), unit), ("</c:scaling>".into(), said)] {
                if let Some(i) = x[from..].find(&end) {
                    x.insert_str(from + i, &more);
                }
            }
        }
        self.axis(x, "valAx", (iy, ix), places.1, find("y"), base, secondary, between);
    }

    #[allow(clippy::too_many_arguments)]
    fn axis(&self, x: &mut String, tag: &str, (id, other): (u32, u32), place: &str, n: Option<&'a Node>, base: Kind, secondary: bool, between: bool) {
        let p = n.and_then(|n| self.props(n, "chart-properties"));
        let a = |k: &str| p.and_then(|p| p.attr(k));
        let num = |k: &str| finite(a(k));
        let is = |k: &str| a(k) == Some("true");
        let _ = write!(x, "<c:{tag}><c:axId val=\"{id}\"/><c:scaling>");
        let values = tag == "valAx";
        let log = values && is("logarithmic");
        if log {
            let _ = write!(x, "<c:logBase val=\"{}\"/>", extras::of_axis(p, "logBase").unwrap_or("10"));
        }
        // In a net the reversed axis is only the direction it turns.
        let reversed = is("reverse-direction") && !matches!(base, Kind::Radar | Kind::FilledRadar);
        let _ = write!(x, "<c:orientation val=\"{}\"/>", if reversed { "maxMin" } else { "minMax" });
        let (min, max) = (num("minimum"), num("maximum"));
        let ordered = !matches!((min, max), (Some(a), Some(b)) if a >= b);
        for (k, v) in [("max", max), ("min", min)] {
            if let Some(v) = v.filter(|v| (values || tag == "dateAx") && ordered && (!log || *v > 0.)) {
                let _ = write!(x, "<c:{k} val=\"{}\"/>", number(v));
            }
        }
        // LibreOffice hides also the texts of an axis that is not visible.
        let gone = n.is_none() || a("visible") == Some("false");
        let _ = write!(x, "</c:scaling><c:delete val=\"{}\"/><c:axPos val=\"{place}\"/>", gone as u8);
        for (class, e) in [("major", "majorGridlines"), ("minor", "minorGridlines")] {
            let Some(g) = n.and_then(|n| n.all_items("grid").find(|g| g.attr("class").unwrap_or("major") == class)) else { continue };
            let _ = write!(x, "<c:{e}><c:spPr>{}</c:spPr></c:{e}>", outline(self.props(g, "graphic-properties"), Some("B3B3B3")));
        }
        if let Some(t) = n.and_then(|n| n.child("title")) {
            *x += &self.title(&[t]);
        }
        let code = n.map_or("General".into(), |n| self.format(n));
        let _ = write!(x, "<c:numFmt formatCode=\"{}\" sourceLinked=\"{}\"/>", escaped(&code), a("link-data-style-to-source").map_or(code == "General", |l| l == "true") as u8);
        for (e, inner, outer, usual) in [("majorTickMark", "tick-marks-major-inner", "tick-marks-major-outer", "out"), ("minorTickMark", "tick-marks-minor-inner", "tick-marks-minor-outer", "none")] {
            let v = match (a(inner), a(outer)) {
                (None, None) => usual,
                (i, o) => match (i == Some("true"), o == Some("true")) {
                    (true, true) => "cross",
                    (true, false) => "in",
                    (false, true) => "out",
                    _ => "none",
                },
            };
            let _ = write!(x, "<c:{e} val=\"{v}\"/>");
        }
        let labels = match (a("display-label"), a("axis-label-position")) {
            (Some("false"), _) => "none",
            (_, Some("outside-start" | "outside-minimum")) => "low",
            (_, Some("outside-end" | "outside-maximum")) => "high",
            _ => "nextTo",
        };
        let g = n.and_then(|n| self.props(n, "graphic-properties"));
        let line = outline(g, None);
        let _ = write!(x, "<c:tickLblPos val=\"{labels}\"/>");
        if !line.is_empty() {
            let _ = write!(x, "<c:spPr>{line}</c:spPr>");
        }
        if let Some(n) = n {
            *x += &self.font(n, "txPr", self.rotation(n));
        }
        let _ = write!(x, "<c:crossAx val=\"{other}\"/>");
        match (a("axis-position"), secondary && values) {
            (Some("end"), _) | (None, true) => *x += "<c:crosses val=\"max\"/>",
            (Some("start"), _) => *x += "<c:crosses val=\"min\"/>",
            (v, _) => match finite(v).filter(|v| *v != 0.) {
                Some(v) => {
                    let _ = write!(x, "<c:crossesAt val=\"{}\"/>", number(v));
                }
                None => *x += "<c:crosses val=\"autoZero\"/>",
            },
        }
        if values {
            let _ = write!(x, "<c:crossBetween val=\"{}\"/>", if between { "between" } else { "midCat" });
            if let Some(step) = num("interval-major").filter(|v| *v > 0.) {
                let _ = write!(x, "<c:majorUnit val=\"{}\"/>", number(step));
                if let Some(d) = num("interval-minor-divisor").filter(|d| *d >= 1.) {
                    let _ = write!(x, "<c:minorUnit val=\"{}\"/>", number(step / d));
                }
            }
            *x += &extras::units_part(p);
        } else if tag == "catAx" {
            let _ = write!(x, "<c:auto val=\"{}\"/>", (n.and_then(|n| n.attr("axis-type")) != Some("text")) as u8);
            for k in ["lblAlgn", "lblOffset", "tickLblSkip", "tickMarkSkip", "noMultiLvlLbl"] {
                if let Some(v) = extras::of_axis(p, k) {
                    let _ = write!(x, "<c:{k} val=\"{v}\"/>");
                }
            }
        } else {
            let _ = write!(x, "<c:auto val=\"1\"/><c:lblOffset val=\"{}\"/>", extras::of_axis(p, "lblOffset").unwrap_or("100"));
            if let Some(d) = n.and_then(|n| n.child("date-scale")) {
                let unit = |k: &str| d.attr(k).and_then(ooxml::chart::Span::named).map(|u| u.name());
                if let Some(u) = unit("base-time-unit") {
                    let _ = write!(x, "<c:baseTimeUnit val=\"{u}\"/>");
                }
                for (k, unit, n) in [("major", unit("major-interval-unit"), "major-interval-value"), ("minor", unit("minor-interval-unit"), "minor-interval-value")] {
                    if let Some(v) = finite(d.attr(n)).filter(|v| *v > 0.) {
                        let _ = write!(x, "<c:{k}Unit val=\"{}\"/><c:{k}TimeUnit val=\"{}\"/>", number(v), unit.unwrap_or("days"));
                    }
                }
            }
        }
        let _ = write!(x, "</c:{tag}>");
    }
}
