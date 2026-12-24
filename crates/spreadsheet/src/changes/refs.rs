//! What a formula reads, as lines: they follow deletions and moves, and give the formula back.
use super::{Axis, Line, Spot, Track, What};
use crate::functions::{quote_sheet, tokens, Token};
use crate::parse::{read_ref, sheet_name};
use crate::{letters, Range, MAX_COLS, MAX_ROWS};

/// The sheet of what is lost for good.
pub(super) const DEAD: Line = Line { gone: u32::MAX, n: 0 };
/// The line of now that follows each deletion, with whatever others are around it.
pub(super) type Tops = std::collections::HashMap<u32, u32>;

#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Piece {
    Text(Box<str>),
    Ref(Ref),
    /// The same cells of several sheets: the first and the last one, and how it was written.
    Span(Line, Line, Box<str>),
}
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Ref {
    pub sheet: Line,
    /// First and last. None for whole columns.
    pub rows: Option<(Line, Line)>,
    pub cols: Option<(Line, Line)>,
    /// It is of the cells that this move covered.
    pub stay: Vec<u32>,
    /// Its sheet as it was written, with its mark, if it was.
    pub named: Option<Box<str>>,
    /// It has two corners.
    pub two: bool,
    /// `$` of column and row, of each corner; and whether the first one is the last row, or column.
    pub marks: [bool; 4],
    pub turned: (bool, bool),
}
impl Ref {
    /// With its ends crossed, it is of nothing. Nobody reads the lines of one of those, but they have to be some.
    pub(super) fn settle(&mut self) {
        if [self.rows, self.cols].into_iter().flatten().any(|(a, b)| a.gone == b.gone && a.n > b.n) {
            self.sheet = DEAD;
        }
        if self.sheet == DEAD {
            [&mut self.rows, &mut self.cols].into_iter().flatten().for_each(|x| x.1 = x.0);
        }
    }
    /// The cells it reads, if they are all there.
    pub(super) fn now(&self) -> Option<(usize, Range)> {
        let side = |x: Option<(Line, Line)>, max: u32| match x {
            None => Some((0, max - 1)),
            Some((a, b)) => (a.gone == 0 && b.gone == 0).then_some((a.n, b.n)),
        };
        let ((f0, f1), (c0, c1)) = (side(self.rows, MAX_ROWS)?, side(self.cols, MAX_COLS)?);
        (self.sheet.gone == 0).then_some((self.sheet.n as usize, Range { f0, f1, c0, c1 }))
    }
    pub(super) fn sent(&mut self, sheet: usize, df: i64, dc: i64) {
        self.sheet = Line::at(sheet as u32);
        for (x, d) in [(&mut self.rows, df), (&mut self.cols, dc)] {
            if let Some((a, b)) = x {
                (a.n, b.n) = ((a.n as i64 + d) as u32, (b.n as i64 + d) as u32);
            }
        }
    }
    pub(super) fn any_gone(&self) -> bool {
        let gone = |x: Option<(Line, Line)>| x.is_some_and(|(a, b)| a.gone != 0 || b.gone != 0);
        self.sheet.gone != 0 || gone(self.rows) || gone(self.cols)
    }
}

/// `None` if it cannot be taken apart, or there is nothing to follow.
pub(super) fn parse(t: &str, home: Option<usize>, names: &[String]) -> Option<Vec<Piece>> {
    let v = tokens(t);
    let (mut o, mut text) = (vec![], String::new());
    let mut i = 0;
    let mut any = false;
    while i < v.len() {
        if let Some((a, b, n)) = crate::sheet_span::span(&v, i) {
            let line = |n: &str| names.iter().position(|x| x.to_lowercase() == n.to_lowercase()).map(|k| Line::at(k as u32));
            let raw: String = v[i..i + n].iter().map(|x| x.text()).collect();
            let cells = i + n + read_ref(&v, i + n).map_or(0, |r| r.2);
            if !text.is_empty() {
                o.push(Piece::Text(std::mem::take(&mut text).into()));
            }
            match (line(&a), line(&b)) {
                (Some(a), Some(b)) => o.push(Piece::Span(a, b, raw.into())),
                _ => text.push_str(&raw),
            }
            any = true;
            v[i + n..cells].iter().for_each(|x| text.push_str(x.text()));
            i = cells;
            continue;
        }
        let mut k = i;
        let mut sheet = home.map(|h| (h, None));
        if let Token::Ident(t) = &v[i] {
            if t.ends_with('!') {
                let n = sheet_name(t).to_lowercase();
                sheet = names.iter().position(|x| x.to_lowercase() == n).map(|h| (h, Some(Box::from(&**t))));
                k += 1;
            }
        }
        let read = read_ref(&v, k).filter(|_| v.get(k + 1) != Some(&Token::Op("(")));
        let Some((a, b, n)) = read else {
            text.push_str(v[i].text());
            i += 1;
            continue;
        };
        let Some((h, named)) = sheet else {
            v[i..k + n].iter().for_each(|x| text.push_str(x.text()));
            i = k + n;
            continue;
        };
        any = true;
        if !text.is_empty() {
            o.push(Piece::Text(std::mem::take(&mut text).into()));
        }
        let pair = |x: u32, y: u32, max: u32| (n != 3 || x.min(y) != 0 || x.max(y) != max - 1).then_some((Line::at(x.min(y)), Line::at(x.max(y))));
        o.push(Piece::Ref(Ref { sheet: Line::at(h as u32), rows: pair(a.2, b.2, MAX_ROWS), cols: pair(a.0, b.0, MAX_COLS), stay: vec![], named, two: n == 3, marks: [a.1, a.3, b.1, b.3], turned: (a.2 > b.2, a.0 > b.0) }));
        i = k + n;
    }
    if !text.is_empty() {
        o.push(Piece::Text(text.into()));
    }
    any.then_some(o)
}

