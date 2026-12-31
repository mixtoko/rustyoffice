//! Charts: their kind, data, elements, axes and series. The same dialog for spreadsheets, where
//! the data is in the cells, and for documents and slides, where it is typed here and travels in
//! a workbook inside the file.
use ooxml::light_sort::LightSort as _;
use super::grid::{Grid, GridOp, Pasted};
use super::*;
use ::spreadsheet::edit_chart::{by_rows, data_of, with_data};
use ::spreadsheet::objects::{CHARTS, MODERN};
use ooxml::chart::modern::{Bins, Modern};
use ::spreadsheet::{Content as Object, Range};
use ooxml::chart::data::{self, Column, Table, Value};
use crate::ui::shared::forms;
use ooxml::chart::{book, preset};
use render::charts::{pick::Part, Which};
use ooxml::chart::{Apart, Axis, AxisLine, Bit, Blanks, Body, Chart, DataTable, ErrorBars, ErrorSize, Font, Group, Grouping, How, Kind as ChartKind, LabelPos, Labels, Marker, Marks, Pos, Series, Solid, Span, Split, Step, Symbol, Ticks, Trend, TrendKind, Units};

const LEGENDS: [(&str, Option<Pos>); 5] = [("Sin leyenda", None), ("Abajo", Some(Pos::Bottom)), ("Arriba", Some(Pos::Top)), ("Izquierda", Some(Pos::Left)), ("Derecha", Some(Pos::Right))];
const TABS: [&str; 6] = ["Tipo", "Datos", "Elementos", "Ejes", "Series", "Letra"];
const GROUPINGS: [(&str, Grouping); 3] = [("Sin apilar", Grouping::No), ("Apilado", Grouping::Yes), ("Apilado al 100 %", Grouping::Pct)];
const BODIES_3D: [(&str, Body); 6] = [
    ("Prismas", Body::Box),
    ("Cilindros", Body::Cylinder),
    ("Conos", Body::Cone),
    ("Conos hasta el máximo", Body::ConeToMax),
    ("Pirámides", Body::Pyramid),
    ("Pirámides hasta el máximo", Body::PyramidToMax),
];
const BLANKS_NAMES: [(&str, Blanks); 3] = [("Dejar un hueco", Blanks::Gap), ("Contarlos como cero", Blanks::Zero), ("Unir los puntos", Blanks::Span)];
const POSITIONS: [(&str, Option<LabelPos>); 10] = [
    ("Automática", None),
    ("Centro", Some(LabelPos::Center)),
    ("Extremo interior", Some(LabelPos::InsideEnd)),
    ("Base interior", Some(LabelPos::InsideBase)),
    ("Extremo exterior", Some(LabelPos::Outside)),
    ("Arriba", Some(LabelPos::Top)),
    ("Abajo", Some(LabelPos::Bottom)),
    ("Izquierda", Some(LabelPos::Left)),
    ("Derecha", Some(LabelPos::Right)),
    ("Donde mejor quepa", Some(LabelPos::Best)),
];
const CATEGORIES: [(&str, How); 3] = [("Automático", How::Automatic), ("Texto", How::Texts), ("Fechas", How::Dates)];
const SPANS_OF_TIME: [(&str, Option<Span>); 4] = [("Automático", None), ("Días", Some(Span::Days)), ("Meses", Some(Span::Months)), ("Años", Some(Span::Years))];
/// From the days of the sheets to those since 1970.
const EPOCH: i64 = 25_569;
const SYMBOLS: [(&str, Option<Symbol>); 11] = [
    ("Automático", None),
    ("Sin marcador", Some(Symbol::None)),
    ("Círculo", Some(Symbol::Circle)),
    ("Cuadrado", Some(Symbol::Square)),
    ("Rombo", Some(Symbol::Diamond)),
    ("Triángulo", Some(Symbol::Triangle)),
    ("Aspa", Some(Symbol::X)),
    ("Estrella", Some(Symbol::Star)),
    ("Cruz", Some(Symbol::Plus)),
    ("Raya", Some(Symbol::Dash)),
    ("Punto", Some(Symbol::Dot)),
];
const TRENDS: [&str; 8] = ["Sin tendencia", "Lineal", "Logarítmica", "Exponencial", "Potencial", "Polinómica", "Media móvil", "Media"];
const ERRORS: [&str; 5] = ["Sin barras de error", "Valor fijo", "Porcentaje", "Desviación típica", "Error típico"];
const DRAWN: [(&str, ChartKind); 3] = [("Columnas", ChartKind::Bars { horizontal: false }), ("Líneas", ChartKind::Lines), ("Áreas", ChartKind::Area)];
const SEPARATORS: [(&str, &str); 6] = [("Punto y coma", "; "), ("Coma", ", "), ("Espacio", " "), ("Punto", ". "), ("Raya vertical", " | "), ("Línea nueva", "\n")];
const TEXT_PLACES: [(&str, Ticks); 4] = [("Junto al eje", Ticks::Next), ("Al principio", Ticks::Low), ("Al final", Ticks::High), ("Sin textos", Ticks::None)];
const MARK_NAMES: [(&str, Marks); 4] = [("Sin marcas", Marks::None), ("Hacia dentro", Marks::In), ("Hacia fuera", Marks::Out), ("Cruzadas", Marks::Cross)];
const CROSSINGS: [&str; 3] = ["Automático", "Al final", "En un valor"];
/// What the numbers of an axis are divided by, by how they are called in the files.
const UNITS: [(&str, &str); 10] = [
    ("Ninguna", ""),
    ("Cientos", "hundreds"),
    ("Miles", "thousands"),
    ("Decenas de miles", "tenThousands"),
    ("Cientos de miles", "hundredThousands"),
    ("Millones", "millions"),
    ("Decenas de millones", "tenMillions"),
    ("Cientos de millones", "hundredMillions"),
    ("Miles de millones", "billions"),
    ("Billones", "trillions"),
];
/// What can go among the text of a label: it changes with the data.
const FIELDS: [(&str, Bit); 5] = [("valor", Bit::Value), ("categoría", Bit::Category), ("serie", Bit::Series), ("porcentaje", Bit::Percent), ("celda", Bit::Cell)];
/// A new line inside a label, in a field that has only one.
const NEW_LINE: char = '¶';
const SIDES: [(&str, (bool, bool)); 3] = [("A los dos lados", (true, true)), ("Solo hacia más", (true, false)), ("Solo hacia menos", (false, true))];
/// Points offered one by one.
const MAX_POINTS: usize = 60;
/// Cells that can be typed here; a larger chart is edited in its workbook.
const MAX_CELLS: usize = 60_000;
/// Rows and columns of the grid that are seen.
const SEEN: (usize, usize) = (10, 5);

const TAB: u8 = 1;
const KIND: u8 = 2;
const GROUPING: u8 = 3;
const MARKERS: u8 = 4;
const SMOOTH: u8 = 5;
const GAP: u8 = 6;
const HOLE: u8 = 7;
const ANGLE: u8 = 8;
const LEFTWARD: u8 = 9;
const CANDLES: u8 = 10;
const FILLED: u8 = 11;
const RANGE: u8 = 20;
const REFRESH: u8 = 21;
const BY_ROWS: u8 = 22;
const CELLS: u8 = 25;
const SWAP: u8 = 26;
const DELETE_ROW: u8 = 27;
const DELETE_COLUMN: u8 = 28;
const REFS: [u8; 4] = [31, 32, 33, 34];
const ADD: u8 = 35;
const REMOVE: u8 = 36;
const TITLE: u8 = 40;
const LEGEND: u8 = 41;
const BLANKS: u8 = 42;
const OF_LABELS: u8 = 43;
const L_VALUE: u8 = 44;
const L_PERCENT: u8 = 45;
const L_CATEGORY: u8 = 46;
const L_SERIES: u8 = 47;
const L_KEY: u8 = 48;
const L_POS: u8 = 49;
const L_FORMAT: u8 = 50;
const AXIS: u8 = 51;
const A_TITLE: u8 = 52;
const A_MIN: u8 = 53;
const A_MAX: u8 = 54;
const A_STEP: u8 = 55;
const A_LOG: u8 = 56;
const A_REVERSED: u8 = 57;
const A_FORMAT: u8 = 58;
const A_GRID: u8 = 59;
const A_MINOR: u8 = 60;
const A_HIDDEN: u8 = 61;
const SERIES: u8 = 70;
const POINT: u8 = 71;
const COLOR: u8 = 72;
const WIDTH: u8 = 73;
const MARKER: u8 = 74;
const M_SIZE: u8 = 75;
const SECOND: u8 = 76;
const DRAWN_AS: u8 = 77;
const TREND: u8 = 78;
const DEGREE: u8 = 79;
const EQUATION: u8 = 80;
const R2: u8 = 81;
const ERROR: u8 = 82;
const E_SIZE: u8 = 83;
const APART: u8 = 84;
const S_SMOOTH: u8 = 85;
const DASHED: u8 = 86;
const FORWARD: u8 = 87;
const A_TURN: u8 = 94;
const HIDDEN: u8 = 95;
const L_SEPARATOR: u8 = 96;
const A_MORE: u8 = 97;
const A_TEXTS: u8 = 98;
const A_CROSS: u8 = 99;
const A_AT: u8 = 100;
const A_MARKS: u8 = 101;
const A_MINOR_MARKS: u8 = 102;
const A_MINOR_STEP: u8 = 103;
const A_LINE: u8 = 104;
const OVERLAP: u8 = 105;
const S_MORE: u8 = 106;
const T_NAME: u8 = 107;
const T_COLOR: u8 = 108;
const BACKWARD: u8 = 109;
const INTERCEPT: u8 = 110;
const E_SIDES: u8 = 111;
const E_CAP: u8 = 112;
const E_COLOR: u8 = 113;
const E_ACROSS: u8 = 114;
const E_ACROSS_SIZE: u8 = 115;
const LISTED: u8 = 116;
const AREA_FILL: u8 = 117;
const AREA_LINE: u8 = 118;
const WALL_FILL: u8 = 119;
const WALL_LINE: u8 = 120;
const G_MORE: u8 = 121;
const TABLE: u8 = 122;
const TABLE_KEYS: u8 = 123;
const L_CELLS: u8 = 124;
const P_LABEL: u8 = 125;
const DROPS: u8 = 126;
const SPANS: u8 = 127;
const BODIES: u8 = 128;
const STEPPED: u8 = 129;
const A_UNITS: u8 = 130;
const A_UNITS_SHOWN: u8 = 131;
const A_KIND: u8 = 145;
const A_BASE: u8 = 146;
const A_STEP_UNIT: u8 = 147;
const PIE_AS: u8 = 148;
const SPLIT_N: u8 = 149;
const SPLIT_SIZE: u8 = 150;
const WIRE: u8 = 151;
const ABOVE: u8 = 152;
const SOLID: u8 = 153;
const BODY: u8 = 154;
const DEEP: u8 = 155;
const SQUARE: u8 = 156;
const TILT: u8 = 157;
const PERSPECTIVE: u8 = 158;
const TEXT: u8 = 88;
const FONT: u8 = 89;
const SIZE: u8 = 90;
const BOLD: u8 = 91;
const ITALIC: u8 = 92;
const INK: u8 = 93;
// Those of Office 2016.
const LINKS: u8 = 132;
const LAST_TOTAL: u8 = 133;
const TOTAL: u8 = 134;
const BINS: u8 = 135;
const BIN_SIZE: u8 = 136;
const UNDER: u8 = 137;
const OVER: u8 = 138;
const BY_BINS: u8 = 139;
/// The five of a box chart, as `Modern::Boxes` has them.
const BOX: [u8; 5] = [140, 141, 142, 143, 144];

/// Texts whose letters can be chosen. The axes are the horizontal one, the vertical one and the
/// second one.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Text {
    All,
    Title,
    Legend,
    Labels,
    AxisTitle(usize),
    Axis(usize),
}
/// Something of some letters.
#[derive(Clone, Copy)]
enum Trait {
    Name,
    Size,
    Bold,
    Italic,
    Color,
}
impl Trait {
    fn copy(self, to: &mut Font, from: &Font) {
        match self {
            Trait::Name => to.name = from.name.clone(),
            Trait::Size => to.size = from.size,
            Trait::Bold => to.bold = from.bold,
            Trait::Italic => to.italic = from.italic,
            Trait::Color => to.color = from.color,
        }
    }
}
/// Letters of a new title, in points: without a size, other programs would make it larger.
const TITLE_SIZE: f32 = 14.;
/// Letters of a new chart on a slide, that is read from afar.
const SLIDE_SIZE: f32 = 14.;

/// Where the chart is, or will be.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::ui) enum Place {
    /// The object, or the group it is in with its place there.
    Sheet { sheet: usize, object: usize, member: Option<usize> },
    /// Without a drawing or a shape, it is a new one.
    Word(Option<u32>),
    Slide(usize, Option<u32>),
}

/// Data typed in the dialog.
struct Typed {
    /// What the workbook said.
    was: Table,
    book: Option<Vec<u8>>,
    columns: Vec<Column>,
    cells: Vec<Vec<String>>,
    at: (usize, usize),
    top: usize,
    left: usize,
}

/// Whether a pie or a ring has several slices of the same name: each row is one, nothing is added up.
fn repeated_slices(g: &Chart) -> bool {
    let of = |q: &Group| matches!(q.kind, ChartKind::Circular { .. });
    g.groups.iter().filter(|q| of(q)).flat_map(|q| q.series.first()).any(|s| {
        let mut seen = std::collections::HashSet::new();
        s.categories.iter().filter(|c| !c.trim().is_empty()).any(|c| !seen.insert(c.trim().to_lowercase()))
    })
}
/// Which of `ERRORS` it is, or one past them.
fn error_index(e: Option<&ErrorSize>) -> usize {
    match e {
        None => 0,
        Some(ErrorSize::Fixed(_)) => 1,
        Some(ErrorSize::Percent(_)) => 2,
        Some(ErrorSize::Deviation(_)) => 3,
        Some(ErrorSize::StandardError) => 4,
        Some(ErrorSize::Custom(..)) => 5,
    }
}
fn amount(e: &ErrorSize) -> Option<f64> {
    match e {
        ErrorSize::Fixed(v) | ErrorSize::Percent(v) | ErrorSize::Deviation(v) => Some(*v),
        _ => None,
    }
}
impl App {
    /// Says it of a chart just made in the sheet.
    pub(in crate::ui) fn tell_repeated_slices(&mut self, k: usize) {
        let h = self.sheet_view().and_then(|v| v.sheet());
        if h.is_some_and(|h| matches!(h.objects.get(k).map(|o| &o.content), Some(::spreadsheet::Content::Chart(g)) if repeated_slices(g))) {
            self.notify("Hay conceptos repetidos, cada uno en su porción: para sumarlos, haz antes una tabla dinámica (Datos)");
        }
    }
}

struct ChartDialog {
    place: Place,
    was: Chart,
    g: Chart,
    /// The colour of the grid of a new one, that depends on what it is over.
    grid: Option<u32>,
    /// In documents and slides. Without it, there is too much data to type it here.
    typed: Option<Typed>,
    /// The workbook that has the data, if it is not in the document.
    linked: Option<String>,
    tab: usize,
    axis: usize,
    series: usize,
    point: usize,
    /// Series whose labels are changed; 0 is all of them.
    of_labels: usize,
    /// The page of the axes, or that of the series, shows what is asked for less often.
    more: bool,
    /// What the chart leaves out for being hidden in the sheet.
    gone: ::spreadsheet::chart_visible::Gone,
    by_rows: bool,
    /// Text whose letters are changed, among those there are.
    text: usize,
    /// Width of the chart where it is, in points.
    real: f32,
    /// Name of the sheet the chart is in.
    here: String,
    /// What the fields said when they were filled in.
    loaded: Vec<(u8, String)>,
}

