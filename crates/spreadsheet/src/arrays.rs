//! Formulas that fill several cells: the ones that spill (dynamic arrays) and the classic
//! `{=...}` over a fixed range. Only the first cell, the anchor, has the formula; the others
//! are plain cells with their values, which is also how the file keeps them.
use crate::functions::{strip_prefixes, tokens, Token, SPILLED};
use crate::parse::Expr;
use crate::places::Places;
use crate::{Range, Sheet, Workbook, MAX_COLS, MAX_ROWS};
use std::collections::{BTreeMap, BTreeSet};

/// Arrays of one sheet, at most.
pub(crate) const MAX_ARRAYS: usize = 100_000;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fill {
    /// It takes the cells its result needs.
    Dynamic,
    /// `{=...}`: it always has the same cells.
    Fixed,
    /// A what-if data table: it has no formula of its own that can be computed.
    Table,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Array {
    pub range: Range,
    pub fill: Fill,
    /// A dynamic one that does not fit (`#SPILL!`): rows and columns it would take. Larger than
    /// the sheet when that is not known, as in a file just read.
    pub(crate) wanted: Option<(u32, u32)>,
    /// The file does not have it like this: it was computed when it was opened.
    pub(crate) fresh: bool,
}
impl Array {
    pub(crate) fn single(f: u32, c: u32) -> Array {
        Array { range: Range::single(f, c), fill: Fill::Dynamic, wanted: None, fresh: false }
    }
    pub fn anchor(&self) -> (u32, u32) {
        (self.range.f0, self.range.c0)
    }
    pub fn is_dynamic(&self) -> bool {
        self.fill == Fill::Dynamic
    }
    pub(crate) fn alone(&self) -> bool {
        self.range.is_single()
    }
    /// The cells a blocked one is waiting for.
    pub(crate) fn wants(&self) -> Option<Range> {
        let (f, c) = self.wanted?;
        let r = self.range;
        Some(Range { f1: r.f0.saturating_add(f.max(1) - 1).min(MAX_ROWS - 1), c1: r.c0.saturating_add(c.max(1) - 1).min(MAX_COLS - 1), ..r })
    }
}

/// The arrays of a sheet, by anchor. Most sheets have none and pay only for asking.
#[derive(Clone, Debug, Default)]
pub struct Arrays {
    all: BTreeMap<(u32, u32), Array>,
    /// Ranges of those with more than one cell. They never overlap.
    places: Places,
    /// Anchors of the blocked ones.
    blocked: BTreeSet<(u32, u32)>,
    /// Cells that an array had in the file and left when it was computed on opening.
    pub(crate) left: BTreeSet<(u32, u32)>,
}
impl Arrays {
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }
    pub(crate) fn len(&self) -> usize {
        self.all.len()
    }
    pub fn at(&self, f: u32, c: u32) -> Option<&Array> {
        if self.all.is_empty() { None } else { self.all.get(&(f, c)) }
    }
    pub(crate) fn set(&mut self, p: (u32, u32), a: Option<Array>) {
        let old = match a {
            Some(a) => self.all.insert(p, a),
            None => self.all.remove(&p),
        };
        let place = |a: Option<Array>| a.filter(|a| !a.alone()).map(|a| a.range);
        let (old, new) = (place(old), place(a));
        if old != new {
            old.into_iter().for_each(|r| self.places.remove(r));
            new.into_iter().for_each(|r| self.places.insert(r));
        }
        if a.is_some_and(|a| a.wanted.is_some()) { self.blocked.insert(p) } else { self.blocked.remove(&p) };
    }
    /// Those the file does not have like this are written whole when it is saved.
    pub(crate) fn refresh(&mut self, p: (u32, u32)) {
        if let Some(a) = self.all.get_mut(&p) {
            a.fresh = true;
        }
    }
    pub fn iter(&self) -> impl Iterator<Item = &Array> {
        self.all.values()
    }
    /// Those that take more than one cell.
    pub fn wide(&self) -> impl Iterator<Item = &Array> {
        self.all.values().filter(|a| !a.alone())
    }
    /// The ranges of more than one cell that touch `r`, until one that `ok` accepts.
    pub(crate) fn touching(&self, r: Range, ok: impl FnMut(Range) -> bool) -> Option<Range> {
        self.places.find(r, ok)
    }
    pub(crate) fn blocked(&self) -> impl Iterator<Item = &Array> {
        self.blocked.iter().filter_map(|p| self.all.get(p))
    }
    /// The array this cell is part of, anchor included.
    pub fn covering(&self, f: u32, c: u32) -> Option<&Array> {
        if self.all.is_empty() {
            return None;
        }
        self.all.get(&(f, c)).or_else(|| {
            let r = self.places.find(Range::single(f, c), |_| true)?;
            self.all.get(&(r.f0, r.c0))
        })
    }
    /// The array that gives this cell its value without the cell being its anchor.
    pub fn filling(&self, f: u32, c: u32) -> Option<&Array> {
        self.covering(f, c).filter(|a| a.anchor() != (f, c))
    }
}

