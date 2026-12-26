//! What each row of a pivot table is of. ODF does not say it, and without it a chart of the table would
//! draw its subtotals: it is told from the labels.

/// With more lines than these it is not said.
pub(super) const MAX_LINES: u32 = 100_000;
/// Nor with more levels: each label is looked for in all of them.
pub(super) const MAX_LEVELS: usize = 32;

/// A row: its levels, those of the row before, and what it is: `t` a subtotal, `b` an empty one,
/// `g` the total, and nothing if it is of an item.
type Line = (usize, usize, &'static str);

/// The lines, from the labels of each row, by column. `places` is the column of each level, `ends` the
/// rows of the total and `is` tells whether a label is that of an item of a level.
pub(super) fn lines<V: PartialEq + Clone>(labels: &[Vec<(u32, V)>], places: &[u32], ends: usize, is: &dyn Fn(usize, &V) -> bool) -> Vec<Line> {
    let last = places.len() - 1;
    let mut open: Vec<Option<V>> = vec![None; places.len()];
    // Level of the row before, and whether its detail may come now.
    let mut before: Option<(usize, bool)> = None;
    let from_total = labels.len().saturating_sub(ends);
    let mut out = vec![];
    for (i, row) in labels.iter().enumerate() {
        if i >= from_total {
            out.push((1, 0, "g"));
            continue;
        }
        let Some((column, label)) = row.last() else {
            out.push((before.map_or(1, |b| b.0 + 1), 0, "b"));
            continue;
        };
        // The levels whose label goes there. In compact form there are several: the detail of the row
        // before, one like it, or one of those over it.
        let here = |k: &usize| places[*k] == *column;
        let mut maybe = (0..=last).filter(here);
        let (first, single) = (maybe.next().unwrap_or(0), maybe.next().is_none());
        let level = if single && first == last {
            Some(last)
        } else {
            let from = before.map_or(0, |(k, group)| (k + group as usize).min(last));
            (0..=from).rev().chain(from + 1..=last).filter(here).find(|k| is(*k, label))
        };
        let Some(level) = level else {
            // One that is not an item is what the last item of its column adds up to.
            let of = (0..=last).rev().filter(here).find(|k| *k < last && open[*k].is_some()).unwrap_or(first);
            out.push((of + 1, of, "t"));
            before = Some((of, false));
            continue;
        };
        // Those over it that the row does not say, or says again, are of the row before.
        let mut same = level;
        for k in (0..level).rev().filter(|k| places[*k] != *column) {
            if let Some((_, l)) = row.iter().find(|x| x.0 == places[k]) {
                if open[k].as_ref() != Some(l) {
                    same = k;
                    open[k] = Some(l.clone());
                }
            }
        }
        open[level] = Some(label.clone());
        open[level + 1..].fill(None);
        out.push((level + 1, same, ""));
        before = Some((level, level < last));
    }
    out
}

/// The lines as they are written: each run of equal ones, with how many there are.
pub(super) fn told(lines: &[Line]) -> String {
    let runs = lines.chunk_by(|a, b| a == b).map(|r| {
        let (levels, same, kind) = r[0];
        let times = if r.len() > 1 { format!("*{}", r.len()) } else { String::new() };
        format!("{levels}.{same}{kind}{times}")
    });
    runs.collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(rows: &[&[&str]], places: &[u32], ends: usize, items: &[&[&str]]) -> String {
        let rows: Vec<Vec<(u32, String)>> = rows.iter().map(|r| r.iter().enumerate().filter(|x| !x.1.is_empty()).map(|(c, t)| (c as u32, t.to_string())).collect()).collect();
        told(&lines(&rows, places, ends, &|k, t| items[k].contains(&t.as_str())))
    }

    #[test]
    fn each_form() {
        let items: &[&[&str]] = &[&["2024", "2025"], &["ene", "feb"]];
        // Tabular, with the labels of outside once or in every row.
        let rows: &[&[&str]] = &[&["2024", "ene"], &["", "feb"], &["2024 Total"], &["2025", "ene"], &["2025 Total"], &["Total"]];
        assert_eq!(of(rows, &[0, 1], 1, items), "2.0 2.1 1.0t 2.0 1.0t 1.0g");
        let rows: &[&[&str]] = &[&["2024", "ene"], &["2024", "feb"], &["2025", "ene"]];
        assert_eq!(of(rows, &[0, 1], 0, items), "2.0 2.1 2.0");
        // The subtotal over its detail, a folded one and an empty row.
        let rows: &[&[&str]] = &[&["2024"], &["", "ene"], &["", "feb"], &[], &["2025"], &["Total"]];
        assert_eq!(of(rows, &[0, 1], 1, items), "1.0 2.1*2 2.0b 1.0 1.0g");
        // All in one column.
        let rows: &[&[&str]] = &[&["2024"], &["ene"], &["feb"], &["2024 Total"], &["2025"], &["feb"]];
        assert_eq!(of(rows, &[0, 0], 0, items), "1.0 2.1*2 1.0t 1.0 2.1");
        // An item of the last field is one even if its name is another now.
        let rows: &[&[&str]] = &[&["2024", "January"], &["", "February"]];
        assert_eq!(of(rows, &[0, 1], 0, items), "2.0 2.1");
    }
}
