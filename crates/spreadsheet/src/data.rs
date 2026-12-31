//! Data tools: fill series, sort by several columns, remove duplicates
//! and split a text into columns.
use ooxml::light_sort::LightSort as _;
use crate::cells::Side;
use crate::edit::{Axis2, Content, Editor, R, MAX_CELLS};
use crate::structure::Op;
use crate::eval::{cell_value, Value};
use crate::{fill, functions, Kind, Range, Sheet, Workbook};
use ooxml::format::{date, series};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Unit {
    Day,
    Workday,
    Month,
    Year,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Series {
    Linear,
    Geometric,
    Date(Unit),
}

/// Step `n` of a date series.
fn add_to_date(d: f64, u: Unit, n: f64, f1904: bool) -> Option<f64> {
    let n = n.round() as i64;
    match u {
        Unit::Day => Some(d + n as f64),
        Unit::Workday => {
            // Skips Saturdays and Sundays; whole weeks at once, as each cell counts from the first one.
            let week = crate::eval::Working { rest: [false, false, false, false, false, true, true], holidays: Default::default(), f1904 };
            let x = Some(d.floor()).filter(|x| (0. ..2_958_466.).contains(x))?;
            Some(week.after(x as i64, n as f64)? as f64 + d.fract())
        }
        Unit::Month | Unit::Year => {
            let (a, m, day, _) = date(Some(d.floor()).filter(|x| (0. ..2_958_466.).contains(x))? as i64, f1904);
            // More than the months there are is as good as none.
            let n = Some(n).filter(|n| n.abs() < 200_000)?;
            let months = a * 12 + m as i64 - 1 + if u == Unit::Month { n } else { n * 12 };
            let (a, m) = (months.div_euclid(12), months.rem_euclid(12) as u32 + 1);
            // The 31st of a short month stays on its last day.
            (0..4).find_map(|k| series(a, m, day.saturating_sub(k).max(1), f1904)).map(|s| s + d.fract())
        }
    }
}
/// Key to compare case-insensitively.
fn key(v: &Value) -> String {
    match v {
        Value::Num(n) => format!("n{n}"),
        Value::Txt(t) => format!("t{}", t.to_lowercase()),
        Value::Log(b) => format!("l{b}"),
        Value::Empty => "v".into(),
        Value::Error(e) => format!("e{e}"),
    }
}

/// What Text to Columns makes of a text: by spaces if there are no `separators`, and without empty
/// fields if they are joined.
pub fn in_fields<'a>(t: &'a str, separators: &[char], join: bool) -> Vec<std::borrow::Cow<'a, str>> {
    let mut v = cut(t, &|c| if separators.is_empty() { c == ' ' } else { separators.contains(&c) });
    if join {
        v.retain(|s| !s.is_empty());
    }
    v
}
/// The fields of a text. What goes in quotes, from the start of a field, is one of them even with
/// separators inside, and a double quote there is a single one; quotes that do not close are letters.
fn cut<'a>(t: &'a str, separates: &dyn Fn(char) -> bool) -> Vec<std::borrow::Cow<'a, str>> {
    let mut v = vec![];
    let mut rest = Some(t);
    while let Some(s) = rest {
        let mut own = None;
        let mut after = 0;
        if s.starts_with('"') {
            let mut at = 1;
            let mut field = String::new();
            while let Some(k) = s[at..].find('"') {
                field.push_str(&s[at..at + k]);
                at += k + 1;
                if !s[at..].starts_with('"') {
                    (own, after) = (Some(field), at);
                    break;
                }
                field.push('"');
                at += 1;
            }
        }
        let end = s[after..].char_indices().find(|x| separates(x.1)).map(|(k, c)| (after + k, after + k + c.len_utf8()));
        let to = end.map_or(s.len(), |e| e.0);
        v.push(match own {
            Some(mut x) => {
                x.push_str(&s[after..to]);
                x.into()
            }
            None => s[..to].into(),
        });
        rest = end.map(|e| &s[e.1..]);
    }
    v
}

/// How a text is split into columns.
#[derive(Clone, PartialEq, Debug)]
pub enum Split {
    /// By any of those separators, or by spaces if there are none, and whether several in a row are one.
    By(Vec<char>, bool),
    /// After that many letters, in order.
    At(Vec<u32>),
}
impl Split {
    pub fn pieces<'a>(&self, t: &'a str) -> Vec<std::borrow::Cow<'a, str>> {
        let at = match self {
            Split::By(separators, join) => return in_fields(t, separators, *join),
            Split::At(at) => at,
        };
        let (mut v, mut rest, mut done) = (vec![], t, 0);
        for p in at {
            let Some((n, _)) = rest.char_indices().nth(p.saturating_sub(done) as usize).filter(|x| x.0 > 0) else { continue };
            v.push(rest[..n].into());
            (rest, done) = (&rest[n..], *p);
        }
        v.push(rest.into());
        v
    }
}

