//! Changes that move cells or sheets: everything that names them has to be fixed.
use crate::areas::{inside, intersect, subtract};
use crate::parse::{read_ref, sheet_name, Corner};
use crate::plain::{push_cell, push_columns, push_ref};
use crate::edit::{err, Editor, Axis2};
use crate::followers::fix_source;
use crate::functions::{quote_sheet, shift, tokens, Token};
use crate::recalc::Pos;
use crate::chunks::{attributes, end_of_parent, next, open, with_attrs, text, Chunk};
use crate::dump::{around, insert, share_out, threads, Changes};
use crate::{letters, cell_ref, Workbook, Range, MAX_COLS, MAX_ROWS};
use ooxml::form_controls::well_formed;
use ooxml::light_sort::LightSort as _;
use ooxml::tree::{escape, Tree, Elem, Child};
use ooxml::{Error, Package};
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;
use std::sync::Arc;

type R<T> = Result<T, String>;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Op {
    /// Inserts (positive `n`) or removes rows or columns starting at one.
    Shift { axis: Axis2, en: u32, n: i64 },
    Rename(String),
    /// The sheet goes away. Formulas from one sheet to another that began or ended in it do so
    /// in the next one, or in the previous: the names of all the ones before it, and of the one after.
    Remove { before: Vec<String>, next: String },
    /// Moves the references that fit entirely inside the range.
    /// With `areas`, also what hangs from those cells: merged ones, notes, links and rules.
    Move { de: Range, df: i64, dc: i64, areas: bool },
    /// Moves them to another sheet. `own`: the formula that is fixed goes with the cells, so what it
    /// leaves behind gets the name of its sheet, and what goes along with it loses it.
    Send { de: Range, df: i64, dc: i64, to: String, own: bool },
    /// Of the columns (axis `Rows`) or rows (axis `Columns`) in `band`, the cells from `en` on
    /// move `n` places; with a negative `n`, the first ones go away.
    Cells { axis: Axis2, band: (u32, u32), en: u32, n: i64 },
    /// Inserts one row before each of these rows, in one pass: the same as one insertion
    /// per position from the bottom up. Sorted; a repeated position inserts that many rows.
    Rows(Vec<u32>),
    /// Removes these rows, in one pass. Sorted, each one once.
    Gone(Vec<u32>),
}
impl Op {
    /// Moves rows or columns of its own sheet.
    pub(crate) fn moves(&self) -> bool {
        matches!(self, Op::Shift { .. } | Op::Rows(_) | Op::Gone(_))
    }
    /// Moves some cells of its own sheet and what hangs from them.
    pub(crate) fn areas(&self) -> bool {
        matches!(self, Op::Move { areas: true, .. } | Op::Cells { .. })
    }
    /// The columns or rows of the band, whole.
    fn strip(axis: Axis2, band: (u32, u32)) -> Range {
        match axis {
            Axis2::Rows => Range { f0: 0, c0: band.0, f1: MAX_ROWS - 1, c1: band.1 },
            Axis2::Columns => Range { f0: band.0, c0: 0, f1: band.1, c1: MAX_COLS - 1 },
        }
    }
}
/// Whether something in one piece is all in what a change of some cells moves.
pub(crate) fn inside_strip(r: Range, op: &Op) -> bool {
    match op {
        Op::Move { de, .. } => inside(r, *de),
        Op::Cells { axis, band, .. } => inside(r, Op::strip(*axis, *band)),
        _ => true,
    }
}
fn moved(r: Range, df: i64, dc: i64) -> Range {
    let m = |x: u32, d: i64| (x as i64 + d) as u32;
    Range { f0: m(r.f0, df), f1: m(r.f1, df), c0: m(r.c0, dc), c1: m(r.c1, dc) }
}
/// Where a cell ends up. `None` if it goes away or another one is put on top.
pub(crate) fn place(op: &Op, f: u32, c: u32) -> Option<(u32, u32)> {
    match op {
        Op::Move { de, df, dc, .. } => {
            if de.contains(f, c) {
                return Some(((f as i64 + df) as u32, (c as i64 + dc) as u32));
            }
            (!moved(*de, *df, *dc).contains(f, c)).then_some((f, c))
        }
        _ => move_range(Range::single(f, c), op).map(|r| (r.f0, r.c0)),
    }
}
/// What a set of cells with something in common, like a rule, covers afterwards.
pub(crate) fn areas_after(r: Range, op: &Op) -> Vec<Range> {
    let join = |part: Option<Range>, mut rest: Vec<Range>| {
        rest.extend(part);
        rest
    };
    match op {
        Op::Move { de, df, dc, .. } => {
            let dest = moved(*de, *df, *dc);
            let part = intersect(r, *de).map(|x| moved(x, *df, *dc));
            if part.is_none() && intersect(r, dest).is_none() {
                return vec![r];
            }
            join(part, subtract(r, *de).into_iter().flat_map(|x| subtract(x, dest)).collect())
        }
        Op::Cells { axis, band, .. } => {
            let strip = Op::strip(*axis, *band);
            match intersect(r, strip) {
                Some(x) if inside(r, strip) => move_range(x, op).into_iter().collect(),
                Some(x) if move_range(x, op) != Some(x) => join(move_range(x, op), subtract(r, strip)),
                _ => vec![r],
            }
        }
        _ => move_range(r, op).into_iter().collect(),
    }
}
/// The same for something that stays in one piece, like merged cells.
pub(crate) fn whole_after(r: Range, op: &Op) -> Option<Range> {
    match op {
        Op::Move { de, df, dc, .. } if !inside(r, *de) => (!inside(r, moved(*de, *df, *dc))).then_some(r),
        _ => move_range(r, op),
    }
}
/// Where row `x` ends up after inserting a row before each of `v`.
fn after_rows(v: &[u32], x: u32) -> u32 {
    x.saturating_add(v.partition_point(|p| *p <= x) as u32).min(MAX_ROWS - 1)
}

/// How many rows above `x` stay when those of `v` go: where it ends up, or what is after it.
fn without_rows(v: &[u32], x: u32) -> u32 {
    x - v.partition_point(|p| *p < x) as u32
}

/// Where a span ends up after inserting or removing. `None` if it disappears.
fn run(a: u32, b: u32, en: u32, n: i64, max: u32) -> Option<(u32, u32)> {
    if n > 0 {
        let m = |x: u32| if x >= en { x as i64 + n } else { x as i64 };
        // A whole column or row stays whole.
        if a == 0 && b == max - 1 {
            return Some((a, b));
        }
        let (a, b) = (m(a), m(b));
        return (a < max as i64).then_some((a as u32, b.min(max as i64 - 1) as u32));
    }
    let k = (-n) as u32;
    let end = en + k;
    if a >= en && b < end {
        return None;
    }
    if a == 0 && b == max - 1 {
        return Some((a, b));
    }
    let a2 = if a < en { a } else if a < end { en } else { a - k };
    let b2 = if b < en { b } else if b < end { en.checked_sub(1)? } else { b - k };
    Some((a2, b2))
}
pub(crate) fn move_range(r: Range, op: &Op) -> Option<Range> {
    match op {
        Op::Shift { axis: Axis2::Rows, en, n } => run(r.f0, r.f1, *en, *n, MAX_ROWS).map(|(f0, f1)| Range { f0, f1, ..r }),
        Op::Shift { en, n, .. } => run(r.c0, r.c1, *en, *n, MAX_COLS).map(|(c0, c1)| Range { c0, c1, ..r }),
        // A whole column stays whole.
        Op::Rows(_) | Op::Gone(_) if r.f0 == 0 && r.f1 == MAX_ROWS - 1 => Some(r),
        Op::Gone(v) => {
            let (a, b) = (without_rows(v, r.f0), without_rows(v, r.f1 + 1));
            (a < b).then(|| Range { f0: a, f1: b - 1, ..r })
        }
        Op::Rows(v) => Some(Range { f0: after_rows(v, r.f0), f1: after_rows(v, r.f1), ..r }),
        Op::Move { de, df, dc, .. } if inside(r, *de) => Some(moved(r, *df, *dc)),
        Op::Cells { axis, band, en, n } if inside(r, Op::strip(*axis, *band)) => move_range(r, &Op::Shift { axis: *axis, en: *en, n: *n }),
        _ => Some(r),
    }
}

/// Where the rows from `a` to `b`, without this one, end up: what goes on after a gap is another
/// stretch, since new rows have nothing of the ones around them.
pub(crate) fn stretches(op: &Op, a: u32, b: u32) -> Vec<(u32, u32)> {
    let mut v = vec![];
    let mut put = |a: u32, b: u32| {
        let (a, b) = (a.min(MAX_ROWS), b.min(MAX_ROWS));
        if a < b {
            v.push((a, b));
        }
    };
    match op {
        Op::Shift { axis: Axis2::Rows, en, n } if *n > 0 => {
            let n = *n as u32;
            put(a, b.min(*en));
            put(a.max(*en).saturating_add(n), b.max(*en).saturating_add(n));
        }
        Op::Shift { axis: Axis2::Rows, en, n } => {
            let k = n.unsigned_abs() as u32;
            let to = |x: u32| if x < *en { x } else { x.saturating_sub(k).max(*en) };
            put(to(a), to(b));
        }
        Op::Rows(p) => {
            let mut from = a;
            let mut k = p.partition_point(|x| *x <= a);
            while from < b {
                let until = p.get(k).copied().unwrap_or(b).min(b);
                put(from.saturating_add(k as u32), until.saturating_add(k as u32));
                k += p[k..].partition_point(|x| *x <= until);
                from = until;
            }
        }
        Op::Gone(p) => put(without_rows(p, a), without_rows(p, b)),
        _ => put(a, b),
    }
    v
}

/// No row that `op` moves or takes is named in a formula: only its numbers are looked at, and one that
/// is not of a row does no harm.
pub(crate) fn names_none(f: &str, op: &Op) -> bool {
    let Op::Shift { axis: Axis2::Rows, en, .. } = op else { return false };
    let mut n = 0u32;
    f.bytes().all(|b| {
        n = if b.is_ascii_digit() { n.saturating_mul(10).saturating_add((b - b'0') as u32) } else { 0 };
        n <= *en
    })
}
/// Fixes a formula. `custom` says whether it is on the sheet that changes. `None` if nothing changes.
pub(crate) fn fix(f: &str, custom: bool, sheet: &str, op: &Op) -> Option<String> {
    if !f.contains('!') && (!custom || matches!(op, Op::Rename(_))) {
        return None;
    }
    if !matches!(op, Op::Rename(_) | Op::Remove { .. } | Op::Send { .. }) {
        let mut changes = false;
        let quick = crate::plain::rewrite(f, true, |o, x| {
            if !x.of(sheet, custom) {
                return o.push_str(x.text);
            }
            let (a, r) = (&x.a, x.range());
            match move_range(r, op) {
                Some(q) if q == r => return o.push_str(x.text),
                Some(q) => match &x.b {
                    Some(b) if x.columns => push_columns(o, a, b, q.c0, q.c1),
                    Some(b) => push_range(o, a, b, q),
                    None => push_ref(o, a, q.f0, q.c0),
                },
                None => o.push_str("#REF!"),
            }
            changes = true;
        });
        if let Some(o) = quick {
            return changes.then_some(o);
        }
    }
    fix_tokens(f, custom, sheet, op)
}
/// Which corner carried each mark is respected.
fn push_range(o: &mut String, a: &Corner, b: &Corner, q: Range) {
    push_ref(o, a, if a.2 <= b.2 { q.f0 } else { q.f1 }, if a.0 <= b.0 { q.c0 } else { q.c1 });
    o.push(':');
    push_ref(o, b, if a.2 <= b.2 { q.f1 } else { q.f0 }, if a.0 <= b.0 { q.c1 } else { q.c0 });
}
/// The same for any formula.
pub(crate) fn fix_tokens(f: &str, custom: bool, sheet: &str, op: &Op) -> Option<String> {
    let v = tokens(f);
    let mut o = String::with_capacity(f.len() + 8);
    let mut changes = false;
    let mut i = 0;
    // With a sheet prefix, the position where it starts.
    let mut prefix: Option<(bool, usize)> = None;
    let same = |n: &str| n.to_lowercase() == sheet.to_lowercase();
    while i < v.len() {
        if let Some((a, b, n)) = crate::sheet_span::span(&v, i) {
            if !same(&a) && !same(&b) {
                // `T1:T4!A1` are sheets, not cells of this one.
                let n = n + read_ref(&v, i + n).map_or(0, |r| r.2);
                v[i..i + n].iter().for_each(|x| o.push_str(x.text()));
                i += n;
                continue;
            }
            let fresh = match op {
                Op::Rename(x) => Some((if same(&a) { x.clone() } else { a }, if same(&b) { x.clone() } else { b })),
                Op::Remove { .. } if same(&a) && same(&b) => None,
                Op::Remove { before, next } => {
                    // The tabs may go from right to left: towards the other end in any case.
                    let near = |other: &str| if before.iter().any(|n| n.to_lowercase() == other.to_lowercase()) { before.last().cloned().unwrap_or_default() } else { next.clone() };
                    Some(if same(&a) { (near(&b), b) } else { let k = near(&a); (a, k) })
                }
                _ => Some((a, b)),
            };
            i += n;
            let r = read_ref(&v, i).map_or(0, |r| r.2);
            match fresh {
                Some((a, b)) => {
                    o.push_str(&crate::sheet_span::written(&a, &b));
                    v[i..i + r].iter().for_each(|x| o.push_str(x.text()));
                }
                None => o.push_str("#REF!"),
            }
            i += r;
            changes |= matches!(op, Op::Rename(_) | Op::Remove { .. });
            continue;
        }
        if let Token::Ident(t) = &v[i] {
            if t.ends_with('!') {
                let n = sheet_name(t);
                let es = n.to_lowercase() == sheet.to_lowercase() && !(i > 0 && v[i - 1] == Token::Op(":"));
                prefix = Some((es, o.len()));
                match op {
                    Op::Rename(new) if es => {
                        o.push_str(&quote_sheet(new));
                        o.push('!');
                        changes = true;
                    }
                    _ => o.push_str(t),
                }
                i += 1;
                continue;
            }
        }
        let func = v.get(i + 1) == Some(&Token::Op("("));
        let (es, place) = prefix.take().map_or((custom, o.len()), |p| p);
        if let Some((a, b, n)) = read_ref(&v, i).filter(|_| !func) {
            if !es {
                // From another sheet: copied whole, its second corner too.
                v[i..i + n].iter().for_each(|x| o.push_str(x.text()));
                i += n;
                continue;
            }
            let r = crate::parse::bbox(&a, &b);
            // The same reference at another place, written as it was.
            let written = |q: Range| {
                let k = |x: &crate::parse::Corner, f: u32, c: u32| format!("{}{}{}{}", if x.1 { "$" } else { "" }, letters(c), if x.3 { "$" } else { "" }, f + 1);
                let rows = a.0 == 0 && b.0 == MAX_COLS - 1 && matches!(&v[i], Token::Num(_)) || matches!(&v[i], Token::Ident(t) if t.starts_with('$') && t[1..].bytes().all(|b| b.is_ascii_digit()));
                let columns = n == 3 && matches!(&v[i], Token::Ident(t) if t.trim_start_matches('$').bytes().all(|b| b.is_ascii_alphabetic()));
                let d = |b: bool| if b { "$" } else { "" };
                if rows {
                    format!("{}{}:{}{}", d(a.3), q.f0 + 1, d(b.3), q.f1 + 1)
                } else if columns {
                    format!("{}{}:{}{}", d(a.1), letters(q.c0), d(b.1), letters(q.c1))
                } else if n == 3 {
                    // Which corner carried each mark is respected.
                    let (p, s) = (
                        (if a.2 <= b.2 { q.f0 } else { q.f1 }, if a.0 <= b.0 { q.c0 } else { q.c1 }),
                        (if a.2 <= b.2 { q.f1 } else { q.f0 }, if a.0 <= b.0 { q.c1 } else { q.c0 }),
                    );
                    format!("{}:{}", k(&a, p.0, p.1), k(&b, s.0, s.1))
                } else {
                    k(&a, q.f0, q.c0)
                }
            };
            match op {
                Op::Rename(_) => {}
                Op::Remove { .. } => {
                    o.truncate(place);
                    o.push_str("#REF!");
                    changes = true;
                    i += n;
                    continue;
                }
                Op::Send { de, df, dc, to, own } => {
                    let goes = inside(r, *de);
                    if goes || *own && place == o.len() {
                        o.truncate(place);
                        if goes != *own {
                            o.push_str(&quote_sheet(if goes { to } else { sheet }));
                            o.push('!');
                        }
                        o.push_str(&written(if goes { moved(r, *df, *dc) } else { r }));
                        changes = true;
                        i += n;
                        continue;
                    }
                }
                _ => match move_range(r, op) {
                    None => {
                        o.push_str("#REF!");
                        changes = true;
                        i += n;
                        continue;
                    }
                    Some(q) if q != r => {
                        o.push_str(&written(q));
                        changes = true;
                        i += n;
                        continue;
                    }
                    _ => {}
                },
            }
            v[i..i + n].iter().for_each(|x| o.push_str(x.text()));
            i += n;
            continue;
        }
        o.push_str(v[i].text());
        i += 1;
    }
    changes.then_some(o)
}
use ooxml::parts::{edit, free_number, rels_path};
pub(crate) use ooxml::parts::add_part;
/// Removes the part, its content type and the relationships that name it from `from`.
pub(crate) fn remove_part(q: &mut Package, from: &str, part: &str) -> Result<(), Error> {
    q.delete(part);
    let dir = from.rsplit_once('/').map_or("", |d| d.0).to_string();
    edit(q, &rels_path(from), |a| {
        a.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Target").is_some_and(|t| ooxml::resolve(&dir, &t).eq_ignore_ascii_case(part))));
        Ok(())
    })?;
    edit(q, "[Content_Types].xml", |a| {
        a.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("PartName").is_some_and(|t| t.trim_start_matches('/').eq_ignore_ascii_case(part))));
        Ok(())
    })
}

