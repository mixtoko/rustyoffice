//! Writing a CSV that was opened: each row and column is paired with the one it was in the file,
//! wherever it is now, and the fields that still say the same keep their own letters. A wrong pair
//! only costs those letters: what is written always is what the cell holds.
use crate::csv::{encode, not_utf8, Code, Origin};
use crate::csv_values::{same, shown, value_of, Formats};
use crate::{Kind, Sheet, Workbook};
use std::collections::HashMap;

const NONE: u32 = u32::MAX;

fn mix(h: u64, x: u64) -> u64 {
    (h.rotate_left(5) ^ x).wrapping_mul(0x517c_c1b7_2722_0a95)
}
fn text_hash(t: &str) -> u64 {
    let mut c = t.as_bytes().chunks_exact(8);
    let h = c.by_ref().fold(t.len() as u64, |h, b| mix(h, u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])));
    let h = c.remainder().iter().fold(h, |h, b| mix(h, *b as u64));
    mix(h, 0x9E37)
}
fn number_hash(n: f64) -> u64 {
    mix(0x6E75, n.to_bits())
}
/// What a column is known by: its title and all its values, in any order.
#[derive(Clone, Copy, Default)]
struct Known {
    title: u64,
    bag: u64,
}

/// For each thing of now, the one of before with the same key that is still free, better if it follows
/// the previous one; what is left between two pairs goes together.
fn pair(now: &[u64], before: &[u64], first: u32, pairs: &mut [u32], free: &mut [bool]) {
    let mut places: HashMap<u64, (u32, u32)> = HashMap::with_capacity(before.len());
    // A list of positions per key: where it starts, and what follows each one.
    let mut next = vec![NONE; before.len()];
    for (i, k) in before.iter().enumerate().rev().filter(|x| *x.1 != 0) {
        let e = places.entry(*k).or_insert((NONE, 0));
        next[i] = e.0;
        *e = (i as u32, e.1 + 1);
    }
    let mut last = first;
    for (i, k) in now.iter().enumerate() {
        if pairs[i] != NONE {
            last = pairs[i].wrapping_add(1);
            continue;
        }
        if *k == 0 {
            continue;
        }
        let at = if before.get(last as usize) == Some(k) && free[last as usize] {
            last
        } else if let Some(e) = places.get_mut(k) {
            while e.0 != NONE && !free[e.0 as usize] {
                e.0 = next[e.0 as usize];
            }
            e.0
        } else {
            NONE
        };
        if at != NONE {
            (pairs[i], free[at as usize]) = (at, false);
            last = at + 1;
        }
    }
}
/// Those without a pair take the one next to that of their neighbour.
fn fill_between(pairs: &mut [u32], free: &mut [bool]) {
    let mut last = 0;
    for p in pairs.iter_mut() {
        if *p == NONE && free.get(last as usize) == Some(&true) {
            (*p, free[last as usize]) = (last, false);
        }
        last = if *p == NONE { NONE } else { *p + 1 };
    }
    let mut last = free.len() as u32;
    for p in pairs.iter_mut().rev() {
        if *p == NONE && last != NONE && last > 0 && free[last as usize - 1] {
            (*p, free[last as usize - 1]) = (last - 1, false);
        }
        last = *p;
    }
}

/// Fields a file may have when its lines are written as wide as each other, unless it had many.
pub(crate) const MAX_FIELDS: usize = 20_000_000;

struct Writer<'a> {
    origin: &'a Origin,
    l: &'a Workbook,
    h: &'a Sheet,
    /// Where each line of the file starts and ends, without its break.
    lines: Vec<(usize, usize)>,
    /// Lines up to the last one with something, and columns likewise.
    tall: usize,
    wide: usize,
    /// Fields of the longest line, and whether all of them have as many.
    full: usize,
    even: bool,
    /// Every field with something comes between quotes, or every text does.
    quoted: bool,
    texts_quoted: bool,
    /// Rows and columns with something now.
    rows: usize,
    cols: usize,
    /// The lines that say what the row of their number does, each field in its column.
    kept: Vec<bool>,
}

