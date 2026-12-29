//! Autofilter: which values of each column are shown.
use crate::edit::Editor;
use crate::filter_dates::{self, DateGroup, Dynamic, Parts, Quick};
use crate::{Axis, Sheet, Workbook, Range, MAX_COLS, MAX_ROWS};
use ooxml::tree::{Tree, Elem, Child};
use ooxml::xml::Node;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub enum Criterion {
    /// Texts that are shown, in lower case. The empty one stands for blank cells.
    Values(BTreeSet<String>),
    /// One or two conditions (standard filter, Excel's custom filter); `y` joins them with AND.
    Conditions { y: bool, list: Vec<Condition> },
    /// The `n` largest or smallest values, or that percent of them.
    Top { top: bool, percent: bool, n: f64 },
    /// By the colour of the cell or of its letters; `None` is no background or the automatic
    /// colour. `dxf` is the format of `styles.xml` that says so.
    Color { background: bool, color: Option<ooxml::theme::Color>, dxf: usize },
    /// Dates that are shown, by years, months, days or times, and the texts of the other cells, as in
    /// `Values`.
    Dates { groups: BTreeSet<DateGroup>, texts: BTreeSet<String> },
    /// One that depends on today or on the average, and from where to where it went when applied.
    Dynamic { kind: Dynamic, limits: (Option<f64>, Option<f64>) },
    /// Of another kind (by icon…): it is respected, but not changed here.
    Other,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparison {
    Equals,
    NotEquals,
    LessThan,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}
const OPERATORS: [(Comparison, &str); 6] = [
    (Comparison::Equals, "equal"),
    (Comparison::NotEquals, "notEqual"),
    (Comparison::LessThan, "lessThan"),
    (Comparison::LessOrEqual, "lessThanOrEqual"),
    (Comparison::Greater, "greaterThan"),
    (Comparison::GreaterOrEqual, "greaterThanOrEqual"),
];
#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    pub op: Comparison,
    /// As the file has it: numbers with a point; in texts `*` and `?` are wildcards and `~`
    /// escapes them, so «begins with» is `abc*` and «contains» is `*abc*`.
    pub value: String,
}
impl Condition {
    pub fn matches(&self, text: &str, num: Option<f64>) -> bool {
        use std::cmp::Ordering::*;
        let v = self.value.trim();
        let order = match (num, v.parse::<f64>().ok().filter(|x| x.is_finite())) {
            (Some(n), Some(x)) => n.partial_cmp(&x),
            // Numbers and texts never compare as less or greater.
            (Some(_), None) | (None, Some(_)) if !matches!(self.op, Comparison::Equals | Comparison::NotEquals) => return false,
            _ if matches!(self.op, Comparison::Equals | Comparison::NotEquals) => {
                let t: Vec<char> = text.trim().to_lowercase().chars().collect();
                let p: Vec<char> = v.to_lowercase().chars().collect();
                let on = crate::eval::wildcard_match(&t, &p);
                return on == (self.op == Comparison::Equals);
            }
            _ => Some(text.trim().to_lowercase().cmp(&v.to_lowercase())),
        };
        let Some(o) = order else { return false };
        match self.op {
            Comparison::Equals => o == Equal,
            Comparison::NotEquals => o != Equal,
            Comparison::LessThan => o == Less,
            Comparison::LessOrEqual => o != Greater,
            Comparison::Greater => o == Greater,
            Comparison::GreaterOrEqual => o != Less,
        }
    }
}
/// A criterion ready to test rows: the threshold of a top/bottom filter is known.
pub(crate) enum Check<'a> {
    Values(&'a BTreeSet<String>),
    Conditions(bool, &'a [Condition]),
    Threshold(bool, f64),
    Color(bool, Option<ooxml::theme::Color>),
    Dates(&'a BTreeSet<DateGroup>, &'a BTreeSet<String>),
    Quick(Quick),
    /// Nothing passes: a top filter on a column without numbers.
    Nothing,
    /// All of any of these; of no column in particular.
    Any(Vec<Vec<(u32, Check<'a>)>>),
}
/// The column of [`Check::Any`].
const NO_COLUMN: u32 = u32::MAX;
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    /// The first row is the header.
    pub range: Range,
    pub criteria: BTreeMap<u32, Criterion>,
    /// Besides them, a row has to meet all of what one of these says, if there is any: conditions
    /// of several columns joined by OR.
    pub any: Vec<Branch>,
}
/// Conditions that are met at once, with their columns; there may be several of one.
pub type Branch = Vec<(u32, Criterion)>;
/// Most branches read from a file, and conditions in each one.
pub(crate) const MAX_BRANCHES: usize = 64;
/// Where the ones of a filter are in its part: Excel does not know them.
pub(crate) use ooxml::FILTER_ANY as ANY;
/// Most distinct values offered.
pub const MAX_VALUES: usize = 10_000;

/// Why the rows of a filter cannot be worked out here.
pub(crate) const SPECIAL: &str = "Hay otra columna con un filtro especial (por icono…) que aquí no se sabe aplicar";

fn key(s: &str) -> String {
    s.trim().to_lowercase()
}
impl Filter {
    /// One that shows everything.
    pub fn new(range: Range) -> Filter {
        Filter { range, criteria: BTreeMap::new(), any: vec![] }
    }
    /// It may hide something.
    pub fn active(&self) -> bool {
        !self.criteria.is_empty() || !self.any.is_empty()
    }
    /// Something is asked of that column.
    pub fn uses(&self, col: u32) -> bool {
        self.criteria.contains_key(&col) || self.any.iter().flatten().any(|x| x.0 == col)
    }
    pub(crate) fn clear(&mut self) {
        self.criteria.clear();
        self.any.clear();
    }
    /// What is asked of the columns that `f` moves; those without a place any more, no longer.
    /// Returns whether there was any of them.
    pub(crate) fn move_columns(&mut self, f: impl Fn(u32) -> Option<u32>) -> bool {
        let before = self.criteria.len() + self.any.iter().map(Vec::len).sum::<usize>();
        self.criteria = ooxml::light_sort::small_map(std::mem::take(&mut self.criteria).into_iter().filter_map(|(c, x)| Some((f(c)?, x))));
        for b in &mut self.any {
            b.retain_mut(|x| f(x.0).map(|c| x.0 = c).is_some());
        }
        let after = self.criteria.len() + self.any.iter().map(Vec::len).sum::<usize>();
        // One that asks for nothing lets everything through.
        if self.any.iter().any(Vec::is_empty) {
            self.any.clear();
        }
        before != after
    }
    /// The conditions joined by OR, from the extension list of the part that has the filter.
    pub(crate) fn read_any(&mut self, extensions: &Node, dxfs: &[crate::styles::Dxf]) {
        let Some(x) = extensions.children.iter().find(|x| x.attr("uri") == Some(ANY)) else { return };
        let Some(x) = x.child("any") else { return };
        let mut any = vec![];
        for b in x.all_items("autoFilter").take(MAX_BRANCHES) {
            // Of another range: something that does not know them has changed the filter.
            if b.attr("ref").and_then(Range::read) != Some(self.range) {
                return;
            }
            let v = Filter::columns(b, self.range, dxfs);
            if v.is_empty() || v.iter().any(|x| x.1 == Criterion::Other) {
                return;
            }
            any.push(v);
        }
        self.any = any;
    }
    /// Leaves in the part what `read_any` reads, or nothing.
    pub(crate) fn write_any(filter: Option<&Filter>, a: &mut Tree, pre: &str) {
        if let Some(all) = a.root.child_mut("extLst") {
            all.children.retain(|x| !matches!(x, Child::E(x) if x.attr("uri").as_deref() == Some(ANY)));
            if all.elems().next().is_none() {
                a.root.remove("extLst");
            }
        }
        let Some(g) = filter.filter(|g| !g.any.is_empty()) else { return };
        let mut any = a.new("ro:any");
        any.set_attr("xmlns:ro", ANY);
        for b in &g.any {
            let mut e = a.new(&format!("{pre}autoFilter"));
            e.set_attr("ref", &g.range.a1());
            g.write_columns(a, pre, &mut e, &BTreeMap::new(), b.iter().map(|(c, x)| (c, x)));
            any.children.push(Child::E(e));
        }
        let mut x = a.new(&format!("{pre}ext"));
        x.set_attr("uri", ANY);
        x.children.push(Child::E(any));
        if a.root.child("extLst").is_none() {
            // The last thing in a sheet and in a table.
            let all = a.new(&format!("{pre}extLst"));
            a.root.children.push(Child::E(all));
        }
        if let Some(all) = a.root.child_mut("extLst") {
            all.children.push(Child::E(x));
        }
    }
    pub(crate) fn read(n: &Node, dxfs: &[crate::styles::Dxf]) -> Option<Filter> {
        let range = Range::read(n.attr("ref")?)?;
        Some(Filter { criteria: ooxml::light_sort::small_map(Filter::columns(n, range, dxfs)), ..Filter::new(range) })
    }
    fn columns(n: &Node, range: Range, dxfs: &[crate::styles::Dxf]) -> Branch {
        let mut criteria = vec![];
        for k in n.all_items("filterColumn") {
            let Some(c) = k.num::<u32>("colId").map(|c| c.saturating_add(range.c0)).filter(|c| *c <= range.c1) else { continue };
            let x = match k.child("filters") {
                Some(f) if f.children.iter().all(|x| x.is("filter") || x.is("dateGroupItem")) => {
                    let Some(groups) = filter_dates::read_groups(f) else {
                        criteria.push((c, Criterion::Other));
                        continue;
                    };
                    let mut v: BTreeSet<String> = f.all_items("filter").filter_map(|x| x.attr("val")).map(key).collect();
                    if matches!(f.attr("blank"), Some("1" | "true")) {
                        v.insert(String::new());
                    }
                    if groups.is_empty() { Criterion::Values(v) } else { Criterion::Dates { groups, texts: v } }
                }
                None if k.children.is_empty() => continue,
                _ => match (k.child("customFilters"), k.child("top10")) {
                    (Some(f), _) if k.children.len() == 1 && (1..=2).contains(&f.children.len()) && f.children.iter().all(|x| x.is("customFilter")) => {
                        let list: Option<Vec<Condition>> = f
                            .children
                            .iter()
                            .map(|x| {
                                let op = x.attr("operator").unwrap_or("equal");
                                let op = OPERATORS.iter().find(|o| o.1 == op)?.0;
                                Some(Condition { op, value: x.attr("val").unwrap_or("").to_string() })
                            })
                            .collect();
                        match list {
                            Some(list) => Criterion::Conditions { y: matches!(f.attr("and"), Some("1" | "true")), list },
                            None => Criterion::Other,
                        }
                    }
                    (_, Some(t)) if k.children.len() == 1 => match t.attr("val").and_then(|v| v.trim().parse::<f64>().ok()).filter(|n| *n > 0. && n.is_finite()) {
                        Some(n) => Criterion::Top { top: !matches!(t.attr("top"), Some("0" | "false")), percent: matches!(t.attr("percent"), Some("1" | "true")), n },
                        None => Criterion::Other,
                    },
                    _ if k.children.len() == 1 && k.children[0].is("dynamicFilter") => {
                        let x = &k.children[0];
                        let limit = |n| x.num::<f64>(n).filter(|v| v.is_finite());
                        match x.attr("type").and_then(Dynamic::read) {
                            Some(kind) => Criterion::Dynamic { kind, limits: (limit("val"), limit("maxVal")) },
                            None => Criterion::Other,
                        }
                    }
                    _ => match k.child("colorFilter").filter(|_| k.children.len() == 1).map(|x| (x, x.num::<usize>("dxfId"))) {
                        Some((x, Some(dxf))) if dxf < dxfs.len() => {
                            let background = !matches!(x.attr("cellColor"), Some("0" | "false"));
                            let d = &dxfs[dxf];
                            Criterion::Color { background, color: d.filter.or(if background { d.fill } else { d.color }), dxf }
                        }
                        _ => Criterion::Other,
                    },
                },
            };
            criteria.push((c, x));
        }
        criteria
    }
    /// Writes the filter into the sheet tree. Whatever is not understood is kept.
    pub(crate) fn write(&self, a: &mut Tree, pre: &str) -> Elem {
        let old = a.root.child("autoFilter").cloned();
        let mut e = a.new(&format!("{pre}autoFilter"));
        e.set_attr("ref", &self.range.a1());
        let was = old.as_ref().map(columns_of).unwrap_or_default();
        self.write_columns(a, pre, &mut e, &was, self.criteria.iter());
        self.keep_buttons(&mut e, &was);
        // How the list was sorted, while it is of the same cells.
        let sorted = old.and_then(|o| o.child("sortState").cloned()).filter(|s| s.attr("ref").as_deref().and_then(Range::read).is_some_and(|s| crate::areas::inside(s, self.range)));
        e.children.extend(sorted.map(Child::E));
        e
    }
    /// The columns that do not show their button go on without it, whether they hide something or not.
    fn keep_buttons(&self, e: &mut Elem, was: &BTreeMap<u32, &Elem>) {
        let mut all = BTreeMap::new();
        for x in std::mem::take(&mut e.children) {
            let Child::E(y) = &x else { continue };
            if let Some(c) = y.attr("colId").and_then(|c| c.trim().parse::<u32>().ok()) {
                all.insert(c, x);
            }
        }
        for (c, x) in was.range(self.range.c0..=self.range.c1) {
            let button: Vec<(&str, String)> = ["hiddenButton", "showButton"].iter().filter_map(|k| Some((*k, x.attr(k)?.to_string()))).collect();
            if button.is_empty() {
                continue;
            }
            let id = c - self.range.c0;
            let y = all.entry(id).or_insert_with(|| {
                let mut bare = (*x).clone();
                bare.children.clear();
                bare.set_attr("colId", &id.to_string());
                Child::E(bare)
            });
            if let Child::E(y) = y {
                button.iter().for_each(|(k, v)| y.set_attr(k, v));
            }
        }
        e.children.extend(all.into_values());
    }
    fn write_columns<'a>(&self, a: &mut Tree, pre: &str, e: &mut Elem, was: &BTreeMap<u32, &Elem>, list: impl Iterator<Item = (&'a u32, &'a Criterion)>) {
        for (c, k) in list {
            let id = (c - self.range.c0).to_string();
            match k {
                Criterion::Other => {
                    let mut x = was.get(c).map(|x| (*x).clone());
                    x.iter_mut().for_each(|x| x.set_attr("colId", &id));
                    e.children.extend(x.map(Child::E));
                }
                Criterion::Values(_) | Criterion::Dates { .. } => {
                    let none = BTreeSet::new();
                    let (v, groups) = match k {
                        Criterion::Values(v) => (v, &none),
                        Criterion::Dates { groups, texts } => (texts, groups),
                        _ => continue,
                    };
                    let mut x = a.new(&format!("{pre}filterColumn"));
                    x.set_attr("colId", &id);
                    let mut f = a.new(&format!("{pre}filters"));
                    if v.contains("") {
                        f.set_attr("blank", "1");
                    }
                    for t in v.iter().filter(|t| !t.is_empty()) {
                        let mut y = a.new(&format!("{pre}filter"));
                        y.set_attr("val", t);
                        f.children.push(Child::E(y));
                    }
                    for g in groups {
                        let mut y = a.new(&format!("{pre}dateGroupItem"));
                        g.attributes().iter().for_each(|(k, v)| y.set_attr(k, v));
                        f.children.push(Child::E(y));
                    }
                    x.children.push(Child::E(f));
                    e.children.push(Child::E(x));
                }
                Criterion::Conditions { y, list } => {
                    let mut x = a.new(&format!("{pre}filterColumn"));
                    x.set_attr("colId", &id);
                    let mut f = a.new(&format!("{pre}customFilters"));
                    if *y && list.len() > 1 {
                        f.set_attr("and", "1");
                    }
                    for k in list {
                        let mut z = a.new(&format!("{pre}customFilter"));
                        if k.op != Comparison::Equals {
                            z.set_attr("operator", OPERATORS.iter().find(|o| o.0 == k.op).map_or("equal", |o| o.1));
                        }
                        z.set_attr("val", &k.value);
                        f.children.push(Child::E(z));
                    }
                    x.children.push(Child::E(f));
                    e.children.push(Child::E(x));
                }
                Criterion::Color { background, dxf, .. } => {
                    let mut x = a.new(&format!("{pre}filterColumn"));
                    x.set_attr("colId", &id);
                    let mut t = a.new(&format!("{pre}colorFilter"));
                    t.set_attr("dxfId", &dxf.to_string());
                    if !background {
                        t.set_attr("cellColor", "0");
                    }
                    x.children.push(Child::E(t));
                    e.children.push(Child::E(x));
                }
                Criterion::Dynamic { kind, limits } => {
                    let mut x = a.new(&format!("{pre}filterColumn"));
                    x.set_attr("colId", &id);
                    let mut t = a.new(&format!("{pre}dynamicFilter"));
                    t.set_attr("type", &kind.name());
                    for (k, v) in [("val", limits.0), ("maxVal", limits.1)] {
                        if let Some(v) = v {
                            t.set_attr(k, &v.to_string());
                        }
                    }
                    x.children.push(Child::E(t));
                    e.children.push(Child::E(x));
                }
                Criterion::Top { top, percent, n } => {
                    let mut x = a.new(&format!("{pre}filterColumn"));
                    x.set_attr("colId", &id);
                    let mut t = a.new(&format!("{pre}top10"));
                    if !top {
                        t.set_attr("top", "0");
                    }
                    if *percent {
                        t.set_attr("percent", "1");
                    }
                    t.set_attr("val", &n.to_string());
                    x.children.push(Child::E(t));
                    e.children.push(Child::E(x));
                }
            }
        }
    }
}

/// The `filterColumn` of each column of the sheet in an `autoFilter`: the first one, if a file has several.
fn columns_of(filter: &Elem) -> BTreeMap<u32, &Elem> {
    let mut all = BTreeMap::new();
    let Some(r) = filter.attr("ref").as_deref().and_then(Range::read) else { return all };
    for x in filter.elems().filter(|x| x.is("filterColumn")) {
        if let Some(c) = x.attr("colId").and_then(|c| c.trim().parse::<u32>().ok()?.checked_add(r.c0)) {
            all.entry(c).or_insert(x);
        }
    }
    all
}

/// One line of a filter's list.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub text: String,
    pub visible: bool,
    /// The parts of the date, if it is one.
    pub date: Option<Parts>,
}