/// The parts that can be reached from `start` by their relationships, and it too.
fn reached(q: &mut Package, start: &str) -> HashMap<String, String> {
    let mut seen = HashMap::from([(start.to_ascii_lowercase(), start.to_string())]);
    let mut next = vec![start.to_string()];
    while let Some(p) = next.pop() {
        for r in q.relationships(&p).into_values().filter(|r| !r.external) {
            if let std::collections::hash_map::Entry::Vacant(e) = seen.entry(r.target.to_ascii_lowercase()) {
                e.insert(r.target.clone());
                next.push(r.target);
            }
        }
    }
    seen
}
/// The same as [`remove_part`], with its relationships and all the parts that nothing else leads
/// to: who takes a sheet away does not want what was in it to go on in the file.
pub(crate) fn remove_whole(q: &mut Package, from: &str, part: &str) -> Result<(), Error> {
    q.refresh();
    let own = reached(q, part);
    remove_part(q, from, part)?;
    q.delete(&rels_path(part));
    let still = reached(q, "");
    let gone: HashMap<String, String> = own.into_iter().filter(|(k, _)| !still.contains_key(k)).collect();
    for p in gone.values() {
        for p in [p.clone(), rels_path(p)] {
            if q.exists(&p) {
                q.delete(&p);
            }
        }
    }
    edit(q, "[Content_Types].xml", |a| {
        a.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("PartName").is_some_and(|t| gone.contains_key(&t.trim_start_matches('/').to_ascii_lowercase()))));
        Ok(())
    })
}
/// The name of the part of a new sheet. One whose sheet is not there may still have its
/// relationships: the files of other programs, and of ours before.
pub(crate) fn free_sheet(q: &Package) -> String {
    (1..).map(|i| format!("xl/worksheets/sheet{i}.xml")).find(|p| !q.exists(p) && !q.exists(&rels_path(p))).unwrap_or_default()
}

/// The number of a new sheet. Excel takes no more than 65534.
pub(crate) fn free_sheet_id(sheets: &[Elem]) -> i64 {
    free_number(sheets.iter().filter_map(|e| e.attr("sheetId")?.parse().ok()), 1, 65_534)
}

pub(crate) const WORKBOOK: &[&str] = &[
    "fileVersion", "fileSharing", "workbookPr", "workbookProtection", "bookViews", "sheets", "functionGroups", "externalReferences", "definedNames", "calcPr",
    "oleSize", "customWorkbookViews", "pivotCaches",
];
/// Excel will compute everything on opening, and the old calculation chain is removed.
pub(crate) fn request_calc(q: &mut Package, workbook: &str) -> Result<(), Error> {
    if let Some(c) = q.relationships(workbook).values().find(|r| r.kind == "calcChain").map(|r| r.target.clone()) {
        remove_part(q, workbook, &c)?;
    }
    edit(q, workbook, |a| {
        if a.root.child("calcPr").is_none() {
            let pre = a.root.prefix().to_string();
            let e = a.new(&if pre.is_empty() { "calcPr".into() } else { format!("{pre}:calcPr") });
            insert(&mut a.root, e, WORKBOOK);
        }
        if let Some(c) = a.root.child_mut("calcPr") {
            c.set_attr("fullCalcOnLoad", "1");
        }
        Ok(())
    })
}

