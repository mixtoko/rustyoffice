//! Formula evaluation. When in doubt it gives no result: never a made-up one.
pub use crate::parse::compile;
use crate::parse::{bbox, da_ref, Corner, Expr, CellRef};
use crate::input;
use crate::{Sheet, Workbook, Range, Kind, MAX_COLS, MAX_ROWS};
use ooxml::format::{calendar, date, series};
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;

/// The longest text Excel accepts in a cell.
const MAX_TEXT: usize = 32_767;
/// Positions in the list of errors in `lib.rs`.
const NULL: u8 = 0;
pub const DIV0: u8 = 1;
pub const VALUE: u8 = 2;
pub const REF: u8 = 3;
pub const NAME: u8 = 4;
pub const NUM: u8 = 5;
pub const ND: u8 = 6;

#[path = "eval_extra.rs"]
mod more;
#[path = "eval_cache.rs"]
mod cache;
#[path = "eval_totals.rs"]
mod totals;
#[path = "eval_stats.rs"]
mod stats;
#[path = "eval_engineering.rs"]
mod engineering;
#[path = "eval_finance.rs"]
mod finance;
#[path = "eval_matrix.rs"]
mod algebra;
pub(crate) use algebra::transform;
#[path = "eval_words.rs"]
mod words;
#[path = "eval_ets.rs"]
mod ets;
pub(crate) use ets::{steps_after, usual_season};
#[path = "eval_lambda.rs"]
mod lambda;
#[path = "eval_pivotdata.rs"]
mod pivotdata;
pub use cache::Cache;
pub use more::{CALC, SPILL};
pub(crate) use more::{erfc, normal_inv, is_array, is_legacy, variable_name};
#[path = "eval_lift.rs"]
mod lift;
#[path = "eval_refs.rs"]
mod refs;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Num(f64),
    Txt(String),
    Log(bool),
    Empty,
    Error(u8),
}
use Value::*;

/// Context: the cell being evaluated and the cell the formula was written for.
pub struct Ctx<'a> {
    pub workbook: &'a Workbook,
    pub sheet: &'a Sheet,
    pub cell: (u32, u32),
    pub base: (u32, u32),
    pub count: Count,
    pub(crate) pending_items: Option<&'a crate::recalc::Maps>,
    /// Those that are known not to have a result, with all that their arrays fill.
    pub(crate) without_result: Option<&'a crate::recalc::Maps>,
    /// LET names in scope.
    vars: RefCell<Vec<(String, more::Bound<'a>)>>,
    /// Array formula: ranges inside operations are computed element by element.
    pub(crate) is_array: Cell<bool>,
    /// Defined names that turned out to be a LAMBDA (or not), to read each one once.
    functions: RefCell<Vec<Named<'a>>>,
    /// Indexes of the tables being searched, during a recalculation.
    pub(crate) cache: Option<&'a Cache>,
    /// A dynamic array being computed: the cells it takes now, which are not data for it.
    pub(crate) own: Option<Range>,
    /// For what is not a cell (`known`): set when it reads one without a result.
    pub(crate) lacking: Option<&'a Cell<bool>>,
}
type Named<'a> = (String, Option<std::rc::Rc<lambda::Closure<'a>>>);
/// What a calculation has spent.
pub struct Count {
    pub(crate) cells: Cell<u64>,
    /// What it can spend: with less than usual, what it reads is counted before going through it.
    most: Cell<u64>,
    /// The result cannot be trusted: the formula has to be shown.
    doubtful: Cell<bool>,
    /// A function that does not exist is `#NAME?`, whoever wrote it.
    pub(crate) only_names: Cell<bool>,
    /// It is worked out to be shown here, and not to compare it with what a file had: a text is a
    /// number or not as it is read here.
    pub(crate) here: Cell<bool>,
    depth: Cell<u32>,
    /// LAMBDA calls one inside another, and where the stack was at the first one.
    calls: Cell<(u32, usize)>,
    /// A LAMBDA calls itself without end.
    endless: Cell<bool>,
    /// A cell not yet computed that was needed.
    pub(crate) is_missing: Cell<Option<(usize, u32, u32)>>,
}
const MAX_CELLS: u64 = 5_000_000;
impl Default for Count {
    fn default() -> Count {
        Count { cells: Cell::new(0), most: Cell::new(MAX_CELLS), doubtful: Cell::new(false), only_names: Cell::new(false), here: Cell::new(false), depth: Cell::new(0), calls: Cell::new((0, 0)), endless: Cell::new(false), is_missing: Cell::new(None) }
    }
}
impl Count {
    /// Whether it has less than usual to spend.
    fn is_short(&self) -> bool {
        self.most.get() < MAX_CELLS
    }
}

/// What finding out where the link of a formula leads can cost each time the pointer reaches it, and once it rests
/// there or the link is followed.
pub const LINK_OVER: u64 = 20_000;
pub const LINK_FOLLOWED: u64 = 1_000_000;
/// Where a cell with `=HYPERLINK(…)` leads: its first argument, if it is something that a link may be. Nothing if
/// knowing it costs more than `most`: a file can say anything there, and it is asked for while the pointer moves.
pub fn formula_link(l: &Workbook, h: &Sheet, f: u32, c: u32, most: u64) -> Option<crate::Link> {
    link_or_cost(l, h, f, c, most).unwrap_or(None)
}
/// The same, or an error if it is not known for now, above all because it costs more.
pub fn link_or_cost(l: &Workbook, h: &Sheet, f: u32, c: u32, most: u64) -> Result<Option<crate::Link>, TooMuch> {
    let x = Ctx::limited(l, h, (f, c), most);
    let link = link_with(&x, l, h, f, c);
    if x.count.doubtful.get() { Err(TooMuch) } else { Ok(link) }
}
#[derive(Debug, PartialEq)]
pub struct TooMuch;
fn link_with(x: &Ctx, l: &Workbook, h: &Sheet, f: u32, c: u32) -> Option<crate::Link> {
    let t = h.formula(f, c).filter(|t| t.get(..10).is_some_and(|x| x.eq_ignore_ascii_case("HYPERLINK(")))?;
    let Expr::F(n, a) = crate::parse::compile_cell(&t)? else { return None };
    if n != "HYPERLINK" {
        return None;
    }
    let Txt(to) = x.eval(a.first()?) else { return None };
    if x.count.doubtful.get() || x.count.endless.get() {
        return None;
    }
    let target = l.place_named(&to).or_else(|| crate::links::is_valid_target(&to).ok())?;
    Some(crate::Link { range: Range::single(f, c), target, tip: String::new(), display: String::new() })
}
pub fn cell_value(l: &Workbook, h: &Sheet, f: u32, c: u32) -> Value {
    h.cell(f, c).map_or(Empty, |x| value(l, h, x))
}
fn value(l: &Workbook, h: &Sheet, x: &crate::Cell) -> Value {
    match x.kind {
        Kind::Blank => Empty,
        Kind::Num => Num(f64::from_bits(x.datum)),
        Kind::Bool => Log(x.datum != 0),
        Kind::Error => Error(x.fault() as u8),
        _ => Txt(l.raw(h, x).into()),
    }
}

fn number(t: &str) -> Option<f64> {
    let t = t.trim();
    // `parse` also accepts «inf» and «nan».
    t.bytes().all(|b| b.is_ascii_digit() || b"+-.eE".contains(&b)).then(|| t.parse().ok()).flatten().filter(|x: &f64| x.is_finite())
}

impl Value {
    /// The same, or the error of a number too big to be one: no cell has an infinite one, and no file could say it.
    pub(crate) fn finite(self) -> Value {
        if matches!(self, Value::Num(n) if !n.is_finite()) { Value::Error(NUM) } else { self }
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            Num(n) => Some(*n),
            Log(b) => Some(*b as u8 as f64),
            Empty => Some(0.),
            Txt(t) => number(t),
            Error(_) => None,
        }
    }
    pub(crate) fn txt(&self) -> String {
        match self {
            Num(n) => ooxml::format::general(*n, 15),
            Txt(t) => t.clone(),
            Log(b) => crate::logical(*b).into(),
            _ => String::new(),
        }
    }
    pub fn as_bool(&self) -> bool {
        match self {
            Log(b) => *b,
            Num(n) => *n != 0.,
            _ => false,
        }
    }
    pub fn is_error(&self) -> bool {
        matches!(self, Error(_))
    }
}

/// Dictionary order: signs before digits and digits before letters, accents do not count
/// and ñ goes after n.
fn alphabetical(s: impl Iterator<Item = char>) -> impl Iterator<Item = (bool, char, bool)> {
    s.flat_map(|c| {
        let double = c == 'ß';
        let (c, after) = match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => ('a', false),
            'é' | 'è' | 'ë' | 'ê' => ('e', false),
            'í' | 'ì' | 'ï' | 'î' => ('i', false),
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'ø' => ('o', false),
            'ú' | 'ù' | 'ü' | 'û' => ('u', false),
            'ý' | 'ÿ' => ('y', false),
            'ç' => ('c', false),
            'ñ' => ('n', true),
            'ß' => ('s', false),
            c => (c, false),
        };
        let one = (c.is_alphanumeric(), c, after);
        std::iter::repeat_n(one, 1 + double as usize)
    })
}
/// Two texts in dictionary order, whatever their case. Sorting and searching spend their time
/// here: the first letter that differs usually decides, and nothing is copied.
pub(crate) fn compare_texts(x: &str, y: &str) -> Ordering {
    let (p, q) = (x.as_bytes(), y.as_bytes());
    let same = p.iter().zip(q).take_while(|(a, b)| a.is_ascii() && a.eq_ignore_ascii_case(b)).count();
    match (p.get(same), q.get(same)) {
        (None, b) => return if b.is_none() { Ordering::Equal } else { Ordering::Less },
        (_, None) => return Ordering::Greater,
        (Some(a), Some(b)) if a.is_ascii() && b.is_ascii() => {
            let key = |b: &u8| (b.is_ascii_alphanumeric(), b.to_ascii_lowercase());
            return key(a).cmp(&key(b));
        }
        _ => {}
    }
    // The lower case of a sigma depends on the letters around it.
    if x.contains('Σ') || y.contains('Σ') {
        let (x, y) = (x.to_lowercase(), y.to_lowercase());
        return alphabetical(x.chars()).cmp(alphabetical(y.chars())).then_with(|| x.cmp(&y));
    }
    // What is equal so far is ASCII, so this is a character boundary in both.
    let (x, y) = (&x[same..], &y[same..]);
    fn low(s: &str) -> impl Iterator<Item = char> + '_ {
        s.chars().flat_map(char::to_lowercase)
    }
    alphabetical(low(x)).cmp(alphabetical(low(y))).then_with(|| low(x).cmp(low(y)))
}
pub fn compare(a: &Value, b: &Value) -> Option<Ordering> {
    let order = |v: &Value| match v {
        Num(_) | Empty => 0,
        Txt(_) => 1,
        Log(_) => 2,
        Error(_) => 3,
    };
    match (a, b) {
        (Error(_), _) | (_, Error(_)) => None,
        (Empty, Txt(t)) => Some("".cmp(t.as_str())),
        (Txt(t), Empty) => Some(t.as_str().cmp("")),
        (Empty, Log(y)) => Some(false.cmp(y)),
        (Log(x), Empty) => Some(x.cmp(&false)),
        (Txt(x), Txt(y)) => Some(compare_texts(x, y)),
        (Log(x), Log(y)) => Some(x.cmp(y)),
        _ if order(a) == order(b) => {
            // Excel compares with 15 digits: 0.1+0.2 equals 0.3.
            let (x, y) = (a.num()?, b.num()?);
            compare_numbers(x, y)
        }
        _ => Some(order(a).cmp(&order(b))),
    }
}
#[inline]
pub(crate) fn compare_numbers(x: f64, y: f64) -> Option<Ordering> {
    if (x - y).abs() <= 4. * f64::EPSILON * x.abs().max(y.abs()) {
        return Some(Ordering::Equal);
    }
    x.partial_cmp(&y)
}

type R = Result<Value, u8>;
/// The values of a list: those of some cells, or computed.
pub(crate) enum Listed<'a> {
    Cells(&'a Sheet, Range),
    Values(Vec<Value>),
}
#[derive(Clone)]
struct Mat {
    f: usize,
    c: usize,
    v: Vec<Value>,
}
/// What counts as true where a logical value is expected: a text has to say it.
fn truth(v: &Value) -> Result<bool, u8> {
    match v {
        Error(e) => Err(*e),
        Txt(t) => match t.to_lowercase().as_str() {
            "verdadero" | "true" => Ok(true),
            "falso" | "false" => Ok(false),
            l if l.eq_ignore_ascii_case(crate::logical(true)) => Ok(true),
            l if l.eq_ignore_ascii_case(crate::logical(false)) => Ok(false),
            _ => Err(VALUE),
        },
        v => Ok(v.as_bool()),
    }
}

impl Mat {
    /// Repeating single rows or columns.
    fn value_at(&self, f: usize, c: usize) -> Value {
        let (f, c) = (if self.f == 1 { 0 } else { f }, if self.c == 1 { 0 } else { c });
        if f >= self.f || c >= self.c { Error(ND) } else { self.v[f * self.c + c].clone() }
    }
}

