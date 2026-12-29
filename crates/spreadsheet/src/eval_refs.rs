//! References that a formula builds: `A1:INDEX(…)`, crossings, unions, the branch that IF or
//! CHOOSE takes and the R1C1 notation. And the tables that lookups walk, of cells or computed.
use super::*;
use std::sync::Arc;

type Place<'a> = Result<(&'a Sheet, Range), u8>;

/// Where a lookup searches or takes its result from.
pub(super) enum Table<'a> {
    Cells(&'a Sheet, Range),
    Array(Mat),
}
impl Table<'_> {
    pub(super) fn rows(&self) -> u32 {
        match self {
            Table::Cells(_, r) => r.f1 - r.f0 + 1,
            Table::Array(m) => m.f as u32,
        }
    }
    pub(super) fn cols(&self) -> u32 {
        match self {
            Table::Cells(_, r) => r.c1 - r.c0 + 1,
            Table::Array(m) => m.c as u32,
        }
    }
}

/// One of the two halves of `R2C[-1]`: which one it is, its number and whether it is relative.
fn half(t: &str) -> Option<(char, Option<(i64, bool)>, &str)> {
    let axis = t.chars().next()?.to_ascii_uppercase();
    let t = &t[1..];
    if let Some(t) = t.strip_prefix('[') {
        let (n, rest) = t.split_once(']')?;
        return Some((axis, Some((n.trim().parse().ok()?, true)), rest));
    }
    let end = t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len());
    Some((axis, if end == 0 { None } else { Some((t[..end].parse().ok()?, false)) }, &t[end..]))
}
/// `R2C3`, `R[-1]C`, `R4`, `C[2]`: the cells, seen from `cell`. The letter of the row also
/// goes in Spanish (F), French (L) and German (Z), and that of the column in German (S).
fn corner(t: &str, cell: (u32, u32)) -> Option<Range> {
    if !t.is_ascii() || t.is_empty() {
        return None;
    }
    let (mut row, mut col, mut rest) = (None, None, t);
    while !rest.is_empty() {
        let (axis, n, r) = half(rest)?;
        rest = r;
        let (slot, from, max) = match axis {
            'R' | 'F' | 'L' | 'Z' if row.is_none() && col.is_none() => (&mut row, cell.0, MAX_ROWS),
            'C' | 'S' if col.is_none() => (&mut col, cell.1, MAX_COLS),
            _ => return None,
        };
        let k = match n {
            None => from as i64,
            Some((n, true)) => from as i64 + n,
            Some((n, false)) => n - 1,
        };
        *slot = Some(u32::try_from(k).ok().filter(|k| *k < max)?);
    }
    let (f, c) = (row.map_or((0, MAX_ROWS - 1), |f| (f, f)), col.map_or((0, MAX_COLS - 1), |c| (c, c)));
    Some(Range { f0: f.0, c0: c.0, f1: f.1, c1: c.1 })
}
fn hull(a: Range, b: Range) -> Range {
    Range { f0: a.f0.min(b.f0), c0: a.c0.min(b.c0), f1: a.f1.max(b.f1), c1: a.c1.max(b.c1) }
}

