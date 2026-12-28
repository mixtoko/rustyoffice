//! From formula text (in English, as in the file) to an expression.
use crate::eval::Value;
use crate::functions::{tokens, ref_a1, Token};
use crate::{Workbook, Range, MAX_COLS, MAX_ROWS};

const MAX_FORMULA: usize = 8_192;

/// Corner of a reference: column, absolute, row, absolute.
pub(crate) type Corner = (u32, bool, u32, bool);
#[derive(Clone, Debug, PartialEq)]
pub struct CellRef {
    /// Name of the sheet; without it, the formula's own sheet. The same cells of several are
    /// `Jan:Dec`: a sheet cannot have a colon in its name.
    pub(crate) sheet: Option<Box<str>>,
    pub(crate) a: Corner,
    pub(crate) b: Corner,
}
impl CellRef {
    /// The first and last sheet, if it reads from one to another.
    pub(crate) fn sheets(&self) -> Option<(&str, &str)> {
        self.sheet.as_deref().filter(|n| !n.starts_with('['))?.split_once(':')
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    V(Value),
    R(CellRef),
    /// Defined name or table reference.
    Name(String),
    Neg(Box<Expr>),
    Pct(Box<Expr>),
    Bin(&'static str, Box<Expr>, Box<Expr>),
    F(String, Vec<Expr>),
    Matrix(Vec<Vec<Value>>),
}

/// Minimum, maximum and kind of arguments (see `catalog`).
pub(crate) fn signature(n: &str) -> Option<(usize, usize, char)> {
    match n {
        // The operators `@` and `#`, which the file writes as functions.
        "SINGLE" | "ANCHORARRAY" => Some((1, 1, 'r')),
        // The operators between references: a range, what two share, and several areas.
        ":" | " " => Some((2, 2, 'r')),
        "," => Some((2, 255, 'r')),
        _ => crate::catalog::by_en_name(n).map(|f| (f.min, f.max, f.kind)),
    }
}

/// A number of a formula. One too big for a cell (`1E399`) is the error it would give.
fn number(n: &str, negative: bool) -> Option<Value> {
    let x: f64 = n.parse().ok()?;
    Some(if x.is_finite() { Value::Num(if negative { -x } else { x }) } else { Value::Error(crate::eval::NUM) })
}

struct Parser<'a> {
    v: Vec<Token<'a>>,
    i: usize,
    depth: usize,
    ops: usize,
    /// Tokens (first, and the one after the last) of each reference and name, in order.
    places: Option<Vec<(usize, usize)>>,
}

/// `$A` or `A`: column and whether it is absolute.
pub(crate) fn col_a1(t: &str) -> Option<(u32, bool)> {
    let r = t.strip_prefix('$').unwrap_or(t);
    if r.is_empty() || r.len() > 3 || !r.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    Some((crate::cell_ref(&format!("{r}1"))?.1, r.len() != t.len()))
}
pub(crate) fn a1_row(t: &str) -> Option<(u32, bool)> {
    let r = t.strip_prefix('$').unwrap_or(t);
    if r.is_empty() || r.len() > 7 || !r.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: u32 = r.parse().ok()?;
    (1..=MAX_ROWS).contains(&n).then(|| (n - 1, r.len() != t.len()))
}
/// Removes the quotes and the `!` from a sheet name.
pub(crate) fn sheet_name(t: &str) -> String {
    let t = t.strip_suffix('!').unwrap_or(t);
    match t.strip_prefix('\'').and_then(|t| t.strip_suffix('\'')) {
        Some(t) => t.replace("''", "'"),
        None => t.into(),
    }
}

fn text<'a>(f: &Token<'a>) -> Option<&'a str> {
    match f {
        Token::Ident(t) | Token::Num(t) => Some(t),
        _ => None,
    }
}
/// Reference that starts at token `i`, and how many tokens it takes (not counting the sheet).
pub(crate) fn read_ref(v: &[Token], i: usize) -> Option<(Corner, Corner, usize)> {
    let a = text(v.get(i)?)?;
    let two = v.get(i + 1) == Some(&Token::Op(":"));
    let b = v.get(i + 2).and_then(text).filter(|_| two);
    if let Some(p) = ref_a1(a) {
        return Some(match b.and_then(ref_a1) {
            Some(q) => (p, q, 3),
            None => (p, p, 1),
        });
    }
    let b = b?;
    if let (Some(p), Some(q)) = (col_a1(a), col_a1(b)) {
        return Some(((p.0, p.1, 0, true), (q.0, q.1, MAX_ROWS - 1, true), 3));
    }
    let (p, q) = (a1_row(a)?, a1_row(b)?);
    Some(((0, true, p.0, p.1), (MAX_COLS - 1, true, q.0, q.1), 3))
}