/// Something worked out once for all the equal cells of a column.
pub(crate) struct Memo<'a, T> {
    cells: HashMap<(u8, u64, u16), T>,
    /// Cells that keep their text each: by it.
    texts: HashMap<(&'a str, u16), T>,
}
impl<T> Default for Memo<'_, T> {
    fn default() -> Self {
        Memo { cells: HashMap::new(), texts: HashMap::new() }
    }
}
impl<'a, T: Copy> Memo<'a, T> {
    /// What was worked out for a cell like `c`, or what `f` says now. With `style`, two cells with
    /// different formats are not equal.
    pub(crate) fn get(&mut self, l: &'a Workbook, h: &'a Sheet, c: Option<&crate::Cell>, style: bool, f: impl FnOnce() -> T) -> T {
        let e = c.filter(|_| style).map_or(0, |c| c.style);
        match c {
            Some(c) if c.kind == crate::Kind::Inline => *self.texts.entry((l.raw(h, c), e)).or_insert_with(f),
            c => *self.cells.entry(c.map_or((crate::Kind::Blank as u8, 0, 0), |c| (c.kind as u8, c.datum, e))).or_insert_with(f),
        }
    }
}
/// Tells which rows pass some criteria, one after another.
pub(crate) struct Sieve<'a> {
    l: &'a Workbook,
    h: &'a Sheet,
    tests: Vec<((u32, Check<'a>), Memo<'a, bool>)>,
    any: Vec<Sieve<'a>>,
}
impl<'a> Sieve<'a> {
    pub(crate) fn new(l: &'a Workbook, h: &'a Sheet, tests: Vec<(u32, Check<'a>)>) -> Self {
        let mut s = Sieve { l, h, tests: vec![], any: vec![] };
        for t in tests {
            match t.1 {
                Check::Any(v) => s.any = v.into_iter().map(|t| Sieve::new(l, h, t)).collect(),
                _ => s.tests.push((t, Memo::default())),
            }
        }
        s
    }
    pub(crate) fn passes(&mut self, f: u32) -> bool {
        let (l, h) = (self.l, self.h);
        self.tests.iter_mut().all(|(t, memo)| {
            let one = || l.passes(h, f, std::slice::from_ref(&*t));
            match t.1 {
                Check::Values(_) | Check::Conditions(..) | Check::Dates(..) => memo.get(l, h, h.cell(f, t.0), true, one),
                // A number costs nothing, and a colour may depend on the row.
                _ => one(),
            }
        }) && (self.any.is_empty() || self.any.iter_mut().any(|s| s.passes(f)))
    }
}

impl crate::Sheet {
    /// Row hidden by the filter, not by hand.
    pub fn filtered(&self, f: u32) -> bool {
        self.filtering().any(|r| f > r.f0 && f <= r.f1) && self.height.size(f) == 0.
    }
    /// How many rows are seen in the list with a filter where a cell is, or else in the first one,
    /// and how many there are.
    pub fn rows_filtered(&self, (f, c): (u32, u32)) -> Option<(u32, u32)> {
        let r = self.filtering().find(|r| r.contains(f, c)).or_else(|| self.filtering().next())?;
        let (a, b) = (r.f0 + 1, r.f1 + 1);
        let hidden: u32 = self.height.list().filter(|t| t.2 == 0.).map(|t| t.1.min(b).saturating_sub(t.0.max(a))).sum();
        let all = b.saturating_sub(a);
        Some((all.saturating_sub(hidden), all))
    }
    pub fn has_filtered(&self, f0: u32, f1: u32) -> bool {
        self.filtering().any(|r| (f0.max(r.f0 + 1)..=f1.min(r.f1)).any(|f| self.height.size(f) == 0.))
    }
    /// The lists that a filter leaves without some rows, with their titles.
    pub(crate) fn filtering(&self) -> impl Iterator<Item = Range> + '_ {
        let tables = self.tables.iter().filter_map(|t| t.filter.as_ref());
        self.filter.iter().chain(tables).filter(|g| g.active()).map(|g| g.range).chain(self.advanced)
    }
}
impl Workbook {
    fn filter_text(&self, h: &Sheet, f: u32, c: u32) -> String {
        self.visible(h, f, c)
    }
    /// Values of a filter column that the other columns let through, sorted. And whether some are missing for being too many.
    pub fn filter_options(&self, h: &Sheet, col: u32) -> (Vec<Choice>, bool) {
        match &h.filter {
            Some(g) => self.options_of(h, g, col),
            None => (vec![], false),
        }
    }
    /// The same for any filter of the sheet.
    pub(crate) fn options_of(&self, h: &Sheet, g: &Filter, col: u32) -> (Vec<Choice>, bool) {
        let other_ones = self.tests(h, g, Some(col));
        let (own, own_dates) = match g.criteria.get(&col) {
            Some(Criterion::Values(v)) => (Some(v), None),
            Some(Criterion::Dates { groups, texts }) => (Some(texts), Some(groups)),
            _ => (None, None),
        };
        // Before them all the dates, that go by years, months and days. First the numbers by value, then the texts and at the end the empty ones.
        let mut v: BTreeMap<(u8, i128, String), String> = BTreeMap::new();
        let mut seen = std::collections::HashSet::new();
        let mut missing = false;
        let mut dates: BTreeMap<Parts, bool> = BTreeMap::new();
        for f in g.range.f0 + 1..=self.filter_end(h, g) {
            if let Some(p) = h.cell(f, col).and_then(|c| self.date_parts(c)) {
                if dates.contains_key(&p) || !self.passes(h, f, &other_ones) {
                    continue;
                }
                if dates.len() + seen.len() >= MAX_VALUES {
                    missing = true;
                    break;
                }
                // A file may say the text of the date.
                let on = own.is_none_or(|v| own_dates.is_some_and(|g| filter_dates::has(g, p)) || v.contains(&key(&self.filter_text(h, f, col))));
                dates.insert(p, on);
                continue;
            }
            let t = self.filter_text(h, f, col);
            let k = key(&t);
            if seen.contains(&k) || !self.passes(h, f, &other_ones) {
                continue;
            }
            if dates.len() + seen.len() >= MAX_VALUES {
                missing = true;
                break;
            }
            seen.insert(k.clone());
            let n = h.cell(f, col).and_then(|c| self.number(c));
            let order = match n {
                _ if k.is_empty() => 2,
                Some(_) => 0,
                None => 1,
            };
            v.insert((order, n.map_or(0, |n| (n * 1e6) as i128), k), t.trim().to_string());
        }
        let dates = dates.into_iter().map(|(p, visible)| Choice { text: String::new(), visible, date: Some(p) });
        (dates.chain(v.into_iter().map(|((_, _, k), t)| Choice { visible: own.is_none_or(|p| p.contains(&k)), text: t, date: None })).collect(), missing)
    }
    /// The criterion of a column on one side and those of the others on the other.
    #[allow(clippy::type_complexity)]
    pub(crate) fn split_tests<'a>(&self, h: &Sheet, g: &'a Filter, col: u32) -> (Vec<(u32, Check<'a>)>, Vec<(u32, Check<'a>)>) {
        self.tests(h, g, None).into_iter().partition(|x| x.0 == col)
    }
    /// The criteria of the filter but `except`'s, ready to test rows.
    fn tests<'a>(&self, h: &Sheet, g: &'a Filter, except: Option<u32>) -> Vec<(u32, Check<'a>)> {
        let end = self.filter_end(h, g);
        let test = |c: &u32, k: &'a Criterion| {
                let p = match k {
                    Criterion::Values(v) => Check::Values(v),
                    Criterion::Conditions { y, list } => Check::Conditions(*y, list),
                    Criterion::Top { top, percent, n } => {
                        let mut v: Vec<f64> = (g.range.f0 + 1..=end).filter_map(|f| h.cell(f, *c).and_then(|x| self.number(x))).collect();
                        if v.is_empty() {
                            Check::Nothing
                        } else {
                            v.sort_by(f64::total_cmp);
                            if *top {
                                v.reverse();
                            }
                            let k = if *percent { (v.len() as f64 * n / 100.).floor() } else { n.floor() };
                            Check::Threshold(*top, v[(k.max(1.) as usize).min(v.len()) - 1])
                        }
                    }
                    Criterion::Color { background, color, .. } => Check::Color(*background, *color),
                    Criterion::Dates { groups, texts } => Check::Dates(groups, texts),
                    Criterion::Dynamic { kind, .. } => Check::Quick(self.quick(h, *kind, *c, (g.range.f0 + 1, end))),
                    Criterion::Other => return None,
                };
                Some((*c, p))
        };
        let mut v: Vec<(u32, Check)> = g.criteria.iter().filter(|k| Some(*k.0) != except).filter_map(|(c, k)| test(c, k)).collect();
        if !g.any.is_empty() {
            v.push((NO_COLUMN, Check::Any(g.any.iter().map(|b| b.iter().filter_map(|(c, k)| test(c, k)).collect()).collect())));
        }
        v
    }
    fn passes(&self, h: &Sheet, f: u32, tests: &[(u32, Check)]) -> bool {
        tests.iter().all(|(c, p)| match p {
            Check::Values(v) => v.contains(&key(&self.filter_text(h, f, *c))),
            Check::Conditions(y, list) => {
                let (t, n) = (self.filter_text(h, f, *c), h.cell(f, *c).and_then(|x| self.number(x)));
                let mut v = list.iter().map(|k| k.matches(&t, n));
                if *y { v.all(|x| x) } else { v.any(|x| x) }
            }
            Check::Threshold(top, u) => h.cell(f, *c).and_then(|x| self.number(x)).is_some_and(|n| if *top { n >= *u } else { n <= *u }),
            Check::Dates(groups, texts) => {
                let date = h.cell(f, *c).and_then(|x| self.date_parts(x));
                date.is_some_and(|p| filter_dates::has(groups, p)) || !texts.is_empty() && texts.contains(&key(&self.filter_text(h, f, *c)))
            }
            Check::Quick(q) => q.passes(h.cell(f, *c).and_then(|x| self.number(x)), self.f1904),
            Check::Color(background, k) => self.shown_color(h, f, *c, *background) == *k,
            Check::Nothing => false,
            Check::Any(v) => v.iter().any(|t| self.passes(h, f, t)),
        })
    }
    /// Last filtered row: also whatever is added later right below.
    fn filter_end(&self, h: &Sheet, g: &Filter) -> u32 {
        if h.tables.iter().any(|t| t.filter.as_ref().is_some_and(|x| x.range == g.range)) {
            // A table knows where it ends.
            return g.range.f1;
        }
        let mut f = g.range.f1.min(h.used.0.saturating_sub(1)).max(g.range.f0);
        if f == g.range.f1 {
            while f + 1 < h.used.0 && h.row(f + 1).iter().any(|c| c.kind != crate::Kind::Blank && c.col as u32 >= g.range.c0 && c.col as u32 <= g.range.c1) {
                f += 1;
            }
        }
        f
    }
}

