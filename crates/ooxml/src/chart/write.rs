//! A chart part made from the model.
use super::*;
use crate::tree::escape;
use std::fmt::Write;

pub const NAMESPACE: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
pub const DML: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub const CONTENT_TYPE: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
/// Slices with their colour written out.
const MAX_SLICES: usize = 200;
/// Axis number of the series of a surface.
pub(super) const DEEP: u32 = 555555;
/// Axis numbers: those of the first pair and those of the second.
pub(super) const IDS: [(u32, u32); 2] = [(111111, 222222), (333333, 444444)];

pub(super) fn fill(c: Color) -> String {
    format!("<a:solidFill>{}</a:solidFill>", crate::theme::picked::dml("a:", c, ""))
}
fn flag(o: &mut String, k: &str, v: bool) {
    let _ = write!(o, "<c:{k} val=\"{}\"/>", v as u8);
}

/// The whole part. `data` is the relationship id of the embedded workbook, if it has one.
pub fn write(g: &Chart, data: Option<&str>) -> String {
    let mut g = g.clone();
    fill_colors(&mut g);
    surfaces(&mut g);
    let mut o = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<c:chartSpace xmlns:c=\"{NAMESPACE}\" xmlns:a=\"{DML}\" xmlns:r=\"{REL}\"><c:roundedCorners val=\"0\"/><c:chart>");
    if let Some(t) = &g.title {
        o += &title(t, g.title_ref.as_deref(), &g.title_font);
    }
    flag(&mut o, "autoTitleDeleted", g.title.is_none() && g.no_title);
    o += &view(&g).unwrap_or_default();
    o += &g.groups.iter().find_map(|q| q.solid.as_ref()).map(Solid::walls).unwrap_or_default();
    o += "<c:plotArea><c:layout/>";
    let mut count = 0;
    for q in &g.groups {
        o += &group(q, count);
        count += q.series.len();
    }
    o += &axes(&g);
    o += &g.table.as_ref().map(extras::table_part).unwrap_or_default();
    o += &look(&g.wall);
    o += "</c:plotArea>";
    if let Some(p) = g.legend {
        let gone = if g.lists_points() { String::new() } else { g.series().enumerate().filter(|x| x.1.unlisted).map(|x| unlisted(x.0)).collect() };
        o += &legend(p, &g.legend_font).replacen("<c:overlay", &(gone + "<c:overlay"), 1);
    }
    let _ = write!(o, "<c:plotVisOnly val=\"{}\"/><c:dispBlanksAs val=\"{}\"/></c:chart>", !g.hidden_cells as u8, blanks(g.blanks));
    o += &look(&g.area);
    o += &g.font.text_format();
    if let Some(id) = data {
        let _ = write!(o, "<c:externalData r:id=\"{}\"><c:autoUpdate val=\"0\"/></c:externalData>", escape(id));
    }
    o + "</c:chartSpace>"
}

/// The series of a surface have only their name and their data.
pub(super) fn surfaces(g: &mut Chart) {
    for q in g.groups.iter_mut().filter(|q| matches!(q.kind, Kind::Surface { .. })) {
        for s in &mut q.series {
            (s.labels, s.point_labels, s.point_colors, s.point_explosion) = Default::default();
            (s.trends, s.errors, s.marker, s.explosion, s.smooth, s.dashed) = Default::default();
        }
    }
}
/// From where what has volume is seen.
pub(super) fn view(g: &Chart) -> Option<String> {
    if let Some((q, s)) = g.groups.iter().find_map(|q| Some((q, q.solid.as_ref()?))) {
        return Some(s.view(q));
    }
    let q = g.groups.iter().find(|q| q.is_cake() || matches!(q.kind, Kind::Surface { .. }))?;
    Some(format!("<c:view3D><c:rotX val=\"{}\"/><c:rotY val=\"{}\"/><c:rAngAx val=\"0\"/></c:view3D>", q.tilt.unwrap_or(30.) as i32, q.angle.rem_euclid(360.) as u32))
}
/// Writes out the colours that come from the theme: not every program takes them from there.
pub fn fill_colors(g: &mut Chart) {
    let base = Chart { colors: g.colors.clone(), ..Default::default() };
    let mut i = 0;
    for q in &mut g.groups {
        let slices = q.kind.is_round() || q.vary && q.series.len() == 1 && !q.kind.is_line();
        for s in &mut q.series {
            if slices {
                s.color_points((0..s.values.len().min(MAX_SLICES)).collect(), |k| base.palette(k));
            } else if s.color.is_none() {
                s.color = Some(base.palette(i));
            }
            i += 1;
        }
    }
}

