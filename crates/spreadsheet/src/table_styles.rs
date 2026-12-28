//! Excel's built-in table styles (Light 1-21, Medium 1-28, Dark 1-11) and how a cell of a table
//! looks with one of them.
//!
//! Each family is a pattern over the theme: the first style of each row of seven uses the dark
//! text colour and the other six the accents. The look of a cell is made like Excel does: the
//! whole table, then column and row stripes, first and last column, header and totals rows;
//! what comes later wins.
use crate::styles::{Side, Stroke, Styles};
use crate::own_styles::stripe;
use crate::{Range, Table};
use ooxml::theme::{tint, Color, Theme};

/// How a cell of a table looks, before its own format.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub fill: Option<Color>,
    pub color: Option<Color>,
    pub bold: bool,
    /// Left, right, top and bottom.
    pub borders: [Side; 4],
}

/// One part of a style: what it paints on its cells.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Element {
    pub fill: Option<Color>,
    pub color: Option<Color>,
    pub bold: bool,
    /// Left, right, top, bottom, inner horizontal and inner vertical lines.
    pub lines: [Side; 6],
}

/// A whole style.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Style {
    pub whole: Element,
    pub column_stripe: Element,
    pub row_stripe: Element,
    pub first_column: Element,
    pub last_column: Element,
    pub header: Element,
    pub totals: Element,
    /// Only those that somebody made have the rest.
    pub second_column_stripe: Element,
    pub second_row_stripe: Element,
    /// First and last cell of the header and of the totals.
    pub corners: [Element; 4],
    /// Columns and rows that each stripe takes: the first and the second one of the columns, and
    /// of the rows. Zero is one.
    pub sizes: [u32; 4],
}

/// What a table shows of its style.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub header: bool,
    pub totals: bool,
    pub banded_rows: bool,
    pub banded_columns: bool,
    pub first_column: bool,
    pub last_column: bool,
}
impl Options {
    pub fn of(t: &Table) -> Options {
        Options { header: t.header, totals: t.totals, banded_rows: t.banded_rows, banded_columns: t.banded_columns, first_column: t.first_column, last_column: t.last_column }
    }
}

pub const FAMILIES: [(&str, usize); 3] = [("Light", 21), ("Medium", 28), ("Dark", 11)];
/// All the built-in styles.
pub const COUNT: usize = 60;
/// What a new table gets, like in Excel.
pub const DEFAULT: &str = "TableStyleMedium2";

/// `TableStyleMedium2` for the 23rd (from zero) of the gallery.
pub fn name(i: usize) -> String {
    let mut i = i.min(COUNT - 1);
    for (f, n) in FAMILIES {
        if i < n {
            return format!("TableStyle{f}{}", i + 1);
        }
        i -= n;
    }
    DEFAULT.into()
}
/// Place in the gallery of a built-in style.
pub fn index(name: &str) -> Option<usize> {
    let s = name.strip_prefix("TableStyle")?;
    let mut base = 0;
    for (f, n) in FAMILIES {
        if let Some(k) = s.strip_prefix(f) {
            let k: usize = k.parse().ok()?;
            return (1..=n).contains(&k).then_some(base + k - 1);
        }
        base += n;
    }
    None
}

fn line(c: Color) -> Side {
    Some((Stroke::Thin, c))
}
fn element(fill: Option<Color>, color: Option<Color>, bold: bool) -> Element {
    Element { fill, color, bold, lines: [None; 6] }
}
fn outline(e: Element, s: Side) -> Element {
    Element { lines: [s, s, s, s, e.lines[4], e.lines[5]], ..e }
}