impl<'a> Writer<'a> {
    fn new(origin: &'a Origin, l: &'a Workbook, n: usize) -> Writer<'a> {
        let h = &*l.sheets[n];
        let mut w = Writer { origin, l, h, lines: vec![], tall: 0, wide: 0, full: 0, even: true, quoted: true, texts_quoted: true, rows: 0, cols: 0, kept: vec![] };
        for f in 0..h.used.0 {
            let c = w.last(f);
            if c > 0 {
                (w.rows, w.cols) = (f as usize + 1, w.cols.max(c));
            }
        }
        let mut formats = Formats::default();
        let (b, mut i, mut old) = (origin.s.as_bytes(), origin.begin(), vec![]);
        while i < b.len() {
            let end = origin.line(i, &mut old);
            let used = old.iter().rposition(|t| !matches!(*t, "" | "\"\"")).map_or(0, |c| c + 1);
            // Compared here, with its fields already at hand: most of the time everything is where it was.
            let r = w.lines.len();
            w.kept.push(r < w.rows && w.says(r as u32, &old, &mut formats));
            w.lines.push((i, end));
            if used > 0 {
                w.tall = w.lines.len();
            }
            if used > 0 || old.len() > 1 {
                w.even &= w.full == 0 || w.full == old.len();
                w.full = w.full.max(old.len());
            }
            w.wide = w.wide.max(used);
            if w.lines.len() <= 100 {
                for t in old.iter().filter(|t| !t.is_empty() && !t.starts_with('"')) {
                    w.quoted = false;
                    w.texts_quoted = w.texts_quoted && value_of(t, origin.mark).is_some();
                }
            }
            i = end + 1;
        }
        w.quoted &= w.tall > 0;
        // Of a file with only figures nothing is known.
        w.texts_quoted &= w.tall > 0 && origin.s[origin.begin()..].contains('"');
        w.kept.truncate(w.tall);
        // Something typed at the far corner of the sheet does not make every line as wide as it.
        w.even &= w.rows.saturating_mul(w.cols) <= MAX_FIELDS.max(w.tall.saturating_mul(w.full).saturating_mul(4));
        w
    }
    /// Whether row `f` still says what these fields did.
    fn says(&self, f: u32, old: &[&str], formats: &mut Formats) -> bool {
        let mut cells = self.h.row(f).iter().peekable();
        old.iter().enumerate().all(|(c, t)| {
            let x = cells.next_if(|x| x.col as usize == c);
            if t.is_empty() { x.is_none_or(|x| x.kind == Kind::Blank) } else { same(self.l, self.h, f, x, &crate::csv::unquoted(t), self.origin.mark, formats) }
        }) && cells.all(|x| x.kind == Kind::Blank)
    }
    /// Columns up to the last one with something in a row.
    fn last(&self, f: u32) -> usize {
        self.h.row(f).iter().rfind(|c| c.kind != Kind::Blank).map_or(0, |c| c.col as usize + 1)
    }
    /// The fields of line `r` with something, by column.
    fn old_hashes(&self, r: usize, old: &mut Vec<&'a str>, mut f: impl FnMut(usize, u64)) {
        self.origin.line(self.lines[r].0, old);
        for (c, t) in old.iter().enumerate().filter(|x| !x.1.is_empty()) {
            let t = crate::csv::unquoted(t);
            if !t.is_empty() {
                f(c, value_of(&t, self.origin.mark).map_or_else(|| text_hash(&t), |v| number_hash(v.0)));
            }
        }
    }
    fn new_hashes(&self, r: usize, mut f: impl FnMut(usize, u64)) {
        for x in self.h.row(r as u32).iter().filter(|x| x.kind != Kind::Blank) {
            f(x.col as usize, if x.kind == Kind::Num { number_hash(f64::from_bits(x.datum)) } else { text_hash(&self.l.visible(self.h, r as u32, x.col as u32)) });
        }
    }
    /// The column each one was, by its values and then by its title.
    fn columns(&self) -> Vec<u32> {
        let (mut now, mut was) = (vec![Known::default(); self.cols], vec![Known::default(); self.wide]);
        let add = |k: &mut Known, r: usize, h: u64| {
            if r == 0 { k.title = h } else { k.bag = k.bag.wrapping_add(h) }
        };
        let mut old = vec![];
        for r in 0..self.tall {
            self.old_hashes(r, &mut old, |c, h| add(&mut was[c], r, h));
        }
        for r in 0..self.rows {
            self.new_hashes(r, |c, h| add(&mut now[c], r, h));
        }
        let (mut pairs, mut free) = (vec![NONE; self.cols], vec![true; self.wide]);
        let by = |v: &[Known], f: fn(&Known) -> u64| v.iter().map(f).collect::<Vec<u64>>();
        for key in [|k: &Known| if k.bag == 0 { 0 } else { mix(k.title, k.bag) }, |k: &Known| k.bag, |k: &Known| k.title] as [fn(&Known) -> u64; 3] {
            pair(&by(&now, key), &by(&was, key), 0, &mut pairs, &mut free);
        }
        fill_between(&mut pairs, &mut free);
        pairs
    }
    /// The line each row was, for those from `from` to `to`; the rest stay where they were.
    fn pair_rows(&self, cols: &[u32], from: usize, now_to: usize, old_to: usize) -> Vec<u32> {
        let mut to = vec![NONE; self.wide];
        cols.iter().enumerate().filter(|x| *x.1 != NONE).for_each(|(j, i)| to[*i as usize] = j as u32);
        let (mut now, mut was, mut old) = (vec![0u64; now_to - from], vec![0u64; old_to - from], vec![]);
        for (r, k) in was.iter_mut().enumerate() {
            self.old_hashes(from + r, &mut old, |c, h| {
                if let Some(c) = to.get(c).filter(|c| **c != NONE) {
                    *k = k.wrapping_add(mix(h, *c as u64));
                }
            });
        }
        for (r, k) in now.iter_mut().enumerate() {
            self.new_hashes(from + r, |c, h| {
                if cols.get(c).is_some_and(|i| *i != NONE) {
                    *k = k.wrapping_add(mix(h, c as u64));
                }
            });
        }
        let (mut pairs, mut free) = (vec![NONE; now.len()], vec![true; was.len()]);
        pair(&now, &was, 0, &mut pairs, &mut free);
        fill_between(&mut pairs, &mut free);
        let end = self.tall.saturating_sub(old_to);
        (0..from as u32).chain(pairs.into_iter().map(|p| if p == NONE { NONE } else { p + from as u32 })).chain((0..end).map(|i| (old_to + i) as u32)).collect()
    }
    fn write(&self) -> String {
        let s = &self.origin.s;
        let mut old: Vec<&str> = vec![];
        let mut formats = Formats::default();
        // What differs is only looked for elsewhere if it is more than a row.
        let none = vec![false; if self.cols == self.wide { 0 } else { self.tall }];
        let kept = if self.cols == self.wide { &self.kept } else { &none };
        let both = self.tall.min(self.rows);
        let from = kept.iter().take(both).position(|k| !k).unwrap_or(both);
        let one_each = self.tall == self.rows && self.cols == self.wide;
        let to = if one_each { kept.iter().rposition(|k| !k).map_or(from, |i| i + 1) } else { usize::MAX };
        let same_place = one_each && to - from <= 1;
        let cols: Vec<u32> = if self.cols == self.wide && (same_place || from > 0) { (0..self.cols as u32).collect() } else { self.columns() };
        let rows = if same_place { (0..self.rows as u32).collect() } else { self.pair_rows(&cols, from, to.min(self.rows), to.min(self.tall)) };
        let tail = self.full.saturating_sub(self.wide);
        let mut o = String::with_capacity(s.len() + 1024);
        o.push_str(&s[..self.origin.begin()]);
        // An empty row between others is as wide as them; past the end it is only a line.
        let inside = rows.iter().rposition(|r| *r != NONE).unwrap_or(0);
        let mut open = false;
        for (f, r) in rows.iter().enumerate() {
            // The last line of the file may have no break, and it may not be the last one now.
            if std::mem::take(&mut open) {
                o.push_str(self.origin.brk);
            }
            let Some(&(i, end)) = self.lines.get(*r as usize) else {
                let last = self.last(f as u32);
                self.row(f as u32, &[], &cols, if self.even && (last > 0 || f < inside) { last.max(self.cols + tail) } else { last }, &mut formats, &mut o);
                o.push_str(self.origin.brk);
                continue;
            };
            if *r as usize == f && kept[f] {
                o.push_str(&s[i..end]);
            } else {
                self.origin.line(i, &mut old);
                let end_at = |k: usize| if k > self.wide { self.cols + k - self.wide } else { cols.iter().rposition(|i| (*i as usize) < k).map_or(0, |j| j + 1) };
                let blank = old.len() == 1 && old[0].is_empty();
                let last = self.last(f as u32);
                let n = if self.even && !(blank && last == 0) { self.cols + tail } else { end_at(old.len()) };
                self.row(f as u32, &old, &cols, last.max(n), &mut formats, &mut o);
                o.push_str(if s[i..end].ends_with('\r') { "\r" } else { "" });
            }
            open = end >= s.len();
            o.push_str(if open { "" } else { "\n" });
        }
        // The empty lines at the end stay.
        for (i, end) in &self.lines[self.tall..] {
            if std::mem::take(&mut open) {
                o.push_str(self.origin.brk);
            }
            o.push_str(&s[*i..(end + 1).min(s.len())]);
        }
        // One whose last line had no break still has none, whichever is the last now.
        if !s.is_empty() && !s.ends_with('\n') && o.ends_with('\n') {
            o.truncate(o.len() - if o.ends_with("\r\n") { 2 } else { 1 });
        }
        o
    }
    fn row(&self, f: u32, old: &[&str], cols: &[u32], n: usize, formats: &mut Formats, o: &mut String) {
        let (h, sep, mark) = (self.h, self.origin.sep as char, self.origin.mark);
        for c in 0..n {
            if c > 0 {
                o.push(sep);
            }
            let x = h.cell(f, c as u32);
            // Past the columns with something, there are only empty fields.
            let was = cols.get(c).and_then(|i| old.get(*i as usize));
            if let Some(t) = was.filter(|t| same(self.l, h, f, x, &crate::csv::unquoted(t), mark, formats)) {
                o.push_str(t);
                continue;
            }
            let t = if x.is_some() { shown(self.l, h, f, c as u32, mark) } else { String::new() };
            let text = x.is_some_and(|x| x.kind != Kind::Num);
            let quoted = self.quoted || text && (self.texts_quoted || was.is_some_and(|t| t.starts_with('"')));
            if quoted && !t.is_empty() || t.contains([sep, '"', '\n', '\r']) || n == 1 && t.contains(crate::csv::SEPARATORS) || t.starts_with(' ') || t.ends_with(' ') {
                *o += &format!("\"{}\"", t.replace('"', "\"\""));
            } else {
                o.push_str(&t);
            }
        }
    }
}