/// Beyond 2^27 Excel gives up on the trigonometric functions.
fn angle(x: f64) -> Result<f64, u8> {
    if x.abs() < 134_217_728. { Ok(x) } else { Err(NUM) }
}
/// Excel rounding: 1.005 is stored as 1.00499… and counts as 1.005.
fn red(x: f64) -> f64 {
    (x * (1. + 4. * f64::EPSILON)).round()
}
fn round(x: f64, d: f64, mode: i8) -> f64 {
    let k = 10f64.powi(d.trunc().abs().min(300.) as i32);
    let g = |x: f64| match mode {
        0 => red(x),
        1 => (x * (1. - 4. * f64::EPSILON)).abs().ceil() * x.signum(),
        _ => (x * (1. + 4. * f64::EPSILON)).trunc(),
    };
    let r = if d < 0. { g(x / k) * k } else { g(x * k) / k };
    if r.is_finite() { r } else { x }
}

/// Condition of CONTAR.SI and company.
struct Criterion {
    op: &'static str,
    val: Value,
    pattern: Vec<char>,
}
impl Criterion {
    /// Whether it looks for just one value.
    fn is_plain(&self) -> bool {
        matches!(self.op, "" | "=") && !self.pattern.iter().any(|c| matches!(c, '*' | '?' | '~'))
    }
    fn matches(&self, x: &Value) -> bool {
        let same = || match (&self.val, x) {
            // Without a value: «=» looks for empty cells and «<>» for those that hold something.
            (Empty, x) => *x == Empty || self.op == "" && *x == Txt(String::new()),
            (Txt(_), Txt(t)) => wildcard_match(&t.to_lowercase().chars().collect::<Vec<_>>(), &self.pattern),
            // A text shaped like a number also counts as that number.
            (Num(n), Txt(t)) => input::number(t, 0., false).is_some_and(|y| y.0 == *n),
            (v, x) => std::mem::discriminant(v) == std::mem::discriminant(x) && (v == x || compare(v, x) == Some(Ordering::Equal)),
        };
        match self.op {
            "" | "=" => same(),
            "<>" => !same(),
            op => {
                if std::mem::discriminant(x) != std::mem::discriminant(&self.val) {
                    return false;
                }
                compare(x, &self.val).is_some_and(|c| match op {
                    "<" => c == Ordering::Less,
                    ">" => c == Ordering::Greater,
                    "<=" => c != Ordering::Greater,
                    _ => c != Ordering::Less,
                })
            }
        }
    }
}

/// Wildcards `*`, `?` and `~`, with both texts in lower case.
pub(crate) fn wildcard_match(t: &[char], pattern: &[char]) -> bool {
    let (mut i, mut j) = (0, 0);
    let mut roundtrip: Option<(usize, usize)> = None;
    loop {
        let (c, step) = match pattern.get(j) {
            Some('~') if j + 1 < pattern.len() => (Some(pattern[j + 1]), 2),
            Some('*') => {
                roundtrip = Some((i, j + 1));
                j += 1;
                continue;
            }
            Some('?') if i < t.len() => {
                (i, j) = (i + 1, j + 1);
                continue;
            }
            c => (c.copied(), 1),
        };
        if c.is_none() && i == t.len() {
            return true;
        }
        if i < t.len() && c == Some(t[i]) {
            (i, j) = (i + 1, j + step);
            continue;
        }
        let Some((vi, vj)) = roundtrip.filter(|v| v.0 < t.len()) else { return false };
        roundtrip = Some((vi + 1, vj));
        (i, j) = (vi + 1, vj);
    }
}

/// Most cells of an array.
const MAX: u64 = 2_000_000;

