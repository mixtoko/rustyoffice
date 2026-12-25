//! Pivot tables: computed from their source, in tabular form, like Excel's.
use ooxml::light_sort::LightSort;
use crate::eval::Value;
use crate::filter::Memo;
use crate::{Sheet, Workbook, Range, Kind};
use ooxml::format::general;
use std::cmp::Ordering;
#[path = "pivot_groups.rs"]
mod pivot_groups;
pub use pivot_groups::{unit_name, By, Extra};
pub(crate) use pivot_groups::{group_xml, read_groups, MAX_IN_ALL};
#[path = "pivot_form.rs"]
mod pivot_form;
pub use pivot_form::{Captions, Form, Shape};
pub(crate) use pivot_form::{field_attrs, field_ext, put_lines, NO_VALUES_ROW, read as read_forms, root_attrs, MAX_LINES};
use pivot_form::{Kind as LineKind, Line};
#[path = "pivot_calculated.rs"]
mod pivot_calculated;
#[path = "pivot_values.rs"]
mod pivot_values;
pub use pivot_values::{titles, Data, Order, Show, Top};
pub(crate) use pivot_values::{data_xml, filters_xml, read as read_values, sort_attrs, sort_scope};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Function {
    Sum,
    Count,
    Average,
    Max,
    Min,
    Product,
    CountNums,
    StdDev,
    StdDevP,
    Var,
    VarP,
}
use Function::*;
const FUNCTIONS: [(Function, &str, &str); 11] = [
    (Sum, "sum", "Suma"),
    (Count, "count", "Cuenta"),
    (Average, "average", "Promedio"),
    (Max, "max", "Máx."),
    (Min, "min", "Mín."),
    (Product, "product", "Producto"),
    (CountNums, "countNums", "Contar números"),
    (StdDev, "stdDev", "DesvEst"),
    (StdDevP, "stdDevp", "DesvEstP"),
    (Var, "var", "Var"),
    (VarP, "varp", "VarP"),
];
impl Function {
    pub fn all() -> impl Iterator<Item = Function> {
        FUNCTIONS.iter().map(|f| f.0)
    }
    pub fn name(self) -> &'static str {
        FUNCTIONS.iter().find(|f| f.0 == self).map_or("", |f| f.2)
    }
    pub(crate) fn xml(self) -> &'static str {
        FUNCTIONS.iter().find(|f| f.0 == self).map_or("sum", |f| f.1)
    }
    pub(crate) fn from_xml(s: &str) -> Option<Function> {
        FUNCTIONS.iter().find(|f| f.1 == s).map(|f| f.0)
    }
}

/// What is summarized and how. Fields are columns of the source, counted from its first one.
#[derive(Clone, Debug, PartialEq)]
pub struct Definition {
    pub sheet: usize,
    /// Including the header row.
    pub origin: Range,
    pub rows: Vec<usize>,
    pub columns: Vec<usize>,
    pub values: Vec<Data>,
    /// Fields of the rows or the columns that are not in the usual order, from smallest to biggest.
    pub order: BTreeMap<usize, Order>,
    /// Those that show only some of their items, by a value.
    pub top: BTreeMap<usize, Top>,
    pub filters: Vec<usize>,
    /// Items that are not counted, per field, with their key.
    pub hidden: BTreeMap<usize, BTreeSet<String>>,
    /// Columns of the source whose items are shown in groups.
    pub grouped: BTreeMap<usize, By>,
    /// More groups of the same columns: fields that count after those of the source.
    pub extra: Vec<Extra>,
    /// Days a timeline leaves in, both included. It only counts for grouped columns: in the
    /// others `hidden` says it.
    pub between: BTreeMap<usize, (i64, i64)>,
    /// Items of rows or columns shown without their detail.
    pub collapsed: BTreeMap<usize, BTreeSet<String>>,
    pub total_rows: bool,
    pub total_columns: bool,
    /// How the fields are laid out, and those that are in another way.
    pub form: Form,
    pub forms: BTreeMap<usize, Form>,
    pub captions: Captions,
    /// With several values and nothing in columns, the row over them that says so.
    pub values_row: bool,
    pub style: crate::pivot_look::PivotStyle,
}
impl Definition {
    /// Rows written just under the source since it was made, which it does not count: with something
    /// where the source has it, up to the first empty one. A line of totals is not one of them.
    pub fn rows_below(&self, l: &Workbook) -> u32 {
        let Some(h) = l.sheets.get(self.sheet) else { return 0 };
        let (r, inside) = (self.origin, |c: &&crate::Cell| (self.origin.c0..=self.origin.c1).contains(&(c.col as u32)));
        let last: Vec<u16> = h.row(r.f1).iter().filter(inside).filter(|c| c.formula).map(|c| c.col).collect();
        let full = |f: &u32| {
            let mut v = h.row(*f).iter().filter(inside).filter(|c| c.kind != crate::Kind::Blank || c.formula).peekable();
            // The first field is there, and what is computed is computed as above.
            v.peek().is_some_and(|c| c.col as u32 == r.c0) && v.all(|c| !c.formula || last.contains(&c.col))
        };
        if h.tables.iter().any(|t| t.range.f0 <= r.f1 && t.range.f1 >= r.f1 && t.range.c0 <= r.c1 && t.range.c1 >= r.c0) {
            return 0;
        }
        (r.f1 + 1..crate::MAX_ROWS).take_while(full).count() as u32
    }
    pub fn fresh(sheet: usize, origin: Range) -> Definition {
        Definition { sheet, origin, rows: vec![], columns: vec![], values: vec![], order: Default::default(), top: Default::default(), filters: vec![], hidden: Default::default(), grouped: Default::default(), extra: vec![], between: Default::default(), collapsed: Default::default(), total_rows: true, total_columns: true, form: Form::default(), forms: Default::default(), captions: Default::default(), values_row: true, style: Default::default() }
    }
    /// Fields in rows, columns or filters: they need their list of items.
    pub(crate) fn on_axes(&self) -> impl Iterator<Item = usize> + '_ {
        self.rows.iter().chain(&self.columns).chain(&self.filters).copied()
    }
    /// Removes the field from wherever it is.
    pub fn remove(&mut self, c: usize) {
        self.rows.retain(|x| *x != c);
        self.columns.retain(|x| *x != c);
        self.filters.retain(|x| *x != c);
        while let Some(k) = self.values.iter().position(|x| x.field == c) {
            self.remove_value(k);
        }
    }
}

