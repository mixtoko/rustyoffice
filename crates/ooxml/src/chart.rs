//! Reading DrawingML charts from the data stored in the file.
use crate::light_sort::LightSort as _;
use crate::format::Format;
use crate::theme::{tint, Color, Theme};
use crate::xml::Node;

pub mod book;
pub mod carry;
pub mod data;
pub mod dates;
pub mod edit;
pub mod extras;
pub mod font;
pub mod link;
pub mod looks;
pub mod modern;
pub mod parts;
pub mod preset;
pub mod solid;
pub mod split;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod kinds_tests;
#[cfg(test)]
mod solid_tests;
#[cfg(test)]
mod modern_tests;
pub mod write;
pub use dates::{How, Span, Time};
pub use extras::{Bit, DataTable, Step, Units};
pub use font::Font;
pub use modern::Modern;
pub use solid::{Body, Solid};
pub use split::{Apart, Split};

const MAX_POINTS: usize = 100_000;
/// Values of all the series of a chart together, and how many series.
const MAX_ALL: usize = 400_000;
pub const MAX_SERIES: usize = 256;
/// Trend lines of one series.
const MAX_TRENDS: usize = 8;

/// Whether a chart part names colours of the theme.
pub fn names_theme(part: &[u8]) -> bool {
    memchr::memmem::find(part, b"schemeClr").is_some()
}
/// Mark of what only ODF has: `uri` of an extension of the chart part.
pub const ODF_URI: &str = "urn:rustyoffice:odf";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Bars { horizontal: bool },
    Lines,
    Area,
    /// Pie or, with `stub`, ring.
    Circular { stub: bool },
    Dispersion,
    Bubbles,
    Radar { filled: bool },
    /// Three series (high, low, close) or four (open, high, low, close).
    Stock,
    /// A sheet over the points of the categories and the series, coloured by its height.
    /// With `wire`, only its lines.
    Surface { wire: bool },
}
impl Kind {
    /// With numbers on both axes.
    pub fn is_xy(self) -> bool {
        matches!(self, Kind::Dispersion | Kind::Bubbles)
    }
    pub fn is_round(self) -> bool {
        matches!(self, Kind::Circular { .. })
    }
    /// Drawn with a line, so the colour of the series is that of the line.
    pub fn is_line(self) -> bool {
        matches!(self, Kind::Lines | Kind::Dispersion | Kind::Radar { filled: false } | Kind::Stock)
    }
    /// Whose series can be stacked.
    pub fn stacks(self) -> bool {
        matches!(self, Kind::Bars { .. } | Kind::Lines | Kind::Area)
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Grouping {
    No,
    Yes,
    Pct,
}
/// Where a data label goes; not every kind of chart has them all.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LabelPos {
    Center,
    InsideEnd,
    InsideBase,
    Outside,
    Top,
    Bottom,
    Left,
    Right,
    /// Wherever it fits best.
    Best,
}
/// What the labels of the points say.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Labels {
    pub value: bool,
    pub percent: bool,
    pub category: bool,
    pub series: bool,
    /// The colour of the legend, beside the text.
    pub key: bool,
    /// The text of the cell of each point: see `Series::label_cells`.
    pub cells: bool,
    /// Written by hand, instead of all that.
    pub text: Vec<Bit>,
    pub pos: Option<LabelPos>,
    pub format: Option<String>,
    pub separator: Option<String>,
    pub font: Font,
}
impl Labels {
    pub fn any(&self) -> bool {
        self.value || self.percent || self.category || self.series || self.cells || !self.text.is_empty()
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Symbol {
    None,
    #[default]
    Auto,
    Circle,
    Square,
    Diamond,
    Triangle,
    X,
    Star,
    Plus,
    Dash,
    Dot,
}
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Marker {
    pub symbol: Symbol,
    /// In points.
    pub size: Option<f32>,
    pub color: Option<Color>,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TrendKind {
    Linear,
    Log,
    Exp,
    Power,
    /// Degree, from 2 to 6.
    Poly(u8),
    /// Period.
    Moving(u32),
    /// The mean of the values, that only ODF has.
    Mean,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Trend {
    pub kind: TrendKind,
    pub name: Option<String>,
    /// Units (or categories) the line goes on for, after and before the data.
    pub forward: f64,
    pub backward: f64,
    pub intercept: Option<f64>,
    pub equation: bool,
    pub r2: bool,
    pub color: Option<Color>,
}
impl Trend {
    pub fn new(kind: TrendKind) -> Trend {
        Trend { kind, name: None, forward: 0., backward: 0., intercept: None, equation: false, r2: false, color: None }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum ErrorSize {
    Fixed(f64),
    Percent(f64),
    /// That many standard deviations.
    Deviation(f64),
    StandardError,
    /// Each point its own, up and down.
    Custom(Vec<Option<f64>>, Vec<Option<f64>>),
}
#[derive(Debug, Clone, PartialEq)]
pub struct ErrorBars {
    /// Along the horizontal axis (only with numbers on both).
    pub horizontal: bool,
    pub plus: bool,
    pub minus: bool,
    /// With a small line at the end.
    pub cap: bool,
    pub size: ErrorSize,
    pub color: Option<Color>,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Series {
    pub name: String,
    pub color: Option<Color>,
    /// Its bars, area or slices have no fill: what is under it is seen. And only those points.
    pub hollow: bool,
    pub hollow_points: Vec<usize>,
    /// The body of its columns, if it is not that of the others.
    pub body: Option<Body>,
    /// The line around its bars, if it has one.
    pub edge: Option<Color>,
    /// In the order of the points: see `point_color`.
    pub point_colors: Vec<(usize, Color)>,
    pub categories: Vec<String>,
    /// The levels over the categories (the year of some months), from the nearest: what covers
    /// several of them is only in the first one.
    pub levels: Vec<Vec<String>>,
    /// Its categories, if they are dates: serial numbers, and how they are written.
    pub dates: Vec<Option<f64>>,
    pub date_format: String,
    pub xs: Vec<f64>,
    pub values: Vec<Option<f64>>,
    /// Size of each bubble.
    pub sizes: Vec<f64>,
    pub labels: Labels,
    /// Points with labels of their own, or without any (`None`).
    pub point_labels: Vec<(usize, Option<Labels>)>,
    pub line: bool,
    /// Width of the line, in points.
    pub width: Option<f32>,
    pub dashed: bool,
    pub smooth: bool,
    /// `None`: whatever the kind of chart does.
    pub marker: Option<Marker>,
    /// How far the slices are pulled out, as a percentage of the radius; all of them, and some.
    pub explosion: u32,
    pub point_explosion: Vec<(usize, u32)>,
    pub trends: Vec<Trend>,
    pub errors: Vec<ErrorBars>,
    /// Cells the name, categories and values come from.
    pub refs: [Option<String>; 3],
    pub size_ref: Option<String>,
    /// Texts of some cells for the labels, and where they are.
    pub label_cells: Vec<String>,
    pub label_ref: Option<String>,
    /// It is not in the legend.
    pub unlisted: bool,
    /// Which series of the file this one is, counting all of them, to keep what it had.
    pub origin: Option<usize>,
}
impl Series {
    /// The colour of its own of a point. There may be thousands of them, asked for one by one.
    pub fn point_color(&self, i: usize) -> Option<Color> {
        let k = self.point_colors.partition_point(|p| p.0 < i);
        self.point_colors.get(k).filter(|p| p.0 == i).map(|p| p.1)
    }
    /// Whether what is under a point is seen.
    pub fn is_hollow(&self, i: usize) -> bool {
        self.hollow_points.binary_search(&i).is_ok() || self.hollow && self.point_color(i).is_none()
    }
    /// Gives a colour to those points that have none.
    pub fn color_points(&mut self, mut points: Vec<usize>, color: impl Fn(usize) -> Color) {
        points.retain(|k| self.point_color(*k).is_none());
        self.point_colors.extend(points.into_iter().map(|k| (k, color(k))));
        self.point_colors.light_sort_by_key(|p| p.0);
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub kind: Kind,
    pub grouping: Grouping,
    pub series: Vec<Series>,
    /// Measured on the second value axis.
    pub secondary: bool,
    /// Space between categories and how much the bars of one overlap, as a percentage of a bar.
    pub gap: u32,
    pub overlap: i32,
    /// Degrees from noon, clockwise, where the first slice starts.
    pub angle: f32,
    /// Slices (or the points of a net) turn to the left.
    pub counterclockwise: bool,
    /// The first ring is the outer one.
    pub inwards: bool,
    /// Hole of a ring, as a percentage.
    pub hole: u32,
    /// The pie has a second one, or a bar, with some of its slices.
    pub split: Option<Split>,
    /// The colours chosen for the bands of a surface, by their place from the lowest one.
    pub bands: Vec<(usize, Color)>,
    /// With volume: columns, lines and areas.
    pub solid: Option<Solid>,
    /// The pie is a cake, or the surface or the box is seen, from that many degrees over the table.
    pub tilt: Option<f32>,
    /// Lines with marks unless a series says otherwise.
    pub markers: bool,
    /// Each point of a single series in its own colour.
    pub vary: bool,
    /// Bodies from the first series to the last one: from open to close in stock.
    pub candles: bool,
    /// Lines from the highest point of each category to the axis, and to the lowest one.
    pub drops: bool,
    pub spans: bool,
    pub step: Step,
    /// Where each column ends, to join it with the next one.
    pub links: Vec<f64>,
}
impl Default for Group {
    fn default() -> Self {
        Group { kind: Kind::Bars { horizontal: false }, grouping: Grouping::No, series: vec![], secondary: false, gap: 150, overlap: 0, angle: 0., counterclockwise: false, inwards: false, hole: 50, split: None, bands: vec![], solid: None, tilt: None, markers: false, vary: false, candles: false, drops: false, spans: false, step: Step::No, links: vec![] }
    }
}
impl Group {
    /// A pie seen from its side.
    pub fn is_cake(&self) -> bool {
        self.tilt.is_some() && self.split.is_none() && self.kind == Kind::Circular { stub: false }
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pos {
    Right,
    Left,
    Top,
    Bottom,
}
/// The little lines of an axis at its numbers.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Marks {
    #[default]
    None,
    In,
    Out,
    Cross,
}
/// The fill and the line of an area. Without fill, what is underneath is seen.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Look {
    pub fill: AxisLine,
    pub line: AxisLine,
}
/// How the line of an axis, or that or the fill of an area, is.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum AxisLine {
    #[default]
    Automatic,
    None,
    Color(Color),
}
/// Where the texts of an axis go.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Ticks {
    #[default]
    Next,
    Low,
    High,
    None,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Axis {
    pub title: Option<String>,
    pub title_font: Font,
    /// That of the texts along it.
    pub font: Font,
    /// How many degrees those texts turn, to the left, from -90 to 90. `None`: as they fit.
    pub turn: Option<f32>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    /// Base of a logarithmic scale.
    pub log: Option<f64>,
    pub reversed: bool,
    pub format: Option<String>,
    /// `format` is only what its cells had when it was saved: it changes with them.
    pub linked: bool,
    pub grid: bool,
    pub minor_grid: bool,
    /// Over white, if it is see-through.
    pub grid_color: Option<Color>,
    /// The colour and opacity behind that one.
    pub grid_veil: Option<(Color, f32)>,
    /// Removed: neither line nor texts.
    pub hidden: bool,
    pub ticks: Ticks,
    /// It crosses the other one at its end instead of at the start.
    pub at_end: bool,
    /// Or at that value: a number or, on categories, which one, from 1.
    pub cross: Option<f64>,
    /// Between the finest marks and lines. `None`: a fifth of the step.
    pub minor_step: Option<f64>,
    pub marks: Marks,
    pub minor_marks: Marks,
    pub line: AxisLine,
    pub units: Option<Units>,
    /// Of the categories: whether they are dates, and how they are counted.
    pub time: Time,
}
/// What to do where there is no value.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Blanks {
    #[default]
    Gap,
    Zero,
    /// Join the points around it.
    Span,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chart {
    pub title: Option<String>,
    /// Cell the title comes from.
    pub title_ref: Option<String>,
    /// The title was removed: the name of a single series is not used instead.
    pub no_title: bool,
    pub title_font: Font,
    pub groups: Vec<Group>,
    pub legend: Option<Pos>,
    pub legend_font: Font,
    /// Categories, or the horizontal numbers.
    pub x: Axis,
    pub y: Axis,
    /// Second value axis, for the groups that use it.
    pub y2: Axis,
    pub blanks: Blanks,
    /// Lines and areas begin on the axis, and not half a category after it. `None`: areas do.
    pub on_marks: Option<bool>,
    /// Also what is in hidden rows and columns, which is left out if nothing is said.
    pub hidden_cells: bool,
    pub colors: Vec<Color>,
    pub warnings: Vec<String>,
    /// Its background and its border: white and with a thin line, unless they say another thing.
    pub area: Look,
    /// Those of the rectangle of the data, which has none.
    pub wall: Look,
    /// The data written under the chart.
    pub table: Option<DataTable>,
    /// That of all the texts that do not say theirs.
    pub font: Font,
    /// Pivot table it shows, as `pivotSource` names it (`[Book]Sheet!Name`).
    pub pivot: Option<String>,
    /// One of the kinds of Office 2016: its data are in the first group, and `plain` is how it looks.
    pub modern: Option<Modern>,
}
impl Chart {
    /// Whether the first category is on the axis.
    pub fn from_the_axis(&self) -> bool {
        let mut on_axes = self.groups.iter().filter(|q| !q.kind.is_round());
        let areas = on_axes.clone().all(|q| q.kind == Kind::Area);
        on_axes.all(|q| matches!(q.kind, Kind::Area | Kind::Lines)) && self.on_marks.unwrap_or(areas)
    }
    /// The legend has the points of the only series, and not the series.
    pub fn lists_points(&self) -> bool {
        self.groups.iter().any(|q| q.kind.is_round() || q.vary && !q.kind.is_line() && self.series().count() == 1)
    }
    pub fn series(&self) -> impl Iterator<Item = &Series> {
        self.groups.iter().flat_map(|g| &g.series)
    }
    pub fn series_mut(&mut self) -> impl Iterator<Item = &mut Series> {
        self.groups.iter_mut().flat_map(|g| &mut g.series)
    }
    /// The colour of the `i`-th series, or slice, that does not say its own.
    pub fn palette(&self, i: usize) -> Color {
        let n = self.colors.len().max(1);
        let c = self.colors.get(i % n).copied().unwrap_or(0x4472C4);
        match i / n % 3 {
            0 => c,
            1 => tint(c, -0.4),
            _ => tint(c, 0.4),
        }
    }
    /// What is written on top: the title or, if nobody removed it, the name of the only series.
    pub fn shown_title(&self) -> Option<&str> {
        let single = !self.no_title && self.groups.len() == 1 && self.groups[0].series.len() == 1;
        self.title.as_deref().or_else(|| single.then(|| self.groups[0].series[0].name.as_str())).filter(|t| !t.is_empty())
    }
}

pub fn dml_text(n: &Node) -> String {
    let mut paragraphs = Vec::new();
    n.walk(&mut |x| {
        if x.is("p") {
            let mut s = String::new();
            x.walk(&mut |t| {
                if t.is("t") {
                    s.push_str(&t.text);
                } else if t.is("br") {
                    s.push('\n');
                }
            });
            paragraphs.push(s);
        }
    });
    paragraphs.join("\n")
}

/// Literal name or the one cached for the cell it refers to.
fn name(t: &Node) -> String {
    match t.child("v") {
        Some(v) => v.text.to_string(),
        None => points(t).into_iter().flatten().collect::<Vec<_>>().join(" "),
    }
}

fn title(n: Option<&Node>) -> Option<String> {
    let t = n?.child("tx")?;
    let s = if t.child("rich").is_some() {
        dml_text(t)
    } else {
        name(t)
    };
    (!s.trim().is_empty()).then(|| s.trim().to_string())
}

/// `c:f` of a reference, whatever its values are.
fn formula(e: &Node) -> Option<String> {
    let r = e.child("strRef").or(e.child("numRef")).or(e.child("multiLvlStrRef"))?;
    r.child("f").map(|f| f.text.trim().to_string()).filter(|f| !f.is_empty())
}

/// Texts stored for a reference (or written as literals), by position.
pub fn points(n: &Node) -> Vec<Option<String>> {
    let Some(c) = ["strCache", "numCache", "strLit", "numLit", "multiLvlStrCache"].iter().find_map(|x| n.find(x))
    else {
        return vec![];
    };
    let total = c.child("ptCount").and_then(|p| p.num::<usize>("val")).unwrap_or(0).min(MAX_POINTS);
    let mut v = vec![None; total];
    let format = c.child("formatCode").map(|f| Format::parse(&f.text));
    let origin = c.child("lvl").unwrap_or(c);
    for (i, t) in origin.points().filter(|p| p.0 < MAX_POINTS) {
        if i >= v.len() {
            v.resize(i + 1, None);
        }
        v[i] = Some(match format.as_ref().and_then(|f| Some((f, t.parse::<f64>().ok()?))) {
            Some((f, n)) => f.number(n, false).text,
            None => t.to_string(),
        });
    }
    v
}

/// The first ones, up to those that are left, without the room of the rest.
fn within<T>(mut v: Vec<T>, left: &mut usize) -> Vec<T> {
    if v.len() > *left {
        v.truncate(*left);
        v.shrink_to_fit();
    }
    *left -= v.len();
    v
}
/// Numbers stored for a reference (or written as literals), by position.
pub fn numbers(n: &Node) -> Vec<Option<f64>> {
    let Some(c) = n.find("numCache").or_else(|| n.find("numLit")) else { return vec![] };
    let total = c.child("ptCount").and_then(|p| p.num::<usize>("val")).unwrap_or(0).min(MAX_POINTS);
    let mut v = vec![None; total];
    for (i, t) in c.points().filter(|p| p.0 < MAX_POINTS) {
        if i >= v.len() {
            v.resize(i + 1, None);
        }
        v[i] = t.trim().parse::<f64>().ok().filter(|x| x.is_finite());
    }
    v
}

fn color_of(sp: Option<&Node>, t: &Theme) -> Option<Color> {
    let sp = sp?;
    sp.child("solidFill")
        .and_then(|f| t.color_dml(f))
        .or_else(|| sp.path(&["gradFill", "gsLst", "gs"]).and_then(|f| t.color_dml(f)))
        .or_else(|| sp.path(&["ln", "solidFill"]).and_then(|f| t.color_dml(f)))
}

fn val<'a>(n: &'a Node, k: &str) -> Option<&'a str> {
    n.child(k)?.attr("val")
}
fn on(n: &Node, k: &str) -> bool {
    n.child(k).is_some_and(Node::active)
}
fn num(n: &Node, k: &str) -> Option<f64> {
    n.child(k)?.num::<f64>("val").filter(|x| x.is_finite())
}
/// The `idx` of a point, if it is one that can be drawn.
fn index(n: &Node) -> Option<usize> {
    n.child("idx")?.num::<usize>("val").filter(|i| *i < MAX_POINTS)
}

fn labels(d: &Node, theme: &Theme) -> Option<Labels> {
    if on(d, "delete") {
        return None;
    }
    let format = d.child("numFmt").filter(|f| !matches!(f.attr("sourceLinked"), Some("1" | "true"))).and_then(|f| f.attr("formatCode"));
    Some(Labels {
        value: on(d, "showVal"),
        percent: on(d, "showPercent"),
        category: on(d, "showCatName"),
        series: on(d, "showSerName"),
        key: on(d, "showLegendKey"),
        cells: extras::shows_cells(d),
        text: extras::written(d),
        pos: match val(d, "dLblPos") {
            Some("ctr") => Some(LabelPos::Center),
            Some("inEnd") => Some(LabelPos::InsideEnd),
            Some("inBase") => Some(LabelPos::InsideBase),
            Some("outEnd") => Some(LabelPos::Outside),
            Some("t") => Some(LabelPos::Top),
            Some("b") => Some(LabelPos::Bottom),
            Some("l") => Some(LabelPos::Left),
            Some("r") => Some(LabelPos::Right),
            Some("bestFit") => Some(LabelPos::Best),
            _ => None,
        },
        format: format.map(Into::into),
        separator: d.child("separator").map(|s| s.text.clone()).filter(|s| !s.is_empty() && s.len() < 20),
        font: Font::of(d, theme),
    })
}

fn marker(m: &Node, theme: &Theme) -> Marker {
    let symbol = match val(m, "symbol") {
        Some("none") => Symbol::None,
        Some("circle") => Symbol::Circle,
        Some("square") => Symbol::Square,
        Some("diamond") => Symbol::Diamond,
        Some("triangle") => Symbol::Triangle,
        Some("x") => Symbol::X,
        Some("star") => Symbol::Star,
        Some("plus") => Symbol::Plus,
        Some("dash") => Symbol::Dash,
        Some("dot") => Symbol::Dot,
        _ => Symbol::Auto,
    };
    Marker { symbol, size: num(m, "size").map(|s| s.clamp(2., 72.) as f32), color: color_of(m.child("spPr"), theme) }
}

fn trend(t: &Node, theme: &Theme) -> Option<Trend> {
    let whole = |k: &str, usual: f64, max: f64| num(t, k).unwrap_or(usual).clamp(2., max);
    let kind = match val(t, "trendlineType").unwrap_or("linear") {
        "linear" => TrendKind::Linear,
        "log" => TrendKind::Log,
        "exp" => TrendKind::Exp,
        "power" => TrendKind::Power,
        "poly" => TrendKind::Poly(whole("order", 2., 6.) as u8),
        "movingAvg" => TrendKind::Moving(whole("period", 2., 255.) as u32),
        _ => return None,
    };
    let length = |k: &str| num(t, k).filter(|v| *v > 0.).unwrap_or(0.);
    Some(Trend {
        kind,
        name: t.child("name").map(|n| n.text.trim().to_string()).filter(|n| !n.is_empty()),
        forward: length("forward"),
        backward: length("backward"),
        intercept: num(t, "intercept"),
        equation: on(t, "dispEq"),
        r2: on(t, "dispRSqr"),
        color: t.path(&["spPr", "ln", "solidFill"]).and_then(|f| theme.color_dml(f)),
    })
}

fn error_bars(e: &Node, xy: bool, theme: &Theme) -> Option<ErrorBars> {
    let v = num(e, "val").unwrap_or(1.).abs();
    let side = |k: &str| e.child(k).map(numbers).unwrap_or_default();
    let sides = val(e, "errBarType").unwrap_or("both");
    Some(ErrorBars {
        horizontal: xy && val(e, "errDir") == Some("x"),
        plus: sides != "minus",
        minus: sides != "plus",
        cap: !on(e, "noEndCap"),
        size: match val(e, "errValType").unwrap_or("fixedVal") {
            "fixedVal" => ErrorSize::Fixed(v),
            "percentage" => ErrorSize::Percent(v),
            "stdDev" => ErrorSize::Deviation(v),
            "stdErr" => ErrorSize::StandardError,
            "cust" => ErrorSize::Custom(side("plus"), side("minus")),
            _ => return None,
        },
        color: e.path(&["spPr", "ln", "solidFill"]).and_then(|f| theme.color_dml(f)),
    })
}

/// What paints it there, if it is a colour or nothing.
fn painted(e: Option<&Node>, theme: &Theme) -> AxisLine {
    match e {
        Some(e) if e.child("noFill").is_some() => AxisLine::None,
        e => e.and_then(|e| e.child("solidFill")).and_then(|f| theme.color_dml(f)).map_or(AxisLine::Automatic, AxisLine::Color),
    }
}
fn look(sp: Option<&Node>, theme: &Theme) -> Look {
    Look { fill: painted(sp, theme), line: painted(sp.and_then(|s| s.child("ln")), theme) }
}

fn axis(a: Option<&Node>, theme: &Theme) -> Axis {
    let Some(a) = a else { return Axis::default() };
    let s = a.child("scaling");
    let limit = |k: &str| s.and_then(|s| num(s, k));
    let marks = |k: &str| match val(a, k) {
        Some("in") => Marks::In,
        Some("out") => Marks::Out,
        Some("cross") => Marks::Cross,
        _ => Marks::None,
    };
    Axis {
        title: title(a.child("title")),
        title_font: a.child("title").map(|t| Font::of(t, theme)).unwrap_or_default(),
        font: Font::of(a, theme),
        turn: a.path(&["txPr", "bodyPr"]).and_then(|b| b.num::<f32>("rot")).map(|r| -r / 60_000.).filter(|r| r.abs() <= 90.).map(|r| if r == 0. { 0. } else { r }),
        min: limit("min"),
        max: limit("max"),
        step: num(a, "majorUnit").filter(|v| *v > 0.),
        log: limit("logBase").map(|b| if (2. ..=1000.).contains(&b) { b } else { 10. }),
        reversed: s.and_then(|s| val(s, "orientation")) == Some("maxMin"),
        format: a.child("numFmt").and_then(|f| f.attr("formatCode")).map(Into::into),
        linked: a.child("numFmt").is_some_and(|f| matches!(f.attr("sourceLinked"), Some("1" | "true")) && f.attr("formatCode").is_some_and(|c| c != "General")),
        grid: a.child("majorGridlines").is_some(),
        minor_grid: a.child("minorGridlines").is_some(),
        grid_color: a.path(&["majorGridlines", "spPr", "ln", "solidFill"]).and_then(|f| theme.color_dml(f)),
        grid_veil: a.path(&["majorGridlines", "spPr", "ln", "solidFill"]).and_then(|f| theme.color_alpha(f, None)).filter(|c| c.1 < 1.).map(|(c, a)| (c, a as f32)),
        hidden: on(a, "delete"),
        ticks: match val(a, "tickLblPos") {
            Some("low") => Ticks::Low,
            Some("high") => Ticks::High,
            Some("none") => Ticks::None,
            _ => Ticks::Next,
        },
        at_end: val(a, "crosses") == Some("max"),
        cross: num(a, "crossesAt"),
        minor_step: num(a, "minorUnit").filter(|v| *v > 0.),
        marks: marks("majorTickMark"),
        minor_marks: marks("minorTickMark"),
        line: painted(a.path(&["spPr", "ln"]), theme),
        units: extras::units(a),
        time: dates::time(a),
    }
}

/// The two axes of a group: by their numbers or, if the file does not say them, by their order.
fn axes_of<'a>(area: &'a Node, group: &Node, xy: bool) -> (Option<&'a Node>, Option<&'a Node>) {
    let ids: Vec<&str> = group.all_items("axId").filter_map(|a| a.attr("val")).collect();
    let is_axis = |a: &&Node| matches!(&*a.name, "catAx" | "dateAx" | "valAx" | "serAx");
    let mut mine: Vec<&Node> = area.children.iter().filter(is_axis).filter(|a| val(a, "axId").is_some_and(|i| ids.contains(&i))).collect();
    if mine.is_empty() {
        mine = area.children.iter().filter(is_axis).take(2).collect();
    }
    let x = if xy {
        let flat = |a: &&&Node| matches!(val(a, "axPos"), Some("b" | "t"));
        // One value axis alone is the vertical one.
        mine.iter().find(flat).or(mine.first().filter(|_| mine.len() > 1))
    } else {
        mine.iter().find(|a| !a.is("valAx") && !a.is("serAx"))
    };
    let x = x.copied();
    let y = mine.iter().rev().copied().find(|a| a.is("valAx") && x.is_none_or(|x| !std::ptr::eq(x, *a)));
    (x, y)
}

pub fn read(n: &Node, theme: &Theme) -> Chart {
    if modern::is_modern(n) {
        return modern::read(n, theme);
    }
    let mut g = Chart { colors: theme.colors[4..10].to_vec(), ..Default::default() };
    g.area = look(n.child("spPr"), theme);
    g.pivot = n.path(&["pivotSource", "name"]).map(|x| x.text.trim().to_string()).filter(|x| !x.is_empty());
    g.font = Font::of(n, theme);
    // Lines that do not say it are smooth, except in the files of Office 2007 and those that
    // imitate them, which do not talk about the corners of the frame either.
    let curved = n.child("roundedCorners").is_some();
    let Some(c) = n.child("chart") else {
        g.warnings.push("gráfico de un tipo no compatible".into());
        return g;
    };
    g.title = title(c.child("title"));
    g.title_ref = c.path(&["title", "tx"]).and_then(formula).filter(|_| g.title.is_some());
    g.no_title = c.child("title").is_none() && c.child("autoTitleDeleted").is_some_and(Node::active);
    g.legend = c.child("legend").map(|l| match val(l, "legendPos") {
        Some("l") => Pos::Left,
        Some("t") => Pos::Top,
        Some("b") => Pos::Bottom,
        _ => Pos::Right,
    });
    let font = |k: &str| c.child(k).map(|e| Font::of(e, theme)).unwrap_or_default();
    (g.title_font, g.legend_font) = (font("title"), font("legend"));
    g.blanks = match val(c, "dispBlanksAs") {
        Some("zero") => Blanks::Zero,
        Some("span") => Blanks::Span,
        _ => Blanks::Gap,
    };
    g.hidden_cells = val(c, "plotVisOnly").is_some_and(|v| v == "0" || v == "false");
    let Some(area) = c.child("plotArea") else { return g };
    g.wall = look(area.child("spPr"), theme);
    g.table = extras::data_table(area, theme);
    let mut main: Option<Option<&Node>> = None;
    let (mut left, mut count, mut texts) = (MAX_ALL, 0, extras::MAX_TEXTS);
    // The categories, the X and the sizes: as many of each as of values.
    let mut others = [MAX_ALL; 3];
    for h in &area.children {
        let val = |k: &str| val(h, k);
        let kind = match &*h.name {
            "barChart" | "bar3DChart" => Kind::Bars { horizontal: val("barDir") == Some("bar") },
            "lineChart" | "line3DChart" => Kind::Lines,
            "areaChart" | "area3DChart" => Kind::Area,
            "pieChart" | "pie3DChart" | "ofPieChart" => Kind::Circular { stub: false },
            "doughnutChart" => Kind::Circular { stub: true },
            "scatterChart" => Kind::Dispersion,
            "bubbleChart" => Kind::Bubbles,
            "radarChart" => Kind::Radar { filled: val("radarStyle") == Some("filled") },
            "stockChart" => Kind::Stock,
            "surfaceChart" | "surface3DChart" => Kind::Surface { wire: on(h, "wireframe") },
            x if x.ends_with("Chart") => {
                g.warnings.push("gráfico de un tipo no compatible".into());
                continue;
            }
            _ => continue,
        };
        let surface = matches!(kind, Kind::Surface { .. });
        let cake = h.is("pie3DChart") || surface;
        let solid = (h.name.contains("3D") && !cake).then(|| Solid::read(c, h, theme));
        let seen = solid.is_some().then(|| Solid::seen(c));
        if solid.is_some() && g.table.is_some() {
            g.warnings.push("gráfico 3D mostrado en plano".into());
        }
        let mark = |k: &str| h.child("extLst").is_some_and(|l| l.all_items("ext").filter(|e| e.attr("uri") == Some(ODF_URI)).filter_map(|e| e.child("chart")).any(|c| c.attr(k) == Some("1")));
        let mut q = Group {
            kind,
            grouping: match val("grouping") {
                Some("stacked") => Grouping::Yes,
                Some("percentStacked") => Grouping::Pct,
                _ => Grouping::No,
            },
            gap: num(h, "gapWidth").unwrap_or(150.).clamp(0., 500.) as u32,
            overlap: num(h, "overlap").unwrap_or(0.).clamp(-100., 100.) as i32,
            // A cake turns as a whole.
            angle: num(h, "firstSliceAng").or_else(|| c.child("view3D").filter(|_| cake).and_then(|v| num(v, "rotY"))).or(seen.map(|s| s.1 as f64)).unwrap_or(0.).rem_euclid(360.) as f32,
            split: h.is("ofPieChart").then(|| Split::read(h)),
            tilt: cake.then(|| c.child("view3D").and_then(|v| num(v, "rotX")).unwrap_or(if h.is("surfaceChart") { 90. } else if surface { 15. } else { 30. }).clamp(if surface { 0. } else { 10. }, 90.) as f32).or(seen.map(|s| s.0)),
            solid,
            bands: h.child("bandFmts").filter(|_| surface).into_iter().flat_map(|b| b.all_items("bandFmt")).filter_map(|b| Some((num(b, "idx").filter(|i| (0. ..1000.).contains(i))? as usize, color_of(b.child("spPr"), theme)?))).take(200).collect(),
            hole: num(h, "holeSize").unwrap_or(50.).clamp(1., 90.) as u32,
            counterclockwise: mark("counterclockwise"),
            inwards: mark("inwards"),
            markers: match kind {
                Kind::Lines => on(h, "marker"),
                Kind::Radar { .. } => val("radarStyle") == Some("marker"),
                k => k == Kind::Dispersion,
            },
            vary: on(h, "varyColors"),
            candles: h.child("upDownBars").is_some(),
            drops: matches!(kind, Kind::Lines | Kind::Area) && h.child("dropLines").is_some(),
            spans: kind == Kind::Lines && h.child("hiLowLines").is_some(),
            step: extras::own(h, "chart").and_then(|c| c.attr("step")).map_or(Step::No, Step::named),
            ..Default::default()
        };
        let mut across = None;
        if !kind.is_round() {
            let (x, y) = axes_of(area, h, kind.is_xy());
            across = x;
            match main {
                None => {
                    (g.x, g.y) = (axis(x, theme), axis(y, theme));
                    g.on_marks = y.and_then(|y| self::val(y, "crossBetween")).map(|c| c == "midCat").filter(|c| *c != (kind == Kind::Area) && matches!(kind, Kind::Area | Kind::Lines));
                    main = Some(y);
                }
                Some(m) => {
                    if let Some(y) = y.filter(|y| m.is_some_and(|m| !std::ptr::eq(m, *y))) {
                        q.secondary = true;
                        g.y2 = axis(Some(y), theme);
                    }
                }
            }
        }
        let group_labels = h.child("dLbls").and_then(|d| labels(d, theme));
        for s in h.all_items("ser") {
            if count >= MAX_SERIES || left == 0 {
                break;
            }
            let sp = s.child("spPr");
            let is_line = kind.is_line();
            // Those in 3D are ribbons, with a hairline around.
            let ribbon = is_line && q.solid.is_some() && color_of(sp, theme).is_some();
            let color = if ribbon {
                color_of(sp, theme)
            } else if is_line {
                sp.and_then(|p| p.path(&["ln", "solidFill"]))
                    .and_then(|f| theme.color_dml(f))
                    .or_else(|| color_of(s.path(&["marker", "spPr"]), theme))
                    .or_else(|| color_of(sp, theme))
            } else {
                color_of(sp, theme)
            };
            let points_of = |k: &'static str| s.all_items("dPt").filter_map(move |d| Some((index(d)?, d.child(k)?)));
            let mut values = s.child("val").or(s.child("yVal")).map(numbers).unwrap_or_default();
            values = within(values, &mut left);
            let ln = sp.and_then(|p| p.child("ln"));
            let empty = |sp: &Node| !is_line && sp.child("noFill").is_some();
            let (label_ref, mut label_cells) = extras::label_cells(s, &mut texts);
            extras::pad(&mut label_cells, values.len(), &mut texts);
            let (mut days, date_format) = dates::of_categories(s.child("cat"), across);
            days.truncate(values.len().max(1));
            let categories: Vec<String> = within(s.child("cat").map(points).unwrap_or_default(), &mut others[0]).into_iter().map(Option::unwrap_or_default).collect();
            let mut levels = s.child("cat").map(|c| extras::levels(c, &mut texts)).unwrap_or_default();
            levels.iter_mut().for_each(|l| extras::pad(l, categories.len(), &mut texts));
            let mut one = Series {
                hollow: sp.is_some_and(empty),
                body: crate::chart::val(s, "shape").and_then(Body::named).filter(|b| q.solid.as_ref().is_some_and(|s| s.body != *b)),
                hollow_points: {
                    let mut v: Vec<usize> = points_of("spPr").filter(|p| empty(p.1)).map(|p| p.0).collect();
                    v.light_sort();
                    v
                },
                edge: ln.filter(|_| matches!(kind, Kind::Bars { .. })).and_then(|l| l.child("solidFill")).and_then(|f| theme.color_dml(f)),
                name: s.child("tx").map(name).unwrap_or_default(),
                color,
                point_colors: {
                    let mut v: Vec<(usize, Color)> = points_of("spPr").filter_map(|(i, p)| Some((i, color_of(Some(p), theme)?))).collect();
                    v.light_sort_by_key(|p| p.0);
                    v
                },
                categories,
                xs: within(s.child("xVal").map(numbers).unwrap_or_default(), &mut others[1])
                    .into_iter()
                    .enumerate()
                    .map(|(i, x)| x.unwrap_or(i as f64 + 1.))
                    .collect(),
                levels,
                dates: days,
                date_format,
                values,
                label_cells,
                label_ref,
                sizes: within(s.child("bubbleSize").map(numbers).unwrap_or_default(), &mut others[2]).into_iter().map(|v| v.unwrap_or(0.)).collect(),
                labels: s.child("dLbls").map_or_else(|| group_labels.clone(), |d| labels(d, theme)).unwrap_or_default(),
                point_labels: s.child("dLbls").into_iter().flat_map(|d| d.all_items("dLbl")).filter_map(|d| Some((index(d)?, labels(d, theme)))).collect(),
                // In a stock chart Excel always says when they are not seen; LibreOffice, nothing.
                line: ln.map_or(kind != Kind::Stock, |l| l.child("noFill").is_none()) || q.solid.is_some(),
                width: ln.and_then(|l| l.num::<f32>("w")).filter(|w| *w > 0. && *w < 2e7).map(|w| w / 12_700.),
                dashed: ln.and_then(|l| crate::chart::val(l, "prstDash")).is_some_and(|d| d != "solid"),
                smooth: q.solid.is_none() && s.child("smooth").map_or(curved, Node::active) && matches!(kind, Kind::Lines | Kind::Dispersion),
                // Without a colour: that of the series.
                marker: s.child("marker").map(|m| marker(m, theme)).map(|m| Marker { color: m.color.filter(|c| color != Some(*c)), ..m }),
                explosion: num(s, "explosion").map_or(0, |v| v.clamp(0., 400.) as u32),
                point_explosion: points_of("explosion").filter_map(|(i, e)| Some((i, e.num::<u32>("val")?.min(400)))).collect(),
                trends: s.all_items("trendline").take(MAX_TRENDS).filter_map(|t| trend(t, theme)).chain(extras::mean(s, theme)).collect(),
                errors: s.all_items("errBars").take(2).filter_map(|e| error_bars(e, kind.is_xy(), theme)).collect(),
                refs: [&["tx", "tx"], &["cat", "xVal"], &["val", "yVal"]].map(|k| formula(s.child(k[0]).or(s.child(k[1]))?)),
                size_ref: s.child("bubbleSize").and_then(formula),
                unlisted: false,
                origin: Some(count),
            };
            extras::tidy(&mut one);
            q.series.push(one);
            count += 1;
        }
        if q.series.iter().all(|s| s.values.is_empty()) {
            g.warnings.push("gráfico sin datos guardados".into());
        }
        // In a net the reversed axis says nothing: it always turns to the right.
        g.x.reversed &= !matches!(kind, Kind::Radar { .. });
        for s in &mut q.series {
            s.trends.iter_mut().for_each(|t| t.color = t.color.filter(|c| Some(*c) != s.color));
        }
        g.groups.push(q);
    }
    if let Some(l) = c.child("legend").filter(|_| !g.lists_points()) {
        let gone: std::collections::HashSet<usize> = l.all_items("legendEntry").filter(|e| on(e, "delete")).filter_map(index).collect();
        g.series_mut().enumerate().for_each(|(i, s)| s.unlisted = gone.contains(&i));
    }
    g.warnings.light_sort();
    g.warnings.dedup();
    g
}
