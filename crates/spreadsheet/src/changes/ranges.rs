//! The tables and the filtered lists that change size: which of their lines a deletion took, to be
//! theirs again when they come back, and which ones they got from what was typed next to them, to be
//! given back when that is rejected.
use ooxml::light_sort::LightSort as _;
use super::back::named;
use super::follow::Cut;
use super::part::to_spans;
use super::*;
use crate::areas::intersect;
use crate::edit::{Editor, R};
use crate::labels::label;
use crate::tables::{self, Total};
use crate::Table;
use std::fmt::Write;

/// Of the table with that number, or of the filter of the sheet if it is 0. Rows and columns.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Area {
    pub sheet: Line,
    pub table: u32,
    /// Those that a deletion took. Those that are there again and not next to the others wait for what is between them to go.
    pub gone: [Vec<Span>; 2],
    /// Those that it did not have.
    pub new: [Vec<Span>; 2],
    /// The new columns with a title that has been rejected, and is there only while they are.
    pub bare: Vec<Span>,
}
const BOTH: [Axis; 2] = [Axis::Rows, Axis::Columns];
type Item = (u32, u32, Option<Content>, Option<u16>);

impl Area {
    fn new(sheet: Line, table: u32) -> Area {
        Area { sheet, table, gone: Default::default(), new: Default::default(), bare: vec![] }
    }
    fn all(&self) -> impl Iterator<Item = &Vec<Span>> {
        self.gone.iter().chain(&self.new).chain([&self.bare])
    }
    pub(super) fn is_empty(&self) -> bool {
        self.all().all(|v| v.is_empty())
    }
    pub(super) fn pieces(&self) -> usize {
        1 + self.all().map(|v| v.len()).sum::<usize>()
    }
    /// `false` if there is nothing left of it.
    pub(super) fn follow(&mut self, cut: &Cut, place: &dyn Fn(Line) -> Option<u32>) -> bool {
        // With its sheet go the table and the filter: they do not come back with it.
        if !cut.point(Axis::Sheets, self.sheet, &mut self.sheet) || self.sheet.gone != 0 {
            return false;
        }
        cut.spans(Axis::Columns, self.sheet, &mut self.bare);
        for (k, axis) in BOTH.into_iter().enumerate() {
            cut.spans(axis, self.sheet, &mut self.gone[k]);
            cut.spans(axis, self.sheet, &mut self.new[k]);
            // Those that come between the ones it had and the new ones, or among these, are as new.
            let arrived = if self.new[k].is_empty() { vec![] } else { cut.arrived(axis, self.sheet) };
            if !arrived.is_empty() {
                let new = Lines::of(&self.new[k]);
                let (Some(first), Some(last)) = (new.0.first(), new.0.last()) else { continue };
                // Several may have come together right before the first one, with its own ones too.
                let own = Lines::of(&self.gone[k]);
                let waiting = self.gone[k].iter().filter(|s| s.line.gone != 0).filter_map(|s| place(s.line)).filter(|n| *n <= first.0);
                let after = own.0.iter().filter(|x| x.0 < first.0).map(|x| x.0 + x.1).chain(waiting).max().unwrap_or(0);
                let first = arrived.iter().rev().fold(first.0, |x, (a, n)| if a + n == x { *a } else { x }).max(after);
                let arrived: Vec<(u32, u32)> = arrived.into_iter().filter(|x| x.0 + x.1 > first && x.0 < last.0).map(|(a, n)| (a.max(first), a + n - a.max(first))).collect();
                let between = new.out_of(&own.out_of(&arrived));
                let between: Vec<Span> = between.into_iter().map(|(a, n)| Span { line: Line::at(a), n }).collect();
                if k == 1 {
                    // The table gave them a title, that nobody typed.
                    self.bare.extend(between.iter().copied());
                }
                self.new[k].extend(between);
            }
        }
        true
    }
    /// Without what `forgotten` says. `false` if there is nothing left of it.
    pub(super) fn forget(&mut self, forgotten: &dyn Fn(Line) -> bool) -> bool {
        self.gone.iter_mut().chain(&mut self.new).chain([&mut self.bare]).for_each(|v| v.retain(|s| !forgotten(s.line)));
        !forgotten(self.sheet) && !self.is_empty()
    }
}
/// The range of the table or of the filter.
fn range(l: &Workbook, i: usize, table: u32) -> Option<Range> {
    let h = l.sheets.get(i)?;
    if table == 0 { h.filter.as_ref().map(|g| g.range) } else { h.tables.iter().find(|t| t.id == table).map(|t| t.range) }
}
fn of(r: Range, axis: usize) -> (u32, u32) {
    if axis == 0 { (r.f0, r.f1) } else { (r.c0, r.c1) }
}
fn has(v: &[Span], n: u32) -> bool {
    v.iter().any(|s| s.line.gone == 0 && s.line.n <= n && n - s.line.n < s.n)
}

