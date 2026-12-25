//! What is changed while changes are recorded, and what happens to those already there.
use ooxml::light_sort::LightSort as _;
use super::follow::{shifted, Act, Cut, Space};
use super::refs::{ends_in, parse, sheet_of, Piece};
use super::*;
use crate::areas::{inside, intersect};
use crate::edit::{Axis2, Editor, R};
use crate::structure::{fix, Op};

/// Stretches of lines by things to move from which it would take too long.
pub(super) const MOST_WORK: usize = 200_000_000;

type Items = [(usize, Vec<(u32, u32, Option<Content>, Option<u16>)>)];
/// What some cells had before a change.
pub(crate) struct Before(Vec<(Spot, Was, bool)>);

/// Cells that got another format with a content that says the same, as when an empty one is filled:
/// it goes back with the last change of each one, whose value would be seen in another way.
fn dress_last(l: &mut Workbook, mut cells: HashMap<Spot, (u16, u16)>) {
    let Some(t) = l.changes.as_mut().filter(|_| !cells.is_empty()) else { return };
    let mut found = vec![];
    for (k, c) in t.list.iter().enumerate().rev() {
        let What::Cell { at, was, dress } = &c.what else { continue };
        let Some((before, now)) = cells.remove(at) else { continue };
        // One that somebody gave it stays.
        if c.state == State::Pending && before == dress.unwrap_or(was.style) {
            found.push((k, now));
        }
        if cells.is_empty() {
            break;
        }
    }
    if found.is_empty() {
        return;
    }
    let t = Arc::make_mut(t);
    for (k, now) in found {
        if let What::Cell { was, dress, .. } = &mut Arc::make_mut(&mut t.list[k]).what {
            *dress = (now != was.style).then_some(now);
        }
    }
}