/// What the texts of a column are, once split.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum ColumnKind {
    /// As if they were typed.
    #[default]
    General,
    Text,
    /// Dates with their day, month and year in that order: `"DMY"`, `"MDY"`, `"YMD"`…
    Date(&'static str),
    /// It is left out.
    Skip,
}
/// How a column of texts is split, what each piece is and where it goes.
#[derive(Clone, PartialEq, Debug)]
pub struct Columns {
    pub by: Split,
    /// Those that are missing are `General`.
    pub kinds: Vec<ColumnKind>,
    /// The first cell of the result, if it is not where the texts are.
    pub to: Option<(u32, u32)>,
}
impl From<Split> for Columns {
    fn from(by: Split) -> Columns {
        Columns { by, kinds: vec![], to: None }
    }
}
impl Columns {
    /// It does something even with a text that is not split.
    fn converts(&self) -> bool {
        self.to.is_some() || self.kinds.iter().any(|k| *k != ColumnKind::General)
    }
}
/// A date with its parts in that order, as it is typed anywhere, with what goes after it.
fn dated(t: &str, order: &str) -> Option<String> {
    let mut rest = t.trim();
    let mut v = [0u32; 3];
    let start = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if matches!(start, 6 | 8) {
        // 20240305
        for (x, k) in v.iter_mut().zip(order.bytes()) {
            let n = if k == b'Y' { start - 4 } else { 2 };
            *x = rest[..n].parse().ok()?;
            rest = &rest[n..];
        }
    } else {
        for (i, x) in v.iter_mut().enumerate() {
            let n = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
            *x = rest.get(..n).filter(|n| (1..=4).contains(&n.len()))?.parse().ok()?;
            rest = &rest[n..];
            if i < 2 {
                rest = rest.trim_start().strip_prefix(['/', '-', '.']).unwrap_or(rest).trim_start();
            }
        }
    }
    if !rest.is_empty() && !rest.starts_with([' ', 'T']) {
        return None;
    }
    let part = |k: u8| order.bytes().position(|x| x == k).map(|i| v[i]);
    let (d, m, y) = (part(b'D')?, part(b'M')?, part(b'Y')?);
    // Of two figures, as Excel takes them.
    let y = match y {
        0..=29 => y + 2000,
        30..=99 => y + 1900,
        _ => y,
    };
    let days = match m {
        2 => 28 + (y % 4 == 0 && y % 100 != 0 || y % 400 == 0) as u32,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    let fine = (1900..=9999).contains(&y) && (1..=12).contains(&m) && (1..=days).contains(&d);
    fine.then(|| format!("{y:04}-{m:02}-{d:02}{}", rest.replacen('T', " ", 1)))
}

/// Where a series starts.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Start {
    /// In what the first cells have.
    First,
    /// The same, and it goes on after them, up to the next cell with something: nothing written changes.
    Begun,
    /// There, and it is written in the first cells.
    Is(f64),
}
impl Editor {
    /// Fills the range with a series that starts in its first row (or column).
    pub fn fill_series(&mut self, l: &mut Workbook, i: usize, r: Range, in_rows: bool, kind: Series, step: f64, limit: Option<f64>) -> R<Range> {
        self.series(l, i, r, if in_rows { Side::Right } else { Side::Down }, kind, step, limit, Start::First)
    }
    /// Fills the range with a series towards a side.
    #[allow(clippy::too_many_arguments)]
    pub fn series(&mut self, l: &mut Workbook, i: usize, r: Range, side: Side, kind: Series, step: f64, limit: Option<f64>, start: Start) -> R<Range> {
        if !step.is_finite() || step == 0. && kind != Series::Linear {
            return Err("El incremento no vale".into());
        }
        let h = &l.sheets[i];
        // Without a limit, a whole column is not filled to the bottom.
        let in_rows = matches!(side, Side::Right | Side::Left);
        let len = if in_rows { r.c1 - r.c0 + 1 } else { r.f1 - r.f0 + 1 };
        let lines = if in_rows { r.f1 - r.f0 + 1 } else { r.c1 - r.c0 + 1 };
        if lines as u64 * len as u64 > MAX_CELLS && limit.is_none() {
            return Err("Son demasiadas celdas: elige hasta dónde o pon un límite".into());
        }
        let f1904 = l.f1904;
        let down = if kind == Series::Geometric { step.abs() < 1. } else { step < 0. };
        let mut v = vec![];
        let mut until = r;
        // How far it gets, and whether there is where to go on from, even if nothing is left to write.
        let (mut far, mut kept) = (0, false);
        for k in 0..lines {
            let place = |n: u32| match side {
                Side::Down => (r.f0 + n, r.c0 + k),
                Side::Up => (r.f1 - n, r.c0 + k),
                Side::Right => (r.f0 + k, r.c0 + n),
                Side::Left => (r.f0 + k, r.c1 - n),
            };
            let (f0, c0) = place(0);
            let x0 = match (start, cell_value(l, h, f0, c0)) {
                (Start::Is(x), _) | (_, Value::Num(x)) => x,
                _ => continue,
            };
            let style = h.style(f0, c0);
            let days = l.styles.format(style).is_date();
            let written = |n: u32| match place(n) {
                _ if start != Start::Begun => None,
                (f, c) => h.cell(f, c).filter(|x| x.kind == Kind::Num).and_then(|x| l.number(x)),
            };
            let mut begun = true;
            kept |= start == Start::Begun;
            // Where the next cell with something is, once it leaves the first ones.
            let mut next = u32::MAX;
            if matches!(start, Start::Is(_)) {
                v.push((f0, c0, Some(Content::from_value(Value::Num(x0))), Some(style)));
            }
            let mut x = x0;
            for n in 1..len {
                begun &= start == Start::Begun;
                if let Some(y) = Some(n).filter(|_| begun).and_then(written) {
                    (x, far) = (y, far.max(n));
                    continue;
                }
                if std::mem::take(&mut begun) {
                    let ((f0, c0), (f1, c1)) = (place(n), place(len - 1));
                    let rest = Range { f0: f0.min(f1), c0: c0.min(c1), f1: f0.max(f1), c1: c0.max(c1) };
                    let there = h.in_range(rest).filter(|x| x.1.is_written());
                    next = there.map(|(f, c)| f.abs_diff(place(0).0) + (c.col as u32).abs_diff(place(0).1)).min().unwrap_or(u32::MAX);
                }
                if n >= next {
                    break;
                }
                x = match kind {
                    // From the first one, so that the error does not add up.
                    Series::Linear => fill::along(x0, step, n as f64, days),
                    Series::Geometric => x * step,
                    Series::Date(u) => match add_to_date(x0, u, step * n as f64, f1904) {
                        Some(d) => d,
                        None => break,
                    },
                };
                if !x.is_finite() || limit.is_some_and(|m| if down { x < m } else { x > m }) {
                    break;
                }
                let (f, c) = place(n);
                far = far.max(n);
                v.push((f, c, Some(Content::from_value(Value::Num(x))), Some(style)));
                if v.len() as u64 > MAX_CELLS {
                    return Err("Son demasiadas celdas de una vez".into());
                }
            }
        }
        if v.is_empty() && !kept {
            return Err("La primera celda tiene que ser un número o una fecha".into());
        }
        if limit.is_some() {
            match side {
                Side::Down => until.f1 = r.f0 + far,
                Side::Right => until.c1 = r.c0 + far,
                Side::Up => until.f0 = r.f1 - far,
                Side::Left => until.c0 = r.c1 - far,
            }
        }
        if v.is_empty() {
            return Ok(until);
        }
        if !in_rows && self.in_bulk(l, i, until, true) {
            v.sort_unstable_by_key(|x| (x.0, x.1));
            self.lay_numbers(l, i, until, &v)?;
        } else {
            self.change(l, i, v, until)?;
        }
        Ok(until)
    }