/// The lines there are now, to look for many of them.
struct Lines(Vec<(u32, u32)>);
impl Lines {
    fn of(v: &[Span]) -> Lines {
        let mut v: Vec<(u32, u32)> = v.iter().filter(|s| s.line.gone == 0).map(|s| (s.line.n, s.n)).collect();
        v.light_sort();
        Lines(v)
    }
    fn has(&self, n: u32) -> bool {
        self.0.partition_point(|x| x.0 <= n).checked_sub(1).is_some_and(|k| n - self.0[k].0 < self.0[k].1)
    }
    /// What is left of `v` without them.
    fn out_of(&self, v: &[(u32, u32)]) -> Vec<(u32, u32)> {
        let mut o = vec![];
        for (a, n) in v {
            let (mut a, end) = (*a, a + n);
            for (p, n) in self.0[self.0.partition_point(|x| x.0 + x.1 <= a)..].iter().take_while(|x| x.0 < end) {
                o.extend((*p > a).then(|| (a, p - a)));
                a = a.max(p + n);
            }
            o.extend((end > a).then(|| (a, end - a)));
        }
        o
    }
}
/// The lines there are now from one to another go out.
fn without(v: &mut Vec<Span>, (a, b): (u32, u32)) {
    let all = std::mem::take(v);
    for s in all {
        let (x, y) = (s.line.n, s.line.n + s.n);
        if s.line.gone != 0 || y <= a || x > b {
            v.push(s);
            continue;
        }
        let part = |x: u32, y: u32| (y > x).then(|| Span { line: Line::at(x), n: y - x });
        v.extend(part(x, a).into_iter().chain(part(b + 1, y)));
    }
}

/// The lines of each table of sheet `i`, and of its filter, that a deletion is going to take, as
/// they will be then.
pub(super) fn taken(l: &Workbook, i: usize, cut: &Cut) -> Vec<(u32, Vec<Span>)> {
    let h = &l.sheets[i];
    let all = h.tables.iter().filter(|t| t.id != 0).map(|t| (t.id, t.range)).chain(h.filter.as_ref().map(|g| (0, g.range)));
    let lines = |r: Range| {
        let (a, b) = of(r, (cut.at.axis == Axis::Columns) as usize);
        let mut v = vec![Span { line: Line::at(a), n: b - a + 1 }];
        cut.spans(cut.at.axis, cut.at.sheet, &mut v);
        v.retain(|s| s.line.gone != 0);
        v
    };
    all.map(|(id, r)| (id, lines(r))).filter(|x| !x.1.is_empty()).collect()
}

