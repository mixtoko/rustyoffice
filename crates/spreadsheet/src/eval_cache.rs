//! Indexes of the ranges being searched, so that thousands of BUSCARV, COINCIDIR or
//! CONTAR.SI over the same table do not walk through all of it every time. They live for one
//! recalculation and are thrown away as soon as a cell of their range changes.
use super::*;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

type Rect = (u32, u32, u32, u32);
fn box_of(r: &Range) -> Rect {
    (r.f0, r.c0, r.f1, r.c1)
}

/// Value reduced to what matters for "is equal": texts without case and numbers with 15 digits.
#[derive(Hash, PartialEq, Eq, Clone, Debug)]
pub(super) enum Key {
    Num(u64),
    Txt(String),
    Log(bool),
    Error(u8),
}
fn num_key(x: f64) -> Key {
    // Excel compares with 15 significant digits. Whole numbers of up to 15 have no more.
    if x.abs() < 1e15 && x.trunc() == x {
        return Key::Num(if x == 0. { 0 } else { x.to_bits() });
    }
    let r: f64 = format!("{x:.14e}").parse().unwrap_or(x);
    Key::Num(if r == 0. { 0 } else { r.to_bits() })
}
pub(super) fn key(v: &Value) -> Option<Key> {
    Some(match v {
        Num(x) => num_key(*x),
        Txt(t) => Key::Txt(t.to_lowercase()),
        Log(b) => Key::Log(*b),
        Error(e) => Key::Error(*e),
        Empty => return None,
    })
}

/// A row or column being searched.
pub(super) struct List {
    pub(super) v: Vec<Value>,
    /// First and last position of each value.
    exact: OnceLock<HashMap<Key, (usize, usize)>>,
    /// Positions of the numbers and of the texts, and whether they are in ascending order.
    order: OnceLock<[(Vec<usize>, bool); 2]>,
}
impl List {
    pub(super) fn new(v: Vec<Value>) -> List {
        List { v, exact: OnceLock::new(), order: OnceLock::new() }
    }
    pub(super) fn exact(&self, x: &Value, last: bool) -> Option<usize> {
        let m = self.exact.get_or_init(|| {
            let mut m: HashMap<Key, (usize, usize)> = HashMap::with_capacity(self.v.len());
            for (i, y) in self.v.iter().enumerate() {
                if let Some(k) = key(y).filter(|_| !y.is_error()) {
                    m.entry(k).and_modify(|p| p.1 = i).or_insert((i, i));
                }
            }
            m
        });
        m.get(&key(x)?).map(|p| if last { p.1 } else { p.0 })
    }
    /// Approximate search (the largest one not above `x`) if those of its kind are in order.
    pub(super) fn approximate(&self, x: &Value) -> Option<Result<usize, u8>> {
        let k = match x {
            Num(_) => 0,
            Txt(_) => 1,
            _ => return None,
        };
        let o = self.order.get_or_init(|| {
            let de = |f: &dyn Fn(&Value) -> bool| {
                let p: Vec<usize> = (0..self.v.len()).filter(|i| f(&self.v[*i])).collect();
                let ok = p.windows(2).all(|w| compare(&self.v[w[0]], &self.v[w[1]]) != Some(Ordering::Greater));
                (p, ok)
            };
            [de(&|v| matches!(v, Num(_))), de(&|v| matches!(v, Txt(_)))]
        });
        let (p, ok) = &o[k];
        if !ok {
            return Some(self.by_halves(x));
        }
        let n = p.partition_point(|i| compare(&self.v[*i], x) != Some(Ordering::Greater));
        Some(n.checked_sub(1).map(|j| p[j]).ok_or(ND))
    }
    /// Without order there is no good answer, but there is the one the other programs give,
    /// and formulas that count on it: LOOKUP(2;1/(A1:A9<>"");A1:A9) is the last one with
    /// something. It halves the list, skipping what is of another kind.
    fn by_halves(&self, x: &Value) -> Result<usize, u8> {
        let same = |i: usize| std::mem::discriminant(x) == std::mem::discriminant(&self.v[i]);
        let (mut lo, mut hi, mut best) = (0, self.v.len(), None);
        while lo < hi {
            let middle = lo + (hi - lo - 1) / 2;
            match (middle..hi).find(|i| same(*i)) {
                None => hi = middle,
                Some(i) if compare(&self.v[i], x) == Some(Ordering::Greater) => hi = middle,
                Some(i) if compare(&self.v[i], x) == Some(Ordering::Equal) => {
                    // The last one of those that follow it and are equal.
                    let equal = |j: &usize| same(*j) && compare(&self.v[*j], x) == Some(Ordering::Equal);
                    return Ok((i..self.v.len()).take_while(equal).last().unwrap_or(i));
                }
                Some(i) => {
                    best = Some(i);
                    lo = i + 1;
                }
            }
        }
        best.ok_or(ND)
    }
}