    /// Sorts the rows of the range by several columns, the first one taking precedence.
    pub fn sort_by(&mut self, l: &mut Workbook, i: usize, r: Range, keys: &[(u32, bool)], header: bool) -> R<()> {
        self.sort_with(l, i, r, keys, header, Default::default())
    }
    /// Puts in each row of `positions` the matching row `de`, within the columns of `r`, with its
    /// notes and links. The rows that are not in `de` go away.
    pub(crate) fn put_back(&mut self, l: &mut Workbook, i: usize, r: Range, positions: &[u32], de: &[u32]) -> R<()> {
        let (Some(a), Some(b)) = (positions.first(), positions.last()) else { return Ok(()) };
        let area = Range { f0: *a, f1: *b, ..r };
        if positions == de || !Self::hangs(l, i, area) {
            return self.put_rows(l, i, r, positions, de);
        }
        let mut to: std::collections::HashMap<u32, Option<u32>> = positions.iter().map(|f| (*f, None)).collect();
        to.extend(de.iter().zip(positions).map(|(d, p)| (*d, Some(*p))));
        self.whole(l, (i, r), |s, l| {
            s.unrecorded(|s| s.put_rows(l, i, r, positions, de))?;
            s.along(l, i, area, &|f, c| match to.get(&f) {
                Some(n) if (r.c0..=r.c1).contains(&c) => n.map(|f| (f, c)),
                _ => Some((f, c)),
            })
        })
    }
    fn put_rows(&mut self, l: &mut Workbook, i: usize, r: Range, positions: &[u32], de: &[u32]) -> R<()> {
        // Recorded, it is a change of each cell.
        if !l.is_recording() && (self.order_cells(l, i, r, positions, de)? || self.order_rows(l, i, r, positions, de)?) {
            return Ok(());
        }
        self.put_cells(l, i, r, positions, de)
    }
    /// The same, cell by cell.
    pub(crate) fn put_cells(&mut self, l: &mut Workbook, i: usize, r: Range, positions: &[u32], de: &[u32]) -> R<()> {
        let h = &l.sheets[i];
        let mut v = vec![];
        for (k, &f) in positions.iter().enumerate() {
            crate::apart::go_on_at(f)?;
            let d = de.get(k).copied();
            if d == Some(f) {
                continue;
            }
            // Only the columns that one of the two rows has: a sheet may be wide only in some row.
            let cells = |f: u32| h.in_range(Range { f0: f, f1: f, ..r }).map(|x| x.1.col as u32);
            let mut columns: Vec<u32> = cells(f).chain(d.filter(|d| *d != f).into_iter().flat_map(cells)).collect();
            columns.light_sort();
            columns.dedup();
            if v.len() as u64 > MAX_CELLS {
                break;
            }
            for c in columns {
                match d {
                    Some(d) => {
                        let mut x = Self::content(l, i, d, c);
                        x.formula = x.formula.map(|t| functions::carried(&t, f as i64 - d as i64, 0, &h.name));
                        v.push((f, c, Some(x), Some(h.style(d, c))));
                    }
                    // What is left over at the end, empty and with the format of its column.
                    None if h.cell(f, c).is_some() => v.push((f, c, Some(Content::empty()), None)),
                    None => {}
                }
            }
        }
        if v.len() as u64 > MAX_CELLS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        self.change(l, i, v, r)
    }