/// Item of a field.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Num(f64),
    Txt(String),
    Log(bool),
    Error(u8),
    Empty,
    /// A group of dates or numbers, by its place among them.
    Group(u32, String),
}
impl Item {
    /// Equal for what is grouped together: texts without case.
    pub fn key(&self) -> String {
        match self {
            Item::Num(v) => general(*v, 15),
            Item::Txt(t) | Item::Group(_, t) => t.to_lowercase(),
            Item::Log(b) => if *b { "verdadero" } else { "falso" }.into(),
            Item::Error(e) => format!("#{e}"),
            Item::Empty => String::new(),
        }
    }
    pub fn text(&self) -> String {
        match self {
            Item::Num(v) => general(*v, 15),
            Item::Txt(t) | Item::Group(_, t) => t.clone(),
            Item::Log(b) => crate::logical(*b).into(),
            Item::Error(e) => crate::functions::error_local(*e as usize).into(),
            Item::Empty => crate::labels::label("(vacío)").into(),
        }
    }
    fn class(&self) -> u8 {
        match self {
            Item::Num(_) | Item::Group(..) => 0,
            Item::Txt(_) => 1,
            Item::Log(_) => 2,
            Item::Error(_) => 3,
            Item::Empty => 4,
        }
    }
    /// Numbers, texts, logicals, errors and empty ones last, like Excel.
    pub fn compare(&self, o: &Item) -> Ordering {
        match (self, o) {
            (Item::Num(a), Item::Num(b)) => a.total_cmp(b),
            (Item::Txt(a), Item::Txt(b)) => a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)),
            (Item::Log(a), Item::Log(b)) => a.cmp(b),
            (Item::Error(a), Item::Error(b)) => a.cmp(b),
            (Item::Group(a, _), Item::Group(b, _)) => a.cmp(b),
            _ => self.class().cmp(&o.class()),
        }
    }
    fn value(&self) -> Value {
        match self {
            Item::Num(v) => Value::Num(*v),
            Item::Txt(t) | Item::Group(_, t) => Value::Txt(t.clone()),
            Item::Log(b) => Value::Log(*b),
            Item::Error(e) => Value::Error(*e),
            Item::Empty => Value::Txt(crate::labels::label("(vacío)").into()),
        }
    }
}
/// Key to group without repeating texts.
#[derive(Clone, PartialEq, Eq, Hash)]
enum K {
    N(u64),
    T(String),
    L(bool),
    E(u8),
    V,
}

/// What is being accumulated in each cell.
#[derive(Clone, Copy, Debug)]
struct Acc {
    full: u64,
    n: u64,
    sum: f64,
    media: f64,
    m2: f64,
    prod: f64,
    min: f64,
    max: f64,
}
const ACC: Acc = Acc { full: 0, n: 0, sum: 0., media: 0., m2: 0., prod: 1., min: f64::INFINITY, max: f64::NEG_INFINITY };
impl Acc {
    fn set(&mut self, x: f64, full: bool) {
        self.full += full as u64;
        if x.is_nan() {
            return;
        }
        self.n += 1;
        self.sum += x;
        let d = x - self.media;
        self.media += d / self.n as f64;
        self.m2 += d * (x - self.media);
        self.prod *= x;
        self.min = self.min.min(x);
        self.max = self.max.max(x);
    }
    fn join(&mut self, o: &Acc) {
        self.full += o.full;
        if o.n == 0 {
            return;
        }
        let n = self.n + o.n;
        let d = o.media - self.media;
        self.m2 += o.m2 + d * d * self.n as f64 * o.n as f64 / n as f64;
        self.media += d * o.n as f64 / n as f64;
        self.n = n;
        self.sum += o.sum;
        self.prod *= o.prod;
        self.min = self.min.min(o.min);
        self.max = self.max.max(o.max);
    }
    fn value(&self, f: Function) -> Value {
        let div0 = Value::Error(crate::eval::DIV0);
        let n = self.n as f64;
        match f {
            Sum => Value::Num(self.sum),
            Count => Value::Num(self.full as f64),
            CountNums => Value::Num(n),
            Average if self.n == 0 => div0,
            Average => Value::Num(self.sum / n),
            Max | Min | Product if self.n == 0 => Value::Num(0.),
            Max => Value::Num(self.max),
            Min => Value::Num(self.min),
            Product => Value::Num(self.prod),
            StdDev | Var if self.n < 2 => div0,
            StdDevP | VarP if self.n == 0 => div0,
            Var => Value::Num(self.m2 / (n - 1.)),
            VarP => Value::Num(self.m2 / n),
            StdDev => Value::Num((self.m2 / (n - 1.)).sqrt()),
            StdDevP => Value::Num((self.m2 / n).sqrt()),
        }
    }
}

/// How a cell of the table is painted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Mark {
    pub bold: bool,
    /// Carries the number format of that source field.
    pub format: Option<usize>,
    /// Or this one of the workbook, by its `numFmtId`.
    pub number: Option<u32>,
    /// A label to the left, that far in.
    pub indent: Option<u8>,
}
const NORMAL: Mark = Mark { bold: false, format: None, number: None, indent: None };
const STRONG: Mark = Mark { bold: true, ..NORMAL };

/// The computed table. Positions count from the corner of the filters.
#[derive(Clone, Debug, Default)]
pub struct Calc {
    pub cells: Vec<(u32, u32, Value, Mark)>,
    /// Rows of the filters, with the empty one that separates them.
    pub page_idx: u32,
    /// Rows and columns of the table, without the filters.
    pub height: u32,
    pub width: u32,
    /// First header row, first data row and first data column.
    pub header: (u32, u32, u32),
    /// Sorted items of each field on an axis. Of one in groups, all of them, also those without
    /// data: their place is the one they have in the file.
    pub items: BTreeMap<usize, Vec<Item>>,
    /// Items, sorted, of the columns that are shown in groups.
    pub raw: BTreeMap<usize, Vec<Item>>,
    /// Item in each label cell, to collapse it.
    pub labels: HashMap<(u32, u32), (usize, String)>,
    /// Rows of the source behind the value that was asked about.
    pub behind: Vec<u32>,
    /// What each row and column of the data is of; nothing if they are too many.
    pub(crate) row_lines: Vec<Line>,
    pub(crate) col_lines: Vec<Line>,
}

/// What is visible of an axis: path of items and how far it reaches in the leaves of the tree.
#[derive(Clone, Debug)]
enum Node {
    Sheet(usize),
    /// Subtotal or collapsed item: level, first leaf and end.
    Group { level: usize, de: usize, a: usize, folded: bool },
    /// Item over its detail, with its subtotal or without it.
    Head { level: usize, de: usize, a: usize, sums: bool },
    /// Empty row after an item.
    Blank { level: usize, de: usize },
    General,
}

const MAX_OUTPUT: u64 = 4_000_000;
/// Those of Excel.
pub const MAX_VALUES: usize = 256;
pub(crate) const MAX_FIELDS: u32 = 1000;