impl<'a> Ctx<'a> {
    pub fn new(workbook: &'a Workbook, sheet: &'a Sheet, cell: (u32, u32), base: (u32, u32)) -> Ctx<'a> {
        Ctx { workbook, sheet, cell, base, count: Default::default(), pending_items: None, without_result: None, vars: Default::default(), is_array: Cell::new(false), functions: Default::default(), cache: None, own: None, lacking: None }
    }
    /// The same, giving up when it has spent `most`: for what is not the calculation of a cell.
    pub(crate) fn limited(workbook: &'a Workbook, sheet: &'a Sheet, cell: (u32, u32), most: u64) -> Ctx<'a> {
        let x = Ctx::new(workbook, sheet, cell, cell);
        x.count.most.set(most.min(MAX_CELLS - 1));
        x
    }
    fn locate(&self, r: &Corner) -> Option<(u32, u32)> {
        let m = |x: u32, fixed: bool, a: u32, b: u32, max: u32| {
            let y = if fixed { x as i64 } else { x as i64 + a as i64 - b as i64 };
            (0..max as i64).contains(&y).then_some(y as u32)
        };
        Some((m(r.2, r.3, self.cell.0, self.base.0, MAX_ROWS)?, m(r.0, r.1, self.cell.1, self.base.1, MAX_COLS)?))
    }
    /// Cells of another workbook: what is kept of them. If nobody has read them, it is not known.
    fn far_ref(&self, n: &str, r: &CellRef) -> Result<(&'a Sheet, Range), u8> {
        let books = &self.workbook.books;
        let far = crate::books::split(n).and_then(|(k, h)| Some((books.list.get(k).filter(|b| b.is_file)?, books.find(k, h))));
        let Some((_, Some(h))) = far else {
            if far.is_none_or(|(b, _)| b.sheets.is_empty()) {
                self.doubt();
            }
            return Err(REF);
        };
        let (a, b) = (self.locate(&r.a).ok_or(REF)?, self.locate(&r.b).ok_or(REF)?);
        let r = bbox(&(a.1, true, a.0, true), &(b.1, true, b.0, true));
        if h.unknown(r) {
            self.doubt();
        }
        Ok((&h.cells, r))
    }
    fn ref_after(&self, r: &CellRef) -> Result<(&'a Sheet, Range), u8> {
        let h = match &r.sheet {
            None => self.sheet,
            Some(n) if n.eq_ignore_ascii_case(&self.sheet.name) => self.sheet,
            Some(n) if n.starts_with('[') => return self.far_ref(n, r),
            Some(n) => {
                let Some(h) = self.workbook.sheet_index(n) else {
                    if r.sheets().is_some() {
                        // Only what goes through the values one by one takes several sheets.
                        self.doubt();
                    }
                    return Err(REF);
                };
                let h = &*self.workbook.sheets[h];
                if !h.loaded {
                    self.doubt();
                }
                h
            }
        };
        let (a, b) = (self.locate(&r.a).ok_or(REF)?, self.locate(&r.b).ok_or(REF)?);
        Ok((h, bbox(&(a.1, true, a.0, true), &(b.1, true, b.0, true))))
    }
    /// A function that nobody knows: unless it was misspelt here, it may be of another program.
    fn unknown_call(&self, n: &str) {
        let u = n.to_uppercase();
        if !(self.workbook.misspelt.has(&u) || self.count.only_names.get() && crate::catalog::by_en_name(&u).is_none()) {
            self.doubt();
        }
    }
    fn doubt(&self) {
        self.count.doubtful.set(true);
    }
    /// The value of the expression of a rule, a validation or a filter. A cell without a result shows
    /// its formula, which is not a text to compute with: then there is no value either.
    pub(crate) fn known(&self, e: &Expr) -> Value {
        let Some(lacking) = self.lacking else { return self.eval(e) };
        lacking.set(false);
        let v = self.eval(e);
        if lacking.get() { Error(VALUE) } else { v }
    }
    /// What the source of a list gives, if it can be trusted.
    pub(crate) fn listed(&self, e: &Expr) -> Option<Listed<'a>> {
        let r = match self.range(e) {
            Some(r) => r.ok().map(|(h, g)| Listed::Cells(h, g)),
            None => self.matrix(e).ok().map(|m| Listed::Values(m.v)),
        };
        r.filter(|_| !self.count.doubtful.get() && !self.count.endless.get())
    }
    fn reads(&self, h: &Sheet, g: &Range) {
        if let Some(x) = self.lacking.filter(|_| !h.no_value.is_empty()) {
            x.set(x.get() || h.lacks_result(g, &self.count.cells));
        }
    }
    /// Cells the expression refers to, if it is a reference.
    fn range(&self, e: &Expr) -> Option<Result<(&'a Sheet, Range), u8>> {
        let r = self.place(e);
        if let Some(Ok((h, g))) = &r {
            self.reads(h, g);
            if !self.can_read(h, g) {
                return Some(Err(VALUE));
            }
        }
        r
    }
    /// Where only a range will do. One that was removed says so, and anything else is not one.
    pub(crate) fn ranged(&self, e: &Expr) -> Result<(&'a Sheet, Range), u8> {
        self.range(e).unwrap_or(Err(if matches!(e, Expr::V(Error(REF))) { REF } else { VALUE }))
    }
    /// With little to spend, the cells of a range are counted before anything goes through them.
    fn can_read(&self, h: &Sheet, g: &Range) -> bool {
        let used = |a: u32, b: u32, n: u32| (b + 1).min(n).saturating_sub(a) as u64;
        !self.count.is_short() || self.spend(1 + used(g.f0, g.f1, h.used.0.saturating_add(1)) * used(g.c0, g.c1, h.used.1.saturating_add(1)))
    }
    /// Where a name leads; what finding it out has cost counts too if there is little to spend.
    fn through_name(&self, e: &Expr) -> Option<Result<(&'a Sheet, Range), u8>> {
        let x = self.abs();
        let r = x.range_of(e);
        if self.count.is_short() {
            self.spend(x.count.cells.get());
        }
        r
    }
    fn place(&self, e: &Expr) -> Option<Result<(&'a Sheet, Range), u8>> {
        match e {
            Expr::R(r) => Some(self.ref_after(r)),
            Expr::Name(n) => {
                if let Some(v) = self.variable(n) {
                    return match v {
                        more::Bound::Range(h, r) => Some(Ok((h, r))),
                        _ => None,
                    };
                }
                let i = self.workbook.sheets.iter().position(|h| h.name == self.sheet.name).unwrap_or(0);
                if let Some((h, r)) = self.workbook.table_ref(n, i, self.cell) {
                    return Some(Ok((if h == i { self.sheet } else { &self.workbook.sheets[h] }, r)));
                }
                if let Some(e) = self.workbook.table_ref_error(n) {
                    return Some(Err(e));
                }
                let d = self.workbook.name(n, i)?;
                let e = crate::parse::parse(&d.formula)?;
                if matches!(&e, Expr::R(r) if r.sheets().is_some()) {
                    self.doubt();
                    return Some(Err(REF));
                }
                // Of a table, or of another name: `abs` counts how deep they go.
                let r = (matches!(e, Expr::R(_) | Expr::Name(_)) || da_ref(&e)).then(|| self.through_name(&e)).flatten();
                if da_ref(&e) {
                    self.arrived(&r);
                }
                r
            }
            Expr::F(n, a) if n == "IF" || n == "CHOOSE" => self.depth(|| self.branch_range(n, a)).flatten(),
            Expr::F(n, a) if da_ref(e) => {
                let r = self.depth(|| self.f_ref(n, a)).unwrap_or(Some(Err(VALUE)));
                self.arrived(&r);
                r
            }
            _ => None,
        }
    }
    /// Where DESREF leads is only known now: it may not be computed yet, or have no result. As with any
    /// other reference, then this one has none either: such a cell keeps the letters of its formula.
    fn arrived(&self, r: &Option<Result<(&'a Sheet, Range), u8>>) {
        let Some(Ok((h, g))) = r else { return };
        let of = |m: Option<&crate::recalc::Maps>| {
            let m = m?;
            let i = self.workbook.sheets.iter().position(|x| std::ptr::eq(&**x, *h))?;
            m.any_found(i, g).map(|(f, c)| (i, f, c))
        };
        if let Some(p) = of(self.pending_items) {
            self.count.is_missing.set(Some(p));
            self.doubt();
        } else if of(self.without_result).is_some() || h.lacks_result(g, &self.count.cells) {
            self.doubt();
        }
    }
    /// For defined names: their references do not shift.
    fn abs(&self) -> Ctx<'a> {
        let mut c = Ctx::new(self.workbook, self.sheet, self.cell, self.cell);
        (c.pending_items, c.without_result, c.lacking) = (self.pending_items, self.without_result, self.lacking);
        c.count.depth.set(self.count.depth.get() + 1);
        c.count.here.set(self.count.here.get());
        if self.count.is_short() {
            c.count.most.set(self.count.most.get().saturating_sub(self.count.cells.get()));
        }
        c
    }
    fn range_of(&self, e: &Expr) -> Option<Result<(&'a Sheet, Range), u8>> {
        if self.count.depth.get() > 16 {
            return None;
        }
        self.range(e)
    }
    /// Avoids endless recursion of names that call each other.
    fn depth<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        let p = self.count.depth.get();
        if p > 200 {
            self.doubt();
            return None;
        }
        if self.count.is_short() && !self.spend(1) {
            return None;
        }
        self.count.depth.set(p + 1);
        let r = f();
        self.count.depth.set(p);
        Some(r)
    }
    fn f_ref(&self, n: &str, a: &[Expr]) -> Option<Result<(&'a Sheet, Range), u8>> {
        let num = |i: usize, d: f64| match a.get(i) {
            None => Ok(d),
            Some(e) => self.number(&self.eval(e)).map(f64::trunc),
        };
        macro_rules! ok {
            ($e:expr) => {
                match $e {
                    Ok(x) => x,
                    Err(e) => return Some(Err(e)),
                }
            };
        }
        if matches!(n, "INDEX" | "OFFSET") && a.first().is_some_and(|e| self.on_several(e)) {
            return Some(Err(REF));
        }
        if n == "INDIRECT" {
            let t = self.eval(&a[0]);
            if let Error(e) = t {
                return Some(Err(e));
            }
            if a.len() > 1 && !ok!(truth(&self.eval(&a[1]))) {
                return Some(self.r1c1(&t.txt()));
            }
            return match crate::parse::parse(&t.txt()) {
                Some(e @ (Expr::R(_) | Expr::Name(_))) => Some(self.through_name(&e).unwrap_or(Err(REF))),
                _ => Some(Err(REF)),
            };
        }
        if n == ":" || n == " " {
            return self.joined(n, a);
        }
        // Of several areas, INDEX takes the one it is told.
        let first = match &a[0] {
            Expr::F(o, l) if o == "," && n == "INDEX" => match l.get(ok!(num(3, 1.)) as usize - 1) {
                Some(e) => e,
                None => return Some(Err(REF)),
            },
            e => e,
        };
        let one_area = std::ptr::eq(first, &a[0]);
        if n != "INDEX" && matches!(first, Expr::V(Error(REF))) {
            return Some(Err(REF));
        }
        let (h, g) = ok!(self.range(first)?);
        if n == "ANCHORARRAY" {
            // `A1#`: the cells of the array that starts there.
            return Some(h.arrays.at(g.f0, g.c0).filter(|_| g.is_single()).map(|x| (h, x.range)).ok_or(REF));
        }
        let (rows, cols) = (g.f1 - g.f0 + 1, g.c1 - g.c0 + 1);
        if n == "INDEX" {
            let (mut f, mut c) = (ok!(num(1, 0.)), ok!(num(2, 0.)));
            if rows == 1 && a.len() == 2 {
                (f, c) = (0., f);
            }
            if one_area && a.len() > 3 && ok!(num(3, 1.)) != 1. || f < 0. || c < 0. || f > rows as f64 || c > cols as f64 {
                return Some(Err(REF));
            }
            let (f, c) = (f as u32, c as u32);
            let (f0, f1) = if f == 0 { (g.f0, g.f1) } else { (g.f0 + f - 1, g.f0 + f - 1) };
            let (c0, c1) = if c == 0 { (g.c0, g.c1) } else { (g.c0 + c - 1, g.c0 + c - 1) };
            return Some(Ok((h, Range { f0, c0, f1, c1 })));
        }
        let empty = |i: usize| matches!(a.get(i), None | Some(Expr::V(Empty)));
        let (df, dc) = (ok!(num(1, 0.)), ok!(num(2, 0.)));
        let al = if empty(3) { rows as f64 } else { ok!(num(3, 0.)) };
        let an = if empty(4) { cols as f64 } else { ok!(num(4, 0.)) };
        if al == 0. || an == 0. {
            return Some(Err(REF));
        }
        let side = |begin: u32, d: f64, t: f64, max: u32| {
            let p = begin as f64 + d;
            let (x, y) = if t > 0. { (p, p + t - 1.) } else { (p + t + 1., p) };
            (x >= 0. && y < max as f64).then_some((x as u32, y as u32))
        };
        let (Some(f), Some(c)) = (side(g.f0, df, al, MAX_ROWS), side(g.c0, dc, an, MAX_COLS)) else { return Some(Err(REF)) };
        Some(Ok((h, Range { f0: f.0, c0: c.0, f1: f.1, c1: c.1 })))
    }
    /// The cells of each sheet of `Jan:Dec!A1`, or of a name that says so. `None` if it is not
    /// one of those; nothing inside if some sheet is missing or there are too many.
    fn several_sheets(&self, e: &Expr) -> Option<Option<Vec<(&'a Sheet, Range)>>> {
        let of = |x: &Ctx<'a>, r: &CellRef| {
            let (a, b) = r.sheets()?;
            Some(x.workbook.sheets_between(a, b).and_then(|v| {
                let (a, b) = (x.locate(&r.a)?, x.locate(&r.b)?);
                let r = bbox(&(a.1, true, a.0, true), &(b.1, true, b.0, true));
                let v: Vec<(&'a Sheet, Range)> = x.workbook.sheets[v].iter().map(|h| (&**h, r)).collect();
                v.iter().all(|(h, r)| self.can_read(h, r)).then_some(v)
            }))
        };
        match e {
            Expr::R(r) => of(self, r),
            Expr::Name(n) if self.variable(n).is_none() => {
                let i = self.workbook.sheets.iter().position(|h| h.name == self.sheet.name).unwrap_or(0);
                let d = self.workbook.name(n, i).filter(|d| d.formula.rsplit_once('!').is_some_and(|x| x.0.contains(':')))?;
                match crate::parse::parse(&d.formula)? {
                    Expr::R(r) => of(&self.abs(), &r),
                    _ => None,
                }
            }
            _ => None,
        }
    }
    /// The table of an argument, or that of each sheet with `Jan:Dec!A1:B9`: for what puts tables together.
    fn tables(&self, e: &Expr) -> Result<Vec<Mat>, u8> {
        let Some(places) = self.several_sheets(e) else { return Ok(vec![self.matrix(e)?]) };
        let Some(places) = places else {
            self.doubt();
            return Err(REF);
        };
        let cells = |r: &Range| (r.f1 - r.f0 + 1).min(MAX_ROWS - 1) as u64 * (r.c1 - r.c0 + 1) as u64;
        if places.iter().map(|x| cells(&x.1)).sum::<u64>() > MAX {
            self.doubt();
            return Err(VALUE);
        }
        places
            .into_iter()
            .map(|(h, r)| {
                self.reads(h, &r);
                if !h.loaded {
                    self.doubt();
                }
                self.range_values(h, r)
            })
            .collect()
    }
    /// Whether it is, or computes with, the cells of several sheets that are there.
    fn on_several(&self, e: &Expr) -> bool {
        match e {
            Expr::R(_) | Expr::Name(_) => matches!(self.several_sheets(e), Some(Some(_))),
            Expr::Neg(a) | Expr::Pct(a) => self.on_several(a),
            Expr::Bin(_, a, b) => self.on_several(a) || self.on_several(b),
            _ => false,
        }
    }
    /// Values of the arguments, and whether they are written in the formula itself.
    fn values(&self, a: &[Expr]) -> Vec<(Value, bool)> {
        let mut v = vec![];
        for e in a {
            if let Some(places) = self.several_sheets(e) {
                let Some(places) = places else {
                    self.doubt();
                    return v;
                };
                for (h, r) in places {
                    self.reads(h, &r);
                    if !h.loaded {
                        self.doubt();
                    }
                    if !self.spend(1) {
                        return v;
                    }
                    for (_, c) in h.in_range(r) {
                        if !self.spend(1) {
                            return v;
                        }
                        v.push((value(self.workbook, h, c), false));
                    }
                }
                continue;
            }
            match self.range(e) {
                None => match e {
                    Expr::F(n, l) if n == "," => v.append(&mut self.values(l)),
                    Expr::Name(n) if self.variable(n).is_none() => match self.named_values(n) {
                        Some(Ok(m)) if m.v.len() > 1 => v.extend(m.v.into_iter().map(|x| (x, false))),
                        Some(Ok(m)) => v.extend(m.v.into_iter().map(|x| (x, true))),
                        Some(Err(x)) => v.push((Error(x), true)),
                        None => v.push((self.eval(e), true)),
                    },
                    Expr::Matrix(m) => v.extend(m.iter().flatten().map(|x| (x.clone(), false))),
                    _ if self.returns_array(e) => match self.matrix(e) {
                        Ok(m) => v.extend(m.v.into_iter().map(|x| (x, false))),
                        Err(x) => v.push((Error(x), true)),
                    },
                    _ => v.push((self.eval(e), true)),
                },
                Some(Err(x)) => v.push((Error(x), true)),
                Some(Ok((h, r))) => {
                    for (_, c) in h.in_range(r) {
                        if !self.spend(1) {
                            return v;
                        }
                        v.push((value(self.workbook, h, c), false));
                    }
                }
            }
        }
        v
    }
    fn spend(&self, n: u64) -> bool {
        let c = &self.count;
        c.cells.set(c.cells.get() + n);
        if c.cells.get() > c.most.get() {
            self.doubt();
        }
        !c.doubtful.get()
    }
    fn number(&self, v: &Value) -> Result<f64, u8> {
        match v {
            Error(e) => Err(*e),
            Txt(t) => self.from_text(t).ok_or(VALUE),
            v => v.num().ok_or(VALUE),
        }
    }
    /// «1,5» or «3/4/2024» are numbers in Spanish.
    fn from_text(&self, t: &str) -> Option<f64> {
        if let Some((v, _)) = input::number(t, today(self.workbook.f1904), self.workbook.f1904) {
            return Some(v);
        }
        // With a decimal point it depends on the language of whoever wrote it.
        if number(t).is_some() && !self.count.here.get() {
            self.doubt();
        }
        None
    }
    /// A text with a date or a time: a plain number is neither.
    fn moment(&self, t: &str) -> Option<f64> {
        let v = self.from_text(t)?;
        let f1904 = self.workbook.f1904;
        input::number(t, today(f1904), f1904).filter(|x| !matches!(x.1, input::Class::Number | input::Class::Percent(_) | input::Class::Currency(..) | input::Class::Thousands(_))).map(|_| v)
    }
    fn text(&self, t: String) -> Value {
        if t.len() > MAX_TEXT && t.chars().count() > MAX_TEXT {
            return Error(VALUE);
        }
        self.spend(t.len() as u64 / 16);
        Txt(t)
    }
    /// Numbers of a list of arguments; the first error wins.
    fn nums(&self, a: &[Expr]) -> Result<Vec<f64>, u8> {
        let mut r = vec![];
        for (x, direct) in self.values(a) {
            match x {
                Error(e) => return Err(e),
                Num(n) => r.push(n),
                _ if direct => r.push(self.number(&x)?),
                _ => {}
            }
        }
        Ok(r)
    }
    /// The same for the functions where a text in a cell is an error too.
    fn strict_nums(&self, a: &[Expr]) -> Result<Vec<f64>, u8> {
        if self.values(a).iter().any(|(x, _)| matches!(x, Txt(t) if !t.is_empty() && self.from_text(t).is_none())) {
            return Err(VALUE);
        }
        self.nums(a)
    }
    /// Result, or nothing if it cannot be trusted.
    pub fn compute(&self, e: &Expr) -> Option<Value> {
        let v = self.compute_any(e);
        if self.count.endless.get() { Some(Error(NUM)) } else { v }
    }
    /// It gives several values, or has to be worked out as if it did.
    pub(crate) fn gives_array(&self, e: &Expr) -> bool {
        self.returns_array(e)
    }
    fn compute_any(&self, e: &Expr) -> Option<Value> {
        let v = if self.is_array.get() && self.returns_array(e) { self.matrix(e).map_or_else(Error, |m| m.value_at(0, 0)) } else { self.eval(e) };
        (!self.count.doubtful.get()).then_some(v)
    }
    /// Values of an array formula of `rows`×`cols` cells, row by row: a single row or
    /// column is repeated and what is missing is #N/A, as in Excel. Nothing if it cannot be
    /// trusted.
    pub fn compute_array(&self, e: &Expr, rows: usize, cols: usize) -> Option<Vec<Value>> {
        let m = if self.returns_array(e) { self.matrix(e) } else { Ok(Mat { f: 1, c: 1, v: vec![self.eval(e)] }) };
        let m = m.unwrap_or_else(|x| Mat { f: 1, c: 1, v: vec![Error(x)] });
        if self.count.doubtful.get() {
            return None;
        }
        Some((0..rows).flat_map(|f| (0..cols).map(move |c| (f, c))).map(|(f, c)| m.value_at(f, c)).collect())
    }
    pub fn eval(&self, e: &Expr) -> Value {
        match e {
            Expr::V(v) => v.clone(),
            Expr::Neg(a) => self.number(&self.eval(a)).map_or_else(Error, |x| Num(-x)),
            Expr::Pct(a) => self.number(&self.eval(a)).map_or_else(Error, |x| Num(x / 100.)),
            Expr::Bin(o, a, b) => self.binary_op(o, &self.eval(a), &self.eval(b)),
            Expr::Matrix(m) => m[0][0].clone(),
            Expr::F(n, a) if !da_ref(e) => self.depth(|| self.function(n, a)).unwrap_or(Error(VALUE)),
            Expr::F(n, a) if n == "INDEX" && !a.is_empty() && !self.is_reference(&a[0]) => match self.depth(|| self.array_index(a)) {
                Some(Ok(m)) if m.v.len() == 1 => m.v[0].clone(),
                Some(Err(x)) => Error(x),
                _ => {
                    self.doubt();
                    Error(SPILL)
                }
            },
            _ => match self.range(e) {
                Some(Ok((h, r))) if r.f0 == r.f1 && r.c0 == r.c1 => cell_value(self.workbook, h, r.f0, r.c0),
                Some(Ok((h, r))) if !self.is_array.get() => self.crossing(h, r),
                Some(Ok(_)) => {
                    self.doubt();
                    Error(VALUE)
                }
                Some(Err(e)) => Error(e),
                None => self.name(e),
            },
        }
    }
    /// All the values of a defined name that is not a reference: a list, or what is computed with a range.
    fn named_values(&self, n: &str) -> Option<Result<Mat, u8>> {
        if self.variable(n).is_some() {
            return None;
        }
        let i = self.workbook.sheets.iter().position(|h| h.name == self.sheet.name).unwrap_or(0);
        let e = crate::parse::parse(&self.workbook.name(n, i)?.formula)?;
        let x = self.abs();
        if matches!(e, Expr::V(_)) || x.count.depth.get() >= 16 {
            return None;
        }
        let m = x.matrix(&e);
        if x.count.doubtful.get() {
            self.doubt();
        }
        self.spend(x.count.cells.get());
        Some(m)
    }
    /// Defined name that is not a reference.
    fn name(&self, e: &Expr) -> Value {
        let Expr::Name(n) = e else {
            self.doubt();
            return Error(VALUE);
        };
        match self.variable(n) {
            Some(more::Bound::Value(v)) => return v,
            Some(more::Bound::Mat(m)) if m.v.len() == 1 => return m.v[0].clone(),
            Some(more::Bound::Omitted) => return Empty,
            Some(more::Bound::Fun(_)) => return Error(CALC),
            Some(_) => {
                self.doubt();
                return Error(VALUE);
            }
            None => {}
        }
        let i = self.workbook.sheets.iter().position(|h| h.name == self.sheet.name).unwrap_or(0);
        if n.contains('[') {
            self.doubt();
        }
        let Some(d) = self.workbook.name(n, i) else { return Error(NAME) };
        let x = self.abs();
        match compile(&d.formula).filter(|_| x.count.depth.get() < 16) {
            Some(e) => {
                let v = x.eval(&e);
                if x.count.doubtful.get() {
                    self.doubt();
                }
                self.spend(x.count.cells.get());
                v
            }
            None => {
                self.doubt();
                Error(VALUE)
            }
        }
    }
    fn binary_op(&self, o: &str, a: &Value, b: &Value) -> Value {
        if let (Error(e), _) | (_, Error(e)) = (a, b) {
            return Error(*e);
        }
        if o == "&" {
            return self.text(a.txt() + &b.txt());
        }
        if matches!(o, "+" | "-" | "*" | "/" | "^") {
            let (x, y) = match (self.number(a), self.number(b)) {
                (Ok(x), Ok(y)) => (x, y),
                (Err(e), _) | (_, Err(e)) => return Error(e),
            };
            if o == "/" && y == 0. {
                return Error(DIV0);
            }
            let r = match o {
                "+" | "-" => {
                    let r = if o == "+" { x + y } else { x - y };
                    // Like Excel, a remainder that is only rounding noise is zero.
                    if r.abs() < x.abs().max(y.abs()) * 1e-15 { 0. } else { r }
                }
                "*" => x * y,
                "/" => x / y,
                _ if x == 0. && y == 0. => return Error(NUM),
                _ if x == 0. && y < 0. => return Error(DIV0),
                _ => x.powf(y),
            };
            return if r.is_finite() { Num(r) } else { Error(NUM) };
        }
        match compare(a, b) {
            None => Error(VALUE),
            Some(c) => Log(match o {
                "=" => c == Ordering::Equal,
                "<>" => c != Ordering::Equal,
                "<" => c == Ordering::Less,
                ">" => c == Ordering::Greater,
                "<=" => c != Ordering::Greater,
                _ => c != Ordering::Less,
            }),
        }
    }
    /// Values of the cells of a range.
    fn range_values(&self, h: &Sheet, mut r: Range) -> Result<Mat, u8> {
        // Whole columns: going as far as there is data anywhere is enough.
        if r.f1 - r.f0 == MAX_ROWS - 1 {
            r.f1 = match self.own {
                None => self.workbook.sheets.iter().map(|h| h.used.0).max().unwrap_or(1).max(self.sheet.used.0).max(h.used.0).max(1) - 1,
                Some(own) => self.rows_with_data(h, r, own),
            };
        }
        let (f, c) = ((r.f1 - r.f0 + 1) as usize, (r.c1 - r.c0 + 1) as usize);
        if (f * c) as u64 > MAX || !self.spend((f * c) as u64) {
            self.doubt();
            return Err(VALUE);
        }
        let mut v = vec![Empty; f * c];
        for (y, x) in h.in_range(r) {
            v[(y - r.f0) as usize * c + (x.col as u32 - r.c0) as usize] = value(self.workbook, h, x);
        }
        Ok(Mat { f, c, v })
    }
    /// Value of an expression with ranges, element by element.
    fn matrix(&self, e: &Expr) -> Result<Mat, u8> {
        let before = self.is_array.replace(true);
        let r = self.elements(e);
        self.is_array.set(before);
        r
    }
    fn elements(&self, e: &Expr) -> Result<Mat, u8> {
        if let Expr::F(n, a) = e {
            if let Some(r) = self.lifted(e, n, a) {
                return r;
            }
        }
        if let Expr::Name(n) = e {
            match self.variable(n) {
                Some(more::Bound::Mat(m)) => {
                    self.spend(m.v.len() as u64);
                    return Ok(std::rc::Rc::unwrap_or_clone(m));
                }
                Some(more::Bound::Value(v)) => return Ok(Mat { f: 1, c: 1, v: vec![v] }),
                Some(more::Bound::Fun(_)) => return Err(CALC),
                _ => {}
            }
        }
        if let Some(r) = self.range(e) {
            let (h, r) = r?;
            return self.range_values(h, r);
        }
        if let Some(m) = if let Expr::Name(n) = e { self.named_values(n) } else { None } {
            return m;
        }
        let apply = |v: &[Mat], g: &dyn Fn(&[Value]) -> Value| {
            let (f, c) = (v.iter().map(|m| m.f).max().unwrap_or(1), v.iter().map(|m| m.c).max().unwrap_or(1));
            if (f * c) as u64 > MAX || !self.spend((f * c) as u64) {
                self.doubt();
                return Err(VALUE);
            }
            let mut r = Vec::with_capacity(f * c);
            for y in 0..f {
                for x in 0..c {
                    r.push(g(&v.iter().map(|m| m.value_at(y, x)).collect::<Vec<_>>()));
                }
            }
            Ok(Mat { f, c, v: r })
        };
        let num = |v: &Value, k: f64| self.number(v).map_or_else(Error, |x| Num(x * k));
        self.depth(|| match e {
            Expr::Matrix(m) => Ok(Mat { f: m.len(), c: m[0].len(), v: m.iter().flatten().cloned().collect() }),
            Expr::Neg(a) => apply(&[self.matrix(a)?], &|v| num(&v[0], -1.)),
            Expr::Pct(a) => apply(&[self.matrix(a)?], &|v| num(&v[0], 0.01)),
            Expr::Bin(o, a, b) => apply(&[self.matrix(a)?, self.matrix(b)?], &|v| self.binary_op(o, &v[0], &v[1])),
            Expr::F(n, a) if more::is_array(n) || n == "LET" => self.extra_array(n, a),
            Expr::F(n, a) if n == "INDEX" && !a.is_empty() && !self.is_reference(&a[0]) => self.array_index(a),
            Expr::F(n, a) if crate::parse::signature(n).is_some_and(|f| f.2 == 'e') && !a.is_empty() && !lift::is_lazy(n) => {
                let m = a.iter().map(|e| self.matrix(e)).collect::<Result<Vec<_>, _>>()?;
                apply(&m, &|v| self.scale_cmd(n, v))
            }
            // Its error is one more value, as that of any other function: what goes with it keeps its size.
            Expr::F(n, _) if self.is_call(n) => Ok(self.cells_of(self.bound(e)).unwrap_or_else(|x| Mat { f: 1, c: 1, v: vec![Error(x)] })),
            e => Ok(Mat { f: 1, c: 1, v: vec![self.eval(e)] }),
        })
        .unwrap_or(Err(VALUE))
    }
    fn criterion(&self, v: &Value) -> Result<Criterion, u8> {
        let (op, val) = match v {
            Error(e) => return Err(*e),
            Empty => ("=", Num(0.)),
            Txt(t) => {
                let op = ["<=", ">=", "<>", "<", ">", "="].into_iter().find(|o| t.starts_with(o)).unwrap_or("");
                let r = &t[op.len()..];
                let val = match r.to_lowercase().as_str() {
                    "" => Empty,
                    "true" | "verdadero" => Log(true),
                    "false" | "falso" => Log(false),
                    l if l.eq_ignore_ascii_case(crate::logical(true)) => Log(true),
                    l if l.eq_ignore_ascii_case(crate::logical(false)) => Log(false),
                    l => match crate::error_index(l) {
                        Some(i) => Error(i as u8),
                        None => self.from_text(r).map_or(Txt(r.into()), Num),
                    },
                };
                (op, val)
            }
            v => ("=", v.clone()),
        };
        let pattern: Vec<char> = if let Txt(t) = &val { t.to_lowercase().chars().collect() } else { vec![] };
        // `">"&A1` with A1 empty compares with the empty text: no number is above or below it.
        let val = if val == Empty && !matches!(op, "" | "=" | "<>") { Txt(String::new()) } else { val };
        Ok(Criterion { op, val, pattern })
    }
    /// Positions (row, column) inside the first range that meet all the criteria.
    fn matching(&self, even_pages: &[Expr]) -> Result<Vec<(u32, u32)>, u8> {
        let mut shape = None;
        let mut pairs = vec![];
        for p in even_pages.chunks(2) {
            let [r, c] = p else { return Err(VALUE) };
            let (h, g) = self.ranged(r)?;
            let c = self.criterion(&self.eval(c))?;
            let t = (g.f1 - g.f0, g.c1 - g.c0);
            if *shape.get_or_insert(t) != t {
                return Err(VALUE);
            }
            pairs.push((h, g, c, t));
        }
        // Those that an index gives for one of the criteria are the only ones to look at.
        let mut remaining: Option<Vec<(u32, u32)>> = None;
        if let Some((i, v)) = pairs.iter().enumerate().find_map(|(i, (h, g, c, _))| Some((i, self.candidates(h, *g, c)?))) {
            remaining = Some(v);
            // Texts and logical values are exactly those; among the numbers there may be others.
            if !matches!(pairs[i].2.val, Num(_)) {
                pairs.remove(i);
            }
        }
        for (h, g, c, t) in pairs {
            let empty = c.matches(&Empty);
            remaining = Some(match remaining {
                // Only cells with something are visited, unless the criterion accepts empty ones.
                None if !empty => {
                    let mut v = vec![];
                    for (f, x) in h.in_range(g) {
                        if !self.spend(1) {
                            return Err(VALUE);
                        }
                        if c.matches(&value(self.workbook, h, x)) {
                            v.push((f - g.f0, x.col as u32 - g.c0));
                        }
                    }
                    v
                }
                q => {
                    let q = match q {
                        Some(q) => q,
                        None => {
                            // Beyond what is used in any sheet there is nothing to add up.
                            let cap = self.workbook.sheets.iter().map(|h| h.used.0).max().unwrap_or(0).max(self.sheet.used.0);
                            let n = (t.0 + 1).min(if t.0 == MAX_ROWS - 1 { cap } else { u32::MAX });
                            if !self.spend(n as u64 * (t.1 + 1) as u64) {
                                return Err(VALUE);
                            }
                            (0..n).flat_map(|f| (0..=t.1).map(move |c| (f, c))).collect()
                        }
                    };
                    self.spend(q.len() as u64);
                    q.into_iter().filter(|(f, x)| c.matches(&cell_value(self.workbook, h, g.f0 + f, g.c0 + x))).collect()
                }
            });
        }
        Ok(remaining.unwrap_or_default())
    }
    /// SUMAR.SI and family: `n` is SUM, AVERAGE, MAX, MIN or COUNT.
    fn conditional(&self, n: &str, what: Option<&Expr>, even_pages: &[Expr]) -> R {
        if n == "COUNT" {
            // Counting empty cells in a whole column does not need to walk through it.
            if let [r, c] = even_pages {
                let (h, g) = self.ranged(r)?;
                let c = self.criterion(&self.eval(c))?;
                if let Some(x) = self.fast_conditional("COUNT", None, r, &c) {
                    return x;
                }
                if let Some(n) = self.count_ordered(h, g, &c) {
                    return Ok(Num(n as f64));
                }
                if let Some(cache) = self.cache.filter(|_| !c.matches(&Empty)) {
                    return Ok(Num(self.conditional_total(cache, (h, g), &c, (h, g))?.filled as f64));
                }
                let (mut on, mut views) = (0u64, 0u64);
                for (_, x) in h.in_range(g) {
                    if !self.spend(1) {
                        return Err(VALUE);
                    }
                    views += 1;
                    on += c.matches(&value(self.workbook, h, x)) as u64;
                }
                let total = (g.f1 - g.f0 + 1) as u64 * (g.c1 - g.c0 + 1) as u64;
                return Ok(Num((on + if c.matches(&Empty) { total - views } else { 0 }) as f64));
            }
            return Ok(Num(self.matching(even_pages)?.len() as f64));
        }
        if let [r, c] = even_pages {
            let c = self.criterion(&self.eval(c))?;
            if let Some(x) = self.fast_conditional(n, what, r, &c) {
                return x;
            }
            if let Some(cache) = self.cache.filter(|_| !c.matches(&Empty)) {
                let place = self.ranged(r)?;
                let t = self.conditional_total(cache, place, &c, self.ranged(what.unwrap_or(r))?)?;
                return t.error.map_or_else(|| t.result(n), Err);
            }
        }
        let (h, g) = self.ranged(what.unwrap_or(&even_pages[0]))?;
        let mut v = vec![];
        for (f, c) in self.matching(even_pages)? {
            match cell_value(self.workbook, h, g.f0.saturating_add(f), g.c0.saturating_add(c)) {
                Num(x) => v.push(x),
                Error(e) => return Err(e),
                _ => {}
            }
        }
        self.aggregate(n, &v)
    }
    /// SUM and company of any arguments.
    fn plain_total(&self, n: &str, a: &[Expr]) -> R {
        Ok(Num(match n {
            "COUNT" => self.values(a).iter().filter(|(x, d)| matches!(x, Num(_)) || *d && *x != Empty && !x.is_error() && self.number(x).is_ok()).count() as f64,
            "COUNTA" => self.values(a).iter().filter(|x| x.0 != Empty).count() as f64,
            _ => return self.aggregate(n, &self.nums(a)?),
        }))
    }
    fn aggregate(&self, n: &str, v: &[f64]) -> R {
        let k = v.len() as f64;
        let sum = || sum(v);
        let r = match n {
            "SUM" => sum(),
            "COUNT" => k,
            "MAX" => v.iter().copied().reduce(f64::max).unwrap_or(0.),
            "MIN" => v.iter().copied().reduce(f64::min).unwrap_or(0.),
            "PRODUCT" => if v.is_empty() { 0. } else { v.iter().product() },
            "SUMSQ" => v.iter().map(|x| x * x).sum(),
            "AVERAGE" if v.is_empty() => return Err(DIV0),
            "AVERAGE" => sum() / k,
            "MEDIAN" | "MODE" if v.is_empty() => return Err(if n == "MODE" { ND } else { NUM }),
            "MEDIAN" => {
                let mut v = v.to_vec();
                v.sort_by(f64::total_cmp);
                percentile(&v, 0.5)
            }
            "MODE" => {
                let mut m: std::collections::HashMap<u64, usize> = Default::default();
                v.iter().for_each(|x| *m.entry(x.to_bits()).or_default() += 1);
                let max = m.values().copied().max().unwrap_or(0);
                if max < 2 {
                    return Err(ND);
                }
                v.iter().copied().find(|x| m[&x.to_bits()] == max).unwrap_or(0.)
            }
            _ => {
                let population = n.ends_with('P');
                let d = if population { k } else { k - 1. };
                if d < 1. {
                    return Err(DIV0);
                }
                let m = sum() / k;
                let s = v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / d;
                if n.starts_with("STDEV") { s.sqrt() } else { s }
            }
        };
        if r.is_finite() { Ok(Num(r)) } else { Err(NUM) }
    }
    /// Where `x` is in the list. `mode`: 0 exact, 1 the largest not above, -1 the smallest not below.
    fn lookup(&self, x: &Value, v: &[Value], mode: i32, wildcards: bool) -> Result<usize, u8> {
        if let Error(e) = x {
            return Err(*e);
        }
        self.spend(v.len() as u64);
        let x = if *x == Empty { &Num(0.) } else { x };
        let same = |y: &Value| std::mem::discriminant(x) == std::mem::discriminant(y);
        if mode == 0 {
            if let (Txt(t), true) = (x, wildcards) {
                if t.contains(['*', '?', '~']) {
                    let p: Vec<char> = t.to_lowercase().chars().collect();
                    return v.iter().position(|y| matches!(y, Txt(u) if wildcard_match(&u.to_lowercase().chars().collect::<Vec<_>>(), &p))).ok_or(ND);
                }
            }
            return v.iter().position(|y| same(y) && compare(x, y) == Some(Ordering::Equal)).ok_or(ND);
        }
        let want = if mode > 0 { Ordering::Less } else { Ordering::Greater };
        let mut best = None;
        for (i, y) in v.iter().enumerate().filter(|(_, y)| same(y)) {
            match compare(y, x) {
                Some(o) if o == want => best = Some(i),
                Some(Ordering::Equal) if mode > 0 => best = Some(i),
                Some(Ordering::Equal) => {
                    best = Some(i);
                    break;
                }
                _ => break,
            }
        }
        best.ok_or(ND)
    }
    /// Row or column of a range as a list, trimmed to what is used.
    fn list(&self, h: &Sheet, r: Range) -> Result<Vec<Value>, u8> {
        let vertical = r.c0 == r.c1;
        if !vertical && r.f0 != r.f1 {
            return Err(ND);
        }
        let n = if vertical { r.f1 - r.f0 + 1 } else { r.c1 - r.c0 + 1 };
        let cap = if vertical { h.used.0.saturating_sub(r.f0) } else { h.used.1.saturating_sub(r.c0) };
        let mut v = vec![Empty; n.min(cap) as usize];
        self.spend(v.len() as u64);
        for (f, c) in h.in_range(r) {
            let i = if vertical { f - r.f0 } else { c.col as u32 - r.c0 } as usize;
            if i < v.len() {
                v[i] = value(self.workbook, h, c);
            }
        }
        Ok(v)
    }
    fn search(&self, n: &str, a: &[Expr]) -> R {
        let opt = |i: usize, d: Value| a.get(i).map_or(d, |e| self.eval(e));
        let x = self.eval(&a[0]);
        if let Error(e) = x {
            return Err(e);
        }
        let t = self.table(&a[1])?;
        // The side it searches along, when it is a single row or column.
        let line = |t: &refs::Table<'a>| if t.cols() == 1 || t.rows() == 1 { self.table_line(t, t.cols() == 1, 0) } else { Err(ND) };
        match n {
            "VLOOKUP" | "HLOOKUP" => {
                let k = self.number(&self.eval(&a[2]))?.trunc();
                let approx = truth(&opt(3, Log(true)))?;
                let v = n == "VLOOKUP";
                if k < 1. {
                    return Err(VALUE);
                }
                if k > if v { t.cols() } else { t.rows() } as f64 {
                    return Err(REF);
                }
                let i = self.lookup_in(&x, &*self.table_line(&t, v, 0)?, approx as i32, true, false)? as u32;
                let k = k as u32 - 1;
                Ok(if v { self.table_cell(&t, i, k) } else { self.table_cell(&t, k, i) })
            }
            "MATCH" => {
                let m = self.number(&opt(2, Num(1.)))?;
                Ok(Num(self.lookup_in(&x, &*line(&t)?, if m > 0. { 1 } else if m < 0. { -1 } else { 0 }, true, false)? as f64 + 1.))
            }
            "LOOKUP" => {
                // With a table, it searches along the long side and returns the last one.
                let down = t.cols() <= t.rows();
                if a.len() > 2 && t.cols() > 1 && t.rows() > 1 {
                    return Err(ND);
                }
                let i = self.lookup_in(&x, &*self.table_line(&t, down, 0)?, 1, false, false)? as u32;
                if a.len() > 2 {
                    let r = self.table(&a[2])?;
                    return Ok(if r.cols() == 1 { self.table_cell(&r, i, 0) } else { self.table_cell(&r, 0, i) });
                }
                Ok(if down { self.table_cell(&t, i, t.cols() - 1) } else { self.table_cell(&t, t.rows() - 1, i) })
            }
            _ => {
                let is_xlookup = n == "XLOOKUP";
                let mode = self.number(&opt(if is_xlookup { 4 } else { 2 }, Num(0.)))? as i32;
                let order = self.number(&opt(if is_xlookup { 5 } else { 3 }, Num(1.)))? as i32;
                let l = line(&t)?;
                let found = match mode {
                    0 | 2 => self.lookup_in(&x, &l, 0, mode == 2, order < 0),
                    m => {
                        let mut v = l.v.clone();
                        if order < 0 {
                            v.reverse();
                        }
                        // It does not need to be sorted: the closest one is chosen.
                        let side = if m < 0 { Ordering::Less } else { Ordering::Greater };
                        let mut best: Option<usize> = None;
                        for (i, y) in v.iter().enumerate() {
                            if std::mem::discriminant(&x) != std::mem::discriminant(y) {
                                continue;
                            }
                            let c = compare(y, &x);
                            if c == Some(Ordering::Equal) {
                                best = Some(i);
                                break;
                            }
                            if c == Some(side) && best.is_none_or(|j| compare(y, &v[j]) == Some(side.reverse())) {
                                best = Some(i);
                            }
                        }
                        best.ok_or(ND).map(|i| if order < 0 { v.len() - 1 - i } else { i })
                    }
                };
                let i = match found {
                    Ok(i) => i,
                    Err(ND) if is_xlookup && a.len() > 3 && !matches!(a[3], Expr::V(Empty)) => return Ok(self.eval(&a[3])),
                    Err(e) => return Err(e),
                } as u32;
                if !is_xlookup {
                    return Ok(Num(i as f64 + 1.));
                }
                let r = self.table(&a[2])?;
                let vertical = t.cols() == 1;
                if if vertical { r.rows() != t.rows() } else { r.cols() != t.cols() } {
                    return Err(VALUE);
                }
                // Returning several cells at once needs to spill.
                if if vertical { r.cols() } else { r.rows() } != 1 {
                    self.doubt();
                    return Err(VALUE);
                }
                Ok(if vertical { self.table_cell(&r, i, 0) } else { self.table_cell(&r, 0, i) })
            }
        }
    }
    fn function(&self, n: &str, a: &[Expr]) -> Value {
        // These want one table: with several sheets they are an error in Excel and in LibreOffice too.
        if matches!(n, "SUMPRODUCT" | "MATCH" | "XMATCH" | "VLOOKUP" | "HLOOKUP" | "LOOKUP" | "XLOOKUP" | "COUNTIF" | "COUNTIFS" | "SUMIF" | "SUMIFS" | "AVERAGEIF" | "AVERAGEIFS" | "MMULT") && a.iter().any(|e| self.on_several(e)) {
            return Error(VALUE);
        }
        match self.special(n, a) {
            Some(r) => r.unwrap_or_else(Error).finite(),
            None => self.scale_cmd(n, &a.iter().map(|e| self.eval(e)).collect::<Vec<_>>()),
        }
    }
    /// Functions with ranges, or that do not always evaluate all their arguments.
    fn special(&self, n: &str, a: &[Expr]) -> Option<R> {
        let v = |i: usize| a.get(i).map_or(Empty, |e| self.eval(e));
        let num = |i: usize| self.number(&v(i));
        let cond = |x: Value| truth(&x);
        let full = |x: Value| if x == Empty { Num(0.) } else { x };
        let size = |e: &Expr, rows: bool| {
            let Some(r) = self.range(e) else {
                let m = self.unfailed(e)?;
                return Ok::<_, u8>(Num(if rows { m.f } else { m.c } as f64));
            };
            let (_, r) = r?;
            Ok::<_, u8>(Num(if rows { r.f1 - r.f0 } else { r.c1 - r.c0 } as f64 + 1.))
        };
        let r = (|| -> R {
            Ok(match n {
                "AND" | "OR" | "XOR" => {
                    let mut x = vec![];
                    for (y, direct) in self.values(a) {
                        match y {
                            Empty => {}
                            Txt(_) if !direct => {}
                            y => x.push(cond(y)?),
                        }
                    }
                    if x.is_empty() {
                        return Err(VALUE);
                    }
                    Log(match n {
                        "AND" => x.iter().all(|y| *y),
                        "OR" => x.iter().any(|y| *y),
                        _ => x.iter().filter(|y| **y).count() % 2 == 1,
                    })
                }
                "IF" => {
                    if cond(v(0))? {
                        full(v(1))
                    } else if a.len() > 2 {
                        full(v(2))
                    } else {
                        Log(false)
                    }
                }
                "IFS" => {
                    for p in a.chunks(2) {
                        if p.len() == 2 && cond(self.eval(&p[0]))? {
                            return Ok(full(self.eval(&p[1])));
                        }
                    }
                    return Err(ND);
                }
                "SWITCH" => {
                    let x = v(0);
                    if let Error(e) = x {
                        return Err(e);
                    }
                    let mut i = 1;
                    while i + 1 < a.len() {
                        if compare(&x, &v(i)) == Some(Ordering::Equal) {
                            return Ok(full(v(i + 1)));
                        }
                        i += 2;
                    }
                    if i < a.len() { full(v(i)) } else { return Err(ND) }
                }
                "IFERROR" => match v(0) {
                    Error(_) => full(v(1)),
                    x => full(x),
                },
                "IFNA" => match v(0) {
                    Error(ND) => full(v(1)),
                    x => full(x),
                },
                "CHOOSE" => {
                    let i = num(0)?.trunc();
                    if i < 1. || i >= a.len() as f64 {
                        return Err(VALUE);
                    }
                    full(v(i as usize))
                }
                "ROW" | "COLUMN" => {
                    let p = match a.first() {
                        None => self.cell,
                        Some(e) => {
                            let r = self.ranged(e)?.1;
                            (r.f0, r.c0)
                        }
                    };
                    Num(if n == "ROW" { p.0 } else { p.1 } as f64 + 1.)
                }
                "ROWS" => size(&a[0], true)?,
                "COLUMNS" => size(&a[0], false)?,
                "ISFORMULA" => {
                    let (h, r) = self.ranged(&a[0])?;
                    Log(h.cell(r.f0, r.c0).is_some_and(|c| c.formula))
                }
                "SUM" | "AVERAGE" | "MAX" | "MIN" | "COUNT" | "COUNTA" if self.cache.is_some() && a.len() == 1 => {
                    let place = self.one_range(a);
                    let counts = n.starts_with("COUNT");
                    return match (self.cache, place) {
                        (Some(c), Some(Ok((h, g)))) => {
                            let t = self.total(c, h, g, totals::Which::All)?;
                            t.error.filter(|_| !counts).map_or_else(|| t.result(n), Err)
                        }
                        // An error counts as something, but not as a number.
                        (_, Some(Err(_))) if counts => Ok(Num((n == "COUNTA") as u8 as f64)),
                        (_, Some(Err(e))) => Err(e),
                        _ => self.plain_total(n, a),
                    };
                }
                "SUM" | "MAX" | "MIN" | "AVERAGE" | "COUNT" | "COUNTA" => return self.plain_total(n, a),
                "COUNTBLANK" => {
                    let (h, r) = self.ranged(&a[0])?;
                    let filled = h.in_range(r).filter(|(_, c)| value(self.workbook, h, c) != Empty && value(self.workbook, h, c) != Txt(String::new())).count();
                    Num((r.f1 - r.f0 + 1) as f64 * (r.c1 - r.c0 + 1) as f64 - filled as f64)
                }
                "PRODUCT" | "SUMSQ" | "MEDIAN" => return self.of_numbers(n, a),
                "MODE" | "MODE.SNGL" => return self.of_numbers("MODE", a),
                "STDEV" | "STDEV.S" | "STDEV.P" | "STDEVP" | "VAR" | "VAR.S" | "VAR.P" | "VARP" => return self.of_numbers(n, a),
                "GCD" | "LCM" => {
                    let v = self.strict_nums(a)?;
                    if v.iter().any(|x| !(0. ..9e15).contains(x)) {
                        return Err(NUM);
                    }
                    let gcd = |mut a: f64, mut b: f64| {
                        while b > 0. {
                            (a, b) = (b, a % b);
                        }
                        a
                    };
                    let r = v.into_iter().map(f64::trunc).reduce(|a, b| if n == "GCD" { gcd(a, b) } else if a * b == 0. { 0. } else { a / gcd(a, b) * b });
                    Num(r.unwrap_or(0.))
                }
                "LARGE" | "SMALL" | "PERCENTILE" | "PERCENTILE.INC" | "QUARTILE" | "QUARTILE.INC" => {
                    let x = self.listed_numbers(&a[..1])?;
                    let k = num(1)?;
                    if x.list.is_empty() {
                        return Err(NUM);
                    }
                    let x = x.sorted();
                    if n.starts_with(['P', 'Q']) {
                        let p = if n.starts_with('Q') { k.trunc() / 4. } else { k };
                        if !(0. ..=1.).contains(&p) {
                            return Err(NUM);
                        }
                        return Ok(Num(percentile(x, p)));
                    }
                    let k = k.ceil();
                    if k < 1. || k > x.len() as f64 {
                        return Err(NUM);
                    }
                    Num(if n == "SMALL" { x[k as usize - 1] } else { x[x.len() - k as usize] })
                }
                "RANK" | "RANK.EQ" => {
                    let (x, l) = (num(0)?, self.listed_numbers(&a[1..2])?);
                    let asc = a.len() > 2 && num(2)? != 0.;
                    let [below, equal, above] = l.around(x);
                    if equal == 0 {
                        return Err(ND);
                    }
                    Num(if asc { below } else { above } as f64 + 1.)
                }
                "CORREL" | "SLOPE" | "INTERCEPT" | "FORECAST" => {
                    let k = (n == "FORECAST") as usize;
                    let (p, q) = (self.unfailed(&a[k])?, self.unfailed(&a[k + 1])?);
                    if p.v.len() != q.v.len() {
                        return Err(ND);
                    }
                    let mut v = vec![];
                    for para in p.v.iter().zip(&q.v) {
                        match para {
                            (Error(e), _) | (_, Error(e)) => return Err(*e),
                            (Num(y), Num(x)) => v.push((*x, *y)),
                            _ => {}
                        }
                    }
                    let k = v.len() as f64;
                    let (mx, my) = (v.iter().map(|p| p.0).sum::<f64>() / k, v.iter().map(|p| p.1).sum::<f64>() / k);
                    let s = |f: &dyn Fn(&(f64, f64)) -> f64| v.iter().map(f).sum::<f64>();
                    let (xy, xx, yy) = (s(&|p| (p.0 - mx) * (p.1 - my)), s(&|p| (p.0 - mx).powi(2)), s(&|p| (p.1 - my).powi(2)));
                    if v.len() < 2 || xx == 0. || n == "CORREL" && yy == 0. {
                        return Err(DIV0);
                    }
                    Num(match n {
                        "CORREL" => xy / (xx * yy).sqrt(),
                        "SLOPE" => xy / xx,
                        "INTERCEPT" => my - xy / xx * mx,
                        _ => my + xy / xx * (num(0)? - mx),
                    })
                }
                "COUNTIF" | "COUNTIFS" => return self.conditional("COUNT", None, a),
                "SUMIF" => return self.conditional("SUM", a.get(2), &a[..2]),
                "AVERAGEIF" => return self.conditional("AVERAGE", a.get(2), &a[..2]),
                "SUMIFS" | "AVERAGEIFS" | "MAXIFS" | "MINIFS" => {
                    if a.len() % 2 == 0 {
                        return Err(VALUE);
                    }
                    let t = |e: &Expr| self.ranged(e).map(|r| (r.1.f1 - r.1.f0, r.1.c1 - r.1.c0));
                    if t(&a[0])? != t(&a[1])? {
                        return Err(VALUE);
                    }
                    return self.conditional(&n[..n.len() - 3], Some(&a[0]), &a[1..]);
                }
                "SUMPRODUCT" => {
                    let m = a.iter().map(|e| self.matrix(e)).collect::<Result<Vec<_>, _>>()?;
                    if m.iter().any(|x| (x.f, x.c) != (m[0].f, m[0].c)) {
                        return Err(VALUE);
                    }
                    let mut s = vec![];
                    for i in 0..m[0].v.len() {
                        let mut p = 1.;
                        for x in &m {
                            match &x.v[i] {
                                Error(e) => return Err(*e),
                                Num(y) => p *= y,
                                _ => p = 0.,
                            }
                        }
                        s.push(p);
                    }
                    Num(sum(&s))
                }
                "SUBTOTAL" => {
                    let k = num(0)? as i64;
                    let (k, every) = if k > 100 { (k - 100, true) } else { (k, false) };
                    let f = ["AVERAGE", "COUNT", "COUNTA", "MAX", "MIN", "PRODUCT", "STDEV.S", "STDEV.P", "SUM", "VAR.S", "VAR.P"];
                    let f = *usize::try_from(k).ok().and_then(|k| k.checked_sub(1)).and_then(|k| f.get(k)).ok_or(VALUE)?;
                    if let (Some(c), [Expr::R(_)], "SUM" | "AVERAGE" | "MAX" | "MIN" | "COUNT" | "COUNTA") = (self.cache, &a[1..], f) {
                        if let Some(Ok((h, g))) = self.one_range(&a[1..]) {
                            let t = self.total(c, h, g, totals::Which::Subtotal { hidden: every })?;
                            return t.error.filter(|_| !f.starts_with("COUNT")).map_or_else(|| t.result(f), Err);
                        }
                    }
                    let (mut v, mut n) = (vec![], 0);
                    for e in &a[1..] {
                        let (h, r) = self.ranged(e)?;
                        for (y, c) in h.in_range(r) {
                            if !self.spend(1) {
                                return Err(VALUE);
                            }
                            // Neither the other subtotals nor the rows hidden by a filter.
                            if h.height.size(y) == 0. && (every || h.filtered(y)) || c.formula && h.formula(y, c.col as u32).is_some_and(|t| t.to_ascii_uppercase().contains("SUBTOTAL(")) {
                                continue;
                            }
                            match value(self.workbook, h, c) {
                                Num(x) => {
                                    v.push(x);
                                    n += 1;
                                }
                                Error(e) if !f.starts_with("COUNT") => return Err(e),
                                Empty => {}
                                _ => n += 1,
                            }
                        }
                    }
                    if f == "COUNTA" {
                        return Ok(Num(n as f64));
                    }
                    return self.aggregate(f, &v);
                }
                "VLOOKUP" | "HLOOKUP" | "MATCH" | "LOOKUP" | "XLOOKUP" | "XMATCH" => return self.search(n, a),
                "CONCAT" | "TEXTJOIN" => {
                    let together = n == "TEXTJOIN";
                    // Several separators take turns.
                    let (seps, omits) = if together { (self.matrix(&a[0])?.v, cond(v(1))?) } else { (vec![Empty], false) };
                    if let Some(Error(e)) = seps.iter().find(|x| x.is_error()) {
                        return Err(*e);
                    }
                    let mut p = vec![];
                    for e in &a[if together { 2 } else { 0 }..] {
                        for x in self.matrix(e)?.v {
                            match x {
                                Error(e) => return Err(e),
                                x => {
                                    let t = x.txt();
                                    if !(omits && t.is_empty()) {
                                        p.push(t);
                                    }
                                }
                            }
                        }
                    }
                    if let [sep] = &seps[..] {
                        return Ok(self.text(p.join(&sep.txt())));
                    }
                    let mut t = String::new();
                    for (i, x) in p.iter().enumerate() {
                        if i > 0 {
                            t += &seps[(i - 1) % seps.len()].txt();
                        }
                        t += x;
                        if t.len() > 4 * MAX_TEXT {
                            return Err(VALUE);
                        }
                    }
                    self.text(t)
                }
                "NETWORKDAYS" | "WORKDAY" => {
                    let (begin, b) = (num(0)?.floor(), num(1)?.trunc());
                    let holidays: std::collections::HashSet<i64> = if a.len() > 2 { self.nums(&a[2..])?.iter().map(|x| x.floor() as i64).collect() } else { Default::default() };
                    let workday = |d: i64| !matches!(date(d, self.workbook.f1904).3, 0 | 6) && !holidays.contains(&d);
                    let begin = begin as i64;
                    if !(0..2_958_466).contains(&begin) {
                        return Err(NUM);
                    }
                    if n == "NETWORKDAYS" {
                        if !(0. ..2_958_466.).contains(&b) {
                            return Err(NUM);
                        }
                        let end = b as i64;
                        let (x, y, s) = if end >= begin { (begin, end, 1.) } else { (end, begin, -1.) };
                        return Ok(Num((x..=y).filter(|d| workday(*d)).count() as f64 * s));
                    }
                    let (mut d, mut remaining) = (begin, b.abs());
                    while remaining > 0. {
                        d += b.signum() as i64;
                        if !(0..2_958_466).contains(&d) {
                            return Err(NUM);
                        }
                        remaining -= workday(d) as u8 as f64;
                    }
                    Num(d as f64)
                }
                "NPV" => {
                    let r = num(0)?;
                    if r == -1. {
                        return Err(DIV0);
                    }
                    Num(self.nums(&a[1..])?.iter().enumerate().map(|(i, x)| x / (1. + r).powi(i as i32 + 1)).sum())
                }
                "IRR" => {
                    let v = self.nums(&a[..1])?;
                    if !v.iter().any(|x| *x > 0.) || !v.iter().any(|x| *x < 0.) {
                        return Err(NUM);
                    }
                    let f = |r: f64| v.iter().enumerate().map(|(i, x)| x / (1. + r).powi(i as i32)).sum::<f64>();
                    Num(root(&f, if a.len() > 1 { num(1)? } else { 0.1 })?)
                }
                _ => return self.extra_special(n, a),
            })
        })();
        (r != Err(u8::MAX)).then_some(r)
    }
    /// Functions of single values.
    fn scale_cmd(&self, n: &str, v: &[Value]) -> Value {
        self.scalar_r(n, v).unwrap_or_else(Error).finite()
    }
    fn scalar_r(&self, n: &str, v: &[Value]) -> R {
        let x0 = v.first().cloned().unwrap_or(Empty);
        match n {
            "ISBLANK" => return Ok(Log(x0 == Empty)),
            "ISNUMBER" => return Ok(Log(matches!(x0, Num(_)))),
            "ISTEXT" => return Ok(Log(matches!(x0, Txt(_)))),
            "ISNONTEXT" => return Ok(Log(!matches!(x0, Txt(_)))),
            "ISLOGICAL" => return Ok(Log(matches!(x0, Log(_)))),
            "ISERROR" => return Ok(Log(x0.is_error())),
            "ISERR" => return Ok(Log(x0.is_error() && x0 != Error(ND))),
            "ISNA" => return Ok(Log(x0 == Error(ND))),
            "ERROR.TYPE" => {
                return match x0 {
                    Error(e) if e < 7 => Ok(Num(e as f64 + 1.)),
                    _ => Err(ND),
                }
            }
            _ => {}
        }
        // An error in any argument is the result.
        if let Some(Error(e)) = v.iter().find(|x| x.is_error()) {
            return Err(*e);
        }
        let num = |i: usize| self.number(v.get(i).unwrap_or(&Empty));
        // Omitted or empty: the default value.
        let opt = |i: usize, d: f64| if v.len() > i { num(i) } else { Ok(d) };
        let txt = |i: usize| v.get(i).map(Value::txt).unwrap_or_default();
        let f1904 = self.workbook.f1904;
        let o = |x: f64| if x.is_finite() { Ok(Num(x)) } else { Err(NUM) };
        let day = |i: usize| num(i).and_then(|x| if (0. ..2_958_466.).contains(&x) { Ok(x.floor() as i64) } else { Err(NUM) });
        let add_months = |d: i64, m: f64, last: bool| {
            let (y, mm, dd, _) = calendar(d, f1904);
            // More than those is no date, and it could not be added.
            let k = y * 12 + mm as i64 - 1 + m.clamp(-1e6, 1e6) as i64;
            let (y, mm) = (k.div_euclid(12), k.rem_euclid(12) as u32 + 1);
            if dd == 0 && !last {
                return series(y, mm, 1, f1904).map(|s| s - 1.).ok_or(NUM);
            }
            (0..4).find_map(|r| series(y, mm, (if last { 31u32 } else { dd }).saturating_sub(r), f1904)).ok_or(NUM)
        };
        match n {
            "TRUE" => Ok(Log(true)),
            "FALSE" => Ok(Log(false)),
            "NA" => Err(ND),
            "NOT" => match &x0 {
                x => Ok(Log(!truth(x)?)),
            },
            "N" => Ok(match x0 {
                Txt(_) => Num(0.),
                x => Num(x.num().unwrap_or(0.)),
            }),
            "T" => Ok(if let Txt(_) = x0 { x0 } else { Txt(String::new()) }),
            "MOD" => {
                let (x, y) = (num(0)?, num(1)?);
                if y == 0. { Err(DIV0) } else { o(x - y * (x / y).floor()) }
            }
            "QUOTIENT" => {
                let (x, y) = (num(0)?, num(1)?);
                if y == 0. { Err(DIV0) } else { o((x / y).trunc()) }
            }
            "ISEVEN" => Ok(Log(num(0)?.trunc() % 2. == 0.)),
            "ISODD" => Ok(Log(num(0)?.trunc() % 2. != 0.)),
            "LEN" => Ok(Num(txt(0).encode_utf16().count() as f64)),
            "UPPER" => Ok(self.text(txt(0).to_uppercase())),
            "LOWER" => Ok(self.text(txt(0).to_lowercase())),
            "PROPER" => {
                let mut s = String::new();
                let mut inside = false;
                for c in txt(0).chars() {
                    if inside { s.extend(c.to_lowercase()) } else { s.extend(c.to_uppercase()) }
                    inside = c.is_alphabetic();
                }
                Ok(self.text(s))
            }
            "TRIM" => Ok(self.text(txt(0).split(' ').filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" "))),
            "CLEAN" => Ok(Txt(txt(0).chars().filter(|c| *c as u32 >= 32).collect())),
            "EXACT" => Ok(Log(txt(0) == txt(1))),
            "LEFT" | "RIGHT" => {
                let t: Vec<char> = txt(0).chars().collect();
                let k = opt(1, 1.)?;
                if k < 0. {
                    return Err(VALUE);
                }
                let k = (k as usize).min(t.len());
                Ok(Txt(if n == "LEFT" { t[..k].iter().collect() } else { t[t.len() - k..].iter().collect() }))
            }
            "MID" => {
                let (i, k) = (num(1)?, num(2)?);
                if i < 1. || k < 0. {
                    return Err(VALUE);
                }
                Ok(Txt(txt(0).chars().skip(i as usize - 1).take(k as usize).collect()))
            }
            "REPLACE" => {
                let t: Vec<char> = txt(0).chars().collect();
                let (i, k) = (num(1)?, num(2)?);
                if i < 1. || k < 0. {
                    return Err(VALUE);
                }
                let i = (i as usize - 1).min(t.len());
                let j = i.saturating_add(k as usize).min(t.len());
                Ok(self.text(t[..i].iter().collect::<String>() + &txt(3) + &t[j..].iter().collect::<String>()))
            }
            "SUBSTITUTE" => {
                let (t, a, b) = (txt(0), txt(1), txt(2));
                if a.is_empty() {
                    return Ok(Txt(t));
                }
                if t.matches(&a).count().saturating_mul(b.len()) > 4 * MAX_TEXT {
                    return Err(VALUE);
                }
                if v.len() < 4 {
                    return Ok(self.text(t.replace(&a, &b)));
                }
                let k = num(3)?;
                if k < 1. {
                    return Err(VALUE);
                }
                let i = t.match_indices(&a).nth(k as usize - 1).map(|x| x.0);
                Ok(self.text(i.map_or(t.clone(), |i| format!("{}{b}{}", &t[..i], &t[i + a.len()..]))))
            }
            "CONCATENATE" => Ok(self.text(v.iter().map(Value::txt).collect())),
            "REPT" => {
                let (t, k) = (txt(0), num(1)?);
                if k < 0. || k * t.len() as f64 > 4. * MAX_TEXT as f64 {
                    return Err(VALUE);
                }
                Ok(self.text(t.repeat(k as usize)))
            }
            "CHAR" => match num(0)? as i64 {
                x @ 1..=255 => Ok(Txt(crate::csv::decode_byte(x as u8).to_string())),
                _ => Err(VALUE),
            },
            "CODE" => txt(0).chars().next().map(|c| Num(crate::csv::encode_char(c).unwrap_or(63) as f64)).ok_or(VALUE),
            "SEARCH" | "FIND" => {
                let (mut x, mut y) = (txt(0), txt(1));
                if n == "SEARCH" {
                    x = x.to_lowercase();
                    y = y.to_lowercase();
                }
                let from = opt(2, 1.)?;
                let y: Vec<char> = y.chars().collect();
                if from < 1. || from as usize > y.len() + 1 {
                    return Err(VALUE);
                }
                let d = from as usize - 1;
                let x: Vec<char> = x.chars().collect();
                if n == "SEARCH" && x.iter().any(|c| matches!(c, '*' | '?' | '~')) {
                    let mut p = x.clone();
                    p.push('*');
                    if y.len() > 2000 {
                        self.doubt();
                    }
                    return (d..=y.len()).find(|i| wildcard_match(&y[*i..], &p)).map(|i| Num(i as f64 + 1.)).ok_or(VALUE);
                }
                if x.is_empty() {
                    return Ok(Num(from.trunc()));
                }
                y[d..].windows(x.len()).position(|w| *w == x[..]).map(|i| Num((d + i + 1) as f64)).ok_or(VALUE)
            }
            "VALUE" => match &x0 {
                Txt(t) => self.from_text(t).map(Num).ok_or(VALUE),
                Log(_) => Err(VALUE),
                x => Ok(Num(x.num().unwrap_or(0.))),
            },
            "TEXT" => {
                if txt(1).is_empty() {
                    return Ok(Txt(String::new()));
                }
                let x = match &x0 {
                    Txt(t) => match self.from_text(t) {
                        Some(x) => x,
                        None => return Ok(x0),
                    },
                    x => x.num().unwrap_or(0.),
                };
                let f = ooxml::format::Format::parse(&ooxml::format_local::from_local(&txt(1), ooxml::regional::current()));
                if f.unknown {
                    self.doubt();
                }
                Ok(self.text(f.number(x, f1904).text.replace('\u{2007}', " ")))
            }
            "FIXED" => {
                let (x, d) = (num(0)?, opt(1, 2.)?.trunc());
                if d > 100. {
                    return Err(VALUE);
                }
                let thousands = !v.get(2).map_or(Ok(false), truth)?;
                let dec = "0".repeat(d.max(0.) as usize);
                let f = format!("{}{}{dec}", if thousands { "#,##0" } else { "0" }, if d > 0. { "." } else { "" });
                Ok(Txt(ooxml::format::format_value(round(x, d, 0), &f, f1904).text))
            }
            "ADDRESS" => {
                let kind = if matches!(v.get(2), Some(Empty)) { 1. } else { opt(2, 1.)? };
                let (f, c, t) = (num(0)?.trunc(), num(1)?.trunc(), kind as i64);
                if !(1. ..=MAX_ROWS as f64).contains(&f) || !(1. ..=MAX_COLS as f64).contains(&c) {
                    return Err(VALUE);
                }
                let a1 = v.get(3).is_none_or(|x| *x == Empty) || truth(&v[3])?;
                let (a, b) = match t {
                    1 => ("$", "$"),
                    2 => ("", "$"),
                    3 => ("$", ""),
                    4 => ("", ""),
                    _ => return Err(VALUE),
                };
                let h = if v.len() > 4 { crate::functions::quote_sheet(&txt(4)) + "!" } else { String::new() };
                if !a1 {
                    let part = |axis: char, fixed: &str, k: f64| if fixed.is_empty() { format!("{axis}[{k}]") } else { format!("{axis}{k}") };
                    return Ok(Txt(format!("{h}{}{}", part('R', b, f), part('C', a, c))));
                }
                Ok(Txt(format!("{h}{a}{}{b}{f}", crate::letters(c as u32 - 1))))
            }
            "HYPERLINK" => Ok(v.get(1).cloned().unwrap_or(x0)),
            "ABS" => o(num(0)?.abs()),
            "SIGN" => {
                let x = num(0)?;
                o(if x == 0. { 0. } else { x.signum() })
            }
            "INT" => o(num(0)?.floor()),
            "TRUNC" => o(round(num(0)?, opt(1, 0.)?, -1)),
            "ROUND" => o(round(num(0)?, num(1)?, 0)),
            "ROUNDUP" => o(round(num(0)?, num(1)?, 1)),
            "ROUNDDOWN" => o(round(num(0)?, num(1)?, -1)),
            "MROUND" => {
                let (x, m) = (num(0)?, num(1)?);
                if m == 0. {
                    return o(0.);
                }
                if x * m < 0. { Err(NUM) } else { o(red(x / m) * m) }
            }
            "CEILING" | "FLOOR" | "CEILING.MATH" | "FLOOR.MATH" => {
                let x = num(0)?;
                // CEILING.MATH(x;;1) leaves the step out; a zero one is another thing.
                let m = if v.len() < 2 || n.ends_with("MATH") && v[1] == Empty { 1. } else { num(1)? };
                if m == 0. {
                    return if n == "FLOOR" && x != 0. { Err(DIV0) } else { o(0.) };
                }
                if !n.ends_with("MATH") && x > 0. && m < 0. {
                    return Err(NUM);
                }
                let k = x / m.abs();
                let k = if (k - k.round()).abs() < 1e-12 * k.abs().max(1.) { k.round() } else { k };
                let rise = n.starts_with('C') != (x < 0. && (m < 0. && !n.ends_with("MATH") || n.ends_with("MATH") && opt(2, 0.)? != 0.));
                o(if rise { k.ceil() } else { k.floor() } * m.abs())
            }
            "EVEN" | "ODD" => {
                let x = num(0)?;
                let a = x.abs().ceil();
                let para = n == "EVEN";
                let a = if (a % 2. == 0.) == para { a } else { a + 1. };
                o(if x < 0. { -a } else { a })
            }
            "SQRT" => o(num(0)?.sqrt()),
            "EXP" => o(num(0)?.exp()),
            "LN" | "LOG10" | "LOG" => {
                let (x, b) = (num(0)?, if n == "LOG" { opt(1, 10.)? } else { 10. });
                if x <= 0. || b <= 0. {
                    return Err(NUM);
                }
                if b == 1. {
                    return Err(DIV0);
                }
                o(if n == "LN" { x.ln() } else if b == 10. { x.log10() } else { x.ln() / b.ln() })
            }
            "POWER" => Ok(self.binary_op("^", &Num(num(0)?), &Num(num(1)?))),
            "PI" => Ok(Num(std::f64::consts::PI)),
            "SIN" => o(angle(num(0)?)?.sin()),
            "COS" => o(angle(num(0)?)?.cos()),
            "TAN" => o(angle(num(0)?)?.tan()),
            "ASIN" => o(num(0)?.asin()),
            "ACOS" => o(num(0)?.acos()),
            "ATAN" => o(num(0)?.atan()),
            "ATAN2" => {
                let (x, y) = (num(0)?, num(1)?);
                if x == 0. && y == 0. { Err(DIV0) } else { o(y.atan2(x)) }
            }
            "RADIANS" => o(num(0)?.to_radians()),
            "DEGREES" => o(num(0)?.to_degrees()),
            "FACT" => {
                let x = num(0)?.trunc();
                if !(0. ..=170.).contains(&x) { Err(NUM) } else { o((1..=x as u32).map(f64::from).product()) }
            }
            "COMBIN" => {
                let (x, k) = (num(0)?.trunc(), num(1)?.trunc());
                if k < 0. || x < k || x > 1e6 {
                    return Err(NUM);
                }
                let k = k.min(x - k);
                o((1..=k as u64).fold(1., |a, i| a * (x - k + i as f64) / i as f64).round())
            }
            "RAND" => Ok(Num(random())),
            "RANDBETWEEN" => {
                let (a, b) = (num(0)?.ceil(), num(1)?.floor());
                if a > b { Err(NUM) } else { o(a + (random() * (b - a + 1.)).floor()) }
            }
            "TODAY" => Ok(Num(today(f1904))),
            "NOW" => Ok(Num(now(f1904))),
            "DATE" => {
                let (y, m, d) = (num(0)?.trunc(), num(1)?.trunc(), num(2)?.trunc());
                let y = if (0. ..1900.).contains(&y) { y + 1900. } else { y };
                if !(1900. ..=9999.).contains(&y) || m.abs() > 1e6 || d.abs() > 1e7 {
                    return Err(NUM);
                }
                let k = y as i64 * 12 + m as i64 - 1;
                let s = series(k.div_euclid(12), k.rem_euclid(12) as u32 + 1, 1, f1904).ok_or(NUM)? + d - 1.;
                if (0. ..2_958_466.).contains(&s) { o(s) } else { Err(NUM) }
            }
            "DATEVALUE" => match &x0 {
                Txt(t) => self.moment(t).map(|x| Num(x.floor())).ok_or(VALUE),
                _ => Err(VALUE),
            },
            "TIMEVALUE" => match &x0 {
                Txt(t) => self.moment(t).map(|x| Num(x.fract())).ok_or(VALUE),
                _ => Err(VALUE),
            },
            "TIME" => {
                let (h, m, s) = (num(0)?.trunc(), num(1)?.trunc(), num(2)?.trunc());
                if [h, m, s].iter().any(|x| x.abs() > 32_767.) {
                    return Err(NUM);
                }
                let s = h * 3600. + m * 60. + s;
                if s < 0. { Err(NUM) } else { o((s / 86400.).fract()) }
            }
            "YEAR" => Ok(Num(calendar(day(0)?, f1904).0 as f64)),
            "MONTH" => Ok(Num(calendar(day(0)?, f1904).1 as f64)),
            "DAY" => Ok(Num(calendar(day(0)?, f1904).2 as f64)),
            "HOUR" | "MINUTE" | "SECOND" => {
                let x = num(0)?;
                if x < 0. {
                    return Err(NUM);
                }
                let s = (x.fract() * 86400.).round() as i64 % 86400;
                Ok(Num(match n {
                    "HOUR" => s / 3600,
                    "MINUTE" => s / 60 % 60,
                    _ => s % 60,
                } as f64))
            }
            "EDATE" => o(add_months(day(0)?, num(1)?, false)?),
            "EOMONTH" => o(add_months(day(0)?, num(1)?, true)?),
            "DAYS" => o(num(0)?.floor() - num(1)?.floor()),
            "DAYS360" | "YEARFRAC" => {
                let (mut a, mut b) = (day(0)?, day(1)?);
                let base = if n == "YEARFRAC" { opt(2, 0.)? as i64 } else if v.len() > 2 && truth(&v[2])? { 4 } else { 0 };
                if n == "YEARFRAC" && a > b {
                    (a, b) = (b, a);
                }
                let (p, q) = (date(a, f1904), date(b, f1904));
                let days = match base {
                    0 | 4 => {
                        let end_of_feb = |d: i64, x: &(i64, u32, u32, usize)| x.1 == 2 && date(d + 1, f1904).1 == 3;
                        let (mut d1, mut d2) = (p.2 as i64, q.2 as i64);
                        if base == 4 {
                            (d1, d2) = (d1.min(30), d2.min(30));
                        } else {
                            if n == "YEARFRAC" && end_of_feb(a, &p) && end_of_feb(b, &q) {
                                d2 = 30;
                            }
                            if d1 == 31 || end_of_feb(a, &p) {
                                d1 = 30;
                            }
                            if d2 == 31 && d1 >= 30 {
                                d2 = 30;
                            }
                            if d2 == 31 && n == "DAYS360" {
                                d2 = 31;
                            }
                        }
                        (q.0 - p.0) * 360 + (q.1 as i64 - p.1 as i64) * 30 + d2 - d1
                    }
                    1..=3 => b - a,
                    _ => return Err(NUM),
                } as f64;
                if n == "DAYS360" {
                    return Ok(Num(days));
                }
                let year = match base {
                    0 | 2 | 4 => 360.,
                    3 => 365.,
                    _ => {
                        // Average of the years involved.
                        let bis = |y: i64| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
                        if q.0 - p.0 > 1 || q.0 != p.0 && (q.1, q.2) > (p.1, p.2) {
                            (p.0..=q.0).map(|y| 365. + bis(y) as u8 as f64).sum::<f64>() / (q.0 - p.0 + 1) as f64
                        } else {
                            let f29 = (p.0..=q.0).any(|y| bis(y) && series(y, 2, 29, f1904).is_some_and(|s| (a..=b).contains(&(s as i64))));
                            365. + (p.0 == q.0 && bis(p.0) || f29) as u8 as f64
                        }
                    }
                };
                Ok(Num(days / year))
            }
            "DATEDIF" => {
                let (a, b) = (day(0)?, day(1)?);
                if a > b {
                    return Err(NUM);
                }
                let (p, q) = (date(a, f1904), date(b, f1904));
                let months = (q.0 - p.0) * 12 + q.1 as i64 - p.1 as i64 - (q.2 < p.2) as i64;
                Ok(Num(match txt(2).to_ascii_uppercase().as_str() {
                    "D" => (b - a) as f64,
                    "M" => months as f64,
                    "Y" => months.div_euclid(12) as f64,
                    "YM" => months.rem_euclid(12) as f64,
                    // Like LibreOffice: a day that does not exist moves to the next month.
                    "MD" if q.2 >= p.2 => (q.2 - p.2) as f64,
                    "MD" => {
                        let (y, m) = if q.1 == 1 { (q.0 - 1, 12) } else { (q.0, q.1 - 1) };
                        b as f64 - (series(y, m, 1, f1904).ok_or(NUM)? + p.2 as f64 - 1.)
                    }
                    "YD" => {
                        let y = if (q.1, q.2) >= (p.1, p.2) { q.0 } else { q.0 - 1 };
                        b as f64 - (series(y, p.1, 1, f1904).ok_or(NUM)? + p.2 as f64 - 1.)
                    }
                    _ => return Err(NUM),
                }))
            }
            "ISOWEEKNUM" | "WEEKNUM" => {
                let d = day(0)?;
                let kind = if n == "ISOWEEKNUM" { 21 } else { opt(1, 1.)? as i64 };
                // Days elapsed in the year of that date.
                let day_of_year = |d: i64| (1..=366).find(|k| date(d - k, f1904).0 != date(d, f1904).0).unwrap_or(1) - 1;
                match kind {
                    21 => {
                        let thursday = d - (date(d, f1904).3 as i64 + 6) % 7 + 3;
                        Ok(Num((day_of_year(thursday) / 7 + 1) as f64))
                    }
                    1 | 2 | 11..=17 => {
                        let begin = match kind {
                            1 => 0,
                            2 => 1,
                            t => (t - 10) % 7,
                        };
                        let k = day_of_year(d);
                        let s = (date(d - k, f1904).3 as i64 - begin).rem_euclid(7);
                        Ok(Num(((k + s) / 7 + 1) as f64))
                    }
                    _ => Err(NUM),
                }
            }
            "WEEKDAY" => {
                let s = date(day(0)?, f1904).3 as f64;
                Ok(Num(match opt(1, 1.)? as i64 {
                    1 => s + 1.,
                    2 => (s + 6.) % 7. + 1.,
                    3 => (s + 6.) % 7.,
                    // 11 is Monday = 1; 17, Sunday = 1.
                    t @ 11..=17 => (s - (t - 10) as f64).rem_euclid(7.) + 1.,
                    _ => return Err(NUM),
                }))
            }
            "EFFECT" | "NOMINAL" => {
                let (r, k) = (num(0)?, num(1)?.trunc());
                if r <= 0. || k < 1. {
                    return Err(NUM);
                }
                o(if n == "EFFECT" { (1. + r / k).powf(k) - 1. } else { ((1. + r).powf(1. / k) - 1.) * k })
            }
            "PMT" | "FV" | "PV" | "NPER" => {
                let (r, b, c) = (num(0)?, num(1)?, num(2)?);
                let (d, t) = (opt(3, 0.)?, if opt(4, 0.)? != 0. { 1. } else { 0. });
                o(match n {
                    "PMT" if b == 0. => return Err(NUM),
                    "PMT" => payment(r, b, c, d, t),
                    "FV" => future_value(r, b, c, d, t),
                    "PV" if r == 0. => -(d + c * b),
                    "PV" => {
                        let k = (1. + r).powf(b);
                        -(d + c * (1. + r * t) * (k - 1.) / r) / k
                    }
                    _ if r == 0. => if b == 0. { return Err(NUM) } else { -(c + d) / b },
                    _ => {
                        let z = b * (1. + r * t) / r;
                        let q = (z - d) / (c + z);
                        if q <= 0. {
                            return Err(NUM);
                        }
                        q.ln() / (1. + r).ln()
                    }
                })
            }
            "IPMT" | "PPMT" => {
                let (r, k, np, pv) = (num(0)?, num(1)?, num(2)?, num(3)?);
                let (fv, t) = (opt(4, 0.)?, if opt(5, 0.)? != 0. { 1. } else { 0. });
                if k < 1. || k > np {
                    return Err(NUM);
                }
                let c = payment(r, np, pv, fv, t);
                let i = if k == 1. && t == 1. { 0. } else { future_value(r, k - 1., c, pv, t) * r / if t == 1. { 1. + r } else { 1. } };
                o(if n == "IPMT" { i } else { c - i })
            }
            "RATE" => {
                let (np, c, pv) = (num(0)?, num(1)?, num(2)?);
                let (fv, t) = (opt(3, 0.)?, if opt(4, 0.)? != 0. { 1. } else { 0. });
                // futuro(r, np, c, pv) gives the balance with the opposite sign.
                o(root(&|r| future_value(r, np, c, pv, t) - fv, opt(5, 0.1)?)?)
            }
            _ => self.extra_scalar(n, v),
        }
    }
}