pub(crate) type Names = std::collections::HashSet<String>;
/// Whether a formula may use some of those names, in lower case. Looked up word by word: there may be
/// thousands of names and of formulas.
pub(crate) fn uses(t: &str, names: &Names) -> bool {
    !names.is_empty() && t.to_lowercase().split(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.' | '\\' | '?'))).any(|w| names.contains(w))
}
/// The defined names that `is` says, and those that use them.
pub(crate) fn names_that(l: &Workbook, is: &dyn Fn(&str) -> bool) -> Names {
    let mut names: Names = l.names.iter().filter(|n| is(&n.formula)).map(|n| n.name.to_lowercase()).collect();
    // One name of another, of another… is as far as anybody goes.
    for _ in 0..8 {
        let more: Vec<String> = l.names.iter().filter(|n| uses(&n.formula, &names)).map(|n| n.name.to_lowercase()).filter(|n| !names.contains(n)).collect();
        if more.is_empty() {
            break;
        }
        names.extend(more);
    }
    names
}
/// Whether some reference to the sheet is one of those, or names several sheets: they stay as they
/// are written and what is there moves. `None` if there is a range that only its result says.
fn some_ref(t: &str, own: bool, sheet: &str, is: &dyn Fn(Range) -> bool) -> Option<bool> {
    let v = tokens(t);
    let (mut i, mut here, mut unsure) = (0, own, false);
    while i < v.len() {
        if crate::sheet_span::span(&v, i).is_some() {
            return Some(true);
        }
        match &v[i] {
            Token::Ident(t) if t.ends_with('!') => {
                here = sheet_name(t).to_lowercase() == sheet.to_lowercase();
                i += 1;
                continue;
            }
            Token::Op(":") => unsure = true,
            _ => {}
        }
        match read_ref(&v, i).filter(|_| v.get(i + 1) != Some(&Token::Op("("))) {
            Some((a, b, n)) => {
                if here && is(crate::parse::bbox(&a, &b)) {
                    return Some(true);
                }
                i += n;
            }
            None => i += 1,
        }
        here = own;
    }
    (!unsure).then_some(false)
}
/// Whether the result of a formula may depend on where the cells are.
pub(crate) fn looks(t: &str) -> bool {
    const WORDS: [&str; 9] = ["ROW", "COLUMN", "OFFSET", "INDIRECT", "COUNTBLANK", "CELL(", "ADDRESS", "COUNTIF", "FORMULATEXT"];
    let b = t.as_bytes();
    (0..b.len()).any(|i| matches!(b[i] | 32, b'r' | b'c' | b'o' | b'i' | b'a' | b'f') && WORDS.iter().any(|w| b.get(i..i + w.len()).is_some_and(|x| x.eq_ignore_ascii_case(w.as_bytes()))))
}
/// Whether empty rows, or columns, among the whole ones that a formula reads in the sheet `name` leave its
/// result as it is: they go straight to a function that does not say where it finds what it finds. Anything
/// else is computed again.
fn same_with_blanks(t: &str, own: bool, name: &str, whole: &dyn Fn(Range) -> bool) -> bool {
    const ANY: [&str; 8] = ["SUM", "COUNT", "COUNTA", "AVERAGE", "MAX", "MIN", "MEDIAN", "SUBTOTAL"];
    // These go through their ranges at the same time.
    const PAIRED: [&str; 6] = ["SUMIF", "AVERAGEIF", "SUMIFS", "AVERAGEIFS", "MAXIFS", "MINIFS"];
    let v = tokens(t);
    let (mut inside, mut here, mut i) = (vec![], own, 0);
    // Whether some pair has whole ones, and whether there is any other range.
    let (mut paired, mut other) = (false, false);
    while i < v.len() {
        match &v[i] {
            Token::Ident(t) if t.ends_with('!') => {
                here = sheet_name(t).to_lowercase() == name.to_lowercase();
                i += 1;
                continue;
            }
            Token::Op("(") => inside.push(if let Some(Token::Ident(t)) = i.checked_sub(1).map(|k| &v[k]) { t.to_uppercase() } else { String::new() }),
            Token::Op(")") => drop(inside.pop()),
            _ => {}
        }
        match read_ref(&v, i).filter(|_| v.get(i + 1) != Some(&Token::Op("("))) {
            Some((a, b, n)) => {
                let is = here && whole(crate::parse::bbox(&a, &b));
                if is {
                    // With its sheet before, or not.
                    let first = i - (i > 0 && matches!(v[i - 1], Token::Ident(t) if t.ends_with('!'))) as usize;
                    let f = inside.last().map_or("", |f| f.trim_start_matches("_XLFN."));
                    paired |= PAIRED.contains(&f);
                    let alone = first > 0 && matches!(v[first - 1], Token::Op("(" | ",")) && matches!(v.get(i + n), Some(Token::Op(")" | ",")));
                    if !alone || !ANY.contains(&f) && !PAIRED.contains(&f) {
                        return false;
                    }
                }
                other |= !is && (n > 1 || sums_from_one(&v, i, &inside));
                i += n;
            }
            None => i += 1,
        }
        here = own;
    }
    !(paired && other)
}
/// Whether what is at `i` may be the cell from which `SUMIF` sums as many as it looks at.
fn sums_from_one(v: &[Token], i: usize, inside: &[String]) -> bool {
    inside.last().is_some_and(|f| f == "SUMIF" || f == "AVERAGEIF") && v.get(i + 1) == Some(&Token::Op(")"))
}
/// The same for a formula. That cell says nothing of the others that are read.
fn sums_from_a_cell(t: &str) -> bool {
    if !t.as_bytes().windows(6).any(|x| x.eq_ignore_ascii_case(b"SUMIF(") || x.eq_ignore_ascii_case(b"AGEIF(")) {
        return false;
    }
    let v = tokens(t);
    let mut inside: Vec<(String, usize)> = vec![];
    for i in 0..v.len() {
        match &v[i] {
            Token::Op("(") => inside.push((if let Some(Token::Ident(t)) = i.checked_sub(1).map(|k| &v[k]) { t.to_uppercase() } else { String::new() }, 0)),
            Token::Op(")") => drop(inside.pop()),
            Token::Op(",") => {
                if let Some(x) = inside.last_mut() {
                    x.1 += 1;
                    let at = i + 1 + matches!(v.get(i + 1), Some(Token::Ident(t)) if t.ends_with('!')) as usize;
                    if x.1 == 2 && matches!(&*x.0, "SUMIF" | "AVERAGEIF") && read_ref(&v, at).is_some_and(|x| x.2 == 1) {
                        return true;
                    }
                }
            }
            _ => {}
        }
    }
    false
}
/// Formulas whose result depends on where the cells are, or that will read more cells than they did, or
/// fewer, after `op` on sheet `i`.
pub(crate) fn looks_at_places(l: &Workbook, i: usize, op: &Op) -> Vec<Pos> {
    let name = &*l.sheets[i].name;
    let other_size = |r: Range| move_range(r, op).is_none_or(|q| (q.f1 - q.f0, q.c1 - q.c0) != (r.f1 - r.f0, r.c1 - r.c0));
    // Only what goes breaks a reference to one cell.
    let grows = matches!(op, Op::Shift { n, .. } if *n > 0) || matches!(op, Op::Rows(_));
    // What an insertion among the cells there are does to the whole ones: they are as many, and in other places.
    let used = l.sheets[i].used;
    let whole = |r: Range| match op {
        Op::Shift { axis: Axis2::Rows, en, n } if *n > 0 => *en < used.0 && r.f0 == 0 && r.f1 == MAX_ROWS - 1,
        Op::Shift { axis: Axis2::Columns, en, n } if *n > 0 => *en < used.1 && r.c0 == 0 && r.c1 == MAX_COLS - 1,
        Op::Rows(v) => v.first().is_some_and(|f| *f < used.0) && r.f0 == 0 && r.f1 == MAX_ROWS - 1,
        _ => false,
    };
    let resized = |t: &str, own: bool| {
        if !t.contains(':') && (grows || names_none(t, op)) || !own && !t.contains('!') {
            return false;
        }
        let (mut found, mut moved_plain, mut pairs) = (false, false, 0);
        let plain = crate::plain::rewrite(t, true, |_, x| {
            pairs += x.b.is_some() as usize;
            if x.of(name, own) {
                found |= other_size(x.range());
                moved_plain |= whole(x.range());
            }
        }).is_some();
        let moved = |moved: bool| moved && !same_with_blanks(t, own, name, &whole);
        // With a `:` that is not of two cells, `A1:INDEX(…)`, what is between them is not known.
        if plain && t.matches(':').count() == pairs {
            return found || moved(moved_plain);
        }
        found || some_ref(t, own, name, &other_size).unwrap_or_else(|| fix(t, own, name, op).is_some()) || moved(some_ref(t, own, name, &whole) != Some(false))
    };
    // A whole table may be named without brackets.
    let tables: Names = l.sheets[i].tables.iter().filter(|t| other_size(t.range)).map(|t| t.name.to_lowercase()).collect();
    let of_table = |t: &str| !tables.is_empty() && (t.contains('[') || uses(t, &tables));
    let names = names_that(l, &|t| resized(t, false) || of_table(t));
    let depends = |t: &str, own: bool| resized(t, own) || of_table(t) || uses(t, &names) || sums_from_a_cell(t);
    let mut v = vec![];
    for (j, h) in l.sheets.iter().enumerate() {
        // All the cells of a shared one have the same functions.
        let bases: std::collections::HashSet<u32> = h.bases.iter().filter(|b| looks(&b.1 .2)).map(|b| *b.0).collect();
        let one = |x: &&(u32, u16, crate::Formula)| match &x.2 {
            crate::Formula::Own(t) => looks(t) || depends(t, j == i),
            crate::Formula::Shared(k) => bases.contains(k) || h.formula(x.0, x.1 as u32).is_some_and(|t| depends(&t, j == i)),
        };
        v.extend(crate::in_place::in_threads(&h.formulas, &|v| v.iter().filter(one).map(|x| (j, x.0, x.1 as u32)).collect()));
    }
    v
}
pub(crate) fn has_formula(e: &Elem) -> bool {
    matches!(e.local(), "f" | "formula" | "formula1" | "formula2" | "definedName" | "calculatedColumnFormula" | "totalsRowFormula") && e.elems().next().is_none()
}
/// A conditional format or a validation: its cells, and its formulas, which are written as the
/// first cell sees them.
fn fix_rule(e: &mut Elem, sheet: &str, op: &Op) {
    let old = Range::list(&e.attr("sqref").or_else(|| e.child("sqref").map(|s| s.text())).unwrap_or_default());
    let new: Vec<Range> = old.iter().flat_map(|r| areas_after(*r, op)).collect();
    let text = new.iter().map(|r| r.a1()).collect::<Vec<_>>().join(" ");
    if e.attr("sqref").is_some() {
        e.set_attr("sqref", &text);
    } else if let Some(s) = e.child_mut("sqref") {
        s.set_text(&text);
    }
    let corner = |v: &[Range]| Some((v.iter().map(|r| r.f0).min()?, v.iter().map(|r| r.c0).min()?));
    let (Some(a), Some(z)) = (corner(&old), corner(&new)) else { return };
    // Cells that are still there, to look at the formula from: the first is not always one.
    let after = match op {
        Op::Shift { en, n, .. } | Op::Cells { en, n, .. } if *n < 0 => Some((*en as i64 - n) as u32),
        _ => None,
    };
    let stays = |f: u32| match op {
        Op::Gone(v) => {
            let k = v.partition_point(|p| *p < f);
            Some(f + v[k..].iter().enumerate().take_while(|(n, p)| **p == f + *n as u32).count() as u32)
        }
        _ => None,
    };
    let from: Vec<((u32, u32), (u32, u32))> = old
        .iter()
        .take(100)
        .flat_map(|r| {
            let r = *r;
            let rows = [Some(r.f0), after.or_else(|| stays(r.f0)), Some(r.f1)];
            let cols = [Some(r.c0), after, Some(r.c1)];
            rows.into_iter().flatten().flat_map(move |f| cols.into_iter().flatten().map(move |c| (f, c))).filter(move |p| r.contains(p.0, p.1))
        })
        .filter_map(|p| place(op, p.0, p.1).map(|q| (p, q)))
        .collect();
    let rewrite = |t: &str| {
        let see = |(p, q): &((u32, u32), (u32, u32))| {
            let d = |x: u32, y: u32| x as i64 - y as i64;
            let here = shift(t, d(p.0, a.0), d(p.1, a.1));
            let here = fix(&here, true, sheet, op).unwrap_or(here);
            shift(&here, d(z.0, q.0), d(z.1, q.1))
        };
        let lost = |s: &str| s.matches("#REF!").count();
        let all = || from.iter().map(see);
        all().find(|s| lost(s) <= lost(t)).or_else(|| all().next()).or_else(|| fix(t, true, sheet, op))
    };
    e.walk_mut(&mut |x| {
        if has_formula(x) {
            let t = x.text();
            if let Some(n) = rewrite(&t).filter(|n| *n != t) {
                x.set_text(&n);
            }
        }
        if x.is("cfvo") && x.attr("type").as_deref() == Some("formula") {
            if let Some(n) = x.attr("val").and_then(|t| rewrite(&t)) {
                x.set_attr("val", &n);
            }
        }
    });
}

/// What a filter over `r` asks of each column goes with it, and with those that are deleted.
fn filter_columns(e: &mut Elem, r: Range, op: &Op) {
    let Op::Shift { axis: Axis2::Columns, .. } = op else { return };
    let Some(to) = move_range(r, op) else { return };
    e.children.retain_mut(|x| {
        let Child::E(x) = x else { return true };
        let Some(c) = x.attr("colId").and_then(|c| c.parse::<u32>().ok()).and_then(|c| c.checked_add(r.c0)).filter(|c| *c <= r.c1) else { return true };
        let now = move_range(Range { c0: c, c1: c, ..r }, op);
        now.inspect(|n| x.set_attr("colId", &(n.c0 - to.c0).to_string())).is_some()
    });
}

/// The extensions of a sheet that only say something of some cells: conditional formats, validations, sparklines and
/// ignored errors.
const OF_CELLS: [&str; 4] = ["{78C0D931-6437-407D-A8EE-F0AAD7539E65}", "{CCE6A557-97BC-4B89-ADB6-D9C93CAAB3DF}", "{05C60535-1F16-4FD2-B633-F4F36F0B64E0}", "{01252117-D84E-4E92-8308-4BE1C098FCBB}"];
/// Fixes a part with loose formulas: charts, tables, sheet headers.
pub(crate) fn fix_tree(e: &mut Elem, custom: bool, sheet: &str, op: &Op) -> Result<(), String> {
    // The cells to consolidate are of the sheet it says, or of another file.
    if e.is("dataRef") {
        if e.attr("r:id").is_none() {
            fix_source(e, custom, sheet, op);
        }
        return Ok(());
    }
    if custom && (op.moves() || op.areas()) && matches!(e.local(), "conditionalFormatting" | "dataValidation") {
        fix_rule(e, sheet, op);
        return Ok(());
    }
    // The print area and the like are of their sheet, wherever its cells go.
    let stays = matches!(op, Op::Send { .. }) && e.attr("name").is_some_and(|n| n.starts_with("_xlnm."));
    if has_formula(e) && !stays {
        let t = e.text();
        if let Some(n) = fix(&t, custom, sheet, op) {
            e.set_text(&n);
        }
    }
    if e.is("cfvo") && e.attr("type").as_deref() == Some("formula") {
        if let Some(n) = e.attr("val").and_then(|t| fix(&t, custom, sheet, op)) {
            e.set_attr("val", &n);
        }
    }
    if e.is("hyperlink") {
        if let Some(n) = e.attr("location").and_then(|t| fix(&t, false, sheet, op)) {
            e.set_attr("location", &n);
        }
    }
    if custom && op.areas() {
        let list = |t: &str| Range::list(t).into_iter().flat_map(|r| areas_after(r, op)).map(|r| r.a1()).collect::<Vec<_>>().join(" ");
        match e.local() {
            "sqref" => {
                let t = list(&e.text());
                e.set_text(&t);
            }
            "ignoredError" | "protectedRange" => {
                if let Some(t) = e.attr("sqref") {
                    e.set_attr("sqref", &list(&t));
                }
            }
            "mergeCell" | "hyperlink" | "comment" | "threadedComment" | "table" | "autoFilter" | "nsvFilter" | "sortState" | "sortCondition" => {
                if let Some(r) = e.attr("ref").and_then(|t| Range::read(&t)) {
                    e.set_attr("ref", &whole_after(r, op).map(|r| r.a1()).unwrap_or_default());
                }
            }
            _ => {}
        }
    }
    if custom && op.moves() {
        if e.is("sqref") {
            let v: Vec<String> = Range::list(&e.text()).into_iter().filter_map(|r| move_range(r, op)).map(|r| r.a1()).collect();
            e.set_text(&v.join(" "));
        }
        if e.is("inputCells") {
            if let Some(r) = e.attr("r").and_then(|t| Range::read(&t)) {
                e.set_attr("r", &move_range(r, op).map(|r| r.a1()).unwrap_or_default());
            }
        }
        if let (true, Some(r)) = (matches!(e.local(), "autoFilter" | "nsvFilter"), e.attr("ref").and_then(|t| Range::read(&t))) {
            filter_columns(e, r, op);
            if let Some(s) = e.child_mut("sortRules") {
                filter_columns(s, r, op);
            }
        }
        for k in ["ref", "sqref", "topLeftCell", "activeCell"] {
            // `r:id` and the like are not cells.
            let Some(t) = e.attr(k).filter(|t| !Range::list(t).is_empty()) else { continue };
            let v: Vec<String> = Range::list(&t).into_iter().filter_map(|r| move_range(r, op)).map(|r| r.a1()).collect();
            if v.is_empty() {
                if matches!(k, "topLeftCell" | "activeCell") || e.is("selection") || e.is("dimension") {
                    e.set_attr(k, "A1");
                } else {
                    e.set_attr(k, "");
                }
            } else {
                e.set_attr(k, &v.join(" "));
            }
        }
        if let Op::Shift { axis, en, n } = op {
            if e.is(if *axis == Axis2::Rows { "rowBreaks" } else { "colBreaks" }) {
                for b in e.elems_mut() {
                    let Some(i) = b.attr("id").and_then(|i| i.parse::<u32>().ok()) else { continue };
                    let i = if i > *en { (i as i64 + n).max(*en as i64) } else { i as i64 };
                    b.set_attr("id", &i.to_string());
                }
            }
        }
        if let (Op::Rows(v), true) = (op, e.is("rowBreaks")) {
            for b in e.elems_mut() {
                let Some(i) = b.attr("id").and_then(|i| i.parse::<u32>().ok()) else { continue };
                b.set_attr("id", &after_rows(v, i).to_string());
            }
        }
    }
    if let (true, Op::Gone(v), true) = (custom, op, e.is("rowBreaks")) {
        for b in e.elems_mut() {
            let Some(i) = b.attr("id").and_then(|i| i.parse::<u32>().ok()) else { continue };
            b.set_attr("id", &without_rows(v, i).to_string());
        }
    }
    if custom && matches!(e.local(), "cellWatch" | "singleXmlCell") {
        if let Some(r) = e.attr("r").and_then(|t| Range::read(&t)) {
            e.set_attr("r", &place(op, r.f0, r.c0).map(|p| Range::single(p.0, p.1).a1()).unwrap_or_default());
        }
    }
    for h in e.elems_mut() {
        fix_tree(h, custom, sheet, op)?;
    }
    // Whatever has been left without cells disappears.
    if e.is("scenario") {
        e.children.retain(|h| !matches!(h, Child::E(x) if x.is("inputCells") && x.attr("r").as_deref() == Some("")));
        let n = e.elems().count();
        e.set_attr("count", &n.to_string());
    }
    let sin = |x: &Elem| {
        matches!(x.local(), "mergeCell" | "hyperlink" | "autoFilter" | "nsvFilter" | "ignoredError" | "protectedRange" | "comment" | "threadedComment" | "sortState" | "sortCondition") && (x.attr("ref").as_deref() == Some("") || x.attr("sqref").as_deref() == Some(""))
            || matches!(x.local(), "conditionalFormatting" | "dataValidation" | "sparkline" | "ignoredError" | "protectedRange") && (x.attr("sqref").as_deref() == Some("") || x.child("sqref").is_some_and(|s| s.text().is_empty()))
            || x.is("mergeCell") && x.attr("ref").is_some_and(|r| !r.contains(':'))
            || matches!(x.local(), "cellWatch" | "singleXmlCell") && x.attr("r").as_deref() == Some("")
            || x.is("dataRef") && x.attr("ref").as_deref() == Some("")
    };
    e.children.retain(|h| !matches!(h, Child::E(x) if sin(x)));
    e.children.retain(|h| !matches!(h, Child::E(x) if matches!(x.local(), "mergeCells" | "hyperlinks" | "dataValidations" | "ignoredErrors" | "protectedRanges" | "cellWatches" | "sparklines" | "sparklineGroups" | "conditionalFormattings" | "dataRefs") && x.elems().next().is_none()));
    e.children.retain(|h| !matches!(h, Child::E(x) if x.is("sparklineGroup") && x.child("sparklines").is_none()));
    e.children.retain(|h| !matches!(h, Child::E(x) if x.is("ext") && x.elems().next().is_none() && x.attr("uri").is_some_and(|u| OF_CELLS.contains(&&*u.to_ascii_uppercase()))));
    for x in e.elems_mut().filter(|x| matches!(x.local(), "mergeCells" | "dataValidations" | "dataRefs")) {
        if x.attr("count").is_some() {
            let n = x.elems().count();
            x.set_attr("count", &n.to_string());
        }
    }
    Ok(())
}

/// How the rows of a part are written again.
pub(crate) struct Walk<'a> {
    pub h: &'a crate::Sheet,
    /// What has moved its rows and columns, in order.
    pub ops: &'a [Op],
    /// What its formulas lack: the name of the sheet that changes, whether it is this one, and what
    /// is done to it. `None`: `h` is already as it has to be.
    pub fixing: Option<(&'a str, bool, &'a Op)>,
}
impl Walk<'_> {
    fn range(&self, r: Range) -> Option<Range> {
        self.ops.iter().try_fold(r, |r, op| move_range(r, op))
    }
    fn row(&self, f: u32) -> Option<u32> {
        self.range(Range { f0: f, c0: 0, f1: f, c1: MAX_COLS - 1 }).map(|r| r.f0)
    }
    fn column(&self, c: u32) -> Option<u32> {
        self.range(Range { f0: 0, c0: c, f1: MAX_ROWS - 1, c1: c }).map(|r| r.c0)
    }
    /// The formula to be written for a cell of the part.
    fn formula(&self, f: u32, c: u32) -> Option<String> {
        match self.fixing {
            Some((sheet, own, op)) => self.h.formula(f, c).map(|t| fix(&t, own, sheet, op).unwrap_or(t)),
            None => self.range(Range::single(f, c)).and_then(|r| self.h.formula(r.f0, r.c0)),
        }
    }
}