/// Names of the fields: those of the header row, and then those of the groups over them.
pub fn fields(l: &Workbook, d: &Definition) -> Vec<String> {
    let h = &l.sheets[d.sheet];
    let columns = d.origin.c0..d.origin.c0 + d.width() as u32;
    columns.map(|c| l.visible(h, d.origin.f0, c).trim().to_string()).chain(d.extra.iter().map(|x| x.name.trim().to_string())).collect()
}

/// What is in the cell, as an item.
fn item(l: &Workbook, h: &Sheet, c: Option<&crate::Cell>) -> (K, Item) {
    let Some(c) = c else { return (K::V, Item::Empty) };
    match c.kind {
        Kind::Blank => (K::V, Item::Empty),
        Kind::Num => {
            let v = f64::from_bits(c.datum) + 0.;
            (K::N(v.to_bits()), Item::Num(v))
        }
        Kind::Bool => (K::L(c.datum != 0), Item::Log(c.datum != 0)),
        Kind::Error => (K::E(c.datum as u8), Item::Error(c.datum as u8)),
        _ => {
            let t = l.raw(h, c);
            if t.is_empty() {
                (K::V, Item::Empty)
            } else {
                (K::T(t.to_lowercase()), Item::Txt(t.to_string()))
            }
        }
    }
}

/// Data rows that really hold something.
fn data_rows(h: &Sheet, o: Range) -> (u32, u32) {
    (o.f0 + 1, o.f1.min(h.used.0.saturating_sub(1)))
}

/// The different items of a column, numbered as they appear.
#[derive(Default)]
struct Codes<'a> {
    /// Texts are looked at once.
    memo: Memo<'a, u32>,
    keys: HashMap<K, u32>,
    items: Vec<Item>,
}
impl<'a> Codes<'a> {
    fn of(&mut self, l: &'a Workbook, h: &'a Sheet, c: Option<&crate::Cell>) -> u32 {
        let (keys, items) = (&mut self.keys, &mut self.items);
        let mut look = || {
            let (k, i) = item(l, h, c);
            let next = items.len() as u32;
            *keys.entry(k).or_insert_with(|| {
                items.push(i);
                next
            })
        };
        match c.map(|c| c.kind) {
            Some(Kind::SharedStr | Kind::Inline) => self.memo.get(l, h, c, false, look),
            _ => look(),
        }
    }
}
/// Distinct items of a field, sorted. To choose what is shown.
pub fn items(l: &Workbook, d: &Definition, field: usize) -> Vec<Item> {
    if d.by(field).is_some() {
        return items_with_data(l, d, field).into_iter().filter(|x| x.1.is_some()).map(|x| x.0).collect();
    }
    raw_items(l, d, field, 10_000)
}
/// All of them, also the groups without data.
pub(crate) fn all_items(l: &Workbook, d: &Definition, field: usize) -> Vec<Item> {
    if d.by(field).is_some() { items_with_data(l, d, field).into_iter().map(|x| x.0).collect() } else { items(l, d, field) }
}
/// The same of a column of the source, as if it had no groups.
pub(crate) fn raw_items(l: &Workbook, d: &Definition, column: usize, most: usize) -> Vec<Item> {
    let h = &l.sheets[d.sheet];
    let c = d.origin.c0 + column as u32;
    let (a, b) = data_rows(h, d.origin);
    let mut seen = Codes::default();
    for f in a..=b {
        seen.of(l, h, h.cell(f, c));
        if seen.items.len() >= most {
            break;
        }
    }
    let mut v = seen.items;
    v.light_sort_by(Item::compare);
    v
}

/// Some columns of the source, as items: each row has the number of the item of each column.
struct Columns {
    /// Which ones, sorted.
    which: Vec<usize>,
    codes: Vec<u32>,
    list: Vec<Vec<Item>>,
}
impl Columns {
    fn read(l: &Workbook, d: &Definition, mut which: Vec<usize>) -> Columns {
        which.light_sort();
        which.dedup();
        let h = &l.sheets[d.sheet];
        let (a, b) = data_rows(h, d.origin);
        let mut seen: Vec<Codes> = which.iter().map(|_| Codes::default()).collect();
        let mut codes = Vec::with_capacity((b + 1).saturating_sub(a) as usize * which.len());
        for f in a..=b {
            for (c, seen) in which.iter().zip(&mut seen) {
                codes.push(seen.of(l, h, h.cell(f, d.origin.c0 + *c as u32)));
            }
        }
        Columns { codes, list: seen.into_iter().map(|c| c.items).collect(), which }
    }
    /// How a field takes its items from its column.
    fn lens(&self, l: &Workbook, d: &Definition, field: usize, room: &mut usize) -> Result<Lens, String> {
        let j = self.which.binary_search(&d.column(field)).map_err(|_| GONE)?;
        let (items, rank) = pivot_groups::arrange(d, field, &self.list[j], l.f1904, room)?;
        Ok(Lens { j, items, rank })
    }
    /// The items of a column that a timeline leaves out.
    fn outside(&self, d: &Definition, j: usize) -> Option<Vec<bool>> {
        let span = d.between.get(&self.which[j]).filter(|_| d.grouped.contains_key(&self.which[j]))?;
        Some(self.list[j].iter().map(|x| !matches!(x, Item::Num(v) if (span.0..=span.1).contains(&(v.floor() as i64)))).collect())
    }
}
struct Lens {
    /// Its column, by its place among the ones read.
    j: usize,
    /// Items of the field, in order, and which one each item of the column is.
    items: Vec<Item>,
    rank: Vec<u32>,
}

/// The items of a field with whether something is left of each one after what other fields hide,
/// or nothing if it is a group without any data.
pub(crate) fn items_with_data(l: &Workbook, d: &Definition, field: usize) -> Vec<(Item, Option<bool>)> {
    let others: Vec<usize> = d.hidden.iter().filter(|x| *x.0 != field && !x.1.is_empty() && *x.0 < d.len()).map(|x| *x.0).collect();
    let filtered = d.between.keys().copied().filter(|c| d.grouped.contains_key(c));
    let columns = Columns::read(l, d, others.iter().copied().chain([field]).map(|f| d.column(f)).chain(filtered).filter(|c| *c < d.width()).collect());
    let mut room = pivot_groups::MAX_IN_ALL;
    let Ok(own) = columns.lens(l, d, field, &mut room) else { return vec![] };
    with_data(l, d, &columns, own, &others, room)
}
/// The items of a column of the source for a timeline, whatever its groups.
pub(crate) fn dates_with_data(l: &Workbook, d: &Definition, column: usize) -> Vec<(Item, bool)> {
    let mut plain = d.clone();
    plain.grouped.remove(&column);
    // What the groups of the same column hide does count.
    items_with_data(l, &plain, column).into_iter().map(|x| (x.0, x.1 == Some(true))).collect()
}
fn with_data(l: &Workbook, d: &Definition, columns: &Columns, own: Lens, others: &[usize], mut room: usize) -> Vec<(Item, Option<bool>)> {
    // Of each column, the items that are left out.
    let mut out: Vec<(usize, Vec<bool>)> = (0..columns.which.len()).filter_map(|j| Some((j, columns.outside(d, j)?))).collect();
    for f in others {
        let (Ok(x), Some(hidden)) = (columns.lens(l, d, *f, &mut room), d.hidden.get(f)) else { continue };
        let gone: Vec<bool> = x.items.iter().map(|i| hidden.contains(&i.key())).collect();
        out.push((x.j, x.rank.iter().map(|k| gone[*k as usize]).collect()));
    }
    let mut data: Vec<Option<bool>> = vec![None; own.items.len()];
    for row in columns.codes.chunks_exact(columns.which.len().max(1)) {
        let k = &mut data[own.rank[row[own.j] as usize] as usize];
        if *k != Some(true) {
            *k = Some(!out.iter().any(|(j, gone)| gone[row[*j] as usize]));
        }
    }
    own.items.into_iter().zip(data).collect()
}