/// Compensated sum: 0.1 ten times gives 1.
fn sum(v: &[f64]) -> f64 {
    let (mut s, mut c) = (0f64, 0f64);
    for x in v {
        let t = s + x;
        c += if s.abs() >= x.abs() { (s - t) + x } else { (x - t) + s };
        s = t;
    }
    if c.is_finite() { s + c } else { s }
}
/// Of numbers in order.
fn percentile(v: &[f64], p: f64) -> f64 {
    let k = p * (v.len() - 1) as f64;
    let i = k.floor() as usize;
    v[i] + (v[(i + 1).min(v.len() - 1)] - v[i]) * k.fract()
}
fn payment(r: f64, n: f64, pv: f64, fv: f64, t: f64) -> f64 {
    if r == 0. {
        return -(pv + fv) / n;
    }
    let k = (1. + r).powf(n);
    -(pv * k + fv) * r / ((1. + r * t) * (k - 1.))
}
fn future_value(r: f64, n: f64, c: f64, pv: f64, t: f64) -> f64 {
    if r == 0. {
        return -(pv + c * n);
    }
    let k = (1. + r).powf(n);
    -(pv * k + c * (1. + r * t) * (k - 1.) / r)
}
/// Root by Newton and, if it escapes, by bisection.
fn root(f: &dyn Fn(f64) -> f64, x0: f64) -> Result<f64, u8> {
    let mut x = x0;
    for _ in 0..60 {
        let y = f(x);
        let d = (f(x + 1e-6) - f(x - 1e-6)) / 2e-6;
        let n = x - y / d;
        if !n.is_finite() || n <= -1. {
            break;
        }
        if (n - x).abs() < 1e-12 {
            return Ok(n);
        }
        x = n;
    }
    let mut a = -0.99;
    let mut fa = f(a);
    let mut b = a;
    while b < 100. {
        b += 0.05 * (1. + b.abs());
        let fb = f(b);
        if fa.is_finite() && fb.is_finite() && fa * fb <= 0. {
            for _ in 0..200 {
                let m = (a + b) / 2.;
                let fm = f(m);
                if fa * fm <= 0. { b = m } else { (a, fa) = (m, fm) }
            }
            return Ok((a + b) / 2.);
        }
        (a, fa) = (b, fb);
    }
    Err(NUM)
}
fn random() -> f64 {
    use std::hash::{BuildHasher, Hasher};
    let h = std::collections::hash_map::RandomState::new().build_hasher().finish();
    (h >> 11) as f64 / (1u64 << 53) as f64
}
/// Seconds of local time.
fn local() -> i64 {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    s + ooxml::local_utc_offset(s)
}
pub fn now(f1904: bool) -> f64 {
    local() as f64 / 86400. + if f1904 { 24107. } else { 25569. }
}
pub fn today(f1904: bool) -> f64 {
    now(f1904).floor()
}

#[cfg(test)]
#[path = "eval_tests.rs"]
mod tests;
