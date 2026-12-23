//! Sorting with the options of the Sort dialog: case sensitive, natural order (`item 2` before
//! `item 10`), a custom order (weekdays, months) and left to right (sorting columns).
use ooxml::light_sort::LightSort;
use crate::edit::{Content, Editor, R, MAX_CELLS};
use crate::eval::{compare, cell_value, Value};
use crate::{functions, Workbook, Range};
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SortOptions {
    /// Lowercase before uppercase when the letters are the same.
    pub case_sensitive: bool,
    /// Numbers inside texts compare as numbers.
    pub natural: bool,
    /// Texts of this list of `fill::LISTS` go in its order, before the rest.
    pub custom: Option<usize>,
    /// Sort the columns of the range by some of its rows.
    pub columns: bool,
}

/// Text cut into runs of digits and of the rest.
fn chunks(s: &str) -> Vec<(bool, &str)> {
    let mut v = vec![];
    let mut start = 0;
    let mut digit = None;
    for (i, c) in s.char_indices() {
        let d = c.is_ascii_digit();
        if digit.is_some_and(|x| x != d) {
            v.push((digit.unwrap_or(false), &s[start..i]));
            start = i;
        }
        digit = Some(d);
    }
    if start < s.len() {
        v.push((digit.unwrap_or(false), &s[start..]));
    }
    v
}

fn text_cmp(a: &str, b: &str, o: &SortOptions) -> Ordering {
    let plain = |x: &str, y: &str| compare(&Value::Txt(x.into()), &Value::Txt(y.into())).unwrap_or(Ordering::Equal);
    let mut r = if o.natural {
        let (x, y) = (chunks(a), chunks(b));
        let mut r = Ordering::Equal;
        for (p, q) in x.iter().zip(&y) {
            r = match (p.0, q.0) {
                (true, true) => {
                    let (m, n) = (p.1.trim_start_matches('0'), q.1.trim_start_matches('0'));
                    m.len().cmp(&n.len()).then_with(|| m.cmp(n))
                }
                _ => plain(p.1, q.1),
            };
            if r != Ordering::Equal {
                break;
            }
        }
        r.then_with(|| x.len().cmp(&y.len()))
    } else {
        plain(a, b)
    };
    if r == Ordering::Equal && o.case_sensitive {
        // As in LibreOffice: «a» before «A».
        r = a.chars().map(char::is_uppercase).cmp(b.chars().map(char::is_uppercase));
    }
    r
}

/// Order of two values: empty ones and errors last, numbers before texts.
pub fn compare_with(a: &Value, b: &Value, o: &SortOptions) -> Ordering {
    use Ordering::*;
    match (a, b) {
        (Value::Empty, Value::Empty) => Equal,
        (Value::Empty, _) => Greater,
        (_, Value::Empty) => Less,
        (Value::Error(_), Value::Error(_)) => Equal,
        (Value::Error(_), _) => Greater,
        (_, Value::Error(_)) => Less,
        (Value::Txt(x), Value::Txt(y)) => {
            if let Some(list) = o.custom {
                match (crate::fill::find(x, Some(list)), crate::fill::find(y, Some(list))) {
                    (Some(p), Some(q)) => return p.1.cmp(&q.1),
                    (Some(_), None) => return Less,
                    (None, Some(_)) => return Greater,
                    _ => {}
                }
            }
            text_cmp(x, y, o)
        }
        (x, y) => compare(x, y).unwrap_or(Equal),
    }
}