const GONE: &str = "La tabla dinámica usa un campo que ya no está en el origen";

/// Computes the table.
pub fn compute(l: &Workbook, d: &Definition) -> Result<Calc, String> {
    compute_with(l, d, None)
}
/// The same, and the rows that the value at that row and column of the table comes from.
pub(crate) fn compute_with(l: &Workbook, d: &Definition, ask: Option<(u32, u32)>) -> Result<Calc, String> {
    let h = &l.sheets[d.sheet];
    let o = d.origin;
    if !d.sound() {
        return Err("Los grupos de un campo no se entienden".into());
    }
    if d.values.len() > MAX_VALUES {
        return Err("Una tabla dinámica admite 256 valores como mucho".into());
    }
    if d.on_axes().any(|c| c >= d.len()) || d.values.iter().any(|v| v.field >= d.width() && d.calculated(v.field).is_none()) {
        return Err(GONE.into());
    }
    if d.on_axes().any(|c| d.calculated(c).is_some()) {
        return Err("Un campo calculado solo puede ir en los valores".into());
    }
    let program = pivot_calculated::Program::new(l, d, d.values.iter().map(|v| v.field))?;
    let names = fields(l, d);
    let (r, cn, kn) = (d.rows.len(), d.columns.len(), d.values.len());
    // What is added up: the values, and after them the columns that the calculated ones use.
    let kt = kn + program.columns.len();
    // Fields that have to be read as items: those on the axes and those with hidden items; and
    // the ones of the groups, which are of the file even if they are nowhere.
    let mut used: Vec<usize> = d.on_axes().chain(d.hidden.iter().filter(|x| !x.1.is_empty() && *x.0 < d.len()).map(|x| *x.0)).chain(d.grouped.keys().copied()).chain((d.width()..d.len()).filter(|c| d.calculated(*c).is_none())).collect();
    used.light_sort();
    used.dedup();
    let used_pos = |c: usize| used.binary_search(&c).unwrap_or(0);
    // The columns they are of.
    let mut which: Vec<usize> = used.iter().map(|c| d.column(*c)).collect();
    which.light_sort();
    which.dedup();
    let (fa, fb) = data_rows(h, o);
    let total = (fb + 1).saturating_sub(fa) as usize;
    let mu = which.len();
    let mut codes: Vec<u32> = Vec::with_capacity(total * mu);
    let mut internal: Vec<Codes> = (0..mu).map(|_| Codes::default()).collect();
    let mut nums: Vec<f64> = Vec::with_capacity(total * kt);
    let mut full: Vec<bool> = Vec::with_capacity(total * kt);
    let mut cols: Vec<(u32, usize, bool)> = which.iter().enumerate().map(|(j, c)| (o.c0 + *c as u32, j, false)).chain(d.values.iter().map(|v| v.field).chain(program.columns.iter().copied()).enumerate().filter(|x| x.1 < d.width()).map(|(k, f)| (o.c0 + f as u32, k, true))).collect();
    cols.light_sort_by_key(|x| x.0);
    let mut row_u = vec![0u32; mu];
    let mut row_v = vec![(f64::NAN, false); kt];
    for f in fa..=fb {
        let cells = h.row(f);
        for (c, j, value) in &cols {
            let x = cells.binary_search_by_key(c, |x| x.col as u32).ok().map(|i| &cells[i]);
            if *value {
                row_v[*j] = match x {
                    Some(x) if x.kind == Kind::Num => (f64::from_bits(x.datum), true),
                    Some(x) => (f64::NAN, x.kind != Kind::Blank && !(matches!(x.kind, Kind::Inline | Kind::SharedStr) && l.raw(h, x).is_empty())),
                    None => (f64::NAN, false),
                };
            } else {
                row_u[*j] = internal[*j].of(l, h, x);
            }
        }
        codes.extend_from_slice(&row_u);
        for (x, b) in &row_v {
            nums.push(*x);
            full.push(*b);
        }
    }
    let columns = Columns { codes, list: internal.into_iter().map(|c| c.items).collect(), which };
    let codes = &columns.codes;
    // Order of each item within its field.
    let mut place: Vec<usize> = Vec::with_capacity(used.len());
    let mut range: Vec<Vec<u32>> = Vec::with_capacity(used.len());
    let mut items: BTreeMap<usize, Vec<Item>> = BTreeMap::new();
    let mut room = pivot_groups::MAX_IN_ALL;
    for c in &used {
        let x = columns.lens(l, d, *c, &mut room)?;
        place.push(x.j);
        range.push(x.rank);
        items.insert(*c, x.items);
    }
    // What is left out of each column, by its items: seen once, and not in each row.
    let mut out: Vec<Vec<bool>> = (0..mu).map(|j| columns.outside(d, j).unwrap_or_else(|| vec![false; columns.list[j].len()])).collect();
    for (x, c) in used.iter().enumerate() {
        if let Some(s) = d.hidden.get(c).filter(|s| !s.is_empty()) {
            let gone: Vec<bool> = items[c].iter().map(|i| s.contains(&i.key())).collect();
            for (o, k) in out[place[x]].iter_mut().zip(&range[x]) {
                *o |= gone[*k as usize];
            }
        }
    }
    // Leaves of the row and column trees, and the cell of each data row.
    let lens = |v: &[usize]| -> Vec<(usize, &[u32])> { v.iter().map(|c| used_pos(*c)).map(|x| (place[x], &range[x][..])).collect() };
    let (jf, jc) = (lens(&d.rows), lens(&d.columns));
    let mut row_leaves: HashMap<Box<[u32]>, u32> = HashMap::new();
    let mut col_leaves: HashMap<Box<[u32]>, u32> = HashMap::new();
    let mut even_pages: HashMap<(u32, u32), usize> = HashMap::new();
    let mut accs: Vec<Acc> = vec![];
    let (mut bf, mut bc) = (Vec::with_capacity(r), Vec::with_capacity(cn));
    // Leaf of the rows and of the columns that each row of the source is in.
    let mut from: Vec<(u32, u32, u32)> = vec![];
    'rows: for i in 0..total {
        let code = &codes[i * mu..(i + 1) * mu];
        for (out, k) in out.iter().zip(code) {
            if out[*k as usize] {
                continue 'rows;
            }
        }
        bf.clear();
        bf.extend(jf.iter().map(|(j, rank)| rank[code[*j] as usize]));
        bc.clear();
        bc.extend(jc.iter().map(|(j, rank)| rank[code[*j] as usize]));
        let next = row_leaves.len() as u32;
        let a = match row_leaves.get(&bf[..]) {
            Some(x) => *x,
            None => *row_leaves.entry(bf.clone().into_boxed_slice()).or_insert(next),
        };
        let next = col_leaves.len() as u32;
        let b = match col_leaves.get(&bc[..]) {
            Some(x) => *x,
            None => *col_leaves.entry(bc.clone().into_boxed_slice()).or_insert(next),
        };
        if ask.is_some() {
            from.push((fa + i as u32, a, b));
        }
        let next = accs.len();
        let k = *even_pages.entry((a, b)).or_insert(next);
        if k == next {
            accs.extend(std::iter::repeat_n(ACC, kt));
        }
        for v in 0..kt {
            accs[k + v].set(nums[i * kt + v], full[i * kt + v]);
        }
    }
    // What a value is with all that was added up for it.
    let value_of = |k: usize, sum: &dyn Fn(usize) -> Acc| -> Value {
        let v = &d.values[k];
        if d.calculated(v.field).is_none() {
            return sum(k).value(v.function);
        }
        program.value(l, d.sheet, v.field, &|i| sum(kn + i).sum)
    };
    // The leaves, in order.
    let sort = |m: HashMap<Box<[u32]>, u32>, axis: &[usize], pages: &mut HashMap<(u32, u32), usize>, of: fn(&(u32, u32)) -> u32| {
        let mut v: Vec<(Box<[u32]>, u32)> = m.into_iter().collect();
        v.light_sort();
        let all = v.len();
        // Numbers may be missing, of the leaves already taken away.
        let ids = v.iter().map(|x| x.1 as usize + 1).max().unwrap_or(0);
        if axis.iter().any(|f| d.order.contains_key(f) || d.top.contains_key(f)) {
            let mut sums = vec![ACC; ids * kt];
            for (p, k) in pages.iter() {
                for j in 0..kt {
                    sums[of(p) as usize * kt + j].join(&accs[k + j]);
                }
            }
            let leaves = v.into_iter().map(|(p, i)| (p, i, sums[i as usize * kt..(i as usize + 1) * kt].to_vec())).collect();
            v = pivot_values::arrange(d, axis, leaves, &value_of).into_iter().map(|x| (x.0, x.1)).collect();
        }
        let mut new = vec![u32::MAX; ids];
        for (p, x) in v.iter().enumerate() {
            new[x.1 as usize] = p as u32;
        }
        if v.len() < all {
            pages.retain(|p, _| new[of(p) as usize] != u32::MAX);
        }
        (v.into_iter().map(|x| x.0).collect::<Vec<_>>(), new)
    };
    // To put them in order the calculated fields are computed for each one.
    if !d.order.is_empty() || !d.top.is_empty() {
        program.check(row_leaves.len().max(col_leaves.len()))?;
    }
    let before = even_pages.len();
    let (row_paths, nf) = sort(row_leaves, &d.rows, &mut even_pages, |p| p.0);
    if even_pages.len() < before {
        // The columns that were only of the rows taken away.
        let left: std::collections::HashSet<u32> = even_pages.keys().map(|p| p.1).collect();
        col_leaves.retain(|_, k| left.contains(k));
    }
    let (col_paths, nc) = sort(col_leaves, &d.columns, &mut even_pages, |p| p.1);
    // Data of each row leaf, per column leaf.
    let mut by_row: Vec<Vec<(u32, usize)>> = vec![vec![]; row_paths.len()];
    for ((a, b), k) in even_pages {
        by_row[nf[a as usize] as usize].push((nc[b as usize], k));
    }
    let item_of = |field: usize, rk: u32| &items[&field][rk as usize];
    let folded = |field: usize, rk: u32| d.collapsed.get(&field).is_some_and(|s| s.contains(&item_of(field, rk).key()));
    let tree = |paths: &[Box<[u32]>], fields: &[usize], total: bool, rows: bool| -> Vec<Node> {
        let mut v = vec![];
        let forms: Vec<Form> = fields.iter().map(|f| if rows { d.form_of(*f) } else { Form { shape: Shape::Tabular, blank: false, ..d.form_of(*f) } }).collect();
        fn descend(v: &mut Vec<Node>, cam: &[Box<[u32]>], fields: &[usize], (de, a): (usize, usize), level: usize, forms: &[Form], folded: &dyn Fn(usize, u32) -> bool) {
            if level == fields.len() {
                v.extend((de..a).map(Node::Sheet));
                return;
            }
            let mut i = de;
            while i < a {
                let x = cam[i][level];
                let j = i + cam[i..a].partition_point(|c| c[level] == x);
                let (last, form) = (level + 1 == fields.len(), forms[level]);
                if !last && folded(fields[level], x) {
                    v.push(Node::Group { level, de: i, a: j, folded: true });
                } else {
                    if !last && form.heads() {
                        v.push(Node::Head { level, de: i, a: j, sums: form.subtotal && form.top });
                    }
                    descend(v, cam, fields, (i, j), level + 1, forms, folded);
                    if form.subtotal && !form.on_top() && !last {
                        v.push(Node::Group { level, de: i, a: j, folded: false });
                    }
                }
                if form.blank && !last {
                    v.push(Node::Blank { level, de: i });
                }
                i = j;
            }
        }
        descend(&mut v, paths, fields, (0, paths.len()), 0, &forms, &folded);
        if total && !fields.is_empty() && !paths.is_empty() {
            v.push(Node::General);
        }
        v
    };
    let vf = tree(&row_paths, &d.rows, d.total_rows, true);
    let vc = tree(&col_paths, &d.columns, d.total_columns, false);
    let side = |n: &Node, total: usize| match n {
        Node::Sheet(i) => (*i, *i + 1),
        Node::Group { de, a, .. } | Node::Head { de, a, .. } => (*de, *a),
        Node::Blank { .. } => (0, 0),
        Node::General => (0, total),
    };
    let col_levels = cn + (kn > 1) as usize;
    let col_axis = col_levels > 0;
    // Where the label of each field of the rows goes.
    let places = d.places();
    let lab = places.last().map_or(col_axis as usize, |p| p.0 as usize + 1);
    let data_width = vc.len().max(1) * kn.max(1);
    let data_height = vf.len().max(1);
    if (lab + data_width) as u64 * (data_height + col_levels + 1) as u64 > MAX_OUTPUT || lab + data_width > crate::MAX_COLS as usize {
        return Err("La tabla dinámica saldría demasiado grande: pon menos campos en filas o columnas".into());
    }
    let raw = columns.which.iter().zip(&columns.list).filter(|(c, _)| d.grouped.contains_key(c) || d.extra.iter().any(|x| d.column(x.base) == **c));
    let raw = raw.map(|(c, v)| {
        let mut v = v.clone();
        v.light_sort_by(Item::compare);
        (*c, v)
    });
    program.check(data_width * data_height + row_paths.len() + col_paths.len())?;
    let mut c = Calc { raw: ooxml::light_sort::small_map(raw), items: items.clone(), ..Default::default() };
    let p = d.filters.len() as u32;
    c.page_idx = if p > 0 { p + 1 } else { 0 };
    // The names of the values may be alone in the first row.
    let above = (cn > 0 || kn < 2 || d.values_row) as u32;
    let header = if col_axis { col_levels as u32 + above - 1 } else { 0 };
    c.header = (above, 1 + header, lab as u32);
    c.height = 1 + header + if kn > 0 || r > 0 { vf.len().max((r == 0) as usize) as u32 } else { 0 };
    c.width = (lab + if kn > 0 { vc.len().max(1) * kn } else { 0 }) as u32;
    let y0 = c.page_idx;
    let mut put = |f: u32, col: u32, v: Value, m: Mark| c.cells.push((f, col, v, m));
    // Filters.
    for (i, field) in d.filters.iter().enumerate() {
        put(i as u32, 0, Value::Txt(names[*field].clone()), STRONG);
        // The groups that no row is of do not count.
        let mut any = vec![d.by(*field).is_none(); items[field].len()];
        range[used_pos(*field)].iter().for_each(|k| any[*k as usize] = true);
        let all_items: Vec<&Item> = items[field].iter().zip(any).filter(|x| x.1).map(|x| x.0).collect();
        let seen: Vec<&Item> = all_items.iter().copied().filter(|x| !d.hidden.get(field).is_some_and(|s| s.contains(&x.key()))).collect();
        let t = match seen.len() {
            _ if seen.len() == all_items.len() => crate::labels::label("(Todo)").into(),
            1 => seen[0].text(),
            _ => crate::labels::label("(Varios elementos)").into(),
        };
        put(i as u32, 1, Value::Txt(t), NORMAL);
    }
    let titles = titles(l, d);
    let title = |k: usize| titles[k].clone();
    // Headers.
    if kn == 1 {
        // Without a column axis, the value title goes above its column.
        put(y0, if col_axis { 0 } else { lab as u32 }, Value::Txt(title(0)), STRONG);
    }
    let compact = |f: Option<&usize>| f.is_some_and(|f| d.form_of(*f).shape == Shape::Compact);
    let caption = |own: &Option<String>, usual: &'static str| own.clone().unwrap_or_else(|| usual.into());
    if compact(d.columns.first()) {
        put(y0, lab as u32, Value::Txt(caption(&d.captions.columns, crate::labels::label("Etiquetas de columna"))), STRONG);
    } else if col_axis && above > 0 {
        for j in 0..col_levels {
            let t = if j < cn { names[d.columns[j]].clone() } else { crate::labels::label("Valores").into() };
            put(y0, (lab + j) as u32, Value::Txt(t), STRONG);
        }
    }
    let names_row = y0 + header;
    // The first name of each column: those in compact form share one for all.
    for (j, field) in d.rows.iter().enumerate().filter(|(j, _)| places[*j].1 == 0) {
        let t = if j == 0 && compact(Some(field)) { caption(&d.captions.rows, crate::labels::label("Etiquetas de fila")) } else { names[*field].clone() };
        put(names_row, places[j].0, Value::Txt(t), STRONG);
    }
    let fmt_item = |field: usize, rk: u32| {
        let i = item_of(field, rk);
        (i.value(), Mark { format: matches!(i, Item::Num(_)).then(|| d.column(field)), ..NORMAL })
    };
    // Columns: each node for each value.
    let mut columns: Vec<(usize, usize)> = vec![];
    if kn > 0 {
        for (ni, _) in vc.iter().enumerate() {
            for k in 0..kn {
                columns.push((ni, k));
            }
        }
        if vc.is_empty() {
            columns.extend((0..kn).map(|k| (usize::MAX, k)));
        }
    }
    if let Some((f, col)) = ask {
        let place = f.checked_sub(names_row + 1).zip(col.checked_sub(lab as u32)).map(|(f, c)| (f as usize, c as usize));
        if let Some((f, (ni, _))) = place.filter(|p| p.0 < data_height).and_then(|(f, c)| Some((f, columns.get(c)?))) {
            let rows = vf.get(f).map_or((0, usize::MAX), |n| side(n, row_paths.len()));
            let cols = vc.get(*ni).map_or((0, usize::MAX), |n| side(n, col_paths.len()));
            // Those taken away are nowhere.
            let inside = |new: &[u32], k: u32, s: (usize, usize)| new.get(k as usize).is_some_and(|p| *p != u32::MAX && (s.0..s.1).contains(&(*p as usize)));
            c.behind = from.iter().filter(|x| inside(&nf, x.1, rows) && inside(&nc, x.2, cols)).map(|x| x.0).collect();
        }
    }
    if col_axis {
        let mut before: Option<&[u32]> = None;
        for (x, (ni, k)) in columns.iter().enumerate() {
            let col = (lab + x) as u32;
            let node = vc.get(*ni);
            match node {
                Some(Node::Sheet(i)) => {
                    let cam = &col_paths[*i];
                    let common = before.map_or(0, |a| a.iter().zip(cam.iter()).take_while(|(a, b)| a == b).count());
                    for j in (if *k == 0 { common } else { cn })..cn {
                        let (v, m) = fmt_item(d.columns[j], cam[j]);
                        put(y0 + 1 + j as u32, col, v, m);
                        c.labels.insert((y0 + 1 + j as u32, col), (d.columns[j], item_of(d.columns[j], cam[j]).key()));
                    }
                    before = Some(cam);
                }
                Some(Node::Group { level, de, folded, .. }) => {
                    let cam = &col_paths[*de];
                    let common = before.map_or(0, |a| a.iter().zip(cam.iter()).take_while(|(a, b)| a == b).count());
                    let it = item_of(d.columns[*level], cam[*level]);
                    if *folded {
                        for j in (if *k == 0 { common.min(*level) } else { cn })..=*level {
                            let (v, m) = fmt_item(d.columns[j], cam[j]);
                            put(y0 + 1 + j as u32, col, v, m);
                            c.labels.insert((y0 + 1 + j as u32, col), (d.columns[j], item_of(d.columns[j], cam[j]).key()));
                        }
                        before = Some(&cam[..=*level]);
                    } else if *k == 0 {
                        let t = if kn > 1 { format!("{} {}", it.text(), title(*k)) } else { format!("{} Total", it.text()) };
                        put(y0 + 1 + *level as u32, col, Value::Txt(t), STRONG);
                        before = Some(&cam[..*level]);
                    } else {
                        put(y0 + 1 + *level as u32, col, Value::Txt(format!("{} {}", it.text(), title(*k))), STRONG);
                    }
                }
                Some(Node::General) => {
                    let t = if kn > 1 { format!("Total {}", title(*k)) } else { caption(&d.captions.total, crate::labels::label("Total general")) };
                    put(y0 + 1, col, Value::Txt(t), STRONG);
                }
                Some(Node::Head { .. } | Node::Blank { .. }) | None => {}
            }
            if kn > 1 && !matches!(node, Some(Node::General) | Some(Node::Group { folded: false, .. })) {
                put(y0 + above + cn as u32, col, Value::Txt(title(*k)), STRONG);
            }
        }
    }
    // Rows.
    let y1 = y0 + 1 + header;
    let nrows = if vf.is_empty() && r == 0 { 1 } else { vf.len() };
    let mut before: Option<Vec<u32>> = None;
    let repeats = |j: usize| Some(d.form_of(d.rows[j])).is_some_and(|f| f.repeat && f.shape != Shape::Compact);
    let indents = d.rows.iter().any(|f| d.form_of(*f).shape == Shape::Compact);
    let mut row_acc: Vec<Acc> = vec![ACC; col_paths.len().max(1) * kt];
    // What the parts are of: the whole of each column leaf, and of the table.
    let leaves = col_paths.len();
    let mut whole: Vec<Acc> = vec![];
    if d.values.iter().any(|v| v.show != Show::Plain) {
        whole = vec![ACC; leaves.max(1) * kt];
        for (hc, k) in by_row.iter().flatten() {
            for v in 0..kt {
                whole[*hc as usize * kt + v].join(&accs[k + v]);
            }
        }
    }
    let all = (0, leaves.max(1));
    let across = |list: &[Acc], (a, b): (usize, usize), k: usize| {
        value_of(k, &|j| {
            let mut t = ACC;
            (a..b).for_each(|hc| t.join(&list[hc * kt + j]));
            t
        })
    };
    const NONE: Value = Value::Num(0.);
    let span = |ni: usize| vc.get(ni).map_or(all, |n| side(n, leaves));
    // The same in all the rows: what each column is compared with, unless it is its row.
    let of_column: Vec<Value> = {
        let general: Vec<Value> = d.values.iter().enumerate().map(|(k, v)| if v.show == Show::OfTotal { across(&whole, all, k) } else { NONE }).collect();
        columns.iter().map(|(ni, k)| match d.values[*k].show {
            Show::OfTotal => general[*k].clone(),
            Show::OfColumn => across(&whole, span(*ni), *k),
            Show::Plain | Show::OfRow => NONE,
        }).collect()
    };
    let formats: Vec<Option<usize>> = d.values.iter().map(|v| d.format_of(&names, v.field)).collect();
    for y in 0..nrows {
        let row = y1 + y as u32;
        let node = vf.get(y);
        let (fa, fb) = node.map_or((0, row_paths.len()), |n| side(n, row_paths.len()));
        let bold = matches!(node, Some(Node::General | Node::Group { folded: false, .. } | Node::Head { .. }));
        // The labels of an item and of those it is in, if they are not there from the row before.
        // Without `own`, only those that are repeated.
        let mut labels = |cam: &[u32], strong: bool, own: bool| {
            let common = before.as_ref().map_or(0, |a| a.iter().zip(cam.iter()).take_while(|(a, b)| a == b).count());
            let common = if own { common.min(cam.len() - 1) } else { cam.len() };
            for (j, x) in cam.iter().enumerate() {
                if j < common && !repeats(j) {
                    continue;
                }
                let (v, m) = fmt_item(d.rows[j], *x);
                let bold = strong && j + 1 == cam.len();
                put(row, places[j].0, v, Mark { bold, indent: indents.then_some(places[j].1), ..m });
                c.labels.insert((row, places[j].0), (d.rows[j], item_of(d.rows[j], *x).key()));
            }
            before = Some(cam.to_vec());
        };
        match node {
            Some(Node::Sheet(i)) if r > 0 => labels(&row_paths[*i], false, true),
            Some(Node::Group { level, de, folded: true, .. }) => labels(&row_paths[*de][..=*level], false, true),
            Some(Node::Head { level, de, .. }) => labels(&row_paths[*de][..=*level], true, true),
            Some(Node::Group { level, de, .. }) => {
                // The outer ones go on below it.
                labels(&row_paths[*de][..*level], false, false);
                let it = item_of(d.rows[*level], row_paths[*de][*level]);
                put(row, places[*level].0, Value::Txt(format!("{} Total", it.text())), Mark { indent: indents.then_some(places[*level].1), ..STRONG });
            }
            Some(Node::General) => put(row, 0, Value::Txt(caption(&d.captions.total, crate::labels::label("Total general"))), STRONG),
            Some(Node::Blank { level, de }) => {
                // As LibreOffice does.
                labels(&row_paths[*de][..*level], false, false);
                continue;
            }
            None if lab > 0 => put(row, 0, Value::Txt(if kn == 1 { title(0) } else { "Total".into() }), STRONG),
            Some(Node::Sheet(_)) | None => {}
        }
        if matches!(node, Some(Node::Head { sums: false, .. })) {
            continue;
        }
        if kn == 0 {
            continue;
        }
        // The data of these rows, per column leaf.
        row_acc.iter_mut().for_each(|a| *a = ACC);
        let mut any = vec![false; col_paths.len().max(1)];
        for hf in fa..fb {
            for (hc, k) in &by_row[hf] {
                any[*hc as usize] = true;
                for v in 0..kt {
                    row_acc[*hc as usize * kt + v].join(&accs[k + v]);
                }
            }
        }
        // The whole row, for the values that are a part of it.
        let of_row: Vec<Value> = d.values.iter().enumerate().map(|(k, v)| if v.show == Show::OfRow { across(&row_acc, all, k) } else { NONE }).collect();
        for (x, (ni, k)) in columns.iter().enumerate() {
            let (ca, cb) = span(*ni);
            if !any[ca..cb].contains(&true) {
                continue;
            }
            let of = &d.values[*k];
            let f = of.function;
            let mut v = across(&row_acc, (ca, cb), *k);
            // A calculated one is always worth its formula.
            let counts = f == Count && d.calculated(of.field).is_none();
            if counts && v == NONE {
                continue;
            }
            let strong = bold || matches!(vc.get(*ni), Some(Node::General) | Some(Node::Group { folded: false, .. }));
            match of.show {
                Show::Plain => {}
                Show::OfRow => v = pivot_values::part(v, &of_row[*k]),
                Show::OfTotal | Show::OfColumn => v = pivot_values::part(v, &of_column[x]),
            }
            let number = of.number_format();
            let fmt = formats[*k].filter(|_| number.is_none() && !matches!(f, Count | CountNums));
            put(row, (lab + x) as u32, v, Mark { bold: strong, format: fmt, number, indent: None });
        }
    }
    let line = |n: Option<&Node>, paths: &[Box<[u32]>], value: usize| {
        let (kind, path) = match n {
            Some(Node::Sheet(i)) => (LineKind::Data, &paths[*i][..]),
            Some(Node::Group { level, de, folded: false, .. }) => (LineKind::Subtotal, &paths[*de][..=*level]),
            Some(Node::Group { level, de, .. } | Node::Head { level, de, .. }) => (LineKind::Data, &paths[*de][..=*level]),
            Some(Node::Blank { level, de }) => (LineKind::Blank, &paths[*de][..=*level]),
            Some(Node::General) => (LineKind::Total, &[][..]),
            None => (LineKind::Data, &[][..]),
        };
        Line { kind, path: path.into(), value: value as u32 }
    };
    if ask.is_none() && nrows <= MAX_LINES && columns.len() <= MAX_LINES {
        c.row_lines = (0..nrows).map(|y| line(vf.get(y), &row_paths, 0)).collect();
        c.col_lines = columns.iter().map(|(ni, k)| line(vc.get(*ni), &col_paths, *k)).collect();
    }
    // Labels also count from the corner of the filters.
    Ok(c)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::edit::Editor;

    pub(crate) fn workbook(rows: &[&str]) -> (Workbook, Editor) {
        let b = crate::blank::template("Datos").write().unwrap();
        let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        let mut v = vec![];
        for (f, t) in rows.iter().enumerate() {
            for (c, x) in t.split(';').enumerate() {
                v.push((f as u32, c as u32, x.to_string()));
            }
        }
        e.write(&mut l, 0, v).unwrap();
        (l, e)
    }
    pub(crate) const SALES: &[&str] = &["Región;Producto;Ventas;Unidades", "Norte;Peras;10;1", "Sur;Peras;20;2", "norte;Uvas;5;3", "Este;Uvas;7;", "Sur;Kiwis;3;4", "Norte;Peras;1;5"];
    pub(crate) fn grid(c: &Calc) -> Vec<Vec<String>> {
        let mut v = vec![vec![String::new(); c.width as usize]; (c.page_idx + c.height) as usize];
        for (f, col, x, _) in &c.cells {
            v[*f as usize][*col as usize] = match x {
                Value::Num(n) => general(*n, 10),
                Value::Txt(t) => t.clone(),
                o => format!("{o:?}"),
            };
        }
        v
    }
    #[test]
    fn sum_by_rows() {
        let (l, _) = workbook(SALES);
        let mut d = Definition::fresh(0, Range::read("A1:D7").unwrap());
        d.rows = vec![0];
        d.values = vec![Data::new(2, Sum)];
        let c = compute(&l, &d).unwrap();
        assert_eq!(grid(&c), [["Región", "Suma de Ventas"], ["Este", "7"], ["Norte", "16"], ["Sur", "23"], ["Total general", "46"]]);
        assert_eq!(c.header, (1, 1, 1));
        d.hidden.insert(0, ["sur".to_string()].into());
        let c = compute(&l, &d).unwrap();
        assert_eq!(grid(&c).last().unwrap(), &["Total general", "23"]);
    }
    #[test]
    fn rows_columns_and_subtotals() {
        let (l, _) = workbook(SALES);
        let mut d = Definition::fresh(0, Range::read("A1:D7").unwrap());
        d.rows = vec![0, 1];
        d.columns = vec![];
        d.values = vec![Data::new(2, Sum), Data::new(3, Count)];
        let c = compute(&l, &d).unwrap();
        let g = grid(&c);
        assert_eq!(g[0], ["", "", "Valores", ""]);
        assert_eq!(g[1], ["Región", "Producto", "Suma de Ventas", "Cuenta de Unidades"]);
        assert_eq!(g[2], ["Este", "Uvas", "7", ""]);
        assert_eq!(g[3], ["Este Total", "", "7", ""]);
        assert_eq!(g[4], ["Norte", "Peras", "11", "2"]);
        assert_eq!(g[5], ["", "Uvas", "5", "1"]);
        assert_eq!(g.last().unwrap(), &["Total general", "", "46", "5"]);
        d.collapsed.insert(0, ["norte".to_string()].into());
        let g = grid(&compute(&l, &d).unwrap());
        assert_eq!(g[4], ["Norte", "", "16", "3"]);
        assert_eq!(g[5], ["Sur", "Kiwis", "3", "1"]);
    }
    #[test]
    fn columns_and_filters() {
        let (l, _) = workbook(SALES);
        let mut d = Definition::fresh(0, Range::read("A1:D7").unwrap());
        d.rows = vec![1];
        d.columns = vec![0];
        d.filters = vec![3];
        d.values = vec![Data::new(2, Average)];
        let c = compute(&l, &d).unwrap();
        let g = grid(&c);
        assert_eq!(c.page_idx, 2);
        assert_eq!(g[0][..2], ["Unidades", "(Todo)"]);
        assert_eq!(g[2], ["Promedio de Ventas", "Región", "", "", ""]);
        assert_eq!(g[3], ["Producto", "Este", "Norte", "Sur", "Total general"]);
        assert_eq!(g[4], ["Kiwis", "", "", "3", "3"]);
        assert_eq!(g[5], ["Peras", "", "5,5", "20", "10,33333333"]);
        assert_eq!(c.height, 6);
        assert_eq!(c.header, (1, 2, 1));
        d.hidden.insert(3, ["".to_string(), "4".to_string()].into());
        let g = grid(&compute(&l, &d).unwrap());
        assert_eq!(g[0][..2], ["Unidades", "(Varios elementos)"]);
    }
    #[test]
    fn values_only_and_blank() {
        let (l, _) = workbook(SALES);
        let mut d = Definition::fresh(0, Range::read("A1:D7").unwrap());
        d.values = vec![Data::new(2, Max)];
        assert_eq!(grid(&compute(&l, &d).unwrap()), [["Máx de Ventas"], ["20"]]);
        d.values = vec![];
        d.rows = vec![1];
        assert_eq!(grid(&compute(&l, &d).unwrap()), [["Producto"], ["Kiwis"], ["Peras"], ["Uvas"], ["Total general"]]);
        d.rows = vec![9];
        assert!(compute(&l, &d).is_err());
    }
}