    /// Removes rows repeated in those columns; the first one stays. Returns how many.
    pub fn remove_duplicates(&mut self, l: &mut Workbook, i: usize, r: Range, cols: &[u32], header: bool) -> R<usize> {
        let h = &l.sheets[i];
        if cols.is_empty() {
            return Err("Elige al menos una columna".into());
        }
        if h.has_filtered(r.f0, r.f1) {
            return Err("Quita antes el filtro".into());
        }
        let r = Range { f1: r.f1.min(h.used.0.max(1) - 1).max(r.f0), c1: r.c1.min(h.used.1.max(1) - 1).max(r.c0), ..r };
        let f0 = r.f0 + header as u32;
        if f0 > r.f1 {
            return Ok(0);
        }
        // The totals below go up with what is left, and sum it.
        let end = crate::list_totals::end_of_data(h, r, f0, r.f1)?;
        let mut views = HashSet::new();
        let positions: Vec<u32> = (f0..=r.f1).collect();
        let mut remaining: Vec<u32> = vec![];
        for &f in &positions {
            crate::apart::go_on_at(f)?;
            if f >= end || views.insert(cols.iter().map(|&c| key(&cell_value(l, h, f, c))).collect::<Vec<_>>()) {
                remaining.push(f);
            }
        }
        let n = positions.len() - remaining.len();
        if n == 0 {
            return Ok(0);
        }
        let gone = Op::Cells { axis: Axis2::Rows, band: (r.c0, r.c1), en: end - n as u32, n: -(n as i64) };
        let mut totals = vec![];
        for (f, x) in h.in_range(Range { f0: end, ..r }).filter(|x| x.1.formula) {
            let c = x.col as u32;
            if let Some(t) = h.formula(f, c).filter(|_| h.array(f, c).is_none()).and_then(|t| crate::structure::fix(&t, true, &h.name, &gone)) {
                totals.push((f - n as u32, c, t));
            }
        }
        if totals.is_empty() {
            self.put_back(l, i, r, &positions, &remaining)?;
            return Ok(n);
        }
        self.joined(l, |s, l| {
            s.put_back(l, i, r, &positions, &remaining)?;
            let v = totals.into_iter().map(|(f, c, t)| (f, c, Some(Self::formula_at(l, i, f, c, &t)), None)).collect();
            s.change(l, i, v, r)
        })?;
        Ok(n)
    }

