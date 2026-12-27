//! Whether the first row of a list has its titles. Everything that works on a list asks here.
use crate::{Kind, Range, Sheet, Workbook};

/// How far down a column is read to find what it holds.
const DEPTH: u32 = 50;

impl Workbook {
    /// The first row are titles when there are only texts in it (some may be missing) and a column
    /// holds something else below its text, or when they stand out in bold or over a background that
    /// the data does not have. A list of texts alone has no titles: its first row is one more.
    pub fn has_titles(&self, h: &Sheet, r: Range) -> bool {
        let r = Range { f1: r.f1.min(h.used.0.max(1) - 1), c1: r.c1.min(h.used.1.max(1) - 1), ..r };
        if r.f1 <= r.f0 || r.c1 < r.c0 {
            return false;
        }
        // The buttons of a filter and the header of a table have already said it.
        let across = |z: Range| z.f0 == r.f0 && z.c0 <= r.c1 && z.c1 >= r.c0;
        if h.filter.as_ref().is_some_and(|g| across(g.range)) || h.tables.iter().any(|t| t.header && across(t.range)) {
            return true;
        }
        let text = |k: Kind| matches!(k, Kind::SharedStr | Kind::Inline);
        let row = Range { f1: r.f0, ..r };
        let (mut texts, mut others) = (vec![], false);
        for (_, x) in h.in_range(row).filter(|x| x.1.kind != Kind::Blank) {
            if text(x.kind) {
                texts.push(x);
            } else if self.names_a_time(h, r, x) {
                others = true;
            } else {
                return false;
            }
        }
        if texts.is_empty() {
            return false;
        }
        let below = |c: u32| (r.f0 + 1..=r.f1.min(r.f0 + DEPTH)).filter_map(|f| h.cell(f, c)).find(|x| x.kind != Kind::Blank);
        if !others && texts.iter().any(|x| below(x.col as u32).is_some_and(|y| !text(y.kind) || y.formula && !x.formula)) {
            return true;
        }
        let look = |f: u32, c: u32| {
            let s = self.styles.style(h.style(f, c));
            (self.styles.font(s).bold, s.fill.clone())
        };
        texts.iter().all(|x| {
            let c = x.col as u32;
            let (top, next) = (look(r.f0, c), look(r.f0 + 1, c));
            // Bands of colour, one row yes and one no, are not titles.
            (top.0 && !next.0 || top.1.is_some() && top.1 != next.1) && (r.f0 + 2 > r.f1 || look(r.f0 + 2, c) == next)
        })
    }
    /// A year, or a date over what is not a date: the month of those figures.
    fn names_a_time(&self, h: &Sheet, r: Range, x: &crate::Cell) -> bool {
        let date = |x: &crate::Cell| self.styles.format(x.style).is_date();
        match self.number(x) {
            Some(n) if date(x) => n > 0. && h.cell(r.f0 + 1, x.col as u32).is_some_and(|y| !date(y)),
            Some(n) => !x.formula && n.fract() == 0. && (1900. ..=2100.).contains(&n),
            None => false,
        }
    }
}

#[cfg(test)]
#[path = "titles_tests.rs"]
mod tests;