pub(crate) fn unprefixed(n: &str) -> String {
    crate::functions::strip_prefixes(n).to_ascii_uppercase()
}

impl<'a> Parser<'a> {
    fn place(&mut self, p: (usize, usize)) {
        if let Some(v) = &mut self.places {
            v.push(p);
        }
    }
    fn op(&self) -> Option<&'a str> {
        match self.v.get(self.i) {
            Some(Token::Op(o)) => Some(o),
            _ => None,
        }
    }
    /// Takes the other end of a range that lost one, as in `#REF!:B2`: all of it is lost. `cell`: whether that
    /// end may be a cell, because it was the first one that was lost.
    fn lost_end(&mut self, cell: bool) -> bool {
        let there = self.op() == Some(":")
            && match self.v.get(self.i + 1) {
                Some(Token::Error(e)) => e.eq_ignore_ascii_case("#REF!"),
                Some(Token::Ident(t)) => cell && ref_a1(t).is_some() && self.v.get(self.i + 2) != Some(&Token::Op("(")),
                _ => false,
            };
        if there {
            self.i += 2;
        }
        there
    }
    fn takes(&mut self, o: &str) -> Option<()> {
        (self.op() == Some(o)).then(|| self.i += 1)
    }
    fn level(&mut self, n: usize) -> Option<Expr> {
        const N: [&[&'static str]; 5] = [&["=", "<>", "<", ">", "<=", ">="], &["&"], &["+", "-"], &["*", "/"], &["^"]];
        if n == N.len() {
            return self.unary();
        }
        let mut a = self.level(n + 1)?;
        while let Some(o) = self.op().and_then(|o| N[n].iter().find(|x| **x == o).copied()) {
            self.i += 1;
            // Each chained operator is one more level when evaluating.
            self.ops += 1;
            if self.ops > 1000 {
                return None;
            }
            a = Expr::Bin(o, a.into(), self.level(n + 1)?.into());
        }
        Some(a)
    }
    fn unary(&mut self) -> Option<Expr> {
        self.depth += 1;
        if self.depth > 64 {
            return None;
        }
        let r = if self.takes("-").is_some() {
            Expr::Neg(self.unary()?.into())
        } else if self.takes("+").is_some() {
            self.unary()?
        } else {
            let mut a = self.reference()?;
            // A function just written, called at once: LAMBDA(x;x+1)(5).
            while matches!(a, Expr::F(..)) && self.takes("(").is_some() {
                let mut v = vec![a];
                v.append(&mut self.args()?);
                a = Expr::F("()".into(), v);
                self.ops += 1;
                if self.ops > 1000 {
                    return None;
                }
            }
            while self.takes("%").is_some() {
                a = Expr::Pct(a.into());
            }
            a
        };
        self.depth -= 1;
        Some(r)
    }
    /// An atom with the operators between references, which bind tighter than any other:
    /// `A1:INDEX(…)` and, without anything in between, what both share.
    fn reference(&mut self) -> Option<Expr> {
        let is_ref = |e: &Expr| matches!(e, Expr::R(_) | Expr::Name(_)) || da_ref(e);
        let mut a = self.corner()?;
        // Whole rows begin with a number: `A:A 3:3`.
        while is_ref(&a) && match self.v.get(self.i) {
            Some(Token::Ident(_)) => true,
            Some(Token::Num(_)) => read_ref(&self.v, self.i).is_some(),
            _ => false,
        } {
            a = Expr::F(" ".into(), vec![a, self.corner().filter(is_ref)?]);
            self.chained()?;
        }
        Some(a)
    }
    fn corner(&mut self) -> Option<Expr> {
        let is_ref = |e: &Expr| matches!(e, Expr::R(_) | Expr::Name(_)) || da_ref(e);
        let mut a = self.atom()?;
        while is_ref(&a) && self.takes(":").is_some() {
            a = Expr::F(":".into(), vec![a, self.atom().filter(is_ref)?]);
            self.chained()?;
        }
        Some(a)
    }
    fn chained(&mut self) -> Option<()> {
        self.ops += 1;
        (self.ops <= 1000).then_some(())
    }
    fn constant(&mut self) -> Option<Value> {
        let neg = self.takes("-").is_some();
        let v = match self.v.get(self.i)? {
            Token::Num(n) => number(n, neg)?,
            _ if neg => return None,
            Token::Str(s) => string(s)?,
            Token::Error(e) => Value::Error(crate::ERRORS.iter().position(|x| x.0.eq_ignore_ascii_case(e))? as u8),
            Token::Ident(t) if t.eq_ignore_ascii_case("TRUE") => Value::Log(true),
            Token::Ident(t) if t.eq_ignore_ascii_case("FALSE") => Value::Log(false),
            _ => return None,
        };
        self.i += 1;
        Some(v)
    }
    /// Arguments of a call whose parenthesis is already open.
    fn args(&mut self) -> Option<Vec<Expr>> {
        let mut a = vec![];
        if self.takes(")").is_none() {
            loop {
                // An empty argument counts: SI(A1;;3).
                a.push(if matches!(self.op(), Some("," | ")")) { Expr::V(Value::Empty) } else { self.level(0)? });
                if self.takes(",").is_none() {
                    break;
                }
            }
            self.takes(")")?;
        }
        Some(a)
    }
    fn atom(&mut self) -> Option<Expr> {
        if let Some((first, last, k)) = crate::sheet_span::span(&self.v, self.i) {
            let (a, b, n) = read_ref(&self.v, self.i + k)?;
            self.place((self.i, self.i + k + n));
            self.i += k + n;
            return Some(Expr::R(CellRef { sheet: Some(format!("{first}:{last}").into()), a, b }));
        }
        if let Some((a, b, n)) = read_ref(&self.v, self.i).filter(|r| self.v.get(self.i + r.2) != Some(&Token::Op("("))) {
            self.place((self.i, self.i + n));
            self.i += n;
            if self.lost_end(false) {
                self.places.as_mut().map(|v| v.pop());
                return Some(Expr::V(Value::Error(crate::eval::REF)));
            }
            return Some(Expr::R(CellRef { sheet: None, a, b }));
        }
        let f = *self.v.get(self.i)?;
        self.i += 1;
        Some(match f {
            Token::Num(n) => Expr::V(number(n, false)?),
            Token::Str(s) => Expr::V(string(s)?),
            Token::Error(e) => {
                let e = e.to_ascii_uppercase();
                let e = crate::ERRORS.iter().position(|x| x.0 == e)? as u8;
                if e == crate::eval::REF {
                    self.lost_end(true);
                }
                Expr::V(Value::Error(e))
            }
            Token::Op(o) if o == "(" => {
                let mut e = self.level(0)?;
                if self.op() == Some(",") {
                    // Several areas in one argument.
                    let mut areas = vec![e];
                    while self.takes(",").is_some() {
                        areas.push(self.level(0)?);
                    }
                    if !areas.iter().all(|e| matches!(e, Expr::R(_) | Expr::Name(_)) || da_ref(e)) {
                        return None;
                    }
                    e = Expr::F(",".into(), areas);
                }
                self.takes(")")?;
                e
            }
            Token::Op(o) if o == "{" => {
                let mut m = vec![vec![]];
                loop {
                    let c = self.constant()?;
                    m.last_mut()?.push(c);
                    if self.takes(",").is_some() {
                        continue;
                    }
                    if self.takes(";").is_none() {
                        break;
                    }
                    m.push(vec![]);
                }
                self.takes("}")?;
                let n = m[0].len();
                if m.iter().any(|f| f.len() != n) {
                    return None;
                }
                Expr::Matrix(m)
            }
            Token::Op(_) => return None,
            Token::Ident(t) if t.ends_with('!') => {
                // Several sheets at once, or a name of another workbook.
                if t.contains(['[', ':']) && crate::books::split(&sheet_name(t)).is_none() {
                    return None;
                }
                if matches!(self.v.get(self.i), Some(Token::Error(_))) {
                    self.i += 1;
                    self.lost_end(true);
                    return Some(Expr::V(Value::Error(crate::eval::REF)));
                }
                let (a, b, n) = read_ref(&self.v, self.i)?;
                self.place((self.i - 1, self.i + n));
                self.i += n;
                if self.lost_end(false) {
                    self.places.as_mut().map(|v| v.pop());
                    return Some(Expr::V(Value::Error(crate::eval::REF)));
                }
                Expr::R(CellRef { sheet: Some(sheet_name(t).into()), a, b })
            }
            Token::Ident(t) => {
                if self.takes("(").is_some() {
                    let a = self.args()?;
                    return Some(Expr::F(unprefixed(t), a));
                }
                match t.to_ascii_uppercase().as_str() {
                    "TRUE" => Expr::V(Value::Log(true)),
                    "FALSE" => Expr::V(Value::Log(false)),
                    _ => {
                        self.place((self.i - 1, self.i));
                        Expr::Name(t.into())
                    }
                }
            }
        })
    }
}
fn string(s: &str) -> Option<Value> {
    (s.len() > 1 && s.ends_with('"')).then(|| Value::Txt(s[1..s.len() - 1].replace("\"\"", "\"")))
}

/// Only the grammar: it may contain functions that cannot be computed.
pub fn parse(f: &str) -> Option<Expr> {
    parse_with(f, None).map(|x| x.0)
}
/// The same with the bytes where each reference and each name is, in the order of the text.
pub(crate) fn parse_places(f: &str) -> Option<(Expr, Vec<(usize, usize)>)> {
    let (e, v, places) = parse_with(f, Some(vec![]))?;
    // The tokens are borrowed from `f`.
    let at = |t: &Token| (t.text().as_ptr() as usize).checked_sub(f.as_ptr() as usize);
    let places = places.into_iter().map(|(a, b)| Some((at(v.get(a)?)?, v.get(b.checked_sub(1)?).and_then(|t| Some(at(t)? + t.text().len()))?))).collect::<Option<_>>()?;
    Some((e, places))
}
type Parsed<'a> = (Expr, Vec<Token<'a>>, Vec<(usize, usize)>);
fn parse_with<'a>(f: &'a str, places: Option<Vec<(usize, usize)>>) -> Option<Parsed<'a>> {
    if f.len() > MAX_FORMULA && f.chars().take(MAX_FORMULA + 1).count() > MAX_FORMULA {
        return None;
    }
    let v = tokens(f.trim_start_matches('='))
        .into_iter()
        .filter(|x| !matches!(x, Token::Op(o) if o.trim().is_empty()))
        .collect();
    let mut a = Parser { v, i: 0, depth: 0, ops: 0, places };
    let e = a.level(0)?;
    (a.i == a.v.len()).then_some((e, a.v, a.places.unwrap_or_default()))
}