/// What an argument of a function accepts.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Takes {
    /// A range or an array, whole.
    Range,
    /// The same, and what is inside is computed element by element.
    Native,
    /// A single value: with several, the function is computed once for each.
    Single,
}
pub(crate) fn takes(n: &str, kind: char, i: usize) -> Takes {
    let single = match n {
        "VLOOKUP" | "HLOOKUP" => i != 1,
        "MATCH" | "XMATCH" => i != 1,
        "XLOOKUP" => i == 0 || i > 3,
        "LOOKUP" | "RANK" | "RANK.EQ" | "RANK.AVG" | "SUBTOTAL" => i == 0,
        "COUNTIF" | "SUMIF" | "AVERAGEIF" => i == 1,
        "COUNTIFS" => i % 2 == 1,
        "SUMIFS" | "AVERAGEIFS" | "MAXIFS" | "MINIFS" => i > 0 && i.is_multiple_of(2),
        "INDEX" => i > 0,
        "NETWORKDAYS" | "WORKDAY" | "NETWORKDAYS.INTL" | "WORKDAY.INTL" => i < 2,
        _ => false,
    };
    match kind {
        _ if single => Takes::Single,
        'e' => Takes::Single,
        'm' => Takes::Native,
        'r' => Takes::Range,
        d => if i < d.to_digit(10).unwrap_or(0) as usize { Takes::Range } else { Takes::Single },
    }
}

