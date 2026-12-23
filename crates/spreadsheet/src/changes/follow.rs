//! What happens to the places that are kept when lines or cells come, go and move.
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
    /// Lines that go to that deletion.
    Take(u32),
    /// Lines that go for good.
    Drop,
    /// Those of that deletion are back.
    Back(u32),
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Cut {
    pub at: Space,
    pub p: u32,
    pub n: u32,
    pub act: Act,
}
impl Cut {
    fn mine(&self, sheet: Line, x: Line) -> bool {
        x.gone == self.at.gone && (x.gone != 0 || self.at.axis == Axis::Sheets || sheet == self.at.sheet)
    }
    fn is_back(&self, x: Line) -> bool {
        matches!(self.act, Act::Back(d) if d == x.gone)
    }
    /// `false` if it goes for good.
    fn point(&self, axis: Axis, sheet: Line, x: &mut Line) -> bool {
        if axis != self.at.axis {
            return true;
        }
        if self.is_back(*x) {
            *x = Line { gone: self.at.gone, n: self.p + x.n };
            return true;
        }
        if !self.mine(sheet, *x) || x.n < self.p {
            return true;
        }
        let goes = x.n < self.p + self.n;
        match self.act {
            Act::Open | Act::Back(_) => x.n += self.n,
            Act::Take(d) if goes => *x = Line { gone: d, n: x.n - self.p },
            Act::Drop if goes => return false,
            _ => x.n -= self.n,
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
    fn spans(&self, axis: Axis, sheet: Line, v: &mut Vec<Span>) {
        if axis != self.at.axis {
            return;
        }
        let mut o: Vec<Span> = Vec::with_capacity(v.len() + 1);
        let mut put = |gone: u32, a: u32, b: u32| {
            if a >= b {
                return;
            }
            match o.last_mut() {
                Some(x) if x.line.gone == gone && x.line.n + x.n == a => x.n += b - a,
                _ => o.push(Span { line: Line { gone, n: a }, n: b - a }),
            }
        };
        let (p, n) = (self.p, self.n);
        for s in v.iter() {
            let (g, a, b) = (s.line.gone, s.line.n, s.line.n + s.n);
            if self.is_back(s.line) {
                put(self.at.gone, a + p, b + p);
            } else if !self.mine(sheet, s.line) || b <= p {
                put(g, a, b);
            } else if matches!(self.act, Act::Open | Act::Back(_)) {
                put(g, a, p.max(a));
                put(g, p.max(a) + n, b + n);
            } else {
                put(g, a, p.max(a));
                if let Act::Take(d) = self.act {
                    let (x, y) = (a.max(p), b.min(p + n));
                    put(d, x - p, y.max(x) - p);
                }
                let x = a.max(p + n);
                put(g, x - n, b.max(x) - n);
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
        let (x, y) = (self.point(self.at.axis, r.sheet, a), self.point(self.at.axis, r.sheet, b));
        if !x && !y || !y && self.p == 0 {
            r.sheet = DEAD;
        } else if !x {
            *a = Line { gone: self.at.gone, n: self.p };
        } else if !y {
            *b = Line { gone: self.at.gone, n: self.p - 1 };
        }
    }
    /// The line that follows a deletion, and where it goes among those that end up at the same one.
    fn seat(&self, d: &mut Deletion, tie: u32) -> Option<(u32, u32, u32, u32, u32)> {
        if d.axis != self.at.axis {
            return None;
        }
        let (p, n) = (self.p, self.n);
        if self.is_back(d.at) {
            let k = d.at.n;
            d.at = Line { gone: self.at.gone, n: p + k };
            return Some((p, tie, 1, k, d.tie));
        }
        if !self.mine(d.sheet, d.at) {
            return None;
        }
        let key = (d.at.n, d.tie, 0, 0, 0);
        let x = &mut d.at;
        match self.act {
            Act::Open if x.n >= p => x.n += n,
            Act::Back(_) if x.n > p || x.n == p && d.tie > tie => x.n += n,
            Act::Take(_) | Act::Drop if x.n >= p + n => x.n -= n,
            Act::Take(g) if x.n > p => *x = Line { gone: g, n: x.n - p },
            Act::Drop if x.n > p => x.n = p,
            _ => {}
        }
        Some(key)
    }
}

impl Track {
    /// Lines come or go. A new deletion has to be in the list already, with its line and no tie.
    pub(super) fn cut(&mut self, cut: Cut) {
        let new = if let Act::Take(d) = cut.act { d } else { 0 };
        let back = if let Act::Back(d) = cut.act { self.place(d) } else { None };
        let tie = back.map_or(0, |k| if let What::Delete(d) = &self.list[k].what { d.tie } else { 0 });
        if let Some(k) = back {
            self.list.remove(k);
        }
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
                        if id == new {
                            seats.push(((cut.p, u32::MAX, 0, 0, 0), k));
                        } else if let Some(key) = cut.seat(d, tie) {
                            seats.push((key, k));
                        }
                        if id == cut.at.gone {
                            d.n = if cut.act == Act::Drop { d.n.saturating_sub(cut.n) } else { d.n + cut.n };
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
        seats.sort_unstable();
        let mut ties: HashMap<(Line, Line), u32> = HashMap::new();
        for (_, k) in seats {
            if let What::Delete(d) = &mut Arc::make_mut(&mut self.list[k]).what {
                let next = ties.entry((d.sheet, d.at)).or_default();
                d.tie = *next;
                *next += 1;
            }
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
        self.forget(gone);
        self.touched();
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
        for c in &self.list {
            if let What::Delete(d) = &c.what {
                if ids.contains(&c.id) {
                    seats.insert(c.id, d.at);
                }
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
        let seat = |mut x: Line| {
            while let Some(y) = seats.get(&x.gone).filter(|_| x.gone != 0) {
                x = *y;
            }
            x
        };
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
        let list = self.list.iter().map(|c| if let What::Cell { was, .. } = &c.what { was.weight() } else { 0 }).sum::<usize>();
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