/// `Sheet!A1:B2`, or `A1:B2` if it is the same sheet.
fn data_text(d: &Option<(Option<String>, Range)>) -> String {
    match d {
        Some((Some(h), r)) => format!("{}!{}", ::spreadsheet::functions::quote_sheet(h), ::spreadsheet::r1c1::cells(*r)),
        Some((None, r)) => ::spreadsheet::r1c1::cells(*r),
        None => String::new(),
    }
}
fn read_data(s: &str) -> Result<(Option<String>, Range), String> {
    let t = s.trim().trim_start_matches('=').replace('$', "");
    let (h, r) = match t.rsplit_once('!') {
        Some((h, r)) => (Some(h.trim().trim_matches('\'').replace("''", "'")), r.to_string()),
        None => (None, t.clone()),
    };
    let r = Range::read(&r.to_uppercase()).ok_or("Escribe los datos como A1:C10 o Hoja2!A1:C10")?;
    Ok((h, r))
}
/// The same, as it was typed in the dialog.
fn typed_data(app: &mut App, s: &str) -> Result<(Option<String>, Range), String> {
    read_data(&form::typed(app, s))
}
/// The same, as the files write it. Without a name, it is of the sheet of the chart.
fn absolute(app: &mut App, sheet: usize, (h, r): (Option<String>, Range)) -> Result<String, String> {
    let v = app.sheet_view().ok_or("No hay esa hoja")?;
    let h = match h {
        Some(h) => h,
        None => v.workbook.sheets.get(sheet).ok_or("No hay esa hoja")?.name.clone(),
    };
    v.workbook.sheet_index(&h).ok_or("No hay esa hoja")?;
    let dollars = |f: u32, c: u32| format!("${}${}", ::spreadsheet::letters(c), f + 1);
    let end = if (r.f0, r.c0) == (r.f1, r.c1) { String::new() } else { format!(":{}", dollars(r.f1, r.c1)) };
    Ok(format!("{}!{}{end}", ::spreadsheet::functions::quote_sheet(&h), dollars(r.f0, r.c0)))
}
/// A number to be shown in a field.
fn shown(v: Option<f64>) -> String {
    v.map_or(String::new(), |v| crate::regional::decimal(v.to_string()))
}
fn field_number(s: &str) -> Result<Option<f64>, String> {
    if s.trim().is_empty() {
        return Ok(None);
    }
    quantity(s, None).map(Some).ok_or_else(|| trf!("«{}» no es un número", s.trim()))
}
fn text(s: &str) -> Option<String> {
    Some(s.trim().to_string()).filter(|s| !s.is_empty())
}
fn names<T>(v: &[(&str, T)]) -> Vec<String> {
    v.iter().map(|x| x.0.to_string()).collect()
}
fn index<T: PartialEq>(v: &[(&str, T)], x: &T) -> usize {
    v.iter().position(|y| y.1 == *x).unwrap_or(0)
}
/// A label that takes that much, so that what follows lines up.
fn label(s: &str) -> Control {
    Control::Column(120., vec![vec![Control::Label(s.into())]])
}
fn check(id: u8, text: &str, on: bool) -> Control {
    Control::Checkbox { id, text: text.into(), on }
}
fn trend_index(t: Option<&Trend>) -> usize {
    match t.map(|t| t.kind) {
        None => 0,
        Some(TrendKind::Linear) => 1,
        Some(TrendKind::Log) => 2,
        Some(TrendKind::Exp) => 3,
        Some(TrendKind::Power) => 4,
        Some(TrendKind::Poly(_)) => 5,
        Some(TrendKind::Moving(_)) => 6,
        Some(TrendKind::Mean) => 7,
    }
}
/// A label as it is typed: what changes with the data, between brackets.
fn typed_label(v: &[Bit]) -> String {
    let of = |b: &Bit| match b {
        Bit::Text(t) => t.replace('\n', &NEW_LINE.to_string()),
        b => FIELDS.iter().find(|f| f.1 == *b).map(|f| format!("[{}]", crate::lang::tr(f.0))).unwrap_or_default(),
    };
    v.iter().map(of).collect()
}
fn read_label(s: &str) -> Vec<Bit> {
    let mut v = vec![];
    let mut s = s.trim();
    while !s.is_empty() {
        let next = FIELDS.iter().filter_map(|f| {
            let name = format!("[{}]", crate::lang::tr(f.0));
            Some((s.find(&name)?, name.len(), f.1.clone()))
        });
        let (at, long, field) = next.min_by_key(|n| n.0).map_or((s.len(), 0, None), |n| (n.0, n.1, Some(n.2)));
        if at > 0 {
            v.push(Bit::Text(s[..at].replace(NEW_LINE, "\n")));
        }
        v.extend(field);
        s = &s[at + long..];
    }
    v
}
/// Those of the vertical direction; the horizontal ones stay as they are.
fn vertical(s: &Series) -> Option<&ErrorBars> {
    s.errors.iter().find(|e| !e.horizontal)
}
pub(in crate::ui) fn has_trends(q: &Group) -> bool {
    q.solid.is_none() && (q.kind.is_xy() || q.kind.stacks() && q.grouping == Grouping::No)
}
fn cell_text(v: &Value) -> String {
    match v {
        Value::Blank => String::new(),
        Value::Number(n) => crate::regional::decimal(n.to_string()),
        Value::Text(s) => s.clone(),
    }
}
fn cells_of(t: &Table) -> Vec<Vec<String>> {
    t.rows.iter().map(|r| r.iter().map(cell_text).collect()).collect()
}

/// Entries for the menus of documents and slides.
pub(in crate::ui) fn new_chart() -> bar::Choice {
    op("Gráfico…", "", Action::Dialog(Act::Open(Open::NewChart)))
}
pub(in crate::ui) fn edit_chart() -> bar::Choice {
    op("Editar gráfico…", "", Action::Dialog(Act::Open(Open::Chart)))
}

impl Typed {
    fn new(g: &Chart, book: Option<Vec<u8>>) -> Option<Typed> {
        let n = g.series().map(|s| s.values.len().max(s.categories.len())).max().unwrap_or(0);
        if n > data::MAX_ROWS || (n + 1) * (g.series().count() + 1) > MAX_CELLS {
            return None;
        }
        let was = data::table(g);
        Some(Typed { cells: cells_of(&was), columns: was.columns.clone(), was, book, at: (1, 1), top: 0, left: 0 })
    }
    /// What is typed, as numbers and texts.
    fn table(&self) -> Table {
        let rows = self.cells.iter().enumerate().map(|(i, r)| {
            let cell = |(j, s): (usize, &String)| match s.trim() {
                "" => Value::Blank,
                t if i == 0 || matches!(self.columns.get(j), Some(Column::Categories | Column::Level(_))) => Value::Text(t.into()),
                t => quantity(t, None).map_or_else(|| Value::Text(t.into()), Value::Number),
            };
            r.iter().enumerate().map(cell).collect()
        });
        Table { columns: self.columns.clone(), rows: rows.collect() }
    }
    fn size(&self) -> (usize, usize) {
        (self.cells.len(), self.columns.len())
    }
    /// Room for that cell, with a new series if it is beyond the last one.
    fn reach(&mut self, (r, c): (usize, usize)) {
        while self.columns.len() <= c {
            let next = self.columns.iter().filter(|c| matches!(c, Column::Values(_))).count();
            let sizes = matches!(self.columns.last(), Some(Column::Sizes(_)));
            self.columns.push(Column::Values(next));
            if sizes {
                self.columns.push(Column::Sizes(next));
            }
        }
        while self.cells.len() <= r {
            self.cells.push(vec![]);
        }
        let n = self.columns.len();
        self.cells.iter_mut().for_each(|r| r.resize(n, String::new()));
    }
    fn put(&mut self, at: (usize, usize), s: &str) {
        if s.is_empty() && (at.0 >= self.cells.len() || at.1 >= self.columns.len()) || (at.0 + 1) * (at.1 + 1) > MAX_CELLS || at.1 > ooxml::chart::MAX_SERIES {
            return;
        }
        self.reach(at);
        self.cells[at.0][at.1] = s.into();
    }
    /// A whole table, with its names, takes the place of the sample a new chart starts with, wherever
    /// it is pasted of its first cells. `false` if it is not one or the sample was changed.
    fn takes(&mut self, new: &[Vec<String>]) -> bool {
        let n = new.iter().map(Vec::len).max().unwrap_or(0);
        let plain = matches!(self.columns.as_slice(), [Column::Categories, rest @ ..] if rest.iter().all(|c| matches!(c, Column::Values(_))));
        if !plain || !matches!(self.at, (0, 0) | (1, 1)) || new.len() < 2 || n < 2 || new.len() * n > MAX_CELLS || self.cells != cells_of(&self.was) {
            return false;
        }
        let number = |s: &String| quantity(s.trim(), None).is_some();
        let names = new[0].len() == n && new[0][1..].iter().all(|s| !s.trim().is_empty() && !number(s));
        if !names || !new[1..].iter().any(|r| r.iter().skip(1).any(number)) {
            return false;
        }
        self.columns = std::iter::once(Column::Categories).chain((0..n - 1).map(Column::Values)).collect();
        self.cells = new.to_vec();
        self.cells.iter_mut().for_each(|r| r.resize(n, String::new()));
        true
    }
    /// Moves to a cell, that is seen; one row and one column more than there are can be reached.
    fn go(&mut self, r: usize, c: usize) {
        let (rows, columns) = self.size();
        self.at = (r.min(rows), c.min(columns));
        self.top = self.top.clamp((self.at.0 + 1).saturating_sub(SEEN.0), self.at.0);
        self.left = self.left.clamp((self.at.1 + 1).saturating_sub(SEEN.1), self.at.1);
    }
    /// The series are numbered as they come out.
    fn renumber(&mut self) {
        let old: Vec<usize> = self.columns.iter().filter_map(|c| if let Column::Values(k) = c { Some(*k) } else { None }).collect();
        let new = |k: usize| old.iter().position(|o| *o == k).unwrap_or(0);
        for c in &mut self.columns {
            *c = match *c {
                Column::Values(k) => Column::Values(new(k)),
                Column::Sizes(k) => Column::Sizes(new(k)),
                // Those of a series that is gone are for the ones after it.
                Column::Across(k) => Column::Across(old.iter().position(|o| *o >= k).unwrap_or(0)),
                c => c,
            }
        }
    }
    fn grid(&self) -> Grid {
        let rows = self.size().0;
        let cells = (self.top..self.top + SEEN.0).map(|r| (self.left..self.left + SEEN.1).map(|c| self.cells.get(r).and_then(|r| r.get(c)).cloned().unwrap_or_default()).collect()).collect();
        Grid { id: CELLS, widths: vec![88.; SEEN.1], top: self.top, left: self.left, cells, at: self.at, rows: rows + 1 }
    }
    fn current(&self) -> String {
        self.cells.get(self.at.0).and_then(|r| r.get(self.at.1)).cloned().unwrap_or_default()
    }
}