/// The definition of a built-in style, with the colours of the theme.
fn style(name: &str, theme: &Theme) -> Option<Style> {
    let i = index(name)?;
    let (family, n) = match i {
        0..21 => (0, i),
        21..49 => (1, i - 21),
        _ => (2, i - 49),
    };
    let (row, k) = (n / 7, n % 7);
    let dark = theme.colors[0];
    let white = theme.colors[1];
    // The first of each row is grey, made from the dark text colour.
    let accent = if k == 0 { dark } else { theme.colors[3 + k] };
    let light = |t: f64| if k == 0 { tint(dark, 0.85 + (t - 0.8).max(-0.4) * 0.5) } else { tint(accent, t) };
    let bold = element(None, None, true);
    let total_line = |c: Color| Element { lines: [None, None, Some((Stroke::Double, c)), None, None, None], ..bold };
    let mut s = Style::default();
    match (family, row) {
        // Light 1-7: lines above and below, coloured letters, light stripes.
        (0, 0) => {
            let letters = if k == 0 { dark } else { tint(accent, -0.25) };
            s.whole = Element { lines: [None, None, line(accent), line(accent), None, None], ..element(None, Some(letters), false) };
            s.header = Element { lines: [None, None, None, line(accent), None, None], ..bold };
            s.totals = total_line(accent);
            s.row_stripe = element(Some(light(0.8)), None, false);
            s.column_stripe = s.row_stripe;
            (s.first_column, s.last_column) = (bold, bold);
        }
        // Light 8-14: outlined, header filled, stripes between lines.
        (0, 1) => {
            s.whole = outline(element(None, None, false), line(accent));
            s.header = element(Some(accent), Some(white), true);
            s.totals = total_line(accent);
            s.row_stripe = Element { lines: [None, None, line(accent), line(accent), None, None], ..Element::default() };
            s.column_stripe = Element { lines: [line(accent), line(accent), None, None, None, None], ..Element::default() };
            (s.first_column, s.last_column) = (bold, bold);
        }
        // Light 15-21: a grid of lines.
        (0, _) => {
            let a = line(accent);
            s.whole = Element { lines: [a, a, a, a, a, a], ..Element::default() };
            s.header = Element { lines: [None, None, None, Some((Stroke::Medium, accent)), None, None], ..bold };
            s.totals = total_line(accent);
            s.row_stripe = element(Some(light(0.8)), None, false);
            s.column_stripe = s.row_stripe;
            (s.first_column, s.last_column) = (bold, bold);
        }
        // Medium 1-7: header filled, light lines and stripes (Medium 2 is Excel's default).
        (1, 0) => {
            let a = line(light(0.4));
            s.whole = Element { lines: [a, a, a, a, a, None], ..Element::default() };
            s.header = element(Some(accent), Some(white), true);
            s.totals = total_line(accent);
            s.row_stripe = element(Some(light(0.8)), None, false);
            s.column_stripe = s.row_stripe;
            (s.first_column, s.last_column) = (bold, bold);
        }
        // Medium 8-14: all filled, white lines.
        (1, 1) => {
            let w = line(white);
            s.whole = Element { lines: [w, w, w, w, w, w], ..element(Some(light(0.8)), None, false) };
            let strong = element(Some(accent), Some(white), true);
            s.header = Element { lines: [None, None, None, Some((Stroke::Thick, white)), None, None], ..strong };
            s.totals = Element { lines: [None, None, Some((Stroke::Thick, white)), None, None, None], ..strong };
            s.row_stripe = element(Some(light(0.6)), None, false);
            s.column_stripe = s.row_stripe;
            (s.first_column, s.last_column) = (strong, strong);
        }
        // Medium 15-21: header filled, dark lines, grey stripes.
        (1, 2) => {
            let d = line(dark);
            s.whole = Element { lines: [None, None, d, d, None, None], ..Element::default() };
            s.header = Element { lines: [None, None, None, d, None, None], ..element(Some(accent), Some(white), true) };
            s.totals = total_line(dark);
            s.row_stripe = element(Some(tint(dark, 0.85)), None, false);
            s.column_stripe = s.row_stripe;
            let strong = element(Some(accent), Some(white), true);
            (s.first_column, s.last_column) = (strong, strong);
        }
        // Medium 22-28: light fill with a grid of lines.
        (1, _) => {
            let a = line(light(0.4));
            s.whole = Element { lines: [a, a, a, a, a, a], ..element(Some(light(0.8)), None, false) };
            s.header = bold;
            s.totals = total_line(accent);
            s.row_stripe = element(Some(light(0.6)), None, false);
            s.column_stripe = s.row_stripe;
            (s.first_column, s.last_column) = (bold, bold);
        }
        // Dark 1-7: dark fill and white letters.
        (2, 0) => {
            let shade = |t: f64| if k == 0 { tint(dark, 0.35 - t * 0.5) } else { tint(accent, -t) };
            s.whole = element(Some(shade(0.25)), Some(white), false);
            s.header = Element { lines: [None, None, None, Some((Stroke::Medium, white)), None, None], ..element(Some(dark), Some(white), true) };
            s.totals = Element { lines: [None, None, Some((Stroke::Medium, white)), None, None, None], ..element(Some(shade(0.5)), Some(white), true) };
            s.row_stripe = element(Some(shade(0.5)), None, false);
            s.column_stripe = s.row_stripe;
            s.first_column = Element { lines: [None, Some((Stroke::Medium, white)), None, None, None, None], ..element(Some(shade(0.5)), Some(white), true) };
            s.last_column = Element { lines: [Some((Stroke::Medium, white)), None, None, None, None, None], ..element(Some(shade(0.5)), Some(white), true) };
        }
        // Dark 8-11: two colours, light body and dark header.
        _ => {
            let (a, b) = if k == 0 { (dark, dark) } else { (theme.colors[2 + 2 * k], theme.colors[3 + 2 * k]) };
            let soft = |t: f64| if k == 0 { tint(dark, 0.85 - (0.8 - t) * 0.5) } else { tint(a, t) };
            s.whole = element(Some(soft(0.8)), None, false);
            s.header = element(Some(if k == 0 { dark } else { b }), Some(white), true);
            s.totals = total_line(dark);
            s.row_stripe = element(Some(soft(0.6)), None, false);
            s.column_stripe = s.row_stripe;
            let strong = element(Some(soft(0.6)), None, true);
            (s.first_column, s.last_column) = (strong, strong);
        }
    }
    Some(s)
}