pub(super) fn blanks(b: Blanks) -> &'static str {
    match b {
        Blanks::Gap => "gap",
        Blanks::Zero => "zero",
        Blanks::Span => "span",
    }
}
pub(super) fn legend_pos(p: Pos) -> &'static str {
    match p {
        Pos::Right => "r",
        Pos::Left => "l",
        Pos::Top => "t",
        Pos::Bottom => "b",
    }
}
/// A series that is not in the legend.
pub(super) fn unlisted(i: usize) -> String {
    format!("<c:legendEntry><c:idx val=\"{i}\"/><c:delete val=\"1\"/></c:legendEntry>")
}
pub(super) fn look(k: &Look) -> String {
    let paint = |p| match p {
        AxisLine::Automatic => String::new(),
        AxisLine::None => "<a:noFill/>".into(),
        AxisLine::Color(c) => fill(c),
    };
    if *k == Look::default() {
        return String::new();
    }
    let line = if k.line == AxisLine::Automatic { String::new() } else { format!("<a:ln w=\"9525\">{}</a:ln>", paint(k.line)) };
    format!("<c:spPr>{}{line}</c:spPr>", paint(k.fill))
}
pub(super) fn legend(p: Pos, font: &Font) -> String {
    format!("<c:legend><c:legendPos val=\"{}\"/><c:overlay val=\"0\"/>{}</c:legend>", legend_pos(p), font.text_format())
}

/// The text of a title: written by hand or taken from a cell.
pub(super) fn title_text(t: &str, cell: Option<&str>, font: &Font) -> String {
    match cell {
        Some(f) => format!("<c:tx>{}</c:tx>", strings(Some(f), std::iter::once(t), 1)),
        None => {
            let run = font.run("rPr", " lang=\"en-US\"");
            let par = if font.is_empty() { String::new() } else { format!("<a:pPr>{}</a:pPr>", font.run("defRPr", "")) };
            let p: String = t.lines().map(|l| format!("<a:p>{par}<a:r>{run}<a:t>{}</a:t></a:r></a:p>", escape(l))).collect();
            format!("<c:tx><c:rich><a:bodyPr/><a:lstStyle/>{p}</c:rich></c:tx>")
        }
    }
}
pub(super) fn title(t: &str, cell: Option<&str>, font: &Font) -> String {
    let own = if cell.is_some() { font.text_format() } else { String::new() };
    format!("<c:title>{}<c:overlay val=\"0\"/>{own}</c:title>", title_text(t, cell, font))
}

/// Texts with the cells they come from or, without them, on their own.
fn strings<'a>(f: Option<&str>, v: impl Iterator<Item = &'a str>, n: usize) -> String {
    let mut p = format!("<c:ptCount val=\"{n}\"/>");
    for (i, t) in v.enumerate().filter(|x| !x.1.is_empty()) {
        let _ = write!(p, "<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", escape(t));
    }
    match f {
        Some(f) => format!("<c:strRef><c:f>{}</c:f><c:strCache>{p}</c:strCache></c:strRef>", escape(f)),
        None => format!("<c:strLit>{p}</c:strLit>"),
    }
}
fn numbers(f: Option<&str>, v: impl Iterator<Item = Option<f64>>, n: usize, format: Option<&str>) -> String {
    let mut p = format!("<c:formatCode>{}</c:formatCode><c:ptCount val=\"{n}\"/>", escape(format.unwrap_or("General")));
    for (i, x) in v.enumerate() {
        if let Some(x) = x.filter(|x| x.is_finite()) {
            let _ = write!(p, "<c:pt idx=\"{i}\"><c:v>{x}</c:v></c:pt>");
        }
    }
    match f {
        Some(f) => format!("<c:numRef><c:f>{}</c:f><c:numCache>{p}</c:numCache></c:numRef>", escape(f)),
        None => format!("<c:numLit>{p}</c:numLit>"),
    }
}

pub(super) fn name_of(s: &Series) -> Option<String> {
    match &s.refs[0] {
        Some(f) => Some(format!("<c:tx>{}</c:tx>", strings(Some(f), std::iter::once(&*s.name), 1))),
        None if s.name.is_empty() => None,
        None => Some(format!("<c:tx><c:v>{}</c:v></c:tx>", escape(&s.name))),
    }
}
/// Categories or horizontal numbers.
pub(super) fn across(s: &Series, kind: Kind) -> Option<String> {
    let f = s.refs[1].as_deref();
    if kind.is_xy() {
        return (!s.xs.is_empty()).then(|| format!("<c:xVal>{}</c:xVal>", numbers(f, s.xs.iter().map(|x| Some(*x)), s.xs.len(), None)));
    }
    if let Some(f) = f.filter(|_| !s.levels.is_empty()) {
        return Some(format!("<c:cat>{}</c:cat>", extras::levels_part(s, f)));
    }
    if !s.dates.is_empty() {
        return Some(format!("<c:cat>{}</c:cat>", numbers(f, s.dates.iter().copied(), s.dates.len(), Some(&s.date_format))));
    }
    let texts = s.categories.iter().any(|c| !c.is_empty());
    (texts || f.is_some()).then(|| format!("<c:cat>{}</c:cat>", strings(f, s.categories.iter().map(|c| &**c), s.categories.len())))
}
pub(super) fn values(s: &Series, kind: Kind, format: Option<&str>) -> String {
    let tag = if kind.is_xy() { "yVal" } else { "val" };
    format!("<c:{tag}>{}</c:{tag}>", numbers(s.refs[2].as_deref(), s.values.iter().copied(), s.values.len(), format))
}
pub(super) fn sizes(s: &Series) -> String {
    let n = s.values.len();
    format!("<c:bubbleSize>{}</c:bubbleSize>", numbers(s.size_ref.as_deref(), (0..n).map(|i| Some(s.sizes.get(i).copied().unwrap_or(1.))), n, None))
}