/// What each possible value of an equality criterion matches: CONTAR.SI, SUMAR.SI…
#[derive(Default)]
pub(super) struct Group {
    pub(super) count: u64,
    pub(super) values: Vec<f64>,
    pub(super) error: Option<u8>,
    /// SUM, AVERAGE, MAX and MIN of the values, once somebody has asked for them.
    results: [OnceLock<Result<f64, u8>>; 4],
}
/// Cells (row and column) of a range with each value.
type Positions = HashMap<Key, Vec<(u32, u32)>>;
/// A sum from the top of a range down to some row, as `sum` leaves it halfway.
#[derive(Clone, Copy)]
struct Running {
    /// The first row not added yet.
    next: u32,
    sum: f64,
    rest: f64,
    count: u64,
    /// The first error found.
    error: Option<u8>,
}
/// Sheet, first row and columns of a sum that grows.
type RunningKey = (usize, u32, u32, u32);
/// A sum of fewer rows than this is made without looking for the one above.
const SHORT: u32 = 32;
/// Most indexes of each kind: every cell written looks at all of them.
const MOST: usize = 64;

/// Sheet and range of the criteria, and those of what is summed.
type GroupsKey = (usize, Rect, Option<(usize, Rect)>);

/// Indexes of one recalculation.
#[derive(Default)]
pub struct Cache {
    lists: RefCell<HashMap<(usize, Rect), Arc<List>>>,
    groups: RefCell<HashMap<GroupsKey, Arc<HashMap<Key, Group>>>>,
    /// The same for conditions of several criteria, and the numbers of a range in order.
    positions: RefCell<HashMap<(usize, Rect), Arc<Positions>>>,
    sorted: RefCell<HashMap<(usize, Rect), Arc<Vec<f64>>>>,
    /// The texts of a range in order.
    texts: RefCell<HashMap<(usize, Rect), Arc<Vec<Value>>>>,
    /// Ranges walked through once: the second time it pays to index them.
    walked: RefCell<std::collections::HashSet<(usize, Rect)>>,
    running: RefCell<HashMap<RunningKey, Running>>,
    /// Rows in use without what arrays fill, which a calculation does not change.
    rows: std::cell::Cell<Option<u32>>,
    /// The arrays that go furthest down in a range.
    tops: RefCell<HashMap<(usize, Rect), Tops>>,
}
/// The last one, and the next for when that is the one being computed.
pub(super) type Tops = [Option<Range>; 2];
impl Cache {
    pub(super) fn rows(&self, f: impl FnOnce() -> u32) -> u32 {
        self.rows.get().unwrap_or_else(|| {
            let n = f();
            self.rows.set(Some(n));
            n
        })
    }
    pub(super) fn tops(&self, h: usize, r: Range, f: impl FnOnce() -> Tops) -> Tops {
        *self.tops.borrow_mut().entry((h, box_of(&r))).or_insert_with(f)
    }
    /// The same for all the cells of a range.
    pub(crate) fn invalidate_range(&self, h: usize, r: Range) {
        self.tops.borrow_mut().clear();
        let touches = |k: &Rect| k.0 <= r.f1 && k.2 >= r.f0 && k.1 <= r.c1 && k.3 >= r.c0;
        self.lists.borrow_mut().retain(|k, _| !(k.0 == h && touches(&k.1)));
        self.groups.borrow_mut().retain(|k, _| !(k.0 == h && touches(&k.1) || k.2.is_some_and(|s| s.0 == h && touches(&s.1))));
        self.positions.borrow_mut().retain(|k, _| !(k.0 == h && touches(&k.1)));
        self.sorted.borrow_mut().retain(|k, _| !(k.0 == h && touches(&k.1)));
        self.texts.borrow_mut().retain(|k, _| !(k.0 == h && touches(&k.1)));
        self.running.borrow_mut().retain(|k, x| !(k.0 == h && k.1 <= r.f1 && x.next > r.f0 && k.2 <= r.c1 && k.3 >= r.c0));
    }
    /// That cell has changed: whatever included it is no longer valid.
    pub fn invalidate(&self, (h, f, c): (usize, u32, u32)) {
        let inside = |k: &Rect| (k.0..=k.2).contains(&f) && (k.1..=k.3).contains(&c);
        let mut l = self.lists.borrow_mut();
        if !l.is_empty() {
            l.retain(|k, _| !(k.0 == h && inside(&k.1)));
        }
        let mut g = self.groups.borrow_mut();
        if !g.is_empty() {
            g.retain(|k, _| !(k.0 == h && inside(&k.1) || k.2.is_some_and(|s| s.0 == h && inside(&s.1))));
        }
        let mut p = self.positions.borrow_mut();
        if !p.is_empty() {
            p.retain(|k, _| !(k.0 == h && inside(&k.1)));
        }
        let mut o = self.sorted.borrow_mut();
        if !o.is_empty() {
            o.retain(|k, _| !(k.0 == h && inside(&k.1)));
        }
        let mut t = self.texts.borrow_mut();
        if !t.is_empty() {
            t.retain(|k, _| !(k.0 == h && inside(&k.1)));
        }
        let mut s = self.running.borrow_mut();
        if !s.is_empty() {
            s.retain(|k, x| !(k.0 == h && (k.1..x.next).contains(&f) && (k.2..=k.3).contains(&c)));
        }
    }
}