/// Lays an element over a cell of region `r`.
pub(crate) fn paint(o: &mut Look, e: &Element, r: Range, f: u32, c: u32) {
    if e.fill.is_some() {
        o.fill = e.fill;
    }
    if e.color.is_some() {
        o.color = e.color;
    }
    o.bold |= e.bold;
    let [left, right, top, bottom, h, v] = e.lines;
    let sides = [if c == r.c0 { left } else { v }, if c == r.c1 { right } else { v }, if f == r.f0 { top } else { h }, if f == r.f1 { bottom } else { h }];
    for (x, s) in o.borders.iter_mut().zip(sides) {
        if s.is_some() {
            *x = s;
        }
    }
}

/// Look of cell (f, c) of a table in `r` with that style and options.
pub fn look_in(name: &str, theme: &Theme, o: Options, r: Range, f: u32, c: u32) -> Option<Look> {
    Some(look_of(&style(name, theme)?, o, r, f, c))
}
fn look_of(s: &Style, o: Options, r: Range, f: u32, c: u32) -> Look {
    let mut x = Look::default();
    paint(&mut x, &s.whole, r, f, c);
    let header = o.header && f == r.f0;
    let totals = o.totals && f == r.f1 && r.f1 > r.f0;
    let data = Range { f0: r.f0 + o.header as u32, f1: r.f1.saturating_sub(o.totals as u32), ..r };
    let [c1, c2, r1, r2] = s.sizes;
    if o.banded_columns && !header && !totals && data.f0 <= data.f1 {
        let (k, a, b) = stripe(c - r.c0, [c1, c2]);
        paint(&mut x, [&s.column_stripe, &s.second_column_stripe][k], Range { c0: r.c0 + a, c1: (r.c0 + b).min(r.c1), ..data }, f, c);
    }
    if o.banded_rows && !header && !totals && f >= data.f0 {
        let (k, a, b) = stripe(f - data.f0, [r1, r2]);
        paint(&mut x, [&s.row_stripe, &s.second_row_stripe][k], Range { f0: data.f0 + a, f1: (data.f0 + b).min(data.f1), ..r }, f, c);
    }
    if o.first_column && c == r.c0 {
        paint(&mut x, &s.first_column, Range { c1: c, ..r }, f, c);
    }
    if o.last_column && c == r.c1 {
        paint(&mut x, &s.last_column, Range { c0: c, ..r }, f, c);
    }
    if header {
        paint(&mut x, &s.header, Range { f1: f, ..r }, f, c);
    }
    if totals {
        paint(&mut x, &s.totals, Range { f0: f, ..r }, f, c);
    }
    for (k, _) in [(0, header && c == r.c0), (1, header && c == r.c1), (2, totals && c == r.c0), (3, totals && c == r.c1)].into_iter().filter(|k| k.1) {
        paint(&mut x, &s.corners[k], Range::single(f, c), f, c);
    }
    x
}