/// The line of a series, as `a:ln`.
pub(super) fn line(s: &Series) -> String {
    let w = (s.width.unwrap_or(2.25) * 12_700.) as u32;
    if !s.line {
        return format!("<a:ln w=\"{w}\"><a:noFill/></a:ln>");
    }
    let dash = if s.dashed { "<a:prstDash val=\"dash\"/>" } else { "" };
    format!("<a:ln w=\"{w}\" cap=\"rnd\">{}{dash}<a:round/></a:ln>", s.color.map(fill).unwrap_or_default())
}
pub(super) fn looks(s: &Series, kind: Kind) -> Option<String> {
    let edge = s.edge.map(|c| format!("<a:ln w=\"9525\">{}</a:ln>", fill(c)));
    let body = match (kind.is_line(), s.hollow, s.color) {
        (true, ..) => line(s),
        (_, true, _) => "<a:noFill/>".to_string() + &edge.unwrap_or_default(),
        (_, _, Some(c)) => fill(c) + &edge.unwrap_or_default(),
        _ => edge?,
    };
    Some(format!("<c:spPr>{body}</c:spPr>"))
}

pub(super) fn symbol(s: Symbol) -> &'static str {
    match s {
        Symbol::None => "none",
        Symbol::Auto => "auto",
        Symbol::Circle => "circle",
        Symbol::Square => "square",
        Symbol::Diamond => "diamond",
        Symbol::Triangle => "triangle",
        Symbol::X => "x",
        Symbol::Star => "star",
        Symbol::Plus => "plus",
        Symbol::Dash => "dash",
        Symbol::Dot => "dot",
    }
}
/// Marks of the points; `color` is that of the series.
pub(super) fn marker(m: &Marker, color: Option<Color>) -> String {
    let mut o = format!("<c:marker><c:symbol val=\"{}\"/>", symbol(m.symbol));
    if m.symbol != Symbol::None {
        if let Some(s) = m.size {
            let _ = write!(o, "<c:size val=\"{}\"/>", s as u32);
        }
        if let Some(c) = m.color.or(color) {
            let c = fill(c);
            let _ = write!(o, "<c:spPr>{c}<a:ln w=\"9525\">{c}</a:ln></c:spPr>");
        }
    }
    o + "</c:marker>"
}

/// The place of a label, only if Office admits it there: with another one it refuses the file.
fn place(p: LabelPos, kind: Kind, grouping: Grouping) -> Option<&'static str> {
    use LabelPos::*;
    let ok = match kind {
        Kind::Bars { .. } => matches!(p, Center | InsideEnd | InsideBase) || p == Outside && grouping == Grouping::No,
        Kind::Lines | Kind::Dispersion | Kind::Bubbles | Kind::Stock => matches!(p, Center | Top | Bottom | Left | Right),
        Kind::Circular { stub: false } => matches!(p, Center | InsideEnd | Outside | Best),
        Kind::Circular { stub: true } | Kind::Area | Kind::Radar { .. } | Kind::Surface { .. } => false,
    };
    ok.then_some(match p {
        Center => "ctr",
        InsideEnd => "inEnd",
        InsideBase => "inBase",
        Outside => "outEnd",
        Top => "t",
        Bottom => "b",
        Left => "l",
        Right => "r",
        Best => "bestFit",
    })
}
/// `looks`: the `spPr` and `txPr` it already had. `point` is the one it is of, if it is of one.
fn label_body(l: &Labels, kind: Kind, grouping: Grouping, looks: &str, point: Option<usize>) -> String {
    let mut o = String::new();
    let text = point.map(|i| (i, extras::pieces(l))).filter(|t| !t.1.is_empty());
    if let Some((i, t)) = &text {
        o += &extras::text_part(t, &l.font, *i);
    }
    if let Some(f) = &l.format {
        let _ = write!(o, "<c:numFmt formatCode=\"{}\" sourceLinked=\"0\"/>", escape(f));
    }
    o += looks;
    if !looks.contains("txPr") && text.is_none() {
        o += &l.font.text_format();
    }
    if let Some(p) = l.pos.and_then(|p| place(p, kind, grouping)) {
        let _ = write!(o, "<c:dLblPos val=\"{p}\"/>");
    }
    for (k, v) in [("showLegendKey", l.key), ("showVal", l.value), ("showCatName", l.category), ("showSerName", l.series), ("showPercent", l.percent), ("showBubbleSize", false)] {
        flag(&mut o, k, v);
    }
    if let Some(s) = &l.separator {
        let _ = write!(o, "<c:separator>{}</c:separator>", escape(s));
    }
    if l.cells {
        o += &extras::cells_ext(point.is_some());
    }
    o
}
/// Labels of a series. `None`: nothing has to be said.
pub(super) fn labels(s: &Series, kind: Kind, grouping: Grouping, looks: &str) -> Option<String> {
    if !s.labels.any() && s.point_labels.is_empty() {
        return None;
    }
    let mut o = String::from("<c:dLbls>");
    let mut points = extras::one_by_one(s);
    points.light_sort_by_key(|p| p.0);
    for (i, l) in points {
        let body = l.as_ref().map_or("<c:delete val=\"1\"/>".into(), |l| label_body(l, kind, grouping, looks, Some(i)));
        let _ = write!(o, "<c:dLbl><c:idx val=\"{i}\"/>{body}</c:dLbl>");
    }
    Some(o + &label_body(&s.labels, kind, grouping, looks, None) + "</c:dLbls>")
}