/// Walks an expression as if it were evaluated, to know which parts have several values.
struct Shapes<'a> {
    l: &'a Workbook,
    sheet: usize,
    cell: (u32, u32),
    /// Names of LET and whether they have several values.
    lets: Vec<(String, bool)>,
    /// Several values where a single one goes.
    lifts: bool,
    depth: u32,
}
impl Shapes<'_> {
    /// Rows and columns of what is surely a reference.
    fn size(&self, e: &Expr) -> Option<(u32, u32)> {
        let of = |r: Range| (r.f1 - r.f0 + 1, r.c1 - r.c0 + 1);
        match e {
            Expr::R(r) => r.sheets().is_none().then(|| of(crate::parse::bbox(&r.a, &r.b))),
            Expr::Name(n) => {
                if let Some((_, r)) = self.l.table_ref(n, self.sheet, self.cell) {
                    return Some(of(r));
                }
                let d = self.l.name(n, self.sheet)?;
                match crate::parse::parse(&d.formula)? {
                    Expr::R(r) if r.sheets().is_none() => Some(of(crate::parse::bbox(&r.a, &r.b))),
                    _ => None,
                }
            }
            _ => None,
        }
    }
    fn several(&mut self, e: &Expr) -> bool {
        self.depth += 1;
        // The parser allows less than this; only names inside names can get here.
        let r = self.depth < 1500 && self.looks(e);
        self.depth -= 1;
        r
    }
    fn single(&mut self, e: &Expr) -> bool {
        let m = self.several(e);
        self.lifts |= m;
        m
    }
    fn looks(&mut self, e: &Expr) -> bool {
        match e {
            Expr::V(_) => false,
            Expr::Matrix(m) => m.len() > 1 || m.first().is_some_and(|f| f.len() > 1),
            Expr::R(r) => (r.a.0, r.a.2) != (r.b.0, r.b.2),
            Expr::Name(n) => {
                let v = crate::eval::variable_name(n);
                if let Some(x) = self.lets.iter().rev().find(|x| x.0 == v) {
                    return x.1;
                }
                if let Some(t) = self.size(e) {
                    return t != (1, 1);
                }
                let Some(d) = self.l.name(n, self.sheet) else { return false };
                // A name computes its formula on its own.
                if self.depth > 1000 {
                    return false;
                }
                let Some(x) = crate::parse::parse(&d.formula) else { return false };
                let before = (self.lifts, self.depth);
                self.depth += 200;
                let r = self.several(&x) && !matches!(&x, Expr::F(n, _) if n == "LAMBDA");
                (self.lifts, self.depth) = before;
                r
            }
            Expr::Neg(a) | Expr::Pct(a) => self.single(a),
            Expr::Bin(_, a, b) => {
                let x = self.single(a);
                self.single(b) || x
            }
            Expr::F(n, a) => self.call(n, a),
        }
    }
    fn call(&mut self, n: &str, a: &[Expr]) -> bool {
        match n {
            "SINGLE" => {
                a.iter().for_each(|x| {
                    self.several(x);
                });
                return false;
            }
            "ANCHORARRAY" => return true,
            "LAMBDA" => return false,
            "LET" => {
                let base = self.lets.len();
                for p in a[..a.len().max(1) - 1].chunks(2) {
                    if let [Expr::Name(v), x] = p {
                        let m = self.several(x);
                        self.lets.push((crate::eval::variable_name(v), m));
                    }
                }
                let r = a.last().is_some_and(|x| self.several(x));
                self.lets.truncate(base);
                return r;
            }
            _ => {}
        }
        // What is not in the catalog is a LAMBDA with a name: only calling it tells.
        let Some((_, _, kind)) = crate::parse::signature(n) else { return true };
        let mut r = crate::eval::is_array(n);
        for (i, x) in a.iter().enumerate() {
            match takes(n, kind, i) {
                Takes::Single => r |= self.single(x),
                Takes::Range => {
                    self.several(x);
                }
                Takes::Native => {
                    let before = self.lifts;
                    self.several(x);
                    self.lifts = before;
                }
            }
        }
        let empty = |i: usize| matches!(a.get(i), None | Some(Expr::V(crate::eval::Value::Empty)));
        let zero = |i: usize| empty(i) || matches!(a.get(i), Some(Expr::V(crate::eval::Value::Num(z))) if *z == 0.);
        r | match n {
            "ROW" | "COLUMN" => {
                let m = a.first().is_some_and(|x| self.several(x));
                self.lifts |= m;
                m
            }
            "INDEX" => match a.first().map(|x| self.size(x)) {
                Some(Some((f, c))) if a.len() == 2 => (f > 1 && c > 1) || zero(1) && (f, c) != (1, 1),
                Some(Some((f, c))) => zero(1) && f > 1 || zero(2) && c > 1,
                Some(None) => zero(1) || a.len() > 2 && zero(2),
                None => false,
            },
            "OFFSET" => {
                let size = a.first().and_then(|x| self.size(x));
                let side = |i: usize, own: bool| if empty(i) { own } else { !matches!(a[i], Expr::V(crate::eval::Value::Num(x)) if x.abs() == 1.) };
                side(3, size.is_none_or(|t| t.0 > 1)) || side(4, size.is_none_or(|t| t.1 > 1))
            }
            "INDIRECT" => {
                fn has(e: &Expr) -> bool {
                    match e {
                        Expr::V(crate::eval::Value::Txt(t)) => t.contains([':', '#']),
                        Expr::Bin(_, a, b) => has(a) || has(b),
                        _ => false,
                    }
                }
                a.first().is_some_and(has)
            }
            "XLOOKUP" if a.len() > 2 => match (self.size(&a[1]), self.size(&a[2])) {
                (Some(x), Some(y)) => if x.1 == 1 { y.1 > 1 } else { y.0 > 1 },
                _ => true,
            },
            _ => false,
        }
    }
}