impl crate::Sheet {
    /// Look of a cell by the style of the table or pivot table it is in.
    pub fn styled(&self, styles: &Styles, f: u32, c: u32) -> Option<Look> {
        if self.tables.is_empty() && self.pivot_looks.is_empty() {
            return None;
        }
        match self.tables.iter().find(|t| t.range.contains(f, c)) {
            Some(t) => look(t, styles, f, c),
            None => self.pivot_looks.iter().flatten().find_map(|p| p.at(f, c)),
        }
    }
}

/// What the cells of a range take from the style of their table: fill, colour of the letters and
/// bold. Asked for row by row, each style is made out once.
pub(crate) struct Worn<'a> {
    h: &'a crate::Sheet,
    tables: Vec<(Range, Options, Option<Style>, Vec<Option<Dress>>)>,
    /// Those of the row that is being asked for, with the place of its kind.
    live: Vec<(usize, usize)>,
}
pub(crate) type Dress = (Option<Color>, Option<Color>, bool);
impl<'a> Worn<'a> {
    pub fn new(h: &'a crate::Sheet, styles: &Styles, r: Range) -> Self {
        let tables = h.tables.iter().filter(|t| crate::areas::intersect(t.range, r).is_some()).map(|t| {
            let s = t.style.as_deref().and_then(|n| style(n, &styles.theme).or_else(|| Some(styles.own_style(n)?.table)));
            (t.range, Options::of(t), s, vec![])
        });
        Worn { h, tables: tables.collect(), live: vec![] }
    }
    /// Whether some cell may have something.
    pub fn any(&self) -> bool {
        !self.tables.is_empty() || !self.h.pivot_looks.is_empty()
    }
    pub fn row(&mut self, f: u32) {
        self.live.clear();
        for (k, (r, o, s, _)) in self.tables.iter().enumerate().filter(|x| x.1 .0.f0 <= f && f <= x.1 .0.f1) {
            // The rows of the same kind look the same, but for their lines.
            let kind = match s {
                _ if o.header && f == r.f0 => 2,
                _ if o.totals && f == r.f1 => 3,
                Some(s) => stripe(f - r.f0 - o.header as u32, [s.sizes[2], s.sizes[3]]).0,
                None => 0,
            };
            self.live.push((k, kind));
        }
    }
    /// What cell (f, c) takes, `f` being the row that was said last.
    pub fn at(&mut self, f: u32, c: u32) -> Dress {
        let of = |x: Look| (x.fill, x.color, x.bold);
        let Some((k, kind)) = self.live.iter().find(|x| (self.tables[x.0].0.c0..=self.tables[x.0].0.c1).contains(&c)).copied() else {
            return self.h.pivot_looks.iter().flatten().find_map(|p| p.at(f, c)).map(of).unwrap_or_default();
        };
        let (r, o, Some(s), known) = &mut self.tables[k] else { return Default::default() };
        if known.is_empty() {
            known.resize((r.c1 - r.c0 + 1) as usize * 4, None);
        }
        *known[(c - r.c0) as usize * 4 + kind].get_or_insert_with(|| of(look_of(s, *o, *r, f, c)))
    }
}