/// `of` is the colour of its series, which it has unless it says another: LibreOffice does not draw
/// a line without one.
pub(super) fn trend(t: &Trend, of: Option<Color>) -> String {
    let mut o = String::from("<c:trendline>");
    if let Some(n) = &t.name {
        let _ = write!(o, "<c:name>{}</c:name>", escape(n));
    }
    let _ = write!(o, "<c:spPr><a:ln w=\"19050\" cap=\"rnd\">{}<a:prstDash val=\"sysDot\"/></a:ln></c:spPr>", t.color.or(of).map(fill).unwrap_or_default());
    let (kind, extra) = match t.kind {
        TrendKind::Linear => ("linear", String::new()),
        TrendKind::Log => ("log", String::new()),
        TrendKind::Exp => ("exp", String::new()),
        TrendKind::Power => ("power", String::new()),
        TrendKind::Poly(n) => ("poly", format!("<c:order val=\"{}\"/>", n.clamp(2, 6))),
        TrendKind::Moving(n) => ("movingAvg", format!("<c:period val=\"{}\"/>", n.clamp(2, 255))),
        // Office has none: it goes in an extension.
        TrendKind::Mean => return String::new(),
    };
    let _ = write!(o, "<c:trendlineType val=\"{kind}\"/>{extra}");
    let moving = matches!(t.kind, TrendKind::Moving(_));
    if !moving {
        for (k, v) in [("forward", t.forward), ("backward", t.backward)] {
            if v > 0. {
                let _ = write!(o, "<c:{k} val=\"{v}\"/>");
            }
        }
        if let Some(v) = t.intercept {
            let _ = write!(o, "<c:intercept val=\"{v}\"/>");
        }
    }
    flag(&mut o, "dispRSqr", t.r2 && !moving);
    flag(&mut o, "dispEq", t.equation && !moving);
    if (t.r2 || t.equation) && !moving {
        o += "<c:trendlineLbl><c:numFmt formatCode=\"General\" sourceLinked=\"0\"/></c:trendlineLbl>";
    }
    o + "</c:trendline>"
}

/// The grid of a chart that does not say its colour.
pub(super) const GRID: Color = 0xD9D9D9;
/// The colour of the error bars that say none.
pub(super) const ERROR_COLOR: Color = 0x595959;
pub(super) fn error_sides(e: &ErrorBars) -> &'static str {
    match (e.plus, e.minus) {
        (true, false) => "plus",
        (false, true) => "minus",
        _ => "both",
    }
}
pub(super) fn errors(e: &ErrorBars, kind: Kind) -> String {
    let mut o = String::from("<c:errBars>");
    if kind.is_xy() {
        let _ = write!(o, "<c:errDir val=\"{}\"/>", if e.horizontal { "x" } else { "y" });
    }
    let sides = error_sides(e);
    let (name, v) = match &e.size {
        ErrorSize::Fixed(v) => ("fixedVal", Some(*v)),
        ErrorSize::Percent(v) => ("percentage", Some(*v)),
        ErrorSize::Deviation(v) => ("stdDev", Some(*v)),
        ErrorSize::StandardError => ("stdErr", None),
        ErrorSize::Custom(..) => ("cust", None),
    };
    let _ = write!(o, "<c:errBarType val=\"{sides}\"/><c:errValType val=\"{name}\"/>");
    flag(&mut o, "noEndCap", !e.cap);
    if let ErrorSize::Custom(a, b) = &e.size {
        for (k, v) in [("plus", a), ("minus", b)] {
            let _ = write!(o, "<c:{k}>{}</c:{k}>", numbers(None, v.iter().copied(), v.len(), None));
        }
    }
    if let Some(v) = v {
        let _ = write!(o, "<c:val val=\"{v}\"/>");
    }
    let _ = write!(o, "<c:spPr><a:ln w=\"9525\">{}</a:ln></c:spPr>", fill(e.color.unwrap_or(ERROR_COLOR)));
    o + "</c:errBars>"
}