impl App {
    /// Entries of the menu of a sheet object.
    pub(in super::super) fn object_options(&mut self, i: usize) -> Vec<bar::Choice> {
        let chart = self.sheet_view().and_then(|v| v.sheet()).and_then(|h| h.only_chart(i));
        if chart.is_some_and(|c| c.member.is_some()) {
            vec![edit_chart()]
        } else if chart.is_some() {
            let mut v = vec![edit_chart(), crate::ui::save_picture::chart_entry(), op("Texto alternativo…", "", Action::WriterLayout(crate::ui::writer_layout::Am::Check(crate::ui::writer_layout::check_ui::CheckOp::Describe)))];
            if self.chosen_pivot_chart().is_some() {
                v.push(op(format!("{} ▸", crate::lang::tr("Tipo de gráfico dinámico")), "", Action::Data(super::super::data::DataAction::Tool(data_tools::Tool::Table(4)))));
            }
            v
        } else {
            self.picture_options(i)
        }
    }
    /// The chosen object of a document, or the only chosen shape of a slide, if it is a chart.
    pub(in super::super) fn chosen_chart(&mut self) -> bool {
        self.chart_place().is_some()
    }
    /// A double click on a chart that is chosen already: `true` if its dialog has been opened.
    pub(in super::super) fn double_click_chart(&mut self, x: f32, y: f32) -> bool {
        if self.dialog.is_some() {
            return false;
        }
        let open = self.is_chosen_at(x, y) && (matches!(self.view(), Some(View::Sheet(_))) || self.chosen_chart());
        if open {
            self.dnd = Drag::No;
            // In a group, the one that has been pressed.
            let at = self.sheet_view().and_then(|v| v.chart_at(x, y));
            let place = match (at, self.sheet_view()) {
                (Some(c), Some(v)) => Some((Place::Sheet { sheet: v.idx, object: c.object, member: c.member }, if v.rtl() { v.mirror_x(x) } else { x })),
                _ => self.chart_place().map(|p| (p, x)),
            };
            // On one of its titles, it is written there.
            if place.is_some_and(|(p, x)| self.write_title_at(p, (x, y))) {
                return true;
            }
            // On any other part, the page where it is changed.
            if !place.is_some_and(|(p, x)| self.format_there(p, x, y)) {
                self.open_chart_at(at);
            }
        }
        open
    }
    /// The dialog at the page of a part of that chart, with that part chosen in it.
    pub(in super::super) fn open_chart_part(&mut self, place: Place, part: Part) {
        self.open_chart_at(match place {
            Place::Sheet { object, member, .. } => Some(::spreadsheet::ChartAt { object, member }),
            _ => None,
        });
        let page = |i: u16| Act::Choose(TAB, i);
        let (acts, focus) = match part {
            Part::Area | Part::Wall => (vec![page(2), Act::Button(G_MORE)], AREA_FILL),
            Part::Table => (vec![page(2), Act::Button(G_MORE)], TABLE),
            Part::Title(Which::Chart) => (vec![page(2)], TITLE),
            Part::Legend => (vec![page(2)], LEGEND),
            Part::Labels(s) | Part::Label(s, _) => (vec![page(2), Act::Choose(OF_LABELS, s as u16 + 1)], OF_LABELS),
            Part::Title(w) => (vec![page(3), Act::Choose(AXIS, match w { Which::X => 0, Which::Y => 1, _ => 2 })], A_TITLE),
            Part::Axis(k) | Part::Grid(k) => (vec![page(3), Act::Choose(AXIS, k as u16)], AXIS),
            Part::Series(s) | Part::Trend(s) | Part::Errors(s) => (vec![page(4), Act::Choose(SERIES, s as u16)], SERIES),
            Part::Point(s, i) if i < MAX_POINTS => (vec![page(4), Act::Choose(SERIES, s as u16), Act::Choose(POINT, i as u16 + 1)], POINT),
            Part::Point(s, _) => (vec![page(4), Act::Choose(SERIES, s as u16)], SERIES),
        };
        for a in acts {
            if self.dialog.is_some() {
                self.dialog_action(a);
            }
        }
        if let Some(d) = &mut self.dialog {
            d.focus_on(focus);
        }
    }
    /// Whether what is at a point is the object that is already chosen: a chart in a sheet, any
    /// other in a document or a slide.
    pub(in super::super) fn is_chosen_at(&mut self, x: f32, y: f32) -> bool {
        let chosen = self.selected_object_id();
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Sheet(v)) => v.chart_at(x, y).is_some_and(|c| v.selected == Some(c.object)),
            Some(View::Word(v)) if v.slides.is_none() => chosen.is_some() && v.object_at_point(x, y).map(|o| o.id) == chosen,
            Some(View::Slides(v)) if v.text.is_none() => {
                let (sx, sy) = v.to_slide(x, y);
                inside(v.position.canvas, x, y) && v.shape_at(sx, sy).is_some_and(|id| v.sel == [id])
            }
            _ => false,
        }
    }
    pub(in super::super) fn chart_place(&mut self) -> Option<Place> {
        let object = self.selected_object_id();
        match self.tabs.get_mut(self.current).map(|p| &mut p.view)? {
            View::Word(v) => {
                let id = object?;
                v.with_editor(|e| e.is_chart(id)).filter(|x| *x).map(|_| Place::Word(Some(id)))
            }
            View::Slides(v) => {
                let (i, &[id]) = (v.current, v.sel.as_slice()) else { return None };
                v.editor.as_mut()?.is_chart(i, id).then_some(Place::Slide(i, Some(id)))
            }
            _ => None,
        }
    }
    /// The chart that is there, with what its cells say.
    pub(in super::super) fn chart_of(&mut self, place: Place) -> Option<Chart> {
        let f = &mut self.fonts;
        match (place, self.tabs.get_mut(self.current).map(|p| &mut p.view)?) {
            (Place::Sheet { sheet, object, member }, View::Sheet(v)) => {
                let g = v.workbook.sheets.get(sheet)?.chart(::spreadsheet::ChartAt { object, member })?;
                Some(v.workbook.refreshed_chart(g, sheet))
            }
            (Place::Word(Some(id)), View::Word(v)) => Some(v.editor_mut()?.chart(id)?.0),
            (Place::Slide(i, Some(id)), View::Slides(v)) => Some(v.editor.as_mut()?.chart(i, id, f)?.0),
            _ => None,
        }
    }
    /// Leaves a chart as it is there, or a new one, in one step; `false` if it cannot be.
    pub(in super::super) fn put_chart(&mut self, place: Place, g: &Chart, book: Option<Vec<u8>>) -> bool {
        let done = match place {
            Place::Sheet { sheet, object, member } => self.edit(|e, w| e.set_chart(&mut w.workbook, sheet, ::spreadsheet::ChartAt { object, member }, g)).is_some(),
            Place::Word(id) => self
                .in_word(|v, f| {
                    v.edit(f, |e, s| match id {
                        Some(id) => e.set_chart(s, id, g, book),
                        None => e.insert_chart(s, g, book.unwrap_or_default()),
                    })
                })
                .is_some(),
            Place::Slide(i, shape) => self
                .with_slides(|v, f| {
                    match shape {
                        Some(id) => v.editor.as_mut().ok_or("no existe esa diapositiva")?.set_chart(i, id, g, book, f),
                        None => v.insert_object(f, crate::ui::impress::placing::Fit::Fill, |e, i, f| e.insert_chart(i, g, book.unwrap_or_default(), f)).map(drop),
                    }
                })
                .is_some(),
        };
        if let (Place::Sheet { object, .. }, Some(v)) = (place, self.sheet_view()) {
            v.selected = Some(object);
        }
        if done && matches!(place, Place::Word(None)) {
            self.choose_written();
        }
        done
    }
    pub(in super::super) fn open_chart(&mut self) {
        self.open_chart_at(None);
    }
    fn open_chart_at(&mut self, at: Option<::spreadsheet::ChartAt>) {
        if !self.can_edit() {
            return;
        }
        if !matches!(self.view(), Some(View::Sheet(_))) {
            let place = self.chart_place();
            let f = &mut self.fonts;
            let found = match (place, self.tabs.get_mut(self.current).map(|p| &mut p.view)) {
                (Some(Place::Word(Some(id))), Some(View::Word(v))) => v.editor_mut().and_then(|e| e.chart(id)),
                (Some(Place::Slide(i, Some(id))), Some(View::Slides(v))) => v.editor.as_mut().and_then(|e| e.chart(i, id, f)),
                _ => None,
            };
            let (Some(place), Some((g, book))) = (place, found) else { return self.warn("Elige antes un gráfico pulsando en él") };
            let typed = if self.chart_link(place).is_some() { None } else { Typed::new(&g, book) };
            return self.chart_dialog(place, g, typed, 0);
        }
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.sheet() else { return };
        let Some(k) = v.selected else { return self.warn("Elige antes un gráfico pulsando en él") };
        let Some((at, g)) = at.filter(|c| c.object == k).or_else(|| h.only_chart(k)).and_then(|c| Some((c, h.chart(c)?))) else { return self.warn("Elige antes un gráfico pulsando en él") };
        if h.forbids(::spreadsheet::protection::Permission::Objects) {
            return self.warn("La hoja está protegida");
        }
        let place = Place::Sheet { sheet: v.idx, object: k, member: at.member };
        let g = v.workbook.refreshed_chart(g, v.idx);
        self.chart_dialog(place, g, None, 0);
    }
    /// A new one for a document or a slide, with some data to change.
    pub(in super::super) fn open_new_chart(&mut self) {
        if !self.can_edit() {
            return;
        }
        let place = match self.tabs.get(self.current).map(|p| &p.view) {
            Some(View::Word(_)) => Place::Word(None),
            Some(View::Slides(v)) => Place::Slide(v.current, None),
            _ => return,
        };
        // In the colours of the presentation.
        let fonts = &mut self.fonts;
        let theme = match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Slides(v)) => {
                let i = v.current;
                v.editor.as_mut().and_then(|e| e.chart_theme(i, fonts).ok())
            }
            _ => None,
        };
        let mut g = sample(preset::COLUMNS, &theme.unwrap_or_default());
        g.font.size = matches!(place, Place::Slide(..)).then_some(SLIDE_SIZE);
        self.chart_dialog(place, g, None, 0);
    }
    fn chart_dialog(&mut self, place: Place, g: Chart, typed: Option<Typed>, tab: usize) {
        let new = matches!(place, Place::Word(None) | Place::Slide(_, None));
        let typed = if new { Typed::new(&g, None) } else { typed };
        let rows = data_of(&g).is_some_and(|(_, r)| {
            // Values of a series that go along a row.
            let one = g.series().find_map(|s| Range::read(&s.refs[2].as_deref()?.replace('$', "")));
            one.map_or_else(|| by_rows(r, preset::kind_of(&g)), |o| o.f0 == o.f1 && o.c1 > o.c0)
        });
        let here = self.sheet_view().and_then(|v| v.sheet()).map(|h| h.name.clone()).unwrap_or_default();
        let real = match place {
            Place::Sheet { object, member, .. } => self.sheet_view().and_then(|v| v.sheet()).and_then(|h| {
                let o = h.objects.get(object)?;
                let w = ::spreadsheet::objects::bbox(&h, &o.anchor)[2] as f32 * 0.75;
                match (&o.content, member) {
                    (Object::Group(v), Some(k)) => v.members.get(k).map(|m| m.0[2] * w),
                    _ => Some(w),
                }
            }),
            Place::Word(Some(_)) => self.chosen_box().map(|b| b[2]),
            Place::Slide(_, Some(id)) => match self.tabs.get(self.current).map(|p| &p.view) {
                Some(View::Slides(v)) => v.shape(id).map(|f| f.bbox[2]),
                _ => None,
            },
            _ => None,
        };
        // As wide as a new one, more or less.
        let real = real.filter(|w| *w > 1.).unwrap_or(if matches!(place, Place::Slide(..)) { 504. } else { 432. });
        let linked = self.chart_link(place).map(|t| ooxml::chart::link::book_name(&t.replace('\\', "/")));
        let d = ChartDialog { linked, place, was: g.clone(), grid: g.y.grid_color, g, typed, tab, axis: 0, series: 0, point: 0, of_labels: 0, more: false, gone: vec![], by_rows: rows, text: 0, real, here, loaded: vec![] };
        self.open_dialog(Box::new(d), vec![], KIND);
        self.dialog_action(Act::Choose(TAB, tab as u16));
        if let Some(d) = &mut self.dialog {
            d.focus = KIND;
        }
    }
}

fn sample(kind: usize, theme: &ooxml::theme::Theme) -> Chart {
    let series = [1, 2, 3].map(|i| trf!("Serie {}", i));
    let categories = [1, 2, 3, 4].map(|i| trf!("Categoría {}", i));
    preset::sample(kind, &[&series[0], &series[1], &series[2]], &[&categories[0], &categories[1], &categories[2], &categories[3]], theme)
}
fn theme_of(colors: &[u32]) -> ooxml::theme::Theme {
    let mut t = ooxml::theme::Theme::default();
    t.colors.iter_mut().skip(4).zip(colors).for_each(|(a, b)| *a = *b);
    t
}