impl Track {
    fn area(&mut self, i: usize, table: u32) -> &mut Area {
        let v = Arc::make_mut(&mut self.areas);
        let k = v.iter().position(|a| a.sheet == Line::at(i as u32) && a.table == table).unwrap_or_else(|| {
            v.push(Area::new(Line::at(i as u32), table));
            v.len() - 1
        });
        &mut v[k]
    }
    /// How many things are looked at to put one back: each table that grew looks for what was typed in it.
    pub(super) fn gone_over(&self) -> usize {
        let grown = self.areas.iter().filter(|a| a.new.iter().any(|v| !v.is_empty())).count();
        self.items() + self.list.len().saturating_mul(grown) / 25
    }
    /// After the deletion that took them: see [`taken`].
    pub(super) fn areas_lost(&mut self, i: usize, axis: Axis, lines: Vec<(u32, Vec<Span>)>) {
        for (id, v) in lines {
            self.area(i, id).gone[(axis == Axis::Columns) as usize].extend(v);
        }
    }
    /// A table or a filter has now `now` because of what was typed.
    fn area_grown(&mut self, i: usize, table: u32, was: Range, now: Range) {
        for k in 0..2 {
            let (a, b) = (of(was, k).1, of(now, k).1);
            if b > a {
                let v = &mut self.area(i, table).new[k];
                match v.last_mut().filter(|s| s.line.gone == 0 && s.line.n + s.n == a + 1) {
                    Some(s) => s.n += b - a,
                    None => v.push(Span { line: Line::at(a + 1), n: b - a }),
                }
            }
        }
        self.weigh();
        self.touched();
    }
    /// Somebody gave it another range, or it is no longer there.
    fn forget_area(&mut self, i: usize, table: u32) {
        if !self.areas.is_empty() {
            Arc::make_mut(&mut self.areas).retain(|a| a.sheet != Line::at(i as u32) || a.table != table);
            self.weigh();
        }
    }
    /// Before those changes are accepted: the lines that they gave to a table are for good.
    pub(super) fn settle_areas(&mut self, l: &Workbook, ids: &std::collections::BTreeSet<u32>) {
        if self.areas.iter().all(|a| a.new.iter().all(|v| v.is_empty())) {
            return;
        }
        let cells: Vec<(usize, u32, u32)> = self.list.iter().filter(|c| ids.contains(&c.id)).filter_map(|c| if let What::Cell { at, .. } = &c.what { at.now() } else { None }).collect();
        for a in Arc::make_mut(&mut self.areas).iter_mut().filter(|a| !a.new.iter().all(|v| v.is_empty())) {
            let i = a.sheet.n as usize;
            let Some(r) = range(l, i, a.table) else { continue };
            for (k, v) in a.new.iter_mut().enumerate() {
                let new = Lines::of(v);
                // And those before it.
                let last = cells.iter().filter(|x| x.0 == i && r.contains(x.1, x.2)).map(|x| if k == 0 { x.1 } else { x.2 }).filter(|n| new.has(*n)).max();
                if let Some(n) = last {
                    without(v, (0, n));
                }
            }
        }
    }
    /// For an attribute, that whoever does not know it ignores.
    pub(super) fn write_areas(&self, l: &Workbook) -> String {
        let mut o = String::new();
        for a in self.areas.iter() {
            let name = if a.table == 0 { "" } else {
                let h = l.sheets.get(a.sheet.n as usize).filter(|_| a.sheet.gone == 0);
                match h.and_then(|h| h.tables.iter().find(|t| t.id == a.table)) {
                    Some(t) if !t.name.is_empty() && !t.name.contains(|c: char| "|/".contains(c) || c.is_whitespace() || c.is_control()) => &t.name,
                    _ => continue,
                }
            };
            let _ = write!(o, "{}{}|{name}", if o.is_empty() { "" } else { "/" }, a.sheet);
            a.all().for_each(|v| {
                let _ = write!(o, "|{}", super::part::spans(v));
            });
        }
        o
    }
    /// Those of what is no longer in the workbook are left out.
    pub(super) fn read_areas(s: &str, l: &Workbook, room: &mut usize) -> Option<Vec<Area>> {
        let mut o: Vec<Area> = vec![];
        let mut seen = std::collections::HashSet::new();
        for x in s.split('/').filter(|x| !x.is_empty()) {
            *room = room.checked_sub(1)?;
            let v: Vec<&str> = x.splitn(8, '|').collect();
            let &[sheet, name, a, b, c, d, e] = &v[..] else { return None };
            let sheet = super::part::to_line(sheet)?;
            let mut spans = |s| to_spans(s, room);
            let (gone, new, bare) = ([spans(a)?, spans(b)?], [spans(c)?, spans(d)?], spans(e)?);
            let Some(h) = l.sheets.get(sheet.n as usize).filter(|_| sheet.gone == 0) else { return None };
            let table = if name.is_empty() { h.filter.as_ref().map(|_| 0) } else { h.tables.iter().find(|t| t.name == name && t.id != 0).map(|t| t.id) };
            if let Some(table) = table.filter(|t| seen.insert((sheet, *t))) {
                o.push(Area { sheet, table, gone, new, bare });
            }
        }
        Some(o)
    }
}

/// More cells for those of sheet `i`, that stay in order; those that there are already say more.
fn put_first(items: &mut Vec<(usize, Vec<Item>)>, i: usize, more: Vec<Item>) {
    if more.is_empty() {
        return;
    }
    let k = items.iter().position(|x| x.0 == i).unwrap_or_else(|| {
        items.push((i, vec![]));
        items.len() - 1
    });
    let v = &mut items[k].1;
    v.splice(0..0, more);
    v.light_sort_by_key(|x| (x.0, x.1));
    // The last one of each.
    v.reverse();
    v.dedup_by_key(|x| (x.0, x.1));
    v.reverse();
}

