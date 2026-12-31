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
pub(super) fn num_key(x: f64) -> Key {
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
    /// The same positions from the smallest value to the largest.
    sorted: OnceLock<[Vec<usize>; 2]>,
}
impl List {
    pub(super) fn new(v: Vec<Value>) -> List {
        List { v, exact: OnceLock::new(), order: OnceLock::new(), sorted: OnceLock::new() }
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
    /// The one that is equal to `x` or, if there is none, the closest one below it or above it, in whatever order
    /// they are. Of several alike, the first or the `last` one.
    pub(super) fn nearest(&self, x: &Value, below: bool, last: bool) -> Option<usize> {
        let order = |a: &Value, b: &Value| compare(a, b).unwrap_or(Ordering::Equal);
        let k = match x {
            Num(_) => 0,
            Txt(_) => 1,
            // There are only two of the others.
            _ => {
                let alike = |y: &&Value| std::mem::discriminant(*y) == std::mem::discriminant(x);
                let want = if below { Ordering::Less } else { Ordering::Greater };
                let of = |o: Ordering| {
                    let is = |y: &Value| alike(&y) && compare(y, x) == Some(o);
                    if last { self.v.iter().rposition(is) } else { self.v.iter().position(is) }
                };
                return of(Ordering::Equal).or_else(|| of(want));
            }
        };
        let sorted = self.sorted.get_or_init(|| {
            let of = |k: usize| {
                let mut p: Vec<usize> = (0..self.v.len()).filter(|i| matches!((k, &self.v[*i]), (0, Num(_)) | (1, Txt(_)))).collect();
                p.sort_by(|a, b| match (&self.v[*a], &self.v[*b]) {
                    (Num(a), Num(b)) => a.total_cmp(b),
                    (a, b) => order(a, b),
                });
                p
            };
            [of(0), of(1)]
        });
        let p = &sorted[k];
        let around = |x: &Value| (p.partition_point(|i| order(&self.v[*i], x) == Ordering::Less), p.partition_point(|i| order(&self.v[*i], x) != Ordering::Greater));
        let (mut from, mut to) = around(x);
        if from == to {
            let closest = if below { from.checked_sub(1) } else { Some(to) };
            (from, to) = around(&self.v[*p.get(closest?)?]);
        }
        // Those that differ in the last bits go one after another: each value with its own in the order of the list.
        let mut best: Option<usize> = None;
        while from < to {
            let same = |i: &usize| match (&self.v[*i], &self.v[p[from]]) {
                (Num(a), Num(b)) => a.total_cmp(b) != Ordering::Greater,
                _ => true,
            };
            let end = from + p[from..to].partition_point(same);
            let i = if last { p[end - 1] } else { p[from] };
            best = Some(best.map_or(i, |b| if last { b.max(i) } else { b.min(i) }));
            from = end;
        }
        best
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

/// A sum of fewer rows than this is made without looking for the one above.
pub(super) const SHORT: u32 = 32;
/// Most indexes of each kind: every cell written looks at all of them.
pub(super) const MOST: usize = 64;

/// Indexes of one recalculation.
#[derive(Default)]
pub struct Cache {
    lists: RefCell<HashMap<(usize, Rect), Arc<List>>>,
    pub(super) totals: totals::Totals,
    /// The numbers of a range in order.
    sorted: RefCell<HashMap<(usize, Rect), Arc<Vec<f64>>>>,
    /// The texts of a range in order.
    texts: RefCell<HashMap<(usize, Rect), Arc<Vec<Value>>>>,
    /// Ranges walked through once: the second time it pays to index them.
    walked: RefCell<std::collections::HashSet<(usize, Rect)>>,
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
        self.totals.invalidate(h, r);
        self.sorted.borrow_mut().retain(|k, _| !(k.0 == h && touches(&k.1)));
        self.texts.borrow_mut().retain(|k, _| !(k.0 == h && touches(&k.1)));
    }
    /// That cell has changed: whatever included it is no longer valid.
    pub fn invalidate(&self, (h, f, c): (usize, u32, u32)) {
        let inside = |k: &Rect| (k.0..=k.2).contains(&f) && (k.1..=k.3).contains(&c);
        let mut l = self.lists.borrow_mut();
        if !l.is_empty() {
            l.retain(|k, _| !(k.0 == h && inside(&k.1)));
        }
        self.totals.invalidate(h, Range::single(f, c));
        let mut o = self.sorted.borrow_mut();
        if !o.is_empty() {
            o.retain(|k, _| !(k.0 == h && inside(&k.1)));
        }
        let mut t = self.texts.borrow_mut();
        if !t.is_empty() {
            t.retain(|k, _| !(k.0 == h && inside(&k.1)));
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
    /// Whether that range is worth an index: it is not the first time it is walked through.
    pub(super) fn again(&self, c: &Cache, k: (usize, Rect)) -> bool {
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
        if let (None, Num(y)) = (&done, &criteria.val) {
            if let Some([less, no_more, all]) = self.rising_around(c, h, g, *y) {
                return Some(match criteria.op {
                    "<" => less,
                    "<=" => no_more,
                    ">" => all - no_more,
                    _ => all - less,
                });
            }
        }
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
