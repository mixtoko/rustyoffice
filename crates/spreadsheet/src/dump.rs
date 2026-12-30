//! Carries the changes of a sheet into its XML, leaving everything else as it was.
use ooxml::light_sort::LightSort as _;
use crate::chunks::{attributes, with_attrs, children, split, next, Chunk};
use crate::{letters, cell_ref, Cell, Formula, Sheet, Workbook, Kind, MAX_COLS, MAX_ROWS};
use ooxml::tree::{escape, Tree, Elem, Child};
use ooxml::Error;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

pub const STYLE: u8 = 1;
/// The result of a formula that is still the same.
pub const VALUE: u8 = 2;
pub const CONTENT: u8 = 4;

#[derive(Clone, Debug, Default)]
pub struct Changes {
    pub cells: crate::marks::Marks,
    /// Rows with another height (in pixels, and whether the user set it) or another style.
    pub rows: BTreeMap<u32, (Option<(f32, bool)>, bool)>,
    /// Columns with another width or another style, in order.
    pub cols: Vec<(u32, u32, Option<f32>, Option<u16>)>,
    pub merged: bool,
    pub frozen: bool,
    pub filter: bool,
    pub print: bool,
    /// The outline changed: rows in `rows` get their levels written again.
    pub outline: bool,
    /// Height of the rows that say nothing.
    pub default_height: bool,
    /// Width of the columns that say nothing.
    pub default_width: bool,
    /// Whether the rows that are not in the file are hidden.
    pub rest: bool,
    pub show_formulas: bool,
    /// What the view shows: grid lines, headers and zeros.
    pub view: bool,
    pub rtl: bool,
    /// What marks a formula as a dynamic array in this file (`cm`).
    pub dynamic: u32,
    /// Relationship to its drawing, if it is new.
    pub drawing: Option<String>,
    /// Its rows are not in the part, but here, and what has been done to them.
    pub(crate) moved: Option<crate::later::Moved>,
    /// The part has, or will have with `cells`, the result of all its formulas.
    pub(crate) results: bool,
    /// Its part has no rows yet: all those of the sheet have to be written.
    pub(crate) all: bool,
}
impl Changes {
    /// Notes the width or the style of some columns. What later ones say again is forgotten, so
    /// that formatting the same columns all day long does not pile up.
    pub(crate) fn column(&mut self, c: Columns) {
        if let Some(u) = self.cols.last_mut().filter(|u| u.1.checked_add(1) == Some(c.0) && (u.2.map(f32::to_bits), u.3) == (c.2.map(f32::to_bits), c.3)) {
            u.1 = c.1;
            return;
        }
        self.cols.push(c);
        if self.cols.len() >= 64 && self.cols.len().is_power_of_two() {
            let mut said = [vec![false; MAX_COLS as usize], vec![false; MAX_COLS as usize]];
            let mut keep: Vec<bool> = self.cols.iter().rev().map(|(a, b, w, s)| {
                let mut needed = false;
                for c in *a as usize..(*b as usize + 1).min(MAX_COLS as usize) {
                    needed |= w.is_some() && !said[0][c] || s.is_some() && !said[1][c];
                    // A hidden column keeps the width it had.
                    said[0][c] |= w.is_some_and(|w| w != 0.);
                    said[1][c] |= s.is_some();
                }
                needed
            }).collect();
            self.cols.retain(|_| keep.pop().unwrap_or(true));
        }
    }
    pub fn empty(&self) -> bool {
        self.cells.is_empty() && self.rows.is_empty() && self.cols.is_empty() && !self.merged && !self.frozen && !self.filter && !self.print && !self.outline && !self.default_height && !self.default_width && !self.rest && !self.show_formulas && !self.view && !self.rtl && self.drawing.is_none() && self.moved.is_none() && !self.all
    }
}

/// Order the format requires for the parts of a sheet.
pub(crate) const ORDER: &[&str] = &[
    "sheetPr", "dimension", "sheetViews", "sheetFormatPr", "cols", "sheetData", "sheetCalcPr", "sheetProtection", "protectedRanges", "scenarios",
    "autoFilter", "sortState", "dataConsolidate", "customSheetViews", "mergeCells", "phoneticPr", "conditionalFormatting", "dataValidations",
    "hyperlinks", "printOptions", "pageMargins", "pageSetup", "headerFooter", "rowBreaks", "colBreaks", "customProperties", "cellWatches",
    "ignoredErrors", "smartTags", "drawing", "legacyDrawing", "legacyDrawingHF", "picture", "oleObjects", "controls", "webPublishItems", "tableParts", "extLst",
];
pub(crate) use ooxml::tree::insert;

/// Cell text: what XML does not allow goes as `_x0001_`.
fn cell_text(s: &str) -> String {
    escape(&ooxml::escape_x(s))
}

