//! Typing a table row by row: Tab goes to the next column and Enter to the row below, in the
//! column where the row was begun. With a range selected, both go around its cells.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Path {
    /// Column where the row was begun.
    Row(u32),
    Range(Range),
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Entry {
    sheet: usize,
    /// Where it left the cursor: anywhere else, it is over.
    at: (u32, u32),
    path: Path,
}

impl SheetView {
    fn entry_here(&self) -> Option<Path> {
        let s = self.est.get(self.idx)?;
        if s.anchor != s.cur {
            let r = range(s);
            return (s.others.is_empty() && !self.sheet()?.merged_at(r.f0, r.c0).is_some_and(|m| m == r)).then_some(Path::Range(r));
        }
        self.entry.filter(|e| e.sheet == self.idx && e.at == s.cur).map(|e| e.path)
    }
    /// The cursor goes to that cell. Elsewhere, the row or the range being typed is over, also if
    /// that cell is come back to.
    pub(super) fn leave_entry(&mut self, to: (u32, u32)) {
        self.entry = self.entry.filter(|e| e.sheet == self.idx && e.at == to);
    }
    /// A cell of the selection starts being typed: the rest of a selected range comes after it.
    pub fn begin_entry(&mut self, at: (u32, u32)) {
        let (ranges, h) = (self.selections(), self.sheet());
        let one = |r: &Range| (r.f0, r.c0) == (r.f1, r.c1) || h.as_ref().is_some_and(|h| h.merged_at(r.f0, r.c0) == Some(*r));
        self.typed_over = if ranges.iter().all(one) || !ranges.iter().any(|r| r.contains(at.0, at.1)) { vec![] } else { ranges };
        self.entry = self.entry_here().map(|path| Entry { sheet: self.idx, at, path });
    }
    /// In a protected sheet, the next cell that can be filled in: by rows, or by columns with
    /// `down`. After the last one comes the first.
    fn next_unlocked(&self, down: bool, back: bool) -> Option<(u32, u32)> {
        let h = self.sheet().filter(|h| h.protected)?;
        let key = |f: u32, c: u32| if down { (c, f) } else { (f, c) };
        let cur = self.est.get(self.idx)?.cur;
        let now = key(cur.0, cur.1);
        let all = Range { f0: 0, c0: 0, f1: MAX_ROWS - 1, c1: MAX_COLS - 1 };
        let (mut near, mut wrapped) = (None::<(u32, u32)>, None::<(u32, u32)>);
        for (f, x) in h.in_range(all) {
            let c = x.col as u32;
            if !self.workbook.is_open_as(&h, f, c, x.style) || h.width.size(c) == 0. || h.height.size(f) == 0. {
                continue;
            }
            let k = key(f, c);
            let before = |a: Option<(u32, u32)>| a.is_none_or(|a| if back { k > a } else { k < a });
            let (first, next) = (before(wrapped), (if back { k < now } else { k > now }) && before(near));
            // Of a merged range, only its corner. Looked at last: it goes through all of them.
            if !first && !next || h.merged_at(f, c).is_some_and(|m| (m.f0, m.c0) != (f, c)) {
                continue;
            }
            if first {
                wrapped = Some(k);
            }
            if next {
                near = Some(k);
            }
        }
        near.or(wrapped).map(|k| key(k.0, k.1))
    }
    /// The next row with a cell to fill in in that column.
    fn unlocked_below(&self, row: u32, c: u32) -> Option<u32> {
        let h = self.sheet()?;
        let column = Range { f0: row + 1, f1: MAX_ROWS - 1, c0: c, c1: c };
        let found = h.in_range(column).find(|(f, x)| self.workbook.is_open_as(&h, *f, c, x.style) && h.height.size(*f) > 0. && h.merged_at(*f, c).is_none_or(|m| (m.f0, m.c0) == (*f, c)));
        found.map(|x| x.0)
    }
    /// Enter (`down`) or Tab, backwards with Shift.
    pub fn advance(&mut self, down: bool, back: bool) {
        let d = if back { -1 } else { 1 };
        let here = self.entry_here();
        if let Some((f, c)) = self.next_unlocked(down, back).filter(|_| !matches!(here, Some(Path::Range(_)))) {
            let (row, col) = self.est[self.idx].cur;
            // After filling in a row with Tab, Enter begins the next one where that one began.
            let begun = if let Some(Path::Row(c)) = here { c } else { col };
            let below = (down && !back && here.is_some()).then(|| self.unlocked_below(row, begun)).flatten();
            let (f, c) = below.map_or((f, c), |f| (f, begun));
            self.set_cursor(f, c, false);
            self.entry = (!down && f == row).then_some(Entry { sheet: self.idx, at: (f, c), path: Path::Row(begun.min(c)) });
            return;
        }
        let path = match here {
            Some(Path::Range(r)) => {
                let a = self.est[self.idx].anchor;
                let (h, w) = ((r.f1 - r.f0 + 1) as i64, (r.c1 - r.c0 + 1) as i64);
                let (f, c) = ((a.0.clamp(r.f0, r.f1) - r.f0) as i64, (a.1.clamp(r.c0, r.c1) - r.c0) as i64);
                let i = (if down { c * h + f } else { f * w + c } + d).rem_euclid(h * w);
                let (f, c) = if down { (i % h, i / h) } else { (i / w, i % w) };
                self.set_cursor(r.f0 + f as u32, r.c0 + c as u32, false);
                here
            }
            Some(Path::Row(c)) if down => {
                self.move_to(d, 0, false, false);
                let f = self.est[self.idx].cur.0;
                self.set_cursor(f, c, false);
                None
            }
            _ if down => {
                self.move_to(d, 0, false, false);
                None
            }
            _ => {
                let from = self.est[self.idx].cur.1;
                self.move_to(0, d, false, false);
                let from = if let Some(Path::Row(c)) = here { c } else { from };
                Some(Path::Row(from.min(self.est[self.idx].cur.1)))
            }
        };
        let at = self.est[self.idx].cur;
        self.entry = path.map(|path| Entry { sheet: self.idx, at, path });
    }
}

