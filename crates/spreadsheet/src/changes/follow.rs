//! What happens to the places that are kept when lines or cells come, go and move.
use ooxml::light_sort::LightSort as _;
use super::refs::{Piece, Ref, DEAD};
use super::*;
use crate::areas::{inside, intersect};
use crate::structure::{fix, Op};
use std::collections::HashSet;

/// The lines of a sheet, those a deletion took, or the sheets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Space {
    pub axis: Axis,
    pub sheet: Line,
    pub gone: u32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Act {
    /// New lines.
    Open,
    /// Lines that go to a deletion.
    Take,
    /// Lines that go for good.
    Drop,
    /// Those of a deletion are back.
    Back,
}
/// Lines that come or go together.
#[derive(Clone, Copy, Debug)]
pub(super) struct Run {
    pub p: u32,
    pub n: u32,
    /// The deletion that takes or gives them.
    pub id: u32,
    tie: u32,
}
/// Runs of lines that come or go at once, each with its place before any of them does.
#[derive(Debug)]
pub(super) struct Cut {
    pub at: Space,
    act: Act,
    /// In order. Those that go do not overlap.
    runs: Vec<Run>,
    /// Lines of those before each one, and of all.
    before: Vec<u64>,
    /// Which run each deletion is, in order.
    ids: Vec<(u32, usize)>,
}
/// Lines there can be. Of the sheets, only the ones there are.
pub(super) fn limit(axis: Axis) -> u32 {
    match axis {
        Axis::Rows => crate::MAX_ROWS,
        Axis::Columns => crate::MAX_COLS,
        Axis::Sheets => u32::MAX / 4,
    }
}
impl Cut {
    pub(super) fn new(at: Space, act: Act, runs: impl IntoIterator<Item = (u32, u32, u32)>) -> Cut {
        let mut runs: Vec<Run> = runs.into_iter().map(|(p, n, id)| Run { p, n, id, tie: 0 }).collect();
        runs.light_sort_by_key(|r| r.p);
        let mut c = Cut { at, act, runs, before: vec![], ids: vec![] };
        c.count();
        c
    }
    pub(super) fn one(at: Space, act: Act, p: u32, n: u32, id: u32) -> Cut {
        Cut::new(at, act, [(p, n, id)])
    }
    fn count(&mut self) {
        let mut sum = 0;
        self.before = std::iter::once(0).chain(self.runs.iter().map(|r| {
            sum += r.n as u64;
            sum
        })).collect();
        self.ids = self.runs.iter().enumerate().map(|(k, r)| (r.id, k)).collect();
        self.ids.light_sort();
    }
    /// The lines that there can be where this one is: those that no longer fit fall off the end of
    /// the sheet. What a deletion took has been counted before.
    fn end(&self) -> u64 {
        if self.at.gone == 0 { limit(self.at.axis) as u64 } else { u32::MAX as u64 }
    }
    fn all(&self) -> u64 {
        self.before.last().copied().unwrap_or(0)
    }
    /// Lines come, and do not go.
    fn comes(&self) -> bool {
        matches!(self.act, Act::Open | Act::Back)
    }
    fn mine(&self, sheet: Line, x: Line) -> bool {
        x.gone == self.at.gone && (x.gone != 0 || self.at.axis == Axis::Sheets || sheet == self.at.sheet)
    }
    /// The first one of the lines that come there, and how many, once all of them have.
    pub(super) fn arrived(&self, axis: Axis, sheet: Line) -> Vec<(u32, u32)> {
        if axis != self.at.axis || !self.comes() || self.at.gone != 0 || sheet != self.at.sheet {
            return vec![];
        }
        let end = self.end() as u32;
        self.runs.iter().zip(&self.before).map(|(r, k)| (r.p + *k as u32, r.n)).filter(|x| x.0 < end).map(|(a, n)| (a, n.min(end - a))).collect()
    }
    /// The run that puts it back, and its first line.
    fn back(&self, x: Line) -> Option<(usize, u64)> {
        if self.act != Act::Back || x.gone == 0 {
            return None;
        }
        let k = self.ids[self.ids.binary_search_by_key(&x.gone, |r| r.0).ok()?].1;
        Some((k, self.runs[k].p as u64 + self.before[k]))
    }
    /// How many start at that line or before.
    fn upto(&self, x: u32) -> usize {
        self.runs.partition_point(|r| r.p <= x)
    }
    /// `false` if it goes for good.
    pub(super) fn point(&self, axis: Axis, sheet: Line, x: &mut Line) -> bool {
        if axis != self.at.axis {
            return true;
        }
        let back = self.back(*x);
        if back.is_none() && !self.mine(sheet, *x) {
            return true;
        }
        let k = if back.is_none() { self.upto(x.n) } else { 0 };
        if back.is_some() || self.comes() {
            let n = x.n as u64 + back.map_or(self.before[k], |b| b.1);
            if n < self.end() {
                *x = Line { gone: self.at.gone, n: n as u32 };
            }
            return n < self.end();
        }
        let Some(r) = k.checked_sub(1).map(|k| self.runs[k]) else { return true };
        if x.n - r.p >= r.n {
            x.n -= self.before[k] as u32;
        } else if self.act == Act::Take {
            *x = Line { gone: r.id, n: x.n - r.p };
        } else {
            return false;
        }
        true
    }
    fn spot(&self, s: &mut Spot) -> bool {
        match self.at.axis {
            Axis::Sheets => self.point(Axis::Sheets, s.sheet, &mut s.sheet),
            _ if s.under != 0 => true,
            Axis::Rows => self.point(Axis::Rows, s.sheet, &mut s.row),
            Axis::Columns => self.point(Axis::Columns, s.sheet, &mut s.col),
        }
    }
    pub(super) fn spans(&self, axis: Axis, sheet: Line, v: &mut Vec<Span>) {
        if axis != self.at.axis {
            return;
        }
        let mut o: Vec<Span> = Vec::with_capacity(v.len() + 1);
        let (here, end) = (self.at.gone, self.end());
        let mut put = |gone: u32, a: u64, b: u64| {
            let b = if gone == here { b.min(end) } else { b };
            if a >= b {
                return;
            }
            let (a, n) = (a as u32, (b - a) as u32);
            match o.last_mut() {
                Some(x) if x.line.gone == gone && x.line.n + x.n == a => x.n += n,
                _ => o.push(Span { line: Line { gone, n: a }, n }),
            }
        };
        for s in v.iter() {
            let (g, a, b) = (s.line.gone, s.line.n as u64, s.line.n as u64 + s.n as u64);
            if let Some((_, to)) = self.back(s.line) {
                put(here, a + to, b + to);
            } else if !self.mine(sheet, s.line) {
                put(g, a, b);
            } else if self.comes() {
                let (mut a, mut k) = (a, self.upto(s.line.n));
                while let Some(r) = self.runs.get(k).filter(|r| (r.p as u64) < b) {
                    put(g, a + self.before[k], r.p as u64 + self.before[k]);
                    a = r.p as u64;
                    k += 1;
                }
                put(g, a + self.before[k], b + self.before[k]);
            } else {
                let mut a = a;
                let mut k = self.runs.partition_point(|r| r.p as u64 + r.n as u64 <= a);
                while let Some(r) = self.runs.get(k).filter(|r| (r.p as u64) < b) {
                    let (p, q) = (r.p as u64, r.p as u64 + r.n as u64);
                    if a < p {
                        put(g, a - self.before[k], p - self.before[k]);
                    }
                    if self.act == Act::Take {
                        put(r.id, a.max(p) - p, b.min(q) - p);
                    }
                    a = a.max(q);
                    k += 1;
                }
                if a < b {
                    put(g, a - self.before[k], b - self.before[k]);
                }
            }
        }
        *v = o;
    }
    fn rect(&self, r: &mut Rect) -> bool {
        if self.at.axis == Axis::Sheets {
            return self.point(Axis::Sheets, r.sheet, &mut r.sheet);
        }
        self.spans(Axis::Rows, r.sheet, &mut r.rows);
        self.spans(Axis::Columns, r.sheet, &mut r.cols);
        !r.rows.is_empty() && !r.cols.is_empty()
    }
    fn reads(&self, r: &mut Ref) {
        if self.at.axis == Axis::Sheets {
            if !self.point(Axis::Sheets, r.sheet, &mut r.sheet) {
                r.sheet = DEAD;
            }
            return;
        }
        let side = if self.at.axis == Axis::Rows { &mut r.rows } else { &mut r.cols };
        let Some((a, b)) = side else { return };
        // Where the run that a line goes with was.
        let hole = |x: Line| {
            let k = self.upto(x.n).max(1) - 1;
            self.runs[k].p - self.before[k] as u32
        };
        let (first, last) = (*a, *b);
        let (x, y) = (self.point(self.at.axis, r.sheet, a), self.point(self.at.axis, r.sheet, b));
        if self.comes() {
            // One that fell off the end: what is left of it goes up to there.
            if !x {
                r.sheet = DEAD;
            } else if !y {
                *b = Line { gone: self.at.gone, n: self.end() as u32 - 1 };
            }
            r.settle();
            return;
        }
        if !x {
            *a = Line { gone: self.at.gone, n: hole(first) };
        }
        if !y {
            match hole(last).checked_sub(1) {
                Some(n) => *b = Line { gone: self.at.gone, n },
                None => r.sheet = DEAD,
            }
        }
        r.settle();
    }
    /// The line that follows a deletion, and where it goes among those that end up at the same one.
    fn seat(&self, d: &mut Deletion) -> Option<(u32, u32, u32, u32, u32)> {
        if d.axis != self.at.axis {
            return None;
        }
        let to = |n: u64| Line { gone: self.at.gone, n: n.min(self.end()) as u32 };
        if let Some((k, first)) = self.back(d.at) {
            let n = d.at.n;
            d.at = to(first + n as u64);
            return Some((self.runs[k].p, self.runs[k].tie, 1, n, d.tie));
        }
        if !self.mine(d.sheet, d.at) {
            return None;
        }
        let key = (d.at.n, d.tie, 0, 0, 0);
        let x = d.at.n;
        match self.act {
            Act::Open => d.at = to(x as u64 + self.before[self.upto(x)]),
            Act::Back => d.at = to(x as u64 + self.before[self.runs.partition_point(|r| (r.p, r.tie) < (x, d.tie))]),
            Act::Take | Act::Drop => {
                let k = self.runs.partition_point(|r| r.p as u64 + r.n as u64 <= x as u64);
                let gone = self.before[k] as u32;
                d.at.n -= gone;
                if let Some(r) = self.runs.get(k).filter(|r| r.p < x) {
                    d.at = if self.act == Act::Take { Line { gone: r.id, n: x - r.p } } else { Line { gone: self.at.gone, n: r.p - gone } };
                }
            }
        }
        Some(key)
    }
}