/// Functions that return a reference.
pub(crate) fn da_ref(e: &Expr) -> bool {
    matches!(e, Expr::F(n, _) if matches!(n.as_str(), "INDEX" | "OFFSET" | "INDIRECT" | "ANCHORARRAY" | ":" | " "))
}
/// A range where a single value goes is an array formula: it cannot be computed.
fn valid(e: &Expr, matrix: bool) -> bool {
    match e {
        Expr::V(_) | Expr::Name(_) => true,
        Expr::R(r) => matrix || r.a == r.b,
        Expr::Matrix(_) => matrix,
        Expr::Neg(a) | Expr::Pct(a) => valid(a, matrix),
        Expr::Bin(_, a, b) => valid(a, matrix) && valid(b, matrix),
        Expr::F(n, a) => {
            // What is not in the catalog may be a LAMBDA with a name: evaluating it will tell.
            let Some((min, max, kind)) = signature(n) else { return a.iter().all(|x| valid(x, true)) };
            if kind == 'x' {
                return false;
            }
            let only_ref = matches!(n.as_str(), "ROW" | "COLUMN" | "ISFORMULA" | "COUNTBLANK" | "OFFSET" | "ANCHORARRAY");
            let even_pages = matches!(n.as_str(), "COUNTIF" | "COUNTIFS" | "SUMIF" | "SUMIFS" | "AVERAGEIF" | "AVERAGEIFS" | "MAXIFS" | "MINIFS");
            (min..=max).contains(&a.len())
                && a.iter().enumerate().all(|(i, x)| {
                    let range = match kind {
                        'r' | 'm' => true,
                        'e' => false,
                        d => i < d.to_digit(10).unwrap_or(0) as usize,
                    };
                    // One whose cells were removed gives its error.
                    let is_ref = matches!(x, Expr::R(_) | Expr::Name(_) | Expr::V(Value::Error(crate::eval::REF))) || da_ref(x);
                    if (only_ref && i == 0 || even_pages && i == 0) && !is_ref {
                        return false;
                    }
                    match x {
                        Expr::R(_) | Expr::Matrix(_) if range => true,
                        _ => valid(x, kind == 'm' || matrix),
                    }
                })
        }
    }
}