impl<'a> Ctx<'a> {
    pub(super) fn index_of(&self, h: &Sheet) -> usize {
        self.workbook.sheets.iter().position(|x| std::ptr::eq(&**x, h)).unwrap_or_else(|| {
            // One of another workbook: it does not move while the formulas are computed.
            std::ptr::from_ref(h) as usize | 1 << (usize::BITS - 1)
        })
    }
    /// The list of a range, kept for the following formulas.
    pub(super) fn cached_list(&self, h: &Sheet, r: Range) -> Result<Arc<List>, u8> {
        let fresh = |v| Arc::new(List::new(v));
        let Some(c) = self.cache else { return Ok(fresh(self.list(h, r)?)) };
        let k = (self.index_of(h), box_of(&r));
        if let Some(l) = c.lists.borrow().get(&k) {
            self.spend(1);
            return Ok(l.clone());
        }
        let l = fresh(self.list(h, r)?);
        c.lists.borrow_mut().insert(k, l.clone());
        Ok(l)
    }
    /// Like `lookup`, but with the indexes of the list.
    pub(super) fn lookup_in(&self, x: &Value, l: &List, mode: i32, wildcards: bool, last: bool) -> Result<usize, u8> {
        if let Error(e) = x {
            return Err(*e);
        }
        let x = if *x == Empty { &Num(0.) } else { x };
        if mode > 0 && !last {
            if let Some(r) = l.approximate(x) {
                self.spend(if self.cache.is_some() { 1 } else { l.v.len() as u64 });
                return r;
            }
        }
        if self.cache.is_some() {
            let wildcard = wildcards && matches!(x, Txt(t) if t.contains(['*', '?', '~']));
            if mode == 0 && !wildcard {
                self.spend(1);
                return l.exact(x, last).ok_or(ND);
            }
        }
        if last {
            let mut v = l.v.clone();
            v.reverse();
            return self.lookup(x, &v, mode, wildcards).map(|i| l.v.len() - 1 - i);
        }
        self.lookup(x, &l.v, mode, wildcards)
    }
    /// CONTAR.SI, SUMAR.SI, PROMEDIO.SI, MAX.SI.CONJUNTO… with a single equality criterion.
    pub(super) fn fast_conditional(&self, n: &str, what: Option<&Expr>, range: &Expr, criteria: &Criterion) -> Option<R> {
        let c = self.cache?;
        if !matches!(criteria.op, "" | "=") || criteria.val == Empty || criteria.pattern.iter().any(|c| matches!(c, '*' | '?' | '~')) {
            return None;
        }
        let k = key(&criteria.val)?;
        let r = (|| {
            let (h, g) = self.range(range).ok_or(VALUE)??;
            let sum = match n {
                "COUNT" => None,
                _ => Some(self.range(what.unwrap_or(range)).ok_or(VALUE)??),
            };
            let brace = (self.index_of(h), box_of(&g), sum.map(|(h2, s)| (self.index_of(h2), box_of(&s))));
            let done = c.groups.borrow().get(&brace).cloned();
            let groups = match done {
                Some(x) => x,
                None => {
                    let mut m: HashMap<Key, Group> = HashMap::new();
                    for (f, x) in h.in_range(g) {
                        if !self.spend(1) {
                            return Err(VALUE);
                        }
                        let v = value(self.workbook, h, x);
                        let mut keys = vec![];
                        if let Txt(t) = &v {
                            if let Some((y, _)) = input::number(t, 0., false) {
                                keys.push(num_key(y));
                            }
                        }
                        keys.extend(key(&v));
                        for k in keys {
                            let e = m.entry(k).or_default();
                            e.count += 1;
                            if let Some((h2, s)) = sum {
                                match cell_value(self.workbook, h2, s.f0.saturating_add(f - g.f0), s.c0.saturating_add(x.col as u32 - g.c0)) {
                                    Num(y) if e.error.is_none() => e.values.push(y),
                                    Error(z) if e.error.is_none() => e.error = Some(z),
                                    _ => {}
                                }
                            }
                        }
                    }
                    let m = Arc::new(m);
                    c.groups.borrow_mut().insert(brace, m.clone());
                    m
                }
            };
            self.spend(1);
            let gr = groups.get(&k);
            if n == "COUNT" {
                return Ok(Num(gr.map_or(0, |x| x.count) as f64));
            }
            if let Some(e) = gr.and_then(|x| x.error) {
                return Err(e);
            }
            let Some((gr, slot)) = gr.zip(["SUM", "AVERAGE", "MAX", "MIN"].iter().position(|x| *x == n)) else {
                return self.aggregate(n, gr.map_or(&[][..], |x| &x.values));
            };
            // The same group is asked for by every row that has its value.
            let r = gr.results[slot].get_or_init(|| match self.aggregate(n, &gr.values) {
                Ok(Num(x)) => Ok(x),
                Ok(_) => Err(VALUE),
                Err(e) => Err(e),
            });
            (*r).map(Num)
        })();
        Some(r)
    }