impl Workbook {
    /// The rows of `r` under its header, and which of them `g` lets through.
    pub(crate) fn shown_rows(&self, i: usize, g: Option<&Filter>, r: Range) -> (u32, u32, Vec<bool>) {
        let h = &self.sheets[i];
        let (a, b) = (r.f0 + 1, r.f1.min(h.used.0.max(r.f0 + 1)));
        let tests = g.map(|g| self.tests(h, g, None)).unwrap_or_default();
        let mut sieve = Sieve::new(self, h, tests);
        (a, b, (a..=b).map(|f| sieve.passes(f)).collect())
    }
}

fn over_a_table(h: &Sheet, r: Range) -> Result<(), String> {
    match h.tables.iter().any(|t| crate::areas::intersect(t.range, r).is_some()) {
        true => Err("El filtro de una tabla todavía no se puede cambiar aquí".into()),
        false => Ok(()),
    }
}
pub(crate) fn top_allowed(percent: bool, n: f64) -> Result<(), String> {
    if n >= 1. && n <= if percent { 100. } else { 500. } {
        return Ok(());
    }
    Err(if percent { "El porcentaje va de 1 a 100" } else { "Son de 1 a 500 elementos" }.into())
}

impl Editor {
    /// Puts the filter on a range with a header, or removes it.
    pub fn filter_values(&mut self, l: &mut Workbook, i: usize, r: Option<Range>) -> Result<(), String> {
        if let Some(r) = r {
            if r.f1 <= r.f0 || r.f1 >= MAX_ROWS || r.c1 >= MAX_COLS {
                return Err("El filtro necesita una fila de títulos y datos debajo".into());
            }
            over_a_table(&l.sheets[i], r)?;
        }
        self.with_filter(l, i, |_| Ok(r.map(|range| Filter::new(range))))
    }
    /// Shows only some values of a column, or all of them.
    pub fn filter_column(&mut self, l: &mut Workbook, i: usize, col: u32, show: Option<Vec<String>>) -> Result<(), String> {
        self.filter_by(l, i, col, show.map(|v| Criterion::Values(v.iter().map(|t| key(t)).collect())), None)
    }
    /// Filters a column by any criterion, or shows all of it. Without a filter yet, `new`
    /// is the range that gets one, in the same step.
    pub fn filter_by(&mut self, l: &mut Workbook, i: usize, col: u32, k: Option<Criterion>, new: Option<Range>) -> Result<(), String> {
        match &k {
            Some(Criterion::Conditions { list, .. }) if list.is_empty() || list.len() > 2 => return Err("Un filtro lleva una o dos condiciones".into()),
            Some(Criterion::Top { percent, n, .. }) => top_allowed(*percent, *n)?,
            Some(Criterion::Other) => return Err("Ese filtro no se sabe aplicar".into()),
            _ => {}
        }
        if l.sheets[i].filter.is_none() {
            if let Some(r) = new {
                if r.f1 <= r.f0 || r.f1 >= MAX_ROWS || r.c1 >= MAX_COLS || col < r.c0 || col > r.c1 {
                    return Err("El filtro necesita una fila de títulos y datos debajo".into());
                }
                over_a_table(&l.sheets[i], r)?;
            }
        }
        self.with_filter(l, i, |g| {
            let mut g = g.or(new.map(|range| Filter::new(range))).ok_or("No hay ningún filtro")?;
            if col < g.range.c0 || col > g.range.c1 {
                return Err("Esa columna está fuera del filtro".into());
            }
            match k {
                Some(k) => g.criteria.insert(col, k),
                None => g.criteria.remove(&col),
            };
            if g.criteria.values().any(|k| *k == Criterion::Other) {
                return Err(SPECIAL.into());
            }
            Ok(Some(g))
        })
    }
    /// Hides and shows the rows again by what the filters of the sheet and of its tables ask: the
    /// cells, or the day, have changed.
    pub fn reapply_filters(&mut self, l: &mut Workbook, i: usize) -> Result<(), String> {
        let h = l.sheets.get(i).ok_or("Esa hoja ya no existe")?;
        let known = |g: &Filter| if g.criteria.values().any(|k| *k == Criterion::Other) { Err(SPECIAL.to_string()) } else { Ok(g.active()) };
        let own = h.filter.as_ref().map_or(Ok(false), known)?;
        let mut tables = vec![];
        for (k, t) in h.tables.iter().enumerate() {
            if let Some(g) = &t.filter {
                if known(g)? {
                    tables.push((k, g.clone()));
                }
            }
        }
        self.joined(l, |s, l| {
            if own {
                s.with_filter(l, i, Ok)?;
            }
            tables.into_iter().try_for_each(|(k, g)| s.set_table_filter(l, i, k, g))
        })
    }
    pub(crate) fn with_filter(&mut self, l: &mut Workbook, i: usize, f: impl FnOnce(Option<Filter>) -> Result<Option<Filter>, String>) -> Result<(), String> {
        let h = &l.sheets[i];
        crate::protection::allowed(h, crate::protection::Permission::Filter)?;
        let old = h.filter.clone();
        let mut new = f(old.clone())?;
        if let Some(g) = &mut new {
            let end = l.filter_end(h, g);
            g.range.f1 = end.max(g.range.f1);
            l.date_quick_filters(h, g, end);
        }
        let Some(r) = new.as_ref().or(old.as_ref()).map(|g| g.range) else { return Ok(()) };
        if self.is_csv() {
            // A CSV does not store filters: only what is shown changes.
            self.forget_advanced(l, i)?;
            self.apply_filter(l, i, new, r);
            return Ok(());
        }
        self.whole(l, (i, Range { f1: r.f0, ..r }), |s, l| {
            s.forget_advanced(l, i)?;
            let now = new.as_ref().map(|g| g.range);
            s.apply_filter(l, i, new, r);
            match old.map(|g| g.range).zip(now) {
                Some((a, b)) if Range { f1: b.f1, ..a } == b => s.filter_grown(l, i, a, b),
                _ => s.forget_area(l, i, 0),
            }
            Ok(())
        })
    }
    fn apply_filter(&mut self, l: &mut Workbook, i: usize, new: Option<Filter>, r: Range) {
        let hides = |g: Option<&Filter>| g.is_some_and(Filter::active);
        if !hides(l.sheets[i].filter.as_ref()) && !hides(new.as_ref()) {
            // Only the buttons come or go: what is hidden by hand or folded in the outline stays so.
            Arc::make_mut(&mut l.sheets[i]).filter = new;
            self.k[i].filter = true;
            return;
        }
        let (a, b, show) = l.shown_rows(i, new.as_ref(), r);
        self.set_shown(l, i, new, (a, b), &|f| show[(f - a) as usize]);
    }
    /// Hides and shows the rows from `a` to `b`, and leaves `new` as the filter of the sheet.
    pub(crate) fn set_shown(&mut self, l: &mut Workbook, i: usize, new: Option<Filter>, (a, b): (u32, u32), show: &dyn Fn(u32) -> bool) {
        Arc::make_mut(&mut l.sheets[i]).filter = new;
        self.k[i].filter = true;
        self.shown_or_hidden(l, i, (a, b), show);
    }
    /// Hides and shows the rows from `a` to `b`.
    pub(crate) fn shown_or_hidden(&mut self, l: &mut Workbook, i: usize, (a, b): (u32, u32), show: &dyn Fn(u32) -> bool) {
        let h = &l.sheets[i];
        let mut heights: Vec<(u32, u32, f32)> = vec![];
        for (x, y, t) in h.height.list() {
            heights.push((x, y.min(a), t));
            heights.push((x.max(b + 1), y, t));
        }
        let usual = h.usual_height();
        let (mut previous, mut changing) = (h.previous_heights.clone(), vec![]);
        for f in a..=b {
            let show = show(f);
            let t = h.height.size(f) as f32;
            let n = match (show, t == 0.) {
                (false, true) | (true, false) => t,
                (false, false) => {
                    previous.insert(f, t);
                    0.
                }
                (true, true) => previous.remove(&f).unwrap_or(usual),
            };
            if n != t {
                changing.push((f, n));
            }
            if n != h.height.default as f32 {
                heights.push((f, f + 1, n));
            }
        }
        heights.retain(|t| t.0 < t.1);
        let height = Axis::new(h.height.default, heights);
        let h = Arc::make_mut(&mut l.sheets[i]);
        (h.height, h.previous_heights) = (height, previous);
        for (f, t) in changing {
            self.k[i].rows.entry(f).or_default().0 = Some((t, h.fixed_heights.binary_search(&f).is_ok()));
        }
        self.count_shown(l);
    }
    /// Subtotals do not count what is hidden: they get their result again after hiding or showing rows.
    pub(crate) fn count_shown(&mut self, l: &mut Workbook) {
        let mut what = vec![];
        for (j, h) in l.sheets.iter().enumerate() {
            for (f, c, _) in &h.formulas {
                if h.formula(*f, *c as u32).is_some_and(|t| { let t = t.to_ascii_uppercase(); t.contains("SUBTOTAL(") || t.contains("AGGREGATE(") }) {
                    what.push((j, *f, *c as u32));
                }
            }
        }
        if !what.is_empty() {
            let g = self.take_graph(l);
            what.extend(g.affected(l, &what));
            what.sort_unstable();
            what.dedup();
            self.recompute(l, &what, &mut vec![]);
            self.graph = Some(g);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blank;

    /// Without its titles, the first row that is left takes their place: it is seen, it can be
    /// filtered from it, and it counts.
    #[test]
    fn a_list_without_its_titles() {
        for apart in [false, true] {
            let mut q = blank::template("H");
            let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
            let mut e = Editor::from_package(q).unwrap();
            let v = [("K", "V"), ("x", "1"), ("y", "2"), ("x", "4"), ("y", "8"), ("", ""), ("", "=SUBTOTAL(9,B2:B5)")];
            e.write(&mut l, 0, v.iter().enumerate().flat_map(|(f, x)| [(f as u32, 0, x.0.to_string()), (f as u32, 1, x.1.to_string())]).collect()).unwrap();
            e.filter_values(&mut l, 0, Range::read("A1:B5")).unwrap();
            e.filter_column(&mut l, 0, 0, Some(vec!["x".into()])).unwrap();
            let seen = |l: &Workbook| (0..6).map(|f| l.sheets[0].height.size(f) > 0.).collect::<Vec<_>>();
            let total = |l: &Workbook| l.sheets[0].formulas.first().map(|x| l.visible(&l.sheets[0], x.0, 1)).unwrap();
            assert_eq!((seen(&l), total(&l)), (vec![true, true, false, true, false, true], "5".into()));
            // The titles and the row after them, or also the one that is seen further on.
            if apart {
                e.remove_rows_at(&mut l, 0, vec![0, 1, 3]).unwrap();
                assert_eq!((seen(&l)[..3].to_vec(), total(&l)), (vec![true, false, true], "2".into()));
            } else {
                e.insert(&mut l, 0, crate::edit::Axis2::Rows, 0, -2).unwrap();
                assert_eq!((seen(&l)[..4].to_vec(), total(&l)), (vec![true, true, false, true], "6".into()));
            }
            let b = e.bytes(&l).unwrap();
            let m = Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
            assert_eq!((seen(&m), total(&m)), (seen(&l), total(&l)));
            e.undo(&mut l, false).unwrap();
            assert_eq!((seen(&l), total(&l)), (vec![true, true, false, true, false, true], "5".into()));
            e.undo(&mut l, true).unwrap();
            assert_eq!((seen(&m), total(&m)), (seen(&l), total(&l)));
        }
    }

    /// Those hidden by hand count in the first functions and not in those from 101; those that a filter
    /// hides, of the sheet or of a table, in none.
    #[test]
    fn subtotals_and_hidden_rows() {
        for table in [false, true] {
            let mut q = blank::template("H");
            let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
            let mut e = Editor::from_package(q).unwrap();
            let r = Range::read("A1:A4").unwrap();
            let v = [(0, 0, "N"), (1, 0, "1"), (2, 0, "2"), (3, 0, "40"), (0, 2, "=SUBTOTALES(9;A2:A4)"), (0, 3, "=SUBTOTALES(109;A2:A4)"), (0, 4, "=AGREGAR(9;5;A2:A4)")];
            e.write(&mut l, 0, v.map(|x| (x.0, x.1, x.2.to_string())).to_vec()).unwrap();
            if table { drop(e.create_table(&mut l, 0, r, true, None).unwrap()) } else { e.filter_values(&mut l, 0, Some(r)).unwrap() }
            let shown = |l: &Workbook| [2, 3, 4].map(|c| l.visible(&l.sheets[0], 0, c));
            e.show_rows(&mut l, 0, true, &[(2, 2)], false).unwrap();
            assert_eq!(shown(&l), ["43", "41", "41"]);
            e.recalculate_all(&mut l).unwrap();
            assert_eq!(shown(&l), ["43", "41", "41"]);
            // A file with a wrong result is right when all of it is computed again.
            let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
            let x = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
            assert!(x.contains("<v>43</v>"));
            q.set("xl/worksheets/sheet1.xml", x.replace("<v>43</v>", "<v>41</v>").into_bytes());
            let b = q.write().unwrap();
            let mut m = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
            assert_eq!(shown(&m), ["41"; 3]);
            let mut d = Editor::new(b, false).unwrap();
            d.recalculate_all(&mut m).unwrap();
            let m = Workbook::from_package(&mut ooxml::Package::from_bytes(d.bytes(&m).unwrap()).unwrap(), &mut |_| {}).unwrap();
            assert_eq!(shown(&m), ["43", "41", "41"]);
            e.show_rows(&mut l, 0, true, &[(2, 2)], true).unwrap();
            assert_eq!(shown(&l), ["43"; 3]);
            let big = Some(Criterion::Conditions { y: false, list: vec![Condition { op: Comparison::Greater, value: "1".into() }] });
            if table { e.filter_table(&mut l, 0, 0, 0, big).unwrap() } else { e.filter_by(&mut l, 0, 0, big, None).unwrap() }
            assert_eq!(shown(&l), ["42"; 3], "{table}");
            if !table {
                // The first row of the list has its titles, whether it is seen or not.
                e.write(&mut l, 0, vec![(7, 3, "=SUBTOTALES(9;A2:A4)".into())]).unwrap();
                e.insert(&mut l, 0, crate::edit::Axis2::Rows, 0, -1).unwrap();
                assert_eq!(l.visible(&l.sheets[0], 6, 3), "43");
                e.undo(&mut l, false).unwrap();
                e.undo(&mut l, false).unwrap();
            }
            e.undo(&mut l, false).unwrap();
            assert_eq!(shown(&l), ["43"; 3]);
        }
    }

    /// What an advanced filter hides is hidden by a filter, also in the saved file and after editing it.
    #[test]
    fn subtotals_and_an_advanced_filter() {
        use crate::filter_more::Destination;
        let mut q = blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let v = [(0, 0, "N"), (1, 0, "1"), (2, 0, "2"), (3, 0, "40"), (0, 2, "=SUBTOTALES(9;A2:A4)"), (0, 5, "N"), (1, 5, ">1"), (6, 0, "=SUBTOTALES(9;A2:A4)")];
        e.write(&mut l, 0, v.map(|x| (x.0, x.1, x.2.to_string())).to_vec()).unwrap();
        let shown = |l: &Workbook| (l.visible(&l.sheets[0], 0, 2), (0..9).filter(|f| l.sheets[0].height.size(*f) == 0.).collect::<Vec<_>>());
        let was = |t: &str, f: &[u32]| (t.to_string(), f.to_vec());
        e.filter_values(&mut l, 0, Range::read("A1:A4")).unwrap();
        e.filter_column(&mut l, 0, 0, Some(vec!["1".into()])).unwrap();
        assert_eq!(shown(&l), was("1", &[2, 3]));
        e.advanced_filter(&mut l, 0, Range::read("A1:A4").unwrap(), Some((0, Range::read("F1:F2").unwrap())), Destination::InPlace, false).unwrap();
        assert_eq!(shown(&l), was("42", &[1]));
        assert!(l.sheets[0].filter.is_none());
        let again = |e: &mut Editor, l: &Workbook| {
            let b = e.bytes(l).unwrap();
            let m = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
            (m, Editor::new(b, false).unwrap())
        };
        let (mut m, mut d) = again(&mut e, &l);
        d.recalculate_all(&mut m).unwrap();
        assert_eq!(shown(&m), was("42", &[1]));
        // The list moves with its rows.
        d.insert(&mut m, 0, crate::edit::Axis2::Rows, 0, 1).unwrap();
        d.recalculate_all(&mut m).unwrap();
        assert_eq!((m.visible(&m.sheets[0], 1, 2), m.sheets[0].filtered(2)), ("42".into(), true));
        d.show_all_rows(&mut m, 0).unwrap();
        assert_eq!((m.visible(&m.sheets[0], 1, 2), m.sheets[0].height.size(2) > 0.), ("43".into(), true));
        let (m, _) = again(&mut d, &m);
        assert!(m.sheets[0].advanced.is_none() && !m.names.iter().any(|n| n.name.starts_with("_xlnm")));
        e.undo(&mut l, false).unwrap();
        assert_eq!(shown(&l), was("1", &[2, 3]));
        e.undo(&mut l, true).unwrap();
        assert_eq!(shown(&l), was("42", &[1]));
        // Another filter takes its place.
        e.filter_values(&mut l, 0, Range::read("A1:A4")).unwrap();
        assert_eq!(shown(&l), was("43", &[]));
    }

    #[test]
    fn filter_save_and_undo() {
        let mut q = blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let data = ["Tipo", "Rojo", "azul", "rojo", "", "Verde"];
        let mut v: Vec<(u32, u32, String)> = data.iter().enumerate().map(|(i, t)| (i as u32, 0, t.to_string())).collect();
        v.push((0, 1, "N".into()));
        v.extend((1..6).map(|i| (i, 1, (i * 10).to_string())));
        v.push((8, 1, "=SUBTOTALES(9;B2:B6)".into()));
        e.write(&mut l, 0, v).unwrap();
        e.height(&mut l, 0, 2, 2, 50.).unwrap();
        e.filter_values(&mut l, 0, Some(Range { f0: 0, c0: 0, f1: 5, c1: 1 })).unwrap();
        let o: Vec<String> = l.filter_options(&l.sheets[0], 0).0.into_iter().map(|o| o.text).collect();
        assert_eq!(o, ["azul", "Rojo", "Verde", ""]);
        e.filter_column(&mut l, 0, 0, Some(vec!["Rojo".into(), "".into()])).unwrap();
        let vis = |l: &Workbook| (0..9).filter(|f| l.sheets[0].height.size(*f) > 0.).collect::<Vec<u32>>();
        assert_eq!(vis(&l), [0, 1, 3, 4, 6, 7, 8]);
        assert_eq!(l.visible(&l.sheets[0], 8, 1), "80");
        // The other column only offers what is shown.
        assert_eq!(l.filter_options(&l.sheets[0], 1).0.len(), 3);
        let b = e.bytes(&l).unwrap();
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let mut m = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        assert_eq!(vis(&m), vis(&l));
        assert_eq!(m.sheets[0].filter, l.sheets[0].filter);
        // When removing it in the reread file, the row gets back the height it had.
        let mut e2 = Editor::from_package(q).unwrap();
        e2.filter_values(&mut m, 0, None).unwrap();
        assert_eq!((vis(&m).len(), m.sheets[0].height.size(2)), (9, 50.));
        assert_eq!(m.visible(&m.sheets[0], 8, 1), "150");
        e.undo(&mut l, false);
        assert_eq!(vis(&l).len(), 9);
        assert!(l.sheets[0].filter.is_some());
    }

    /// The buttons of the filter showed every row of an outline that was folded.
    #[test]
    fn its_buttons_leave_hidden_rows_as_they_are() {
        let mut q = blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.write(&mut l, 0, (0..6).map(|f| (f, 0, format!("v{f}"))).collect()).unwrap();
        e.show_rows(&mut l, 0, true, &[(2, 3)], false).unwrap();
        let seen = |l: &Workbook| (0..6).filter(|f| l.sheets[0].height.size(*f) > 0.).collect::<Vec<u32>>();
        for r in [Range::read("A1:A6"), None] {
            e.filter_values(&mut l, 0, r).unwrap();
            assert_eq!((seen(&l), l.sheets[0].filter.is_some()), (vec![0, 1, 4, 5], r.is_some()));
        }
        e.filter_values(&mut l, 0, Range::read("A1:A6")).unwrap();
        e.filter_column(&mut l, 0, 0, Some(vec!["v4".into()])).unwrap();
        assert_eq!(seen(&l), [0, 4]);
        e.filter_values(&mut l, 0, None).unwrap();
        assert_eq!(seen(&l), [0, 1, 2, 3, 4, 5]);
    }

    fn condition(op: Comparison, v: &str) -> Condition {
        Condition { op, value: v.into() }
    }

    #[test]
    fn single_conditions() {
        use Comparison::*;
        let c = |op, v: &str, t: &str, n: Option<f64>| condition(op, v).matches(t, n);
        assert!(c(Equals, "rojo", " Rojo ", None));
        assert!(c(Equals, "ro*", "Rosa", None) && !c(Equals, "ro*", "aro", None));
        assert!(c(Equals, "*sa", "Rosa", None) && c(Equals, "*o*", "Rosa", None) && c(Equals, "r?sa", "rosa", None));
        assert!(c(NotEquals, "*o*", "azul", None) && !c(NotEquals, "*o*", "rojo", None));
        assert!(c(Equals, "~*", "*", None) && !c(Equals, "~*", "a", None));
        assert!(c(Greater, "10", "12", Some(12.)) && !c(Greater, "10", "10", Some(10.)) && c(GreaterOrEqual, "10", "10", Some(10.)));
        assert!(c(LessThan, "1.5", "1", Some(1.)) && c(Equals, "1.5", "1,5", Some(1.5)));
        // Texts and numbers are never less or greater than each other.
        assert!(!c(Greater, "10", "abc", None) && !c(LessThan, "abc", "1", Some(1.)));
        assert!(c(LessThan, "m", "casa", None) && !c(LessThan, "m", "pera", None));
        // Empty: blank cells.
        assert!(c(Equals, "", "", None) && c(NotEquals, "", "x", None));
    }

    #[test]
    fn by_condition_and_top() {
        let mut q = blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let data = [("Nombre", "Importe"), ("Ana", "50"), ("Berta", "10"), ("Carlos", "30"), ("Andrés", "40"), ("Beatriz", "20")];
        let v: Vec<(u32, u32, String)> = data.iter().enumerate().flat_map(|(i, (a, b))| [(i as u32, 0, a.to_string()), (i as u32, 1, b.to_string())]).collect();
        e.write(&mut l, 0, v).unwrap();
        let vis = |l: &Workbook| (1..6).filter(|f| l.sheets[0].height.size(*f) > 0.).collect::<Vec<u32>>();
        // A filter is put on and used in one step.
        let r = Range { f0: 0, c0: 0, f1: 5, c1: 1 };
        let k = Criterion::Conditions { y: false, list: vec![condition(Comparison::Equals, "a*"), condition(Comparison::Equals, "*z")] };
        e.filter_by(&mut l, 0, 0, Some(k.clone()), Some(r)).unwrap();
        assert_eq!(vis(&l), [1, 4, 5]);
        let y = Criterion::Conditions { y: true, list: vec![condition(Comparison::GreaterOrEqual, "20"), condition(Comparison::LessThan, "50")] };
        e.filter_by(&mut l, 0, 1, Some(y.clone()), None).unwrap();
        assert_eq!(vis(&l), [4, 5]);
        // The values offered in the other column are only those left.
        assert_eq!(l.filter_options(&l.sheets[0], 0).0.len(), 3);
        e.filter_column(&mut l, 0, 0, None).unwrap();
        assert_eq!(vis(&l), [3, 4, 5]);
        let m = Criterion::Top { top: true, percent: false, n: 2. };
        e.filter_by(&mut l, 0, 1, Some(m.clone()), None).unwrap();
        assert_eq!(vis(&l), [1, 4]);
        e.filter_by(&mut l, 0, 1, Some(Criterion::Top { top: false, percent: true, n: 40. }), None).unwrap();
        assert_eq!(vis(&l), [2, 5]);
        assert!(e.filter_by(&mut l, 0, 1, Some(Criterion::Top { top: false, percent: true, n: 140. }), None).is_err());
        // Saved and read again, the same.
        e.filter_by(&mut l, 0, 0, Some(k), None).unwrap();
        e.filter_by(&mut l, 0, 1, Some(m), None).unwrap();
        let b = e.bytes(&l).unwrap();
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let x = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        assert!(x.contains(r#"<customFilters><customFilter val="a*"/><customFilter val="*z"/></customFilters>"#), "{x}");
        assert!(x.contains(r#"<top10 val="2"/>"#), "{x}");
        let m = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        assert_eq!(m.sheets[0].filter, l.sheets[0].filter);
        assert_eq!(vis(&m), [1, 4]);
        let _ = y;
    }
}