#[allow(clippy::too_many_arguments)]
fn cell(o: &mut String, l: &Workbook, h: &Sheet, pre: &str, (f, c): (u32, u32), what: u8, dynamic: u32, before: Option<&Chunk>) -> Result<(), Error> {
    let Some(x) = h.cell(f, c) else { return Ok(()) };
    this_cell(o, l, h, pre, (f, c), x, what, dynamic, before)
}
/// Most of them: a number or a text. `false`: it is another thing.
fn plain_cell(o: &mut String, l: &Workbook, h: &Sheet, pre: &str, f: u32, x: &Cell) -> bool {
    if x.formula || !matches!(x.kind, Kind::Num | Kind::Inline | Kind::SharedStr) || x.kind == Kind::SharedStr && l.texts.is_new(x.datum) || !h.no_value.is_empty() || !h.data_tables.is_empty() {
        return false;
    }
    let _ = write!(o, "<{pre}c r=\"{}{}\"", letters(x.col as u32), f + 1);
    if x.style > 0 {
        let _ = write!(o, " s=\"{}\"", x.style);
    }
    let _ = match x.kind {
        Kind::Num => write!(o, "><{pre}v>{}</{pre}v></{pre}c>", f64::from_bits(x.datum)),
        Kind::SharedStr => write!(o, " t=\"s\"><{pre}v>{}</{pre}v></{pre}c>", x.datum),
        _ => write!(o, " t=\"inlineStr\"><{pre}is><{pre}t xml:space=\"preserve\">{}</{pre}t></{pre}is></{pre}c>", cell_text(l.raw(h, x))),
    };
    true
}
#[allow(clippy::too_many_arguments)]
fn this_cell(o: &mut String, l: &Workbook, h: &Sheet, pre: &str, (f, c): (u32, u32), x: &Cell, what: u8, dynamic: u32, before: Option<&Chunk>) -> Result<(), Error> {
    let style = (x.style > 0).then(|| x.style.to_string());
    if let Some(t) = before.filter(|_| what == STYLE) {
        let a = with_attrs(t.attrs, &[("s", style)]);
        let _ = if t.inside.is_empty() { write!(o, "<{}{a}/>", t.name) } else { write!(o, "<{}{a}>{}</{}>", t.name, t.inside, t.name) };
        return Ok(());
    }
    let no_value = h.no_value.contains(&(f, c));
    let array = h.arrays.at(f, c).filter(|a| x.formula && a.fill != crate::arrays::Fill::Table);
    let formula = if !x.formula {
        h.data_tables.iter().find(|t| (t.range.f0, t.range.c0) == (f, c)).map(|t| t.write(pre)).unwrap_or_default()
    } else {
        let original = match before {
            Some(t) if what & CONTENT == 0 => children(t.inside)?.into_iter().find(|e| e.local() == "f").map(|e| e.all(t.inside).to_string()),
            _ => None,
        };
        original.unwrap_or_else(|| {
            let array = array.map(|a| format!(" t=\"array\" ref=\"{}\"", a.range.a1())).unwrap_or_default();
            h.formula(f, c).map(|t| format!("<{pre}f{array}>{}</{pre}f>", escape(&t))).unwrap_or_default()
        })
    };
    let v = |t: &str| format!("<{pre}v>{t}</{pre}v>");
    let (kind, value) = match x.kind {
        _ if no_value => ("", String::new()),
        Kind::Blank => ("", String::new()),
        Kind::Num => ("", v(&f64::from_bits(x.datum).to_string())),
        Kind::Bool => ("b", v(if x.datum != 0 { "1" } else { "0" })),
        // Excel gives these two another name in the file and computes them when it opens it.
        Kind::Error if x.datum == crate::eval::SPILL as u64 || x.datum == crate::eval::CALC as u64 && array.is_some() => ("e", v("#VALUE!")),
        Kind::Error => ("e", v(crate::error_name(x.fault()).unwrap_or("#VALUE!"))),
        _ if x.formula => ("str", v(&cell_text(l.raw(h, x)))),
        Kind::SharedStr if l.texts.is_new(x.datum) => {
            let mut s = format!("<{pre}is>");
            crate::rich::write(&mut s, pre, l.raw(h, x), l.rich_runs(x).unwrap_or(&[]), cell_text);
            ("inlineStr", s + &format!("</{pre}is>"))
        }
        Kind::SharedStr => ("s", v(&x.datum.to_string())),
        Kind::Inline => ("inlineStr", format!("<{pre}is><{pre}t xml:space=\"preserve\">{}</{pre}t></{pre}is>", cell_text(l.raw(h, x)))),
    };
    // A formula that stays the same keeps its marks, like the one of dynamic arrays.
    let rest = before.filter(|_| x.formula && what & CONTENT == 0).map(|t| with_attrs(t.attrs, &[("r", None), ("s", None), ("t", None), ("vm", None)])).unwrap_or_default();
    // One that says nothing would stay without format when its row or its column get one.
    if formula.is_empty() && value.is_empty() && style.is_none() && rest.is_empty() && h.style_without(f, c) == 0 {
        return Ok(());
    }
    let _ = write!(o, "<{pre}c r=\"{}{}\"", letters(c), f + 1);
    if let Some(s) = style {
        let _ = write!(o, " s=\"{s}\"");
    }
    if !kind.is_empty() {
        let _ = write!(o, " t=\"{kind}\"");
    }
    o.push_str(&rest);
    if let Some(n) = x.vm() {
        let _ = write!(o, " vm=\"{n}\"");
    }
    if dynamic > 0 && what & CONTENT != 0 && array.is_some_and(|a| a.is_dynamic()) {
        let _ = write!(o, " cm=\"{dynamic}\"");
    }
    if formula.is_empty() && value.is_empty() {
        o.push_str("/>");
    } else {
        let _ = write!(o, ">{formula}{value}</{pre}c>");
    }
    Ok(())
}

fn row(o: &mut String, l: &Workbook, h: &Sheet, pre: &str, f: u32, k: &Changes, before: Option<&Chunk>) -> Result<(), Error> {
    let row_change = k.rows.get(&f);
    let mut v: Vec<(&str, Option<String>)> = vec![("spans", None)];
    if let Some((height, style)) = row_change {
        if let Some((a, own)) = height {
            v.push(("hidden", (*a == 0.).then(|| "1".into())));
            // When a row is hidden its height is noted, for when it comes back.
            let a = if *a > 0. || a.is_nan() { a } else { h.previous_heights.get(&f).unwrap_or(a) };
            let own = &(*own && (*a == 0. || h.fixed_heights.binary_search(&f).is_ok()));
            if a.is_nan() {
                v.extend([("ht", None), ("customHeight", None)]);
            } else if *a > 0. {
                v.push(("ht", Some(((*a * 72. / 96. * 100.).round() / 100.).to_string())));
                v.push(("customHeight", own.then(|| "1".into())));
            }
        }
        if *style {
            let e = h.rows.binary_search_by_key(&f, |x| x.num).ok().and_then(|i| h.rows[i].style());
            v.push(("s", e.map(|e| e.to_string())));
            v.push(("customFormat", e.map(|_| "1".into())));
        }
    }
    if k.outline || before.is_none() {
        v.extend(crate::outline::row_attrs(&h.outline, f));
    }
    // With the others hidden all at once, one that the file did not have would be seen for being in it.
    if before.is_none() && h.rest_is_hidden() && h.height.size(f) == 0. && !v.iter().any(|x| x.0 == "hidden") {
        v.push(("hidden", Some("1".into())));
    }
    let a = match before {
        Some(t) => with_attrs(t.attrs, &v),
        None => with_attrs(&format!(" r=\"{}\"", f + 1), &v),
    };
    let mut changes = k.cells.row(f).peekable();
    let mut d = String::new();
    if let Some(t) = before {
        let mut col = 0;
        // The first one of a cell that is twice, in a broken file, is the one that was read.
        let mut written: Vec<u32> = vec![];
        for x in children(t.inside)? {
            if x.local() != "c" {
                d.push_str(x.all(t.inside));
                continue;
            }
            let c = x.attr("r").and_then(cell_ref).map_or(col, |r| r.1);
            if c < col && written.contains(&c) {
                continue;
            }
            col = c + 1;
            while let Some((n, q)) = changes.next_if(|n| n.0 < c) {
                written.push(n);
                cell(&mut d, l, h, pre, (f, n), q, k.dynamic, None)?;
            }
            written.push(c);
            match changes.next_if(|n| n.0 == c) {
                Some((_, q)) => cell(&mut d, l, h, pre, (f, c), q, k.dynamic, Some(&x))?,
                // Without its reference it would be in the column after the cell before, which may change.
                None if x.attr("r").is_none() => {
                    let s = x.all(t.inside);
                    let _ = write!(d, "<{} r=\"{}{}\"{}", x.name, letters(c), f + 1, &s[1 + x.name.len()..]);
                }
                None => d.push_str(x.all(t.inside)),
            }
        }
    }
    for (c, q) in changes.filter(|_| !k.all) {
        cell(&mut d, l, h, pre, (f, c), q, k.dynamic, None)?;
    }
    for x in if k.all { h.row(f) } else { &[] } {
        if !plain_cell(&mut d, l, h, pre, f, x) {
            this_cell(&mut d, l, h, pre, (f, x.col as u32), x, CONTENT | STYLE, k.dynamic, None)?;
        }
    }
    if d.is_empty() {
        // A row that says nothing is not needed.
        if attributes(&a).any(|x| x.0 != "r") {
            let _ = write!(o, "<{pre}row{a}/>");
        }
    } else {
        let _ = write!(o, "<{pre}row{a}>{d}</{pre}row>");
    }
    Ok(())
}