/// Whether a formula typed in that cell has to be computed as a dynamic array: its result may
/// have several values, or some part of it has several where a single one goes.
pub(crate) fn needs_array(l: &Workbook, sheet: usize, cell: (u32, u32), e: &Expr) -> bool {
    let mut s = Shapes { l, sheet, cell, lets: vec![], lifts: false, depth: 0 };
    // A reference to a range counts only where it is used.
    s.several(e) || s.lifts
}
/// The formula is an array function: an older version of a program wrote it without saying so.
pub(crate) fn is_array_call(f: &str) -> bool {
    let name = f.split('(').next().unwrap_or("");
    let known = |n: &str| crate::eval::is_array(n) && !crate::eval::is_legacy(n);
    known(&strip_prefixes(name).to_ascii_uppercase()) && matches!(crate::parse::parse(f), Some(Expr::F(n, _)) if known(&n))
}

/// A formula of the file with the ranges where it takes a single value marked with SINGLE, which
/// is shown as `@`: files from before arrays spilled say nothing about it.
pub(crate) fn mark_single(l: &Workbook, sheet: usize, cell: (u32, u32), f: &str) -> Option<String> {
    if !f.contains(':') && !f.contains('[') && l.names.is_empty() {
        return None;
    }
    let (e, places) = crate::parse::parse_places(f)?;
    let mut v: Vec<(usize, usize)> = vec![];
    let mut s = Shapes { l, sheet, cell, lets: vec![], lifts: false, depth: 0 };
    let mut k = 0;
    /// Goes through the references in the order they are written.
    fn walk(s: &mut Shapes, e: &Expr, single: bool, k: &mut usize, places: &[(usize, usize)], v: &mut Vec<(usize, usize)>) {
        match e {
            Expr::R(_) | Expr::Name(_) => {
                let p = places.get(*k).copied();
                *k += 1;
                if single && s.size(e).is_some_and(|t| t != (1, 1)) {
                    v.extend(p);
                }
            }
            Expr::Neg(a) | Expr::Pct(a) => walk(s, a, single, k, places, v),
            Expr::Bin(_, a, b) => {
                walk(s, a, single, k, places, v);
                walk(s, b, single, k, places, v);
            }
            Expr::F(n, a) => {
                let kind = crate::parse::signature(n).map(|x| x.2);
                for (i, x) in a.iter().enumerate() {
                    let direct = matches!(x, Expr::R(_) | Expr::Name(_));
                    let one = match kind.map(|q| takes(n, q, i)) {
                        Some(Takes::Single) => single,
                        Some(Takes::Range) => single && !direct,
                        _ => false,
                    };
                    walk(s, x, one, k, places, v);
                }
            }
            _ => {}
        }
    }
    walk(&mut s, &e, true, &mut k, &places, &mut v);
    if v.is_empty() {
        return None;
    }
    let mut o = String::with_capacity(f.len() + v.len() * 16);
    let mut at = 0;
    for (a, b) in v {
        o.push_str(f.get(at..a)?);
        o.push_str("_xlfn.SINGLE(");
        o.push_str(f.get(a..b)?);
        o.push(')');
        at = b;
    }
    o.push_str(f.get(at..)?);
    Some(o)
}
/// End of what `@` applies to when it starts in that token.
fn operand(v: &[Token], i: usize) -> Option<usize> {
    let closing = |i: usize| {
        let mut n = 0;
        (i..v.len()).find(|k| {
            n += (v[*k] == Token::Op("(")) as i32 - (v[*k] == Token::Op(")")) as i32;
            n == 0
        })
    };
    let word = |i: usize| matches!(v.get(i), Some(Token::Ident(_) | Token::Num(_)));
    let mut j = match v.get(i)? {
        Token::Op("(") => return Some(closing(i)? + 1),
        Token::Ident(t) if t.ends_with('!') => i + 1,
        _ => i,
    };
    if !word(j) {
        return None;
    }
    j = if v.get(j + 1) == Some(&Token::Op("(")) {
        closing(j + 1)? + 1
    } else if v.get(j + 1) == Some(&Token::Op(":")) && word(j + 2) {
        j + 3
    } else {
        j + 1
    };
    Some(j + (v.get(j) == Some(&Token::Op(SPILLED))) as usize)
}
/// `@A1:A5` and `A1#`, as typed, with the functions that the file has for them.
pub(crate) fn without_signs(f: &str) -> String {
    let v = tokens(f);
    let (mut open, mut close) = (vec![0u32; v.len() + 1], vec![0u32; v.len() + 1]);
    let mut left_out = vec![false; v.len()];
    for (i, x) in v.iter().enumerate() {
        match x {
            Token::Op("@") => {
                let Some(e) = operand(&v, i + 1) else { continue };
                // Of a single cell there is nothing to choose.
                if e == i + 2 && matches!(v[i + 1], Token::Ident(t) if crate::functions::ref_a1(t).is_some()) {
                    left_out[i] = true;
                } else {
                    close[e] += 1;
                }
            }
            Token::Op(SPILLED) if i > 0 => {
                let sheet = i > 1 && matches!(v[i - 2], Token::Ident(t) if t.ends_with('!'));
                open[i - 1 - sheet as usize] += 1;
            }
            _ => {}
        }
    }
    let mut o = String::with_capacity(f.len() + 32);
    for (i, x) in v.iter().enumerate() {
        (0..close[i]).for_each(|_| o.push(')'));
        (0..open[i]).for_each(|_| o.push_str("_xlfn.ANCHORARRAY("));
        match x {
            Token::Op("@") if left_out[i] => {}
            Token::Op("@") if operand(&v, i + 1).is_some() => o.push_str("_xlfn.SINGLE("),
            Token::Op(SPILLED) => o.push(')'),
            x => o.push_str(x.text()),
        }
    }
    (0..close[v.len()]).for_each(|_| o.push(')'));
    o
}
/// Names of functions as Excel writes them. IFERROR, SUMIFS and others have no
/// prefix, but files that were an XLS may bring them with it, and Excel does not know them so.
/// LibreOffice does not know `_xlfn.SINGLE` nor `_xlfn.ANCHORARRAY`: it writes them in lower
/// case, and with the error they give there.
pub(crate) fn known_names(f: String) -> String {
    let f = if f.contains(PREFIX) { without_needless(&f).unwrap_or(f) } else { f };
    if !f.contains("_xlfn.anchorarray(") && !f.contains("_xlfn.single(") {
        return f;
    }
    f.replace("_xlfn.anchorarray(", "_xlfn.ANCHORARRAY(").replace("_xlfn.single(", "_xlfn.SINGLE(")
}
const PREFIX: &str = "_xlfn.";
/// The formula without the prefixes that should not be there; `None` if it has none of them.
fn without_needless(f: &str) -> Option<String> {
    use ooxml::without_needless_prefix as needless;
    // Most have only prefixes that are needed: seen without cutting them in pieces.
    f.match_indices(PREFIX).find(|(i, _)| {
        // As far as the longest of those names goes: there may be thousands of prefixes.
        let k = f.as_bytes()[*i..].iter().take(32).position(|b| *b == b'(');
        k.is_some_and(|k| needless(&f[*i..i + k]).is_some())
    })?;
    let v = tokens(f);
    let mut o = String::with_capacity(f.len());
    for (i, x) in v.iter().enumerate() {
        match x {
            Token::Ident(t) if v.get(i + 1) == Some(&Token::Op("(")) => o.push_str(needless(t).unwrap_or(t)),
            x => o.push_str(x.text()),
        }
    }
    Some(o)
}
/// The other way round, to show it. `None`: it has none of those functions.
pub(crate) fn with_signs(f: &str) -> Option<String> {
    if !f.contains("SINGLE(") && !f.contains("ANCHORARRAY(") {
        return None;
    }
    Some(signs(f, "@"))
}
/// Without the SINGLE that a formula of a single value does not need.
fn unmark_single(f: &str) -> String {
    signs(f, "")
}
/// Changes SINGLE for `at`, and ANCHORARRAY for its sign when there is one.
fn signs(f: &str, at: &str) -> String {
    let v = tokens(f);
    let mut o = String::with_capacity(f.len());
    // What closes each open parenthesis.
    let mut open: Vec<&str> = vec![];
    let mut skip = false;
    for (i, x) in v.iter().enumerate() {
        let call = |n: &str| matches!(x, Token::Ident(t) if v.get(i + 1) == Some(&Token::Op("(")) && strip_prefixes(t).eq_ignore_ascii_case(n));
        match x {
            _ if std::mem::take(&mut skip) => {}
            x if call("SINGLE") => {
                o.push_str(at);
                skip = true;
                // An operation keeps its parentheses.
                let simple = v.get(i + 2) != Some(&Token::Op("(")) && operand(&v, i + 2).is_some_and(|e| v.get(e) == Some(&Token::Op(")")));
                if !simple {
                    o.push('(');
                }
                let _ = x;
                open.push(if simple { "" } else { ")" });
            }
            x if !at.is_empty() && call("ANCHORARRAY") => {
                let _ = x;
                skip = true;
                open.push(SPILLED);
            }
            Token::Op("(") => {
                open.push(")");
                o.push('(');
            }
            Token::Op(")") => o.push_str(open.pop().unwrap_or(")")),
            x => o.push_str(x.text()),
        }
    }
    o
}
/// How a formula typed in a cell is kept: its text and whether it is a dynamic array.
pub(crate) fn classify(l: &Workbook, sheet: usize, cell: (u32, u32), f: String) -> (String, bool) {
    let Some(e) = crate::parse::parse(&f) else { return (f, false) };
    if needs_array(l, sheet, cell, &e) {
        return (f, true);
    }
    if !f.contains("SINGLE(") {
        return (f, false);
    }
    // `=@A1:A5` has always been written as `=A1:A5`.
    let plain = unmark_single(&f);
    if mark_single(l, sheet, cell, &plain).as_deref() == Some(&f) { (plain, false) } else { (f, true) }
}