impl<'a> Ctx<'a> {
    /// `a:b` and `a b`, with what a function or a name gives.
    pub(super) fn joined(&self, n: &str, a: &[Expr]) -> Option<Place<'a>> {
        // `A1:A3A2`: a name that nobody has defined is not known here either.
        let side = |e: &Expr| self.range(e).or_else(|| self.is_unknown(e).then_some(Err(NAME)));
        let (x, y) = (side(&a[0])?, side(&a[1])?);
        Some((|| {
            let ((h, x), (g, y)) = (x?, y?);
            if !std::ptr::eq(h, g) {
                return Err(VALUE);
            }
            if n == ":" { Ok((h, hull(x, y))) } else { crate::areas::intersect(x, y).map(|r| (h, r)).ok_or(NULL) }
        })())
    }
    fn is_unknown(&self, e: &Expr) -> bool {
        let Expr::Name(n) = e else { return false };
        // What has a bracket is of a table: `place` knows what is wrong with it.
        let i = || self.workbook.sheets.iter().position(|h| h.name == self.sheet.name).unwrap_or(0);
        !n.contains('[') && self.variable(n).is_none() && self.workbook.name(n, i()).is_none()
    }
    /// The cells that the branch taken by IF or CHOOSE is, when some branch is more than one.
    pub(super) fn branch_range(&self, n: &str, a: &[Expr]) -> Option<Place<'a>> {
        let several = |e: &Expr| matches!(e, Expr::R(r) if r.a != r.b) || da_ref(e);
        if !a.iter().skip(1).any(several) || self.returns_array(&a[0]) {
            return None;
        }
        let i = match (n, self.eval(&a[0])) {
            (_, Error(e)) => return Some(Err(e)),
            ("IF", v) => match truth(&v) {
                Ok(yes) => 2 - yes as usize,
                Err(e) => return Some(Err(e)),
            },
            (_, v) => match self.number(&v) {
                Ok(x) if x >= 1. && x < a.len() as f64 => x as usize,
                Ok(_) => return Some(Err(VALUE)),
                Err(e) => return Some(Err(e)),
            },
        };
        self.range(a.get(i)?)
    }
    /// What INDIRECT finds in a text in R1C1 notation.
    pub(super) fn r1c1(&self, t: &str) -> Place<'a> {
        let (sheet, t) = match t.rsplit_once('!') {
            Some((h, t)) => (Some(crate::parse::sheet_name(h)), t),
            None => (None, t),
        };
        let h = match sheet {
            None => self.sheet,
            Some(n) => match self.workbook.sheet_index(&n) {
                Some(i) if self.workbook.sheets[i].name == self.sheet.name => self.sheet,
                Some(i) => &self.workbook.sheets[i],
                None => return Err(REF),
            },
        };
        let (a, b) = t.split_once(':').unwrap_or((t, t));
        match (corner(a.trim(), self.cell), corner(b.trim(), self.cell)) {
            (Some(a), Some(b)) => Ok((h, hull(a, b))),
            _ => Err(REF),
        }
    }
    pub(super) fn table(&self, e: &Expr) -> Result<Table<'a>, u8> {
        match self.range(e) {
            Some(r) => r.map(|(h, r)| Table::Cells(h, r)),
            None => self.unfailed(e).map(Table::Array),
        }
    }
    /// A matrix; a lone error is that error, and not a table with it inside.
    pub(super) fn unfailed(&self, e: &Expr) -> Result<Mat, u8> {
        let m = self.matrix(e)?;
        if let [Error(e)] = m.v[..] { Err(e) } else { Ok(m) }
    }
    /// Row (or column) `i` of a table, as a list.
    pub(super) fn table_line(&self, t: &Table<'a>, vertical: bool, i: u32) -> Result<Arc<cache::List>, u8> {
        match t {
            Table::Cells(h, g) => self.cached_list(h, if vertical { Range { c0: g.c0 + i, c1: g.c0 + i, ..*g } } else { Range { f0: g.f0 + i, f1: g.f0 + i, ..*g } }),
            Table::Array(m) => {
                let i = i as usize;
                Ok(Arc::new(cache::List::new(if vertical { (0..m.f).map(|f| m.v[f * m.c + i].clone()).collect() } else { m.v[i * m.c..(i + 1) * m.c].to_vec() })))
            }
        }
    }
    /// The value of a table at a position, an empty one as 0.
    pub(super) fn table_cell(&self, t: &Table<'a>, f: u32, c: u32) -> Value {
        let v = match t {
            Table::Cells(h, r) => cell_value(self.workbook, h, r.f0.saturating_add(f), r.c0.saturating_add(c)),
            Table::Array(m) => m.value_at(f as usize, c as usize),
        };
        if v == Empty { Num(0.) } else { v }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corners() {
        let r = |f0, c0, f1, c1| Some(Range { f0, c0, f1, c1 });
        assert_eq!(corner("R2C3", (9, 9)), r(1, 2, 1, 2));
        assert_eq!(corner("r[-1]c[2]", (9, 9)), r(8, 11, 8, 11));
        assert_eq!(corner("RC", (9, 9)), r(9, 9, 9, 9));
        assert_eq!(corner("F3C1", (9, 9)), r(2, 0, 2, 0));
        assert_eq!(corner("C4", (9, 9)), r(0, 3, MAX_ROWS - 1, 3));
        assert_eq!(corner("R4", (9, 9)), r(3, 0, 3, MAX_COLS - 1));
        for t in ["", "A1", "R0C1", "R[-20]C1", "C1R1", "R1C1x", "R[1C1", "R1C99999", "RR", "ñ", "R99999999999999999999C1"] {
            assert_eq!(corner(t, (9, 9)), None, "{t}");
        }
    }
}