impl Workbook {
    pub fn is_recording(&self) -> bool {
        self.changes.as_ref().is_some_and(|t| t.recording)
    }
}
/// Its cells can be looked at one by one, with those that are not there.
pub(super) fn few(r: Range) -> bool {
    (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64 <= MAX_CHANGES as u64
}
/// Every sheet with the places of its lines, from the ones that go with an operation.
pub(super) fn runs(op: &Op) -> Vec<(Axis, u32, i64)> {
    match op {
        Op::Shift { axis, en, n } => vec![(if *axis == Axis2::Rows { Axis::Rows } else { Axis::Columns }, *en, *n)],
        Op::Rows(v) => {
            let mut o: Vec<(Axis, u32, i64)> = vec![];
            for p in v {
                match o.last_mut() {
                    Some(x) if x.1 == *p => x.2 += 1,
                    _ => o.push((Axis::Rows, *p, 1)),
                }
            }
            o.reverse();
            o
        }
        Op::Gone(v) => {
            let mut o: Vec<(Axis, u32, i64)> = vec![];
            for p in v {
                match o.last_mut() {
                    Some(x) if x.1 as i64 - x.2 == *p as i64 => x.2 -= 1,
                    _ => o.push((Axis::Rows, *p, -1)),
                }
            }
            o.reverse();
            o
        }
        _ => vec![],
    }
}

impl Editor {
    pub(super) fn tracks(&self, l: &Workbook) -> bool {
        l.is_recording() && !self.untracked && !self.moving && !self.in_tables
    }
    /// Who makes the changes from now on.
    pub fn sign_as(&mut self, author: &str) {
        self.author = author.into();
    }
    pub fn is_signed(&self) -> bool {
        !self.author.is_empty()
    }
    /// Starts or stops recording. What was recorded stays.
    pub fn record_changes(&mut self, l: &mut Workbook, on: bool) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV no guarda cambios registrados: guárdalo como Excel para registrarlos".into());
        }
        if l.is_recording() == on {
            return Ok(());
        }
        if l.changes.as_ref().is_some_and(|t| t.key.is_some()) && !on {
            return Err("El registro de cambios está protegido con una contraseña en el archivo".into());
        }
        let mut t = l.changes.take().unwrap_or_else(|| Arc::new(Track::new(l)));
        Arc::make_mut(&mut t).recording = on;
        l.changes = (!t.is_idle()).then_some(t);
        self.unsaved();
        Ok(())
    }
    /// The workbook goes on without those there are, whatever protects them: for the ones that could not
    /// be saved. It can be undone.
    pub fn drop_changes(&mut self, l: &mut Workbook) -> R<()> {
        if l.changes.is_none() {
            return Ok(());
        }
        self.whole(l, (l.active, Range::single(0, 0)), |_, l| {
            l.changes = None;
            Ok(())
        })
    }
    /// What cannot be done while changes are recorded.
    pub(crate) fn not_recording(&self, l: &Workbook) -> R<()> {
        if self.tracks(l) { Err(NOT_NOW.into()) } else { Ok(()) }
    }
    /// Nothing done in `f` is recorded, nor moves what already is.
    pub(crate) fn untracked<T>(&mut self, f: impl FnOnce(&mut Editor) -> T) -> T {
        let was = std::mem::replace(&mut self.untracked, true);
        let r = f(self);
        self.untracked = was;
        r
    }
    fn change_id(&mut self, t: &mut Track, what: What) -> R<u32> {
        let author = t.author_id(&self.author.clone())?;
        let id = t.next;
        t.next += 1;
        t.list.push(Arc::new(Change { id, author, date: super::now().into(), note: None, state: State::Pending, rejects: 0, what }));
        Ok(id)
    }

    /// Before the contents of some cells change.
    pub(crate) fn track_before(&self, l: &Workbook, all: &Items) -> R<Option<Before>> {
        if !self.tracks(l) {
            return Ok(None);
        }
        let mut v = vec![];
        let (mut texts, mut filled) = (0, 0);
        for (i, items) in all {
            let Some(h) = l.sheets.get(*i) else { continue };
            for (f, c, x, e) in items {
                let Some(x) = x.as_ref().filter(|x| x.array != Fills::Same) else { continue };
                let was = Was::of(l, h, *f, *c).unwrap_or_else(|| Was { style: h.style(*f, *c), ..Was::empty() });
                if was.is_empty() && x.covered {
                    continue;
                }
                texts += was.weight();
                filled += was.filled();
                v.push((Spot::new(*i, *f, *c), was, e.is_some()));
            }
        }
        if let Some(t) = &l.changes {
            t.room(v.len())?;
            if t.texts + texts > MAX_TEXTS || t.filled + filled > MAX_FILLED {
                return Err(FULL.into());
            }
        }
        Ok(Some(Before(v)))
    }
    pub(crate) fn track_after(&mut self, l: &mut Workbook, before: Before) -> R<()> {
        let mut new = Vec::with_capacity(before.0.len());
        let mut only_dressed: HashMap<Spot, (u16, u16)> = HashMap::new();
        for (at, was, dressed) in before.0 {
            let Some((i, f, c)) = at.now() else { continue };
            let h = &l.sheets[i];
            let now = Was::of(l, h, f, c).unwrap_or_else(|| Was { style: h.style(f, c), ..Was::empty() });
            if !now.same(&was) {
                let dress = (dressed && now.style != was.style).then_some(now.style);
                new.push((at, was, dress));
            } else if dressed && now.style != was.style {
                only_dressed.insert(at, (was.style, now.style));
            }
        }
        dress_last(l, only_dressed);
        if new.is_empty() {
            return Ok(());
        }
        let Some(mut shared) = l.changes.take() else { return Ok(()) };
        let t = Arc::make_mut(&mut shared);
        let from = t.list.len();
        let author = t.author_id(&self.author.clone());
        if let Ok(author) = author {
            let date: Arc<str> = super::now().into();
            t.list.reserve(new.len());
            let mut lost: HashMap<Spot, usize> = HashMap::new();
            for (k, x) in t.kept.iter().enumerate() {
                if let Home::Cell(s) = x.home {
                    lost.insert(s, k);
                }
            }
            for (at, was, dress) in new {
                let id = t.next;
                t.next += 1;
                t.texts += was.weight();
                t.filled += was.filled();
                // What the formula lost goes with it.
                if let Some(x) = lost.get(&at).map(|k| &t.kept[*k]).filter(|x| Some(&x.now) == was.formula.as_ref()) {
                    let x = Kept { home: Home::Was(id), ..x.clone() };
                    Arc::make_mut(&mut t.kept).push(x);
                }
                t.list.push(Arc::new(Change { id, author, date: date.clone(), note: None, state: State::Pending, rejects: 0, what: What::Cell { at, was, dress } }));
            }
            self.grown = Some(self.grown.map_or(from, |g| g.min(from)));
        }
        l.changes = Some(shared);
        author.map(|_| ())
    }
    /// Takes away the changes that a step added, or puts them back.
    pub(crate) fn track_swap(&mut self, l: &mut Workbook, grown: &mut Grown, redo: bool) {
        let swap = |x: &mut Track, areas: &mut Option<Arc<Vec<ranges::Area>>>| {
            if let Some(a) = areas {
                std::mem::swap(a, &mut x.areas);
                x.weigh();
            }
        };
        if redo {
            let mut t = l.changes.take().unwrap_or_else(|| Arc::new(Track::new(l)));
            let x = Arc::make_mut(&mut t);
            let (texts, filled) = weight(&grown.tail);
            (x.texts, x.filled) = (x.texts + texts, x.filled + filled);
            // It may be a new one: with none left and no recording, there was no record.
            if x.authors.len() < grown.authors.len() {
                x.authors = std::mem::take(&mut grown.authors);
            }
            x.next = x.next.max(grown.next);
            x.list.append(&mut grown.tail);
            swap(x, &mut grown.areas);
            l.changes = Some(t);
        } else if let Some(t) = &mut l.changes {
            let x = Arc::make_mut(t);
            (grown.authors, grown.next) = (x.authors.clone(), x.next);
            grown.tail = x.list.split_off(grown.from.min(x.list.len()));
            let (texts, filled) = weight(&grown.tail);
            (x.texts, x.filled) = (x.texts.saturating_sub(texts), x.filled.saturating_sub(filled));
            swap(x, &mut grown.areas);
            x.touched();
            if x.is_idle() {
                l.changes = None;
            }
        }
    }

    /// Before rows, columns or cells of sheet `i` come, go or move.
    pub(crate) fn track_op(&mut self, l: &mut Workbook, i: usize, op: &Op) -> R<()> {
        self.note_move(i, op);
        if self.untracked {
            return Ok(());
        }
        let Some(mut shared) = l.changes.take() else { return Ok(()) };
        let r = self.follow_op(l, i, op, &mut shared);
        l.changes = Some(shared);
        r
    }
    fn follow_op(&mut self, l: &Workbook, i: usize, op: &Op, shared: &mut Arc<Track>) -> R<()> {
        let recording = shared.recording;
        let name = l.sheets[i].name.clone();
        match op {
            Op::Shift { .. } | Op::Rows(_) | Op::Gone(_) => {
                let runs = runs(op);
                let t = Arc::make_mut(shared);
                let sheet = Line::at(i as u32);
                let taking: Vec<(Axis, u32, u32)> = runs.iter().filter(|r| r.2 < 0).map(|r| (r.0, r.1, r.2.unsigned_abs() as u32)).collect();
                if recording && !taking.is_empty() {
                    self.take_cells(l, i, &taking, op, t)?;
                }
                if recording && taking.is_empty() {
                    t.room(1)?;
                }
                let mut spans = vec![];
                if let Some((axis, _, n)) = runs.first().copied() {
                    let act = match (n > 0, recording) {
                        (true, _) => Act::Open,
                        (_, true) => Act::Take,
                        _ => Act::Drop,
                    };
                    let mut lines = Vec::with_capacity(runs.len());
                    for (_, p, n) in &runs {
                        let k = n.unsigned_abs() as u32;
                        let id = if act == Act::Take { self.change_id(t, What::Delete(Deletion { axis, sheet, at: Line::at(*p), tie: 0, n: k, name: None }))? } else { 0 };
                        lines.push((*p, k, id));
                    }
                    let cut = Cut::new(Space { axis, sheet, gone: 0 }, act, lines);
                    let lost = if act == Act::Take { super::ranges::taken(l, i, &cut) } else { vec![] };
                    t.cut(cut)?;
                    t.areas_lost(i, axis, lost);
                    if n > 0 && recording {
                        // From the last one: those after it go down with each one.
                        let mut down = 0;
                        spans.extend(runs.iter().rev().map(|(_, p, n)| {
                            down += *n as u32;
                            Span { line: Line::at(p + down - *n as u32), n: *n as u32 }
                        }));
                    }
                }
                t.rewrite(i, &name, op);
                if recording {
                    let axis = if matches!(op, Op::Shift { axis: Axis2::Columns, .. }) { Axis::Columns } else { Axis::Rows };
                    // Each on its own: others only know of lines that go together.
                    for s in spans {
                        t.room(1)?;
                        self.change_id(t, What::Insert { axis, sheet, spans: vec![s] })?;
                    }
                }
                t.weigh();
            }
            Op::Move { de, df, dc, .. } => self.follow_move(l, (i, *de), (i, shifted(*de, *df, *dc)), op, shared)?,
            Op::Send { de, df, dc, to, .. } => {
                let j = l.sheets.iter().position(|h| h.name == *to).unwrap_or(i);
                self.follow_move(l, (i, *de), (j, shifted(*de, *df, *dc)), op, shared)?;
            }
            Op::Cells { axis, band, en, n } => {
                if recording {
                    return Err(NOT_NOW.into());
                }
                let t = Arc::make_mut(shared);
                let rows = *axis == Axis2::Rows;
                let last = if rows { crate::MAX_ROWS } else { crate::MAX_COLS } - 1;
                let of = |a: u32, b: u32| if rows { Range { f0: a, f1: b, c0: band.0, c1: band.1 } } else { Range { f0: band.0, f1: band.1, c0: a, c1: b } };
                let k = n.unsigned_abs() as u32;
                let (de, to) = if *n < 0 { (of((en + k).min(last), last), of(*en, last - k)) } else { (of(*en, last - k), of(en + k, last)) };
                t.carry(0, (i, de), (i, to));
                t.rewrite(i, &name, op);
            }
            _ => {}
        }
        Ok(())
    }
    fn follow_move(&mut self, l: &Workbook, (i, de): (usize, Range), (j, dest): (usize, Range), op: &Op, shared: &mut Arc<Track>) -> R<()> {
        // Whole rows or columns put further on would go out of the sheet: what moves is what is used.
        let (of, to) = (l.sheets[i].used, l.sheets[j].used);
        let most = |over: bool, n: u32, first: u32, of: u32, to: u32| if over { of.max(to.saturating_sub(first)).clamp(1, n) } else { n };
        let rows = most(dest.f1 >= crate::MAX_ROWS, de.f1 - de.f0 + 1, dest.f0, of.0, to.0);
        let cols = most(dest.c1 >= crate::MAX_COLS, de.c1 - de.c0 + 1, dest.c0, of.1, to.1);
        let cut = |r: Range| Range { f1: r.f0 + rows - 1, c1: r.c0 + cols - 1, ..r };
        let (whole, de, dest) = (de, cut(de), cut(dest));
        // A formula that reads them whole follows them, and would not come back with less.
        let followed = std::cell::Cell::new(false);
        let t = Arc::make_mut(shared);
        let mut id = 0;
        let mut bare = vec![];
        if t.recording {
            let h = &l.sheets[j];
            // Its cells could not come back together.
            let cuts = |h: &Sheet, r: Range, but: Option<Range>| h.arrays.iter().any(|a| !a.is_dynamic() && intersect(a.range, r).is_some() && !inside(a.range, r) && !but.is_some_and(|b| inside(a.range, b)));
            if cuts(&l.sheets[i], de, None) || cuts(h, dest, (i == j).then_some(de)) {
                return Err("Cortaría una fórmula matricial: esta operación no se puede hacer aquí".into());
            }
            // One that is not there has the format of its row or its column, and no more once it is covered.
            let mut covered: Vec<(u32, u32)> = h.in_range(dest).map(|(f, c)| (f, c.col as u32)).collect();
            if few(dest) && (!h.col_styles.is_empty() || h.rows.iter().any(|r| r.style().is_some())) {
                covered.extend((dest.f0..=dest.f1).flat_map(|f| (dest.c0..=dest.c1).map(move |c| (f, c))).filter(|(f, c)| h.cell(*f, *c).is_none() && h.style_without(*f, *c) != 0));
            }
            if i == j {
                // Where something was moved from and something else is moved to, there was only a format.
                bare = covered.iter().copied().filter(|(f, c)| de.contains(*f, *c) && h.cell(*f, *c).is_none()).map(|(f, c)| (f, c, h.style_without(f, c))).collect();
                covered.retain(|(f, c)| !de.contains(*f, *c));
            }
            t.room(covered.len() + 1)?;
            self.keep_formulas(l, t, i, op, &|r| {
                r.now().is_some_and(|(k, x)| {
                    followed.set(followed.get() || k == i && inside(x, whole) && !inside(x, de));
                    k == j && inside(x, dest) && !(i == j && inside(x, de))
                })
            })?;
            if followed.get() {
                return Err(NOT_NOW.into());
            }
            let ghosts = Arc::make_mut(&mut t.ghosts);
            ghosts.extend(covered.into_iter().map(|(f, c)| Ghost { at: Spot::new(j, f, c), was: Was::taken(l, h, f, c) }));
            let merged = h.merged.iter().filter(|m| inside(**m, dest) && !(i == j && inside(**m, de)));
            Arc::make_mut(&mut t.merged).extend(merged.map(|m| Union { rect: Rect::new(j, *m), under: 0, alone: true }));
            id = t.next;
        }
        t.carry(id, (i, de), (j, dest));
        t.rewrite(i, &l.sheets[i].name, op);
        if id != 0 {
            Arc::make_mut(&mut t.ghosts).extend(bare.into_iter().map(|(f, c, style)| Ghost { at: Spot { under: id, ..Spot::new(j, f - dest.f0, c - dest.c0) }, was: Was { style, ..Was::empty() } }));
            self.change_id(t, What::Move(Box::new(Moved { from: Rect::new(i, de), to: Rect::new(j, dest) })))?;
        }
        t.weigh();
        if id != 0 { t.room(0) } else { Ok(()) }
    }
    /// Keeps what goes with some rows or columns, from the last ones.
    fn take_cells(&mut self, l: &Workbook, i: usize, runs: &[(Axis, u32, u32)], op: &Op, t: &mut Track) -> R<()> {
        let h = &l.sheets[i];
        let whole = |(axis, p, n): (Axis, u32, u32)| {
            let all = Range { f0: 0, c0: 0, f1: crate::MAX_ROWS - 1, c1: crate::MAX_COLS - 1 };
            if axis == Axis::Rows { Range { f0: p, f1: p + n - 1, ..all } } else { Range { c0: p, c1: p + n - 1, ..all } }
        };
        let mut count = runs.len();
        for r in runs {
            count += h.in_range(whole(*r)).count();
            t.room(count)?;
        }
        // They are of the same axis, and do not overlap.
        let mut in_order = runs.to_vec();
        in_order.light_sort_by_key(|r| r.1);
        let ends = |r: &refs::Ref, axis: Axis| {
            let side = if axis == Axis::Rows { r.rows } else { r.cols };
            side.is_some_and(|(a, b)| [a, b].iter().any(|x| in_order.partition_point(|r| r.1 <= x.n).checked_sub(1).is_some_and(|k| ends_in(r, axis, i, in_order[k].1, in_order[k].2))))
        };
        self.keep_formulas(l, t, i, op, &|r| ends(r, runs[0].0))?;
        let areas: Vec<Range> = in_order.iter().map(|r| whole(*r)).collect();
        if let Some(r) = runs.first() {
            self.take_areas(l, i, &areas, r.0, op, t)?;
        }
        t.weigh();
        t.room(0)
    }
    /// The cells, the merged ones and how the lines look.
    /// `areas`: whole lines, in order, or the sheet.
    fn take_areas(&self, l: &Workbook, i: usize, areas: &[Range], axis: Axis, op: &Op, t: &mut Track) -> R<()> {
        let h = &l.sheets[i];
        let sheet = Line::at(i as u32);
        let ghosts = Arc::make_mut(&mut t.ghosts);
        // The first one that ends at that line or after.
        let from = |x: u32| areas.partition_point(|r| if axis == Axis::Columns { r.c1 } else { r.f1 } < x);
        for (f, c) in areas.iter().rev().flat_map(|r| h.in_range(*r)) {
            let c = c.col as u32;
            ghosts.push(Ghost { at: Spot::new(i, f, c), was: Was::taken(l, h, f, c) });
        }
        let looks = Arc::make_mut(&mut t.looks);
        if axis != Axis::Columns {
            // Only the rows that are not like any other.
            let mut own = std::collections::BTreeSet::new();
            for (a, b, _) in h.height.list() {
                for r in areas[from(a)..].iter().take_while(|r| r.f0 < b) {
                    own.extend((a.max(r.f0)..b.min(r.f1 + 1)).take(MAX_CHANGES + 1));
                }
                if own.len() > MAX_CHANGES {
                    return Err(FULL.into());
                }
            }
            own.extend(h.rows.iter().map(|r| r.num).filter(|f| areas.get(from(*f)).is_some_and(|r| r.f0 <= *f) && h.row_style(*f).is_some()));
            if own.len() > MAX_CHANGES {
                return Err(FULL.into());
            }
            looks.extend(own.into_iter().map(|f| Look { axis: Axis::Rows, sheet, line: Line::at(f), size: h.height.own(f), shown: h.previous_heights.get(&f).copied(), fixed: h.fixed_heights.binary_search(&f).is_ok(), style: h.row_style(f) }));
        }
        if axis != Axis::Rows {
            let columns = areas.iter().flat_map(|r| r.c0..=if axis == Axis::Columns { r.c1 } else { r.c1.min(h.columns_said()) });
            looks.extend(columns.map(|c| Look { axis: Axis::Columns, sheet, line: Line::at(c), size: h.width.own(c), shown: None, fixed: false, style: h.column_style(c) }));
        }
        let merged = h.merged.iter().filter(|m| areas.get(from(if axis == Axis::Columns { m.c0 } else { m.f0 })).is_some_and(|r| intersect(**m, *r).is_some()));
        // What is left of them may be a single cell.
        let alone = |m: Range| axis == Axis::Sheets || crate::structure::move_range(m, op).is_none_or(|x| (x.f0, x.c0) == (x.f1, x.c1));
        Arc::make_mut(&mut t.merged).extend(merged.map(|m| Union { rect: Rect::new(i, *m), under: 0, alone: alone(*m) }));
        t.room(0)
    }
    /// Keeps what the formulas read that are going to lose something, as `loses` says.
    fn keep_formulas(&self, l: &Workbook, t: &mut Track, i: usize, op: &Op, loses: &dyn Fn(&refs::Ref) -> bool) -> R<()> {
        let name = &*l.sheets[i].name;
        let moves = matches!(op, Op::Move { .. } | Op::Send { .. });
        let names = t.names.clone();
        let read = |text: &str, home: Option<usize>| {
            if !moves && fix(text, home == Some(i), name, op).is_none() {
                return None;
            }
            parse(text, home, &names).filter(|v| v.iter().any(|p| match p {
                Piece::Ref(r) => loses(r),
                Piece::Span(a, b, _) => matches!(op, Op::Remove { .. }) && (a.n == i as u32 || b.n == i as u32),
                Piece::Text(_) => false,
            }))
        };
        let known: HashMap<Home, usize> = t.kept.iter().enumerate().map(|(k, x)| (x.home.clone(), k)).collect();
        let mut new: Vec<Kept> = vec![];
        let mut put = |home: Home, text: &str, sheet: Option<usize>| {
            if known.get(&home).is_some_and(|k| *t.kept[*k].now == *text) {
                return;
            }
            if let Some(pieces) = read(text, sheet) {
                new.push(Kept { home, now: text.into(), pieces });
            }
        };
        for (j, h) in l.sheets.iter().enumerate() {
            for (f, c, _) in &h.formulas {
                if let Some(x) = h.formula(*f, *c as u32) {
                    put(Home::Cell(Spot::new(j, *f, *c as u32)), &x, Some(j));
                }
            }
        }
        for n in l.names.iter() {
            put(Home::Name(n.name.as_str().into(), n.sheet.map(|h| Line::at(h as u32))), &n.formula, None);
        }
        for g in t.ghosts.iter() {
            if let Some(x) = &g.was.formula {
                put(Home::Cell(g.at), x, sheet_of(&g.at));
            }
        }
        for c in &t.list {
            if let What::Cell { at, was: Was { formula: Some(x), .. }, .. } = &c.what {
                put(Home::Was(c.id), x, sheet_of(at));
            }
        }
        if new.is_empty() {
            return Ok(());
        }
        t.room(new.len())?;
        let homes: std::collections::HashSet<Home> = new.iter().map(|k| k.home.clone()).collect();
        let kept = Arc::make_mut(&mut t.kept);
        kept.retain(|k| !homes.contains(&k.home));
        kept.append(&mut new);
        Ok(())
    }
    /// Before sheet `i` goes away.
    pub(crate) fn track_sheet_gone(&mut self, l: &mut Workbook, i: usize) -> R<()> {
        if self.untracked {
            return Ok(());
        }
        let Some(mut shared) = l.changes.take() else { return Ok(()) };
        let r = self.follow_gone(l, i, Arc::make_mut(&mut shared));
        l.changes = Some(shared);
        r
    }
    fn follow_gone(&mut self, l: &Workbook, i: usize, t: &mut Track) -> R<()> {
        let op = Op::Remove { before: l.sheets[..i].iter().map(|h| h.name.clone()).collect(), next: l.sheets.get(i + 1).map(|h| h.name.clone()).unwrap_or_default() };
        let at = Space { axis: Axis::Sheets, sheet: Line::default(), gone: 0 };
        let (mut act, mut id) = (Act::Drop, 0);
        if t.recording {
            let h = &l.sheets[i];
            t.room(h.num_cells() + 1)?;
            self.keep_formulas(l, t, i, &op, &|r| ends_in(r, Axis::Sheets, i, i as u32, 1))?;
            let area = Range { f0: 0, c0: 0, f1: crate::MAX_ROWS - 1, c1: crate::MAX_COLS - 1 };
            self.take_areas(l, i, &[area], Axis::Sheets, &op, t)?;
            t.weigh();
            t.room(1)?;
            (act, id) = (Act::Take, self.change_id(t, What::Delete(Deletion { axis: Axis::Sheets, sheet: Line::default(), at: Line::at(i as u32), tie: 0, n: 1, name: Some(h.name.as_str().into()) }))?);
        }
        t.rewrite(i, &l.sheets[i].name, &op);
        t.cut(Cut::one(at, act, i as u32, 1, id))?;
        Arc::make_mut(&mut t.names).remove(i);
        t.weigh();
        Ok(())
    }
    /// After anything that may have added, renamed or moved sheets.
    pub(crate) fn track_sheets(&mut self, l: &mut Workbook) -> R<()> {
        let same = |t: &Track| t.names.len() == l.sheets.len() && t.names.iter().zip(&l.sheets).all(|(n, h)| *n == h.name);
        if self.untracked || l.changes.as_ref().is_none_or(|t| same(t)) {
            return Ok(());
        }
        let Some(mut shared) = l.changes.take() else { return Ok(()) };
        let r = self.follow_sheets(l, Arc::make_mut(&mut shared));
        l.changes = Some(shared);
        r
    }
    fn follow_sheets(&mut self, l: &Workbook, t: &mut Track) -> R<()> {
        let now: Vec<String> = l.sheets.iter().map(|h| h.name.clone()).collect();
        let at = Space { axis: Axis::Sheets, sheet: Line::default(), gone: 0 };
        // One with another name.
        if now.len() == t.names.len() {
            let other: Vec<usize> = (0..now.len()).filter(|k| now[*k] != t.names[*k]).collect();
            if let [k] = other[..] {
                let old = t.names[k].clone();
                t.rewrite(k, &old, &Op::Rename(now[k].clone()));
                t.names = Arc::new(now);
                return Ok(());
            }
        }
        while let Some(k) = t.names.iter().position(|n| !now.contains(n)) {
            t.cut(Cut::one(at, Act::Drop, k as u32, 1, 0))?;
            Arc::make_mut(&mut t.names).remove(k);
        }
        for (k, n) in now.iter().enumerate() {
            if t.names.contains(n) {
                continue;
            }
            let k = k.min(t.names.len());
            t.cut(Cut::one(at, Act::Open, k as u32, 1, 0))?;
            Arc::make_mut(&mut t.names).insert(k, n.clone());
            if t.recording {
                t.room(1)?;
                self.change_id(t, What::Insert { axis: Axis::Sheets, sheet: Line::default(), spans: vec![Span { line: Line::at(k as u32), n: 1 }] })?;
            }
        }
        while t.names.len() > now.len() {
            let k = t.names.len() - 1;
            t.cut(Cut::one(at, Act::Drop, k as u32, 1, 0))?;
            Arc::make_mut(&mut t.names).pop();
        }
        if *t.names != now {
            let to: Vec<u32> = t.names.iter().map(|n| now.iter().position(|x| x == n).unwrap_or(0) as u32).collect();
            t.order_sheets(&to);
            t.names = Arc::new(now);
        }
        Ok(())
    }
}
/// The changes that a step added.
#[derive(Debug, Default)]
pub(crate) struct Grown {
    pub from: usize,
    /// Once undone.
    pub tail: Vec<Arc<Change>>,
    /// Those of the record then, and the number of its next change.
    pub authors: Arc<Vec<Arc<str>>>,
    pub next: u32,
    /// Its areas before the step or, once undone, after it; only if they changed.
    pub areas: Option<Arc<Vec<ranges::Area>>>,
}