    /// Splits the text of a column into the columns on its right.
    pub fn text_to_columns(&mut self, l: &mut Workbook, i: usize, r: Range, by: &Columns) -> R<Range> {
        if by.to.is_none() && r.c0 == r.c1 && l.sheets[i].tables.is_empty() && self.in_bulk(l, i, r, true) {
            let used = Range { f1: r.f1.min(l.sheets[i].used.0.max(1) - 1).max(r.f0), ..r };
            let pieces = |l: &Workbook, h: &Sheet, f: u32| Self::pieces(l, h, f, r.c0, by, (f, r.c0));
            let h = &l.sheets[i];
            let mut width = 0;
            for f in used.f0..=used.f1 {
                crate::apart::go_on_at(f)?;
                width = width.max(pieces(l, h, f).len() as u32);
            }
            if width == 0 {
                return Err("No hay nada que separar con eso".into());
            }
            if r.c0 as u64 + width as u64 > crate::MAX_COLS as u64 {
                return Err("No cabe en la hoja".into());
            }
            let to = Range { c1: r.c0 + width - 1, ..used };
            if self.in_bulk(l, i, to, true) && self.lay_typed(l, i, to, &pieces)? {
                return Ok(to);
            }
        }
        let (v, r) = Self::in_columns(l, i, r, by)?;
        // Written as if typed: numbers and dates become so.
        self.write(l, i, v)?;
        Ok(r)
    }
    /// Whether that would write over something that is not in the column itself.
    pub fn columns_taken(l: &Workbook, i: usize, r: Range, by: &Columns) -> bool {
        let h = &l.sheets[i];
        let taken = |f: u32, c: u32| h.cell(f, c).is_some_and(|x| x.formula || !l.raw(h, x).is_empty());
        if by.to.is_some() {
            return Self::in_columns(l, i, r, by).is_ok_and(|(v, _)| v.iter().any(|x| !(x.1 == r.c0 && (r.f0..=r.f1).contains(&x.0)) && taken(x.0, x.1)));
        }
        // Nearly always there is nothing on its right, and what each text is cut in is of no use.
        let any = |f: u32| h.row(f).iter().any(|x| x.col as u32 > r.c0 && (x.formula || x.kind != crate::Kind::Blank));
        r.c0 == r.c1 && (r.f0..=r.f1.min(h.used.0.max(1) - 1)).any(|f| any(f) && (1..Self::pieces(l, h, f, r.c0, by, (f, r.c0)).len() as u32).any(|k| taken(f, r.c0 + k)))
    }
    /// What a cell is cut in. Nothing: it stays as it is.
    fn pieces(l: &Workbook, h: &Sheet, f: u32, c: u32, by: &Columns, to: (u32, u32)) -> Vec<String> {
        if h.cell(f, c).is_none_or(|x| x.formula) {
            return vec![];
        }
        let t = l.visible(h, f, c);
        let chunks = by.by.pieces(&t);
        // One in quotes is left without them even if there is nothing else.
        if chunks.len() < 2 && chunks.first().is_none_or(|s| *s == t && (!by.converts() || t.is_empty())) {
            return vec![];
        }
        let kind = |k: usize| by.kinds.get(k).copied().unwrap_or_default();
        let (tf, tc) = to;
        let piece = |(c, (k, s)): (u32, (usize, std::borrow::Cow<str>))| {
            let s = s.trim();
            let kind = kind(k);
            let date = match kind {
                ColumnKind::Date(order) => dated(s, order),
                _ => None,
            };
            if let Some(d) = date {
                return d;
            }
            // Codes that would lose zeros or figures as numbers stay as texts, as when a CSV is read.
            let code = (s.len() > 15 || s.len() > 1 && s.starts_with('0')) && s.bytes().all(|b| b.is_ascii_digit()) || kind == ColumnKind::Text && !s.is_empty();
            if code && !l.csv && !l.styles.format(h.style(tf, c)).is_text() { format!("'{s}") } else { s.to_string() }
        };
        (tc..).zip(chunks.into_iter().enumerate().filter(|x| kind(x.0) != ColumnKind::Skip)).map(piece).collect()
    }
    /// What goes in each cell, and the range they take.
    fn in_columns(l: &Workbook, i: usize, r: Range, by: &Columns) -> R<(Vec<(u32, u32, String)>, Range)> {
        if r.c0 != r.c1 {
            return Err("Elige una sola columna".into());
        }
        let h = &l.sheets[i];
        let r = Range { f1: r.f1.min(h.used.0.max(1) - 1).max(r.f0), ..r };
        let to = by.to.unwrap_or((r.f0, r.c0));
        if to.0 as u64 + (r.f1 - r.f0) as u64 >= crate::MAX_ROWS as u64 {
            return Err("No cabe en la hoja".into());
        }
        let mut v = vec![];
        let mut width = 0;
        for f in r.f0..=r.f1 {
            crate::apart::go_on_at(f)?;
            let chunks = Self::pieces(l, h, f, r.c0, by, (f - r.f0 + to.0, to.1));
            width = width.max(chunks.len() as u32);
            v.extend((to.1..).zip(chunks).map(|(c, s)| (f - r.f0 + to.0, c, s)));
            if v.len() as u64 > MAX_CELLS {
                return Err("Son demasiadas celdas de una vez".into());
            }
        }
        if v.is_empty() {
            return Err("No hay nada que separar con eso".into());
        }
        if to.1 as u64 + width as u64 > crate::MAX_COLS as u64 {
            return Err("No cabe en la hoja".into());
        }
        Ok((v, Range { f0: to.0, c0: to.1, f1: to.0 + r.f1 - r.f0, c1: to.1 + width - 1 }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;

    fn workbook(v: &[(&str, &str)]) -> (Workbook, Editor) {
        let mut q = crate::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let v = v.iter().map(|(a, t)| {
            let (f, c) = crate::cell_ref(a).unwrap();
            (f, c, t.to_string())
        });
        e.write(&mut l, 0, v.collect()).unwrap();
        (l, e)
    }
    fn col(l: &Workbook, a1: &str) -> Vec<String> {
        let r = Range::read(a1).unwrap();
        (r.f0..=r.f1).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c))).map(|(f, c)| l.visible(&l.sheets[0], f, c)).collect()
    }