impl Origin {
    /// The file with sheet `n` as it is now: what has not changed keeps its own letters.
    pub fn write(&self, l: &Workbook, n: usize) -> Vec<u8> {
        let mut o = Writer::new(self, l, n).write();
        if self.old_mac {
            o = o.replace('\n', "\r");
        }
        match self.code {
            Code::Bytes(code) => {
                // What is left may no longer say its encoding: it would open with other letters.
                if let Some(v) = o.chars().map(|c| encode(c, code)).collect::<Option<Vec<u8>>>().filter(|v| o.is_ascii() || not_utf8(v) == code || crate::csv::decode_with(v, not_utf8(v)) == crate::csv::decode_with(v, code)) {
                    return v;
                }
                // There are letters that do not fit in the previous encoding.
                [&[0xEF, 0xBB, 0xBF], o.as_bytes()].concat()
            }
            Code::Utf8(false) => o.into_bytes(),
            Code::Utf8(true) => [&[0xEF, 0xBB, 0xBF], o.as_bytes()].concat(),
            Code::Utf16(le) => {
                let u = |x: u16| if le { x.to_le_bytes() } else { x.to_be_bytes() };
                std::iter::once(0xFEFF).chain(o.encode_utf16()).flat_map(u).collect()
            }
        }
    }
}

#[cfg(test)]
#[path = "csv_save_tests.rs"]
mod tests;