/// `None` if it uses something that cannot be computed.
pub fn compile(f: &str) -> Option<Expr> {
    parse(f).filter(|e| valid(e, false))
}
/// For a formula in a cell, of any kind: the ranges where a single value goes give one per
/// cell in an array formula, and in the rest the one in the row or column of the cell.
pub fn compile_cell(f: &str) -> Option<Expr> {
    parse(f).filter(|e| valid(e, true))
}

/// Cells a formula depends on, even if it cannot be computed.
#[derive(Default, Debug, PartialEq)]
pub struct Deps {
    pub(crate) ranges: Vec<(usize, Corner, Corner)>,
    /// The same of all the sheets from one to another.
    pub(crate) spans: Vec<(usize, usize, Corner, Corner)>,
    /// Uses something that changes from one row to another without being a relative reference.
    pub(crate) row: bool,
    /// Cannot be known: it depends on any change.
    pub always: bool,
    /// Reads what a defined name says, which does not move with the cell.
    pub(crate) named: bool,
    /// Defined names already followed because they are called as functions.
    called: Vec<String>,
}
pub(crate) fn bbox(a: &Corner, b: &Corner) -> Range {
    Range { f0: a.2.min(b.2), c0: a.0.min(b.0), f1: a.2.max(b.2), c1: a.0.max(b.0) }
}
/// Token of a simple formula, borrowed from its text.
#[derive(Clone, Copy, PartialEq)]
enum Piece<'a> {
    Ident(&'a str),
    Num(&'a str),
    Op(u8),
}
/// The tokens of a formula made only of references on its own sheet, numbers, operators and
/// functions, without allocating; `None` for anything else (names, other sheets...).
/// Tokens follow `functions::tokens`, so `deps` finds the same.
fn pieces(f: &str) -> Option<Vec<Piece<'_>>> {
    let b = f.as_bytes();
    let mut v = Vec::with_capacity(8);
    let mut i = 0;
    while i < b.len() {
        let begin = i;
        let x = b[i];
        if x.is_ascii_digit() || x == b'.' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit()) {
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                i += 1;
            }
            if matches!(b.get(i), Some(b'E' | b'e')) {
                let s = matches!(b.get(i + 1), Some(b'+' | b'-')) as usize;
                if b.get(i + 1 + s).is_some_and(|d| d.is_ascii_digit()) {
                    i += 1 + s;
                    while i < b.len() && b[i].is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            v.push(Piece::Num(&f[begin..i]));
        } else if x.is_ascii_alphabetic() || matches!(x, b'_' | b'$' | b'\\') {
            while i < b.len() && (b[i].is_ascii_alphanumeric() || matches!(b[i], b'_' | b'$' | b'.' | b'\\')) {
                i += 1;
            }
            if matches!(b.get(i), Some(b'[' | b'!')) {
                return None;
            }
            v.push(Piece::Ident(&f[begin..i]));
        } else if x == b'"' {
            // A text, where one written twice is one of its own. It reads nothing.
            i += 1;
            while i < b.len() && (b[i] != b'"' || b.get(i + 1) == Some(&b'"')) {
                i += 1 + (b[i] == b'"') as usize;
            }
            i = (i + 1).min(b.len());
            v.push(Piece::Op(b'"'));
        } else if x.is_ascii() && !matches!(x, b'"' | b'\'' | b'#' | b'[' | b']' | b'{' | b'}' | b'!' | b'@') && !x.is_ascii_alphanumeric() {
            i += 1;
            if !x.is_ascii_whitespace() {
                v.push(Piece::Op(x));
            }
        } else {
            return None;
        }
    }
    Some(v)
}
/// `deps` for simple formulas, which are most of them, at a fraction of the cost.
fn simple_deps(sheet: usize, f: &str, names: bool, d: &mut Deps) -> Option<()> {
    let v = pieces(f)?;
    fn text<'a>(p: Option<&Piece<'a>>) -> Option<&'a str> {
        match p {
            Some(Piece::Ident(t) | Piece::Num(t)) => Some(t),
            _ => None,
        }
    }
    let mut ranges = vec![];
    let mut i = 0;
    while i < v.len() {
        if let Piece::Ident(t) = v[i] {
            if v.get(i + 1) == Some(&Piece::Op(b'(')) {
                if matches!(unprefixed(t).as_str(), "OFFSET" | "INDIRECT" | "CELL" | "GETPIVOTDATA") || names && signature(&unprefixed(t)).is_none() {
                    return None;
                }
                i += 1;
                continue;
            }
        }
        if v[i] == Piece::Op(b':') {
            // Between something other than two cells.
            return None;
        }
        let Some(a) = text(v.get(i)) else {
            i += 1;
            continue;
        };
        let b = text(v.get(i + 2)).filter(|_| v.get(i + 1) == Some(&Piece::Op(b':')));
        if let Some(p) = ref_a1(a) {
            match b.and_then(ref_a1) {
                Some(q) => (ranges.push((sheet, p, q)), i += 3),
                None => (ranges.push((sheet, p, p)), i += 1),
            };
        } else if let Some((p, q)) = b.and_then(|b| Some((col_a1(a)?, col_a1(b)?))) {
            ranges.push((sheet, (p.0, p.1, 0, true), (q.0, q.1, MAX_ROWS - 1, true)));
            i += 3;
        } else if let Some((p, q)) = b.and_then(|b| Some((a1_row(a)?, a1_row(b)?))) {
            ranges.push((sheet, (0, true, p.0, p.1), (MAX_COLS - 1, true, q.0, q.1)));
            i += 3;
        } else if matches!(v[i], Piece::Num(_)) {
            i += 1;
        } else {
            // A name, TRUE, a table...: the full analysis knows.
            return None;
        }
    }
    d.ranges.extend(ranges);
    Some(())
}