impl Editor {
    /// The tables of sheet `i` had `old` before typing next to them. After the step is noted.
    pub(crate) fn tables_grown(&mut self, l: &mut Workbook, i: usize, old: &[(u32, Range)]) {
        if !self.tracks(l) {
            return;
        }
        let grown: Vec<(u32, Range, Range)> = old.iter().filter_map(|(id, r)| Some((*id, *r, range(l, i, *id)?))).filter(|x| x.1 != x.2).collect();
        let Some(t) = l.changes.as_mut().filter(|_| !grown.is_empty()).map(Arc::make_mut) else { return };
        self.areas_before(&t.areas);
        for (id, was, now) in grown {
            t.area_grown(i, id, was, now);
        }
    }
    /// Before lines that had been inserted go: not if they are all that is left of a table or a
    /// filter with others that may still come back.
    pub(super) fn something_left(&self, l: &Workbook, i: usize, axis: Axis, gone: &dyn Fn(u32) -> bool) -> R<()> {
        let k = (axis == Axis::Columns) as usize;
        let waits = |a: &&Area| a.sheet == Line::at(i as u32) && !a.gone[k].is_empty();
        let lost = l.changes.iter().flat_map(|t| t.areas.iter()).filter(waits).filter_map(|a| range(l, i, a.table)).any(|r| (of(r, k).0..=of(r, k).1).all(gone));
        if lost { Err("Rompería una tabla: esta operación no se puede hacer aquí".into()) } else { Ok(()) }
    }
    /// The filter of sheet `i` goes on until the last row that there is now.
    pub(crate) fn filter_grown(&mut self, l: &mut Workbook, i: usize, was: Range, now: Range) {
        if was != now && self.tracks(l) {
            if let Some(t) = l.changes.as_mut().map(Arc::make_mut) {
                t.area_grown(i, 0, was, now);
            }
        }
    }
    pub(crate) fn forget_area(&mut self, l: &mut Workbook, i: usize, table: u32) {
        if let Some(t) = l.changes.as_mut().filter(|t| !t.areas.is_empty()).map(Arc::make_mut) {
            t.forget_area(i, table);
        }
    }
    /// The lines that are there again go back to the tables and the filters that had them, and
    /// those that they got from what is no longer there go. `items`: what the cells of each sheet are
    /// going to have.
    ///
    /// It says which rows had taken the place of the titles of a filter: see [`Editor::hide_again`].
    pub(super) fn right_areas(&mut self, l: &mut Workbook, items: &mut Vec<(usize, Vec<Item>)>) -> Vec<(usize, u32)> {
        let mut titles = vec![];
        let Some(t) = l.changes.as_mut().filter(|t| !t.areas.is_empty()) else { return titles };
        let areas = t.areas.clone();
        for a in areas.iter().filter(|a| a.sheet.gone == 0) {
            let i = a.sheet.n as usize;
            let Some(was) = range(l, i, a.table) else { continue };
            let mut r = was;
            // Its titles are not taken from it, whatever a file says: nothing goes above them.
            let titles_stay = l.sheets[i].tables.iter().any(|t| a.table != 0 && t.id == a.table && t.header);
            for (k, v) in a.gone.iter().enumerate() {
                if v.iter().all(|s| s.line.gone != 0) {
                    continue;
                }
                // The new ones may be between them.
                let mut back: Vec<(u32, u32)> = v.iter().chain(&a.new[k]).filter(|s| s.line.gone == 0).map(|s| (s.line.n, s.line.n + s.n - 1)).collect();
                back.light_sort();
                let (a, b) = if k == 0 { (&mut r.f0, &mut r.f1) } else { (&mut r.c0, &mut r.c1) };
                // Only from one next to the other.
                *b = back.iter().fold(*b, |b, x| if x.0 <= b + 1 { b.max(x.1) } else { b });
                if k == 1 || !titles_stay {
                    *a = back.iter().rev().fold(*a, |a, x| if x.1 + 1 >= a { a.min(x.0) } else { a });
                }
            }
            // It may have been given to another one since then.
            let h = &l.sheets[i];
            let other = |x: Range| intersect(x, r).is_some() && intersect(x, was).is_none();
            if r != was && (h.tables.iter().any(|t| t.id != a.table && other(t.range)) || h.pivots.iter().any(|p| other(*p))) {
                r = was;
            }
            // Also those that go at once: they do not wait.
            let widest = r;
            r = self.less(l, i, a, r, items);
            let mut bare = vec![];
            if r != was {
                // Only what the table wrote.
                let h = &l.sheets[i];
                let t = h.tables.iter().find(|t| a.table != 0 && t.id == a.table && t.header);
                let bare_ones = Lines::of(&a.bare);
                let wrote = |c: u32| bare_ones.has(c) && t.is_some_and(|t| {
                    // With a number after it if there was another one with that name.
                    let seen = l.visible(h, t.range.f0, c);
                    !seen.is_empty() && t.columns[(c - t.range.c0) as usize].strip_prefix(&*seen).is_some_and(|x| x.bytes().all(|b| b.is_ascii_digit()))
                });
                let gone = (r.c1 + 1..=was.c1).filter(|c| wrote(*c)).map(|c| (r.f0, c, Some(Content::empty()), None)).collect();
                put_first(items, i, gone);
                bare = self.give_range(l, i, a.table, r, items);
                if a.table == 0 && r.f0 < was.f0 {
                    titles.push((i, was.f0));
                }
            }
            // The ones given back are no longer anything of it.
            let left = |v: &mut Vec<Span>, k: usize| {
                let (a, b) = (of(r, k).1, of(widest, k).1);
                if a < b {
                    without(v, (a + 1, b));
                }
            };
            if let Some(t) = l.changes.as_mut().map(Arc::make_mut) {
                let x = t.area(i, a.table);
                left(&mut x.new[0], 0);
                left(&mut x.new[1], 1);
                let (new, known) = (Lines::of(&x.new[1]), Lines::of(&x.bare));
                x.bare.extend(bare.into_iter().filter(|c| new.has(*c) && !known.has(*c)).map(|c| Span { line: Line::at(c), n: 1 }).collect::<Vec<_>>());
                left(&mut x.bare, 1);
                for (v, (a, b)) in x.gone.iter_mut().zip([of(widest, 0), of(widest, 1)]) {
                    v.retain(|s| s.line.gone != 0 || s.line.n < a || s.line.n > b);
                }
                Arc::make_mut(&mut t.areas).retain(|a| !a.is_empty());
                t.weigh();
            }
        }
        titles
    }
    /// The title of a new column of table `id` had nothing, and the column is still there; or it had.
    pub(super) fn bare_title(&mut self, l: &mut Workbook, i: usize, id: u32, c: u32, bare: bool) {
        let Some(t) = l.changes.as_mut().filter(|t| t.areas.iter().any(|a| a.sheet == Line::at(i as u32) && a.table == id && has(&a.new[1], c))).map(Arc::make_mut) else { return };
        let a = t.area(i, id);
        without(&mut a.bare, (c, c));
        if bare {
            a.bare.push(Span { line: Line::at(c), n: 1 });
        }
        t.weigh();
    }
    /// The row that was seen because it had the buttons of a filter is again one of its rows.
    pub(super) fn hide_again(&mut self, l: &mut Workbook, titles: Vec<(usize, u32)>) {
        for (i, f) in titles {
            let Some(g) = l.sheets[i].filter.clone().filter(|g| g.active() && f > g.range.f0) else { continue };
            let (a, b, show) = l.shown_rows(i, Some(&g), g.range);
            if (a..=b).contains(&f) && !show[(f - a) as usize] {
                self.shown_or_hidden(l, i, (f, f), &|_| false);
            }
        }
    }
    /// The range without the last lines that came from typing, once nothing typed there is to be
    /// decided: what is accepted has already made them its own.
    fn less(&self, l: &Workbook, i: usize, a: &Area, mut r: Range, items: &[(usize, Vec<Item>)]) -> Range {
        let new = [Lines::of(&a.new[0]), Lines::of(&a.new[1])];
        if !new[0].has(r.f1) && !new[1].has(r.c1) {
            return r;
        }
        let (mut rows, mut cols) = (std::collections::HashSet::new(), std::collections::HashSet::new());
        for c in l.changes.iter().flat_map(|t| &t.list).filter(|c| c.state == State::Pending) {
            if let What::Cell { at, .. } = &c.what {
                if let Some((_, f, c)) = at.now().filter(|x| x.0 == i && r.contains(x.1, x.2)) {
                    rows.insert(f);
                    cols.insert(c);
                }
            }
        }
        while r.f1 > r.f0 + 1 && new[0].has(r.f1) && !rows.contains(&r.f1) {
            r.f1 -= 1;
        }
        let mut c1 = r.c1;
        while c1 > r.c0 && new[1].has(c1) && !cols.contains(&c1) {
            c1 -= 1;
        }
        // Those that a formula says stay, unless it goes too.
        let t = l.sheets[i].tables.iter().find(|t| a.table != 0 && t.id == a.table);
        let goes = |j: usize, f: u32, c: u32| items.iter().any(|x| x.0 == j && x.1.binary_search_by_key(&(f, c), |x| (x.0, x.1)).is_ok());
        if c1 < r.c1 && !t.is_some_and(|t| named(l, i, t, &|j| t.range.c0 + j as u32 > c1, &goes)) {
            r.c1 = c1;
        }
        r
    }
    /// It says which columns have no title but the one that the table gives them.
    fn give_range(&mut self, l: &mut Workbook, i: usize, table: u32, r: Range, items: &mut Vec<(usize, Vec<Item>)>) -> Vec<u32> {
        if table == 0 {
            let Some(mut g) = l.sheets[i].filter.clone() else { return vec![] };
            let was = std::mem::replace(&mut g.range, r);
            g.move_columns(|c| (c >= r.c0 && c <= r.c1).then_some(c));
            let active = g.active();
            Arc::make_mut(&mut l.sheets[i]).filter = Some(g);
            self.k[i].filter = true;
            // Out of it nothing is hidden.
            if active && was.f1 > r.f1 {
                self.shown_or_hidden(l, i, (r.f1 + 1, was.f1), &|_| true);
            }
            return vec![];
        }
        let Some(k) = l.sheets[i].tables.iter().position(|t| t.id == table) else { return vec![] };
        let mut v = l.sheets[i].tables.clone();
        // One that was already there, waiting, has its title.
        let made = resize(&mut v[k], r, &|c| l.visible(&l.sheets[i], r.f0, c));
        let t = v[k].clone();
        self.swap_tables(l, i, v);
        let mut bare = vec![];
        if t.header && !made.is_empty() {
            // Those whose title is not among what comes back.
            let mut wait: std::collections::BTreeMap<u32, usize> = made.iter().map(|j| (r.c0 + *j as u32, *j)).collect();
            let title = |j: usize| Some(Content { value: Value::Txt(t.columns[j].clone()), ..Content::empty() });
            for x in items.iter_mut().filter(|x| x.0 == i).flat_map(|x| &mut x.1).filter(|x| x.0 == r.f0) {
                let Some(j) = wait.remove(&x.1) else { continue };
                if x.2.as_ref().is_none_or(|x| x.formula.is_none() && matches!(x.value, Value::Empty)) {
                    x.2 = title(j);
                    bare.push(x.1);
                }
            }
            bare.extend(wait.keys().filter(|c| l.visible(&l.sheets[i], r.f0, **c).is_empty()));
            put_first(items, i, wait.into_iter().map(|(c, j)| (r.f0, c, title(j), None)).collect());
        }
        self.recompute_naming(l, &t.name);
        bare
    }
}
/// The table with that range. Which columns are new, with the name that `title` says or one for now.
fn resize(t: &mut Table, r: Range, title: &dyn Fn(u32) -> String) -> Vec<usize> {
    let (was, old) = (t.range, t.clone());
    let mut id = t.free_id();
    (t.columns, t.column_ids, t.totals_row, t.calculated) = (vec![], vec![], vec![], vec![]);
    let mut made = vec![];
    for (j, c) in (r.c0..=r.c1).enumerate() {
        if c >= was.c0 && c <= was.c1 {
            let k = (c - was.c0) as usize;
            t.columns.push(old.columns[k].clone());
            t.column_ids.push(old.column_ids[k]);
            t.totals_row.push(old.totals_row[k].clone());
            t.calculated.push(old.calculated[k].clone());
        } else {
            made.push(j);
            t.columns.push(if t.header { title(c) } else { String::new() });
            t.column_ids.push(id);
            t.totals_row.push(Total::None);
            t.calculated.push(None);
            id = id.saturating_add(1);
        }
    }
    if !made.is_empty() {
        t.columns = tables::column_names(std::mem::take(&mut t.columns), label("Columna"));
    }
    t.range = r;
    if let Some(g) = &mut t.filter {
        g.range = Range { f1: r.f1 - t.totals as u32, ..r };
        g.move_columns(|c| (c >= r.c0 && c <= r.c1).then_some(c));
    }
    made
}