/// The rows of the sheet with the changes applied.
/// From this number of changed rows they are written by several threads.
const MANY: usize = 2_000;

fn rows(s: &str, l: &Workbook, h: &Sheet, pre: &str, k: &Changes, o: &mut String) -> Result<(), Error> {
    let touched: BTreeSet<u32> = k.cells.rows().chain(k.rows.keys().copied()).collect();
    let touched: Vec<u32> = touched.into_iter().collect();
    if touched.len() >= MANY {
        if rows_in_threads(s, l, h, pre, k, &touched, threads(), o).is_some() {
            return Ok(());
        }
    }
    let begin = o.len();
    if !some_rows(s, l, h, pre, k, &touched, None, o)? {
        o.truncate(begin);
        every(l, h, pre, k.dynamic, o)?;
    }
    Ok(())
}
/// All the rows of a sheet whose part has none, a few pieces at a time.
fn all_rows(l: &Workbook, h: &Sheet, pre: &str, k: &Changes, out: &mut dyn FnMut(&str) -> Result<(), Error>) -> Result<(), Error> {
    // Cells of each piece: a megabyte or so.
    const PIECE: usize = 20_000;
    let mut nums: Vec<u32> = h.rows.iter().map(|r| r.num).collect();
    if !k.rows.is_empty() {
        nums.extend(k.rows.keys());
        nums.sort_unstable();
        nums.dedup();
    }
    let piece = PIECE / (h.num_cells() / nums.len().max(1) + 1).min(PIECE) + 1;
    let write = |v: &[u32]| -> Result<String, Error> {
        let mut o = String::new();
        v.iter().try_for_each(|f| row(&mut o, l, h, pre, *f, k, None)).map(|()| o)
    };
    for some in nums.chunks(piece * threads()) {
        if some.len() <= piece {
            out(&write(some)?)?;
            continue;
        }
        let parts: Vec<Result<String, Error>> = std::thread::scope(|s| {
            let hs: Vec<_> = some.chunks(piece).map(|v| s.spawn(move || write(v))).collect();
            hs.into_iter().map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
        });
        parts.into_iter().try_for_each(|x| out(&x?))?;
    }
    Ok(())
}
/// How many threads go over the rows of a big sheet.
pub(crate) fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 4)
}
/// The rows in as many parts as threads: where each one starts, and its first row. `None` if they
/// have anything out of the ordinary.
pub(crate) fn share_out(s: &str, pre: &str, threads: usize) -> Option<Vec<(usize, u32)>> {
    if threads < 2 || s.contains("<![CDATA[") || s.contains("<!--") {
        return None;
    }
    let opener = format!("<{pre}row ");
    let mut starts = vec![(0, 0)];
    for i in 1..threads {
        let near = s.len() / threads * i;
        let near = (near..s.len()).find(|i| s.is_char_boundary(*i))?;
        let Some(at) = s[near..].find(&opener).map(|x| x + near) else { break };
        let end = at + s[at..].find('>')?;
        let f = crate::chunks::attributes(&s[at + opener.len()..end]).find(|a| a.0 == "r")?.1.trim().parse::<u32>().ok()?.checked_sub(1)?;
        if at > starts.last()?.0 {
            if f <= starts.last()?.1 {
                return None;
            }
            starts.push((at, f));
        }
    }
    Some(starts)
}
#[allow(clippy::too_many_arguments)]
/// The same with the rows shared out. `None` if they have anything out of the ordinary.
fn rows_in_threads(s: &str, l: &Workbook, h: &Sheet, pre: &str, k: &Changes, touched: &[u32], threads: usize, o: &mut String) -> Option<()> {
    let starts = share_out(s, pre, threads)?;
    let parts: Vec<Option<String>> = std::thread::scope(|scope| {
        let hs: Vec<_> = (0..starts.len())
            .map(|i| {
                let next = starts.get(i + 1);
                let part = &s[starts[i].0..next.map_or(s.len(), |x| x.0)];
                let (a, b) = (touched.partition_point(|f| *f < starts[i].1), next.map_or(touched.len(), |x| touched.partition_point(|f| *f < x.1)));
                let touched = &touched[a..b];
                scope.spawn(move || {
                    // With room to spare: growing would take twice as much for a moment.
                    let mut o = String::with_capacity(part.len() + part.len() / 8 + 4096);
                    some_rows(part, l, h, pre, k, touched, Some(next.map_or(u32::MAX, |x| x.1)), &mut o).ok()?.then_some(o)
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().ok().flatten()).collect()
    });
    let parts: Vec<String> = parts.into_iter().collect::<Option<_>>()?;
    o.reserve_exact(parts.iter().map(|x| x.len()).sum());
    parts.into_iter().for_each(|x| o.push_str(&x));
    Some(())
}
#[allow(clippy::too_many_arguments)]
/// Writes again the rows of `s` that have been touched. False if they are not in order; with
/// `below` all of them are looked at, and have to be before that one; otherwise only as far as the
/// last one touched.
fn some_rows(s: &str, l: &Workbook, h: &Sheet, pre: &str, k: &Changes, touched: &[u32], below: Option<u32>, o: &mut String) -> Result<bool, Error> {
    let mut touched = touched.iter().copied().peekable();
    let closing = format!("</{pre}row>");
    let opener = format!("<{pre}row");
    let fast = !s.contains("<![CDATA[") && !s.contains("<!--");
    let (mut i, mut clipboard) = (0, 0);
    let mut n: Option<u32> = None;
    loop {
        // Without looking inside the rows that do not change.
        let t = if fast && s[i..].starts_with(&opener) {
            let g = s[i..].find('>').ok_or_else(|| Error::Corrupt("fila incompleta".into()))? + i;
            if s.as_bytes()[g - 1] == b'/' {
                Chunk { name: &opener[1..], attrs: &s[i + opener.len()..g - 1], inside: "", begin: i, end: g + 1 }
            } else {
                let z = s[g..].find(&closing).ok_or_else(|| Error::Corrupt("fila incompleta".into()))? + g;
                Chunk { name: &opener[1..], attrs: &s[i + opener.len()..g], inside: &s[g + 1..z], begin: i, end: z + closing.len() }
            }
        } else {
            match next(s, i)? {
                Some(t) => t,
                None => break,
            }
        };
        i = t.end;
        let f = t.attr("r").and_then(|r| r.trim().parse::<u32>().ok()).map_or(n.map_or(0, |n| n + 1), |r| r.saturating_sub(1));
        if n.is_some_and(|n| f <= n) || below.is_some_and(|b| f >= b) {
            return Ok(false);
        }
        n = Some(f);
        while let Some(x) = touched.next_if(|x| *x < f) {
            o.push_str(&s[clipboard..t.begin]);
            clipboard = t.begin;
            row(o, l, h, pre, x, k, None)?;
        }
        if touched.next_if_eq(&f).is_some() {
            o.push_str(&s[clipboard..t.begin]);
            row(o, l, h, pre, f, k, Some(&t))?;
            clipboard = t.end;
        }
        if below.is_none() && touched.peek().is_none() {
            break;
        }
    }
    o.push_str(&s[clipboard..]);
    for x in touched {
        row(o, l, h, pre, x, k, None)?;
    }
    Ok(true)
}
/// For sheets with rows out of order: all of them are written again.
fn every(l: &Workbook, h: &Sheet, pre: &str, dynamic: u32, o: &mut String) -> Result<(), Error> {
    let mut k = Changes { dynamic, ..Default::default() };
    for (i, f) in h.rows.iter().enumerate() {
        k.rows.insert(f.num, (Some((h.height.size(f.num) as f32, false)), f.style().is_some()));
        for c in h.row_range(i) {
            k.cells.add((f.num, c.col as u32), CONTENT);
        }
    }
    for f in k.rows.keys() {
        row(o, l, h, pre, *f, &k, None)?;
    }
    Ok(())
}

/// Columns from one to another, both included, with their width and their style if they change.
pub(crate) type Columns = (u32, u32, Option<f32>, Option<u16>);

/// Applies widths or styles to spans of columns, splitting those that cross them. All in one go:
/// a sheet may have thousands of columns, each with its own width.
pub(crate) fn columns(a: &mut Tree, pre: &str, digit: f64, changes: &[Columns]) {
    columns_apart(a, pre, digit, changes, &|_| 0);
}
/// The same, where those that `kind` tells apart are not made one.
pub(crate) fn columns_apart(a: &mut Tree, pre: &str, digit: f64, changes: &[Columns], kind: &dyn Fn(u32) -> u8) {
    if changes.is_empty() {
        return;
    }
    if a.root.child("cols").is_none() {
        let e = a.new(&format!("{pre}cols"));
        insert(&mut a.root, e, ORDER);
    }
    let Some(cols) = a.root.child("cols").cloned() else { return };
    let mut v: Vec<(u32, u32, Elem)> = cols
        .elems()
        .filter_map(|c| Some((c.attr("min")?.parse::<u32>().ok()?.checked_sub(1)?, c.attr("max")?.parse::<u32>().ok()?.checked_sub(1)?, c.clone())))
        .collect();
    v.light_sort_by_key(|c| c.0);
    // One after another: two that share a column are not valid.
    let mut free = 0;
    v.retain_mut(|(x, y, _)| {
        *x = free.max(*x);
        let any = *x <= *y;
        if any {
            free = *y + 1;
        }
        any
    });
    for c in changes {
        change_columns(a, pre, digit, &mut v, *c);
    }
    // Those side by side that say the same are one, or each command that goes by columns would
    // leave thousands.
    let mut whole: Vec<(u32, u32, Elem)> = vec![];
    for (x, y, mut e) in v {
        ["min", "max"].iter().for_each(|k| e.remove_attr(k));
        match whole.last_mut() {
            Some(u) if u.1 + 1 == x && kind(u.1) == kind(x) && e.children.is_empty() && u.2.children.is_empty() && e.attr("collapsed").is_none() && u.2.attributes() == e.attributes() => u.1 = y,
            _ => whole.push((x, y, e)),
        }
    }
    let default = a.root.child("sheetFormatPr").and_then(|f| f.attr("defaultColWidth")).unwrap_or_else(|| "9.140625".into());
    let children: Vec<Child> = whole
        .into_iter()
        .map(|(x, y, mut e)| {
            e.set_attr("min", &(x + 1).to_string());
            e.set_attr("max", &(y + 1).min(MAX_COLS).to_string());
            // Excel requires the width even if only the style changes.
            if e.attr("width").is_none() {
                e.set_attr("width", &default);
            }
            Child::E(e)
        })
        .collect();
    if children.is_empty() {
        a.root.children.retain(|c| !matches!(c, Child::E(e) if e.is("cols")));
    } else if let Some(c) = a.root.child_mut("cols") {
        c.children = children;
    }
}
/// A width in digits of the usual letter.
fn characters(px: f64, digit: f64) -> String {
    ((px / digit * 1e4).round() / 1e4).to_string()
}
/// Another width for the columns that have none of their own, also for those that are there only for their style.
fn usual_width(a: &mut Tree, pre: &str, digit: f64, px: f64) {
    if a.root.child("sheetFormatPr").is_none() {
        let mut e = a.new(&format!("{pre}sheetFormatPr"));
        e.set_attr("defaultRowHeight", "15");
        insert(&mut a.root, e, ORDER);
    }
    let Some(f) = a.root.child_mut("sheetFormatPr") else { return };
    let was = f.attr("defaultColWidth").and_then(|w| w.parse::<f64>().ok()).map(|w| w * digit).or_else(|| f.attr("baseColWidth").and_then(|b| b.parse::<f64>().ok()).map(|b| ooxml::digits::usual(b, digit))).unwrap_or(ooxml::digits::usual(8., digit));
    let new = characters(px, digit);
    f.set_attr("defaultColWidth", &new);
    for c in a.root.child_mut("cols").iter_mut().flat_map(|c| &mut c.children) {
        if let Child::E(e) = c {
            let says = |k: &str| e.attr(k).is_some_and(|x| x == "1" || x == "true");
            let free = !says("customWidth") || says("bestFit");
            if free && e.attr("width").and_then(|w| w.parse::<f64>().ok()).is_none_or(|w| (w * digit - was).abs() < 1.) {
                e.set_attr("width", &new);
            }
        }
    }
}
/// Columns that got a width say whether it was the program: it may give them another.
fn best_fit(a: &mut Tree, h: &Sheet, changes: &[Columns]) {
    let changed: Vec<(u32, u32)> = changes.iter().filter(|c| c.2.is_some_and(|w| w > 0.)).map(|c| (c.0, c.1)).collect();
    let Some(cols) = a.root.child_mut("cols").filter(|_| !changed.is_empty()) else { return };
    for c in &mut cols.children {
        let Child::E(e) = c else { continue };
        let n = |k| e.attr(k).and_then(|x| x.parse::<u32>().ok()).unwrap_or(0).saturating_sub(1);
        let (x, y) = (n("min"), n("max"));
        if e.attr("customWidth").is_some() && !h.holds_width(x) && changed.iter().any(|c| c.0 <= y && c.1 >= x) {
            e.set_attr("bestFit", "1");
        }
    }
}
fn change_columns(a: &mut Tree, pre: &str, digit: f64, v: &mut Vec<(u32, u32, Elem)>, (c0, c1, width, style): Columns) {
    let change = |e: &mut Elem| {
        if let Some(w) = width {
            if w.is_nan() {
                ["hidden", "width", "customWidth", "bestFit"].iter().for_each(|k| e.remove_attr(k));
            } else if w > 0. {
                e.remove_attr("hidden");
                e.set_attr("width", &characters(w as f64, digit));
                e.set_attr("customWidth", "1");
                e.remove_attr("bestFit");
            } else {
                e.set_attr("hidden", "1");
            }
        }
        if let Some(s) = style {
            e.set_attr("style", &s.to_string());
        }
    };
    if c0 > c1 {
        return;
    }
    // Those that have some column of the span.
    let touched = v.partition_point(|c| c.1 < c0)..v.partition_point(|c| c.0 <= c1);
    let mut r: Vec<(u32, u32, Elem)> = vec![];
    let mut free = c0;
    for (x, y, e) in v.get(touched.clone()).unwrap_or_default().iter().cloned() {
        if x < c0 {
            r.push((x, c0 - 1, e.clone()));
        }
        let (m, n) = (x.max(c0), y.min(c1));
        if free < m {
            let mut fresh = a.new(&format!("{pre}col"));
            change(&mut fresh);
            r.push((free, m - 1, fresh));
        }
        let mut another = e.clone();
        change(&mut another);
        r.push((m, n, another));
        free = n + 1;
        if y > c1 {
            r.push((c1 + 1, y, e));
        }
    }
    if free <= c1 {
        let mut fresh = a.new(&format!("{pre}col"));
        change(&mut fresh);
        // Before what is left of one that went on after the span.
        let at = r.iter().position(|c| c.0 > c1).unwrap_or(r.len());
        r.insert(at, (free, c1, fresh));
    }
    if width.is_some_and(f32::is_nan) {
        // One that says nothing any more was not there before.
        r.retain(|(_, _, e)| ["style", "width", "hidden", "outlineLevel", "collapsed", "phonetic"].iter().any(|k| e.attr(k).is_some()));
    }
    v.splice(touched, r);
}

/// Head and tail of the sheet as a tree, with a gap where the cells go.
pub fn around<T>(s: &str, f: impl FnOnce(&mut Tree, &str) -> Result<T, Error>, cells: impl FnOnce(&str, &str, &mut String) -> Result<(), Error>) -> Result<(String, T), Error> {
    let p = split(s)?;
    let stub = format!("<{}sheetData/>", p.pre);
    let mut a = Tree::read(format!("{}{stub}{}", p.before, p.after).as_bytes())?;
    let r = f(&mut a, p.pre)?;
    let t = String::from_utf8(a.write()).map_err(|_| Error::Corrupt("hoja no válida".into()))?;
    let (x, y) = t.split_once(&stub).ok_or_else(|| Error::Corrupt("hoja no válida".into()))?;
    let mut o = String::with_capacity(x.len() + p.rows.len() + y.len() + 4096);
    let _ = write!(o, "{x}<{}sheetData{}>", p.pre, p.attrs);
    cells(p.rows, p.pre, &mut o)?;
    let _ = write!(o, "</{}sheetData>{y}", p.pre);
    Ok((o, r))
}

/// The same as `sheet`, reading the old text as the new one is written, a few pieces of about
/// `size` at a time: whole, both would be in memory. `None`: it has something out of the ordinary,
/// and has to be read whole.
pub fn sheet_from(r: &mut dyn std::io::Read, size: usize, l: &Workbook, h: &Sheet, k: &Changes) -> Option<Result<String, Error>> {
    let mut o = String::new();
    let shell = match pieces_from(r, size, l, h, k, &mut |x| Ok(o.push_str(x)))? {
        Ok(x) => x,
        Err(e) => return Some(Err(e)),
    };
    let (x, y) = shell.split_at(rows_at(shell.as_bytes())?);
    o.reserve_exact(shell.len());
    o.insert_str(0, x);
    o.push_str(y);
    Some(Ok(o))
}
/// Where the rows go in a sheet that has none: before the end of its `sheetData`.
pub(crate) fn rows_at(shell: &[u8]) -> Option<usize> {
    let name = memchr::memmem::find(shell, b"sheetData>").filter(|i| shell[..*i].iter().rposition(|c| *c == b'<').is_some_and(|b| shell.get(b + 1) == Some(&b'/')));
    let name = name.or_else(|| memchr::memmem::find_iter(shell, b"sheetData>").nth(1))?;
    shell[..name].iter().rposition(|c| *c == b'<')
}
/// As `pieces_from`, without reading: for a sheet whose part has no rows.
pub(crate) fn pieces_of(s: &str, l: &Workbook, h: &Sheet, k: &Changes, out: &mut dyn FnMut(&str) -> Result<(), Error>) -> Result<String, Error> {
    let mut pre = String::new();
    let shell = sheet_with(s, (l.place_of(h), l.styles.digit()), h, k, |_, p, _| Ok(pre.push_str(p)))?;
    all_rows(l, h, &pre, k, out)?;
    Ok(shell)
}
/// The rows go to `out`. What it returns is what is around them, with an empty `sheetData`.
pub(crate) fn pieces_from(r: &mut dyn std::io::Read, size: usize, l: &Workbook, h: &Sheet, k: &Changes, out: &mut dyn FnMut(&str) -> Result<(), Error>) -> Option<Result<String, Error>> {
    use memchr::memmem;
    if k.moved.is_some() || k.all {
        return None;
    }
    let mut b: Vec<u8> = Vec::with_capacity(size * 2);
    // Reads `size` bytes more. False at the end.
    let mut more = |b: &mut Vec<u8>| -> Option<bool> {
        use std::io::Read;
        (&mut *r).take(size as u64).read_to_end(b).ok().map(|n| n > 0)
    };
    more(&mut b)?;
    if b.first().is_some_and(|x| *x >= 0xEF) {
        return None;
    }
    let name = memmem::find(&b, b"sheetData")?;
    let begin = b[..name].iter().rposition(|c| *c == b'<')?;
    let pre = std::str::from_utf8(&b[begin + 1..name]).ok()?.to_string();
    let end = name + b[name..].iter().position(|c| *c == b'>')? + 1;
    let plain = |b: &[u8]| memmem::find(b, b"<!--").is_none() && memmem::find(b, b"<![CDATA[").is_none();
    if b[end - 2] == b'/' || !matches!(b[name + 9], b'>' | b' ') || pre.contains(['/', ' ', '!']) || !plain(&b[..end]) {
        return None;
    }
    let (closing, opener) = (format!("</{pre}sheetData>"), format!("<{pre}row "));
    let mut around = String::from_utf8(b[..end].to_vec()).ok()?;
    b.drain(..end);

    let k = with_shared(h, k);
    let touched: BTreeSet<u32> = k.cells.rows().chain(k.rows.keys().copied()).collect();
    let touched: Vec<u32> = touched.into_iter().collect();
    // Its first row, and that it is ordinary.
    let first = |s: &str| -> Option<u32> {
        if !plain(s.as_bytes()) || !s.starts_with(&opener) {
            return None;
        }
        attributes(&s[opener.len()..s.find('>')?]).find(|a| a.0 == "r")?.1.trim().parse::<u32>().ok()?.checked_sub(1)
    };
    let threads = threads();
    // Those read and not written yet: the last one waits to know where the next one starts.
    let mut waiting: Vec<(u32, String)> = vec![];
    let mut done = 0;
    let mut write = |waiting: &mut Vec<(u32, String)>, last: bool| -> Option<()> {
        let n = waiting.len() - usize::from(!last);
        let parts: Vec<Option<Option<String>>> = std::thread::scope(|scope| {
            let mut a = done;
            let hs: Vec<_> = (0..n)
                .map(|i| {
                    let below = waiting.get(i + 1).map_or(u32::MAX, |x| x.0);
                    let b = touched.partition_point(|f| *f < below);
                    let (mine, s, k, pre) = (&touched[a..b], &waiting[i].1, &k, &pre);
                    // After the last one that changes nothing is looked at.
                    let any = a < touched.len();
                    a = b;
                    any.then(|| {
                        scope.spawn(move || {
                            let mut o = String::with_capacity(s.len() + s.len() / 8 + 4096);
                            some_rows(s, l, h, pre, k, mine, Some(below), &mut o).ok()?.then_some(o)
                        })
                    })
                })
                .collect();
            done = a;
            hs.into_iter().map(|h| h.map_or(Some(None), |h| h.join().ok().flatten().map(Some))).collect()
        });
        for (part, old) in parts.into_iter().zip(waiting.drain(..n)) {
            out(&part?.unwrap_or(old.1)).ok()?;
        }
        Some(())
    };
    let mut add = |b: Vec<u8>, waiting: &mut Vec<(u32, String)>| -> Option<()> {
        let s = String::from_utf8(b).ok()?;
        let f = first(&s)?;
        if waiting.last().is_some_and(|x| x.0 >= f) {
            return None;
        }
        waiting.push((f, s));
        if waiting.len() > threads { write(waiting, false) } else { Some(()) }
    };
    let mut seen = 0;
    loop {
        if let Some(i) = memmem::find(&b[seen..], closing.as_bytes()).map(|i| i + seen) {
            let mut last = b.split_off(i);
            if !b.is_empty() {
                add(b, &mut waiting)?;
            }
            while more(&mut last)? {}
            // A sheet inside another is not cut well.
            if memmem::find(&last[closing.len()..], b"sheetData").is_some() {
                return None;
            }
            around.push_str(std::str::from_utf8(&last).ok()?);
            break;
        }
        seen = b.len().saturating_sub(closing.len());
        if b.len() >= size {
            let i = memmem::rfind(&b, opener.as_bytes()).filter(|i| *i > 0)?;
            let mut next = Vec::with_capacity(size * 2);
            next.extend_from_slice(&b[i..]);
            b.truncate(i);
            add(std::mem::replace(&mut b, next), &mut waiting)?;
            seen = 0;
        }
        if !more(&mut b)? {
            return None;
        }
    }
    if waiting.is_empty() {
        return None;
    }
    write(&mut waiting, true)?;
    Some(sheet_with(&around, (l.place_of(h), l.styles.digit()), h, &k, |_, _, _| Ok(())))
}
/// If the cell that holds a shared formula changes, the others need their own.
fn with_shared(h: &Sheet, k: &Changes) -> Changes {
    let mut k = k.clone();
    let broken: BTreeSet<u32> = h.bases.iter().filter(|(_, b)| k.cells.get((b.0, b.1 as u32)).is_some_and(|q| q & CONTENT != 0)).map(|b| *b.0).collect();
    if !broken.is_empty() {
        for (f, c, x) in &h.formulas {
            if matches!(x, Formula::Shared(i) if broken.contains(i)) {
                k.cells.add((*f, *c as u32), CONTENT);
            }
        }
    }
    k
}

/// The XML of the sheet with the changes.
pub fn sheet(s: &str, l: &Workbook, h: &Sheet, k: &Changes) -> Result<String, Error> {
    let whole = split(s)?.rows;
    sheet_with(s, (l.place_of(h), l.styles.digit()), h, k, |k, pre, o| {
        let later = k.moved.as_ref().map(|m| m.rows(h)).transpose()?;
        let f = later.as_deref().unwrap_or(whole);
        if k.all {
            return all_rows(l, h, pre, k, &mut |x| Ok(o.push_str(x)));
        }
        if k.cells.is_empty() && k.rows.is_empty() {
            o.push_str(f);
            return Ok(());
        }
        rows(f, l, h, pre, k, o)
    })
}
/// `write` puts the rows, with the changes that there are at the end.
fn sheet_with(s: &str, (place, digit): (Option<crate::place::Place>, f64), h: &Sheet, k: &Changes, write: impl FnOnce(&Changes, &str, &mut String) -> Result<(), Error>) -> Result<String, Error> {
    let k = with_shared(h, k);
    let r = around(
        s,
        |a, pre| {
            if let Some(d) = a.root.child_mut("dimension") {
                let (f, c) = (h.used.0.clamp(1, MAX_ROWS), h.used.1.clamp(1, MAX_COLS));
                d.set_attr("ref", &format!("A1:{}{f}", letters(c - 1)));
            }
            columns(a, pre, digit, &k.cols);
            best_fit(a, h, &k.cols);
            if k.merged {
                a.root.remove("mergeCells");
                if !h.merged.is_empty() {
                    let mut e = a.new(&format!("{pre}mergeCells"));
                    e.set_attr("count", &h.merged.len().to_string());
                    for r in &h.merged {
                        let mut x = a.new(&format!("{pre}mergeCell"));
                        x.set_attr("ref", &r.a1());
                        e.children.push(Child::E(x));
                    }
                    insert(&mut a.root, e, ORDER);
                }
            }
            if k.filter {
                let e = h.filter.as_ref().map(|g| g.write(a, pre));
                a.root.remove("autoFilter");
                if let Some(e) = e {
                    insert(&mut a.root, e, ORDER);
                }
                crate::filter::Filter::write_any(h.filter.as_ref(), a, pre);
                // Without conditions that Excel knows, it says that there are rows to show again.
                if h.advanced.is_some() || h.filter.as_ref().is_some_and(|g| !g.any.is_empty()) {
                    if a.root.child("sheetPr").is_none() {
                        let e = a.new(&format!("{pre}sheetPr"));
                        insert(&mut a.root, e, ORDER);
                    }
                    if let Some(e) = a.root.child_mut("sheetPr") {
                        e.set_attr("filterMode", "1");
                    }
                } else if !h.filter.as_ref().is_some_and(|g| g.active()) {
                    if let Some(e) = a.root.child_mut("sheetPr") {
                        e.remove_attr("filterMode");
                    }
                }
            }
            if k.frozen {
                set_global(a, pre, h.frozen);
                crate::split::write_pane(a, pre, h);
            }
            if let Some(d) = &k.drawing {
                let e = a.from_text(&format!("<{pre}drawing xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:id=\"{d}\"/>"));
                insert(&mut a.root, e, ORDER);
            }
            if k.default_width {
                usual_width(a, pre, digit, h.width.default);
            }
            if k.default_height || k.rest {
                if a.root.child("sheetFormatPr").is_none() {
                    let e = a.new(&format!("{pre}sheetFormatPr"));
                    insert(&mut a.root, e, ORDER);
                }
                if let Some(e) = a.root.child_mut("sheetFormatPr") {
                    if k.default_height {
                        e.set_attr("customHeight", "1");
                    }
                    if k.default_height || e.attr("defaultRowHeight").is_none() {
                        e.set_attr("defaultRowHeight", &((h.usual_height() * 72. / 96. * 100.).round() / 100.).to_string());
                    }
                    if k.rest {
                        if h.rest_is_hidden() { e.set_attr("zeroHeight", "1") } else { e.remove_attr("zeroHeight") }
                    }
                }
            }
            if k.show_formulas || k.view || k.rtl {
                if a.root.child("sheetViews").is_none() {
                    let e = a.from_text(&format!("<{pre}sheetViews><{pre}sheetView workbookViewId=\"0\"/></{pre}sheetViews>"));
                    insert(&mut a.root, e, ORDER);
                }
                if let Some(v) = a.root.child_mut("sheetViews").and_then(|v| v.child_mut("sheetView")) {
                    if k.show_formulas {
                        if h.show_formulas { v.set_attr("showFormulas", "1") } else { v.remove_attr("showFormulas") }
                    }
                    if k.view {
                        for (n, on) in [("showGridLines", h.gridlines), ("showRowColHeaders", h.headers), ("showZeros", h.zeros)] {
                            if on { v.remove_attr(n) } else { v.set_attr(n, "0") }
                        }
                    }
                    if k.rtl {
                        if h.rtl { v.set_attr("rightToLeft", "1") } else { v.remove_attr("rightToLeft") }
                    }
                }
            }
            if let Some(p) = place {
                crate::place::write(a, pre, h, p);
            }
            if k.print {
                paper(a, pre, &h.print);
            }
            crate::outline::dump(a, pre, &h.outline, &k, ORDER);
            Ok(())
        },
        |_, pre, o| write(&k, pre, o),
    )?;
    Ok(r.0)
}

fn paper(a: &mut Tree, pre: &str, p: &crate::Print) {
    crate::pages::write_breaks(a, pre, &p.breaks);
    for n in ["sheetPr", "printOptions", "pageMargins", "pageSetup", "headerFooter"] {
        if a.root.child(n).is_none() {
            let e = a.new(&format!("{pre}{n}"));
            insert(&mut a.root, e, ORDER);
        }
    }
    if p.without != [false; 4] {
        crate::protection::declare(&mut a.root);
    }
    let fitting = a.new(&format!("{pre}pageSetUpPr"));
    if let Some(e) = a.root.child_mut("sheetPr") {
        if e.child("pageSetUpPr").is_none() && p.fit.is_some() {
            e.children.push(Child::E(fitting));
        }
        if let Some(x) = e.child_mut("pageSetUpPr") {
            x.remove_attr("fitToPage");
            if p.fit.is_some() {
                x.set_attr("fitToPage", "1");
            }
        }
    }
    if let Some(e) = a.root.child_mut("printOptions") {
        for (k, on) in [("gridLines", p.gridlines), ("headings", p.headings), ("horizontalCentered", p.centered.0), ("verticalCentered", p.centered.1)] {
            if on { e.set_attr(k, "1") } else { e.remove_attr(k) }
        }
    }
    if let Some(e) = a.root.child_mut("pageMargins") {
        for (i, k) in ["left", "right", "top", "bottom", "header", "footer"].iter().enumerate() {
            e.set_attr(k, &format!("{:.4}", p.margin[i] / 72.));
        }
    }
    crate::header_footer::write(a, pre, p);
    if let Some(e) = a.root.child_mut("pageSetup") {
        // The printer settings would override the ones here.
        ["id", "fitToWidth", "fitToHeight", "scale"].iter().for_each(|k| e.remove_attr(k));
        // A paper that has not changed stays as it came.
        let before = ooxml::paper::of_sheet(|k| e.attr(k));
        let same = |a: f32, b: f32| (a - b).abs() < 0.3;
        let (short, long) = (p.paper.0.min(p.paper.1), p.paper.0.max(p.paper.1));
        if e.attr("paperSize").is_none() || !same(before.0.min(before.1), short) || !same(before.0.max(before.1), long) {
            for (k, v) in ooxml::paper::for_sheet(p.paper.0, p.paper.1) {
                match v {
                    Some(v) => e.set_attr(k, &v),
                    None => e.remove_attr(k),
                }
            }
        }
        // Where they are seen is another way to print them, that is kept.
        if p.comments {
            e.set_attr("cellComments", "atEnd");
        } else if e.attr("cellComments").as_deref() == Some("atEnd") {
            e.remove_attr("cellComments");
        }
        let without: Vec<&str> = crate::pages::WITHOUT.into_iter().zip(p.without).filter(|x| x.1).map(|x| x.0).collect();
        if without.is_empty() { e.remove_attr("ro:without") } else { e.set_attr("ro:without", &without.join(" ")) }
        if p.across { e.set_attr("pageOrder", "overThenDown") } else { e.remove_attr("pageOrder") }
        match p.first_page {
            Some(n) => {
                e.set_attr("firstPageNumber", &n.to_string());
                e.set_attr("useFirstPageNumber", "1");
            }
            None => ["firstPageNumber", "useFirstPageNumber"].iter().for_each(|k| e.remove_attr(k)),
        }
        e.set_attr("orientation", if p.paper.0 > p.paper.1 { "landscape" } else { "portrait" });
        match p.fit {
            Some((w, h)) => {
                e.set_attr("fitToWidth", &w.to_string());
                e.set_attr("fitToHeight", &h.to_string());
            }
            None if p.scale != 1. => e.set_attr("scale", &((p.scale * 100.).round() as u32).to_string()),
            None => {}
        }
    }
}
fn set_global(a: &mut Tree, pre: &str, (f, c): (u32, u32)) {
    if a.root.child("sheetViews").is_none() {
        let e = a.from_text(&format!("<{pre}sheetViews><{pre}sheetView workbookViewId=\"0\"/></{pre}sheetViews>"));
        insert(&mut a.root, e, ORDER);
    }
    let mut pane = a.new(&format!("{pre}pane"));
    if c > 0 {
        pane.set_attr("xSplit", &c.to_string());
    }
    if f > 0 {
        pane.set_attr("ySplit", &f.to_string());
    }
    pane.set_attr("topLeftCell", &format!("{}{}", letters(c), f + 1));
    let area = match (f > 0, c > 0) {
        (true, true) => "bottomRight",
        (true, false) => "bottomLeft",
        _ => "topRight",
    };
    pane.set_attr("activePane", area);
    pane.set_attr("state", "frozen");
    let mut sel = a.new(&format!("{pre}selection"));
    sel.set_attr("pane", area);
    let Some(v) = a.root.child_mut("sheetViews").and_then(|v| v.child_mut("sheetView")) else { return };
    v.remove("pane");
    v.remove("selection");
    v.remove_attr("topLeftCell");
    if f > 0 || c > 0 {
        v.children.insert(0, Child::E(sel));
        v.children.insert(0, Child::E(pane));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_pieces_is_the_same() {
        let mut q = crate::blank::template("Datos");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = crate::edit::Editor::from_package(q).unwrap();
        e.write(&mut l, 0, (0..500u32).filter(|f| f % 7 != 3).flat_map(|f| [(f, 0, format!("{f}")), (f, 2, format!("año {}", f % 13)), (f, 3, format!("=A{}+1", f + 1))]).collect()).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let x = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        e.write(&mut l, 0, (0..560).map(|f| (f, f % 5, format!("n{f}"))).collect()).unwrap();
        let h = &l.sheets[0];
        let read = |x: &str, size: usize, k: &Changes| sheet_from(&mut x.as_bytes(), size, &l, h, k);
        // From nothing to all, at the beginning, in the middle, at the end and in rows that are new.
        for rows in [vec![], vec![0], vec![3], vec![250], vec![499], vec![520, 559], (0..560).collect::<Vec<u32>>()] {
            let mut k = Changes { merged: true, ..Default::default() };
            rows.iter().for_each(|f| { k.cells.add((*f, f % 5), CONTENT); });
            let whole = sheet(&x, &l, h, &k).unwrap();
            for size in [600, 1000, 4096, x.len() - 1, x.len(), x.len() * 2] {
                assert!(read(&x, size, &k).unwrap().unwrap() == whole, "{size} {}", rows.len());
            }
        }
        // What is out of the ordinary is read whole.
        for (a, b) in [("<row ", "<!-- <row> --><row "), ("<sheetData>", "<sheetData><?x?>"), ("</sheetData>", ""), ("</sheetData>", "</sheetData><a><sheetData/></a>"), ("<?xml", "\u{feff}<?xml"), ("<row r=\"2\"", "<row r=\"900\""), ("<row r=\"1\"", "<row")] {
            assert!(x.contains(a), "{a}");
            let x = x.replacen(a, b, 1);
            let k = Changes { cells: crate::marks::Marks::of([((300, 0), CONTENT)]), ..Default::default() };
            assert!(read(&x, 700, &k).is_none(), "{a} {b}");
        }
    }

    #[test]
    fn rows_in_threads_are_the_same() {
        let mut q = crate::blank::template("Datos");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = crate::edit::Editor::from_package(q).unwrap();
        // With gaps, and some rows that the file does not have yet.
        let v = (0..3000u32).filter(|f| f % 7 != 3).flat_map(|f| [(f, 0, format!("{f}")), (f, 2, format!("año {}", f % 13)), (f, 3, format!("=A{}+1", f + 1))]).collect();
        e.write(&mut l, 0, v).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let x = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        let s = &x[x.find("<sheetData>").unwrap() + 11..x.find("</sheetData>").unwrap()];
        e.write(&mut l, 0, (0..3100).filter(|f| f % 3 == 0 || f % 7 == 3).map(|f| (f, f % 5, format!("n{f}"))).collect()).unwrap();
        let mut k = Changes::default();
        for f in (0..3100).filter(|f| f % 3 == 0 || f % 7 == 3) {
            k.cells.add((f, f % 5), CONTENT);
        }
        k.rows.insert(1500, (Some((40., true)), false));
        let touched: Vec<u32> = k.cells.rows().chain([1500]).collect::<BTreeSet<_>>().into_iter().collect();
        let h = &l.sheets[0];
        let alone = |s: &str, touched: &[u32]| {
            let mut o = String::new();
            some_rows(s, &l, h, "", &k, touched, None, &mut o).unwrap().then_some(o)
        };
        let shared = |s: &str, touched: &[u32], threads: usize| {
            let mut o = String::new();
            rows_in_threads(s, &l, h, "", &k, touched, threads, &mut o).map(|_| o)
        };
        let one = alone(s, &touched).unwrap();
        for threads in 2..6 {
            assert!(shared(s, &touched, threads).unwrap() == one, "{threads}");
        }
        assert!(one.contains("n3099") && one.contains("n3<"));
        // Only the rows of one part touched, and rows out of order in another.
        let few = [10, 11];
        assert_eq!(shared(s, &few, 4), alone(s, &few));
        let i = s.find("<row r=\"902\"").unwrap();
        let odd = format!("{}{}", &s[i..], &s[..i]);
        assert!(shared(&odd, &touched, 4).is_none());
        assert!(alone(&odd, &touched).is_none());
    }
}