pub fn deps(l: &Workbook, sheet: usize, cell: (u32, u32), f: &str, depth: usize, d: &mut Deps) {
    if simple_deps(sheet, f, !l.names.is_empty(), d).is_none() {
        all_deps(l, sheet, cell, f, depth, d);
    }
    if adds_beside(f.as_bytes()) {
        resized(l, sheet, f, d);
    }
}
/// Whether the function that adds what is beside its criterion may be there, or its average.
fn adds_beside(b: &[u8]) -> bool {
    b.len() > 12 && b.windows(3).any(|x| x[2] == b'(' && x[1] & 0xDF == b'F' && x[0] & 0xDF == b'I') && {
        let is = |t: &[u8]| b.windows(t.len()).any(|x| x.eq_ignore_ascii_case(t));
        is(b"SUMIF(") || is(b"AVERAGEIF(")
    }
}
/// SUMIF and AVERAGEIF add as many cells as they compare, from the first one of those they are told.
fn resized(l: &Workbook, sheet: usize, f: &str, d: &mut Deps) {
    let v: Vec<Token> = tokens(f).into_iter().filter(|x| !matches!(x, Token::Op(o) if o.trim().is_empty())).collect();
    // The cells that an argument from token `i` is, if it is nothing else.
    let cells = |v: &[Token], mut i: usize, ends: &str| {
        let mut h = Some(sheet);
        if let Some(Token::Ident(t)) = v.get(i).filter(|t| matches!(t, Token::Ident(t) if t.ends_with('!'))) {
            h = l.sheet_index(&sheet_name(t));
            i += 1;
        }
        let (a, b, n) = read_ref(v, i)?;
        matches!(v.get(i + n), Some(Token::Op(o)) if ends.contains(o)).then_some((h?, a, b))
    };
    for i in 0..v.len() {
        if !(matches!(&v[i], Token::Ident(t) if matches!(unprefixed(t).as_str(), "SUMIF" | "AVERAGEIF")) && v.get(i + 1) == Some(&Token::Op("("))) {
            continue;
        }
        let Some((_, a, b)) = cells(&v, i + 2, ",") else { continue };
        // The third argument.
        let (mut depth, mut commas) = (0, 0);
        let third = v.iter().enumerate().skip(i + 2).find_map(|(k, t)| {
            match t {
                Token::Op("(" | "{") => depth += 1,
                Token::Op(")" | "}") => depth -= 1,
                Token::Op(",") if depth == 0 => commas += 1,
                _ => {}
            }
            (depth < 0 || commas == 2).then_some(k + 1)
        });
        let Some(k) = third.filter(|_| commas == 2) else { continue };
        let sum = cells(&v, k, ")").or_else(|| {
            let (Some(Token::Ident(t)), Some(Token::Op(")"))) = (v.get(k), v.get(k + 1)) else { return None };
            let mut v = tokens(&l.name(t, sheet)?.formula);
            v.push(Token::Op(")"));
            cells(&v, 0, ")")
        });
        let Some((h, p, q)) = sum else { continue };
        let (g, s) = (bbox(&a, &b), bbox(&p, &q));
        if g.f1 - g.f0 <= s.f1 - s.f0 && g.c1 - g.c0 <= s.c1 - s.c0 {
            continue;
        }
        let from = (p.0.min(q.0), p.1, p.2.min(q.2), p.3);
        d.ranges.push((h, from, ((from.0 + g.c1 - g.c0).min(MAX_COLS - 1), p.1, (from.2 + g.f1 - g.f0).min(MAX_ROWS - 1), p.3)));
    }
}
fn all_deps(l: &Workbook, sheet: usize, cell: (u32, u32), f: &str, depth: usize, d: &mut Deps) {
    let v: Vec<Token> = tokens(f).into_iter().filter(|x| !matches!(x, Token::Op(o) if o.trim().is_empty())).collect();
    let mut i = 0;
    let mut en = Some(sheet);
    while i < v.len() {
        let func = v.get(i + 1) == Some(&Token::Op("("));
        if let Some((a, b, n)) = crate::sheet_span::span(&v, i) {
            i += n;
            if let (Some((a, b, n)), Some(sheets)) = (read_ref(&v, i), l.sheets_between(&a, &b)) {
                d.spans.push((*sheets.start(), *sheets.end(), a, b));
                i += n;
            }
            continue;
        }
        if let Token::Ident(t) = &v[i] {
            if t.ends_with('!') {
                let n = sheet_name(t);
                d.always |= i > 0 && v[i - 1] == Token::Op(":") || n.contains(':');
                en = l.sheet_index(&n);
                i += 1;
                continue;
            }
            if func {
                d.always |= matches!(unprefixed(t).as_str(), "OFFSET" | "INDIRECT" | "CELL" | "GETPIVOTDATA");
                if !l.names.is_empty() && signature(&unprefixed(t)).is_none() {
                    // A LAMBDA with a name depends on what its formula does; once is enough.
                    let u = t.to_uppercase();
                    if let Some(n) = l.name(t, sheet).filter(|_| depth < 8 && !d.called.contains(&u)) {
                        d.called.push(u);
                        d.named = true;
                        deps(l, sheet, cell, &n.formula, depth + 1, d);
                    }
                }
                i += 1;
                continue;
            }
        }
        // A range that a function or a name ends or begins reaches cells nobody names.
        d.always |= v[i] == Token::Op(":");
        if let Some((a, b, n)) = read_ref(&v, i) {
            if let Some(h) = en {
                d.ranges.push((h, a, b));
            }
            i += n;
        } else {
            if let Token::Ident(t) = &v[i] {
                if let Some((h, r)) = l.table_ref(t, sheet, cell) {
                    d.ranges.push((h, (r.c0, true, r.f0, true), (r.c1, true, r.f1, true)));
                    d.row |= t.contains("This Row");
                } else if t.contains('[') {
                    d.always = true;
                } else if let Some(n) = l.name(t, sheet).filter(|_| depth < 8) {
                    d.named = true;
                    deps(l, sheet, cell, &n.formula, depth + 1, d);
                }
            }
            i += 1;
        }
        en = Some(sheet);
    }
}

