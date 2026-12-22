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
    /// A cell of the selection starts being typed: the rest of a selected range comes after it.
    pub fn begin_entry(&mut self, at: (u32, u32)) {
        self.entry = self.entry_here().map(|path| Entry { sheet: self.idx, at, path });
    }
    /// Enter (`down`) or Tab, backwards with Shift.
    pub fn advance(&mut self, down: bool, back: bool) {
        let d = if back { -1 } else { 1 };
        let here = self.entry_here();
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

/// Cells looked at when widening columns, at most.
const MAX_MEASURED: usize = 5000;

impl SheetView {
    /// Widths for the columns whose numbers would be shown as `###` in these ranges. Only for
    /// columns with the default width: the ones set by a person stay as they are.
    pub fn grow_columns(&mut self, i: usize, ranges: &[Range], f: &mut Fonts) -> Vec<(u32, u32, f32)> {
        let Some(h) = self.workbook.sheets.get(i).cloned() else { return vec![] };
        let l = &self.workbook;
        let mut v: Vec<(u32, u32, f32)> = vec![];
        for (fi, x) in ranges.iter().flat_map(|r| h.in_range(*r)).filter(|x| x.1.kind != Kind::Blank).take(MAX_MEASURED) {
            let (c, e) = (x.col as u32, l.styles.style(x.style));
            let now = h.width.size(c) as f32;
            if e.shrink || e.rotation != 0 || l.styles.format(x.style).is_general() || now != h.width.default as f32 && !self.grown.contains(&(i, c)) || h.merged_at(fi, c).is_some() {
                continue;
            }
            let t = l.text(&h, x);
            if t.number.is_none() {
                continue;
            }
            let fu = l.styles.font(e);
            let face = f.find(&fu.name, fu.bold, fu.italic);
            let w = (f.width(&face, &t.formatted.text) * fu.size * 96. / 72. + 7. + e.indent as f32 * 9.).ceil();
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