    #[test]
    fn linear_and_date_series() {
        let (mut l, mut e) = workbook(&[("A1", "1"), ("B1", "31/01/2024"), ("C1", "29/02/2024"), ("D1", "05/01/2024")]);
        e.fill_series(&mut l, 0, Range::read("A1:A5").unwrap(), false, Series::Linear, 2.5, None).unwrap();
        assert_eq!(col(&l, "A1:A5"), ["1", "3,5", "6", "8,5", "11"]);
        e.fill_series(&mut l, 0, Range::read("B1:B4").unwrap(), false, Series::Date(Unit::Month), 1., None).unwrap();
        assert_eq!(col(&l, "B1:B4"), ["31/01/2024", "29/02/2024", "31/03/2024", "30/04/2024"]);
        e.fill_series(&mut l, 0, Range::read("C1:C3").unwrap(), false, Series::Date(Unit::Year), 1., None).unwrap();
        assert_eq!(col(&l, "C1:C3"), ["29/02/2024", "28/02/2025", "28/02/2026"]);
        // Friday: the next working day is Monday.
        e.fill_series(&mut l, 0, Range::read("D1:D3").unwrap(), false, Series::Date(Unit::Workday), 1., None).unwrap();
        assert_eq!(col(&l, "D1:D3"), ["05/01/2024", "08/01/2024", "09/01/2024"]);
        // With a limit, in a whole column, and in rows.
        let until = e.fill_series(&mut l, 0, Range { f0: 0, c0: 4, f1: crate::MAX_ROWS - 1, c1: 4 }, false, Series::Linear, 10., Some(35.)).unwrap_err();
        assert!(until.contains("primera celda"));
        e.write(&mut l, 0, vec![(0, 4, "5".into())]).unwrap();
        let until = e.fill_series(&mut l, 0, Range { f0: 0, c0: 4, f1: crate::MAX_ROWS - 1, c1: 4 }, false, Series::Linear, 10., Some(35.)).unwrap();
        assert_eq!(until, Range::read("E1:E4").unwrap());
        e.fill_series(&mut l, 0, Range::read("A1:C1").unwrap(), true, Series::Geometric, 3., None).unwrap();
        assert_eq!(col(&l, "A1:C1"), ["1", "3", "9"]);
    }

    #[test]
    fn sort_by_several_columns() {
        let (mut l, mut e) = workbook(&[("A1", "Nombre"), ("B1", "Edad"), ("A2", "Luis"), ("B2", "30"), ("A3", "Ana"), ("B3", "40"), ("A4", "Luis"), ("B4", "20"), ("A5", "ana"), ("B5", "10")]);
        e.sort_by(&mut l, 0, Range::read("A1:B5").unwrap(), &[(0, false), (1, true)], true).unwrap();
        assert_eq!(col(&l, "A1:B5"), ["Nombre", "Edad", "Ana", "40", "ana", "10", "Luis", "30", "Luis", "20"]);
    }