impl ChartDialog {
    fn sheet(&self) -> bool {
        matches!(self.place, Place::Sheet { .. })
    }
    /// Without the name of the sheet, if it is the one of the chart.
    fn near(&self, d: Option<(Option<String>, Range)>) -> String {
        data_text(&d.map(|(n, r)| (n.filter(|n| !n.eq_ignore_ascii_case(&self.here)), r)))
    }
    fn is_new(&self) -> bool {
        matches!(self.place, Place::Word(None) | Place::Slide(_, None))
    }
    fn group(&self) -> Group {
        self.g.groups.first().cloned().unwrap_or_default()
    }
    fn axis(g: &mut Chart, k: usize) -> &mut Axis {
        match k {
            0 => &mut g.x,
            1 => &mut g.y,
            _ => &mut g.y2,
        }
    }
    fn one(&self) -> Option<&Series> {
        self.g.series().nth(self.series)
    }
    fn series_names(&self) -> Vec<String> {
        self.g.series().take(ooxml::chart::MAX_SERIES).enumerate().map(|(i, s)| if s.name.trim().is_empty() { trf!("Serie {}", i + 1) } else { crate::lang::own(&s.name.chars().take(60).collect::<String>()) }).collect()
    }
    /// The texts this chart has, with their names.
    fn texts(&self) -> Vec<(&'static str, Text)> {
        let g = &self.g;
        let mut v = vec![("Todo el gráfico", Text::All), ("Título", Text::Title)];
        if g.modern.is_some() {
            return v;
        }
        if g.legend.is_some() {
            v.push(("Leyenda ", Text::Legend));
        }
        if g.series().any(|s| s.labels.any() || !s.point_labels.is_empty()) {
            v.push(("Etiquetas de datos", Text::Labels));
        }
        if self.group().kind.is_round() {
            return v;
        }
        let sideways = g.groups.iter().any(|q| q.kind == ChartKind::Bars { horizontal: true });
        let names = [["Título del eje horizontal", "Eje horizontal"], ["Título del eje vertical", "Eje vertical"], ["Título del eje secundario", "Eje secundario"]];
        for (k, a) in [&g.x, &g.y, &g.y2].into_iter().enumerate().take(if g.groups.iter().any(|q| q.secondary) { 3 } else { 2 }) {
            let [title, axis] = names[if sideways && k < 2 { 1 - k } else { k }];
            if a.title.is_some() {
                v.push((title, Text::AxisTitle(k)));
            }
            v.push((axis, Text::Axis(k)));
        }
        v
    }
    fn chosen_text(&self) -> Text {
        self.texts().get(self.text).map_or(Text::All, |t| t.1)
    }
    /// The letters of those texts, with what they take from the whole chart.
    fn letters(&self, of: Text) -> Font {
        let g = &self.g;
        let axis = |k: usize| [&g.x, &g.y, &g.y2][k.min(2)];
        let own = match of {
            Text::All => return g.font.clone(),
            Text::Title => &g.title_font,
            Text::Legend => &g.legend_font,
            Text::Labels => return g.series().find(|s| s.labels.any()).or(g.series().next()).map(|s| s.labels.font.over(&g.font)).unwrap_or_default(),
            Text::AxisTitle(k) => &axis(k).title_font,
            Text::Axis(k) => &axis(k).font,
        };
        let mut f = own.over(&g.font);
        // As they are drawn.
        if matches!(of, Text::Title | Text::AxisTitle(_)) {
            f.bold = f.bold.or(Some(true));
        }
        if of == Text::Title && own.size.is_none() {
            f.size = g.font.size.map(|s| (s * 12.).round() / 10.);
        }
        f
    }
    /// Changes something of those letters. If it is for the whole chart, none keeps its own.
    fn set_letters(g: &mut Chart, of: Text, part: Trait, new: &Font) {
        let is = |t: Text| of == t || of == Text::All;
        let none = Font::default();
        let own = if of == Text::All { &none } else { new };
        if of == Text::All {
            part.copy(&mut g.font, new);
        }
        if is(Text::Title) {
            part.copy(&mut g.title_font, own);
        }
        if is(Text::Legend) {
            part.copy(&mut g.legend_font, own);
        }
        if is(Text::Labels) {
            Self::set_labels(g, 0, |l| part.copy(&mut l.font, own));
        }
        for (k, a) in [&mut g.x, &mut g.y, &mut g.y2].into_iter().enumerate() {
            if is(Text::AxisTitle(k)) {
                part.copy(&mut a.title_font, own);
            }
            if is(Text::Axis(k)) {
                part.copy(&mut a.font, own);
            }
        }
    }
    /// What the fields of this page say, from the chart.
    fn load(&mut self, d: &mut Dialog) {
        let mut v: Vec<(u8, String)> = vec![];
        let q = self.group();
        match self.tab {
            0 => {
                if let Some(s) = &q.split {
                    let n = s.of(q.series.first().unwrap_or(&Series::default())).iter().filter(|x| **x).count();
                    v.extend([(SPLIT_N, n.to_string()), (SPLIT_SIZE, s.size.to_string())]);
                }
                v.extend([(GAP, q.gap.to_string()), (OVERLAP, q.overlap.to_string()), (HOLE, q.hole.to_string()), (ANGLE, shown(Some(q.angle as f64))), (TILT, shown(q.tilt.map(|t| t as f64))), (PERSPECTIVE, shown(q.solid.as_ref().map(|s| s.perspective as f64 / 2.)))]);
                if let Some(b) = self.bins() {
                    v.extend([(BIN_SIZE, shown(b.width.or(b.count.map(|n| n as f64)))), (UNDER, shown(b.under)), (OVER, shown(b.over))]);
                }
            }
            1 if self.sheet() => {
                v.push((RANGE, self.near(data_of(&self.g))));
                if let Some(s) = self.one() {
                    let r = [&s.refs[0], &s.refs[2], &s.refs[1], &s.size_ref];
                    v.extend(REFS.iter().zip(r).map(|(id, r)| (*id, {
                        let r = r.clone().unwrap_or_default();
                        read_data(&r).map_or_else(|_| r.replace('$', ""), |x| self.near(Some(x)))
                    })));
                }
            }
            1 => v.extend(self.typed.as_ref().map(|t| (CELLS, t.current()))),
            2 => {
                let l = self.labels();
                let cells = self.cells_of().and_then(|k| self.g.series().nth(k)).filter(|s| s.labels.cells).and_then(|s| s.label_ref.clone()).unwrap_or_default();
                let cells = read_data(&cells).map_or(cells, |x| self.near(Some(x)));
                v.extend([(TITLE, self.g.title.clone().unwrap_or_default()), (L_FORMAT, l.format.unwrap_or_default()), (L_CELLS, cells)]);
            }
            3 => {
                let a = Self::axis(&mut self.g, self.axis).clone();
                let dated = self.dated();
                let end = |v: Option<f64>| if dated { v.map(|v| forms::date_text(v as i64 - EPOCH)).unwrap_or_default() } else { shown(v) };
                v.extend([(A_TITLE, a.title.unwrap_or_default()), (A_MIN, end(a.min)), (A_MAX, end(a.max)), (A_STEP, shown(a.step)), (A_FORMAT, a.format.unwrap_or_default()), (A_TURN, shown(a.turn.map(|t| t as f64))), (A_AT, shown(a.cross)), (A_MINOR_STEP, shown(a.minor_step))]);
            }
            5 => {
                let f = self.letters(self.chosen_text());
                v.extend([(FONT, f.name.unwrap_or_default()), (SIZE, f.size.map(picker::size_text).unwrap_or_default())]);
            }
            _ => {
                if let Some(s) = self.one() {
                    let t = s.trends.first();
                    let n = match t.map(|t| t.kind) {
                        Some(TrendKind::Poly(n)) => n as u32,
                        Some(TrendKind::Moving(n)) => n,
                        _ => 2,
                    };
                    let e = vertical(s).map(|e| amount(&e.size).unwrap_or(1.));
                    let apart = match self.point.checked_sub(1) {
                        Some(p) => s.point_explosion.iter().find(|x| x.0 == p).map_or(s.explosion, |x| x.1),
                        None => s.explosion,
                    };
                    let label = self.point.checked_sub(1).and_then(|p| s.point_labels.iter().find(|x| x.0 == p)?.1.as_ref()).map(|l| typed_label(&l.text));
                    v.extend([
                        (P_LABEL, label.unwrap_or_default()),
                        (WIDTH, shown(s.width.map(|w| w as f64))),
                        (M_SIZE, shown(s.marker.and_then(|m| m.size).map(|w| w as f64))),
                        (DEGREE, n.to_string()),
                        (FORWARD, shown(t.map(|t| t.forward))),
                        (BACKWARD, shown(t.map(|t| t.backward))),
                        (INTERCEPT, shown(t.and_then(|t| t.intercept))),
                        (T_NAME, t.and_then(|t| t.name.clone()).unwrap_or_default()),
                        (E_ACROSS_SIZE, shown(s.errors.iter().find(|e| e.horizontal).and_then(|e| amount(&e.size)))),
                        (E_SIZE, shown(e)),
                        (APART, apart.to_string()),
                    ]);
                }
            }
        }
        for (id, s) in &v {
            d.set(*id, s);
        }
        if self.tab == 1 && !self.sheet() {
            if let Some(f) = d.fields.get_mut(&CELLS) {
                f.all();
            }
        }
        self.loaded = v;
    }
    fn labels(&self) -> Labels {
        let s = match self.of_labels {
            0 => self.g.series().find(|s| s.labels.any()).or(self.g.series().next()),
            k => self.g.series().nth(k - 1),
        };
        s.map(|s| s.labels.clone()).unwrap_or_default()
    }
    /// The series whose labels may take their texts from some cells, if a single one is chosen.
    fn cells_of(&self) -> Option<usize> {
        self.of_labels.checked_sub(1).or((self.g.series().count() == 1).then_some(0))
    }
    fn set_labels(g: &mut Chart, of: usize, f: impl Fn(&mut Labels)) {
        for (i, s) in g.series_mut().enumerate() {
            if of == 0 || of == i + 1 {
                f(&mut s.labels);
                s.point_labels.iter_mut().filter_map(|p| p.1.as_mut()).for_each(&f);
            }
        }
    }
    /// Text of a field that is no longer what it was.
    fn changed<'d>(&self, d: &'d Dialog, id: u8) -> Option<&'d str> {
        let was = &self.loaded.iter().find(|x| x.0 == id)?.1;
        Some(d.text(id)).filter(|t| t.trim() != was.trim())
    }
    /// Puts in the chart what was typed in the fields of this page.
    fn take(&self, d: &Dialog, g: &mut Chart) -> Result<(), String> {
        let within = |id: u8, a: f64, b: f64| -> Result<Option<Option<f64>>, String> {
            let Some(t) = self.changed(d, id) else { return Ok(None) };
            match field_number(t)? {
                Some(v) if v < a || v > b => Err(trf!("Escribe un número entre {} y {}", a, b)),
                v => Ok(Some(v)),
            }
        };
        // The same for what a file keeps without decimals; `50%` is what a field of percentages says.
        let entire = |id: u8, a: f64, b: f64| -> Result<Option<Option<f64>>, String> {
            let Some(t) = self.changed(d, id) else { return Ok(None) };
            match field_number(t.trim().trim_end_matches('%'))?.map(whole).transpose()? {
                Some(v) if v < a || v > b => Err(trf!("Escribe un número entre {} y {}", a, b)),
                v => Ok(Some(v)),
            }
        };
        match self.tab {
            0 => {
                let (size, under, over) = (within(BIN_SIZE, 0., f64::MAX)?, within(UNDER, f64::MIN, f64::MAX)?, within(OVER, f64::MIN, f64::MAX)?);
                if let Some(Modern::Histogram(b) | Modern::Pareto(Some(b))) = &mut g.modern {
                    if let Some(v) = size.flatten().filter(|v| *v > 0.) {
                        if b.count.is_some() {
                            if !(1. ..=500.).contains(&v) {
                                return Err(trf!("Escribe un número entre {} y {}", 1, 500));
                            }
                            b.count = Some(whole(v)? as usize);
                        } else {
                            b.width = b.width.map(|_| v);
                        }
                    }
                    (b.under, b.over) = (under.unwrap_or(b.under), over.unwrap_or(b.over));
                }
                let (apart, second) = (entire(SPLIT_N, 0., 1000.)?, entire(SPLIT_SIZE, 5., 200.)?);
                let (gap, overlap, hole, angle) = (entire(GAP, 0., 500.)?, entire(OVERLAP, -100., 100.)?, entire(HOLE, 10., 90.)?, entire(ANGLE, 0., 360.)?);
                let least = if self.group().solid.is_some() { -90. } else if self.group().kind.is_round() { 10. } else { 0. };
                let (tilt, perspective) = (entire(TILT, least, 90.)?, within(PERSPECTIVE, 0., 100.)?);
                for q in &mut g.groups {
                    if let Some(v) = tilt.filter(|_| q.tilt.is_some()) {
                        q.tilt = Some(v.map_or(if q.is_cake() { 30. } else { Solid::SEEN.0 }, |v| v as f32));
                    }
                    if let (Some(v), Some(s)) = (perspective, &mut q.solid) {
                        s.perspective = v.map_or(Ok(30.), |v| whole(v * 2.))? as u32;
                    }
                    if let Some(v) = gap.filter(|_| matches!(q.kind, ChartKind::Bars { .. })) {
                        q.gap = v.unwrap_or(150.) as u32;
                    }
                    if let Some(v) = overlap.filter(|_| matches!(q.kind, ChartKind::Bars { .. }) && q.grouping == Grouping::No) {
                        q.overlap = v.unwrap_or(0.) as i32;
                    }
                    if let Some(v) = hole {
                        q.hole = v.unwrap_or(50.) as u32;
                    }
                    if let Some(s) = &mut q.split {
                        if let Some(v) = apart {
                            s.apart = v.map_or(Apart::Automatic, |n| Apart::Last(n as usize));
                        }
                        if let Some(v) = second {
                            s.size = v.unwrap_or(75.) as u32;
                        }
                    }
                    if let Some(v) = angle {
                        q.angle = v.unwrap_or(0.) as f32 % 360.;
                    }
                }
            }
            2 => {
                if let Some(t) = self.changed(d, TITLE) {
                    if g.title.is_none() && g.title_font.is_empty() && g.font.size.is_none() {
                        g.title_font.size = Some(TITLE_SIZE);
                    }
                    (g.title, g.title_ref, g.no_title) = (text(t), None, text(t).is_none());
                }
                if let Some(t) = self.changed(d, L_FORMAT) {
                    Self::set_labels(g, self.of_labels, |l| l.format = text(t));
                }
            }
            3 => {
                let log = Self::axis(g, self.axis).log.is_some();
                let measured = self.axis > 0 || self.group().kind.is_xy();
                let turn = within(A_TURN, -90., 90.)?;
                let dated = self.dated();
                let end = |id: u8| -> Result<Option<Option<f64>>, String> {
                    let Some(t) = self.changed(d, id).filter(|_| dated) else { return within(id, f64::MIN, f64::MAX) };
                    if t.trim().is_empty() {
                        return Ok(Some(None));
                    }
                    let day = forms::read_date(t).map(|d| (d + EPOCH) as f64).filter(|d| *d >= 1.);
                    day.map(|d| Some(Some(d))).ok_or_else(|| "Escribe una fecha".to_string())
                };
                let (min, max, step) = (end(A_MIN)?, end(A_MAX)?, within(A_STEP, 0., f64::MAX)?);
                let (cross, minor) = (within(A_AT, f64::MIN, f64::MAX)?, within(A_MINOR_STEP, 0., f64::MAX)?);
                let a = Self::axis(g, self.axis);
                if let Some(t) = self.changed(d, A_TITLE) {
                    a.title = text(t);
                }
                if let Some(t) = self.changed(d, A_FORMAT) {
                    (a.format, a.linked) = (text(t), false);
                }
                a.turn = turn.map_or(a.turn, |t| t.map(|t| t as f32));
                a.min = min.unwrap_or(a.min);
                a.max = max.unwrap_or(a.max);
                a.step = step.unwrap_or(a.step).filter(|s| *s > 0.);
                a.minor_step = minor.unwrap_or(a.minor_step).filter(|s| *s > 0.);
                // What the file already had is nobody's mistake, and in an axis of dates each one has its unit.
                if measured && matches!((a.step, a.minor_step), (Some(x), Some(y)) if y >= x) {
                    if minor.is_some() {
                        return Err("El intervalo secundario tiene que ser menor que el principal".into());
                    } else if step.is_some() {
                        a.minor_step = None;
                    }
                }
                a.cross = cross.unwrap_or(a.cross);
                if matches!((a.min, a.max), (Some(x), Some(y)) if x >= y) {
                    return Err("El mínimo tiene que ser menor que el máximo".into());
                }
                if log && (min.flatten().is_some_and(|v| v <= 0.) || max.flatten().is_some_and(|v| v <= 0.)) {
                    return Err("En una escala logarítmica solo hay números mayores que cero".into());
                }
            }
            4 => {
                let (width, size, degree) = (within(WIDTH, 0., 100.)?, entire(M_SIZE, 2., 72.)?, entire(DEGREE, 2., 255.)?);
                let (error, apart, forward) = (within(E_SIZE, 0., f64::MAX)?, entire(APART, 0., 400.)?, within(FORWARD, 0., 1e6)?);
                let (backward, intercept, across) = (within(BACKWARD, 0., 1e6)?, within(INTERCEPT, f64::MIN, f64::MAX)?, within(E_ACROSS_SIZE, 0., f64::MAX)?);
                let Some(s) = g.series_mut().nth(self.series) else { return Ok(()) };
                if let (Some(p), Some(t)) = (self.point.checked_sub(1), self.changed(d, P_LABEL)) {
                    let text = read_label(t);
                    let had = s.point_labels.iter().find(|x| x.0 == p).and_then(|x| x.1.clone());
                    s.point_labels.retain(|x| x.0 != p);
                    let mut own = Labels { text, ..had.unwrap_or_else(|| s.labels.clone()) };
                    if own.text.is_empty() {
                        // Again like those of the series.
                        own = s.labels.clone();
                    } else if !(own.value || own.percent || own.category || own.series) {
                        own.value = true;
                    }
                    if own != s.labels {
                        s.point_labels.push((p, Some(own)));
                        s.point_labels.light_sort_by_key(|x| x.0);
                    }
                }
                if let Some(w) = width {
                    s.width = w.map(|w| w as f32);
                }
                if let Some(v) = size {
                    s.marker.get_or_insert_with(Default::default).size = v.map(|v| v as f32);
                }
                if let Some(t) = s.trends.first_mut() {
                    match (&mut t.kind, degree.flatten()) {
                        (TrendKind::Poly(_), Some(n)) if n > 6. => return Err(trf!("Escribe un número entre {} y {}", 2, 6)),
                        (TrendKind::Poly(k), Some(n)) => *k = n as u8,
                        (TrendKind::Moving(k), Some(n)) => *k = n as u32,
                        _ => {}
                    }
                    if let Some(v) = forward {
                        t.forward = v.unwrap_or(0.);
                    }
                    if let Some(v) = backward {
                        t.backward = v.unwrap_or(0.);
                    }
                    t.intercept = intercept.unwrap_or(t.intercept);
                    if let Some(n) = self.changed(d, T_NAME) {
                        t.name = text(n);
                    }
                }
                for (v, horizontal) in [(error, false), (across, true)] {
                    let Some(v) = v.flatten() else { continue };
                    for e in s.errors.iter_mut().filter(|e| e.horizontal == horizontal) {
                        if let ErrorSize::Fixed(x) | ErrorSize::Percent(x) | ErrorSize::Deviation(x) = &mut e.size {
                            *x = v;
                        }
                    }
                }
                if let Some(v) = apart {
                    let v = v.unwrap_or(0.) as u32;
                    match self.point.checked_sub(1) {
                        Some(p) => {
                            s.point_explosion.retain(|x| x.0 != p);
                            s.point_explosion.push((p, v));
                            s.point_explosion.light_sort();
                        }
                        None => {
                            s.explosion = v;
                            s.point_explosion.clear();
                        }
                    }
                }
            }
            5 => {
                let of = self.chosen_text();
                if let Some(t) = self.changed(d, FONT) {
                    Self::set_letters(g, of, Trait::Name, &Font { name: text(t), ..Default::default() });
                }
                if let Some(t) = self.changed(d, SIZE) {
                    let size = text(t).map(|t| picker::read_size(&t).ok_or("El tamaño va de 1 a 1638 puntos")).transpose()?;
                    Self::set_letters(g, of, Trait::Size, &Font { size, ..Default::default() });
                }
            }
            _ => {}
        }
        Ok(())
    }
    /// Leaves in the chart everything that was typed in this page, also cells and ranges.
    fn commit(&mut self, app: &mut App, d: &Dialog) -> Result<(), String> {
        let mut g = self.g.clone();
        self.take(d, &mut g)?;
        self.g = g;
        if self.tab == 2 && self.sheet() {
            return self.read_label_cells(app, d);
        }
        if self.tab != 1 {
            return Ok(());
        }
        let Place::Sheet { sheet, .. } = self.place else {
            if let (Some(t), true) = (&mut self.typed, self.loaded.iter().any(|x| x.0 == CELLS)) {
                if t.current() != d.text(CELLS) {
                    t.put(t.at, d.text(CELLS));
                    self.apply_cells();
                }
            }
            return Ok(());
        };
        if self.changed(d, RANGE).is_some() {
            return self.read_range(app, d);
        }
        let new: Vec<(usize, String)> = REFS.iter().enumerate().filter_map(|(i, id)| Some((i, self.changed(d, *id)?.trim().to_string()))).collect();
        if new.is_empty() {
            return Ok(());
        }
        let mut g = self.g.clone();
        let s = g.series_mut().nth(self.series).ok_or("El gráfico no tiene series")?;
        for (i, t) in new {
            let r = if t.is_empty() {
                None
            } else {
                match typed_data(app, &t) {
                    Ok(x) => Some(absolute(app, sheet, x)?),
                    // The name may be written as it is.
                    Err(_) if i == 0 => {
                        s.name = t;
                        s.refs[0] = None;
                        continue;
                    }
                    Err(e) => return Err(e),
                }
            };
            match i {
                0 => {
                    if r.is_none() {
                        s.name.clear();
                    }
                    s.refs[0] = r;
                }
                1 => s.refs[2] = Some(r.ok_or("Escribe dónde están los valores")?),
                2 => {
                    if r.is_none() {
                        s.categories.clear();
                        s.levels.clear();
                        s.xs = if s.xs.is_empty() { vec![] } else { (1..=s.values.len()).map(|i| i as f64).collect() };
                    }
                    s.refs[1] = r;
                }
                _ => s.size_ref = r,
            }
        }
        self.g = app.sheet_view().ok_or("No hay esa hoja")?.workbook.refreshed_chart(&g, sheet);
        Ok(())
    }
    /// The labels of a series take their texts from the cells that are typed.
    fn read_label_cells(&mut self, app: &mut App, d: &Dialog) -> Result<(), String> {
        let (Place::Sheet { sheet, .. }, Some(t), Some(k)) = (self.place, self.changed(d, L_CELLS), self.cells_of()) else { return Ok(()) };
        let r = text(t).map(|t| typed_data(app, &t).and_then(|x| absolute(app, sheet, x))).transpose()?;
        let mut g = self.g.clone();
        let on = r.is_some();
        Self::set_labels(&mut g, k + 1, |l| l.cells = on);
        if let Some(s) = g.series_mut().nth(k) {
            (s.label_ref, s.label_cells) = (r, vec![]);
        }
        self.g = app.sheet_view().ok_or("No hay esa hoja")?.workbook.refreshed_chart(&g, sheet);
        Ok(())
    }
    /// The chart takes its data from the range that is typed.
    fn read_range(&mut self, app: &mut App, d: &Dialog) -> Result<(), String> {
        let Place::Sheet { sheet, .. } = self.place else { return Ok(()) };
        let (h, r) = typed_data(app, d.text(RANGE))?;
        let v = app.sheet_view().ok_or("No hay esa hoja")?;
        let i = match h {
            Some(h) => v.workbook.sheet_index(&h).ok_or("No hay esa hoja")?,
            None => sheet,
        };
        self.g = with_data(&v.workbook, &self.g, i, r, Some(self.by_rows))?;
        Ok(())
    }
    fn apply_cells(&mut self) {
        let Some(t) = &mut self.typed else { return };
        data::apply(&mut self.g, &t.table(), data::SHEET);
        t.renumber();
    }
    /// The grid again, once the chart orders its data in another way.
    fn reload_cells(&mut self) {
        if let Some(t) = &mut self.typed {
            let n = data::table(&self.g);
            (t.cells, t.columns) = (cells_of(&n), n.columns);
            t.go(t.at.0, t.at.1);
        }
    }
    fn series_kind(&self) -> Option<&Group> {
        preset::place(&self.g, self.series).and_then(|(i, _)| self.g.groups.get(i))
    }
    fn swap(&mut self) -> Result<(), String> {
        let Some(t) = &mut self.typed else { return Ok(()) };
        let n = data::transposed(&t.table()).ok_or("Estos datos no se pueden poner al revés")?;
        (t.cells, t.columns) = (cells_of(&n), n.columns);
        t.go(1, 1);
        self.apply_cells();
        Ok(())
    }
    /// Without the row or the column of the chosen cell.
    fn delete_cells(&mut self, column: bool) -> Result<(), String> {
        let Some(t) = &mut self.typed else { return Ok(()) };
        let (r, c) = t.at;
        if column {
            let k = match t.columns.get(c) {
                Some(Column::Values(k) | Column::Sizes(k)) => *k,
                _ => return Err("Elige antes la columna de una serie".into()),
            };
            if t.columns.iter().filter(|c| matches!(c, Column::Values(_))).count() < 2 {
                return Err("El gráfico necesita al menos una serie".into());
            }
            let gone: Vec<bool> = t.columns.iter().map(|c| matches!(c, Column::Values(x) | Column::Sizes(x) if *x == k)).collect();
            for r in &mut t.cells {
                let mut i = 0;
                r.retain(|_| {
                    i += 1;
                    !gone[i - 1]
                });
            }
            let mut i = 0;
            t.columns.retain(|_| {
                i += 1;
                !gone[i - 1]
            });
        } else {
            if r == 0 || r >= t.cells.len() {
                return Err("Elige antes una fila con datos".into());
            }
            t.cells.remove(r);
        }
        self.apply_cells();
        if let Some(t) = &mut self.typed {
            t.go(r, c);
        }
        Ok(())
    }
    fn paste(&mut self, p: &Pasted) {
        let new = self.is_new();
        let Some(t) = &mut self.typed else { return };
        let (r, c) = t.at;
        let cells = p.cells(data::MAX_ROWS, ooxml::chart::MAX_SERIES);
        if new && t.takes(&cells) {
            t.go(1, 1);
            return self.apply_cells();
        }
        for (i, row) in cells.iter().enumerate() {
            for (j, s) in row.iter().enumerate() {
                t.put((r + i, c + j), s);
            }
        }
        self.apply_cells();
    }
    /// What a control does. Tells whether the fields have to be filled in again.
    fn change(&mut self, a: Act) -> Result<(), String> {
        let (of, k, axis, point) = (self.of_labels, self.series, self.axis, self.point);
        match a {
            Act::Choose(TAB, i) => (self.tab, self.more) = (i as usize % TABS.len(), false),
            Act::Button(A_MORE | S_MORE | G_MORE) => self.more = !self.more,
            Act::Toggle(HIDDEN) => self.g.hidden_cells = !self.g.hidden_cells,
            Act::Choose(L_SEPARATOR, i) => {
                let s = SEPARATORS[i as usize % SEPARATORS.len()].1;
                Self::set_labels(&mut self.g, of, |l| l.separator = Some(s.into()));
            }
            Act::Choose(A_TEXTS, i) => Self::axis(&mut self.g, axis).ticks = TEXT_PLACES[i as usize % 4].1,
            Act::Choose(A_KIND, i) => {
                self.g.x.time.how = CATEGORIES[i as usize % 3].1;
            }
            Act::Choose(A_BASE, i) => self.g.x.time.base = SPANS_OF_TIME[i as usize % 4].1,
            Act::Choose(A_STEP_UNIT, i) => {
                self.g.x.time.step = SPANS_OF_TIME[i as usize % 3 + 1].1;
                self.g.x.step = self.g.x.step.or(Some(1.));
            }
            Act::Choose(A_MARKS, i) => Self::axis(&mut self.g, axis).marks = MARK_NAMES[i as usize % 4].1,
            Act::Choose(A_MINOR_MARKS, i) => Self::axis(&mut self.g, axis).minor_marks = MARK_NAMES[i as usize % 4].1,
            Act::Choose(A_CROSS, i) => {
                let a = Self::axis(&mut self.g, axis);
                // The first category is the first one there is.
                (a.at_end, a.cross) = (i == 1, (i == 2).then(|| a.cross.unwrap_or(1.)));
            }
            Act::Color(A_LINE, c) => Self::axis(&mut self.g, axis).line = c.map_or(AxisLine::Automatic, AxisLine::Color),
            Act::Color(id @ (AREA_FILL | AREA_LINE | WALL_FILL | WALL_LINE), c) => {
                let k = if id <= AREA_LINE { &mut self.g.area } else { &mut self.g.wall };
                *(if matches!(id, AREA_FILL | WALL_FILL) { &mut k.fill } else { &mut k.line }) = c.map_or(AxisLine::None, AxisLine::Color);
            }
            Act::Toggle(LISTED) => {
                if let Some(s) = self.g.series_mut().nth(k) {
                    s.unlisted = !s.unlisted;
                }
            }
            Act::Color(T_COLOR, c) => {
                if let Some(t) = self.g.series_mut().nth(k).and_then(|s| s.trends.first_mut()) {
                    t.color = c;
                }
            }
            Act::Choose(E_SIDES, i) => self.each_error(|e| (e.plus, e.minus) = SIDES[i as usize % 3].1),
            Act::Toggle(E_CAP) => {
                let on = !self.one().and_then(|s| s.errors.first()).is_some_and(|e| e.cap);
                self.each_error(|e| e.cap = on);
            }
            Act::Color(E_COLOR, c) => self.each_error(|e| e.color = c),
            Act::Toggle(LINKS | LAST_TOTAL | TOTAL) => {
                let last = self.one().map_or(0, |s| s.values.len()).checked_sub(1);
                let at = if matches!(a, Act::Toggle(LAST_TOTAL)) { last } else { point.checked_sub(1) };
                if let Some(Modern::Waterfall { totals, links }) = &mut self.g.modern {
                    match at {
                        _ if matches!(a, Act::Toggle(LINKS)) => *links = !*links,
                        Some(p) if totals.contains(&p) => totals.retain(|t| *t != p),
                        Some(p) => totals.push(p),
                        None => {}
                    }
                }
            }
            Act::Toggle(BY_BINS) => {
                if let Some(Modern::Pareto(b)) = &mut self.g.modern {
                    *b = if b.is_some() { None } else { Some(Bins::default()) };
                }
            }
            Act::Choose(BINS, i) => {
                // Those that were being drawn are the ones to start from.
                let v = self.one().map(|s| s.values.clone()).unwrap_or_default();
                if let Some(b) = self.bins_mut() {
                    let n = b.count(&v).0.len().max(1);
                    let numbers = v.iter().flatten();
                    let (lo, hi) = numbers.fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
                    let width = Some((hi - lo) / n as f64).filter(|w| w.is_finite() && *w > 0.).unwrap_or(1.);
                    (b.width, b.count) = match i {
                        1 => (Some(b.width.unwrap_or(width)), None),
                        2 => (None, Some(n)),
                        _ => (None, None),
                    };
                }
            }
            Act::Toggle(id) if BOX.contains(&id) => {
                if let Some(Modern::Boxes { inclusive, mean, mean_line, points, outliers }) = &mut self.g.modern {
                    let v = [mean, mean_line, points, outliers, inclusive].into_iter().nth((id - BOX[0]) as usize);
                    if let Some(v) = v {
                        *v = !*v;
                    }
                }
            }
            Act::Choose(KIND, i) => {
                if self.g.pivot.is_some() && !::spreadsheet::pivot_charts::suits(i as usize) {
                    return Err("Ese tipo de gráfico no vale para una tabla dinámica".into());
                }
                let kind = i as usize % (CHARTS.len() + MODERN.len());
                // A new one that is as it came shows the best example for each kind.
                if self.is_new() && self.g == self.was {
                    let mut new = Chart { font: self.g.font.clone(), ..sample(kind, &theme_of(&self.g.colors)) };
                    if new.y.grid {
                        new.y.grid_color = self.grid;
                    }
                    self.g = new;
                    self.was = self.g.clone();
                    self.typed = Typed::new(&self.g, None);
                } else {
                    if kind == preset::STOCK && self.g.series().count() < 3 {
                        return Err("Para un gráfico de cotización hacen falta tres series (máximo, mínimo y cierre) o cuatro (apertura, máximo, mínimo y cierre)".into());
                    }
                    if kind == preset::COMBINED && self.g.series().count() < 2 {
                        return Err("Para un gráfico de columnas y líneas hacen falta dos series o más".into());
                    }
                    preset::set_kind(&mut self.g, kind);
                    if let Some(q) = self.g.groups.first_mut().filter(|q| q.kind == ChartKind::Stock) {
                        q.candles = q.series.len() == 4;
                    }
                    self.reload_cells();
                }
                (self.series, self.point, self.of_labels, self.axis) = (0, 0, 0, 0);
            }
            Act::Choose(GROUPING, i) => {
                let v = GROUPINGS[i as usize % 3].1;
                for q in self.g.groups.iter_mut().filter(|q| q.kind.stacks()) {
                    q.grouping = v;
                    if matches!(q.kind, ChartKind::Bars { .. }) {
                        q.overlap = if v == Grouping::No { 0 } else { 100 };
                    }
                    if v != Grouping::No {
                        q.series.iter_mut().for_each(|s| {
                            s.trends.clear();
                            s.errors.clear();
                        });
                    }
                }
            }
            Act::Toggle(MARKERS) => {
                let on = !self.markers();
                for q in self.g.groups.iter_mut().filter(|q| q.kind.is_line() && q.kind != ChartKind::Stock) {
                    q.markers = on;
                    q.series.iter_mut().for_each(|s| {
                        s.marker = match s.marker {
                            Some(m) if on && m.symbol != Symbol::None => Some(m),
                            _ if on => None,
                            m => Some(Marker { symbol: Symbol::None, ..m.unwrap_or_default() }),
                        }
                    });
                }
            }
            Act::Toggle(SMOOTH) => {
                let on = !self.g.series().any(|s| s.smooth);
                self.g.groups.iter_mut().filter(|q| matches!(q.kind, ChartKind::Lines | ChartKind::Dispersion)).flat_map(|q| &mut q.series).for_each(|s| {
                    s.smooth = on;
                    s.line |= on;
                });
                if on {
                    self.g.groups.iter_mut().for_each(|q| q.step = Step::No);
                }
            }
            Act::Choose(PIE_AS, i) => {
                for q in self.g.groups.iter_mut().filter(|q| q.kind == ChartKind::Circular { stub: false }) {
                    // With part of it aside it is always flat.
                    q.tilt = q.tilt.filter(|_| i == 0);
                    q.split = (i > 0).then(|| Split { bar: i == 2, ..q.split.take().unwrap_or_default() });
                    q.counterclockwise &= i == 0;
                }
            }
            Act::Toggle(id @ (WIRE | ABOVE)) => {
                for q in &mut self.g.groups {
                    let ChartKind::Surface { wire } = &mut q.kind else { continue };
                    if id == WIRE {
                        *wire = !*wire;
                    } else if q.tilt.is_some_and(|t| t >= 90.) {
                        (q.tilt, q.angle) = (Some(15.), 20.);
                    } else {
                        (q.tilt, q.angle) = (Some(90.), 0.);
                    }
                }
            }
            Act::Toggle(SOLID) => self.g.set_solid(!self.g.is_solid()),
            Act::Toggle(id @ (DEEP | SQUARE)) => {
                for s in self.g.groups.iter_mut().filter_map(|q| q.solid.as_mut()) {
                    let on = if id == DEEP { &mut s.deep } else { &mut s.square };
                    *on = !*on;
                }
            }
            Act::Choose(BODY, i) => {
                for q in &mut self.g.groups {
                    q.solid.iter_mut().for_each(|s| s.body = BODIES_3D[(i as usize).min(BODIES_3D.len() - 1)].1);
                    q.series.iter_mut().for_each(|s| s.body = None);
                }
            }
            Act::Toggle(LEFTWARD) => self.g.groups.iter_mut().for_each(|q| q.counterclockwise = !q.counterclockwise),
            Act::Toggle(CANDLES) => self.g.groups.iter_mut().for_each(|q| q.candles = !q.candles && q.series.len() == 4),
            Act::Toggle(id @ (DROPS | SPANS | BODIES)) => {
                let q = self.g.groups.iter().filter(|q| matches!(q.kind, ChartKind::Lines | ChartKind::Area));
                let on = !q.clone().any(|q| [q.drops, q.spans, q.candles][(id - DROPS) as usize]);
                for q in self.g.groups.iter_mut().filter(|q| q.kind == ChartKind::Lines || q.kind == ChartKind::Area && id == DROPS) {
                    *[&mut q.drops, &mut q.spans, &mut q.candles][(id - DROPS) as usize] = on;
                }
            }
            Act::Toggle(STEPPED) => {
                let on = !self.stepped();
                for q in self.g.groups.iter_mut().filter(|q| matches!(q.kind, ChartKind::Lines | ChartKind::Dispersion)) {
                    q.step = if on { Step::Start } else { Step::No };
                    if on {
                        q.series.iter_mut().for_each(|s| (s.smooth, s.line) = (false, true));
                    }
                }
            }
            Act::Toggle(TABLE) => self.g.table = if self.g.table.is_some() { None } else { Some(DataTable::default()) },
            Act::Toggle(TABLE_KEYS) => self.g.table.iter_mut().for_each(|t| t.keys = !t.keys),
            Act::Choose(A_UNITS, i) => {
                let a = Self::axis(&mut self.g, axis);
                let had = a.units.take();
                a.units = Units::named(UNITS[i as usize % UNITS.len()].1).map(|by| Units { by, shown: had.is_none_or(|u| u.shown), text: None });
            }
            Act::Toggle(A_UNITS_SHOWN) => Self::axis(&mut self.g, axis).units.iter_mut().for_each(|u| u.shown = !u.shown),
            Act::Toggle(FILLED) => {
                for q in &mut self.g.groups {
                    if let ChartKind::Radar { filled } = &mut q.kind {
                        *filled = !*filled;
                    }
                }
            }
            Act::Button(SWAP) => self.swap()?,
            Act::Button(x @ (DELETE_ROW | DELETE_COLUMN)) => self.delete_cells(x == DELETE_COLUMN)?,
            Act::Grid(_, x) => {
                if let Some(t) = &mut self.typed {
                    let (r, c) = t.at;
                    match x {
                        GridOp::At(r, c) => t.go(r as usize, c as usize),
                        GridOp::Step(y, x) => {
                            let (r, c) = (r as i64 + y as i64, c as i64 + x as i64);
                            // Past the end of a row, the next one starts.
                            if c > t.columns.len() as i64 {
                                t.go(r as usize + 1, 0);
                            } else {
                                t.go(r.max(0) as usize, c.max(0) as usize);
                            }
                        }
                        GridOp::Scroll(n) => t.top = (t.top as i64 + n as i64).clamp(0, (t.cells.len() as i64 + 1 - SEEN.0 as i64).max(0)) as usize,
                    }
                }
            }
            Act::Button(ADD) => {
                let model = self.one().cloned().unwrap_or_default();
                let (i, _) = preset::place(&self.g, k).unwrap_or((0, 0));
                if self.g.series().count() < ooxml::chart::MAX_SERIES {
                    if let Some(q) = self.g.groups.get_mut(i) {
                        let marker = model.marker.map(|m| Marker { color: None, ..m });
                        q.series.push(Series { name: String::new(), color: None, point_colors: vec![], point_labels: vec![], point_explosion: vec![], trends: vec![], errors: vec![], origin: None, refs: [None, model.refs[1].clone(), model.refs[2].clone()], marker, ..model });
                        let n = q.series.len();
                        self.series = self.g.groups[..i].iter().map(|q| q.series.len()).sum::<usize>() + n - 1;
                    }
                }
            }
            Act::Button(REMOVE) => {
                if self.g.series().count() < 2 {
                    return Err("El gráfico necesita al menos una serie".into());
                }
                if let Some((i, j)) = preset::place(&self.g, k) {
                    self.g.groups[i].series.remove(j);
                    self.g.groups.retain(|q| !q.series.is_empty());
                    self.series = k.saturating_sub(1);
                    self.of_labels = 0;
                }
            }
            Act::Toggle(BY_ROWS) => self.by_rows = !self.by_rows,
            Act::Choose(LEGEND, i) => self.g.legend = LEGENDS[i as usize % LEGENDS.len()].1,
            Act::Choose(BLANKS, i) => self.g.blanks = BLANKS_NAMES[i as usize % 3].1,
            Act::Choose(OF_LABELS, i) => self.of_labels = i as usize,
            Act::Toggle(id @ L_VALUE..=L_KEY) => {
                let l = self.labels();
                let on = match id {
                    L_VALUE => !l.value,
                    L_PERCENT => !l.percent,
                    L_CATEGORY => !l.category,
                    L_SERIES => !l.series,
                    _ => !l.key,
                };
                Self::set_labels(&mut self.g, of, |l| match id {
                    L_VALUE => l.value = on,
                    L_PERCENT => l.percent = on,
                    L_CATEGORY => l.category = on,
                    L_SERIES => l.series = on,
                    _ => l.key = on,
                });
            }
            Act::Choose(L_POS, i) => {
                let p = self.positions().get(i as usize).and_then(|p| p.1);
                Self::set_labels(&mut self.g, of, |l| l.pos = p);
            }
            Act::Choose(AXIS, i) => self.axis = i as usize % 3,
            Act::Toggle(id @ (A_LOG | A_REVERSED | A_GRID | A_MINOR | A_HIDDEN)) => {
                let a = Self::axis(&mut self.g, axis);
                match id {
                    A_LOG => {
                        a.log = if a.log.is_some() { None } else { Some(10.) };
                        if a.log.is_some() {
                            (a.min, a.max) = (a.min.filter(|v| *v > 0.), a.max.filter(|v| *v > 0.));
                        }
                    }
                    A_REVERSED => a.reversed = !a.reversed,
                    A_GRID => a.grid = !a.grid,
                    A_MINOR => a.minor_grid = !a.minor_grid,
                    _ => a.hidden = !a.hidden,
                }
            }
            Act::Choose(SERIES, i) => (self.series, self.point) = (i as usize, 0),
            Act::Choose(POINT, i) => self.point = i as usize,
            Act::Color(COLOR, c) => {
                if let Some(s) = self.g.series_mut().nth(k) {
                    match point.checked_sub(1) {
                        Some(p) => {
                            s.point_colors.retain(|x| x.0 != p);
                            s.point_colors.extend(c.map(|c| (p, c)));
                            s.point_colors.light_sort();
                            s.hollow_points.retain(|x| *x != p || c.is_none());
                        }
                        None => (s.color, s.hollow) = (c, s.hollow && c.is_none()),
                    }
                }
            }
            Act::Choose(TEXT, i) => self.text = i as usize,
            Act::Toggle(id @ (BOLD | ITALIC)) => {
                let of = self.chosen_text();
                let f = self.letters(of);
                let part = if id == BOLD { Trait::Bold } else { Trait::Italic };
                let new = Font { bold: Some(f.bold != Some(true)), italic: Some(f.italic != Some(true)), ..Default::default() };
                Self::set_letters(&mut self.g, of, part, &new);
            }
            Act::Color(INK, color) => {
                let of = self.chosen_text();
                Self::set_letters(&mut self.g, of, Trait::Color, &Font { color, ..Default::default() });
            }
            Act::Toggle(S_SMOOTH) => {
                if let Some(s) = self.g.series_mut().nth(k) {
                    s.smooth = !s.smooth;
                }
            }
            Act::Toggle(DASHED) => {
                if let Some(s) = self.g.series_mut().nth(k) {
                    s.dashed = !s.dashed;
                }
            }
            Act::Choose(MARKER, i) => {
                let symbol = SYMBOLS[i as usize % SYMBOLS.len()].1;
                if let Some(s) = self.g.series_mut().nth(k) {
                    let had = s.marker.unwrap_or_default();
                    s.marker = symbol.map(|symbol| Marker { symbol, ..had });
                }
            }
            Act::Toggle(SECOND) => {
                let on = !self.series_kind().is_some_and(|q| q.secondary);
                self.series = preset::set_secondary(&mut self.g, k, on);
                if self.series_kind().is_some_and(|q| q.secondary) != on {
                    return Err("Una serie al menos tiene que quedarse en el eje principal".into());
                }
                self.reload_cells();
            }
            Act::Choose(DRAWN_AS, i) => {
                self.series = preset::set_series_kind(&mut self.g, k, DRAWN[i as usize % 3].1);
                self.reload_cells();
            }
            Act::Choose(TREND, i) => {
                if let Some(s) = self.g.series_mut().nth(k) {
                    let kind = match i {
                        1 => Some(TrendKind::Linear),
                        2 => Some(TrendKind::Log),
                        3 => Some(TrendKind::Exp),
                        4 => Some(TrendKind::Power),
                        5 => Some(TrendKind::Poly(2)),
                        6 => Some(TrendKind::Moving(2)),
                        7 => Some(TrendKind::Mean),
                        _ => None,
                    };
                    match (kind, s.trends.first_mut()) {
                        (None, _) => s.trends.clear(),
                        (Some(k), Some(t)) => t.kind = k,
                        (Some(k), None) => s.trends.push(Trend::new(k)),
                    }
                }
            }
            Act::Toggle(id @ (EQUATION | R2)) => {
                if let Some(t) = self.g.series_mut().nth(k).and_then(|s| s.trends.first_mut()) {
                    if id == EQUATION {
                        t.equation = !t.equation;
                    } else {
                        t.r2 = !t.r2;
                    }
                }
            }
            Act::Choose(id @ (ERROR | E_ACROSS), i) => {
                let horizontal = id == E_ACROSS;
                if let Some(s) = self.g.series_mut().nth(k) {
                    let size = match i {
                        1 => Some(ErrorSize::Fixed(1.)),
                        2 => Some(ErrorSize::Percent(5.)),
                        3 => Some(ErrorSize::Deviation(1.)),
                        4 => Some(ErrorSize::StandardError),
                        5 => return Ok(()),
                        _ => None,
                    };
                    let had = s.errors.iter().position(|e| e.horizontal == horizontal);
                    match (size, had) {
                        (None, Some(i)) => {
                            s.errors.remove(i);
                        }
                        (Some(size), Some(i)) => s.errors[i].size = size,
                        (Some(size), None) => s.errors.push(ErrorBars { horizontal, plus: true, minus: true, cap: true, size, color: None }),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn each_error(&mut self, f: impl Fn(&mut ErrorBars)) {
        if let Some(s) = self.g.series_mut().nth(self.series) {
            s.errors.iter_mut().for_each(f);
        }
    }
    /// What the chart leaves out, once it or its place changes.
    fn look_hidden(&mut self, app: &mut App) {
        if let (Place::Sheet { sheet, .. }, Some(v)) = (self.place, app.sheet_view()) {
            self.gone = v.workbook.hidden_points(&self.g, sheet);
        }
    }
    fn bins_mut(&mut self) -> Option<&mut Bins> {
        match &mut self.g.modern {
            Some(Modern::Histogram(b) | Modern::Pareto(Some(b))) => Some(b),
            _ => None,
        }
    }
    fn bins(&self) -> Option<&Bins> {
        match &self.g.modern {
            Some(Modern::Histogram(b) | Modern::Pareto(Some(b))) => Some(b),
            _ => None,
        }
    }
    /// What the kinds of Office 2016 have of their own.
    fn page_modern(&self, m: &Modern) -> Vec<Vec<Control>> {
        let field = |id| Control::TextField { id, width: 70. };
        let mut v = vec![];
        match m {
            Modern::Waterfall { totals, links } => {
                let last = self.one().map_or(0, |s| s.values.len()).checked_sub(1);
                v.push(vec![check(LAST_TOTAL, "El último punto es un total", last.is_some_and(|l| totals.contains(&l)))]);
                v.push(vec![check(LINKS, "Líneas de unión", *links)]);
                v.push(vec![Control::Muted("Otros totales, en Series, eligiendo el punto.".into())]);
            }
            Modern::Pareto(b) => v.push(vec![check(BY_BINS, "Contar por intervalos", b.is_some())]),
            Modern::Boxes { inclusive, mean, mean_line, points, outliers } => {
                let names = ["Marcar la media", "Unir las medias", "Mostrar todos los puntos", "Mostrar los valores atípicos", "Cuartiles con la mediana incluida"];
                let on = [mean, mean_line, points, outliers, inclusive];
                v.extend(BOX.iter().zip(names).zip(on).map(|((id, n), on)| vec![check(*id, n, *on)]));
            }
            _ => {}
        }
        if let Some(b) = self.bins() {
            let k = if b.width.is_some() { 1 } else if b.count.is_some() { 2 } else { 0 };
            v.push(vec![Control::Dropdown { id: BINS, width: 200., options: ["Intervalos automáticos", "Intervalos de este ancho", "Este número de intervalos"].map(String::from).to_vec(), selected: k }]);
            if k > 0 {
                v.push(vec![label(""), field(BIN_SIZE)]);
            }
            v.push(vec![label("Juntar hasta"), field(UNDER)]);
            v.push(vec![label("Juntar desde"), field(OVER)]);
        }
        if !matches!(m, Modern::Treemap | Modern::Sunburst) {
            v.push(vec![label("Separación (%)"), field(GAP)]);
        }
        v
    }
    fn stepped(&self) -> bool {
        self.g.groups.iter().any(|q| q.step != Step::No)
    }
    fn markers(&self) -> bool {
        self.g.groups.iter().filter(|q| q.kind.is_line()).any(|q| q.series.iter().any(|s| s.marker.map_or(q.markers, |m| m.symbol != Symbol::None)))
    }
    /// Places for the labels that this kind of chart has.
    fn positions(&self) -> Vec<(&'static str, Option<LabelPos>)> {
        if self.g.modern.is_some() || self.group().solid.is_some() {
            return vec![];
        }
        use LabelPos::*;
        let of = self.of_labels.checked_sub(1).and_then(|k| preset::place(&self.g, k)).map_or(0, |p| p.0);
        let q = self.g.groups.get(of).cloned().unwrap_or_default();
        let has: &[LabelPos] = match q.kind {
            ChartKind::Bars { .. } if q.grouping == Grouping::No => &[Center, InsideEnd, InsideBase, Outside],
            ChartKind::Bars { .. } => &[Center, InsideEnd, InsideBase],
            ChartKind::Circular { stub: false } => &[Center, InsideEnd, Outside, Best],
            ChartKind::Lines | ChartKind::Dispersion | ChartKind::Bubbles | ChartKind::Stock => &[Center, Top, Bottom, Left, Right],
            _ => &[],
        };
        POSITIONS.iter().filter(|p| p.1.is_none_or(|p| has.contains(&p))).copied().collect()
    }

    // ---------- What is shown ----------

    fn page_kind(&self) -> Vec<Vec<Control>> {
        let q = self.group();
        let drop = |id, options, selected| Control::Dropdown { id, width: 200., options, selected };
        let field = |id| Control::TextField { id, width: 70. };
        let mut v = vec![];
        if let Some(m) = &self.g.modern {
            v = self.page_modern(m);
        } else if q.kind.stacks() {
            v.push(vec![drop(GROUPING, names(&GROUPINGS), index(&GROUPINGS, &q.grouping))]);
        }
        if q.solid.is_some() || self.g.can_be_solid() && !q.kind.is_round() {
            v.push(vec![check(SOLID, "En 3D", q.solid.is_some())]);
        }
        if let Some(s) = &q.solid {
            if matches!(q.kind, ChartKind::Bars { .. }) {
                v.push(vec![drop(BODY, names(&BODIES_3D), index(&BODIES_3D, &s.body))]);
                v.push(vec![label("Separación (%)"), field(GAP)]);
            }
            if q.kind != ChartKind::Lines && q.grouping == Grouping::No && self.g.series().count() > 1 {
                v.push(vec![check(DEEP, "Series una detrás de otra", s.deep)]);
            }
            v.push(vec![check(SQUARE, "Ejes en ángulo recto", s.square)]);
            v.push(vec![label("Inclinación (°)"), field(TILT)]);
            v.push(vec![label("Giro (°)"), field(ANGLE)]);
            if !s.square {
                v.push(vec![label("Perspectiva (°)"), field(PERSPECTIVE)]);
            }
            if self.g.table.is_some() {
                v.push(vec![Control::Muted("Con la tabla de datos se dibuja plano.".into())]);
            }
        }
        let solid = q.solid.is_some();
        if !solid && self.g.groups.iter().any(|q| matches!(q.kind, ChartKind::Lines | ChartKind::Dispersion | ChartKind::Radar { filled: false })) {
            v.push(vec![check(MARKERS, "Marcadores en los puntos", self.markers())]);
        }
        if !solid && self.g.groups.iter().any(|q| matches!(q.kind, ChartKind::Lines | ChartKind::Dispersion)) {
            v.push(vec![check(SMOOTH, "Líneas suaves", self.g.series().any(|s| s.smooth))]);
            v.push(vec![check(STEPPED, "En escalones", self.stepped())]);
            if self.stepped() {
                v.push(vec![Control::Muted("Microsoft Office las dibuja rectas.".into())]);
            }
        }
        let on = |f: &dyn Fn(&Group) -> bool| !solid && self.g.groups.iter().any(|q| matches!(q.kind, ChartKind::Lines | ChartKind::Area) && f(q));
        if on(&|_| true) {
            v.push(vec![check(DROPS, "Líneas hasta el eje", on(&|q| q.drops))]);
        }
        if on(&|q| q.kind == ChartKind::Lines) && self.g.series().count() > 1 {
            v.push(vec![check(SPANS, "Líneas de máximo a mínimo", on(&|q| q.spans))]);
            v.push(vec![check(BODIES, "Barras de la primera a la última serie", on(&|q| q.candles))]);
        }
        match q.kind {
            _ if self.g.modern.is_some() => {}
            ChartKind::Bars { .. } if solid => {}
            ChartKind::Bars { .. } => {
                v.push(vec![label("Separación (%)"), field(GAP)]);
                if q.grouping == Grouping::No && self.g.series().count() > 1 {
                    v.push(vec![label("Superposición (%)"), field(OVERLAP)]);
                }
            }
            ChartKind::Circular { stub } => {
                if !stub {
                    let options = ["Circular", "Con un segundo círculo", "Con una barra al lado"].map(String::from).to_vec();
                    v.push(vec![drop(PIE_AS, options, q.split.as_ref().map_or(0, |s| 1 + s.bar as usize))]);
                    if q.is_cake() || self.g.can_be_solid() {
                        v.push(vec![check(SOLID, "En 3D", q.is_cake())]);
                    }
                }
                if q.split.is_some() {
                    v.push(vec![label("Porciones aparte"), field(SPLIT_N)]);
                    v.push(vec![label("Tamaño del segundo (%)"), field(SPLIT_SIZE)]);
                    v.push(vec![Control::Muted("Van aparte las últimas de la tabla.".into())]);
                } else {
                    v.push(vec![label("Ángulo inicial"), field(ANGLE)]);
                    if q.is_cake() {
                        v.push(vec![label("Inclinación (°)"), field(TILT)]);
                    }
                }
                if stub {
                    v.push(vec![label("Agujero (%)"), field(HOLE)]);
                }
                if q.split.is_none() && !q.is_cake() {
                    v.push(vec![check(LEFTWARD, "Hacia la izquierda", q.counterclockwise)]);
                }
                if repeated_slices(&self.g) {
                    v.push(vec![Control::Muted("Hay conceptos repetidos, cada uno en su porción.".into())]);
                    v.push(vec![Control::Muted("Súmalos antes con una tabla dinámica.".into())]);
                }
            }
            ChartKind::Surface { wire } => {
                v.push(vec![check(WIRE, "Solo líneas", wire)]);
                v.push(vec![check(ABOVE, "Vista desde arriba", q.tilt.is_some_and(|t| t >= 90.))]);
                if q.tilt.is_none_or(|t| t < 90.) {
                    v.push(vec![label("Inclinación (°)"), field(TILT)]);
                    v.push(vec![label("Giro (°)"), field(ANGLE)]);
                }
            }
            ChartKind::Radar { filled } => v.push(vec![check(FILLED, "Relleno", filled)]),
            ChartKind::Stock => {
                v.push(vec![check(CANDLES, "Velas de apertura a cierre", q.candles)]);
                v.push(vec![Control::Muted(if q.series.len() == 4 { "Apertura, máximo, mínimo y cierre" } else { "Máximo, mínimo y cierre" }.into())]);
            }
            _ => {}
        }
        vec![vec![Control::List { id: KIND, width: 200., rows: 14, options: CHARTS.iter().chain(&MODERN).map(|s| s.to_string()).collect(), selected: preset::kind_of(&self.g) }, Control::Column(230., v)]]
    }
    fn page_data(&self) -> Vec<Vec<Control>> {
        let button = |id, s: &str| Control::Button { id, text: s.into() };
        if !self.sheet() {
            if let Some(n) = &self.linked {
                let n = n.chars().take(60).map(|c| if crate::file_link::is_hidden_mark(c) { '?' } else { c }).collect::<String>();
                return vec![
                    vec![Control::Label(trf!("Los datos están en otro libro: «{}»", n))],
                    vec![Control::Muted("Cámbialos allí y actualiza el vínculo. Para escribirlos aquí, rómpelo antes: botón derecho en el gráfico.".into())],
                ];
            }
            let Some(t) = &self.typed else {
                return vec![vec![Control::Label("Hay demasiados datos para cambiarlos aquí".into())]];
            };
            return vec![
                vec![Control::Grid(Box::new(t.grid()))],
                vec![button(SWAP, "Cambiar filas por columnas"), button(DELETE_ROW, "Quitar fila"), button(DELETE_COLUMN, "Quitar serie")],
                vec![Control::Muted("La primera fila son los nombres. También se puede pegar una tabla.".into())],
            ];
        }
        let field = |id| Control::TextField { id, width: 300. };
        let mut v = vec![
            vec![label("Todos los datos"), field(RANGE)],
            vec![label(""), check(BY_ROWS, "Cada fila es una serie", self.by_rows), button(REFRESH, "Actualizar")],
            vec![label("Serie"), Control::Dropdown { id: SERIES, width: 300., options: self.series_names(), selected: self.series }],
            vec![label("Nombre"), field(REFS[0])],
            vec![label("Valores"), field(REFS[1])],
            vec![label(if self.group().kind.is_xy() { "Valores de X" } else { "Categorías" }), field(REFS[2])],
        ];
        if self.group().kind == ChartKind::Bubbles {
            v.push(vec![label("Tamaño"), field(REFS[3])]);
        }
        v.push(vec![label(""), button(ADD, "Añadir serie"), button(REMOVE, "Quitar serie")]);
        v
    }
    fn page_elements(&self) -> Vec<Vec<Control>> {
        let drop = |id, options, selected| Control::Dropdown { id, width: 300., options, selected };
        let field = |id| Control::TextField { id, width: 300. };
        let mut all = vec![crate::lang::tr("Todas las series").to_string()];
        all.extend(self.series_names());
        let l = self.labels();
        let positions = self.positions();
        let round = self.group().kind.is_round();
        if self.more {
            let color = |id, c, usual| Control::Color { id, color: match c { AxisLine::Automatic => usual, AxisLine::None => None, AxisLine::Color(c) => Some(c) } };
            let (a, w) = (&self.g.area, &self.g.wall);
            // As they are drawn when nobody has said it.
            let border = Some(0xD9D9D9).filter(|_| a.fill != AxisLine::None);
            let mut v = vec![vec![label("Fondo"), color(AREA_FILL, a.fill, Some(0xFFFFFF)), Control::Label("Borde".into()), color(AREA_LINE, a.line, border)]];
            if !round && !matches!(self.group().kind, ChartKind::Radar { .. }) {
                v.push(vec![label("Fondo de los datos"), color(WALL_FILL, w.fill, None), Control::Label("Borde".into()), color(WALL_LINE, w.line, None)]);
            }
            if !round && !self.group().kind.is_xy() && !matches!(self.group().kind, ChartKind::Radar { .. } | ChartKind::Surface { .. } | ChartKind::Bars { horizontal: true }) {
                let mut r = vec![label("Tabla"), check(TABLE, "Mostrar los datos debajo", self.g.table.is_some())];
                if let Some(t) = &self.g.table {
                    r.push(check(TABLE_KEYS, "Con sus colores", t.keys));
                }
                v.push(r);
            }
            if self.sheet() && !matches!(self.group().kind, ChartKind::Surface { .. }) {
                v.push(vec![label("Etiquetas de"), drop(OF_LABELS, all, self.of_labels)]);
                if self.cells_of().is_some() {
                    v.push(vec![label("Con el texto de"), field(L_CELLS)]);
                    v.push(vec![label(""), Control::Muted("Un rango de celdas, una para cada punto.".into())]);
                }
            }
            v.push(vec![label(""), Control::Button { id: G_MORE, text: "Volver".into() }]);
            return v;
        }
        let mut v = vec![vec![label("Título"), field(TITLE)], vec![label("Leyenda "), drop(LEGEND, names(&LEGENDS), index(&LEGENDS, &self.g.legend))]];
        let modern = self.g.modern.is_some();
        if !round && !modern {
            v.push(vec![label("Celdas vacías"), drop(BLANKS, names(&BLANKS_NAMES), index(&BLANKS_NAMES, &self.g.blanks))]);
        }
        if self.sheet() && !modern {
            v.push(vec![label(""), check(HIDDEN, "Incluir las filas y columnas ocultas", self.g.hidden_cells)]);
        }
        if matches!(self.group().kind, ChartKind::Surface { .. }) {
            // It has no place for them.
            v.push(vec![label(""), Control::Button { id: G_MORE, text: "Más opciones…".into() }]);
            return v;
        }
        v.push(vec![label("Etiquetas de"), drop(OF_LABELS, all, self.of_labels)]);
        let mut what = vec![label(""), check(L_VALUE, "Valor", l.value)];
        if round {
            what.push(check(L_PERCENT, "Porcentaje", l.percent));
        }
        what.push(check(L_CATEGORY, "Categoría", l.category));
        v.push(what);
        let mut what = vec![label(""), check(L_SERIES, "Nombre de la serie", l.series)];
        if !modern {
            what.push(check(L_KEY, "Color de la leyenda", l.key));
        }
        v.push(what);
        if positions.len() > 1 {
            v.push(vec![label("Posición"), drop(L_POS, names(&positions), index(&positions, &l.pos))]);
        }
        v.push(vec![label("Formato"), field(L_FORMAT)]);
        if [l.value, l.percent, l.category, l.series, l.cells].iter().filter(|x| **x).count() > 1 {
            // Unless it says another thing, that of the language.
            let mut options = names(&SEPARATORS);
            let own = l.separator.as_deref().unwrap_or("; ");
            let k = SEPARATORS.iter().position(|s| s.1 == own).unwrap_or_else(|| {
                options.push(own.trim().into());
                options.len() - 1
            });
            v.push(vec![label("Separador"), drop(L_SEPARATOR, options, k)]);
        }
        if !modern {
            v.push(vec![label(""), Control::Button { id: G_MORE, text: "Más opciones…".into() }]);
        }
        v
    }
    /// The axis in view is that of some categories that are dates.
    fn dated(&self) -> bool {
        self.axis == 0 && self.g.dates().is_some()
    }
    fn page_axes(&self) -> Vec<Vec<Control>> {
        let kind = self.group().kind;
        if kind.is_round() || matches!(self.g.modern, Some(Modern::Treemap | Modern::Sunburst)) {
            return vec![vec![Control::Label("Este tipo de gráfico no tiene ejes".into())]];
        }
        let field = |id, width| Control::TextField { id, width };
        let a = [&self.g.x, &self.g.y, &self.g.y2][self.axis];
        let sideways = matches!(kind, ChartKind::Bars { horizontal: true });
        let mut options = if sideways { vec!["Vertical (categorías)", "Horizontal (valores)"] } else if kind.is_xy() { vec!["Horizontal (X)", "Vertical (Y)"] } else { vec!["Horizontal (categorías)", "Vertical (valores)"] };
        let funnel = self.g.modern == Some(Modern::Funnel);
        if self.g.groups.iter().any(|q| q.secondary) || self.axis == 2 || matches!(self.g.modern, Some(Modern::Pareto(_))) {
            options.push("Eje secundario");
        } else if funnel {
            options = vec!["Vertical (categorías)"];
        }
        let mut v = vec![vec![label("Eje"), Control::Dropdown { id: AXIS, width: 300., options: options.into_iter().map(String::from).collect(), selected: self.axis }], vec![label("Título"), field(A_TITLE, 300.)]];
        if self.g.modern.is_some() {
            if self.axis > 0 {
                v.push(vec![label("Mínimo"), field(A_MIN, 100.), Control::Column(80., vec![vec![Control::Label("Máximo".into())]]), field(A_MAX, 100.)]);
                v.push(vec![label("Intervalo"), field(A_STEP, 100.)]);
                if self.axis == 1 {
                    v.push(vec![label("Formato"), field(A_FORMAT, 300.)]);
                }
                v.push(vec![label("Cuadrícula"), check(A_GRID, "Principal", a.grid), check(A_MINOR, "Secundaria", a.minor_grid)]);
            }
            v.push(vec![label(""), check(A_HIDDEN, "Ocultar el eje", a.hidden)]);
            v.push(vec![Control::Muted("Lo que se deje en blanco es automático.".into())]);
            return v;
        }
        let measured = self.axis > 0 || kind.is_xy();
        if self.more {
            let drop = |id, options, selected| Control::Dropdown { id, width: 180., options, selected };
            v.truncate(1);
            v.push(vec![label(crate::lang::trc("contenido", "Textos")), drop(A_TEXTS, names(&TEXT_PLACES), index(&TEXT_PLACES, &a.ticks))]);
            // The second axis is always at the other side.
            if self.axis < 2 && !matches!(kind, ChartKind::Radar { .. }) {
                let k = if a.cross.is_some() { 2 } else { a.at_end as usize };
                let mut r = vec![label("Corta al otro eje"), drop(A_CROSS, names(&CROSSINGS.map(|c| (c, ()))), k)];
                if k == 2 {
                    r.push(field(A_AT, 90.));
                }
                v.push(r);
            }
            v.push(vec![label("Marcas"), drop(A_MARKS, names(&MARK_NAMES), index(&MARK_NAMES, &a.marks))]);
            if measured {
                v.push(vec![label("Secundarias"), drop(A_MINOR_MARKS, names(&MARK_NAMES), index(&MARK_NAMES, &a.minor_marks)), Control::Label("Cada".into()), field(A_MINOR_STEP, 70.)]);
            }
            if measured {
                let k = a.units.as_ref().map_or(0, |u| UNITS.iter().position(|x| Some(x.1) == u.name()).unwrap_or(UNITS.len()));
                let mut options = names(&UNITS);
                if let Some(u) = a.units.as_ref().filter(|_| k == UNITS.len()) {
                    options.push(shown(Some(u.by)));
                }
                let mut r = vec![label("Unidades"), drop(A_UNITS, options, k)];
                if let Some(u) = &a.units {
                    r.push(check(A_UNITS_SHOWN, "Escribirlas", u.shown));
                }
                v.push(r);
            }
            v.push(vec![label("Línea"), Control::Color { id: A_LINE, color: if let AxisLine::Color(c) = a.line { Some(c) } else { None } }]);
            v.push(vec![label(""), Control::Button { id: A_MORE, text: "Volver".into() }]);
            return v;
        }
        // Categories are not measured.
        if self.axis > 0 || kind.is_xy() {
            v.push(vec![label("Mínimo"), field(A_MIN, 100.), Control::Column(80., vec![vec![Control::Label("Máximo".into())]]), field(A_MAX, 100.)]);
            v.push(vec![label("Intervalo"), field(A_STEP, 100.), check(A_LOG, "Escala logarítmica", a.log.is_some())]);
        }
        let drop = |id, width, options, selected| Control::Dropdown { id, width, options, selected };
        let t = self.g.x.time;
        if self.axis == 0 && !kind.is_xy() && !matches!(kind, ChartKind::Radar { .. }) && (self.sheet() || self.g.series().any(|s| !s.dates.is_empty())) {
            v.push(vec![label("Categorías"), drop(A_KIND, 180., names(&CATEGORIES), index(&CATEGORIES, &t.how))]);
        }
        if self.dated() {
            v.push(vec![label("Unidad base"), drop(A_BASE, 180., names(&SPANS_OF_TIME), index(&SPANS_OF_TIME, &t.base))]);
            v.push(vec![label("Desde"), field(A_MIN, 100.), Control::Column(80., vec![vec![Control::Label("Hasta".into())]]), field(A_MAX, 100.)]);
            v.push(vec![label("Intervalo"), field(A_STEP, 100.), drop(A_STEP_UNIT, 120., names(&SPANS_OF_TIME[1..]), index(&SPANS_OF_TIME[1..], &Some(t.step.unwrap_or(Span::Days))))]);
        }
        // Those along the side are always straight.
        if (self.axis == 0) != sideways && !matches!(kind, ChartKind::Radar { .. }) {
            v.push(vec![label("Formato"), field(A_FORMAT, 130.), Control::Column(80., vec![vec![Control::Label("Giro (°)".into())]]), field(A_TURN, 70.)]);
        } else {
            v.push(vec![label("Formato"), field(A_FORMAT, 300.)]);
        }
        v.push(vec![label("Cuadrícula"), check(A_GRID, "Principal", a.grid), check(A_MINOR, "Secundaria", a.minor_grid)]);
        v.push(vec![label(""), check(A_REVERSED, "En orden inverso", a.reversed)]);
        v.push(vec![label(""), check(A_HIDDEN, "Ocultar el eje", a.hidden), Control::Button { id: A_MORE, text: "Más opciones…".into() }]);
        v.push(vec![Control::Muted("Lo que se deje en blanco es automático.".into())]);
        v
    }
    fn page_series(&self) -> Vec<Vec<Control>> {
        let drop = |id, width, options, selected| Control::Dropdown { id, width, options, selected };
        let field = |id| Control::TextField { id, width: 70. };
        let small = |s: &str| Control::Label(s.into());
        let (Some(s), Some(q)) = (self.one(), self.series_kind()) else {
            return vec![vec![Control::Label("El gráfico no tiene series".into())]];
        };
        let mut points = vec![crate::lang::tr("Toda la serie").to_string()];
        points.extend((0..s.values.len().min(MAX_POINTS)).map(|i| s.categories.get(i).filter(|c| !c.trim().is_empty()).map_or_else(|| trf!("Punto {}", i + 1), |c| c.chars().take(60).collect())));
        let color = match self.point.checked_sub(1) {
            Some(p) => s.point_color(p).or(if q.vary { Some(self.g.palette(p)) } else { s.color.or(Some(self.g.palette(self.series))) }),
            None if q.vary && q.kind.is_round() => s.color,
            None => s.color.or(Some(self.g.palette(self.series))),
        };
        let mut v = vec![vec![label("Serie"), drop(SERIES, 300., self.series_names(), self.series)]];
        if let Some(m) = &self.g.modern {
            // Only these two have one place for each point.
            let by_point = matches!(m, Modern::Waterfall { .. } | Modern::Funnel);
            if matches!(m, Modern::Treemap | Modern::Sunburst) {
                v.push(vec![Control::Muted("Cada rama toma un color del tema.".into())]);
                return v;
            }
            let color = match (self.point.checked_sub(1), m) {
                (Some(p), Modern::Waterfall { totals, .. }) => s.point_color(p).or(Some(self.g.palette(if totals.contains(&p) { 2 } else { s.values.get(p).is_some_and(|v| v.is_some_and(|v| v < 0.)) as usize }))),
                _ => color,
            };
            let mut r = vec![label("Color de")];
            if by_point {
                r.push(drop(POINT, 220., points, self.point));
            }
            // Those of a waterfall go by what they do.
            if self.point > 0 || !matches!(m, Modern::Waterfall { .. }) {
                r.push(Control::Color { id: COLOR, color });
            }
            v.push(r);
            if let (Some(p), Modern::Waterfall { totals, .. }) = (self.point.checked_sub(1), m) {
                v.push(vec![label(""), check(TOTAL, "Es un total", totals.contains(&p))]);
            }
            return v;
        }
        if matches!(q.kind, ChartKind::Surface { .. }) {
            v.push(vec![Control::Muted("Los colores van por la altura, con los del tema.".into())]);
            return v;
        }
        if self.more && has_trends(q) {
            self.more_series(s, q, &mut v);
            return v;
        }
        if q.kind != ChartKind::Stock {
            v.push(vec![label("Color de"), drop(POINT, 220., points, self.point), Control::Color { id: COLOR, color }]);
        }
        if self.point > 0 && q.kind != ChartKind::Stock {
            v.push(vec![label(crate::lang::trc("dato", "Etiqueta")), Control::TextField { id: P_LABEL, width: 300. }]);
            let all: Vec<String> = FIELDS.iter().filter(|f| match f.1 {
                Bit::Percent => q.kind.is_round(),
                Bit::Cell => !s.label_cells.is_empty(),
                _ => true,
            }).map(|f| format!("[{}]", crate::lang::tr(f.0))).collect();
            v.push(vec![label(""), Control::Muted(trf!("Puede llevar {}", all.join(" ")))]);
        }
        if q.kind.is_round() {
            v.push(vec![label("Separar (%)"), field(APART)]);
            return v;
        }
        let flat = q.solid.is_none();
        let mixes = flat && matches!(q.kind, ChartKind::Bars { horizontal: false } | ChartKind::Lines | ChartKind::Area);
        let second = flat && !matches!(q.kind, ChartKind::Radar { .. } | ChartKind::Stock);
        if mixes || second {
            let mut r = vec![label("Dibujar como")];
            if mixes {
                r.push(drop(DRAWN_AS, 130., names(&DRAWN), index(&DRAWN, &q.kind)));
            } else {
                r[0] = label("");
            }
            r.push(check(SECOND, "En el eje secundario", q.secondary));
            v.push(r);
        }
        if self.g.legend.is_some() && !self.g.lists_points() {
            v.push(vec![label(""), check(LISTED, "Mostrar en la leyenda", !s.unlisted)]);
        }
        if q.kind.is_line() && flat {
            let mut r = vec![label("Grosor (pt)"), field(WIDTH), check(DASHED, "Discontinua", s.dashed)];
            if matches!(q.kind, ChartKind::Lines | ChartKind::Dispersion) {
                r.push(check(S_SMOOTH, "Suave", s.smooth));
            }
            v.push(r);
            let symbol = SYMBOLS.iter().position(|x| x.1 == s.marker.map(|m| m.symbol).filter(|m| *m != Symbol::Auto)).unwrap_or(0);
            v.push(vec![label("Marcador"), drop(MARKER, 130., names(&SYMBOLS), symbol), small("Tamaño"), field(M_SIZE)]);
        }
        if has_trends(q) {
            let t = s.trends.first();
            let mut r = vec![label("Tendencia"), drop(TREND, 130., TRENDS.map(String::from).to_vec(), trend_index(t))];
            match t.map(|t| t.kind) {
                Some(TrendKind::Poly(_)) => r.extend([small("Grado"), field(DEGREE)]),
                Some(TrendKind::Moving(_)) => r.extend([small("Período"), field(DEGREE)]),
                _ => {}
            }
            v.push(r);
            if let Some(t) = t.filter(|t| !matches!(t.kind, TrendKind::Moving(_) | TrendKind::Mean)) {
                v.push(vec![label(""), check(EQUATION, "Ecuación", t.equation), check(R2, "R²", t.r2), small("Prolongar"), field(FORWARD)]);
            }
            let e = vertical(s).map(|e| &e.size);
            let mut options = ERRORS.map(String::from).to_vec();
            let k = error_index(e);
            if k == 5 {
                options.push("Un valor para cada punto".into());
            }
            let mut r = vec![label("Error"), drop(ERROR, 180., options, k)];
            if matches!(k, 1..=3) {
                r.push(field(E_SIZE));
            }
            v.push(r);
            if !s.trends.is_empty() || !s.errors.is_empty() || q.kind.is_xy() {
                v.push(vec![label(""), Control::Button { id: S_MORE, text: "Más opciones…".into() }]);
            }
        }
        v
    }
    /// The rest of the trend line and of the error bars.
    fn more_series(&self, s: &Series, q: &Group, v: &mut Vec<Vec<Control>>) {
        let field = |id| Control::TextField { id, width: 70. };
        let small = |s: &str| Control::Label(s.into());
        if let Some(t) = s.trends.first() {
            v.push(vec![label("Tendencia"), small("Nombre"), Control::TextField { id: T_NAME, width: 180. }, Control::Color { id: T_COLOR, color: t.color }]);
            if !matches!(t.kind, TrendKind::Moving(_) | TrendKind::Mean) {
                let mut r = vec![label(""), small("Prolongar atrás"), field(BACKWARD)];
                if matches!(t.kind, TrendKind::Linear | TrendKind::Poly(_) | TrendKind::Exp) {
                    r.extend([small("Corte en"), field(INTERCEPT)]);
                }
                v.push(r);
            }
        }
        if q.kind.is_xy() {
            let e = s.errors.iter().find(|e| e.horizontal).map(|e| &e.size);
            let mut options = ERRORS.map(String::from).to_vec();
            let k = error_index(e);
            if k == 5 {
                options.push("Un valor para cada punto".into());
            }
            let mut r = vec![label("Error en X"), Control::Dropdown { id: E_ACROSS, width: 180., options, selected: k }];
            if matches!(k, 1..=3) {
                r.push(field(E_ACROSS_SIZE));
            }
            v.push(r);
        }
        if let Some(e) = s.errors.first() {
            v.push(vec![label("Barras de error"), Control::Dropdown { id: E_SIDES, width: 180., options: names(&SIDES), selected: index(&SIDES, &(e.plus, e.minus)) }, Control::Color { id: E_COLOR, color: e.color }]);
            v.push(vec![label(""), check(E_CAP, "Con remate en los extremos", e.cap)]);
        }
        v.push(vec![label(""), Control::Button { id: S_MORE, text: "Volver".into() }]);
    }
    fn page_letters(&self) -> Vec<Vec<Control>> {
        let f = self.letters(self.chosen_text());
        let texts = self.texts();
        let selected = if self.text < texts.len() { self.text } else { 0 };
        vec![
            vec![label("Texto"), Control::Dropdown { id: TEXT, width: 300., options: names(&texts), selected }],
            vec![label("Fuente"), Control::Combo { id: FONT, width: 300., kind: picker::Kind::Font }],
            vec![label("Tamaño"), Control::Combo { id: SIZE, width: 76., kind: picker::Kind::Size }],
            vec![label(""), check(BOLD, "Negrita", f.bold == Some(true)), check(ITALIC, "Cursiva", f.italic == Some(true))],
            vec![label("Color"), Control::Color { id: INK, color: f.color }],
            vec![Control::Muted("Lo que se deje en blanco es automático.".into())],
        ]
    }
}

impl Content for ChartDialog {
    fn list_name(&self, id: u8) -> &'static str {
        match id {
            KIND => "Tipo de gráfico",
            WALL_LINE => "Borde del fondo de los datos",
            _ => "",
        }
    }
    fn limits(&self, id: u8) -> Option<(f64, f64)> {
        Some(match id {
            GAP => (0., 500.),
            OVERLAP => (-100., 100.),
            HOLE => (1., 90.),
            ANGLE => (0., 360.),
            A_MIN | A_MAX | A_AT => (f64::MIN, f64::MAX),
            _ => return None,
        })
    }
    fn title(&self) -> String {
        if self.is_new() { "Insertar gráfico" } else { "Editar gráfico" }.into()
    }
    fn button(&self) -> Option<&'static str> {
        Some(if self.is_new() { "Insertar" } else { "Aceptar" })
    }
    fn width(&self) -> f32 {
        850.
    }
    fn points(&self, id: u8) -> Points {
        match id {
            RANGE => Points::Range,
            _ if self.sheet() && REFS.contains(&id) => Points::Range,
            _ => Points::No,
        }
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let page = match self.tab {
            0 => self.page_kind(),
            1 => self.page_data(),
            2 => self.page_elements(),
            3 => self.page_axes(),
            5 => self.page_letters(),
            _ => self.page_series(),
        };
        // With what is being typed, as far as it makes sense.
        let mut g = self.g.clone();
        let _ = self.take(d, &mut g);
        ::spreadsheet::chart_visible::without(&mut g, &self.gone);
        vec![vec![Control::Tabs { id: TAB, options: TABS.to_vec(), selected: self.tab }], vec![Control::Column(452., page), Control::Chart(Box::new(g), 358., 316., self.real)]]
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        // The range is read again if it was asked for, whatever it said before.
        let again = matches!(a, Act::Button(REFRESH) | Act::Toggle(BY_ROWS));
        let how = self.g.x.time.how;
        let done = self.commit(app, d).and_then(|_| self.change(a)).and_then(|_| if again { self.read_range(app, d) } else { Ok(()) });
        match done {
            Ok(()) => {
                if let (Place::Sheet { sheet, .. }, Some(v)) = (self.place, app.sheet_view().filter(|_| how != self.g.x.time.how)) {
                    // Its cells are read in another way.
                    self.g = v.workbook.refreshed_chart(&self.g, sheet);
                }
                let n = self.g.series().count();
                self.series = self.series.min(n.saturating_sub(1));
                self.of_labels = self.of_labels.min(n);
                self.load(d);
            }
            Err(e) => d.note = Some(e),
        }
        self.look_hidden(app);
    }
    fn receive(&mut self, app: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        if let Ok(p) = x.downcast::<Pasted>() {
            if self.commit(app, d).is_ok() {
                self.paste(&p);
                self.load(d);
            }
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        self.commit(app, d)?;
        self.load(d);
        let mut book = None;
        if let Some(t) = &self.typed {
            let table = t.table();
            if table != t.was || self.is_new() {
                let (b, sheet) = book::updated(t.book.as_deref(), &self.was, &t.was, &table).map_err(|e| e.to_string())?;
                data::apply(&mut self.g, &table, &sheet);
                book = Some(b);
            }
        }
        if self.g == self.was && !self.is_new() {
            return Ok(());
        }
        let done = app.put_chart(self.place, &self.g, book);
        if done { Ok(()) } else { Err(conditional::note(app)) }
    }
}

pub(in crate::ui) mod quick;
#[cfg(test)]
mod tests;