/// Of their texts, and the cells of their arrays.
fn weight(v: &[Arc<Change>]) -> (usize, u64) {
    v.iter().fold((0, 0), |n, c| if let What::Cell { was, .. } = &c.what { (n.0 + was.weight(), n.1 + was.filled()) } else { n })
}

impl Track {
    /// Sheet `k` is now at `to[k]`.
    fn order_sheets(&mut self, to: &[u32]) {
        let line = |x: &mut Line| if x.gone == 0 { x.n = to.get(x.n as usize).copied().unwrap_or(x.n) };
        for c in &mut self.list {
            match &mut Arc::make_mut(c).what {
                What::Cell { at, .. } => line(&mut at.sheet),
                What::Insert { axis: Axis::Sheets, spans, .. } => {
                    let all: Vec<Span> = spans.iter().flat_map(|s| (0..s.n).map(|k| Span { line: Line { n: s.line.n + k, ..s.line }, n: 1 })).collect();
                    *spans = all;
                    spans.iter_mut().for_each(|s| line(&mut s.line));
                }
                What::Insert { sheet, .. } => line(sheet),
                // Before the same sheet as before.
                What::Delete(d) => line(if d.axis == Axis::Sheets { &mut d.at } else { &mut d.sheet }),
                What::Move(m) => {
                    line(&mut m.from.sheet);
                    line(&mut m.to.sheet);
                }
                What::Rejection => {}
            }
        }
        Arc::make_mut(&mut self.ghosts).iter_mut().for_each(|g| line(&mut g.at.sheet));
        Arc::make_mut(&mut self.looks).iter_mut().for_each(|x| line(&mut x.sheet));
        Arc::make_mut(&mut self.merged).iter_mut().for_each(|x| line(&mut x.rect.sheet));
        Arc::make_mut(&mut self.areas).iter_mut().for_each(|a| line(&mut a.sheet));
        for k in Arc::make_mut(&mut self.kept) {
            for p in &mut k.pieces {
                match p {
                    Piece::Ref(r) => line(&mut r.sheet),
                    Piece::Span(a, b, _) => {
                        line(a);
                        line(b);
                    }
                    Piece::Text(_) => {}
                }
            }
            match &mut k.home {
                Home::Cell(s) => line(&mut s.sheet),
                Home::Name(_, Some(h)) => line(h),
                _ => {}
            }
        }
        self.touched();
    }
}
impl Sheet {
    /// The format of a whole row.
    pub(crate) fn row_style(&self, f: u32) -> Option<u16> {
        self.rows.binary_search_by_key(&f, |r| r.num).ok().and_then(|k| self.rows[k].style())
    }
    pub(crate) fn column_style(&self, c: u32) -> Option<u16> {
        self.col_styles.iter().find(|e| c >= e.0 && c <= e.1).map(|e| e.2)
    }
    /// The last column with a width or a format of its own. One that goes up to the end is of all of them.
    fn columns_said(&self) -> u32 {
        self.width.list().map(|x| x.1 - 1).chain(self.col_styles.iter().map(|x| x.1)).max().unwrap_or(0).min(crate::MAX_COLS - 1)
    }
}
