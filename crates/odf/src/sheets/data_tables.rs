//! Multiple operations: `MULTIPLE.OPERATIONS` in each cell in ODS, one data table in XLSX.
use ooxml::light_sort::LightSort as _;
use super::col_letters;
use super::formulas::{read_ref_odf, Point};
use std::collections::HashMap;

type Cell = (u32, u32);
fn a1(p: Cell) -> String {
    format!("{}{}", col_letters(p.1), p.0 + 1)
}
fn cell(p: &Point) -> Option<Cell> {
    Some((p.row?.0, p.col?.0))
}

/// One data table of a sheet of XLSX.
pub(super) struct Table {
    /// First and last cell of the results.
    range: (u32, u32, u32, u32),
    row: Option<Cell>,
    col: Option<Cell>,
}
impl Table {
    /// From the attributes of its `f`.
    pub fn read(range: (u32, u32, u32, u32), attr: &dyn Fn(&str) -> Option<String>) -> Option<Table> {
        let on = |k: &str| attr(k).is_some_and(|v| v == "1" || v == "true");
        let at = |k: &str| attr(k).and_then(|r| super::write_ods::range(&r)).map(|r| (r.0, r.1));
        if range.0 == 0 || range.1 == 0 {
            return None;
        }
        let (row, col) = match (on("dt2D"), on("dtr")) {
            (true, _) => (Some(at("r1")?), Some(at("r2")?)),
            (_, true) => (Some(at("r1")?), None),
            _ => (None, Some(at("r1")?)),
        };
        Some(Table { range, row, col })
    }
    /// The formula of one of its cells, as it would be in Excel.
    pub fn formula(&self, f: u32, c: u32) -> Option<String> {
        let r = self.range;
        if f < r.0 || c < r.1 || f > r.2 || c > r.3 {
            return None;
        }
        let abs = |p: Cell| format!("${}${}", col_letters(p.1), p.0 + 1);
        let (above, left) = ((r.0 - 1, c), (f, r.1 - 1));
        Some(match (self.row, self.col) {
            (Some(a), Some(b)) => format!("MULTIPLE.OPERATIONS({},{},{},{},{})", abs((r.0 - 1, r.1 - 1)), abs(b), a1(left), abs(a), a1(above)),
            (Some(a), None) => format!("MULTIPLE.OPERATIONS({},{},{})", a1(left), abs(a), a1(above)),
            (_, Some(b)) => format!("MULTIPLE.OPERATIONS({},{},{})", a1(above), abs(b), a1(left)),
            _ => return None,
        })
    }
}

/// First cell of the results, and the input cells of the row and of the column.
type Key = (Cell, Option<Cell>, Option<Cell>);

/// The tables of a sheet of ODS, found cell by cell.
#[derive(Default)]
pub(super) struct Found {
    tables: HashMap<Key, (Cell, u32)>,
    first: HashMap<Cell, (Key, Option<usize>)>,
}
impl Found {
    /// Notes the formula of a cell. False if it is not one of these, or not laid out as a table.
    pub fn take(&mut self, formula: &str, (f, c): Cell, sheet: &str) -> bool {
        self.read(formula, (f, c), sheet).is_some()
    }
    fn read(&mut self, formula: &str, (f, c): Cell, sheet: &str) -> Option<()> {
        let t = formula.trim();
        let t = t.strip_prefix("of:").unwrap_or(t).trim_start_matches('=').trim();
        const NAME: &str = "MULTIPLE.OPERATIONS(";
        if t.len() > 2000 || !t.get(..NAME.len())?.eq_ignore_ascii_case(NAME) {
            return None;
        }
        let t = t[NAME.len()..].trim_end().strip_suffix(')')?;
        let mut v: Vec<Cell> = vec![];
        for a in t.split(';') {
            let r = read_ref_odf(a.trim().strip_prefix('[')?.strip_suffix(']')?).ok()?;
            if r.b.is_some() || r.sheet.as_deref().is_some_and(|s| s != sheet) || v.len() == 5 {
                return None;
            }
            v.push(cell(&r.a)?);
        }
        let key: Key = match v[..] {
            [formula, input, value] if value.0 == f && formula.1 == c => ((formula.0 + 1, value.1 + 1), None, Some(input)),
            [formula, input, value] if value.1 == c && formula.0 == f => ((value.0 + 1, formula.1 + 1), Some(input), None),
            [formula, a, x, b, y] => {
                let ((col, left), (row, above)) = if x.0 == f && y.1 == c { ((a, x), (b, y)) } else { ((b, y), (a, x)) };
                if left.0 != f || above.1 != c || formula != (above.0, left.1) {
                    return None;
                }
                ((formula.0 + 1, formula.1 + 1), Some(row), Some(col))
            }
            _ => return None,
        };
        if f < key.0 .0 || c < key.0 .1 {
            return None;
        }
        let x = self.tables.entry(key).or_insert(((f, c), 0));
        x.0 = (x.0 .0.max(f), x.0 .1.max(c));
        x.1 += 1;
        self.first.entry(key.0).or_insert((key, None));
        Some(())
    }
    /// The inside of a cell is about to be written at `place`.
    pub fn at(&mut self, p: Cell, place: usize) {
        if let Some(x) = self.first.get_mut(&p) {
            x.1 = Some(place);
        }
    }
    pub fn is_empty(&self) -> bool {
        self.first.is_empty()
    }
    /// Writes the tables in the rows. False if one was not whole: it stays as values.
    pub fn finish(self, data: &mut String) -> bool {
        let mut v: Vec<(usize, String)> = vec![];
        let mut good = self.first.len() == self.tables.len();
        for (at, (key, place)) in &self.first {
            let (last, n) = self.tables[key];
            let (Some(place), true) = (place, (last.0 - at.0 + 1) as u64 * (last.1 - at.1 + 1) as u64 == n as u64) else {
                good = false;
                continue;
            };
            let kind = match (key.1, key.2) {
                (Some(a), Some(b)) => format!("dt2D=\"1\" dtr=\"1\" r1=\"{}\" r2=\"{}\"", a1(a), a1(b)),
                (Some(a), None) => format!("dt2D=\"0\" dtr=\"1\" r1=\"{}\"", a1(a)),
                (_, b) => format!("dt2D=\"0\" dtr=\"0\" r1=\"{}\"", a1(b.unwrap_or_default())),
            };
            v.push((*place, format!("<f t=\"dataTable\" ref=\"{}:{}\" {kind}/>", a1(*at), a1(last))));
        }
        // From the last one: the places of the others do not move.
        v.light_sort_by_key(|x| std::cmp::Reverse(x.0));
        v.iter().for_each(|(p, t)| data.insert_str(*p, t));
        good
    }
}