/// Points with a colour or a distance of their own.
pub(super) fn point(i: usize, s: &Series, kind: Kind) -> String {
    let mut o = format!("<c:dPt><c:idx val=\"{i}\"/>");
    if !kind.is_line() {
        o += "<c:bubble3D val=\"0\"/>";
    }
    if let Some(e) = s.point_explosion.iter().find(|p| p.0 == i) {
        let _ = write!(o, "<c:explosion val=\"{}\"/>", e.1);
    }
    if !kind.is_line() && s.hollow_points.binary_search(&i).is_ok() {
        o += "<c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr>";
    } else if let Some(c) = s.point_color(i) {
        let c = fill(c);
        let _ = if kind.is_line() {
            write!(o, "<c:spPr><a:ln w=\"28575\" cap=\"rnd\">{c}<a:round/></a:ln></c:spPr>")
        } else if kind.is_round() {
            write!(o, "<c:spPr>{c}<a:ln w=\"12700\">{}</a:ln></c:spPr>", fill(0xFFFFFF))
        } else {
            write!(o, "<c:spPr>{c}</c:spPr>")
        };
    }
    o + "</c:dPt>"
}
/// Numbers of those points, in order.
pub(super) fn own_points(s: &Series) -> Vec<usize> {
    let mut v: Vec<usize> = s.point_colors.iter().map(|p| p.0).chain(s.point_explosion.iter().map(|p| p.0)).chain(s.hollow_points.iter().copied()).collect();
    v.light_sort();
    v.dedup();
    v
}

/// Without what a chart with volume does not have: Office takes a file with any of it for broken.
pub(super) fn with_volume(s: &Series) -> Series {
    let mut s = s.clone();
    s.labels.pos = None;
    s.point_labels.iter_mut().filter_map(|p| p.1.as_mut()).for_each(|l| l.pos = None);
    (s.trends, s.errors, s.marker) = Default::default();
    s
}
pub(super) fn series(s: &Series, i: usize, q: &Group) -> String {
    let k = q.kind;
    let plain = q.solid.is_some().then(|| with_volume(s));
    let s = plain.as_ref().unwrap_or(s);
    let mut o = format!("<c:ser><c:idx val=\"{i}\"/><c:order val=\"{i}\"/>");
    o += &name_of(s).unwrap_or_default();
    o += &looks(s, if q.solid.is_some() { Kind::Area } else { k }).unwrap_or_default();
    if matches!(k, Kind::Bars { .. } | Kind::Bubbles) {
        flag(&mut o, "invertIfNegative", false);
    }
    if has_marks(k) && q.solid.is_none() {
        let usual = Marker { symbol: if q.markers { Symbol::Auto } else { Symbol::None }, ..Default::default() };
        // Automatic marks would take the colour of the theme, not that of the line.
        if s.marker.is_some() || !q.markers || s.color.is_some() {
            o += &marker(&s.marker.unwrap_or(usual), s.color);
        }
    }
    if k.is_round() && s.explosion > 0 {
        let _ = write!(o, "<c:explosion val=\"{}\"/>", s.explosion);
    }
    own_points(s).into_iter().for_each(|i| o += &point(i, s, k));
    o += &labels(s, k, q.grouping, "").unwrap_or_default();
    if has_trends(k) {
        s.trends.iter().for_each(|t| o += &trend(t, s.color));
        s.errors.iter().for_each(|e| o += &errors(e, k));
    }
    o += &across(s, k).unwrap_or_default();
    o += &values(s, k, None);
    if has_smooth(k) && q.solid.is_none() {
        flag(&mut o, "smooth", s.smooth);
    }
    if let Some(b) = s.body.filter(|_| q.solid.is_some() && matches!(k, Kind::Bars { .. })) {
        let _ = write!(o, "<c:shape val=\"{}\"/>", b.name());
    }
    if k == Kind::Bubbles {
        o += &sizes(s);
        flag(&mut o, "bubble3D", false);
    }
    let exts: String = extras::series_exts(s).into_iter().map(|x| x.1).collect();
    if !exts.is_empty() {
        let _ = write!(o, "<c:extLst>{exts}</c:extLst>");
    }
    o + "</c:ser>"
}
pub fn has_marks(k: Kind) -> bool {
    matches!(k, Kind::Lines | Kind::Dispersion | Kind::Stock | Kind::Radar { filled: false })
}
pub fn has_trends(k: Kind) -> bool {
    matches!(k, Kind::Bars { .. } | Kind::Lines | Kind::Area | Kind::Dispersion | Kind::Bubbles)
}
pub fn has_smooth(k: Kind) -> bool {
    matches!(k, Kind::Lines | Kind::Dispersion)
}