/// Rows of the sheet with the cells in their new place and the formulas fixed. It goes over every
/// cell of the sheet: a big one is shared out among several threads.
pub(crate) fn fix_rows(s: &str, pre: &str, w: &Walk) -> Result<String, Error> {
    const BIG: usize = 1 << 20;
    let starts = if s.len() < BIG { None } else { share_out(s, pre, threads()) };
    let Some(starts) = starts.filter(|v| v.len() > 1) else { return fix_some_rows(s, pre, w) };
    let parts: Vec<Result<String, Error>> = std::thread::scope(|scope| {
        let ends = starts[1..].iter().map(|x| x.0).chain([s.len()]);
        let hs: Vec<_> = starts.iter().zip(ends).map(|(a, b)| scope.spawn(move || fix_some_rows(&s[a.0..b], pre, w))).collect();
        hs.into_iter().map(|h| h.join().unwrap_or_else(|_| Err(Error::Corrupt("fila incompleta".into())))).collect()
    });
    Ok(parts.into_iter().collect::<Result<Vec<_>, _>>()?.concat())
}
fn fix_some_rows(s: &str, pre: &str, w: &Walk) -> Result<String, Error> {
    let mut o = String::with_capacity(s.len() + s.len() / 8);
    let moves = !w.ops.is_empty();
    // Where each column goes: the same for all the rows.
    let columns = w.ops.iter().any(|op| matches!(op, Op::Shift { axis: Axis2::Columns, .. }));
    let mut f_ant: Option<u32> = None;
    let mut at = 0;
    while let Some(row) = open(s, at)? {
        at = row.end;
        let f = attributes(row.attrs).find(|a| a.0 == "r").map(|a| a.1).and_then(|r| r.parse::<u32>().ok()).map_or(f_ant.map_or(0, |f| f + 1), |r| r.saturating_sub(1));
        f_ant = Some(f);
        let Some(g) = w.row(f) else {
            if !row.blank {
                at = end_of_parent(s, at)?;
            }
            continue;
        };
        let _ = write!(o, "<{pre}row");
        if moves {
            push_attrs(&mut o, row.attrs, &["r", "spans"]);
            let _ = write!(o, " r=\"{}\"", g + 1);
        } else {
            o.push_str(row.attrs);
        }
        o.push('>');
        if !row.blank && pre.is_empty() {
            let begin = o.len();
            if let Some(end) = fix_plain_row(&mut o, s, at, w, (f, g), columns) {
                at = end;
                o.push_str("</row>");
                continue;
            }
            o.truncate(begin);
        }
        let mut col = 0;
        while let Some(c) = if row.blank { None } else { open(s, at)? } {
            let past = |i: usize| if c.blank { Ok(i) } else { end_of_parent(s, i) };
            if c.name.rsplit(':').next() != Some("c") {
                at = past(c.end)?;
                o.push_str(&s[c.begin..at]);
                continue;
            }
            let own = attributes(c.attrs).find(|a| a.0 == "r").map(|a| a.1);
            let x = own.and_then(cell_ref).map_or(col, |r| r.1);
            col = x + 1;
            let position = if columns { w.column(x) } else { Some(x) };
            let Some(y) = position else {
                at = past(c.end)?;
                continue;
            };
            at = c.begin;
            if moves {
                // Its name changes, and the rest is as it was.
                match own {
                    Some(r) => {
                        let r = r.as_ptr() as usize - s.as_ptr() as usize..r.as_ptr() as usize - s.as_ptr() as usize + r.len();
                        o.push_str(&s[at..r.start]);
                        push_cell(&mut o, g, y);
                        at = r.end;
                    }
                    None => {
                        at = c.begin + 1 + c.name.len();
                        let _ = write!(o, "<{} r=\"", c.name);
                        push_cell(&mut o, g, y);
                        o.push('"');
                    }
                }
            }
            if !c.blank {
                fix_inside(&mut o, s, &mut at, c.end, |o, e| fix_f(o, s, e, pre, w, (f, x)))?;
            } else {
                o.push_str(&s[at..c.end]);
                at = c.end;
            }
        }
        if !row.blank {
            at = end_of_parent(s, at)?;
        }
        let _ = write!(o, "</{pre}row>");
    }
    Ok(o)
}
/// Writes the cells of a row, from `at`, with their new places, and returns where the row ends. Only a
/// row as programs write them; `None` for any other.
fn fix_plain_row(o: &mut String, s: &str, mut at: usize, w: &Walk, (f, g): (u32, u32), columns: bool) -> Option<usize> {
    let b = s.as_bytes();
    let moves = !w.ops.is_empty();
    // From where on it has not been written yet, unless it belongs to a cell that goes.
    let mut done = Some(at);
    let mut x = 0;
    loop {
        let i = at + memchr::memchr(b'<', &b[at..])?;
        at = i + 2;
        match b[i + 1..] {
            [b'c', b' ', b'r', b'=', b'"', ..] => {
                let r = i + 6;
                let z = r + b[r..].iter().take(12).position(|c| *c == b'"')?;
                x = plain_place(&b[r..z], f)?;
                if let Some(d) = done {
                    o.push_str(&s[d..i]);
                }
                at = z;
                done = Some(i);
                if !moves {
                    continue;
                }
                let to = if columns { w.column(x) } else { Some(x) };
                done = to.map(|y| {
                    o.push_str("<c r=\"");
                    push_cell(o, g, y);
                    z
                });
            }
            [b'f', b' ' | b'>' | b'/', ..] => {
                let e = next(s, i).ok()??;
                if let Some(d) = done {
                    o.push_str(&s[d..i]);
                    fix_f(o, s, &e, "", w, (f, x));
                    done = Some(e.end);
                }
                at = e.end;
            }
            [b'v', b' ' | b'>' | b'/', ..] | [b'i', b's', b'>', ..] | [b't', b' ' | b'>' | b'/', ..] => {}
            [b'/', b'c' | b'v', b'>', ..] | [b'/', b'i', b's', b'>', ..] | [b'/', b't', b'>', ..] => {}
            [b'/', b'r', b'o', b'w', b'>', ..] => {
                if let Some(d) = done {
                    o.push_str(&s[d..i]);
                }
                return Some(i + 6);
            }
            _ => return None,
        }
    }
}
/// The column of `A1` if it is a cell of row `f`, written as programs do.
fn plain_place(t: &[u8], f: u32) -> Option<u32> {
    let n = t.iter().take(4).take_while(|c| c.is_ascii_uppercase()).count();
    let c = t[..n].iter().fold(0, |c, l| c * 26 + (l - b'A') as u32 + 1);
    let r = t[n..].iter().try_fold(0u32, |r, d| d.is_ascii_digit().then(|| r.wrapping_mul(10).wrapping_add((d - b'0') as u32)))?;
    (n > 0 && n <= 3 && c <= MAX_COLS && t.len() - n <= 7 && r == f + 1).then(|| c - 1)
}
/// The attributes but these.
fn push_attrs(o: &mut String, a: &str, without: &[&str]) {
    for (k, v) in attributes(a).filter(|x| !without.contains(&x.0)) {
        let q = if v.contains('"') { '\'' } else { '"' };
        o.push(' ');
        o.push_str(k);
        o.push('=');
        o.push(q);
        o.push_str(v);
        o.push(q);
    }
}
/// Copies a cell from `at` until it closes, with its formula, if it has one, written by `formula`.
/// What it has inside starts at `i`.
fn fix_inside(o: &mut String, s: &str, at: &mut usize, mut i: usize, mut formula: impl FnMut(&mut String, &Chunk)) -> Result<(), Error> {
    while let Some(e) = open(s, i)? {
        if e.name.rsplit(':').next() != Some("f") {
            i = if e.blank { e.end } else { end_of_parent(s, e.end)? };
            continue;
        }
        let Some(e) = next(s, e.begin)? else { break };
        o.push_str(&s[*at..e.begin]);
        formula(o, &e);
        (i, *at) = (e.end, e.end);
    }
    let end = end_of_parent(s, i)?;
    o.push_str(&s[*at..end]);
    *at = end;
    Ok(())
}
fn fix_f(o: &mut String, s: &str, e: &Chunk, pre: &str, w: &Walk, p: (u32, u32)) {
    // Shared ones are written out whole: once moved they are no longer equal to each other.
    let kind = e.attr("t");
    let shared = kind == Some("shared");
    let moves = !w.ops.is_empty();
    let Some(fresh) = w.formula(p.0, p.1) else {
        if moves && kind == Some("dataTable") {
            let moved = |k: &str| e.attr(k).and_then(Range::read).and_then(|r| w.range(r)).map(|r| r.a1());
            let v: Vec<(&str, Option<String>)> = ["ref", "r1", "r2"].into_iter().filter_map(|k| Some((k, Some(moved(k)?)))).collect();
            let _ = write!(o, "<{pre}f{}/>", with_attrs(e.attrs, &v));
            return;
        }
        return o.push_str(e.all(s));
    };
    o.push('<');
    o.push_str(pre);
    o.push('f');
    let area = if moves && !shared { e.attr("ref").and_then(Range::read).and_then(|r| w.range(r)) } else { None };
    match area {
        _ if shared => push_attrs(o, e.attrs, &["t", "si", "ref"]),
        Some(r) => {
            push_attrs(o, e.attrs, &["ref"]);
            let _ = write!(o, " ref=\"{}\"", r.a1());
        }
        None => o.push_str(e.attrs),
    }
    o.push('>');
    o.push_str(&escape(&fresh));
    o.push_str("</");
    o.push_str(pre);
    o.push_str("f>");
}

/// Parts of the package that hang from a sheet, by relationship type.
pub(crate) fn dangling(q: &mut Package, part: &str, kind: &str) -> Vec<String> {
    q.relationships(part).values().filter(|r| r.kind == kind && !r.external).map(|r| r.target.clone()).collect()
}

/// What a sheet has around its rows that follows the cells: something with formulas, or with areas.
const FORMULAS: u8 = 1;
const AREAS: u8 = 2;
fn marks_in(s: &str) -> u8 {
    // The rows have none of it, and they are nearly all the text.
    let (a, b) = crate::chunks::split(s).map_or((s, ""), |p| (p.before, p.after));
    let has = |v: &[&str]| v.iter().any(|x| a.contains(x) || b.contains(x));
    let formulas = has(&["conditionalFormatting", "dataValidation", "sparkline", "dataRef "]);
    let areas = has(&["<mergeCell", ":mergeCell", "hyperlink", "protectedRange", "ignoredError", "sqref>", "autoFilter", "cellWatch"]);
    FORMULAS * formulas as u8 | AREAS * areas as u8
}

/// Formulas that look for a sheet with that name, or that may make it up.
fn waiting_for(l: &Workbook, name: &str) -> Vec<Pos> {
    let small = name.to_lowercase();
    let says = |t: &str| t.contains("INDIRECT(") || t.contains('!') && t.to_lowercase().contains(&small);
    l.sheets.iter().enumerate().flat_map(|(j, h)| h.formulas.iter().filter(|x| h.formula(x.0, x.1 as u32).is_some_and(|t| says(&t))).map(move |x| (j, x.0, x.1 as u32))).collect()
}

