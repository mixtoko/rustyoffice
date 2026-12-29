//! Sorting with the options of the Sort dialog: case sensitive, natural order (`item 2` before
//! `item 10`), a custom order (weekdays, months) and left to right (sorting columns).
use ooxml::light_sort::LightSort;
use crate::edit::{Content, Editor, R, MAX_CELLS};
use crate::eval::{cell_value, compare, compare_numbers, compare_texts, Value};
use crate::{functions, Color, Range, Workbook, MAX_COLS, MAX_ROWS};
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
    /// Only the contents move: each cell keeps the look that it has.
    pub still_formats: bool,
}

/// What is looked at in the cells of a key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum By {
    Value,
    /// Those with this background go first (`None`: without one); in descending order, last.
    Fill(Option<Color>),
    /// The same with the colour of the letters (`None`: automatic).
    Letters(Option<Color>),
}
/// A column to sort by, or a row when sorting left to right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SortKey {
    pub at: u32,
    pub by: By,
    pub descending: bool,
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

fn text_cmp((va, a): (&Value, &str), (vb, b): (&Value, &str), o: &SortOptions) -> Ordering {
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
        compare(va, vb).unwrap_or(Ordering::Equal)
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
            text_cmp((a, x), (b, y), o)
        }
        (x, y) => compare(x, y).unwrap_or(Equal),
    }
}

/// Where each line goes: the places, and the line that goes in each one.
struct Order {
    r: Range,
    places: Vec<u32>,
    lines: Vec<u32>,
}

fn order(l: &Workbook, i: usize, r: Range, keys: &[SortKey], header: bool, o: &SortOptions) -> R<Order> {
    let h = &l.sheets[i];
    // The cells have to be unlocked too: that is seen when they are written.
    crate::protection::allowed(h, crate::protection::Permission::Sort)?;
    if h.merged.iter().any(|m| crate::areas::intersect(*m, r).is_some()) {
        return Err("No se puede ordenar con celdas combinadas".into());
    }
    let r = Range { f1: r.f1.min(h.used.0.max(1) - 1).max(r.f0), c1: r.c1.min(h.used.1.max(1) - 1).max(r.c0), ..r };
    // An array goes with its line only if it is all in it.
    let apart = |a: Range| crate::areas::intersect(a, r).is_some_and(|x| x != a || if o.columns { x.c0 != x.c1 } else { x.f0 != x.f1 });
    if h.arrays.wide().any(|a| apart(a.range)) {
        return Err("No se puede ordenar con fórmulas matriciales que ocupan varias filas".into());
    }
    let (a, b) = if o.columns { (r.c0 + header as u32, r.c1) } else { (r.f0 + header as u32, r.f1) };
    // A filter hides rows, that stay where they are; columns are all sorted.
    // The totals after them stay there.
    let b = match () {
        _ if a > b => b,
        _ if o.columns => crate::list_totals::end_of_columns(h, r, a, b)?.saturating_sub(1),
        _ => crate::list_totals::end_of_data(h, r, a, b)?.saturating_sub(1),
    };
    let places: Vec<u32> = if a > b { vec![] } else { (a..=b).filter(|x| o.columns || !h.filtered(*x)).collect() };
    let value = |x: u32, k: &SortKey| {
        let (f, c) = if o.columns { (k.at, x) } else { (x, k.at) };
        match k.by {
            By::Value => cell_value(l, h, f, c),
            By::Fill(color) => Value::Num((l.shown_color(h, f, c, true) != color) as u8 as f64),
            By::Letters(color) => Value::Num((l.shown_color(h, f, c, false) != color) as u8 as f64),
        }
    };
    let Some((first, rest)) = keys.split_first() else { return Ok(Order { r, lines: places.clone(), places }) };
    // The first key goes with its line, and the others, that are looked at only when it is the same, apart.
    let others: Vec<Value> = places.iter().flat_map(|&x| rest.iter().map(move |k| (x, k))).map(|(x, k)| value(x, k)).collect();
    let mut lines: Vec<(u32, u32, Value)> = places.iter().zip(0..).map(|(&x, n)| (x, n, value(x, first))).collect();
    let plain = !o.natural && !o.case_sensitive && o.custom.is_none();
    let by = |k: &SortKey, a: &Value, b: &Value| {
        // Two numbers or two texts, that are nearly all, go straight.
        let c = match (a, b) {
            (Value::Num(x), Value::Num(y)) => compare_numbers(*x, *y).unwrap_or(Ordering::Equal),
            (Value::Txt(x), Value::Txt(y)) if plain => compare_texts(x, y),
            _ => {
                let c = compare_with(a, b, o);
                // Empty ones go last in descending order too.
                return if k.descending && !matches!(a, Value::Empty) && !matches!(b, Value::Empty) { c.reverse() } else { c };
            }
        };
        if k.descending { c.reverse() } else { c }
    };
    crate::apart::go_on()?;
    lines.light_sort_by(|a, b| {
        let mut c = by(first, &a.2, &b.2);
        for (k, key) in rest.iter().enumerate() {
            if c != Ordering::Equal {
                break;
            }
            let at = |n: u32| &others[n as usize * rest.len() + k];
            c = by(key, at(a.1), at(b.1));
        }
        c
    });
    crate::apart::go_on()?;
    Ok(Order { r, places, lines: lines.into_iter().map(|x| x.0).collect() })
}

