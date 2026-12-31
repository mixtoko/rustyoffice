//! AutoInput: completion of the text being typed from the texts already in the same column,
//! as LibreOffice Calc does. The index of a column is built once (when typing starts in it)
//! and bounded: only rows near the one being typed and a limited number of distinct texts,
//! so a key never costs a scan of the whole column.
use ooxml::light_sort::LightSort as _;
use crate::{Kind, Range, Sheet, Workbook, MAX_COLS, MAX_ROWS};

/// Rows looked at above and below the row being typed.
pub const RADIUS: u32 = 3_000;
/// Distinct texts kept per column.
pub const MAX_ENTRIES: usize = 2_000;
/// Longer texts are not proposed: they are not typed twice by hand.
const MAX_LEN: usize = 255;

#[derive(Debug, Default)]
pub struct ColumnIndex {
    /// Lowercased text and the text as written, sorted by the first; one per lowercased text.
    entries: Vec<(String, String)>,
    /// Some are a single letter: a column of shifts, sizes or answers, where each letter is whole.
    codes: bool,
}

impl ColumnIndex {
    /// Texts (not formulas) of column `col` of sheet `sheet` within [`RADIUS`] rows of `row`, leaving
    /// that row out. Only those of the block of rows it is in: past an empty row there is something else, such as
    /// the title of the sheet.
    pub fn beside(l: &Workbook, sheet: usize, col: u32, row: u32) -> ColumnIndex {
        let Some(h) = l.sheets.get(sheet) else { return ColumnIndex::default() };
        let (up, down) = block(h, row);
        ColumnIndex::within(l, sheet, Range { f0: up, f1: down, c0: col, c1: col }, row, None)
    }
    /// Those of the whole column, to choose from: without the title of its block, that is not one more value.
    pub fn choices(l: &Workbook, sheet: usize, col: u32, row: u32) -> ColumnIndex {
        let Some(h) = l.sheets.get(sheet) else { return ColumnIndex::default() };
        let (up, down) = block(h, row);
        let first = up < row && (up == 0 || !used(h, up - 1));
        let title = Some(up).filter(|_| first && l.has_titles(h, Range { f0: up, f1: down, c0: 0, c1: MAX_COLS - 1 }));
        ColumnIndex::within(l, sheet, around(col, row), row, title)
    }
    fn within(l: &Workbook, sheet: usize, r: Range, row: u32, title: Option<u32>) -> ColumnIndex {
        let Some(h) = l.sheets.get(sheet) else { return ColumnIndex::default() };
        let mut entries: Vec<(String, String)> = vec![];
        for (f, c) in h.in_range(r) {
            if f == row || Some(f) == title || c.formula || !matches!(c.kind, Kind::SharedStr | Kind::Inline) {
                continue;
            }
            let t = l.raw(h, c);
            if t.is_empty() || t.len() > MAX_LEN || t.contains('\n') {
                continue;
            }
            entries.push((t.to_lowercase(), t.to_string()));
            if entries.len() >= MAX_ENTRIES * 4 {
                // Many repeated texts: deduplicate now so that memory stays bounded.
                dedup(&mut entries);
                if entries.len() >= MAX_ENTRIES {
                    break;
                }
            }
        }
        dedup(&mut entries);
        entries.truncate(MAX_ENTRIES);
        let codes = entries.iter().any(|e| e.0.chars().nth(1).is_none());
        ColumnIndex { entries, codes }
    }
    /// All of them, in alphabetical order.
    pub fn texts(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|e| e.1.as_str())
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    /// The first text, in alphabetical order, that starts with `typed` (any case) and is
    /// longer than it. None if `typed` is already one of them: a column of `T` and `N` under a
    /// title `Turno` is filled with letters.
    pub fn complete(&self, typed: &str) -> Option<&str> {
        if typed.is_empty() || self.codes && typed.chars().nth(1).is_none() {
            return None;
        }
        let low = typed.to_lowercase();
        let i = self.entries.partition_point(|e| e.0.as_str() < low.as_str());
        self.entries.get(i).filter(|e| e.0.starts_with(&low) && e.0.len() > low.len()).map(|e| e.1.as_str())
    }
}