impl Sheet {
    /// The array of that cell, if it is part of one.
    pub fn array(&self, f: u32, c: u32) -> Option<&Array> {
        self.arrays.covering(f, c)
    }
    /// What an array would run into if it took `r`, leaving out the cells it already has.
    pub(crate) fn obstacle(&self, own: Range, r: Range) -> bool {
        let anchor = (own.f0, own.c0);
        crate::areas::intersect(r, own) != Some(r)
            && (self.in_range(r).any(|(f, c)| (c.kind != crate::Kind::Blank || c.formula) && !own.contains(f, c.col as u32))
                || self.arrays.touching(r, |a| (a.f0, a.c0) != anchor).is_some()
                || self.merged.iter().any(|m| crate::areas::intersect(*m, r).is_some())
                || self.pivots.iter().any(|m| crate::areas::intersect(*m, r).is_some())
                || self.tables.iter().any(|t| crate::areas::intersect(t.range, r).is_some()))
    }
    /// Last row (excluded) with something that was not put there by an array.
    pub(crate) fn rows_in_use(&self) -> u32 {
        if self.arrays.is_empty() {
            return self.used.0;
        }
        // The cells of an array come one after the other.
        let mut last: Option<Range> = None;
        let own = |f: u32, c: &crate::Cell, last: &mut Option<Range>| {
            let c = c.col as u32;
            if !last.is_some_and(|r| r.contains(f, c) && (f, c) != (r.f0, r.c0)) {
                *last = self.arrays.filling(f, c).map(|a| a.range);
            }
            last.is_none()
        };
        let row = (0..self.rows.len()).rev().find(|i| self.row_range(*i).iter().any(|c| c.kind != crate::Kind::Blank && own(self.rows[*i].num, c, &mut last)));
        row.map_or(0, |i| self.rows[i].num + 1)
    }
}