/// Name of the element of a group.
pub(super) fn tag(q: &Group) -> &'static str {
    match q.kind {
        Kind::Bars { .. } if q.solid.is_some() => "bar3DChart",
        Kind::Lines if q.solid.is_some() => "line3DChart",
        Kind::Area if q.solid.is_some() => "area3DChart",
        Kind::Bars { .. } => "barChart",
        Kind::Lines => "lineChart",
        Kind::Area => "areaChart",
        Kind::Circular { stub: false } if q.split.is_some() => "ofPieChart",
        Kind::Circular { stub: false } if q.is_cake() => "pie3DChart",
        Kind::Circular { stub: false } => "pieChart",
        Kind::Circular { stub: true } => "doughnutChart",
        Kind::Dispersion => "scatterChart",
        Kind::Bubbles => "bubbleChart",
        Kind::Radar { .. } => "radarChart",
        // With any other number of series Office refuses the file.
        Kind::Stock if matches!(q.series.len(), 3 | 4) => "stockChart",
        Kind::Stock => "lineChart",
        // Seen from above it is a map.
        Kind::Surface { .. } if q.tilt.is_some_and(|t| t >= 90.) => "surfaceChart",
        Kind::Surface { .. } => "surface3DChart",
    }
}
/// What goes before the series.
pub(super) fn head(q: &Group) -> String {
    let deep = q.solid.as_ref().is_some_and(|s| s.deep);
    let grouping = |plain: &str| {
        let plain = if deep { "standard" } else { plain };
        format!(
            "<c:grouping val=\"{}\"/>",
            match q.grouping {
                Grouping::No => plain,
                Grouping::Yes => "stacked",
                Grouping::Pct => "percentStacked",
            }
        )
    };
    let vary = format!("<c:varyColors val=\"{}\"/>", (q.vary || q.kind.is_round()) as u8);
    match q.kind {
        Kind::Bars { horizontal } => format!("<c:barDir val=\"{}\"/>{}{vary}", if horizontal { "bar" } else { "col" }, grouping("clustered")),
        Kind::Lines | Kind::Area => grouping("standard") + &vary,
        Kind::Circular { stub: false } if q.split.is_some() => format!("<c:ofPieType val=\"{}\"/>{vary}", if q.split.as_ref().is_some_and(|s| s.bar) { "bar" } else { "pie" }),
        Kind::Circular { .. } | Kind::Bubbles => vary,
        Kind::Dispersion => format!("<c:scatterStyle val=\"lineMarker\"/>{vary}"),
        Kind::Radar { filled } => format!("<c:radarStyle val=\"{}\"/>{vary}", if filled { "filled" } else if q.markers { "marker" } else { "standard" }),
        Kind::Stock if tag(q) == "stockChart" => String::new(),
        Kind::Stock => grouping("standard") + &vary,
        Kind::Surface { wire } => format!("<c:wireframe val=\"{}\"/>", wire as u8),
    }
}
/// The number of its third axis, that of the series; zero is none.
pub(super) fn third(q: &Group) -> Option<u32> {
    match &q.solid {
        Some(s) if s.deep && q.grouping == Grouping::No || q.kind == Kind::Lines => Some(DEEP),
        Some(_) => Some(0),
        None => matches!(q.kind, Kind::Surface { .. }).then_some(DEEP),
    }
}
/// What goes after the series, axes included.
pub(super) fn tail(q: &Group, ids: Option<(String, String)>) -> String {
    let mut o = String::new();
    let _ = match q.kind {
        _ if q.solid.is_some() => {
            if matches!(q.kind, Kind::Bars { .. }) {
                let _ = write!(o, "<c:gapWidth val=\"{}\"/>", q.gap);
            }
            o += &q.solid.as_ref().map(|s| s.part(q)).unwrap_or_default();
            Ok(())
        }
        Kind::Bars { .. } => {
            let overlap = if q.grouping != Grouping::No { 100 } else { q.overlap };
            write!(o, "<c:gapWidth val=\"{}\"/><c:overlap val=\"{overlap}\"/>", q.gap)
        }
        Kind::Lines => write!(o, "{}<c:marker val=\"{}\"/>", between(q), q.markers as u8),
        Kind::Area => write!(o, "{}", between(q)),
        Kind::Circular { stub: false } if q.is_cake() => Ok(()),
        Kind::Circular { stub } => {
            if let Some(s) = q.split.as_ref().filter(|_| !stub) {
                return s.part(q.gap) + &marks(q);
            }
            let hole = if stub { format!("<c:holeSize val=\"{}\"/>", q.hole.clamp(10, 90)) } else { String::new() };
            write!(o, "<c:firstSliceAng val=\"{}\"/>{hole}", q.angle.rem_euclid(360.) as u32)
        }
        Kind::Bubbles => write!(o, "<c:bubbleScale val=\"100\"/><c:showNegBubbles val=\"0\"/>"),
        Kind::Surface { .. } => {
            let bands: String = q.bands.iter().map(|(i, c)| format!("<c:bandFmt><c:idx val=\"{i}\"/><c:spPr>{}</c:spPr></c:bandFmt>", fill(*c))).collect();
            write!(o, "<c:bandFmts>{bands}</c:bandFmts>")
        }
        Kind::Stock if tag(q) == "stockChart" => {
            o += "<c:hiLowLines><c:spPr><a:ln w=\"9525\"><a:solidFill><a:srgbClr val=\"404040\"/></a:solidFill></a:ln></c:spPr></c:hiLowLines>";
            o += &bodies(q);
            Ok(())
        }
        _ => Ok(()),
    };
    if !q.kind.is_round() {
        let usual = IDS[q.secondary as usize];
        let (a, b) = ids.unwrap_or((usual.0.to_string(), usual.1.to_string()));
        let _ = write!(o, "<c:axId val=\"{}\"/><c:axId val=\"{}\"/>", escape(&a), escape(&b));
        if let Some(i) = third(q) {
            let _ = write!(o, "<c:axId val=\"{i}\"/>");
        }
    }
    o + &marks(q)
}
/// The bars from the first series to the last one.
fn bodies(q: &Group) -> String {
    let bar = |k: &str, c: Color| format!("<c:{k}><c:spPr>{}<a:ln w=\"9525\">{}</a:ln></c:spPr></c:{k}>", fill(c), fill(0x404040));
    if q.candles { format!("<c:upDownBars><c:gapWidth val=\"150\"/>{}{}</c:upDownBars>", bar("upBars", 0xFFFFFF), bar("downBars", 0x404040)) } else { String::new() }
}
/// What joins the points of the lines and areas of a category.
pub(super) fn between(q: &Group) -> String {
    let line = |k: &str, on: bool| if on { format!("<c:{k}><c:spPr><a:ln w=\"9525\">{}</a:ln></c:spPr></c:{k}>", fill(0x7F7F7F)) } else { String::new() };
    let lines = q.kind == Kind::Lines;
    line("dropLines", q.drops) + &line("hiLowLines", q.spans && lines) + &if lines { bodies(q) } else { String::new() }
}
/// What only ODF has.
pub(super) fn marks(q: &Group) -> String {
    if !q.counterclockwise && !q.inwards && q.step == Step::No {
        return String::new();
    }
    let on = |k: &str, v: bool| if v { format!(" {k}=\"1\"") } else { String::new() };
    format!("<c:extLst><c:ext uri=\"{ODF_URI}\" xmlns:ro=\"{ODF_URI}\"><ro:chart{}{}{}/></c:ext></c:extLst>", on("counterclockwise", q.counterclockwise), on("inwards", q.inwards), q.step.name().map(|n| format!(" step=\"{n}\"")).unwrap_or_default())
}
fn group(q: &Group, from: usize) -> String {
    let t = tag(q);
    let s: String = q.series.iter().enumerate().map(|(i, s)| series(s, from + i, q)).collect();
    format!("<c:{t}>{}{s}{}</c:{t}>", head(q), tail(q, None))
}