impl Editor {
    /// Inserts or removes rows or columns, and leaves the workbook as it would be read afterwards.
    fn perform(&mut self, l: &mut Workbook, i: usize, op: &Op) -> R<()> {
        self.note_moved(i, op);
        self.note_move(l, i, op);
        if self.only_cells(l, i) {
            self.move_cells(l, op);
            return Ok(());
        }
        self.operate(l, i, op)?;
        self.write_cut()?;
        let r = self.reread(l);
        r
    }
    /// Formulas that the file has without a result were computed when it was opened. As their cells are
    /// not read again, the results have to be in the file: it is compared with the workbook when saved.
    fn write_results(&mut self, l: &Workbook) -> R<bool> {
        self.trust_rows(l);
        let mut any = false;
        for (i, h) in l.sheets.iter().enumerate().filter(|x| !x.1.formulas.is_empty() && !x.1.truncated) {
            let b = self.package.shared(&self.parts[i]).map_err(err)?;
            if memchr::memmem::find(&b[..b.len().min(4096)], b":worksheet").is_some() {
                // Its names have a prefix, as hardly any program writes: it is read whole.
                self.unknown.insert(self.parts[i].clone());
                continue;
            }
            let bare = memchr::memmem::find_iter(&b, "</f></c>").count() + memchr::memmem::find_iter(&b, "/></c>").filter(|k| b[..*k].iter().rposition(|c| *c == b'<').is_some_and(|k| b[k + 1..].starts_with(b"f"))).count();
            if bare > h.no_value.len() {
                any = true;
                for (f, c, _) in &h.formulas {
                    self.k[i].cells.add((*f, *c as u32), crate::dump::VALUE);
                }
            }
        }
        Ok(any)
    }
    /// Applies the operation to the whole workbook.
    fn operate(&mut self, l: &mut Workbook, i: usize, op: &Op) -> R<()> {
        self.trust_rows(l);
        if self.operate_later(l, i, op)? {
            return Ok(());
        }
        self.dump(l)?;
        if op.moves() && self.write_results(l)? {
            self.dump(l)?;
        }
        if op.moves() {
            self.free_objects(l, i, Some(op), |_| true)?;
        }
        let name = l.sheets[i].name.clone();
        let q = &mut self.package;
        // The name may come with other capitalization or with letters like `&#241;`: when in doubt, look.
        let mentions = |s: &str| s.contains('!') || s.contains("&#") || s.contains(&*escape(&name)) || s.contains(&*name);
        let mut touched = vec![];
        for (j, part) in self.parts.iter().enumerate() {
            let custom = j == i;
            if custom && matches!(op, Op::Remove { .. }) {
                continue;
            }
            let s = text(&q.part(part).map_err(err)?).map_err(err)?;
            if !custom && !mentions(&s) {
                continue;
            }
            let touches_rows = op.moves() && custom || mentions(&s) && crate::in_place::any_changes(&l.sheets[j], custom, &name, op);
            let (n, r) = around(
                &s,
                |a, pre| {
                    let r = fix_tree(&mut a.root, custom, &name, op);
                    if let (true, Op::Shift { axis: Axis2::Columns, en, n }) = (custom, op) {
                        move_cols(a, pre, *en, *n);
                    }
                    Ok(r)
                },
                |f, pre, o| {
                    if touches_rows {
                        let ops = if custom && op.moves() { std::slice::from_ref(op) } else { &[] };
                        o.push_str(&fix_rows(f, pre, &Walk { h: &l.sheets[j], ops, fixing: Some((&name, custom, op)) })?);
                    } else {
                        o.push_str(f);
                    }
                    Ok(())
                },
            )
            .map_err(err)?;
            r?;
            q.set(part, n.into_bytes());
            if touches_rows {
                touched.push((j, crate::in_place::can(l, j, custom, op, &|f| crate::in_place::says_height(&s, f))));
            }
        }
        for (j, known) in touched {
            if known {
                crate::in_place::operate(l, j, j == i, &name, op);
            } else {
                self.unknown.insert(self.parts[j].clone());
            }
        }
        self.operate_parts(i, &name, op)
    }
    /// The same for what is around the cells, when they are not in the parts.
    pub(crate) fn fix_around(&mut self, i: usize, name: &str, op: &Op) -> R<()> {
        for (j, part) in self.parts.iter().enumerate() {
            let s = text(&self.package.part(part).map_err(err)?).map_err(err)?;
            let custom = j == i;
            if !custom && !(s.contains('!') || s.contains("&#") || s.contains(&*escape(name)) || s.contains(name)) {
                continue;
            }
            let (n, r) = around(
                &s,
                |a, pre| {
                    let r = fix_tree(&mut a.root, custom, name, op);
                    if let (true, Op::Shift { axis: Axis2::Columns, en, n }) = (custom, op) {
                        move_cols(a, pre, *en, *n);
                    }
                    Ok(r)
                },
                |_, _, _| Ok(()),
            )
            .map_err(err)?;
            r?;
            self.package.set(part, n.into_bytes());
        }
        Ok(())
    }
    /// Is there anything apart from the cells that uses what is going to be moved? Names, charts, validations and conditional formatting.
    pub(crate) fn is_used(&mut self, l: &Workbook, i: usize, op: &Op) -> R<bool> {
        // One edit after another read more than opening the file may.
        self.package.refresh();
        let name = l.sheets[i].name.clone();
        let touches = |f: &str, custom| fix(f, custom, &name, op).is_some();
        if Self::cameras_use(l, i, op) {
            return Ok(true);
        }
        if l.names.iter().any(|n| touches(&n.formula, false)) {
            return Ok(true);
        }
        for (j, h) in l.sheets.iter().enumerate() {
            for (_, g) in h.charts() {
                if g.groups.iter().flat_map(|g| &g.series).flat_map(|s| &s.refs).flatten().any(|r| touches(r, j == i)) {
                    return Ok(true);
                }
            }
        }
        if op.areas() {
            let h = &l.sheets[i];
            let moves = |r: Range| whole_after(r, op) != Some(r);
            let point = |p: &crate::Point| moves(Range::single(p.row, p.col));
            let object = |a: &crate::Anchor| match a {
                crate::Anchor::TwoCell(a, b) | crate::Anchor::OnSide(a, b) => point(a) || point(b),
                crate::Anchor::OneCell(a, ..) | crate::Anchor::OneCellOnSide(a, ..) => point(a),
                crate::Anchor::Absolute(..) => false,
            };
            if h.merged.iter().any(|m| moves(*m)) || h.links.iter().any(|x| moves(x.range)) || h.comments.keys().any(|p| moves(Range::single(p.0, p.1))) || h.tables.iter().any(|t| moves(t.range)) || h.filter.as_ref().is_some_and(|g| moves(g.range)) || h.objects.iter().any(|o| object(&o.anchor)) {
                return Ok(true);
            }
        }
        Ok(self.carry_marks(i, &name, op, false)? || self.carry_controls(i, &name, op, false)? || self.carry_texts(i, &name, op, false)? || self.parts_use(i, &name, op)?)
    }
    /// Validations and conditional formatting of all the sheets. Returns whether anything changes.
    fn carry_marks(&mut self, i: usize, name: &str, op: &Op, set: bool) -> R<bool> {
        let mut changes = false;
        for (j, part) in self.parts.iter().enumerate() {
            let skipped = |marks: u8| marks & FORMULAS == 0 && !(j == i && op.areas() && marks & AREAS != 0);
            // A big sheet takes long to read, and it is asked with every group of cells that is dropped.
            if self.package.noted(part).is_some_and(skipped) {
                continue;
            }
            let s = text(&self.package.part(part).map_err(err)?).map_err(err)?;
            let marks = marks_in(&s);
            self.package.note(part, marks);
            if skipped(marks) {
                continue;
            }
            let mut this_one = false;
            let (n, r) = around(
                &s,
                |a, _| {
                    let show = |a: &Tree| {
                        let mut o = String::new();
                        a.root.write(&mut o);
                        o
                    };
                    let before = show(a);
                    let r = fix_tree(&mut a.root, j == i, name, op);
                    this_one = show(a) != before;
                    Ok(r)
                },
                |f, _, o| {
                    o.push_str(f);
                    Ok(())
                },
            )
            .map_err(err)?;
            r?;
            changes |= this_one;
            if this_one && set {
                self.package.set(part, n.into_bytes());
            }
        }
        Ok(changes)
    }
    /// Finishes moving some cells: whatever uses them without being a cell. `l` already has the cells in place.
    pub(crate) fn carry(&mut self, l: &mut Workbook, i: usize, op: &Op, dest: Range) -> R<()> {
        let names = l.names.clone();
        self.dump(l)?;
        self.free_objects(l, i, None, |_| true)?;
        let name = l.sheets[i].name.clone();
        self.carry_marks(i, &name, op, true)?;
        self.operate_parts(i, &name, op)?;
        // The height of the rows follows what has come and gone.
        let at = if let Op::Send { to, .. } = op { l.sheets.iter().position(|h| h.name == *to).unwrap_or(i) } else { i };
        self.unknown.extend([i, at].map(|k| self.parts[k].clone()));
        self.reread(l)?;
        let g = crate::recalc::Graph::new(l);
        let mut start: Vec<Pos> = l.sheets[at].in_range(dest).map(|(f, c)| (at, f, c.col as u32)).collect();
        // What the formulas that lost a cell show now.
        start.extend(l.sheets.iter().enumerate().flat_map(|(j, h)| h.no_value.iter().map(move |p| (j, p.0, p.1))));
        if let Op::Move { de, .. } | Op::Send { de, .. } = op {
            start.extend((de.f0..=de.f1).flat_map(|f| (de.c0..=de.c1).map(move |c| (i, f, c))).take(100_000));
        }
        // A name that reaches less no longer leads from what it has lost to who uses it.
        let users = crate::names::users_of_changed(l, &names);
        start.extend(&users);
        let mut what = g.affected(l, &start);
        what.extend(users);
        what.light_sort();
        what.dedup();
        self.recompute(l, &what, &mut vec![]);
        Ok(())
    }
    pub(crate) fn operate_parts(&mut self, i: usize, name: &str, op: &Op) -> R<()> {
        let q = &mut self.package;
        let mentions = |s: &str| s.contains('!') || s.contains("&#") || s.contains(&*escape(name)) || s.contains(name);
        // Defined names, charts, tables and pivot table sources.
        let parts: Vec<String> = q.names().filter(|n| n.ends_with(".xml") && (n.starts_with("xl/charts/chart") || n.starts_with("xl/tables/") || n.starts_with("xl/namedsheetviews/") || n.starts_with("xl/pivotcache/pivotcachedefinition") || *n == "xl/connections.xml") || *n == self.workbook_part.to_lowercase()).map(String::from).collect();
        // Its tables, the cells that were taken from an XML and what each person filters.
        let tables: Vec<String> = ["table", "tableSingleCells", "namedSheetView"].iter().flat_map(|k| dangling(q, &self.parts[i], k)).collect();
        for p in parts {
            let b = q.part(&p).map_err(err)?;
            let own = tables.iter().any(|t| t.eq_ignore_ascii_case(&p));
            if !own && !mentions(&String::from_utf8_lossy(&b)) {
                continue;
            }
            let mut a = Tree::read(&b).map_err(err)?;
            fix_tree(&mut a.root, own, name, op)?;
            if own && a.root.is("table") {
                crate::tables::fit_filter(&mut a.root);
            }
            a.root.walk_mut(&mut |e| {
                if e.is("worksheetSource") {
                    let was = e.attr("ref");
                    // One without cells could not be read: it says the ones it had.
                    if fix_source(e, false, name, op) && e.attr("ref").as_deref() == Some("") {
                        e.set_attr("ref", &was.unwrap_or_default());
                    }
                }
                if let Some(n) = e.attr("cell").filter(|_| e.is("parameter")).and_then(|t| fix(&t, false, name, op)) {
                    e.set_attr("cell", &n);
                }
            });
            // Those that stay as they are do not have to be read again.
            let n = a.write();
            if n != b {
                q.set(&p, n);
            }
        }
        if op.areas() {
            self.carry_dangling(i, name, op)?;
        } else if op.moves() {
            let axis = match op {
                Op::Shift { axis, .. } => axis,
                _ => &Axis2::Rows,
            };
            for p in dangling(q, &self.parts[i], "comments").into_iter().chain(dangling(q, &self.parts[i], "threadedComment")) {
                let mut a = Tree::read(&q.part(&p).map_err(err)?).map_err(err)?;
                fix_tree(&mut a.root, true, name, op)?;
                crate::threads::put(q, &self.parts[i], &p, &a)?;
            }
            let rows = *axis == Axis2::Rows;
            let move_to = |x: u32| {
                let r = if rows { Range { f0: x, f1: x, c0: 0, c1: 0 } } else { Range { f0: 0, f1: 0, c0: x, c1: x } };
                match (move_range(r, op), op) {
                    (None, Op::Gone(v)) => Some(without_rows(v, x)),
                    (r, _) => r.map(|r| if rows { r.f0 } else { r.c0 }),
                }
            };
            let en = match op {
                Op::Shift { en, .. } => en,
                _ => &0,
            };
            for p in dangling(q, &self.parts[i], "drawing") {
                let mut a = Tree::read(&q.part(&p).map_err(err)?).map_err(err)?;
                let (cell, inside) = if rows { ("row", "rowOff") } else { ("col", "colOff") };
                let gone = |x: u32| if let Op::Gone(v) = op { v.binary_search(&x).is_ok() } else { move_to(x).is_none() };
                a.root.walk_mut(&mut |e| {
                    let at = |k: &str| Some(e.child(k)?.child(cell)?.text().trim().parse::<u32>().unwrap_or(0));
                    let (first, last) = (at("from"), at("to"));
                    let mut put = |k: &str, to: u32, cut: bool| {
                        let Some(e) = e.child_mut(k) else { return };
                        if let Some(x) = e.child_mut(cell) {
                            x.set_text(&to.to_string());
                        }
                        // Of a cell that goes away there is nothing left: it begins or ends at the next one.
                        if let Some(x) = e.child_mut(inside).filter(|_| cut) {
                            x.set_text("0");
                        }
                    };
                    let to = |x: u32| move_to(x).unwrap_or(*en);
                    match (first, last) {
                        // When all its cells go away, it stays as big as it was.
                        (Some(a), Some(b)) if gone(a) && gone(b) => {
                            put("from", to(a), false);
                            put("to", to(a).saturating_add(b.saturating_sub(a)).min(if rows { crate::MAX_ROWS } else { crate::MAX_COLS } - 1), false);
                        }
                        (Some(a), Some(b)) => {
                            put("from", to(a), gone(a));
                            put("to", to(b), gone(b));
                        }
                        (Some(a), None) => put("from", to(a), false),
                        _ => {}
                    }
                });
                q.set(&p, a.write());
            }
            // Old-style notes repeat their cell in a separate drawing.
            for p in dangling(q, &self.parts[i], "vmlDrawing") {
                let Ok(mut a) = Tree::read(&well_formed(q.part(&p).map_err(err)?)) else { return Err("Esta hoja tiene notas que RustyOffice no sabe mover".into()) };
                // The box of a note goes with its cell, as the note does.
                let gone = |x: u32| if let Op::Gone(v) = op { v.binary_search(&x).is_ok() } else { move_to(x).is_none() };
                a.root.children.retain(|c| {
                    let Child::E(e) = c else { return true };
                    let Some(d) = e.child("ClientData").filter(|d| e.is("shape") && d.attr("ObjectType").as_deref() == Some("Note")) else { return true };
                    !d.child(if rows { "Row" } else { "Column" }).and_then(|x| x.text().trim().parse().ok()).is_some_and(&gone)
                });
                a.root.walk_mut(&mut |e| {
                    if e.is("ClientData") {
                        let k = if rows { "Row" } else { "Column" };
                        let Some(v) = e.child(k).and_then(|x| x.text().trim().parse::<u32>().ok()) else { return };
                        let new = move_to(v).unwrap_or(*en);
                        if let Some(x) = e.child_mut(k) {
                            x.set_text(&new.to_string());
                        }
                        if let Some(x) = e.child_mut("Anchor") {
                            let mut n: Vec<i64> = x.text().split(',').filter_map(|t| t.trim().parse().ok()).collect();
                            if n.len() == 8 {
                                for k in if rows { [2, 6] } else { [0, 4] } {
                                    n[k] = (n[k] + new as i64 - v as i64).max(0);
                                }
                                x.set_text(&n.iter().map(i64::to_string).collect::<Vec<_>>().join(", "));
                            }
                        }
                    }
                });
                q.set(&p, a.write());
            }
        }
        self.carry_controls(i, name, op, true)?;
        self.carry_texts(i, name, op, true)?;
        self.carry_cameras(i, name, op)
    }
    pub(crate) fn reread(&mut self, l: &mut Workbook) -> R<()> {
        self.package.refresh();
        let warnings = std::mem::take(&mut l.warnings);
        let mut charts = std::mem::take(&mut self.charts);
        let mut computed = vec![];
        let kept = crate::in_place::Kept { charts: Some(&mut charts), computed: Some(&mut computed), ..self.kept(l) };
        let unknown: Vec<usize> = l.sheets.iter().map(|h| h.no_value.len()).collect();
        let mut n = Workbook::read_again(&mut self.package, &mut |_| {}, kept).map_err(err)?;
        self.charts = charts;
        let mut waiting: HashMap<String, Changes> = self.parts.drain(..).zip(self.k.drain(..)).filter(|x| x.1.moved.is_some()).collect();
        n.warnings = warnings;
        n.active = l.active;
        n.changes = l.changes.take();
        crate::changes::rebind(&mut n, &l.texts);
        self.parts = crate::reader::parts(&mut self.package, &self.workbook_part).map_err(err)?;
        self.k = self.parts.iter().map(|p| waiting.remove(p).unwrap_or_default()).collect();
        // The part of these does not have their cells: they can only be the ones there were. With arrays, which the
        // part does not have either, there may be more rows or fewer: one with an error is tried again when it is
        // read, and it may fill other cells.
        let same = |h: &crate::Sheet, m: &crate::later::Moved| !h.truncated && (h.rows.len() == m.count || !h.arrays.is_empty());
        if !waiting.is_empty() || self.k.iter().enumerate().any(|(j, k)| k.moved.as_ref().is_some_and(|m| n.sheets.get(j).is_none_or(|h| !same(h, m)))) {
            return Err(err(Error::Corrupt("hoja no válida".into())));
        }
        // Some that had no result may have it since it was read.
        for ((k, h), was) in self.k.iter_mut().zip(&n.sheets).zip(unknown) {
            k.results &= h.no_value.len() == was;
        }
        self.forget_graph();
        self.late.moved();
        self.stale.all = true;
        self.compute = true;
        *l = n;
        // An array that is tried again gives another result to the formulas that look at it: the parts have the one before.
        self.computed_on_reading(l, &computed);
        #[cfg(test)]
        self.check_waiting(l);
        Ok(())
    }
    /// Whether something of the sheet says its place in a way that is not followed: a control, or a
    /// query of another program with its columns or the order of its rows written down.
    fn has_fixed(&mut self, i: usize, columns: bool) -> bool {
        self.package.relationships(&self.parts[i]).into_values().any(|r| match r.kind.as_str() {
            "control" => true,
            "queryTable" => self.package.xml(&r.target).map_or(true, |q| q.child("queryTableRefresh").is_some_and(|x| columns || x.child("sortState").is_some())),
            _ => false,
        })
    }
    /// Deletes the visible rows of a span. With a filter on, the hidden ones stay.
    pub fn remove_rows(&mut self, l: &mut Workbook, i: usize, f0: u32, n: u32) -> R<()> {
        let h = l.sheets[i].clone();
        if !h.has_filtered(f0, f0 + n - 1) {
            return self.insert(l, i, Axis2::Rows, f0, -(n as i64));
        }
        self.remove_rows_at(l, i, (f0..f0 + n).filter(|f| !h.filtered(*f)).collect())
    }
    /// Removes these rows (sorted) as one step and in a single pass over the book.
    pub(crate) fn remove_rows_at(&mut self, l: &mut Workbook, i: usize, gone: Vec<u32>) -> R<()> {
        if self.is_csv() {
            return Err("En un CSV todavía no se pueden insertar ni quitar filas: guárdalo como Excel".into());
        }
        let (Some(&first), Some(&last)) = (gone.first(), gone.last()) else { return Ok(()) };
        if (last - first) as usize + 1 == gone.len() {
            return self.insert(l, i, Axis2::Rows, first, -(gone.len() as i64));
        }
        let h = l.sheets[i].clone();
        crate::protection::allowed(&h, crate::protection::Permission::DeleteRows)?;
        let is_gone = |f: u32| gone.binary_search(&f).is_ok();
        let focus = Range { f0: first, c0: 0, f1: last, c1: MAX_COLS - 1 };
        if h.protected && h.in_range(focus).any(|(f, c)| is_gone(f) && (c.kind != crate::Kind::Blank || c.formula) && !l.is_open_as(&h, f, c.col as u32, c.style)) {
            return Err("La hoja está protegida: hay celdas bloqueadas en lo que se eliminaría".into());
        }
        let another = |what: &str| Err(format!("{what}: esta operación no se puede hacer aquí"));
        if h.pivots.iter().any(|r| r.f1 >= first) {
            return another("Movería una tabla dinámica");
        }
        // How many of the rows from `a` to `b` go.
        let count = |a: u32, b: u32| gone.partition_point(|p| *p <= b).saturating_sub(gone.partition_point(|p| *p < a)) as u32;
        let cut = |r: &Range| (1..=r.f1 - r.f0).contains(&count(r.f0, r.f1));
        if h.arrays.wide().any(|a| !a.is_dynamic() && cut(&a.range)) {
            return another("Cortaría una fórmula matricial");
        }
        for t in h.tables.iter() {
            let r = &t.range;
            let data = (r.f0 + t.header as u32, r.f1.saturating_sub(t.totals as u32));
            if t.header && is_gone(r.f0) || t.totals && is_gone(r.f1) || cut(r) && data.0 <= data.1 && count(data.0, data.1) > data.1 - data.0 {
                return another("Rompería una tabla");
            }
        }
        if self.has_fixed(i, false) {
            return another("La hoja tiene controles u objetos incrustados");
        }
        self.can_come_back(l, i, &Op::Gone(gone.clone()))?;
        self.whole(l, (i, focus), |s, l| {
            let g = s.take_graph(l);
            let mut start: Vec<Pos> = s.fold_arrays(l, i, &cut);
            let mut what: BTreeSet<Pos> = start.iter().copied().collect();
            start.extend(h.in_range(focus).filter(|x| is_gone(x.0)).map(|(f, c)| (i, f, c.col as u32)));
            let op = Op::Gone(gone.clone());
            for p in looks_at_places(l, i, &op) {
                start.push(p);
                what.insert(p);
            }
            what.extend(g.affected(l, &start));
            s.track_op(l, i, &op)?;
            s.perform(l, i, &op)?;
            let what: Vec<Pos> = what
                .into_iter()
                .filter_map(|(j, f, c)| if j == i { move_range(Range::single(f, c), &op).map(|r| (j, r.f0, r.c0)) } else { Some((j, f, c)) })
                .filter(|p| l.sheets[p.0].cell(p.1, p.2).is_some_and(|c| c.formula))
                .collect();
            s.recompute(l, &what, &mut vec![]);
            s.show_new_titles(l, i, &h, &op);
            Ok(())
        })
    }
    /// Inserts (positive `n`) or deletes rows or columns.
    pub fn insert(&mut self, l: &mut Workbook, i: usize, axis: Axis2, en: u32, n: i64) -> R<()> {
        if n <= 0 || axis != Axis2::Rows {
            return self.insert_only(l, i, axis, en, n);
        }
        self.with_table_charts(l, i, |s, l| s.insert_only(l, i, axis, en, n))
    }
    fn insert_only(&mut self, l: &mut Workbook, i: usize, axis: Axis2, en: u32, n: i64) -> R<()> {
        if self.is_csv() {
            return Err("En un CSV todavía no se pueden insertar ni quitar filas: guárdalo como Excel".into());
        }
        let h = l.sheets[i].clone();
        let rows = axis == Axis2::Rows;
        let k = n.unsigned_abs() as u32;
        if n == 0 || n.unsigned_abs() > if rows { MAX_ROWS } else { MAX_COLS } as u64 {
            return Err("Son demasiadas de una vez".into());
        }
        use crate::protection::Permission::*;
        crate::protection::allowed(&h, match (rows, n > 0) {
            (true, true) => InsertRows,
            (true, false) => DeleteRows,
            (false, true) => InsertColumns,
            (false, false) => DeleteColumns,
        })?;
        if h.protected && n < 0 {
            // Deleting may not take locked cells with something in them.
            let r = if rows { Range { f0: en, c0: 0, f1: en + k - 1, c1: MAX_COLS - 1 } } else { Range { f0: 0, c0: en, f1: MAX_ROWS - 1, c1: en + k - 1 } };
            if h.in_range(r).any(|(f, c)| (c.kind != crate::Kind::Blank || c.formula) && !l.is_open_as(&h, f, c.col as u32, c.style)) {
                return Err("La hoja está protegida: hay celdas bloqueadas en lo que se eliminaría".into());
            }
        }
        let (in_use, max) = if rows { (h.used.0, MAX_ROWS) } else { (h.used.1, MAX_COLS) };
        if n > 0 && in_use.max(en) as u64 + k as u64 > max as u64 {
            return Err("No cabe en la hoja".into());
        }
        let op = Op::Shift { axis, en, n };
        let end = en + if n < 0 { k } else { 0 };
        let side = |r: &Range| if rows { (r.f0, r.f1) } else { (r.c0, r.c1) };
        let another = |what: &str| Err(format!("{what}: esta operación no se puede hacer aquí"));
        if h.pivots.iter().any(|r| side(r).1 >= en) {
            return another("Movería una tabla dinámica");
        }
        // Splits the range: it starts before and ends after.
        let short = |r: &Range| {
            let (a, b) = side(r);
            if n > 0 { en > a && en <= b } else { a < end && b >= en }
        };
        if h.arrays.wide().any(|a| !a.is_dynamic() && short(&a.range)) {
            return another("Cortaría una fórmula matricial");
        }
        let gone = |c: u32| !rows && n < 0 && (en..end).contains(&c);
        // What the filter of the sheet asks of a column goes with it, and the rows that only it hid are seen.
        let freed = h.filter.as_ref().filter(|g| (g.range.c0..=g.range.c1).any(|c| gone(c) && g.uses(c)));
        if freed.is_some_and(|g| g.criteria.iter().any(|(c, k)| !gone(*c) && *k == crate::filter::Criterion::Other)) {
            return Err(crate::filter::SPECIAL.into());
        }
        for t in h.tables.iter().filter(|_| rows && n < 0) {
            let r = &t.range;
            let data = (r.f0 + t.header as u32, r.f1.saturating_sub(t.totals as u32));
            if t.header && (en..end).contains(&r.f0) || t.totals && (en..end).contains(&r.f1) || en <= data.0 && end > data.1 && short(r) {
                return another("Rompería una tabla");
            }
        }
        if self.has_fixed(i, !rows) {
            return another("La hoja tiene controles u objetos incrustados");
        }
        self.can_come_back(l, i, &op)?;
        let focus = if rows { Range { f0: en, c0: 0, f1: en + k - 1, c1: MAX_COLS - 1 } } else { Range { f0: 0, c0: en, f1: MAX_ROWS - 1, c1: en + k - 1 } };
        self.whole(l, (i, focus), |s, l| {
            // What changes its result: whoever used what was removed and whoever looks at positions.
            let mut what: BTreeSet<Pos> = BTreeSet::new();
            // Before the arrays that are cut are folded.
            let mut g = (n < 0 || h.arrays.wide().next().is_some()).then(|| s.take_graph(l));
            let mut start: Vec<Pos> = s.fold_arrays(l, i, &short);
            what.extend(start.iter().copied());
            for p in looks_at_places(l, i, &op) {
                start.push(p);
                what.insert(p);
            }
            let mut start: Vec<_> = start.into_iter().map(|p| (p.0, Range::single(p.1, p.2))).collect();
            start.extend((n < 0).then_some((i, focus)));
            if !start.is_empty() {
                what.extend(g.get_or_insert_with(|| s.take_graph(l)).reach(l, &start, true));
            }
            let run = |s: &mut Editor, l: &mut Workbook| {
                s.track_op(l, i, &op)?;
                s.perform(l, i, &op)
            };
            if !rows && h.tables.iter().any(|t| crate::tables_edit::cuts(t.range, en, n)) {
                s.cutting_tables(l, i, en, n, run)?;
                s.tidy_slicers(l)?;
            } else {
                run(s, l)?;
            }
            let what: Vec<Pos> = what
                .into_iter()
                .filter_map(|(j, f, c)| if j == i { move_range(Range::single(f, c), &op).map(|r| (j, r.f0, r.c0)) } else { Some((j, f, c)) })
                .filter(|p| l.sheets[p.0].cell(p.1, p.2).is_some_and(|c| c.formula))
                .collect();
            s.recompute(l, &what, &mut vec![]);
            s.show_new_titles(l, i, &h, &op);
            if freed.is_some() {
                s.show_freed(l, i);
            }
            // A list without columns does not hide anything.
            for r in h.filter.iter().filter(|g| g.active()).map(|g| g.range).chain(h.advanced).filter(|r| gone(r.c0) && gone(r.c1)) {
                s.k[i].filter = true;
                s.shown_or_hidden(l, i, (r.f0 + 1, r.f1.min(h.used.0)), &|_| true);
            }
            // Among those of a group, they are of it: folded without them, they would be left out.
            let of = h.outline.axis(rows);
            let level = if n > 0 && en > 0 { of.level(en - 1).min(of.level(en)) } else { 0 };
            if level > 0 {
                std::sync::Arc::make_mut(&mut l.sheets[i]).outline.axis_mut(rows).0.change(en, en + k - 1, level as i8);
                s.mark(i, rows, en, en + k - 1);
            }
            if rows && n > 0 {
                s.see_inserted(l, i, en, k);
            }
            // Without its titles the list of a filter begins in another row.
            if rows && n < 0 && h.has_filtered(0, MAX_ROWS - 1) {
                s.count_shown(l);
            }
            Ok(())
        })
    }
    /// The rows that the filter of the sheet hid and that what is left of it lets through.
    fn show_freed(&mut self, l: &mut Workbook, i: usize) {
        let Some(g) = l.sheets[i].filter.clone() else { return };
        // Without anything else to ask, the part no longer says that there are filtered rows.
        self.k[i].filter |= !g.active();
        let (a, b, show) = l.shown_rows(i, Some(&g), g.range);
        let seen: Vec<bool> = (a..=b).map(|f| l.sheets[i].height.size(f) != 0.).collect();
        self.shown_or_hidden(l, i, (a, b), &|f| show[(f - a) as usize] || seen[(f - a) as usize]);
    }
    /// The first row that is left of a filtered list takes the place of the titles that `op` deleted
    /// from `before`. It has the buttons, and nobody would show it again if it stayed hidden.
    fn show_new_titles(&mut self, l: &mut Workbook, i: usize, before: &crate::Sheet, op: &Op) {
        for r in before.filtering() {
            if move_range(Range { f1: r.f0, ..r }, op).is_some() {
                continue;
            }
            if let Some(f) = move_range(r, op).map(|r| r.f0).filter(|f| l.sheets[i].height.size(*f) == 0.) {
                self.shown_or_hidden(l, i, (f, f), &|_| true);
            }
        }
    }
    /// Inserts one row before each row of `pos` (sorted) in a single pass over the book:
    /// the same result as one insertion per position, from the bottom up. For callers that
    /// already keep their own undo step.
    pub(crate) fn insert_rows_at(&mut self, l: &mut Workbook, i: usize, pos: Vec<u32>) -> R<()> {
        if self.is_csv() {
            return Err("En un CSV todavía no se pueden insertar ni quitar filas: guárdalo como Excel".into());
        }
        let (Some(&first_line), k) = (pos.first(), pos.len() as u64) else { return Ok(()) };
        let h = l.sheets[i].clone();
        crate::protection::allowed(&h, crate::protection::Permission::InsertRows)?;
        if k > 100_000 || h.used.0.max(first_line) as u64 + k > MAX_ROWS as u64 {
            return Err("No cabe en la hoja".into());
        }
        let another = |what: &str| Err(format!("{what}: esta operación no se puede hacer aquí"));
        if h.pivots.iter().any(|r| r.f1 >= first_line) {
            return another("Movería una tabla dinámica");
        }
        let cut = |r: &Range| pos.iter().any(|p| *p > r.f0 && *p <= r.f1);
        if h.arrays.wide().any(|a| !a.is_dynamic() && cut(&a.range)) {
            return another("Cortaría una fórmula matricial");
        }
        if self.has_fixed(i, false) {
            return another("La hoja tiene controles u objetos incrustados");
        }
        let folded = self.fold_arrays(l, i, &cut);
        let new: Vec<u32> = if h.rest_is_hidden() { pos.iter().zip(0..).map(|(p, n)| p + n).collect() } else { vec![] };
        let op = Op::Rows(pos);
        // Formulas that look at positions get a new result, and so does whatever uses them.
        let mut start: Vec<Pos> = folded;
        start.extend(looks_at_places(l, i, &op));
        let mut what: BTreeSet<Pos> = start.iter().copied().collect();
        if !start.is_empty() {
            let g = self.take_graph(l);
            what.extend(g.affected(l, &start));
        }
        let linked = self.linked_to_tables(l, i)?;
        self.track_op(l, i, &op)?;
        self.perform(l, i, &op)?;
        self.unrecorded(|s| s.follow_tables(l, i, linked))?;
        new.into_iter().for_each(|f| self.see_inserted(l, i, f, 1));
        let what: Vec<Pos> = what
            .into_iter()
            .filter_map(|(j, f, c)| if j == i { move_range(Range::single(f, c), &op).map(|r| (j, r.f0, r.c0)) } else { Some((j, f, c)) })
            .filter(|p| l.sheets[p.0].cell(p.1, p.2).is_some_and(|c| c.formula))
            .collect();
        self.recompute(l, &what, &mut vec![]);
        Ok(())
    }
    /// The first of those names that a new sheet can have. The names there are are read once: a group
    /// of a thousand charts brings as many sheets.
    pub(crate) fn free_name_of(&self, l: &Workbook, mut names: impl Iterator<Item = String>) -> Option<String> {
        let taken: std::collections::HashSet<String> = l.sheets.iter().map(|h| h.name.to_lowercase()).collect();
        names.find(|n| !taken.contains(&n.to_lowercase()) && self.is_valid_name(l, None, n).is_ok())
    }
    pub(crate) fn is_valid_name(&self, l: &Workbook, i: Option<usize>, n: &str) -> R<()> {
        if n.trim().is_empty() || n.chars().count() > 31 {
            return Err("El nombre de la hoja debe tener entre 1 y 31 caracteres".into());
        }
        if n.contains(['[', ']', ':', '*', '?', '/', '\\']) || n.starts_with('\'') || n.ends_with('\'') || n.chars().any(|c| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}')) {
            return Err("El nombre de la hoja no puede llevar [ ] : * ? / \\ ni apóstrofos en los extremos".into());
        }
        if l.sheets.iter().enumerate().any(|(j, h)| Some(j) != i && h.name.to_lowercase() == n.to_lowercase()) {
            return Err("Ya hay una hoja con ese nombre".into());
        }
        Ok(())
    }
    pub fn rename(&mut self, l: &mut Workbook, i: usize, n: &str) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV solo tiene una hoja, sin nombre propio".into());
        }
        if l.sheets[i].name == n {
            return Ok(());
        }
        self.structure_unlocked(l)?;
        self.is_valid_name(l, Some(i), n)?;
        // Those that already looked for a sheet with that name find it; and a name that INDIRECT makes up may be this one or the old one.
        let waiting = waiting_for(l, n);
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.operate(l, i, &Op::Rename(n.into()))?;
            s.sheet_xml(|v, _| {
                if let Some(e) = v.get_mut(i) {
                    e.set_attr("name", n);
                }
            })?;
            s.reread(l)?;
            s.compute_waiting(l, waiting);
            Ok(())
        })
    }
    fn compute_waiting(&mut self, l: &mut Workbook, waiting: Vec<Pos>) {
        if waiting.is_empty() {
            return;
        }
        self.forget_graph();
        let g = self.take_graph(l);
        let mut what = g.affected(l, &waiting);
        what.extend(waiting);
        what.light_sort();
        what.dedup();
        self.recompute(l, &what, &mut vec![]);
    }
    /// Changes the workbook's list of sheets.
    pub(crate) fn sheet_xml(&mut self, f: impl FnOnce(&mut Vec<Elem>, &mut Tree)) -> R<()> {
        let p = self.workbook_part.clone();
        let rels = self.package.relationships(&p);
        edit(&mut self.package, &p, |a| {
            let Some(s) = a.root.child("sheets").cloned() else { return Err(Error::Corrupt("el libro no tiene hojas".into())) };
            // In a broken file, there may be something else among them, and they are counted without it:
            // a sheet is what was read as one.
            let read = |e: &Elem| e.attributes().iter().any(|(n, v)| n.ends_with(":id") && rels.contains_key(v));
            let (mut v, others): (Vec<Elem>, Vec<Elem>) = s.elems().cloned().partition(read);
            f(&mut v, a);
            if let Some(s) = a.root.child_mut("sheets") {
                s.children = v.into_iter().chain(others).map(Child::E).collect();
            }
            Ok(())
        })
        .map_err(err)
    }
    /// New sheet after the given one. Returns its position.
    pub fn add_sheet(&mut self, l: &mut Workbook, following: usize) -> R<usize> {
        self.add_named_sheet(l, following, None)
    }
    /// With that name, if it is free: giving it later means looking for the old one in every part.
    pub(crate) fn add_named_sheet(&mut self, l: &mut Workbook, following: usize, name: Option<String>) -> R<usize> {
        if self.is_csv() {
            return Err("Un CSV solo tiene una hoja: guárdalo como Excel para añadir más".into());
        }
        self.structure_unlocked(l)?;
        let base = crate::labels::label("Hoja");
        let own = name.filter(|n| self.is_valid_name(l, None, n).is_ok());
        let name = own.or_else(|| self.free_name_of(l, (1..).map(|i| format!("{base}{i}")))).unwrap_or_default();
        // Somebody may have written the formulas first.
        let mut waiting = waiting_for(l, &name);
        waiting.iter_mut().filter(|p| p.0 > following).for_each(|p| p.0 += 1);
        self.whole(l, (following, Range::single(0, 0)), |s, l| {
            s.dump(l)?;
            let part = free_sheet(&s.package);
            let workbook = s.workbook_part.clone();
            let id = add_part(&mut s.package, &workbook, &part, crate::blank::blank_sheet().into_bytes(), "worksheet", "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml").map_err(err)?;
            s.sheet_xml(|v, a| {
                let num = free_sheet_id(v);
                let pre = a.root.prefix().to_string();
                let mut e = a.new(&if pre.is_empty() { "sheet".into() } else { format!("{pre}:sheet") });
                e.set_attr("name", &name);
                e.set_attr("sheetId", &num.to_string());
                // The relationship prefix, whichever one the workbook uses.
                let r = a.root.namespace("http://schemas.openxmlformats.org/officeDocument/2006/relationships");
                match r {
                    Some(r) => e.set_attr(&format!("{r}:id"), &id),
                    None => {
                        e.set_attr("xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships");
                        e.set_attr("r:id", &id);
                    }
                }
                v.insert((following + 1).min(v.len()), e);
            })?;
            s.renumber(following + 1, 1)?;
            if following + 1 < l.sheets.len() {
                s.reread(l)?;
                s.compute_waiting(l, waiting);
                s.recompute_spans(l);
                return Ok(());
            }
            // At the end nothing moves: adding it is enough, without reading the whole workbook again.
            l.sheets.push(Arc::new(crate::Sheet { name: name.clone(), loaded: true, ..Default::default() }));
            s.parts.push(part);
            s.k.push(Changes::default());
            s.compute_waiting(l, waiting);
            s.recompute_spans(l);
            Ok(())
        })?;
        Ok(following + 1)
    }
    /// The sheet names and the active sheet store positions, which change.
    fn renumber(&mut self, en: usize, d: i64) -> R<()> {
        let p = self.workbook_part.clone();
        edit(&mut self.package, &p, |a| {
            let move_to = |e: &mut Elem, k: &str| {
                if let Some(i) = e.attr(k).and_then(|i| i.parse::<u32>().ok()).map(i64::from).filter(|i| *i >= en as i64) {
                    e.set_attr(k, &(i + d).max(0).to_string());
                }
            };
            if let Some(n) = a.root.child_mut("definedNames") {
                if d < 0 {
                    let removed = en.to_string();
                    n.children.retain(|h| !matches!(h, Child::E(e) if e.attr("localSheetId").as_deref() == Some(&removed)));
                }
                n.elems_mut().for_each(|e| move_to(e, "localSheetId"));
            }
            if a.root.child("definedNames").is_some_and(|n| n.elems().next().is_none()) {
                a.root.remove("definedNames");
            }
            if let Some(v) = a.root.child_mut("bookViews") {
                for e in v.elems_mut() {
                    move_to(e, "activeTab");
                    move_to(e, "firstSheet");
                }
            }
            Ok(())
        })
        .map_err(err)
    }
    pub fn remove_sheet(&mut self, l: &mut Workbook, i: usize) -> R<()> {
        self.structure_unlocked(l)?;
        if l.sheets.iter().enumerate().filter(|(j, h)| *j != i && !h.hidden).count() == 0 {
            return Err("El libro necesita al menos una hoja a la vista".into());
        }
        if l.sheets.iter().any(|h| !h.pivots.is_empty()) {
            return Err("El libro tiene tablas dinámicas: esta operación no se puede hacer aquí".into());
        }
        let gone = &Op::Remove { before: l.sheets[..i].iter().map(|h| h.name.clone()).collect(), next: l.sheets.get(i + 1).map(|h| h.name.clone()).unwrap_or_default() };
        self.can_come_back(l, i, gone)?;
        self.whole(l, (i.saturating_sub(1), Range::single(0, 0)), |s, l| {
            s.track_sheet_gone(l, i)?;
            let name = l.sheets[i].name.clone();
            // Formulas that used the sheet: they will give #¡REF!.
            let tables: Names = l.sheets[i].tables.iter().map(|t| t.name.to_lowercase()).collect();
            let lost = |t: &str| fix(t, false, &name, gone).is_some() || uses(t, &tables);
            let names = names_that(l, &lost);
            let lost = &|t: &str| lost(t) || uses(t, &names);
            let what: Vec<Pos> = l.sheets.iter().enumerate().filter(|x| x.0 != i).flat_map(|(j, h)| h.formulas.iter().filter(move |x| h.formula(x.0, x.1 as u32).is_some_and(|t| lost(&t))).map(move |x| (j, x.0, x.1 as u32))).collect();
            let g = crate::recalc::Graph::new(l);
            let mut every: BTreeSet<Pos> = g.affected(l, &what).into_iter().collect();
            every.extend(what);
            s.lose_tables(l, i)?;
            s.operate(l, i, gone)?;
            let (part, workbook) = (s.parts[i].clone(), s.workbook_part.clone());
            // Its slicers go with it.
            let caches: Vec<(String, String)> = l.sheets[i].objects.iter().filter_map(|o| if let crate::Content::Slicer(s) = &o.content { Some((s.cache.clone(), s.cache_part.clone())) } else { None }).collect();
            for r in s.package.relationships(&part).into_values().filter(|r| matches!(r.kind.as_str(), "slicer" | "timeline") && !r.external) {
                remove_part(&mut s.package, &part, &r.target).map_err(err)?;
            }
            // While its relationship is still there.
            s.sheet_xml(|v, _| {
                v.remove(i);
            })?;
            // A broken file may have it for another sheet too.
            if s.parts.iter().filter(|p| p.eq_ignore_ascii_case(&part)).count() == 1 {
                remove_whole(&mut s.package, &workbook, &part).map_err(err)?;
            }
            s.renumber(i, -1)?;
            l.active = l.active.saturating_sub((l.active >= i) as usize);
            // The workbook says now another one, that does not know it.
            s.unselected = true;
            s.drop_caches(l, &caches)?;
            s.reread(l)?;
            // And those of its tables on other sheets.
            s.tidy_slicers(l)?;
            let what: Vec<Pos> = every.into_iter().filter(|p| p.0 != i).map(|p| (p.0 - (p.0 > i) as usize, p.1, p.2)).filter(|p| l.sheets[p.0].cell(p.1, p.2).is_some_and(|c| c.formula)).collect();
            s.recompute(l, &what, &mut vec![]);
            s.recompute_spans(l);
            Ok(())
        })
    }
}