/// The style of each cell of a range, to leave it as it was after moving what they have.
struct Looks(std::collections::HashMap<(u32, u32), u16>);
impl Looks {
    fn of(l: &Workbook, i: usize, r: Range) -> Looks {
        Looks(l.sheets[i].in_range(r).map(|(f, c)| ((f, c.col as u32), c.style)).collect())
    }
    fn back(mut self, s: &mut Editor, l: &mut Workbook, i: usize, r: Range) -> R<()> {
        let h = &l.sheets[i];
        let mut v = vec![];
        for (f, c) in h.in_range(r) {
            let p = (f, c.col as u32);
            let was = self.0.remove(&p).unwrap_or_else(|| h.style_without(p.0, p.1));
            if was != c.style {
                v.push((p.0, p.1, None, Some(was)));
            }
        }
        v.extend(self.0.into_iter().map(|((f, c), t)| (f, c, None, Some(t))));
        if v.is_empty() { Ok(()) } else { s.change(l, i, v, r) }
    }
}

impl Editor {
    /// Sorts the rows of `r` by the columns of `keys` (descending or not), or its columns by
    /// those rows when sorting left to right. With `header` the first row (or column) stays.
    pub fn sort_with(&mut self, l: &mut Workbook, i: usize, r: Range, keys: &[(u32, bool)], header: bool, o: SortOptions) -> R<()> {
        let keys: Vec<SortKey> = keys.iter().map(|&(at, descending)| SortKey { at, by: By::Value, descending }).collect();
        self.sort_keys(l, i, r, &keys, header, o)
    }
    /// The same by values or by colours.
    pub fn sort_keys(&mut self, l: &mut Workbook, i: usize, r: Range, keys: &[SortKey], header: bool, o: SortOptions) -> R<()> {
        if keys.is_empty() {
            return Ok(());
        }
        let x = order(l, i, r, keys, header, &o)?;
        let (r, id) = (x.r, self.version());
        let put = |s: &mut Editor, l: &mut Workbook| if o.columns { s.put_columns(l, i, x) } else { s.put_back(l, i, r, &x.places, &x.lines) };
        if o.still_formats {
            let looks = Looks::of(l, i, r);
            self.joined(l, |s, l| {
                put(s, l)?;
                looks.back(s, l, i, r)
            })?;
        } else {
            put(self, l)?;
        }
        self.heights_since(l, i, r.f0..=r.f1.min(r.f0 + 5000), id);
        Ok(())
    }
    /// Leaves the data as they are and a sorted copy, that starts at that cell of that sheet.
    /// Returns where it is. Formulas read from there what they read from their place, as when pasting.
    pub fn sort_to(&mut self, l: &mut Workbook, i: usize, r: Range, keys: &[SortKey], header: bool, o: SortOptions, (j, f0, c0): (usize, u32, u32)) -> R<Range> {
        let x = order(l, i, r, keys, header, &o)?;
        let r = x.r;
        // Only the rows that are seen are copied.
        let rows = (r.f0..=r.f1).filter(|f| !l.sheets[i].filtered(*f)).count() as u32;
        if f0 as u64 + rows as u64 > MAX_ROWS as u64 || c0 as u64 + (r.c1 - r.c0) as u64 >= MAX_COLS as u64 {
            return Err("No cabe en la hoja a partir de esa celda".into());
        }
        let dest = Range { f0, c0, f1: f0 + rows.max(1) - 1, c1: c0 + r.c1 - r.c0 };
        crate::filter_more::landing(l, (i, r), (j, dest))?;
        let id = self.version();
        let copied = Self::copy(l, i, r, String::new(), false);
        self.joined(l, |s, l| {
            s.paste(l, j, dest, &copied, false)?;
            // Where each line is in the copy.
            let first = if o.columns { c0 } else { f0 } + header as u32;
            let at: std::collections::HashMap<u32, u32> = x.places.iter().copied().zip(first..).collect();
            let places: Vec<u32> = x.places.iter().filter_map(|p| at.get(p).copied()).collect();
            let lines: Vec<u32> = x.lines.iter().filter_map(|p| at.get(p).copied()).collect();
            let looks = o.still_formats.then(|| Looks::of(l, j, dest));
            if o.columns { s.put_columns(l, j, Order { r: dest, places, lines })? } else { s.put_back(l, j, dest, &places, &lines)? }
            looks.map_or(Ok(()), |v| v.back(s, l, j, dest))
        })?;
        self.heights_since(l, j, dest.f0..=dest.f1.min(dest.f0 + 5000), id);
        Ok(dest)
    }
    fn put_columns(&mut self, l: &mut Workbook, i: usize, x: Order) -> R<()> {
        let (h, r) = (&l.sheets[i], x.r);
        if (r.f1 - r.f0 + 1) as u64 * x.places.len() as u64 > MAX_CELLS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        let mut v = vec![];
        for (&to, &from) in x.places.iter().zip(&x.lines).filter(|p| p.0 != p.1) {
            for f in r.f0..=r.f1 {
                if h.cell(f, from).is_none() && h.cell(f, to).is_none() {
                    continue;
                }
                let mut x = Self::content(l, i, f, from);
                x.formula = x.formula.map(|t| functions::carried(&t, 0, to as i64 - from as i64, &h.name));
                v.push((f, to, Some(if h.cell(f, from).is_some() { x } else { Content::empty() }), Some(h.style(f, from))));
            }
        }
        let area = match (x.places.first(), x.places.last()) {
            (Some(a), Some(b)) if !v.is_empty() => Range { c0: *a, c1: *b, ..r },
            _ => return Ok(()),
        };
        if !Self::hangs(l, i, area) {
            return self.change(l, i, v, r);
        }
        let to: std::collections::HashMap<u32, u32> = x.lines.iter().copied().zip(x.places.iter().copied()).collect();
        self.whole(l, (i, r), |s, l| {
            s.unrecorded(|s| s.change(l, i, v, r))?;
            s.along(l, i, area, &|f, c| Some((f, if (r.f0..=r.f1).contains(&f) { to.get(&c).copied().unwrap_or(c) } else { c })))
        })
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

    /// The stripes of a list stay when what moves is only what it says.
    #[test]
    fn formats_that_stay() {
        use crate::stylize::Restyle;
        let (mut l, mut e) = crate::pivot::tests::workbook(&["n;t", "3;c", "1;a", "2;b"]);
        e.style(&mut l, 0, Range::read("A2:B2").unwrap(), &|_, _| vec![Restyle::Bold(true)]).unwrap();
        let bold = |l: &Workbook, i: usize, c: u32| (0..4).map(|f| l.styles.font(l.styles.style(l.sheets[i].style(f, c))).bold).collect::<Vec<_>>();
        let text = |l: &Workbook, c: u32| (0..4).map(|f| l.visible(&l.sheets[0], f, c)).collect::<String>();
        let key = [SortKey { at: 0, by: By::Value, descending: false }];
        let r = Range::read("A1:B4").unwrap();
        let still = SortOptions { still_formats: true, ..Default::default() };
        e.sort_keys(&mut l, 0, r, &key, true, still).unwrap();
        assert_eq!((text(&l, 1), bold(&l, 0, 0)), ("tabc".into(), vec![false, true, false, false]));
        e.undo(&mut l, false).unwrap();
        assert_eq!((text(&l, 1), bold(&l, 0, 0)), ("tcab".into(), vec![false, true, false, false]), "one step");
        assert_eq!(e.sort_to(&mut l, 0, r, &key, true, still, (0, 0, 4)).unwrap().a1(), "E1:F4");
        assert_eq!((text(&l, 5), bold(&l, 0, 5)), ("tabc".into(), vec![false, true, false, false]));
        e.undo(&mut l, false).unwrap();
        e.sort_keys(&mut l, 0, r, &key, true, Default::default()).unwrap();
        assert_eq!((text(&l, 1), bold(&l, 0, 0)), ("tabc".into(), vec![false, false, false, true]));
    }

    /// A row that is lower than its text stays so if nothing was sorted or pasted: it would grow
    /// without a step to undo it, or as part of the one before, that has nothing to do with it.
    #[test]
    fn what_changes_nothing_grows_no_row() {
        use crate::paste::{Paste, Special};
        use crate::stylize::Restyle;
        let r = |a: &str| Range::read(a).unwrap();
        let (mut l, mut e) = crate::pivot::tests::workbook(&["t;n", "a long text that takes several lines;1", "b;2"]);
        e.style(&mut l, 0, r("A2:A2"), &|_, _| vec![Restyle::Fit(true)]).unwrap();
        // Another column, and then the text needs more lines than its row has.
        e.width(&mut l, 0, 0, 0, 40.).unwrap();
        let heights = |l: &Workbook| (0..6).map(|f| l.sheets[0].height.size(f)).collect::<Vec<_>>();
        let (was, steps) = (heights(&l), e.done.len());
        type Act = fn(&mut Editor, &mut Workbook, Range) -> R<()>;
        let acts: [(&str, Act); 5] = [
            ("sort", |e, l, r| e.sort(l, 0, r, 1, false)),
            ("sort columns", |e, l, r| e.sort_with(l, 0, r, &[(1, true)], true, SortOptions { columns: true, ..Default::default() })),
            ("still formats", |e, l, r| e.sort_with(l, 0, r, &[(1, false)], false, SortOptions { still_formats: true, ..Default::default() })),
            ("paste no blanks", |e, l, r| {
                let c = Editor::copy(l, 0, Range { f0: 10, c0: 3, f1: 11, c1: 4 }, String::new(), false);
                e.paste_special(l, 0, r, &c, Special { what: Paste::Formulas, skip_blanks: true, ..Default::default() }).map(drop)
            }),
            ("paste nothing", |e, l, _| {
                let c = Editor::copy(l, 0, Range { f0: 10, c0: 3, f1: 11, c1: 4 }, String::new(), false);
                e.paste(l, 0, Range { f0: 1, c0: 4, f1: 1, c1: 4 }, &c, false).map(drop)
            }),
        ];
        for (what, act) in acts {
            act(&mut e, &mut l, r("A2:B3")).unwrap();
            if e.done.len() == steps {
                assert_eq!(heights(&l), was, "{what}");
            } else {
                assert_eq!(what, "paste nothing");
                e.undo(&mut l, false).unwrap();
            }
        }
        // What does change something makes it as tall as its text, and is undone whole.
        e.sort(&mut l, 0, r("A2:B3"), 1, true).unwrap();
        assert!(heights(&l)[2] > was[2] * 2., "{:?}", heights(&l));
        e.undo(&mut l, false).unwrap();
        assert_eq!((heights(&l), e.done.len()), (was, steps));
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