impl Editor {
    /// Sorts the rows of `r` by the columns of `keys` (descending or not), or its columns by
    /// those rows when sorting left to right. With `header` the first row (or column) stays.
    pub fn sort_with(&mut self, l: &mut Workbook, i: usize, r: Range, keys: &[(u32, bool)], header: bool, o: SortOptions) -> R<()> {
        let h = &l.sheets[i];
        if keys.is_empty() {
            return Ok(());
        }
        if h.merged.iter().any(|m| m.f0 <= r.f1 && m.f1 >= r.f0 && m.c0 <= r.c1 && m.c1 >= r.c0) {
            return Err("No se puede ordenar con celdas combinadas".into());
        }
        let r = Range { f1: r.f1.min(h.used.0.max(1) - 1).max(r.f0), c1: r.c1.min(h.used.1.max(1) - 1).max(r.c0), ..r };
        let (a0, a1) = if o.columns { (r.c0 + header as u32, r.c1) } else { (r.f0 + header as u32, r.f1) };
        if a0 > a1 {
            return Ok(());
        }
        if (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64 > MAX_CELLS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        // A filter hides rows; columns are all sorted.
        let sites: Vec<u32> = (a0..=a1).filter(|x| o.columns || !h.filtered(*x)).collect();
        let value = |x: u32, k: u32| if o.columns { cell_value(l, h, k, x) } else { cell_value(l, h, x, k) };
        let mut lines: Vec<(u32, Vec<Value>)> = sites.iter().map(|&x| (x, keys.iter().map(|k| value(x, k.0)).collect())).collect();
        lines.light_sort_by(|a, b| {
            for (k, (_, desc)) in keys.iter().enumerate() {
                let c = compare_with(&a.1[k], &b.1[k], &o);
                let empty = matches!(a.1[k], Value::Empty) || matches!(b.1[k], Value::Empty);
                let c = if *desc && !empty { c.reverse() } else { c };
                if c != Ordering::Equal {
                    return c;
                }
            }
            Ordering::Equal
        });
        let mut v = vec![];
        for (&to, (from, _)) in sites.iter().zip(&lines) {
            let from = *from;
            if from == to {
                continue;
            }
            for k in if o.columns { r.f0..=r.f1 } else { r.c0..=r.c1 } {
                let ((sf, sc), (tf, tc)) = if o.columns { ((k, from), (k, to)) } else { ((from, k), (to, k)) };
                if h.cell(sf, sc).is_none() && h.cell(tf, tc).is_none() {
                    continue;
                }
                let mut x = Self::content(l, i, sf, sc);
                x.formula = x.formula.map(|t| functions::shift(&t, tf as i64 - sf as i64, tc as i64 - sc as i64));
                let style = h.style(sf, sc);
                v.push((tf, tc, Some(if h.cell(sf, sc).is_some() { x } else { Content::empty() }), Some(style)));
            }
        }
        self.change(l, i, v, r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::Package;

    #[test]
    fn options_change_the_order() {
        fn sorted(mut v: Vec<&'static str>, o: SortOptions) -> Vec<&'static str> {
            let t = |s: &str| Value::Txt(s.into());
            v.sort_by(|a, b| compare_with(&t(a), &t(b), &o));
            v
        }
        let o = SortOptions::default();
        assert_eq!(sorted(vec!["item 10", "item 2", "Item 1"], o), ["Item 1", "item 10", "item 2"]);
        assert_eq!(sorted(vec!["item 10", "item 2", "Item 1"], SortOptions { natural: true, ..o }), ["Item 1", "item 2", "item 10"]);
        assert_eq!(sorted(vec!["B", "a", "A", "b"], SortOptions { case_sensitive: true, ..o }), ["a", "A", "b", "B"]);
        let months = Some(crate::fill::find("enero", None).unwrap().0);
        assert_eq!(sorted(vec!["marzo", "otro", "Enero", "febrero"], SortOptions { custom: months, ..o }), ["Enero", "febrero", "marzo", "otro"]);
    }

    #[test]
    fn sorts_columns_left_to_right() {
        let b = crate::blank::template("Hoja1").write().unwrap();
        let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        let w = |f: u32, c: u32, s: &str| (f, c, s.to_string());
        // Row 1 is the key; column A holds labels.
        e.write(&mut l, 0, vec![w(0, 0, "mes"), w(0, 1, "marzo"), w(0, 2, "enero"), w(0, 3, "febrero"), w(1, 0, "n"), w(1, 1, "3"), w(1, 2, "1"), w(1, 3, "2"), w(2, 1, "=B2*10")]).unwrap();
        let months = Some(crate::fill::find("enero", None).unwrap().0);
        let r = Range::read("A1:D3").unwrap();
        e.sort_with(&mut l, 0, r, &[(0, false)], true, SortOptions { columns: true, custom: months, ..Default::default() }).unwrap();
        let row = |l: &Workbook, f: u32| (0..4).map(|c| l.visible(&l.sheets[0], f, c)).collect::<Vec<_>>();
        assert_eq!(row(&l, 0), ["mes", "enero", "febrero", "marzo"]);
        assert_eq!(row(&l, 1), ["n", "1", "2", "3"]);
        assert_eq!(l.sheets[0].formula(2, 3).as_deref(), Some("D2*10"));
        // Rows, descending, case sensitive.
        e.write(&mut l, 0, vec![w(5, 0, "B"), w(6, 0, "a"), w(7, 0, "A"), w(8, 0, "b")]).unwrap();
        e.sort_with(&mut l, 0, Range::read("A6:A9").unwrap(), &[(0, true)], false, SortOptions { case_sensitive: true, ..Default::default() }).unwrap();
        assert_eq!((5..9).map(|f| l.visible(&l.sheets[0], f, 0)).collect::<Vec<_>>(), ["B", "b", "A", "a"]);
    }
}