impl Track {
    /// Lines come or go. A new deletion has to be in the list already, with no tie.
    pub(super) fn cut(&mut self, mut cut: Cut) -> Result<(), String> {
        if cut.at.gone != 0 && cut.comes() {
            let has = self.get(cut.at.gone).map_or(0, |c| if let What::Delete(d) = &c.what { d.n } else { 0 });
            if has as u64 + cut.all() > if cut.at.axis == Axis::Sheets { 1 } else { limit(cut.at.axis) as u64 } {
                return Err("No cabe en la hoja".into());
            }
        }
        if cut.act == Act::Back {
            for r in &mut cut.runs {
                r.tie = self.get(r.id).map_or(0, |c| if let What::Delete(d) = &c.what { d.tie } else { 0 });
            }
            cut.runs.light_sort_by_key(|r| (r.p, r.tie));
            cut.count();
            self.list.retain(|c| cut.ids.binary_search_by_key(&c.id, |r| r.0).is_err());
        }
        let cut = &cut;
        let mut gone: HashSet<u32> = HashSet::new();
        let mut seats = vec![];
        for (k, c) in self.list.iter_mut().enumerate() {
            let mut stays = true;
            match &c.what {
                What::Cell { at, .. } => {
                    let mut x = *at;
                    stays = cut.spot(&mut x);
                    if x != *at {
                        if let What::Cell { at, .. } = &mut Arc::make_mut(c).what {
                            *at = x;
                        }
                    }
                }
                What::Insert { .. } => {
                    if let What::Insert { axis, sheet, spans } = &mut Arc::make_mut(c).what {
                        stays = *axis == Axis::Sheets || cut.point(Axis::Sheets, *sheet, sheet);
                        cut.spans(*axis, *sheet, spans);
                        stays &= !spans.is_empty();
                    }
                }
                What::Delete(_) => {
                    let id = c.id;
                    if let What::Delete(d) = &mut Arc::make_mut(c).what {
                        stays = d.axis == Axis::Sheets || cut.point(Axis::Sheets, d.sheet, &mut d.sheet);
                        let new = if cut.act == Act::Take { cut.ids.binary_search_by_key(&id, |r| r.0).ok().map(|x| cut.ids[x].1) } else { None };
                        if let Some(r) = new {
                            d.at = Line { gone: cut.at.gone, n: cut.runs[r].p - cut.before[r] as u32 };
                            seats.push(((cut.runs[r].p, u32::MAX, 0, 0, 0), k));
                        } else if let Some(key) = cut.seat(d) {
                            seats.push((key, k));
                        }
                        if id == cut.at.gone {
                            d.n = if cut.act == Act::Drop { d.n.saturating_sub(cut.all() as u32) } else { d.n + cut.all() as u32 };
                            stays &= d.n > 0;
                        }
                    }
                }
                What::Move(_) => {
                    if let What::Move(m) = &mut Arc::make_mut(c).what {
                        for r in [&mut m.from, &mut m.to] {
                            let size = |v: &[Span]| v.iter().map(|s| s.n as u64).sum::<u64>();
                            let was = size(&r.rows) + size(&r.cols);
                            stays &= cut.rect(r);
                            if size(&r.rows) + size(&r.cols) != was {
                                r.blocked.push(NEVER);
                            }
                        }
                    }
                }
                What::Rejection => {}
            }
            if !stays {
                gone.insert(c.id);
            }
        }
        self.shown.retain_mut(|(sheet, row)| cut.point(Axis::Sheets, *sheet, sheet) && cut.point(Axis::Rows, *sheet, row));
        seats.light_sort();
        let mut ties: HashMap<(Line, Line), u32> = HashMap::new();
        for (_, k) in seats {
            if let What::Delete(d) = &mut Arc::make_mut(&mut self.list[k]).what {
                let next = ties.entry((d.sheet, d.at)).or_default();
                d.tie = *next;
                *next += 1;
            }
        }
        if cut.act == Act::Drop {
            self.unnest();
        }
        if !self.ghosts.is_empty() {
            Arc::make_mut(&mut self.ghosts).retain_mut(|g| cut.spot(&mut g.at));
        }
        if !self.looks.is_empty() {
            Arc::make_mut(&mut self.looks).retain_mut(|x| cut.point(Axis::Sheets, x.sheet, &mut x.sheet) && cut.point(x.axis, x.sheet, &mut x.line));
        }
        if !self.merged.is_empty() {
            Arc::make_mut(&mut self.merged).retain_mut(|x| if x.under != 0 { cut.point(Axis::Sheets, x.rect.sheet, &mut x.rect.sheet) } else { cut.rect(&mut x.rect) });
        }
        if !self.kept.is_empty() {
            Arc::make_mut(&mut self.kept).retain_mut(|x| {
                for p in &mut x.pieces {
                    match p {
                        Piece::Ref(r) => cut.reads(r),
                        Piece::Span(a, b, _) => {
                            if !cut.point(Axis::Sheets, *a, a) || !cut.point(Axis::Sheets, *b, b) {
                                return false;
                            }
                        }
                        Piece::Text(_) => {}
                    }
                }
                match &mut x.home {
                    Home::Cell(s) => cut.spot(s),
                    Home::Name(_, Some(h)) => cut.point(Axis::Sheets, *h, h),
                    _ => true,
                }
            });
        }
        if !self.areas.is_empty() {
            let deleted: HashMap<u32, Line> = self.list.iter().filter_map(|c| if let What::Delete(d) = &c.what { Some((c.id, d.at)) } else { None }).collect();
            // Where the lines that a deletion took would be, as it may be inside others.
            let place = |mut x: Line| {
                while x.gone != 0 {
                    x = *deleted.get(&x.gone)?;
                }
                Some(x.n)
            };
            Arc::make_mut(&mut self.areas).retain_mut(|a| a.follow(cut, &place));
        }
        self.forget(gone);
        self.touched();
        Ok(())
    }
    /// The deletions inside one with no lines left take its place, instead of going with it.
    fn unnest(&mut self) {
        let empty = |c: &Arc<Change>| if let What::Delete(d) = &c.what { d.n == 0 } else { false };
        // One can only be inside a later one.
        for k in (0..self.list.len()).rev().filter(|k| empty(&self.list[*k])).collect::<Vec<_>>() {
            let (id, What::Delete(old)) = (self.list[k].id, self.list[k].what.clone()) else { continue };
            let mut inner: Vec<(u32, u32, usize)> = self.list.iter().enumerate().filter_map(|(k, c)| if let What::Delete(d) = &c.what { (d.at.gone == id).then_some((d.at.n, d.tie, k)) } else { None }).collect();
            if inner.is_empty() {
                continue;
            }
            inner.light_sort();
            for c in &mut self.list {
                if matches!(&c.what, What::Delete(d) if (d.axis, d.sheet, d.at) == (old.axis, old.sheet, old.at) && d.tie > old.tie) {
                    if let What::Delete(d) = &mut Arc::make_mut(c).what {
                        d.tie += inner.len() as u32;
                    }
                }
            }
            for (tie, (.., k)) in (old.tie..).zip(inner) {
                if let What::Delete(d) = &mut Arc::make_mut(&mut self.list[k]).what {
                    (d.at, d.tie) = (old.at, tie);
                }
            }
        }
    }
    /// Takes changes away, with everything that was only waiting for them.
    pub(super) fn forget(&mut self, mut ids: HashSet<u32>) {
        if ids.is_empty() {
            return;
        }
        // Where what a forgotten deletion took would be.
        let mut seats: HashMap<u32, Line> = HashMap::new();
        // One can only be inside a later one.
        for c in self.list.iter().rev() {
            let goes = {
                let within = |x: Line| x.gone != 0 && ids.contains(&x.gone);
                let all = |v: &[Span]| v.iter().all(|s| within(s.line));
                match &c.what {
                    What::Cell { at, .. } => within(at.sheet) || within(at.row) || within(at.col) || ids.contains(&at.under) && at.under != 0,
                    What::Insert { sheet, spans, .. } => within(*sheet) || all(spans),
                    What::Delete(d) => within(d.sheet) || within(d.at),
                    What::Move(m) => [&m.from, &m.to].iter().any(|r| within(r.sheet) || all(&r.rows) || all(&r.cols)),
                    What::Rejection => false,
                }
            };
            if goes {
                ids.insert(c.id);
            }
        }
        for c in self.list.iter().rev().filter(|c| ids.contains(&c.id)) {
            if let What::Delete(d) = &c.what {
                // The later one it was inside of is known already.
                seats.insert(c.id, seats.get(&d.at.gone).filter(|_| d.at.gone != 0).copied().unwrap_or(d.at));
            }
        }
        let within = |x: Line| x.gone != 0 && ids.contains(&x.gone);
        let cut = |v: &mut Vec<Span>| {
            let n = v.len();
            v.retain(|s| !within(s.line));
            let shorter = v.len() != n;
            v.dedup_by(|b, a| a.line.gone == b.line.gone && a.line.n + a.n == b.line.n && { a.n += b.n; true });
            shorter
        };
        self.list.retain_mut(|c| {
            if ids.contains(&c.id) {
                return false;
            }
            match &c.what {
                What::Insert { spans, .. } if spans.iter().any(|s| within(s.line)) => {
                    if let What::Insert { spans, .. } = &mut Arc::make_mut(c).what {
                        cut(spans);
                    }
                }
                What::Move(_) => {
                    if let What::Move(m) = &mut Arc::make_mut(c).what {
                        for r in [&mut m.from, &mut m.to] {
                            r.blocked.iter_mut().filter(|b| ids.contains(b)).for_each(|b| *b = NEVER);
                            if cut(&mut r.rows) | cut(&mut r.cols) {
                                r.blocked.push(NEVER);
                            }
                        }
                    }
                }
                _ => {}
            }
            true
        });
        let spot = |s: &Spot| !(within(s.sheet) || within(s.row) || within(s.col) || s.under != 0 && ids.contains(&s.under));
        Arc::make_mut(&mut self.ghosts).retain(|g| spot(&g.at));
        Arc::make_mut(&mut self.looks).retain(|x| !within(x.sheet) && !within(x.line));
        Arc::make_mut(&mut self.merged).retain_mut(|x| {
            cut(&mut x.rect.rows);
            cut(&mut x.rect.cols);
            !(within(x.rect.sheet) || x.rect.rows.is_empty() || x.rect.cols.is_empty() || x.under != 0 && ids.contains(&x.under))
        });
        Arc::make_mut(&mut self.areas).retain_mut(|a| a.forget(&within));
        let seat = |x: Line| seats.get(&x.gone).filter(|_| x.gone != 0).copied().unwrap_or(x);
        Arc::make_mut(&mut self.kept).retain_mut(|x| {
            for p in &mut x.pieces {
                if matches!(p, Piece::Span(a, b, _) if within(*a) || within(*b)) {
                    return false;
                }
                let Piece::Ref(r) = p else { continue };
                if r.stay.iter().any(|x| ids.contains(x)) {
                    // What it was of is gone for good.
                    r.sheet = DEAD;
                    r.stay.clear();
                }
                if within(r.sheet) {
                    r.sheet = DEAD;
                }
                let mut dead = false;
                for (a, b) in [&mut r.rows, &mut r.cols].into_iter().flatten() {
                    let (x, y) = (within(*a), within(*b));
                    let (first, last) = (seat(*a), seat(*b));
                    dead |= x && y && first == last || y && last.n == 0;
                    *a = first;
                    if y {
                        *b = Line { n: last.n.saturating_sub(1), ..last };
                    }
                }
                if dead {
                    r.sheet = DEAD;
                }
                r.settle();
            }
            match &x.home {
                Home::Cell(s) => spot(s),
                Home::Was(id) => !ids.contains(id),
                Home::Name(_, h) => h.is_none_or(|h| !within(h)),
            }
        });
        self.tidy();
        self.touched();
    }
    /// Without the formulas and the merged cells that have nothing else to wait for.
    pub(super) fn tidy(&mut self) {
        if !self.kept.is_empty() {
            let there = |id: u32| self.list.binary_search_by_key(&id, |c| c.id).is_ok();
            let waits = |p: &Piece| match p {
                Piece::Ref(r) => r.sheet != DEAD && (!r.stay.is_empty() || r.any_gone()),
                Piece::Span(a, b, _) => a.gone != 0 || b.gone != 0,
                Piece::Text(_) => false,
            };
            let mut v = std::mem::take(&mut self.kept);
            Arc::make_mut(&mut v).retain(|x| x.pieces.iter().any(waits) && if let Home::Was(id) = x.home { there(id) } else { true });
            self.kept = v;
        }
        if !self.merged.is_empty() {
            Arc::make_mut(&mut self.merged).retain(|x| x.under != 0 || x.rect.sheet.gone != 0 || x.rect.rows.iter().chain(&x.rect.cols).any(|s| s.line.gone != 0));
        }
        self.weigh();
    }
    pub(super) fn weigh(&mut self) {
        let list = self.list.iter().map(|c| c.note.as_ref().map_or(0, |n| n.len()) + if let What::Cell { was, .. } = &c.what { was.weight() } else { 0 }).sum::<usize>();
        let all = self.list.iter().filter_map(|c| if let What::Cell { was, .. } = &c.what { Some(was) } else { None }).chain(self.ghosts.iter().map(|g| &g.was));
        self.filled = all.fold(0, |n, w| n.saturating_add(w.filled()));
        let rect = |r: &Rect| r.rows.len() + r.cols.len() + r.blocked.len();
        let pieces = |c: &Arc<Change>| match &c.what {
            What::Insert { spans, .. } => spans.len(),
            What::Move(m) => rect(&m.from) + rect(&m.to),
            _ => 0,
        };
        let of_formulas = |k: &Kept| k.pieces.iter().map(|p| 1 + if let Piece::Ref(r) = p { r.stay.len() } else { 0 }).sum::<usize>();
        self.pieces = self.list.iter().map(pieces).sum::<usize>() + self.merged.iter().map(|u| rect(&u.rect)).sum::<usize>() + self.kept.iter().map(of_formulas).sum::<usize>() + self.areas.iter().map(|a| a.pieces()).sum::<usize>();
        self.texts = list + self.ghosts.iter().map(|g| g.was.weight()).sum::<usize>() + self.kept.iter().map(|k| 2 * k.now.len()).sum::<usize>();
    }
    /// The formulas that are kept say the same after `op` on sheet `i`.
    /// After `carry`, for what moves cells.
    pub(super) fn rewrite(&mut self, i: usize, name: &str, op: &Op) {
        // The formulas that went to another sheet with their cells.
        let own_op = if let Op::Send { de, df, dc, to, .. } = op { Some((shifted(*de, *df, *dc), self.names.iter().position(|n| n == to), Op::Send { de: *de, df: *df, dc: *dc, to: to.clone(), own: true })) } else { None };
        let fixed = |s: Option<&Spot>, t: &str| match (&own_op, s) {
            (Some((dest, j, op)), Some(s)) if s.now().is_some_and(|(k, f, c)| Some(k) == *j && dest.contains(f, c)) => fix(t, true, name, op),
            (_, s) => fix(t, s.is_some_and(|s| s.sheet == Line::at(i as u32)), name, op),
        };
        let mut homes: HashMap<u32, Spot> = HashMap::new();
        for c in &mut self.list {
            let What::Cell { at, was: Was { formula: Some(t), .. }, .. } = &c.what else { continue };
            homes.insert(c.id, *at);
            if let Some(n) = fixed(Some(at), t) {
                if let What::Cell { was, .. } = &mut Arc::make_mut(c).what {
                    was.formula = Some(n.into());
                }
            }
        }
        if self.ghosts.iter().any(|g| g.was.formula.is_some()) {
            for g in Arc::make_mut(&mut self.ghosts) {
                if let Some(n) = g.was.formula.as_ref().and_then(|t| fixed(Some(&g.at), t)) {
                    g.was.formula = Some(n.into());
                }
            }
        }
        if !self.kept.is_empty() {
            for k in Arc::make_mut(&mut self.kept) {
                let at = match &k.home {
                    Home::Cell(s) => Some(s),
                    Home::Was(id) => homes.get(id),
                    Home::Name(..) => None,
                };
                if let Some(n) = fixed(at, &k.now) {
                    k.now = n.into();
                }
            }
        }
        self.touched();
    }
    pub(crate) fn has_formulas(&self) -> bool {
        let says = |w: &Was| w.formula.is_some();
        !self.kept.is_empty() || self.ghosts.iter().any(|g| says(&g.was)) || self.list.iter().any(|c| matches!(&c.what, What::Cell { was, .. } if says(was)))
    }
    /// Rewrites with `f` the formulas it keeps: it takes the sheet and the cell of each one (the sheet is
    /// `usize::MAX` if there is none) and its text. Those of lines that a deletion took are where they were.
    pub(crate) fn reword(&mut self, f: &dyn Fn(usize, (u32, u32), &str) -> Option<String>) {
        let tops = self.tops();
        let fixed = |s: Option<&Spot>, t: &str| {
            let Some(s) = s.filter(|s| s.sheet.gone == 0 && s.under == 0) else { return f(usize::MAX, (0, 0), t) };
            let seats = |x: Line| if x.gone == 0 { vec![x.n] } else { tops.get(&x.gone).map_or(vec![], |n| vec![*n, n.saturating_sub(1)]) };
            // The last line of a table is no longer in it: the one before says whose it was.
            let new = seats(s.row).into_iter().flat_map(|r| seats(s.col).into_iter().map(move |c| (r, c))).find_map(|at| f(s.sheet.n as usize, at, t));
            new
        };
        let mut homes: HashMap<u32, Spot> = HashMap::new();
        for c in &mut self.list {
            let What::Cell { at, was: Was { formula: Some(t), .. }, .. } = &c.what else { continue };
            homes.insert(c.id, *at);
            if let Some(n) = fixed(Some(at), t) {
                if let What::Cell { was, .. } = &mut Arc::make_mut(c).what {
                    was.formula = Some(n.into());
                }
            }
        }
        if self.ghosts.iter().any(|g| g.was.formula.is_some()) {
            for g in Arc::make_mut(&mut self.ghosts) {
                if let Some(n) = g.was.formula.as_ref().and_then(|t| fixed(Some(&g.at), t)) {
                    g.was.formula = Some(n.into());
                }
            }
        }
        if !self.kept.is_empty() {
            for k in Arc::make_mut(&mut self.kept) {
                let at = match &k.home {
                    Home::Cell(s) => Some(s),
                    Home::Was(id) => homes.get(id),
                    Home::Name(..) => None,
                };
                if let Some(n) = fixed(at, &k.now) {
                    k.now = n.into();
                }
                for p in &mut k.pieces {
                    if let super::refs::Piece::Text(t) = p {
                        if let Some(n) = fixed(at, t) {
                            *t = n.into();
                        }
                    }
                }
            }
        }
        self.touched();
    }
    /// Cells of a sheet go to another place, over what was there. With `id`, that change does it.
    pub(super) fn carry(&mut self, id: u32, (i, de): (usize, Range), (j, dest): (usize, Range)) {
        let (df, dc) = (dest.f0 as i64 - de.f0 as i64, dest.c0 as i64 - de.c0 as i64);
        let spot = |s: &mut Spot| match s.now() {
            Some((k, f, c)) if k == i && de.contains(f, c) => {
                *s = Spot::new(j, (f as i64 + df) as u32, (c as i64 + dc) as u32);
                true
            }
            Some((k, f, c)) if k == j && dest.contains(f, c) => {
                *s = Spot { under: id, ..Spot::new(j, f - dest.f0, c - dest.c0) };
                id != 0
            }
            _ => true,
        };
        let mut gone = HashSet::new();
        for c in &mut self.list {
            let mine = c.id == id;
            match &c.what {
                What::Cell { at, .. } => {
                    let mut x = *at;
                    if !spot(&mut x) {
                        gone.insert(c.id);
                    } else if x != *at {
                        if let What::Cell { at, .. } = &mut Arc::make_mut(c).what {
                            *at = x;
                        }
                    }
                }
                What::Move(m) if !mine && [&m.from, &m.to].iter().all(|x| x.now().is_none_or(|(k, r)| (k != i || intersect(r, de).is_none()) && (k != j || intersect(r, dest).is_none()))) => {}
                What::Move(_) if !mine => {
                    let block = if id == 0 { NEVER } else { id };
                    let What::Move(m) = &mut Arc::make_mut(c).what else { continue };
                    if m.from.now().is_some_and(|(k, r)| k == j && intersect(r, dest).is_some()) {
                        m.from.blocked.push(block);
                    }
                    match m.to.now() {
                        Some((k, r)) if k == i && inside(r, de) && m.to.whole().is_some() => {
                            let blocked = std::mem::take(&mut m.to.blocked);
                            m.to = Rect { blocked, ..Rect::new(j, shifted(r, df, dc)) };
                        }
                        Some((k, r)) if k == i && intersect(r, de).is_some() || k == j && intersect(r, dest).is_some() => m.to.blocked.push(block),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        if !self.ghosts.is_empty() {
            Arc::make_mut(&mut self.ghosts).retain_mut(|g| spot(&mut g.at));
        }
        if !self.merged.is_empty() {
            for x in Arc::make_mut(&mut self.merged).iter_mut().filter(|x| id != 0 && x.under == 0 && x.alone) {
                if let Some((_, r)) = x.rect.whole().filter(|(k, r)| *k == j && inside(*r, dest)) {
                    *x = Union { rect: Rect::new(j, shifted(r, -(dest.f0 as i64), -(dest.c0 as i64))), under: id, alone: true };
                }
            }
        }
        if !self.kept.is_empty() {
            Arc::make_mut(&mut self.kept).retain_mut(|x| {
                for p in &mut x.pieces {
                    let Piece::Ref(r) = p else { continue };
                    match r.now() {
                        Some((k, x)) if k == i && inside(x, de) => r.sent(j, df, dc),
                        Some((k, x)) if k == j && inside(x, dest) && id != 0 => r.stay.push(id),
                        _ => {}
                    }
                }
                if let Home::Cell(s) = &mut x.home { spot(s) } else { true }
            });
        }
        self.forget(gone);
        self.touched();
    }
    /// What that move carried goes back, and what it covered is there again.
    pub(super) fn carry_back(&mut self, id: u32, (i, from): (usize, Range), (j, to): (usize, Range)) {
        let (df, dc) = (from.f0 as i64 - to.f0 as i64, from.c0 as i64 - to.c0 as i64);
        let spot = |s: &mut Spot| {
            if s.under == id {
                *s = Spot::new(j, s.row.n + to.f0, s.col.n + to.c0);
            } else if let Some((_, f, c)) = s.now().filter(|(k, f, c)| *k == j && to.contains(*f, *c)) {
                *s = Spot::new(i, (f as i64 + df) as u32, (c as i64 + dc) as u32);
            }
        };
        if let Some(k) = self.place(id) {
            self.list.remove(k);
        }
        for c in &mut self.list {
            let own = c.id;
            match &c.what {
                What::Cell { at, .. } => {
                    let mut x = *at;
                    spot(&mut x);
                    if x != *at {
                        if let What::Cell { at, .. } = &mut Arc::make_mut(c).what {
                            *at = x;
                        }
                    }
                }
                // They are shared with the steps to undo: only those that change are copied.
                What::Move(m) if !m.from.blocked.contains(&id) && !m.to.blocked.contains(&id) && m.to.now().is_none_or(|(k, r)| k != j || intersect(r, to).is_none()) => {}
                What::Move(_) => {
                    let What::Move(m) = &mut Arc::make_mut(c).what else { continue };
                    m.from.blocked.retain(|b| *b != id);
                    // One that was there under what came stays where it is.
                    let stays = m.to.blocked.contains(&id);
                    // One that came later took what had come: it goes on taking what there was before.
                    let first = own < id;
                    m.to.blocked.retain(|b| *b != id);
                    if let Some((_, r)) = m.to.whole().filter(|(k, r)| !stays && first && *k == j && inside(*r, to)) {
                        let blocked = std::mem::take(&mut m.to.blocked);
                        m.to = Rect { blocked, ..Rect::new(i, shifted(r, df, dc)) };
                    }
                }
                _ => {}
            }
        }
        Arc::make_mut(&mut self.ghosts).iter_mut().for_each(|g| spot(&mut g.at));
        for x in Arc::make_mut(&mut self.merged).iter_mut().filter(|x| x.under == id) {
            if let Some((_, r)) = x.rect.whole() {
                (x.rect, x.under) = (Rect::new(j, shifted(r, to.f0 as i64, to.c0 as i64)), 0);
            }
        }
        for x in Arc::make_mut(&mut self.kept) {
            for p in &mut x.pieces {
                let Piece::Ref(r) = p else { continue };
                if r.stay.contains(&id) {
                    r.stay.retain(|x| *x != id);
                } else if r.stay.iter().all(|x| *x < id) && r.now().is_some_and(|(k, x)| k == j && inside(x, to)) {
                    // What a later move covered is not what this one carried.
                    r.sent(i, df, dc);
                }
            }
            if let Home::Cell(s) = &mut x.home {
                spot(s);
            }
        }
        self.touched();
    }
}
pub(super) fn shifted(r: Range, df: i64, dc: i64) -> Range {
    let m = |x: u32, d: i64| (x as i64 + d) as u32;
    Range { f0: m(r.f0, df), f1: m(r.f1, df), c0: m(r.c0, dc), c1: m(r.c1, dc) }
}