/// Cells whose text is measured when widening columns, at most; beyond them, only the greatest and the least
/// number of each column and format.
const MAX_MEASURED: usize = 5000;
/// A longer title does not widen its column any more.
const MAX_TITLE: f32 = 240.;

/// The digits before the decimals of a number, with its sign, that a cell without a format shows whole: up to eleven.
/// Longer ones, and the decimals, are shortened to what fits, as in Excel.
fn digits(n: f64) -> Option<u32> {
    let n = n.round();
    (n.abs() < 1e11).then(|| (n.abs() as u64).checked_ilog10().unwrap_or(0) + 1 + (n < 0.) as u32)
}
/// Whether a text is a number that is not to be calculated with, such as an account or a card: one that is cut looks
/// like another.
fn is_code(s: &str) -> bool {
    let digits = s.bytes().filter(u8::is_ascii_digit).count();
    s.len() <= 40 && digits >= 6 && 2 * digits >= s.len() && s.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_uppercase() || matches!(b, b' ' | b'-' | b'.' | b'/'))
}
impl SheetView {
    /// Widths for the columns whose numbers would be shown as `###`, or as 6,1E+08, in these ranges. Only for
    /// columns with the default width: the ones set by a person stay as they are.
    pub fn grow_columns(&mut self, i: usize, ranges: &[Range], f: &mut Fonts) -> Vec<(u32, u32, f32)> {
        let Some(h) = self.workbook.sheets.get(i).cloned() else { return vec![] };
        let l = &self.workbook;
        let mut v: Vec<(u32, u32, f32)> = vec![];
        let mut first = vec![];
        let mut whole: HashMap<(u16, u16), (u32, u32, spreadsheet::Cell)> = HashMap::new();
        let mut ends: HashMap<(u16, u16), [(f64, u32, spreadsheet::Cell); 2]> = HashMap::new();
        // Accounts and codes that are kept as texts.
        let (mut codes, mut looked) = (vec![], 0);
        // What is written may cover the one before, too.
        for r in ranges.iter().filter(|r| r.c0 > 0) {
            // Going through the rows costs also where there is nothing.
            let near = Range { c0: r.c0 - 1, c1: r.c0 - 1, f1: r.f1.min(r.f0.saturating_add(MAX_MEASURED as u32)), ..*r };
            for (fi, x) in h.in_range(near) {
                if matches!(x.kind, Kind::SharedStr | Kind::Inline) && is_code(l.raw(&h, x)) {
                    codes.push((fi, x.col as u32));
                }
            }
        }
        for r in ranges {
            for (fi, x) in h.in_range(*r) {
                if x.kind != Kind::Num {
                    if looked < MAX_MEASURED && matches!(x.kind, Kind::SharedStr | Kind::Inline) {
                        looked += 1;
                        if is_code(l.raw(&h, x)) {
                            codes.push((fi, x.col as u32));
                        }
                    }
                    continue;
                }
                if l.styles.format(x.style).is_general() {
                    // All those with as many digits are as wide.
                    let Some(n) = l.number(x).and_then(digits) else { continue };
                    let k = (x.col, x.style);
                    if whole.get(&k).is_none_or(|e| n > e.0) && h.merged_at(fi, x.col as u32).is_none() {
                        whole.insert(k, (n, fi, *x));
                    }
                    continue;
                }
                if first.len() < MAX_MEASURED {
                    first.push((fi, *x));
                    continue;
                }
                let Some(n) = l.number(x) else { continue };
                let e = ends.entry((x.col, x.style)).or_insert([(n, fi, *x); 2]);
                if n < e[0].0 {
                    e[0] = (n, fi, *x);
                }
                if n > e[1].0 {
                    e[1] = (n, fi, *x);
                }
            }
        }
        first.extend(whole.into_values().map(|x| (x.1, x.2)));
        first.extend(ends.into_values().flatten().map(|x| (x.1, x.2)));
        for (fi, x) in &first {
            let fi = *fi;
            let (c, e) = (x.col as u32, l.styles.style(x.style));
            let now = h.width.size(c) as f32;
            if now == 0. || h.holds_width(c) {
                continue;
            }
            if e.shrink || e.rotation != 0 || h.merged_at(fi, c).is_some() {
                continue;
            }
            let t = l.text(&h, x);
            if t.number.is_none() {
                continue;
            }
            let fu = l.styles.font(e);
            let face = f.find(&fu.name, fu.bold, fu.italic);
            let (text, around) = (f.width(&face, &t.formatted.text) * fu.size * 96. / 72., 7. + e.indent as f32 * 9.);
            // The decimals of one without a format may go, but not what is before them: it would be 5,87E+09.
            let short = l.number(x).filter(|n| n.fract() != 0. && l.styles.format(x.style).is_general());
            let least = short.map_or(text, |n| f.width(&face, &ooxml::format::general(n.round(), 11)) * fu.size * 96. / 72.);
            if (least + around).ceil() <= now {
                continue;
            }
            let w = (text * super::OTHER_LETTERS + around).ceil();
            match v.iter_mut().find(|x| x.0 == c) {
                Some(x) => x.2 = x.2.max(w),
                None => v.push((c, c, w)),
            }
        }
        for x in self.grow_texts(i, &codes, f) {
            match v.iter_mut().find(|y| y.0 == x.0) {
                Some(y) => y.2 = y.2.max(x.2),
                None => v.push(x),
            }
        }
        self.grown.extend(v.iter().map(|x| (i, x.0)));
        v
    }
    /// Widths for the columns whose title does not fit beside the filter button of row `r.f0`,
    /// up to [`MAX_TITLE`].
    pub fn grow_titles(&mut self, i: usize, r: Range, f: &mut Fonts) -> Vec<(u32, u32, f32)> {
        let Some(h) = self.workbook.sheets.get(i) else { return vec![] };
        let l = &self.workbook;
        let mut v = vec![];
        for (fi, x) in h.in_range(Range { f1: r.f0, ..r }).filter(|x| x.1.kind != Kind::Blank).take(MAX_MEASURED) {
            let (c, e) = (x.col as u32, l.styles.style(x.style));
            let now = h.width.size(c) as f32;
            if e.shrink || e.wrap_text || e.rotation != 0 || h.merged_at(fi, c).is_some() {
                continue;
            }
            let fu = l.styles.font(e);
            let table = super::table(l, h, fi, c).is_some_and(|t| t.bold);
            let face = f.find(&fu.name, fu.bold || table, fu.italic);
            let text = l.text(h, x).formatted.text;
            let needed = text.lines().take(50).map(|s| f.width(&face, s)).fold(0f32, f32::max);
            let text = needed * fu.size * 96. / 72. + 7. + e.indent as f32 * 9.;
            let w = (text + super::FILTER_ROOM).ceil().min(MAX_TITLE);
            // A width somebody chose stays, unless the title was read whole before the button came.
            let ours = now == h.width.default as f32 || self.grown.contains(&(i, c));
            if w > now && (ours || text <= now + 1.) {
                v.push((c, c, w));
            }
        }
        self.grown.extend(v.iter().map(|x| (i, x.0)));
        v
    }
    /// Widths for the columns whose texts in those cells are cut by what the next one has, up to [`MAX_TITLE`].
    pub fn grow_texts(&mut self, i: usize, cells: &[(u32, u32)], f: &mut Fonts) -> Vec<(u32, u32, f32)> {
        let Some(h) = self.workbook.sheets.get(i) else { return vec![] };
        let l = &self.workbook;
        let mut v: Vec<(u32, u32, f32)> = vec![];
        // Of those of a column with the same format, how many were measured and the longest one.
        let mut done: HashMap<(u32, u16), (usize, usize)> = HashMap::new();
        for (fi, c) in cells.iter().copied().take(MAX_MEASURED) {
            let Some(x) = h.cell(fi, c) else { continue };
            let (e, now) = (l.styles.style(x.style), h.width.size(c) as f32);
            let next = h.cell(fi, c + 1).is_some_and(|x| x.kind != Kind::Blank);
            if now == 0. || !next || h.holds_width(c) || e.shrink || e.wrap_text || e.rotation != 0 || h.merged_at(fi, c).is_some() {
                continue;
            }
            // After some, only a longer one is likely to be wider: a list of accounts has thousands that measure the same.
            let (times, longest) = done.entry((c, x.style)).or_default();
            let long = l.raw(h, x).len();
            if *times >= 50 && long <= *longest {
                continue;
            }
            (*times, *longest) = (*times + 1, long.max(*longest));
            let fu = l.styles.font(e);
            let face = f.find(&fu.name, fu.bold, fu.italic);
            let text = f.width(&face, &l.text(h, x).formatted.text) * fu.size * 96. / 72.;
            let w = (text * super::OTHER_LETTERS + 7. + e.indent as f32 * 9.).ceil().min(MAX_TITLE);
            if w <= now {
                continue;
            }
            match v.iter_mut().find(|x| x.0 == c) {
                Some(x) => x.2 = x.2.max(w),
                None => v.push((c, c, w)),
            }
        }
        self.grown.extend(v.iter().map(|x| (i, x.0)));
        v
    }
}