/// Look of cell (f, c) of a table, if it is inside and has a style.
pub fn look(t: &Table, styles: &Styles, f: u32, c: u32) -> Option<Look> {
    if !t.range.contains(f, c) {
        return None;
    }
    let name = t.style.as_deref()?;
    look_in(name, &styles.theme, Options::of(t), t.range, f, c).or_else(|| Some(look_of(&styles.own_style(name)?.table, Options::of(t), t.range, f, c)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Row by row it is the same as cell by cell, whatever the style and the options.
    #[test]
    fn worn_as_seen() {
        let mut q = crate::blank::template("a");
        let mut l = crate::Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = crate::edit::Editor::from_package(q).unwrap();
        let v = (0..9u32).flat_map(|f| (0..5u32).map(move |c| (f, c, format!("t{f}{c}")))).collect();
        e.write(&mut l, 0, v).unwrap();
        e.create_table(&mut l, 0, Range::read("A1:E9").unwrap(), true, None).unwrap();
        let all = Range::read("A1:G11").unwrap();
        for i in 0..COUNT {
            for bits in 0..64u32 {
                let on = |k: u32| bits >> k & 1 == 1;
                let h = std::sync::Arc::make_mut(&mut l.sheets[0]);
                let t = &mut h.tables[0];
                t.style = Some(name(i));
                (t.header, t.totals, t.banded_rows, t.banded_columns, t.first_column, t.last_column) = (on(0), on(1), on(2), on(3), on(4), on(5));
                let mut w = Worn::new(h, &l.styles, all);
                for f in 0..11 {
                    w.row(f);
                    for c in 0..7 {
                        assert_eq!(w.at(f, c), h.styled(&l.styles, f, c).map(|x| (x.fill, x.color, x.bold)).unwrap_or_default(), "{i} {bits} {f} {c}");
                    }
                }
            }
        }
    }

    #[test]
    fn names_and_places() {
        assert_eq!((name(0), name(21), name(22), name(49), name(59)), ("TableStyleLight1".into(), "TableStyleMedium1".into(), DEFAULT.into(), "TableStyleDark1".into(), "TableStyleDark11".into()));
        for i in 0..COUNT {
            assert_eq!(index(&name(i)), Some(i));
            assert!(style(&name(i), &Theme::default()).is_some(), "{}", name(i));
        }
        assert_eq!((index("TableStyleLight22"), index("TableStyleMedium0"), index("PivotStyleLight16")), (None, None, None));
    }
    #[test]
    fn medium2_like_excel() {
        let t = Theme::default();
        let o = Options { header: true, totals: true, banded_rows: true, banded_columns: false, first_column: false, last_column: false };
        let r = Range::read("A1:C6").unwrap();
        let head = look_in(DEFAULT, &t, o, r, 0, 1).unwrap();
        assert_eq!((head.fill, head.color, head.bold), (Some(0x4472C4), Some(0xFFFFFF), true));
        // Stripes on the first, third… data rows: D9E1F2 in Excel.
        let a = look_in(DEFAULT, &t, o, r, 1, 0).unwrap();
        let b = look_in(DEFAULT, &t, o, r, 2, 0).unwrap();
        let close = |x: Color, y: Color| [16, 8, 0].iter().all(|d| ((x >> d & 255) as i32 - (y >> d & 255) as i32).abs() <= 3);
        assert!(close(a.fill.unwrap(), 0xD9E1F2), "{:06X}", a.fill.unwrap());
        assert_eq!(b.fill, None);
        assert!(close(a.borders[3].unwrap().1, 0x8EA9DB));
        let tot = look_in(DEFAULT, &t, o, r, 5, 2).unwrap();
        assert!(tot.bold && tot.fill.is_none() && matches!(tot.borders[2], Some((Stroke::Double, 0x4472C4))));
    }
}
