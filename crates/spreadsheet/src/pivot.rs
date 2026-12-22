//! Pivot tables: computed from their source, in tabular form, like Excel's.
use crate::eval::Value;
use crate::filter::Memo;
use crate::{Sheet, Workbook, Range, Kind};
use ooxml::format::general;
use std::cmp::Ordering;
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
    /// The ones offered when choosing.
    pub const COMMON: [Function; 5] = [Sum, Count, Average, Max, Min];
    pub fn name(self) -> &'static str {
        FUNCTIONS.iter().find(|f| f.0 == self).map_or("", |f| f.2)
    }
    pub(crate) fn xml(self) -> &'static str {
        FUNCTIONS.iter().find(|f| f.0 == self).map_or("sum", |f| f.1)
    }
    pub(crate) fn from_xml(s: &str) -> Option<Function> {
        FUNCTIONS.iter().find(|f| f.1 == s).map(|f| f.0)
    }
    /// The next one in the short list, to change it with a click.
    pub fn next(self) -> Function {
        let i = Self::COMMON.iter().position(|f| *f == self).map_or(0, |i| i + 1);
        Self::COMMON[i % Self::COMMON.len()]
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
    pub values: Vec<(usize, Function)>,
    pub filters: Vec<usize>,
    /// Items that are not counted, per field, with their key.
    pub hidden: BTreeMap<usize, BTreeSet<String>>,
    /// Items of rows or columns shown without their detail.
    pub collapsed: BTreeMap<usize, BTreeSet<String>>,
    pub total_rows: bool,
    pub total_columns: bool,
    pub subtotals: bool,
}
impl Definition {
    pub fn fresh(sheet: usize, origin: Range) -> Definition {
        Definition { sheet, origin, rows: vec![], columns: vec![], values: vec![], filters: vec![], hidden: Default::default(), collapsed: Default::default(), total_rows: true, total_columns: true, subtotals: true }
    }
    /// Fields in rows, columns or filters: they need their list of items.
    fn on_axes(&self) -> impl Iterator<Item = usize> + '_ {
        self.rows.iter().chain(&self.columns).chain(&self.filters).copied()
    }
    /// Removes the field from wherever it is.
    pub fn remove(&mut self, c: usize) {
        self.rows.retain(|x| *x != c);
        self.columns.retain(|x| *x != c);
        self.filters.retain(|x| *x != c);
        self.values.retain(|x| x.0 != c);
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
}
impl Item {
    /// Equal for what is grouped together: texts without case.
    pub fn key(&self) -> String {
        match self {
            Item::Num(v) => general(*v, 15),
            Item::Txt(t) => t.to_lowercase(),
            Item::Log(b) => if *b { "verdadero" } else { "falso" }.into(),
            Item::Error(e) => format!("#{e}"),
            Item::Empty => String::new(),
        }
    }
    pub fn text(&self) -> String {
        match self {
            Item::Num(v) => general(*v, 15),
            Item::Txt(t) => t.clone(),
            Item::Log(b) => crate::logical(*b).into(),
            Item::Error(e) => crate::functions::error_local(*e as usize).into(),
            Item::Empty => crate::labels::label("(vacío)").into(),
        }
    }
    fn class(&self) -> u8 {
        match self {
            Item::Num(_) => 0,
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
            _ => self.class().cmp(&o.class()),
        }
    }
    fn value(&self) -> Value {
        match self {
            Item::Num(v) => Value::Num(*v),
            Item::Txt(t) => Value::Txt(t.clone()),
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
}
const NORMAL: Mark = Mark { bold: false, format: None };
const STRONG: Mark = Mark { bold: true, format: None };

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
    /// Sorted items of each field on an axis.
    pub items: BTreeMap<usize, Vec<Item>>,
    /// Item in each label cell, to collapse it.
    pub labels: HashMap<(u32, u32), (usize, String)>,
}

/// What is visible of an axis: path of items and how far it reaches in the leaves of the tree.
#[derive(Clone, Debug)]
enum Node {
    Sheet(usize),
    /// Subtotal or collapsed item: level, first leaf and end.
    Group { level: usize, de: usize, a: usize, folded: bool },
    General,
}

const MAX_OUTPUT: u64 = 4_000_000;
pub(crate) const MAX_FIELDS: u32 = 1000;

/// Names of the fields, from the header row.
pub fn fields(l: &Workbook, d: &Definition) -> Vec<String> {
    let h = &l.sheets[d.sheet];
    (d.origin.c0..=d.origin.c1.min(d.origin.c0 + MAX_FIELDS - 1)).map(|c| l.visible(h, d.origin.f0, c).trim().to_string()).collect()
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
    let h = &l.sheets[d.sheet];
    let c = d.origin.c0 + field as u32;
    let (a, b) = data_rows(h, d.origin);
    let mut seen = Codes::default();
    for f in a..=b {
        seen.of(l, h, h.cell(f, c));
        if seen.items.len() >= 10_000 {
            break;
        }
    }
    let mut v = seen.items;
    v.sort_by(Item::compare);
    v
}

/// The same with whether something is left of each item after what other fields hide.
pub(crate) fn items_with_data(l: &Workbook, d: &Definition, field: usize) -> Vec<(Item, bool)> {
    let h = &l.sheets[d.sheet];
    let (a, b) = data_rows(h, d.origin);
    let mut others: Vec<(u32, &BTreeSet<String>, Codes, Vec<bool>)> = d.hidden.iter().filter(|x| *x.0 != field && !x.1.is_empty()).map(|x| (d.origin.c0 + *x.0 as u32, x.1, Codes::default(), vec![])).collect();
    let mut seen = Codes::default();
    let mut data: Vec<bool> = vec![];
    for f in a..=b {
        let k = seen.of(l, h, h.cell(f, d.origin.c0 + field as u32)) as usize;
        if k >= crate::slicers::MAX_ITEMS {
            continue;
        }
        if k == data.len() {
            data.push(false);
        }
        if !data[k] {
            data[k] = others.iter_mut().all(|(c, hidden, codes, out)| {
                let k = codes.of(l, h, h.cell(f, *c)) as usize;
                if k == out.len() {
                    out.push(hidden.contains(&codes.items[k].key()));
                }
                !out[k]
            });
        }
    }
    let mut v: Vec<(Item, bool)> = seen.items.into_iter().zip(data).collect();
    v.sort_by(|a, b| a.0.compare(&b.0));
    v
}

/// Computes the table.
pub fn compute(l: &Workbook, d: &Definition) -> Result<Calc, String> {
    let h = &l.sheets[d.sheet];
    let o = d.origin;
    let n = (o.c1 - o.c0 + 1).min(MAX_FIELDS) as usize;
    if d.on_axes().chain(d.values.iter().map(|v| v.0)).any(|c| c >= n) {
        return Err("La tabla dinámica usa un campo que ya no está en el origen".into());
    }
    let names = fields(l, d);
    let (r, cn, kn) = (d.rows.len(), d.columns.len(), d.values.len());
    // Fields that have to be read as items: those on the axes and those with hidden items.
    let mut used: Vec<usize> = d.on_axes().chain(d.hidden.iter().filter(|x| !x.1.is_empty()).map(|x| *x.0)).collect();
    used.sort_unstable();
    used.dedup();
    let used_pos = |c: usize| used.binary_search(&c).unwrap_or(0);
    let (fa, fb) = data_rows(h, o);
    let total = (fb + 1).saturating_sub(fa) as usize;
    let mu = used.len();
    let mut codes: Vec<u32> = Vec::with_capacity(total * mu);
    let mut internal: Vec<Codes> = (0..mu).map(|_| Codes::default()).collect();
    let mut nums: Vec<f64> = Vec::with_capacity(total * kn);
    let mut full: Vec<bool> = Vec::with_capacity(total * kn);
    let mut cols: Vec<(u32, usize, bool)> = used.iter().enumerate().map(|(j, c)| (o.c0 + *c as u32, j, false)).chain(d.values.iter().enumerate().map(|(k, v)| (o.c0 + v.0 as u32, k, true))).collect();
    cols.sort_by_key(|x| x.0);
    let mut row_u = vec![0u32; mu];
    let mut row_v = vec![(f64::NAN, false); kn];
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
    let list: Vec<Vec<Item>> = internal.into_iter().map(|c| c.items).collect();
    // Order of each item within its field.
    let mut range: Vec<Vec<u32>> = Vec::with_capacity(mu);
    let mut items: BTreeMap<usize, Vec<Item>> = BTreeMap::new();
    for (j, v) in list.iter().enumerate() {
        let mut idx: Vec<usize> = (0..v.len()).collect();
        idx.sort_by(|a, b| v[*a].compare(&v[*b]));
        let mut rk = vec![0u32; v.len()];
        for (p, i) in idx.iter().enumerate() {
            rk[*i] = p as u32;
        }
        range.push(rk);
        items.insert(used[j], idx.iter().map(|i| v[*i].clone()).collect());
    }
    let hidden: Vec<Vec<bool>> = used
        .iter()
        .map(|c| {
            let s = d.hidden.get(c);
            items[c].iter().map(|i| s.is_some_and(|s| s.contains(&i.key()))).collect()
        })
        .collect();
    // Leaves of the row and column trees, and the cell of each data row.
    let jf: Vec<usize> = d.rows.iter().map(|c| used_pos(*c)).collect();
    let jc: Vec<usize> = d.columns.iter().map(|c| used_pos(*c)).collect();
    let mut row_leaves: HashMap<Box<[u32]>, u32> = HashMap::new();
    let mut col_leaves: HashMap<Box<[u32]>, u32> = HashMap::new();
    let mut even_pages: HashMap<(u32, u32), usize> = HashMap::new();
    let mut accs: Vec<Acc> = vec![];
    let (mut bf, mut bc) = (Vec::with_capacity(r), Vec::with_capacity(cn));
    'rows: for i in 0..total {
        let code = &codes[i * mu..(i + 1) * mu];
        for j in 0..mu {
            if hidden[j][range[j][code[j] as usize] as usize] {
                continue 'rows;
            }
        }
        bf.clear();
        bf.extend(jf.iter().map(|j| range[*j][code[*j] as usize]));
        bc.clear();
        bc.extend(jc.iter().map(|j| range[*j][code[*j] as usize]));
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
        let next = accs.len();
        let k = *even_pages.entry((a, b)).or_insert(next);
        if k == next {
            accs.extend(std::iter::repeat_n(ACC, kn));
        }
        for v in 0..kn {
            accs[k + v].set(nums[i * kn + v], full[i * kn + v]);
        }
    }
    // The leaves, in order.
    let sort = |m: HashMap<Box<[u32]>, u32>| {
        let mut v: Vec<(Box<[u32]>, u32)> = m.into_iter().collect();
        v.sort_unstable();
        let mut new = vec![0u32; v.len()];
        for (p, x) in v.iter().enumerate() {
            new[x.1 as usize] = p as u32;
        }
        (v.into_iter().map(|x| x.0).collect::<Vec<_>>(), new)
    };
    let (row_paths, nf) = sort(row_leaves);
    let (col_paths, nc) = sort(col_leaves);
    // Data of each row leaf, per column leaf.
    let mut by_row: Vec<Vec<(u32, usize)>> = vec![vec![]; row_paths.len()];
    for ((a, b), k) in even_pages {
        by_row[nf[a as usize] as usize].push((nc[b as usize], k));
    }
    let item_of = |field: usize, rk: u32| &items[&field][rk as usize];
    let folded = |field: usize, rk: u32| d.collapsed.get(&field).is_some_and(|s| s.contains(&item_of(field, rk).key()));
    let tree = |paths: &[Box<[u32]>], fields: &[usize], total: bool| -> Vec<Node> {
        let mut v = vec![];
        fn descend(v: &mut Vec<Node>, cam: &[Box<[u32]>], fields: &[usize], de: usize, a: usize, level: usize, sub: bool, folded: &dyn Fn(usize, u32) -> bool) {
            if level == fields.len() {
                v.extend((de..a).map(Node::Sheet));
                return;
            }
            let mut i = de;
            while i < a {
                let x = cam[i][level];
                let j = i + cam[i..a].partition_point(|c| c[level] == x);
                let last = level + 1 == fields.len();
                if !last && folded(fields[level], x) {
                    v.push(Node::Group { level, de: i, a: j, folded: true });
                } else {
                    descend(v, cam, fields, i, j, level + 1, sub, folded);
                    if sub && !last {
                        v.push(Node::Group { level, de: i, a: j, folded: false });
                    }
                }
                i = j;
            }
        }
        descend(&mut v, paths, fields, 0, paths.len(), 0, d.subtotals, &folded);
        if total && !fields.is_empty() && !paths.is_empty() {
            v.push(Node::General);
        }
        v
    };
    let vf = tree(&row_paths, &d.rows, d.total_rows);
    let vc = tree(&col_paths, &d.columns, d.total_columns);
    let side = |n: &Node, total: usize| match n {
        Node::Sheet(i) => (*i, *i + 1),
        Node::Group { de, a, .. } => (*de, *a),
        Node::General => (0, total),
    };
    let col_levels = cn + (kn > 1) as usize;
    let col_axis = col_levels > 0;
    let lab = if r > 0 { r } else { col_axis as usize };
    let data_width = vc.len().max(1) * kn.max(1);
    let data_height = vf.len().max(1);
    if (lab + data_width) as u64 * (data_height + col_levels + 1) as u64 > MAX_OUTPUT || lab + data_width > crate::MAX_COLS as usize {
        return Err("La tabla dinámica saldría demasiado grande: pon menos campos en filas o columnas".into());
    }
    let mut c = Calc { items: items.clone(), ..Default::default() };
    let p = d.filters.len() as u32;
    c.page_idx = if p > 0 { p + 1 } else { 0 };
    let header = if col_axis { col_levels as u32 } else { 0 };
    c.header = (1, 1 + header, lab as u32);
    c.height = 1 + header + if kn > 0 || r > 0 { vf.len().max((r == 0) as usize) as u32 } else { 0 };
    c.width = (lab + if kn > 0 { vc.len().max(1) * kn } else { 0 }) as u32;
    let y0 = c.page_idx;
    let mut put = |f: u32, col: u32, v: Value, m: Mark| c.cells.push((f, col, v, m));
    // Filters.
    for (i, field) in d.filters.iter().enumerate() {
        put(i as u32, 0, Value::Txt(names[*field].clone()), STRONG);
        let all_items = &items[field];
        let seen: Vec<&Item> = all_items.iter().filter(|x| !d.hidden.get(field).is_some_and(|s| s.contains(&x.key()))).collect();
        let t = match seen.len() {
            _ if seen.len() == all_items.len() => crate::labels::label("(Todo)").into(),
            1 => seen[0].text(),
            _ => crate::labels::label("(Varios elementos)").into(),
        };
        put(i as u32, 1, Value::Txt(t), NORMAL);
    }
    let title = |k: usize| {
        let (field, f) = d.values[k];
        crate::labels::label_for(f.name(), &names[field])
    };
    // Headers.
    if kn == 1 {
        // Without a column axis, the value title goes above its column.
        put(y0, if col_axis { 0 } else { lab as u32 }, Value::Txt(title(0)), STRONG);
    }
    if col_axis {
        for j in 0..col_levels {
            let t = if j < cn { names[d.columns[j]].clone() } else { crate::labels::label("Valores").into() };
            put(y0, (lab + j) as u32, Value::Txt(t), STRONG);
        }
    }
    let names_row = y0 + header;
    for (j, field) in d.rows.iter().enumerate() {
        put(names_row, j as u32, Value::Txt(names[*field].clone()), STRONG);
    }
    let fmt_item = |field: usize, rk: u32| {
        let i = item_of(field, rk);
        (i.value(), Mark { bold: false, format: matches!(i, Item::Num(_)).then_some(field) })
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
                        before = None;
                    } else {
                        put(y0 + 1 + *level as u32, col, Value::Txt(format!("{} {}", it.text(), title(*k))), STRONG);
                    }
                }
                Some(Node::General) => {
                    let t = if kn > 1 { format!("Total {}", title(*k)) } else { crate::labels::label("Total general").into() };
                    put(y0 + 1, col, Value::Txt(t), STRONG);
                }
                None => {}
            }
            if kn > 1 && !matches!(node, Some(Node::General) | Some(Node::Group { folded: false, .. })) {
                put(y0 + 1 + cn as u32, col, Value::Txt(title(*k)), STRONG);
            }
        }
    }
    // Rows.
    let y1 = y0 + 1 + header;
    let nrows = if vf.is_empty() && r == 0 { 1 } else { vf.len() };
    let mut before: Option<Vec<u32>> = None;
    let mut row_acc: Vec<Acc> = vec![ACC; col_paths.len().max(1) * kn];
    for y in 0..nrows {
        let row = y1 + y as u32;
        let node = vf.get(y);
        let (fa, fb) = node.map_or((0, row_paths.len()), |n| side(n, row_paths.len()));
        let bold = matches!(node, Some(Node::General) | Some(Node::Group { folded: false, .. }));
        match node {
            Some(Node::Sheet(i)) => {
                let cam = row_paths[*i].to_vec();
                let common = before.as_ref().map_or(0, |a| a.iter().zip(cam.iter()).take_while(|(a, b)| a == b).count());
                for j in common..r {
                    let (v, m) = fmt_item(d.rows[j], cam[j]);
                    put(row, j as u32, v, m);
                    c.labels.insert((row, j as u32), (d.rows[j], item_of(d.rows[j], cam[j]).key()));
                }
                before = Some(cam);
            }
            Some(Node::Group { level, de, folded: true, .. }) => {
                let cam = row_paths[*de][..=*level].to_vec();
                let common = before.as_ref().map_or(0, |a| a.iter().zip(cam.iter()).take_while(|(a, b)| a == b).count());
                for j in common.min(*level)..=*level {
                    let (v, m) = fmt_item(d.rows[j], cam[j]);
                    put(row, j as u32, v, m);
                    c.labels.insert((row, j as u32), (d.rows[j], item_of(d.rows[j], cam[j]).key()));
                }
                before = Some(cam);
            }
            Some(Node::Group { level, de, .. }) => {
                let it = item_of(d.rows[*level], row_paths[*de][*level]);
                put(row, *level as u32, Value::Txt(format!("{} Total", it.text())), STRONG);
                before = None;
            }
            Some(Node::General) => put(row, 0, Value::Txt(crate::labels::label("Total general").into()), STRONG),
            None if lab > 0 => put(row, 0, Value::Txt(if kn == 1 { title(0) } else { "Total".into() }), STRONG),
            None => {}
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
                for v in 0..kn {
                    row_acc[*hc as usize * kn + v].join(&accs[k + v]);
                }
            }
        }
        for (x, (ni, k)) in columns.iter().enumerate() {
            let (ca, cb) = vc.get(*ni).map_or((0, col_paths.len().max(1)), |n| side(n, col_paths.len()));
            if !any[ca..cb].contains(&true) {
                continue;
            }
            let mut a = ACC;
            for hc in ca..cb {
                a.join(&row_acc[hc * kn + k]);
            }
            let f = d.values[*k].1;
            let v = a.value(f);
            if f == Count && a.full == 0 {
                continue;
            }
            let strong = bold || matches!(vc.get(*ni), Some(Node::General) | Some(Node::Group { folded: false, .. }));
            let fmt = (!matches!(f, Count | CountNums)).then_some(d.values[*k].0);
            put(row, (lab + x) as u32, v, Mark { bold: strong, format: fmt });
        }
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
    fn grid(c: &Calc) -> Vec<Vec<String>> {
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
        d.values = vec![(2, Sum)];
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
        d.values = vec![(2, Sum), (3, Count)];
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
        d.values = vec![(2, Average)];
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
        d.values = vec![(2, Max)];
        assert_eq!(grid(&compute(&l, &d).unwrap()), [["Máx de Ventas"], ["20"]]);
        d.values = vec![];
        d.rows = vec![1];
        assert_eq!(grid(&compute(&l, &d).unwrap()), [["Producto"], ["Kiwis"], ["Peras"], ["Uvas"], ["Total general"]]);
        d.rows = vec![9];
        assert!(compute(&l, &d).is_err());
    }
}