impl Track {
    pub(super) fn tops(&self) -> Tops {
        let mut o = Tops::new();
        // Each one can only be inside a later one.
        for c in self.list.iter().rev() {
            if let What::Delete(d) = &c.what {
                let n = if d.at.gone == 0 { Some(d.at.n) } else { o.get(&d.at.gone).copied() };
                o.extend(n.map(|n| (c.id, n)));
            }
        }
        o
    }
    /// The line of its sheet where one is now. For one that a deletion took, the next one that is
    /// there if it is the first of a range, or the one before (and one more) if it is the last.
    fn seat(tops: &Tops, x: Line, last: bool) -> Option<i64> {
        if x.gone == 0 { Some(x.n as i64) } else { tops.get(&x.gone).map(|n| *n as i64 - last as i64) }
    }
    fn side(tops: &Tops, x: Option<(Line, Line)>, max: u32) -> Option<(u32, u32)> {
        let Some((a, b)) = x else { return Some((0, max - 1)) };
        let (a, b) = (Self::seat(tops, a, false)?, Self::seat(tops, b, true)?);
        (a <= b && a >= 0).then_some((a as u32, b as u32))
    }
    /// The formula as it is now.
    pub(super) fn written(&self, tops: &Tops, v: &[Piece], home: Line) -> String {
        let mut o = String::new();
        for p in v {
            let r = match p {
                Piece::Text(t) => {
                    o.push_str(t);
                    continue;
                }
                Piece::Ref(r) => r,
                Piece::Span(a, b, raw) => {
                    let turned = a.gone == 0 && b.gone == 0 && a.n > b.n;
                    let name = |x: Line, last: bool| Self::seat(tops, x, last).and_then(|k| self.names.get(usize::try_from(k).ok()?)).cloned().unwrap_or_default();
                    let (a, b) = (name(*a, turned), name(*b, !turned));
                    let v = tokens(raw);
                    match crate::sheet_span::span(&v, 0) {
                        Some((x, y, _)) if x.to_lowercase() == a.to_lowercase() && y.to_lowercase() == b.to_lowercase() => o.push_str(raw),
                        _ => o.push_str(&crate::sheet_span::written(&a, &b)),
                    }
                    continue;
                }
            };
            let sides = (r.sheet.gone == 0).then(|| Some((self.names.get(r.sheet.n as usize)?, Self::side(tops, r.rows, MAX_ROWS)?, Self::side(tops, r.cols, MAX_COLS)?))).flatten();
            let Some((name, (f0, f1), (c0, c1))) = sides else {
                o.push_str("#REF!");
                continue;
            };
            match &r.named {
                Some(t) if sheet_name(t).to_lowercase() == name.to_lowercase() => o.push_str(t),
                None if r.sheet == home => {}
                _ => {
                    o.push_str(&quote_sheet(name));
                    o.push('!');
                }
            }
            let [ca, fa, cb, fb] = r.marks;
            let d = |b: bool| if b { "$" } else { "" };
            let (f0, f1) = if r.turned.0 { (f1, f0) } else { (f0, f1) };
            let (c0, c1) = if r.turned.1 { (c1, c0) } else { (c0, c1) };
            o += &match (r.rows, r.cols) {
                (None, Some(_)) => format!("{}{}:{}{}", d(ca), letters(c0), d(cb), letters(c1)),
                (Some(_), None) => format!("{}{}:{}{}", d(fa), f0 + 1, d(fb), f1 + 1),
                _ if r.two => format!("{}{}{}{}:{}{}{}{}", d(ca), letters(c0), d(fa), f0 + 1, d(cb), letters(c1), d(fb), f1 + 1),
                _ => format!("{}{}{}{}", d(ca), letters(c0), d(fa), f0 + 1),
            };
        }
        o
    }
}
/// The sheet a formula is in.
pub(super) fn sheet_of(at: &Spot) -> Option<usize> {
    (at.sheet.gone == 0).then_some(at.sheet.n as usize)
}
/// Whether it reads some of the lines from `p`, `n` of them, at one of its ends.
pub(super) fn ends_in(r: &Ref, axis: Axis, sheet: usize, p: u32, n: u32) -> bool {
    let inside = |x: Line| x.gone == 0 && x.n >= p && x.n < p + n;
    if axis == Axis::Sheets {
        return inside(r.sheet);
    }
    let side = if axis == Axis::Rows { r.rows } else { r.cols };
    r.sheet == Line::at(sheet as u32) && side.is_some_and(|(a, b)| inside(a) || inside(b))
}