/// Column widths after inserting or removing.
fn move_cols(a: &mut Tree, pre: &str, en: u32, n: i64) {
    let Some(cols) = a.root.child("cols").cloned() else { return };
    let mut v = vec![];
    for c in cols.elems() {
        let p = |k: &str| c.attr(k).and_then(|x| x.parse::<u32>().ok()).and_then(|x| x.checked_sub(1));
        let (Some(x), Some(y)) = (p("min"), p("max")) else { continue };
        let mut put = |x: u32, y: u32| {
            let mut e = c.clone();
            e.set_attr("min", &(x + 1).to_string());
            e.set_attr("max", &(y + 1).min(MAX_COLS).to_string());
            v.push(Child::E(e));
        };
        // New ones take the width of the column on their left.
        if n > 0 && x >= en {
            if (x as i64 + n) < MAX_COLS as i64 {
                put(x + n as u32, (y as i64 + n).min(MAX_COLS as i64 - 1) as u32);
            }
        } else if n > 0 {
            put(x, if y + 1 >= en { (y as i64 + n).min(MAX_COLS as i64 - 1) as u32 } else { y });
        } else if let Some((x, y)) = run(x, y, en, n, u32::MAX) {
            put(x, y);
        }
    }
    if v.is_empty() {
        a.root.remove("cols");
    } else if let Some(c) = a.root.child_mut("cols") {
        c.children = v;
    }
    let _ = pre;
}

