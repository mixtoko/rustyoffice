//! Indexes of the ranges being searched, so that thousands of BUSCARV, COINCIDIR or
//! CONTAR.SI over the same table do not walk through all of it every time. They live for one
//! recalculation and are thrown away as soon as a cell of their range changes.
use super::*;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;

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
    // Excel compares with 15 significant digits.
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
    exact: OnceCell<HashMap<Key, (usize, usize)>>,
    /// Positions of the numbers and of the texts, and whether they are in ascending order.
    order: OnceCell<[(Vec<usize>, bool); 2]>,
}
impl List {
    pub(super) fn new(v: Vec<Value>) -> List {
        List { v, exact: OnceCell::new(), order: OnceCell::new() }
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
}

/// Sheet and range of the criteria, and those of what is summed.
type GroupsKey = (usize, Rect, Option<(usize, Rect)>);

/// Indexes of one recalculation.
#[derive(Default)]
pub struct Cache {
    lists: RefCell<HashMap<(usize, Rect), Rc<List>>>,
    groups: RefCell<HashMap<GroupsKey, Rc<HashMap<Key, Group>>>>,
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
    }
}

impl<'a> Ctx<'a> {
    pub(super) fn index_of(&self, h: &Sheet) -> usize {
        self.workbook.sheets.iter().position(|x| std::ptr::eq(&**x, h)).unwrap_or(usize::MAX)
    }
    /// The list of a range, kept for the following formulas.
    pub(super) fn cached_list(&self, h: &Sheet, r: Range) -> Result<Rc<List>, u8> {
        let fresh = |v| Rc::new(List::new(v));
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
                    let m = Rc::new(m);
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
            self.aggregate(n, gr.map_or(&[][..], |x| &x.values))
        })();
        Some(r)
    }
}