/// The rows of a column that are looked at from one of them.
fn around(col: u32, row: u32) -> Range {
    Range { f0: row.saturating_sub(RADIUS), f1: row.saturating_add(RADIUS).min(MAX_ROWS - 1), c0: col, c1: col }
}
fn used(h: &Sheet, f: u32) -> bool {
    h.row(f).iter().any(|c| c.kind != Kind::Blank || c.formula)
}
/// First and last of the rows with something that are together with that one.
fn block(h: &Sheet, row: u32) -> (u32, u32) {
    let up = (row.saturating_sub(RADIUS)..row).rev().take_while(|f| used(h, *f)).last().unwrap_or(row);
    let down = (row + 1..=row.saturating_add(RADIUS).min(MAX_ROWS - 1)).take_while(|f| used(h, *f)).last().unwrap_or(row);
    (up, down)
}
fn dedup(v: &mut Vec<(String, String)>) {
    v.light_sort();
    v.dedup_by(|a, b| a.0 == b.0);
}

/// What the cell shows while typing `typed` with the suggestion `entry`: the typed text as
/// it is, followed by the rest of the entry. `None` if they do not match.
pub fn extend(typed: &str, entry: &str) -> Option<String> {
    let n = typed.chars().count();
    let rest: String = entry.chars().skip(n).collect();
    let head: String = entry.chars().take(n).collect();
    (head.to_lowercase() == typed.to_lowercase() && !rest.is_empty()).then(|| format!("{typed}{rest}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;

    fn book(cells: &[(u32, u32, &str)]) -> Workbook {
        let b = crate::blank::template("Hoja1").write().unwrap();
        let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        e.write(&mut l, 0, cells.iter().map(|(f, c, t)| (*f, *c, t.to_string())).collect()).unwrap();
        l
    }

    #[test]
    fn completes_from_the_same_column() {
        let l = book(&[(0, 0, "Manzana"), (1, 0, "mango"), (2, 0, "Pera"), (3, 0, "12"), (4, 0, "=\"Melón\""), (0, 1, "Melocotón")]);
        let x = ColumnIndex::choices(&l, 0, 0, 10);
        assert_eq!(x.len(), 2 + 1, "numbers and formulas are left out");
        assert_eq!(x.complete("ma"), Some("mango"));
        assert_eq!(x.complete("MANZ"), Some("Manzana"));
        assert_eq!(x.complete("p"), Some("Pera"));
        assert_eq!(x.complete("pera"), None, "nothing left to add");
        assert_eq!(x.complete("me"), None, "another column");
        assert_eq!(x.complete(""), None);
        let l = book(&[(0, 0, "Turno"), (1, 0, "t"), (2, 0, "N")]);
        assert_eq!(ColumnIndex::choices(&l, 0, 0, 10).complete("T"), None, "it is there as it is");
        // Nor a letter among letters: an `L` under `Luis`.
        let l = book(&[(0, 0, "Luis"), (1, 0, "M")]);
        let x = ColumnIndex::choices(&l, 0, 0, 10);
        assert_eq!((x.complete("l"), x.complete("lu")), (None, Some("Luis")));
        // The row being typed is not its own suggestion.
        assert_eq!(ColumnIndex::choices(&l, 0, 0, 2).complete("p"), None);
    }

    /// The title over the table, with an empty row between, is not one of its texts.
    #[test]
    fn stops_at_an_empty_row() {
        let l = book(&[(0, 0, "Horario semanal"), (2, 1, "Lunes"), (3, 0, "Hoy"), (4, 1, "x"), (7, 0, "Hora de salida")]);
        let x = |f: u32| ColumnIndex::beside(&l, 0, 0, f);
        assert_eq!((x(2).complete("ho"), x(5).complete("ho"), x(1).complete("hor")), (Some("Hoy"), Some("Hoy"), Some("Horario semanal")));
        assert!(x(9).is_empty() && x(MAX_ROWS - 1).is_empty());
        assert_eq!(ColumnIndex::choices(&l, 0, 0, 2).len(), 3);
    }

    #[test]
    fn extends_keeping_what_was_typed() {
        assert_eq!(extend("man", "Manzana").as_deref(), Some("manzana"));
        assert_eq!(extend("Ñ", "ñandú").as_deref(), Some("Ñandú"));
        assert_eq!(extend("x", "Manzana"), None);
    }

    #[test]
    fn bounded_by_rows_and_entries() {
        let mut v: Vec<(u32, u32, String)> = (0..50).map(|i| (i, 0, format!("Texto {i}"))).collect();
        v.push((RADIUS + 100, 0, "Lejano".into()));
        let cells: Vec<(u32, u32, &str)> = v.iter().map(|(f, c, t)| (*f, *c, t.as_str())).collect();
        let l = book(&cells);
        let x = ColumnIndex::choices(&l, 0, 0, 60);
        assert_eq!(x.len(), 50);
        assert_eq!(x.complete("le"), None, "too far from the row being typed");
        assert_eq!((x.complete("texto 4"), x.complete("texto 49 "), x.complete("texto")), (None, None, Some("Texto 0")));
    }
}