/// What kind of axes the groups need.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(super) struct Frame {
    /// None when all is round.
    pub any: bool,
    pub xy: bool,
    pub horizontal: bool,
    pub secondary: bool,
    /// Points on the edges instead of between marks.
    pub edge: bool,
    pub dated: bool,
    /// With an axis for the series.
    pub deep: bool,
}
pub(super) fn frame(g: &Chart) -> Frame {
    let on_axes = || g.groups.iter().filter(|q| !q.kind.is_round());
    Frame {
        any: on_axes().next().is_some(),
        xy: on_axes().any(|q| q.kind.is_xy()),
        horizontal: on_axes().any(|q| q.kind == Kind::Bars { horizontal: true }),
        secondary: on_axes().any(|q| q.secondary),
        dated: is_dated(g),
        deep: on_axes().any(|q| third(q) == Some(DEEP)),
        edge: g.from_the_axis() || on_axes().all(|q| q.kind == Kind::Area && g.on_marks != Some(false) || q.kind.is_xy() || matches!(q.kind, Kind::Surface { .. })),
    }
}
pub(super) fn axes(g: &Chart) -> String {
    let f = frame(g);
    if !f.any {
        return String::new();
    }
    let ids = |k: usize| (IDS[k].0.to_string(), IDS[k].1.to_string());
    let mut o = axis(&of_dates(g), f, false, ids(0), false) + &axis(&g.y, f, true, ids(0), false);
    if f.secondary {
        o += &second_axes(g, f, ids(1));
    }
    if f.deep {
        o += &series_axis(IDS[0].0);
    }
    o
}
/// The axis of the series, one behind another.
pub(super) fn series_axis(across: impl std::fmt::Display) -> String {
    format!("<c:serAx><c:axId val=\"{DEEP}\"/>{}<c:delete val=\"0\"/><c:axPos val=\"b\"/><c:majorTickMark val=\"out\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"{across}\"/><c:crosses val=\"autoZero\"/></c:serAx>", scaling(&Axis::default()))
}
/// The axis of the categories, that says it is of dates if they are.
pub(super) fn of_dates(g: &Chart) -> Axis {
    Axis { linked: g.x.linked || g.x.format.is_none(), format: g.x.format.clone().or_else(|| g.dates().map(|s| s.date_format.clone())), ..g.x.clone() }
}
pub(super) fn is_dated(g: &Chart) -> bool {
    g.x.time.how == How::Dates || g.dates().is_some()
}
/// The second pair: the categories, that nobody sees, and the values, at the other side.
pub(super) fn second_axes(g: &Chart, f: Frame, ids: (String, String)) -> String {
    let y = Axis { at_end: true, ..g.y2.clone() };
    axis(&hidden(g), f, false, ids.clone(), true) + &axis(&y, f, true, ids, true)
}
/// The categories of the second pair. Of dates they are too, and from the same day to the same
/// one, or what goes on them would not be under the others.
pub(super) fn hidden(g: &Chart) -> Axis {
    let x = Axis { hidden: true, reversed: g.x.reversed, ..Default::default() };
    if !is_dated(g) {
        return x;
    }
    let of = of_dates(g);
    Axis { min: g.x.min, max: g.x.max, time: Time { how: g.x.time.how, base: g.x.time.base, ..Default::default() }, format: of.format, linked: of.linked, ..x }
}
/// `max` before `min`, as the schema wants.
pub(super) fn scaling(a: &Axis) -> String {
    let mut o = String::from("<c:scaling>");
    if let Some(b) = a.log {
        let _ = write!(o, "<c:logBase val=\"{b}\"/>");
    }
    let _ = write!(o, "<c:orientation val=\"{}\"/>", if a.reversed { "maxMin" } else { "minMax" });
    for (k, v) in [("max", a.max), ("min", a.min)] {
        if let Some(v) = v {
            let _ = write!(o, "<c:{k} val=\"{v}\"/>");
        }
    }
    o + "</c:scaling>"
}
pub(super) fn grid(tag: &str, c: Color) -> String {
    format!("<c:{tag}><c:spPr><a:ln w=\"9525\">{}</a:ln></c:spPr></c:{tag}>", fill(c))
}
pub(super) fn format(a: &Axis) -> String {
    let f = a.format.as_deref().unwrap_or("General");
    format!("<c:numFmt formatCode=\"{}\" sourceLinked=\"{}\"/>", escape(f), (a.linked || f == "General") as u8)
}
pub(super) fn ticks(t: Ticks) -> &'static str {
    match t {
        Ticks::Next => "nextTo",
        Ticks::Low => "low",
        Ticks::High => "high",
        Ticks::None => "none",
    }
}
pub(super) fn mark(m: Marks) -> &'static str {
    match m {
        Marks::None => "none",
        Marks::In => "in",
        Marks::Out => "out",
        Marks::Cross => "cross",
    }
}
/// The line of an axis, as `a:ln`.
pub(super) fn axis_line(l: AxisLine) -> Option<String> {
    match l {
        AxisLine::Automatic => None,
        AxisLine::None => Some("<a:ln><a:noFill/></a:ln>".into()),
        AxisLine::Color(c) => Some(format!("<a:ln w=\"9525\">{}</a:ln>", fill(c))),
    }
}
/// What an axis of dates counts.
fn time(a: &Axis) -> String {
    let mut o = String::new();
    let mut unit = |k: &str, u: Option<Span>| {
        let _ = u.map(|u| write!(o, "<c:{k} val=\"{}\"/>", u.name()));
    };
    unit("baseTimeUnit", a.time.base);
    for (k, n, of, u) in [("majorUnit", a.step, "majorTimeUnit", a.time.step), ("minorUnit", a.minor_step, "minorTimeUnit", a.time.minor)] {
        if let Some(n) = n {
            let _ = write!(o, "<c:{k} val=\"{n}\"/><c:{of} val=\"{}\"/>", u.unwrap_or(Span::Days).name());
        }
    }
    o
}
/// Where it crosses the other one.
pub(super) fn crossing(a: &Axis) -> String {
    match a.cross {
        Some(v) => format!("<c:crossesAt val=\"{v}\"/>"),
        None => format!("<c:crosses val=\"{}\"/>", if a.at_end { "max" } else { "autoZero" }),
    }
}
/// Side of the chart the axis goes on.
pub(super) fn side(f: Frame, values: bool, second: bool) -> &'static str {
    match (values != f.horizontal, second && values) {
        (true, false) => "l",
        (true, true) => "r",
        (false, false) => "b",
        (false, true) => "t",
    }
}
pub(super) fn axis(a: &Axis, f: Frame, values: bool, ids: (String, String), second: bool) -> String {
    let tag = if values || f.xy { "valAx" } else if f.dated { "dateAx" } else { "catAx" };
    let (id, other) = if values { (&ids.1, &ids.0) } else { (&ids.0, &ids.1) };
    let mut o = format!("<c:{tag}><c:axId val=\"{id}\"/>{}<c:delete val=\"{}\"/><c:axPos val=\"{}\"/>", scaling(a), a.hidden as u8, side(f, values, second));
    if a.grid {
        o += &grid("majorGridlines", a.grid_color.unwrap_or(GRID));
    }
    if a.minor_grid {
        o += &grid("minorGridlines", 0xF2F2F2);
    }
    if let Some(t) = &a.title {
        o += &title(t, None, &a.title_font);
    }
    o += &format(a);
    let _ = write!(
        o,
        "<c:majorTickMark val=\"{}\"/><c:minorTickMark val=\"{}\"/><c:tickLblPos val=\"{}\"/>{}{}<c:crossAx val=\"{other}\"/>{}",
        mark(a.marks),
        mark(a.minor_marks),
        ticks(a.ticks),
        axis_line(a.line).map(|l| format!("<c:spPr>{l}</c:spPr>")).unwrap_or_default(),
        a.font.turned_format(a.turn),
        crossing(a)
    );
    if tag == "valAx" {
        let _ = write!(o, "<c:crossBetween val=\"{}\"/>", if f.edge { "midCat" } else { "between" });
        if let Some(s) = a.step {
            let _ = write!(o, "<c:majorUnit val=\"{s}\"/>");
        }
        if let Some(s) = a.minor_step {
            let _ = write!(o, "<c:minorUnit val=\"{s}\"/>");
        }
        o += &a.units.as_ref().map(extras::units_part).unwrap_or_default();
    } else {
        flag(&mut o, "auto", a.time.how == How::Automatic);
        if tag == "dateAx" {
            o += &time(a);
        }
    }
    o + &format!("</c:{tag}>")
}