    /// Whether that range is worth an index: it is not the first time it is walked through.
    fn again(&self, c: &Cache, k: (usize, Rect)) -> bool {
        !c.walked.borrow_mut().insert(k)
    }
    /// CONTAR.SI with «greater than» and company over the numbers of a range.
    pub(super) fn count_ordered(&self, h: &Sheet, g: Range, criteria: &Criterion) -> Option<u64> {
        let c = self.cache?;
        if !matches!(criteria.op, "<" | ">" | "<=" | ">=") {
            return None;
        }
        let k = (self.index_of(h), box_of(&g));
        match &criteria.val {
            Num(_) => {}
            Txt(t) => return self.count_texts(c, h, g, k, criteria, t),
            _ => return None,
        }
        let done = c.sorted.borrow().get(&k).cloned();
        let v = match done {
            Some(v) => v,
            None if c.sorted.borrow().len() >= MOST || !self.again(c, k) => return None,
            None => {
                let mut v = vec![];
                for (_, x) in h.in_range(g) {
                    if !self.spend(1) {
                        return None;
                    }
                    if let Num(x) = value(self.workbook, h, x) {
                        v.push(x);
                    }
                }
                // What does not compare with others has no place among them.
                if v.iter().any(|x| x.is_nan()) {
                    return None;
                }
                v.sort_by(f64::total_cmp);
                let v = Arc::new(v);
                c.sorted.borrow_mut().insert(k, v.clone());
                v
            }
        };
        self.spend(1);
        // Those that compare as smaller go first, then the equal ones (with 15 digits) and the rest.
        let up_to = |last: Ordering| v.partition_point(|x| compare(&Num(*x), &criteria.val).is_some_and(|o| o <= last)) as u64;
        let n = v.len() as u64;
        Some(match criteria.op {
            "<" => up_to(Ordering::Less),
            "<=" => up_to(Ordering::Equal),
            ">" => n - up_to(Ordering::Equal),
            _ => n - up_to(Ordering::Less),
        })
    }
    /// The same over its texts.
    fn count_texts(&self, c: &Cache, h: &Sheet, g: Range, k: (usize, Rect), criteria: &Criterion, t: &str) -> Option<u64> {
        // The lower case of a sigma depends on its place: with one, there is no order for all.
        if t.contains('Σ') {
            return None;
        }
        let done = c.texts.borrow().get(&k).cloned();
        let v = match done {
            Some(v) => v,
            None if c.texts.borrow().len() >= MOST || !self.again(c, k) => return None,
            None => {
                let mut v = vec![];
                for (_, x) in h.in_range(g) {
                    if !self.spend(1) {
                        return None;
                    }
                    match value(self.workbook, h, x) {
                        Txt(t) if t.contains('Σ') => return None,
                        x @ Txt(_) => v.push(x),
                        _ => {}
                    }
                }
                v.sort_unstable_by(|a, b| compare(a, b).unwrap_or(Ordering::Equal));
                let v = Arc::new(v);
                c.texts.borrow_mut().insert(k, v.clone());
                v
            }
        };
        self.spend(1);
        let up_to = |last: Ordering| v.partition_point(|x| compare(x, &criteria.val).is_some_and(|o| o <= last)) as u64;
        let n = v.len() as u64;
        Some(match criteria.op {
            "<" => up_to(Ordering::Less),
            "<=" => up_to(Ordering::Equal),
            ">" => n - up_to(Ordering::Equal),
            _ => n - up_to(Ordering::Less),
        })
    }
    /// Cells of the range that may meet the criterion, in order: a few more than those that do.
    /// `None` when they are not known without walking through the range.
    pub(super) fn candidates(&self, h: &Sheet, g: Range, criteria: &Criterion) -> Option<Vec<(u32, u32)>> {
        let c = self.cache?;
        if !matches!(criteria.op, "" | "=") || matches!(criteria.val, Empty | Error(_)) || criteria.pattern.iter().any(|c| matches!(c, '*' | '?' | '~')) {
            return None;
        }
        let k = (self.index_of(h), box_of(&g));
        let done = c.positions.borrow().get(&k).cloned();
        let all = match done {
            Some(x) => x,
            None if c.positions.borrow().len() >= MOST || !self.again(c, k) => return None,
            None => {
                let mut m = Positions::new();
                for (f, x) in h.in_range(g) {
                    if !self.spend(1) {
                        return None;
                    }
                    let v = value(self.workbook, h, x);
                    let at = (f - g.f0, x.col as u32 - g.c0);
                    if let Txt(t) = &v {
                        if let Some((y, _)) = input::number(t, 0., false) {
                            m.entry(num_key(y)).or_default().push(at);
                        }
                    }
                    if let Some(k) = key(&v) {
                        m.entry(k).or_default().push(at);
                    }
                }
                let m = Arc::new(m);
                c.positions.borrow_mut().insert(k, m.clone());
                m
            }
        };
        let mut keys = vec![key(&criteria.val)?];
        if let Num(x) = criteria.val {
            // Numbers that differ in the last bits are equal, and may round to another key.
            keys.extend([-5., -2.5, 2.5, 5.].map(|k| num_key(x * (1. + k * f64::EPSILON))));
        }
        let mut found = keys.iter().enumerate().filter(|(i, k)| !keys[..*i].contains(k)).filter_map(|(_, k)| all.get(k));
        let mut v = found.next().cloned().unwrap_or_default();
        let one = v.len();
        found.for_each(|x| v.extend(x));
        if v.len() > one {
            v.sort_unstable();
            v.dedup();
        }
        Some(v)
    }
    /// SUMA or CONTAR-like total of a range that starts where others did and ends further down,
    /// as in a running total: what is above is not added again. The sum and how many numbers.
    pub(super) fn running(&self, a: &[Expr]) -> Option<Result<(f64, u64), u8>> {
        let (c, [e @ Expr::R(_)]) = (self.cache?, a) else { return None };
        if matches!(e, Expr::R(r) if r.sheets().is_some()) {
            return None;
        }
        let (h, g) = self.range(e)?.ok()?;
        if g.f1 - g.f0 < SHORT {
            return None;
        }
        let k = (self.index_of(h), g.f0, g.c0, g.c1);
        let mut all = c.running.borrow_mut();
        let from = Running { next: g.f0, sum: 0., rest: 0., count: 0, error: None };
        let mut x = all.get(&k).copied().unwrap_or(from);
        if x.next > g.f1 + 1 {
            // Shorter than the last one: from the top, without losing the long one.
            return None;
        }
        for (_, y) in h.in_range(Range { f0: x.next, ..g }) {
            if !self.spend(1) {
                return None;
            }
            match value(self.workbook, h, y) {
                Error(e) if x.error.is_none() => x.error = Some(e),
                Num(y) => {
                    let t = x.sum + y;
                    x.rest += if x.sum.abs() >= y.abs() { (x.sum - t) + y } else { (y - t) + x.sum };
                    (x.sum, x.count) = (t, x.count + 1);
                }
                _ => {}
            }
        }
        x.next = g.f1 + 1;
        if all.len() >= MOST {
            // Sums of a window that moves: each one starts at a different row.
            all.clear();
        }
        all.insert(k, x);
        self.spend(1);
        Some(match x.error {
            Some(e) => Err(e),
            None => Ok((if x.rest.is_finite() { x.sum + x.rest } else { x.sum }, x.count)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cell, Row};

    #[test]
    fn number_keys_have_fifteen_digits() {
        let slow = |x: f64| format!("{x:.14e}").parse::<f64>().map(|r| if r == 0. { 0 } else { r.to_bits() }).unwrap();
        for x in [0., -0., 1., -7., 0.1 + 0.2, 1e14, 999_999_999_999_999., 1e15, 1_234_567_890_123_456., -9e15, 1e300, 1e-300, 2.5, 100_000.] {
            assert_eq!(num_key(x), Key::Num(slow(x)), "{x}");
        }
    }

    /// With and without the indexes the same cells are counted.
    #[test]
    fn counting_texts_in_order() {
        let odd = ["", "a", "A", "á", "Ab", "ab ", "ñu", "nu", "nz", "ß", "ss", "st", "_x", "1", "10", "2,5", "zeta", "Éa", "eb", "-a", "a-b", "Ω", "日本"];
        let fill = |extra: &str| {
            let mut h = Sheet::default();
            for i in 0..300 {
                h.rows.push(Row::new(i as u32, h.cells.len() as u32, None));
                h.cells.push(Cell { col: 0, style: 0, kind: crate::Kind::Blank, datum: 0, formula: false });
                h.end_row();
                h.set_value(i as u32, 0, match i % 5 {
                    0 => Num(i as f64),
                    1 => Log(i % 2 == 0),
                    2 if i == 2 => Txt(extra.into()),
                    _ => Txt(format!("{}{}", odd[i * 7 % odd.len()], if i % 3 == 0 { "x" } else { "" })),
                });
            }
            h
        };
        let l = Workbook::default();
        for (h, ordered) in [(fill("m"), true), (fill("ΑΣ"), false)] {
            let cache = Cache::default();
            for op in ["<", ">", "<=", ">="] {
                for t in odd.iter().chain(&["ΑΣ", "m", "zzz"]) {
                    let f = crate::parse::compile(&format!("COUNTIF(A1:A300,\"{op}{t}\")")).unwrap();
                    let with = |c| {
                        let mut x = Ctx::new(&l, &h, (9, 9), (9, 9));
                        x.cache = c;
                        x.compute(&f)
                    };
                    assert_eq!(with(Some(&cache)), with(None), "{op}{t}");
                }
            }
            assert_eq!(!cache.texts.borrow().is_empty(), ordered);
            let i = Ctx::new(&l, &h, (9, 9), (9, 9)).index_of(&h);
            cache.invalidate((i, 5, 0));
            assert!(cache.texts.borrow().is_empty());
        }
    }
}