#[cfg(test)]
mod dependency_tests {
    use super::*;
    #[test]
    fn simple_match_full() {
        let l = Workbook::default();
        let cases = [
            "A1*2+1", "SUM(A1:B5)", "$A$1+B$2*$C3", "SUM(A:A)", "SUM($B:C)", "SUM(1:3)", "SUM($2:$2)", "1.5E+3+A1", ".5*B2",
            "ROUND(A1, 2)", "IF(A1<=3,B1,C1)", "A1 : B2", "_xlfn.STDEV.S(A1:A9)", "LOG10(A1)", "-A1%", "MAX( A1 , B2 )", "IF(A1>1,\"alto ñ\",\"b\"\"A7\"&B2)", "\"a\"&A1", "\"A1", "\"a\"(A2)", "\"\"", "A1^2&B1", "IV1+XFD3",
            "SUM(A1:A3)+1:2", "",
        ];
        for f in cases {
            let (mut a, mut b) = (Deps::default(), Deps::default());
            assert!(simple_deps(0, f, false, &mut a).is_some(), "{f}");
            all_deps(&l, 0, (0, 0), f, 0, &mut b);
            assert_eq!((a.ranges, a.row, a.always), (b.ranges, b.row, b.always), "{f}");
        }
        for f in ["Hoja2!A1", "'Mi hoja'!A1", "Tabla1[Col]", "OFFSET(A1,1,1)", "INDIRECT(\"A1\")", "TRUE", "precio*2", "#REF!+1", "{1,2}", "Ñ1", "A1:precio", "A1:B2:C3", "A1:INDEX(B1:B9,2)", "A1:", ":A1", "ZZZZ1", "A0", "A"] {
            assert!(simple_deps(0, f, false, &mut Deps::default()).is_none(), "{f}");
        }
    }
}

#[cfg(test)]
mod row_tests {
    #[test]
    fn there_is_no_row_zero() {
        assert_eq!(super::a1_row("0"), None);
        assert_eq!(super::a1_row("$1"), Some((0, true)));
    }
}