#[cfg(test)]
mod tests {
    use super::*;
    fn gone() -> Op {
        Op::Remove { before: vec![], next: String::new() }
    }
    fn row(f: &str, en: u32, n: i64) -> String {
        fix(f, true, "Hoja 1", &Op::Shift { axis: Axis2::Rows, en, n }).unwrap_or_else(|| f.into())
    }
    #[test]
    fn fixes_formulas() {
        assert_eq!(row("A1+A5+$A$5", 2, 1), "A1+A6+$A$6");
        assert_eq!(row("SUM(A1:A10)&\"A5\"", 4, 2), "SUM(A1:A12)&\"A5\"");
        assert_eq!(row("SUM(A1:A10)+A5", 4, -1), "SUM(A1:A9)+#REF!");
        assert_eq!((row("SUM(A3:A5)", 2, -3), row("SUM(A3:A6)", 2, -3), row("SUM(A1:A4)", 2, -3)), ("SUM(#REF!)".into(), "SUM(A3:A3)".into(), "SUM(A1:A2)".into()));
        assert_eq!(row("SUM(A:A)+SUM($2:4)+'Hoja 1'!B9+Otra!B9+LOG10(A9)", 1, 1), "SUM(A:A)+SUM($3:5)+'Hoja 1'!B10+Otra!B9+LOG10(A10)");
        let c = |f: &str, en, n| fix(f, true, "x", &Op::Shift { axis: Axis2::Columns, en, n }).unwrap_or_else(|| f.into());
        assert_eq!((c("SUM(B:$C)+D4", 1, 1), c("SUM(B:C)", 2, -1), c("SUM(1:2)", 0, 1)), ("SUM(C:$D)+E4".into(), "SUM(B:B)".into(), "SUM(1:2)".into()));
        let r = |f: &str, op| fix(f, false, "Hoja 1", &op);
        assert_eq!(r("SUM('Hoja 1'!A1:B2)+A1", Op::Rename("Día".into())).unwrap(), "SUM(Día!A1:B2)+A1");
        assert_eq!(r("'hoja 1'!A1+A1", Op::Rename("a'b".into())).unwrap(), "'a''b'!A1+A1");
        assert_eq!(r("SUM('Hoja 1'!A1:B2)+A1", gone()).unwrap(), "SUM(#REF!)+A1");
        assert_eq!(r("Otra!A1", gone()), None);
        assert_eq!(row("SUM(Otra!$A$5:$A$9,A5:A9)", 1, 1), "SUM(Otra!$A$5:$A$9,A6:A10)");
        assert_eq!(fix("A1+SUM(A1:A2)+SUM(A1:A3)", true, "x", &Op::Move { de: Range { f0: 0, c0: 0, f1: 1, c1: 0 }, df: 5, dc: 1, areas: false }).unwrap(), "B6+SUM(B6:B7)+SUM(A1:A3)");
    }
    #[test]
    fn formulas_that_name_no_row_of_those() {
        for (en, n) in [(0, 1), (4, 1), (4, -3), (9, -1), (10, 5), (99, 2)] {
            let op = Op::Shift { axis: Axis2::Rows, en, n };
            for f in ["1+2", "A4", "A5", "A1:B10", "A$10*3", "SUM(A:B)", "SUM(3:9)", "x_9+T[a]", "'Hoja 1'!A9+Otra!A99", "\"100\"&A2", "A1:INDEX(A:A,4)", "A99999999999", "Hoja1:Hoja3!A2"] {
                assert!(!names_none(f, &op) || fix(f, true, "Hoja 1", &op).is_none_or(|t| t == f), "{f} {en} {n}");
            }
            assert!(names_none("A1*SUM(B:B)", &op) == (en > 0) && !names_none("A200", &op));
        }
        assert!(!names_none("A1", &Op::Shift { axis: Axis2::Columns, en: 5, n: 1 }));
    }
    #[test]
    fn rows_at_once_like_one_by_one() {
        // One pass must give what one insertion per position gives, from the bottom up.
        let pos = vec![1, 3, 3, 7, 12];
        for f in ["A1+A2+$B$4+C8:D13", "SUM(A2:A12)+SUM($A$4:A7)+A13", "SUM(A:A)+SUM(2:9)+Otra!A5", "'Hoja 1'!A12*A3"] {
            let mut one = f.to_string();
            for &p in pos.iter().rev() {
                one = row(&one, p, 1);
            }
            let together = fix(f, true, "Hoja 1", &Op::Rows(pos.clone())).unwrap_or_else(|| f.into());
            assert_eq!(together, one, "{f}");
        }
        // The same when they go.
        let gone = vec![1, 3, 4, 7, 12];
        for f in ["A1+A2+$B$4+C8:D13", "SUM(A2:A12)+SUM($A$4:A7)+A14", "SUM(A:A)+SUM(2:9)+Otra!A5", "'Hoja 1'!A11*SUM(A4:A5)", "SUM(A1:A3)+SUM(A6:A13)"] {
            let one = gone.iter().rev().fold(f.to_string(), |t, p| row(&t, *p, -1));
            assert_eq!(fix(f, true, "Hoja 1", &Op::Gone(gone.clone())).unwrap_or_else(|| f.into()), one, "{f}");
        }
        assert_eq!(after_rows(&pos, 0), 0);
        assert_eq!((after_rows(&pos, 2), after_rows(&pos, 3)), (3, 6));
    }
    /// Rows with everything they may have: without a number, blank, shared formulas and data tables.
    fn rows_of(n: u32) -> String {
        (1..=n)
            .map(|i| match i % 6 {
                0 => format!("<row r=\"{i}\" spans=\"1:3\" ht='20' customHeight=\"1\"/>"),
                1 => format!("<row r=\"{i}\"><c r=\"A{i}\" s=\"1\"><v>{i}</v></c><c r=\"AB{i}\"><f>SUM(A{i}:A{})</f><v>1</v></c></row>", i + 2),
                2 => format!("<row r=\"{i}\"><c r=\"B{i}\"><f t=\"shared\" ref=\"B{i}:B{}\" si=\"{i}\">A{i}&amp;\"x\"</f><v>2</v></c><c r=\"C{i}\" s=\"1\"/></row>", i + 1),
                3 => format!("<row r=\"{i}\" x=\"a > b\"><c r=\"B{i}\"><f t=\"shared\" si=\"{}\"/><v>3</v></c></row>", i - 1),
                4 => "<row><c t=\"inlineStr\"><is><t>f &lt; g</t></is></c><c><v>4</v></c></row>".to_string(),
                _ => format!("<row r=\"{i}\">\n<c r=\"A{i}\"><f t=\"array\" ref=\"A{i}:B{i}\">C{i}*2</f><v>5</v></c>\n</row>\n"),
            })
            .collect()
    }
    #[test]
    fn rows_are_moved_whole() {
        let s = rows_of(6);
        let l = crate::reader::tests::workbook(&format!("<sheetData>{s}</sheetData>"), &[], "");
        let moved = |axis, en, n| fix_rows(&s, "", &Walk { h: &l.sheets[0], ops: &[Op::Shift { axis, en, n }], fixing: Some(("Uno", true, &Op::Shift { axis, en, n })) }).unwrap();
        let down = moved(Axis2::Rows, 2, 1);
        assert!(down.starts_with("<row r=\"1\"><c r=\"A1\" s=\"1\"><v>1</v></c><c r=\"AB1\"><f>SUM(A1:A4)</f><v>1</v></c></row><row r=\"2\">"), "{down}");
        for x in ["<row x=\"a > b\" r=\"4\"><c r=\"B4\"><f>A4&amp;&quot;x&quot;</f><v>3</v></c></row>", "<row r=\"5\"><c r=\"A5\" t=\"inlineStr\"><is><t>f &lt; g</t></is></c><c r=\"B5\"><v>4</v></c></row>", "ref=\"A6:B6\">C6*2</f>", "<row ht=\"20\" customHeight=\"1\" r=\"7\"></row>"] {
            assert!(down.contains(x), "{x}\n{down}");
        }
        let gone = moved(Axis2::Rows, 1, -2);
        assert!(!gone.contains("A2&amp;") && gone.matches("<row").count() == 4 && gone.contains("<row r=\"2\"><c r=\"A2\" t=\"inlineStr\">"), "{gone}");
        let right = moved(Axis2::Columns, 1, 1);
        assert!(right.contains("r=\"AC1\"") && right.contains("<c r=\"D2\" s=\"1\"/>") && right.contains("<c r=\"C2\"><f>A2&amp;&quot;x&quot;</f>"), "{right}");
    }
    #[test]
    fn a_big_sheet_is_moved_the_same_in_parts() {
        let s = rows_of(18_000);
        assert!(s.len() > 1 << 20 && share_out(&s, "", 4).is_some_and(|v| v.len() == 4));
        let l = crate::reader::tests::workbook(&format!("<sheetData>{s}</sheetData>"), &[], "");
        for (axis, en, n) in [(Axis2::Rows, 3, 2), (Axis2::Rows, 5000, -9000), (Axis2::Columns, 1, 1), (Axis2::Columns, 0, -1)] {
            let op = Op::Shift { axis, en, n };
            let w = Walk { h: &l.sheets[0], ops: std::slice::from_ref(&op), fixing: Some(("Uno", true, &op)) };
            let one = fix_some_rows(&s, "", &w).unwrap();
            assert!(fix_rows(&s, "", &w).unwrap() == one, "{en} {n}");
        }
    }
}