    #[test]
    fn columns_of_a_fixed_width() {
        let by = Split::At(vec![5, 9]);
        assert_eq!(by.pieces("Ana  0012cañón"), ["Ana  ", "0012", "cañón"]);
        assert_eq!(by.pieces("ñandú"), ["ñandú"]);
        assert_eq!(by.pieces(""), [""]);
        assert_eq!(Split::At(vec![0, 2, 2]).pieces("abc"), ["ab", "c"]);
        let (mut l, mut e) = workbook(&[("A1", "Ana  0012 3,5"), ("A2", "Eva  7"), ("A3", "Luz"), ("C2", "there")]);
        let r = Range::read("A1:A3").unwrap();
        assert!(!Editor::columns_taken(&l, 0, r, &by.clone().into()));
        assert!(Editor::columns_taken(&l, 0, r, &Split::At(vec![1, 3]).into()));
        assert_eq!(e.text_to_columns(&mut l, 0, r, &by.clone().into()).unwrap().a1(), "A1:C3");
        assert_eq!(col(&l, "A1:C3"), ["Ana", "0012", "3,5", "Eva", "7", "there", "Luz", "", ""]);
        assert_eq!(l.number(l.sheets[0].cell(0, 2).unwrap()), Some(3.5));
        e.undo(&mut l, false);
        assert_eq!(col(&l, "A1:C1"), ["Ana  0012 3,5", "", ""]);
        assert!(e.text_to_columns(&mut l, 0, r, &Split::At(vec![40]).into()).is_err());
    }
    #[test]
    fn columns_of_a_kind_somewhere_else() {
        use ColumnKind::*;
        let (mut l, mut e) = workbook(&[("A1", "12;Ana;03/04/2024;1"), ("A2", "013;Eva;31/12/99 10:30;2"), ("A3", "x;Luz;30/02/2024;3"), ("F2", "algo")]);
        let r = Range::read("A1:A3").unwrap();
        let mut by = Columns { by: Split::By(vec![';'], false), kinds: vec![Text, Skip, Date("MDY")], to: Some((1, 2)) };
        assert!(!Editor::columns_taken(&l, 0, r, &by));
        assert_eq!(e.text_to_columns(&mut l, 0, r, &by).unwrap().a1(), "C2:E4");
        let day = |l: &Workbook, a: &str| crate::cell_ref(a).and_then(|(f, c)| l.sheets[0].cell(f, c).and_then(|x| l.number(x)));
        assert_eq!((col(&l, "A1:A3")[0].as_str(), col(&l, "C2:C4"), day(&l, "C2")), ("12;Ana;03/04/2024;1", vec!["12".to_string(), "013".into(), "x".into()], None));
        // The third of April or the fourth of March.
        assert_eq!((day(&l, "D2"), day(&l, "E4")), (Some(45355.), Some(3.)));
        e.undo(&mut l, false).unwrap();
        by.kinds[2] = Date("DMY");
        by.to = Some((1, 3));
        assert!(Editor::columns_taken(&l, 0, r, &by));
        e.text_to_columns(&mut l, 0, r, &by).unwrap();
        assert_eq!((day(&l, "E2"), day(&l, "E3"), col(&l, "E4")), (Some(45385.), Some(36525.4375), vec!["30/02/2024".to_string()]));
        // Only one column, where it is, and the end of the sheet.
        let (mut l, mut e) = workbook(&[("A1", "'20240305"), ("A2", "'5.3.24")]);
        by = Columns { by: Split::At(vec![]), kinds: vec![Date("YMD")], to: None };
        e.text_to_columns(&mut l, 0, Range::read("A1").unwrap(), &by).unwrap();
        by.kinds[0] = Date("DMY");
        e.text_to_columns(&mut l, 0, Range::read("A2").unwrap(), &by).unwrap();
        assert_eq!([day(&l, "A1"), day(&l, "A2")], [Some(45356.); 2]);
        by.to = Some((crate::MAX_ROWS - 1, 0));
        assert!(e.text_to_columns(&mut l, 0, Range::read("A1:A2").unwrap(), &by).is_err());
        for (t, o) in [("", "DMY"), ("1/2", "DMY"), ("1/2/3/4", "DMY"), ("99999999", "YMD"), ("1é/2/2024", "DMY"), ("29/2/2023", "DMY"), ("1/2/99999", "DMY")] {
            assert_eq!(dated(t, o), None, "{t}");
        }
    }
    #[test]
    fn duplicates_and_text_to_columns() {
        let (mut l, mut e) = workbook(&[("A1", "x"), ("A2", "Ana"), ("B2", "1"), ("A3", "ana"), ("B3", "1"), ("A4", "Eva"), ("B4", "2"), ("A5", "Ana"), ("B5", "3")]);
        assert_eq!(e.remove_duplicates(&mut l, 0, Range::read("A1:B5").unwrap(), &[0], true).unwrap(), 2);
        assert_eq!(col(&l, "A1:B5"), ["x", "", "Ana", "1", "Eva", "2", "", "", "", ""]);
        e.undo(&mut l, false).unwrap();
        assert_eq!(e.remove_duplicates(&mut l, 0, Range::read("A1:B5").unwrap(), &[0, 1], true).unwrap(), 1);
        assert_eq!(col(&l, "A2:B5"), ["Ana", "1", "Eva", "2", "Ana", "3", "", ""]);
        let (mut l, mut e) = workbook(&[("A1", "García;Ana;30"), ("A2", "Pérez;;7")]);
        assert!(!Editor::columns_taken(&l, 0, Range::read("A1:A2").unwrap(), &Split::By(vec![';'], false).into()));
        let r = e.text_to_columns(&mut l, 0, Range::read("A1:A2").unwrap(), &Split::By(vec![';'], false).into()).unwrap();
        assert_eq!(r, Range::read("A1:C2").unwrap());
        assert_eq!(col(&l, "A1:C2"), ["García", "Ana", "30", "Pérez", "", "7"]);
        assert_eq!(l.sheets[0].cell(0, 2).map(|c| c.kind), Some(crate::Kind::Num));
        // Postal codes and long numbers are left as they are.
        let (mut l, mut e) = workbook(&[("A1", "Ana;08002;0;0,5"), ("A2", "Eva;28001;1234567890123456789;7")]);
        e.text_to_columns(&mut l, 0, Range::read("A1:A2").unwrap(), &Split::By(vec![';'], false).into()).unwrap();
        assert_eq!(col(&l, "A1:D2"), ["Ana", "08002", "0", "0,5", "Eva", "28001", "1234567890123456789", "7"]);
        assert_eq!([1, 2].map(|c| l.sheets[0].cell(0, c).unwrap().kind == crate::Kind::Num), [false, true]);
        // The same when they are many, and are not written one by one.
        let v: Vec<(String, String)> = (1..=60).map(|f| (format!("A{f}"), format!("0800{f};{f};12345678901234567{f:02}"))).collect();
        let v: Vec<(&str, &str)> = v.iter().map(|x| (&*x.0, &*x.1)).collect();
        let seen = |one_by_one: bool, kinds_too: bool| {
            let (mut l, mut e) = workbook(&v);
            e.one_by_one = one_by_one;
            let kinds = vec![ColumnKind::Text, ColumnKind::General, ColumnKind::Skip];
            let by = Split::By(vec![';'], false);
            e.text_to_columns(&mut l, 0, Range::read("A1:A60").unwrap(), &if kinds_too { Columns { by, kinds, to: None } } else { by.into() }).unwrap();
            (col(&l, "A1:C60"), l.sheets[0].cells.iter().map(|c| (c.kind, l.styles.style(c.style).clone())).map(|x| format!("{x:?}")).collect::<Vec<_>>())
        };
        assert_eq!(seen(false, false), seen(true, false));
        assert_eq!(seen(false, true), seen(true, true));
        assert_eq!(seen(false, false).0[..3], ["08001", "1", "1234567890123456701"]);
    }

    /// As LibreOffice and Excel do.
    #[test]
    fn text_in_quotes_is_a_single_column() {
        let comma = |t: &str| cut(t, &|c| c == ',').into_iter().map(|x| x.into_owned()).collect::<Vec<_>>();
        assert_eq!(comma("uno,\"tres, y pico\",x"), ["uno", "tres, y pico", "x"]);
        assert_eq!(comma("\"a\"\"b\",\"\",,\"c\"d,"), ["a\"b", "", "", "cd", ""]);
        assert_eq!(comma("5\" x,\"sin cerrar,\"\"y"), ["5\" x", "\"sin cerrar", "y"]);
        let (mut l, mut e) = workbook(&[("A1", "Ana,\"Vigo, Lugo\",7"), ("A2", "\"solo, uno\""), ("A3", "nada")]);
        e.text_to_columns(&mut l, 0, Range::read("A1:A3").unwrap(), &Split::By(vec![','], false).into()).unwrap();
        assert_eq!(col(&l, "A1:C3"), ["Ana", "Vigo, Lugo", "7", "solo, uno", "", "", "nada", "", ""]);
    }
}
