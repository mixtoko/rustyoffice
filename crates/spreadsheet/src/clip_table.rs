//! Cells on the clipboard for other programs: a copied range as tab-separated text and as an HTML
//! table (values, numbers that LibreOffice, Excel and Google Sheets read back exactly, bold,
//! italic, colours, alignment, merged cells and column widths), and HTML tables from spreadsheets
//! and web pages turned into cells. The HTML is untrusted data: size, cell and span limits.
use crate::cell_pictures::CellPicture;
use crate::edit::{Content, Editor, R, MAX_CELLS};
use crate::eval::Value;
use crate::rich::{only_partial, Piece, Rich};
use crate::styles::{HAlign, Stroke};
use crate::stylize::{BorderSide, Restyle};
use crate::table_styles::{Dress, Worn};
use ooxml::light_sort::LightSort as _;
use crate::{Range, Sheet, Workbook, MAX_COLS, MAX_ROWS};
use ooxml::css::{self, color, Css, Edge, Said};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// How a cell looks, as far as other programs understand it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub color: Option<u32>,
    pub fill: Option<u32>,
    pub align: Option<HAlign>,
    pub font: Option<String>,
    pub size: Option<f32>,
    /// Top, right, bottom and left.
    pub borders: [Option<Edge>; 4],
}
impl Look {
    fn css(&self) -> String {
        let mut s = String::new();
        if let Some(f) = &self.font {
            s += &format!("font-family:'{}';", escape(&f.replace(['\'', ';', '"'], "")));
        }
        if let Some(z) = self.size {
            s += &format!("font-size:{}pt;", (z * 10.).round() / 10.);
        }
        if self.bold {
            s += "font-weight:bold;";
        }
        if self.italic {
            s += "font-style:italic;";
        }
        match (self.underline, self.strike) {
            (true, true) => s += "text-decoration:underline line-through;",
            (true, false) => s += "text-decoration:underline;",
            (false, true) => s += "text-decoration:line-through;",
            _ => {}
        }
        if let Some(c) = self.color {
            s += &format!("color:#{:06X};", c & 0xFFFFFF);
        }
        if let Some(c) = self.fill {
            s += &format!("background:#{:06X};", c & 0xFFFFFF);
        }
        if let Some(a) = self.align {
            s += match a {
                HAlign::Left => "text-align:left;",
                HAlign::Center | HAlign::CenterContinuous => "text-align:center;",
                HAlign::Right => "text-align:right;",
                HAlign::Justify => "text-align:justify;",
                _ => "",
            };
        }
        s
    }
    /// Changes that make a cell look like this.
    fn restyles(&self) -> Vec<Restyle> {
        let mut v = vec![];
        if self.bold {
            v.push(Restyle::Bold(true));
        }
        if self.italic {
            v.push(Restyle::Italic(true));
        }
        if self.underline {
            v.push(Restyle::Underline(true));
        }
        if self.strike {
            v.push(Restyle::Strike(true));
        }
        if let Some(c) = self.color.filter(|c| *c != 0) {
            v.push(Restyle::Color(Some(c)));
        }
        if let Some(c) = self.fill.filter(|c| *c != 0xFFFFFF) {
            v.push(Restyle::Fill(Some(c)));
        }
        if let Some(a) = self.align.filter(|a| *a != HAlign::General) {
            v.push(Restyle::HAlign(a));
        }
        v.extend(self.font.clone().map(Restyle::Font));
        v.extend(self.size.map(Restyle::Size));
        for (side, e) in [BorderSide::Up, BorderSide::Right, BorderSide::Down, BorderSide::Left].into_iter().zip(self.borders) {
            if let Some(e) = e {
                let line = match e.line {
                    css::Line::Double => Stroke::Double,
                    css::Line::Dotted if e.width < 0.5 => Stroke::Hair,
                    css::Line::Dotted => Stroke::Points,
                    css::Line::Dashed if e.width > 1. => Stroke::MediumDashed,
                    css::Line::Dashed => Stroke::Dashed,
                    css::Line::Solid if e.width > 1.8 => Stroke::Thick,
                    css::Line::Solid if e.width > 0.9 => Stroke::Medium,
                    css::Line::Solid => Stroke::Thin,
                };
                v.push(Restyle::Border(side, Some((line, e.color))));
            }
        }
        v
    }
}

/// A copied cell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CopiedCell {
    pub col: u32,
    pub text: String,
    pub number: Option<f64>,
    /// Whether that number is a date, counted from 1900.
    pub days: bool,
    /// Index into `Table::looks`.
    pub look: u16,
    /// Rows and columns it covers when it starts a merge.
    pub span: Option<(u32, u32)>,
    /// Its text in HTML, when its letters have several formats.
    pub rich: Option<Box<str>>,
    /// The picture that it is.
    pub picture: Option<Arc<CellPicture>>,
}

/// A copied range: made once on copying, it gives the text right away and the HTML only when
/// another program asks for it (on the clipboard's thread).
#[derive(Clone, Debug, Default)]
pub struct Table {
    /// Rows, each with its cells left to right; columns are relative to the range.
    pub rows: Vec<Vec<CopiedCell>>,
    pub cols: u32,
    pub looks: Vec<Look>,
    /// Width of each column in pixels.
    pub widths: Vec<f32>,
    /// One cell (or one merge): its text goes without quotes or a line end.
    pub single: bool,
    /// Bytes of the pictures that its cells are.
    pictures: usize,
    /// Some of them are not here: only the error that they say.
    pub lost: bool,
}

const MAX_TEXT: usize = 64 << 20;
/// With more cells than these, full or not, the empty ones at the end of each row are not written: one lost in
/// the corner of a sheet would make gigabytes of them.
const MAX_AREA: u64 = 16 << 20;
fn is_wide(rows: usize, cols: u32) -> bool {
    rows as u64 * cols as u64 > MAX_AREA
}
/// What the page says when some of its cells are pictures that do not go in it.
const LOST: &str = "<!--cell-pictures-->";
/// The pictures of a page, all together: with what they take there, it has to be less than what is read of one.
const MAX_PICTURES: usize = 10 << 20;
/// Different ones that are read of a page: each one is a part of the file.
const MOST_PICTURES: usize = 10_000;
/// What says that a picture of a page is the content of its cell, and not something that is over it.
const INSIDE: &str = "data-in-cell";
/// Says that the number of a cell is a date: its text may not be read as one, as «March 2026».
const DAYS: &str = "data-days";

impl Table {
    /// What is shown in range `r` of sheet `h`, as `copy` puts it on the clipboard.
    pub fn copy(l: &Workbook, h: &Sheet, r: Range) -> Table {
        let mut rows = vec![];
        let mut t = Self::by_rows(l, h, r, true, &mut |_, row| rows.push(row));
        t.rows.append(&mut rows);
        t
    }
    /// The text of `copy`, without keeping the cells: of a big sheet they take hundreds of MB.
    pub fn text_of(l: &Workbook, h: &Sheet, r: Range) -> String {
        let mut s = String::new();
        let t = Self::by_rows(l, h, r, false, &mut |cols, row| push_row(&mut s, &row, cols));
        if t.single { t.tsv() } else { s }
    }
    /// Gives each row to `each`, with how many columns are written of it at least. One cell alone goes in what it returns.
    /// With `dressed`, the style of the tables they are in counts in how they look.
    fn by_rows(l: &Workbook, h: &Sheet, r: Range, dressed: bool, each: &mut dyn FnMut(u32, Vec<CopiedCell>)) -> Table {
        let mut t = Table::default();
        let mut ids: HashMap<(u16, Option<u32>, bool, Dress), u16> = HashMap::new();
        let mut worn = Some(Worn::new(h, &l.styles, r)).filter(|w| dressed && w.any());
        let mut look_of = |style: u16, color: Option<u32>, number: bool, worn: Dress, t: &mut Table| -> u16 {
            *ids.entry((style, color, number, worn)).or_insert_with(|| {
                let e = l.styles.style(style);
                let f = l.styles.font(e);
                let base = crate::styles::Font::default();
                t.looks.push(Look {
                    bold: f.bold || worn.2,
                    italic: f.italic,
                    underline: f.underline,
                    strike: f.strike,
                    // What the cell has of its own goes over the style of its table.
                    color: color.or(f.color).filter(|c| *c & 0xFFFFFF != 0).or(worn.1.filter(|c| *c & 0xFFFFFF != 0)),
                    fill: e.fill.or(worn.0),
                    align: match e.h {
                        HAlign::General if number => Some(HAlign::Right),
                        HAlign::General | HAlign::Fill => None,
                        a => Some(a),
                    },
                    font: (f.name != base.name && !f.name.is_empty()).then(|| f.name.clone()),
                    size: (f.size != base.size && f.size > 0.).then_some(f.size),
                    borders: Default::default(),
                });
                (t.looks.len() - 1) as u16
            })
        };
        let rich = |x: &crate::Cell| l.rich_runs(x).map(|r| crate::rich::runs_html(l.raw(h, x), r, l.styles.font(l.styles.style(x.style))).into());
        let single = r.f0 == r.f1 && r.c0 == r.c1 || h.merged_at(r.f0, r.c0) == Some(r);
        if single {
            t.single = true;
            t.cols = 1;
            let mut row = vec![];
            if let Some(x) = h.cell(r.f0, r.c0) {
                let s = l.text(h, x);
                let picture = t.picture(l, x);
                let own = worn.as_mut().map(|w| {
                    w.row(r.f0);
                    w.at(r.f0, r.c0)
                });
                let look = look_of(x.style, s.formatted.color, s.number.is_some(), own.unwrap_or_default(), &mut t);
                row.push(CopiedCell { col: 0, text: s.formatted.text.replace('\u{2007}', " "), number: from_1900(l, x.style, s.number), days: s.number.is_some() && l.date_format(x.style).is_some(), look, span: None, rich: rich(x), picture });
            }
            t.rows.push(row);
            t.widths.push(h.width.size(r.c0) as f32);
            return t;
        }
        let (f1, c1) = (r.f1.min(h.used.0.saturating_sub(1)), r.c1.min(h.used.1.saturating_sub(1)));
        t.cols = c1.max(r.c0) - r.c0 + 1;
        t.widths = (r.c0..=c1.max(r.c0)).map(|c| h.width.size(c) as f32).collect();
        let mut merges: Vec<Range> = h.merged.iter().filter(|m| m.f0 >= r.f0 && m.c0 >= r.c0 && m.f0 <= f1 && m.c0 <= c1).copied().collect();
        merges.light_sort_by_key(|m| m.f0);
        // Those that begin after the row, and those that reach it.
        let (mut next, mut open): (&[Range], Vec<Range>) = (&merges, vec![]);
        let mut size = 0;
        let wide = is_wide((f1.max(r.f0) - r.f0 + 1) as usize, t.cols);
        for f in r.f0..=f1.max(r.f0) {
            if f > f1 || size > MAX_TEXT {
                break;
            }
            // Rows hidden by a filter are not copied.
            if h.filter.is_some() && h.height.size(f) == 0. {
                continue;
            }
            open.retain(|m| m.f1 >= f);
            let k = next.partition_point(|m| m.f0 <= f);
            open.extend(next[..k].iter().filter(|m| m.f1 >= f));
            next = &next[k..];
            if let Some(w) = &mut worn {
                w.row(f);
            }
            let mut row = vec![];
            for x in h.row(f).iter().filter(|x| x.col as u32 >= r.c0 && x.col as u32 <= c1) {
                let s = l.text(h, x);
                let mut text = s.formatted.text;
                if !text.is_ascii() {
                    text = text.replace('\u{2007}', " ");
                }
                size += text.len() + 1;
                let look = look_of(x.style, s.formatted.color, s.number.is_some(), worn.as_mut().map(|w| w.at(f, x.col as u32)).unwrap_or_default(), &mut t);
                let picture = t.picture(l, x);
                let c = x.col as u32;
                let span = open.iter().find(|m| m.f0 == f && m.c0 == c).map(|m| (m.f1.min(f1) - m.f0 + 1, m.c1.min(c1) - m.c0 + 1));
                row.push(CopiedCell { col: c - r.c0, text, number: from_1900(l, x.style, s.number), days: s.number.is_some() && l.date_format(x.style).is_some(), look, span, rich: rich(x), picture });
            }
            // Merges whose first cell is empty still cover their area.
            let empty: Vec<Range> = open.iter().filter(|m| m.f0 == f && !row.iter().any(|x: &CopiedCell| x.col == m.c0 - r.c0)).copied().collect();
            for m in empty {
                let k = row.partition_point(|x| x.col < m.c0 - r.c0);
                row.insert(k, CopiedCell { col: m.c0 - r.c0, span: Some((m.f1.min(f1) - m.f0 + 1, m.c1.min(c1) - m.c0 + 1)), ..Default::default() });
            }
            // The empty cells of a table have its colors too.
            if let Some(worn) = worn.as_mut().filter(|_| !wide) {
                for c in r.c0..=c1 {
                    let k = row.partition_point(|x| x.col < c - r.c0);
                    if row.get(k).is_some_and(|x| x.col == c - r.c0) {
                        continue;
                    }
                    let w = worn.at(f, c);
                    if w.0.is_some() && !open.iter().any(|m| m.contains(f, c)) {
                        let look = look_of(0, None, false, w, &mut t);
                        row.insert(k, CopiedCell { col: c - r.c0, look, ..Default::default() });
                    }
                }
            }
            // The gaps before a cell are written too.
            size += if wide { row.last().map_or(0, |x| x.col as usize) } else { 0 };
            each(if wide { 0 } else { t.cols }, row);
        }
        t
    }

    /// The picture that a cell is, if there is still room for it.
    fn picture(&mut self, l: &Workbook, x: &crate::Cell) -> Option<Arc<CellPicture>> {
        x.vm()?;
        let p = l.cell_picture(x).filter(|p| page_kind(&p.data).is_some() && self.pictures + p.data.len() <= MAX_PICTURES);
        self.pictures += p.map_or(0, |p| p.data.len());
        self.lost |= p.is_none();
        p.cloned()
    }

    /// Several ranges with the same columns, one below the other, or with the same rows, side by side.
    pub fn join(l: &Workbook, h: &Sheet, v: &[Range]) -> Table {
        let down = v.windows(2).all(|w| w[0].c0 == w[1].c0 && w[0].c1 == w[1].c1);
        let mut o = Table::default();
        for r in v {
            let t = Table::copy(l, h, *r);
            let base = o.looks.len() as u16;
            o.looks.extend(t.looks);
            // Too many together: the last ones are left out.
            o.pictures += t.pictures;
            let room = o.pictures <= MAX_PICTURES;
            o.lost |= t.lost || !room;
            let dc = if down { 0 } else { o.cols };
            let from = if down { o.rows.len() } else { 0 };
            for (k, row) in t.rows.into_iter().enumerate() {
                if o.rows.len() <= from + k {
                    o.rows.push(vec![]);
                }
                o.rows[from + k].extend(row.into_iter().map(|x| CopiedCell { col: x.col + dc, look: x.look + base, picture: x.picture.filter(|_| room), ..x }));
            }
            if down {
                o.cols = o.cols.max(t.cols);
                if t.widths.len() > o.widths.len() {
                    o.widths = t.widths;
                }
            } else {
                o.cols += t.cols;
                o.widths.extend(t.widths);
            }
        }
        o
    }

    /// Tab-separated text, as Excel copies it: a field with a tab, a line end or quotes goes
    /// between quotes.
    pub fn tsv(&self) -> String {
        if self.single {
            return self.rows.first().and_then(|r| r.first()).map(|c| c.text.clone()).unwrap_or_default();
        }
        let mut s = String::new();
        let cols = if is_wide(self.rows.len(), self.cols) { 0 } else { self.cols };
        self.rows.iter().for_each(|row| push_row(&mut s, row, cols));
        s
    }

    /// An HTML table other spreadsheets, word processors, mail programs and web editors paste
    /// as a table.
    pub fn html(&self) -> String {
        let mut o = String::with_capacity(256 + self.rows.iter().map(|r| r.len() * 48).sum::<usize>());
        o += &crate::rich::page_head();
        o += if self.lost { LOST } else { "" };
        o += "<table cellspacing=\"0\" border=\"0\" style=\"border-collapse:collapse\"><colgroup>";
        for w in &self.widths {
            o += &format!("<col width=\"{}\">", w.round().max(1.));
        }
        o += "</colgroup>\n";
        // Cells a merge covers above, per column: until which row.
        let mut covered: HashMap<u32, (usize, u32)> = HashMap::new();
        let wide = is_wide(self.rows.len(), self.cols);
        let today = crate::eval::today(false);
        for (fi, row) in self.rows.iter().enumerate() {
            o += "<tr>";
            let mut c = 0;
            let mut cells = row.iter().peekable();
            while c < self.cols {
                if let Some((_, w)) = covered.get(&c).copied().filter(|(u, _)| fi < *u) {
                    c += w;
                    continue;
                }
                match cells.peek() {
                    Some(x) if x.col == c => {
                        let x = cells.next().unwrap_or_else(|| unreachable!());
                        o += "<td";
                        if let Some((rs, cs)) = x.span {
                            if rs > 1 {
                                o += &format!(" rowspan=\"{rs}\"");
                            }
                            if cs > 1 {
                                o += &format!(" colspan=\"{cs}\"");
                            }
                            if rs > 1 || cs > 1 {
                                covered.insert(c, (fi + rs as usize, cs));
                            }
                        }
                        if let Some(v) = x.number.filter(|v| v.is_finite()) {
                            // LibreOffice and Excel read the exact value back from these.
                            o += &format!(" sdval=\"{v}\" x:num=\"{v}\"");
                            if x.days {
                                o += &format!(" {DAYS}=\"1900\"");
                            }
                        }
                        // A postcode that is a text would lose its zeros there.
                        let digits = x.number.is_none() && x.picture.is_none() && crate::input::typed(&x.text, today, false).is_some();
                        if digits {
                            o += " sdnum=\"1033;0;@\"";
                        }
                        let mut css = match self.looks.get(x.look as usize) {
                            // Each part says how its letters are.
                            Some(k) if x.rich.is_some() => Look { fill: k.fill, align: k.align, ..Default::default() }.css(),
                            k => k.map(Look::css).unwrap_or_default(),
                        };
                        if digits {
                            css += "mso-number-format:&quot;\\@&quot;;";
                        }
                        if !css.is_empty() {
                            o += &format!(" style=\"{css}\"");
                        }
                        o += ">";
                        match (&x.picture, &x.rich) {
                            (Some(p), _) => o += &format!("<img {INSIDE}=\"1\" src=\"data:{};base64,{}\" alt=\"{}\">", page_kind(&p.data).unwrap_or_default(), ooxml::key::base64(&p.data), escape(&p.description)),
                            (_, Some(r)) => o += r,
                            _ => o += &escape(&x.text).replace('\n', "<br>"),
                        }
                        o += "</td>";
                        c += x.span.map_or(1, |s| s.1.max(1));
                    }
                    // Up to the next one, in one cell; of a row without any there is one too.
                    next if wide => {
                        let Some(to) = next.map(|x| x.col).filter(|to| *to > c) else {
                            o += if c == 0 { "<td></td>" } else { "" };
                            break;
                        };
                        // Browsers do not take wider ones.
                        let n = (to - c).min(1000);
                        o += &format!("<td colspan=\"{n}\"></td>");
                        c += n;
                    }
                    _ => {
                        o += "<td></td>";
                        c += 1;
                    }
                }
                // Cells a merge on this row covers to its right.
                while cells.peek().is_some_and(|x| x.col < c) {
                    cells.next();
                }
            }
            o += "</tr>\n";
        }
        o += "</table><!--EndFragment--></body></html>";
        o
    }
}

/// The content type of a picture that programs know how to show in a page.
fn page_kind(b: &[u8]) -> Option<&'static str> {
    ooxml::cell_pictures::kind(b).map(|k| k.1).filter(|k| matches!(*k, "image/png" | "image/jpeg" | "image/gif" | "image/bmp"))
}
/// The picture that is the content of a cell, as [`Table::html`] writes it.
fn picture_inside(a: &[(String, String)]) -> Option<Arc<CellPicture>> {
    attr(a, INSIDE)?;
    let data = attr(a, "src")?.strip_prefix("data:image/")?.split_once(";base64,")?.1;
    let data = ooxml::key::from_base64(data).filter(|b| page_kind(b).is_some())?;
    Some(Arc::new(CellPicture { data: Arc::new(data), description: attr(a, "alt").unwrap_or_default().chars().take(4_000).collect() }))
}
/// A row of a table as text.
fn push_row(s: &mut String, row: &[CopiedCell], cols: u32) {
    let mut c = 0;
    for x in row.iter().filter(|x| !x.text.is_empty() || x.span.is_none()) {
        while c < x.col {
            s.push('\t');
            c += 1;
        }
        if x.text.contains(['\t', '\n', '"']) {
            s.push('"');
            s.push_str(&x.text.replace('"', "\"\""));
            s.push('"');
        } else {
            s.push_str(&x.text);
        }
    }
    while c + 1 < cols {
        s.push('\t');
        c += 1;
    }
    s.push('\n');
}
pub(crate) fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '<' => o += "&lt;",
            '>' => o += "&gt;",
            '&' => o += "&amp;",
            '"' => o += "&quot;",
            // Spaces collapse in HTML: a tab written as a reference survives a round trip.
            '\t' => o += "&#9;",
            c if c.is_control() && c != '\n' => {}
            c => o.push(c),
        }
    }
    o
}

// ---------- HTML tables from other programs ----------

/// A cell read from another program's HTML table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PastedCell {
    pub text: String,
    /// The exact value, when the program wrote it apart from the text shown.
    pub number: Option<f64>,
    /// Whether RustyCalc said that it is a date, counted from 1900.
    pub days: bool,
    /// Whether the program said that it is a text, though it looks like a number.
    pub literal: Literal,
    pub look: Look,
    /// Where the letters change, and what is said of them; empty if they are all the same.
    pub runs: Vec<(usize, Piece)>,
    /// The picture that it is, copied in RustyCalc.
    pub picture: Option<Arc<CellPicture>>,
}
/// What a program says of a cell that is a text.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Literal {
    #[default]
    No,
    /// It has a text.
    Text,
    /// So does its format: whatever is typed in it.
    Format,
}
/// Cells by row and column, after spreading the merged ones.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pasted {
    pub rows: Vec<Vec<Option<PastedCell>>>,
    /// It was too much, and some of it is not here.
    pub cut: bool,
    /// Some of its cells were pictures in RustyCalc, and here they are not.
    pub pictures: bool,
    /// Those that are merged, from the first cell of all, up to [`MOST_MERGED`]. Only the first one of each has something.
    pub merged: Vec<Range>,
    /// How wide its columns are, in points, if the first table says it.
    pub widths: Vec<Option<f32>>,
}

/// As much as the clipboard gives. The cells have their own limit.
const MAX_HTML: usize = 64 << 20;
const MAX_SPAN: u32 = 1000;
/// Merged cells that are kept of a page: they are looked at one by one.
const MOST_MERGED: usize = 5_000;

fn entity(s: &str) -> Option<char> {
    Some(match s {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "minus" => '\u{2212}',
        "thinsp" => '\u{2009}',
        "euro" => '€',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "laquo" => '«',
        "raquo" => '»',
        "deg" => '°',
        "copy" => '©',
        "reg" => '®',
        "middot" => '·',
        _ => {
            let n = s.strip_prefix('#')?;
            let v = match n.strip_prefix(['x', 'X']) {
                Some(h) => u32::from_str_radix(h, 16).ok()?,
                None => n.parse().ok()?,
            };
            match char::from_u32(v)? {
                '\u{a0}' => ' ',
                c if c.is_control() && c != '\t' && c != '\n' => return None,
                c => c,
            }
        }
    })
}
fn unescape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut r = s;
    while let Some(i) = r.find('&') {
        o += &r[..i];
        r = &r[i..];
        match r[1..].find(';').filter(|f| *f <= 10).and_then(|f| entity(&r[1..1 + f]).map(|c| (c, f))) {
            Some((c, f)) => {
                o.push(c);
                r = &r[f + 2..];
            }
            None => {
                o.push('&');
                r = &r[1..];
            }
        }
    }
    o += r;
    o.replace('\u{a0}', " ")
}
/// Attributes of a tag, names in lower case.
fn attributes(tag: &str) -> Vec<(String, String)> {
    let mut v = vec![];
    let b = tag.as_bytes();
    let mut i = tag.find(|c: char| c.is_whitespace() || c == '/').unwrap_or(tag.len());
    while i < b.len() && v.len() < 64 {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        let a = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' && b[i] != b'/' {
            i += 1;
        }
        if a == i {
            break;
        }
        let name = tag[a..i].to_ascii_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                let s = i + 1;
                i = s + b[s..].iter().position(|x| *x == q).unwrap_or(b.len() - s);
                value = unescape(&tag[s..i]);
                i += 1;
            } else {
                let s = i;
                while i < b.len() && !b[i].is_ascii_whitespace() {
                    i += 1;
                }
                value = unescape(&tag[s..i]);
            }
        }
        v.push((name, value));
    }
    v
}
fn attr<'a>(v: &'a [(String, String)], k: &str) -> Option<&'a str> {
    v.iter().find(|x| x.0 == k).map(|x| x.1.as_str())
}

/// Puts what is said of an element on a look.
fn apply_css(l: &mut Look, s: &Said) {
    for (k, v) in s.iter() {
        match k {
            "font-weight" => l.bold = css::is_bold(v),
            "font-style" => l.italic = css::is_italic(v),
            "text-decoration" => {
                l.underline |= v.contains("underline");
                l.strike |= v.contains("line-through");
            }
            "color" => l.color = color(v).or(l.color),
            "background-color" => l.fill = color(v),
            "font-family" => l.font = css::family(v).or(l.font.take()),
            "font-size" => l.size = css::points(v).or(l.size),
            "text-align" => l.align = side(v).or(l.align),
            _ => {}
        }
    }
    if let Some(b) = s.borders() {
        for (k, e) in b.into_iter().enumerate().filter(|(k, _)| s.get(css::SIDES[*k]).is_some()) {
            l.borders[k] = e;
        }
    }
}
fn side(v: &str) -> Option<HAlign> {
    match v {
        "left" | "start" => Some(HAlign::Left),
        "center" => Some(HAlign::Center),
        "right" | "end" => Some(HAlign::Right),
        "justify" => Some(HAlign::Justify),
        _ => None,
    }
}
/// What the rules of a page and an element itself say of it.
fn said(rules: &Css, tag: &str, a: &[(String, String)]) -> Said {
    rules.said(tag, attr(a, "class").unwrap_or(""), attr(a, "style").unwrap_or(""))
}
/// Where the first table starts, past comments, scripts and style blocks: a `<table` inside them is not one.
fn first_table(lower: &str) -> Option<usize> {
    let mut p = 0;
    while let Some(k) = lower[p..].find('<').map(|k| p + k) {
        let r = &lower[k..];
        if r.starts_with("<table") {
            return Some(k);
        }
        p = if r.starts_with("<!--") {
            k + r.find("-->")? + 3
        } else if r.starts_with("<style") || r.starts_with("<script") {
            let close = if r.starts_with("<style") { "</style" } else { "</script" };
            k + r.find(close)? + close.len()
        } else {
            k + 1
        };
    }
    None
}
/// The letters that a page gives to all the cells: those of the sheet are as good. Only what an office
/// program says of the letters of a cell was chosen by somebody.
struct Usual {
    office: bool,
    font: Option<String>,
    size: Option<f32>,
}
impl Usual {
    fn of(html: &str, rules: &Css) -> Usual {
        let s = rules.said("td", "", "");
        Usual { office: css::from_office(html), font: s.get("font-family").and_then(css::family), size: s.get("font-size").and_then(css::points) }
    }
    fn sift(&self, l: &mut Look) {
        l.font = l.font.take().filter(|f| self.office && self.font.as_ref() != Some(f));
        l.size = l.size.filter(|s| self.office && self.size != Some(*s));
    }
}
/// Ends the cell's line (`<br>`, a block), within the length a cell holds.
fn new_line(t: &mut String) {
    while t.ends_with(' ') {
        t.pop();
    }
    if t.len() < MAX_CELL_TEXT {
        t.push('\n');
    }
}
/// The most text a cell holds.
const MAX_CELL_TEXT: usize = 32_767;

/// Days from the first of 1900 to the first of 1904, which some workbooks count from.
const TO_1904: f64 = 1462.;
/// A number as the page says it: it cannot tell what its dates count from, so it is always 1900.
fn from_1900(l: &Workbook, style: u16, n: Option<f64>) -> Option<f64> {
    n.map(|n| if l.f1904 && l.date_format(style).is_some() { n + TO_1904 } else { n })
}
/// Numbers written next to the text: `sdval` (LibreOffice), `x:num` (Excel) and
/// `data-sheets-value` (Google Sheets).
fn exact_number(a: &[(String, String)], text: &str) -> Option<f64> {
    if let Some(v) = attr(a, "sdval").and_then(|v| v.trim().parse::<f64>().ok()) {
        return Some(v).filter(|v| v.is_finite());
    }
    if let Some(v) = attr(a, "x:num").and_then(|v| v.trim().parse::<f64>().ok()) {
        return Some(v).filter(|v| v.is_finite());
    }
    // {"1":3,"3":1234.5}: type 3 is a number, under key "3".
    if let Some(j) = attr(a, "data-sheets-value") {
        let k = j.find("\"3\":")? + 4;
        let n: String = j[k..].trim_start().chars().take_while(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E')).collect();
        return n.parse::<f64>().ok().filter(|v| v.is_finite());
    }
    let _ = text;
    None
}

/// Whether a cell is a text: the number format of its class or its own, `x:str` (Excel), the end of `sdnum`
/// (LibreOffice) and `data-sheets-value` (Google Sheets). A number that has one written is not.
fn literal(a: &[(String, String)], s: &Said) -> Literal {
    if attr(a, "x:num").is_some() || attr(a, "sdval").is_some() {
        return Literal::No;
    }
    let sheets = || attr(a, "data-sheets-value").is_some_and(|v| v.split_whitespace().collect::<String>().starts_with("{\"1\":2,"));
    if s.is_text() || attr(a, "sdnum").is_some_and(|v| v.trim_end().ends_with(";@")) {
        Literal::Format
    } else if attr(a, "x:str").is_some() || sheets() {
        Literal::Text
    } else {
        Literal::No
    }
}

struct Building {
    text: String,
    look: Look,
    number: Option<f64>,
    days: bool,
    literal: Literal,
    span: (u32, u32),
    /// Characters shown, and how many with each inline format.
    shown: usize,
    marks: [usize; 4],
    colors: HashMap<u32, usize>,
    pieces: Vec<(usize, Piece)>,
    picture: Option<Arc<CellPicture>>,
}
/// Letters of an element inside a cell, over those of the ones around it.
fn piece_css(p: &mut Piece, s: &Said) {
    for (k, v) in s.iter() {
        match k {
            "font-weight" => p.marks[0] = Some(css::is_bold(v)),
            "font-style" => p.marks[1] = Some(css::is_italic(v)),
            "text-decoration" => {
                if v.contains("underline") {
                    p.marks[2] = Some(true);
                }
                if v.contains("line-through") {
                    p.marks[3] = Some(true);
                }
            }
            "color" => p.color = color(v).or(p.color),
            "font-family" => p.font = css::family(v).map(Into::into).or(p.font.take()),
            "font-size" => p.size = css::points(v).or(p.size),
            "vertical-align" => match v {
                "super" => p.position = Some(1),
                "sub" => p.position = Some(-1),
                "baseline" => p.position = Some(0),
                _ => {}
            },
            _ => {}
        }
    }
}
/// Parts with their own letters in a cell of another program.
const MAX_PIECES: usize = 1000;

/// Text of some HTML without tables, to go inside a cell, and what it says of its letters.
pub fn read_fragment(html: &str) -> Option<(String, Vec<(usize, Piece)>)> {
    // Around the text, so that its spaces and what all of it has are not lost.
    const EDGE: char = '\u{E000}';
    let mut n = html.len().min(4096);
    while !html.is_char_boundary(n) {
        n -= 1;
    }
    let head = html[..n].to_ascii_lowercase();
    // What browsers and programs mark as copied, when they do.
    let a = html.find("<!--StartFragment-->").map_or_else(|| head.find("<body").and_then(|i| head[i..].find('>').map(|k| i + k + 1)).unwrap_or(0), |i| i + 20);
    let b = html.find("<!--EndFragment-->").filter(|b| *b >= a).unwrap_or(html.len());
    let body = html.get(a..b)?;
    let lower = body.to_ascii_lowercase();
    if body.len() > 8 << 20 || ["<table", "<td", "<th", "</td", "</t"].iter().any(|t| lower.contains(t)) {
        return None;
    }
    let c = read_html(&format!("<table><tr><td>{EDGE}{body}{EDGE}</td></tr></table>"))?.rows.into_iter().next()?.into_iter().next()?;
    let c = c?;
    // A paragraph starts in a line of its own.
    let text = c.text.strip_prefix(EDGE)?.trim_start_matches('\n');
    let e = c.text.len() - text.len();
    let text = text.trim_end_matches([EDGE, '\n']).to_string();
    let mut runs: Vec<(usize, Piece)> = c.runs.into_iter().map(|(a, p)| (a.saturating_sub(e), p)).filter(|x| x.0 < text.len()).collect();
    // Two at the start: the one of the edge and the one of the text.
    while runs.len() > 1 && runs[1].0 == 0 {
        runs.remove(0);
    }
    Some((text, runs))
}

/// The parts of a text that has lost `skip` bytes in front and has `len`. Empty if they are alike.
fn pieces(v: Vec<(usize, Piece)>, skip: usize, len: usize) -> Vec<(usize, Piece)> {
    let mut o: Vec<(usize, Piece)> = vec![];
    for (a, p) in v {
        let a = a.saturating_sub(skip);
        if a >= len {
            break;
        }
        match o.last_mut() {
            Some(u) if u.0 == a => u.1 = p,
            _ => o.push((a, p)),
        }
    }
    only_partial(&mut o);
    o.dedup_by(|b, a| a.1 == b.1);
    if o.len() < 2 { vec![] } else { o }
}

/// Reads the first table of some HTML; `None` if it has none (then it is pasted as text).
pub fn read_html(html: &str) -> Option<Pasted> {
    read(html, false)
}
/// Reads all there is around and after that table too: a report with two of them, or with some
/// lines over it, goes whole. Each paragraph is a row.
pub fn read_html_page(html: &str) -> Option<Pasted> {
    // What comes after may be too much: the first table alone then, as before.
    read(html, true).or_else(|| read(html, false).map(|p| Pasted { cut: true, ..p }))
}
/// What ends a line of loose text.
fn is_block(name: &str) -> bool {
    matches!(
        name,
        "p" | "div" | "br" | "hr" | "li" | "ul" | "ol" | "dl" | "dt" | "dd" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "pre" | "blockquote" | "section" | "article" | "header" | "footer" | "main" | "nav" | "aside" | "figure" | "figcaption" | "form" | "body" | "caption"
    )
}
fn read(html: &str, page: bool) -> Option<Pasted> {
    let cut = html.len() > MAX_HTML;
    let html = within(html);
    let lower = html.to_ascii_lowercase();
    let start = first_table(&lower)?;
    let rules = Css::of(html);
    let p = read_from(html, &lower, &rules, start, page).map(|x| x.0).filter(|p| !p.rows.is_empty())?;
    Some(Pasted { cut: p.cut || cut, pictures: p.pictures || html[..start].contains(LOST), ..p })
}
/// As much of it as is read.
pub(crate) fn within(html: &str) -> &str {
    let n = html.len().min(MAX_HTML);
    &html[..(0..=n).rev().find(|i| html.is_char_boundary(*i)).unwrap_or(0)]
}
/// Where the next table starts, from `from` on.
pub(crate) fn next_table(lower: &str, from: usize) -> Option<usize> {
    let mut from = from;
    loop {
        let k = from + first_table(&lower[from..])?;
        // `<tablet>` is not one.
        if !lower.as_bytes().get(k + 6).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b':')) {
            return Some(k);
        }
        from = k + 6;
    }
}
/// The table that starts at `start`, without its colours, and where it ends.
pub(crate) fn table_from(html: &str, lower: &str, start: usize) -> (Option<Pasted>, usize) {
    read_from(html, lower, &Css::default(), start, false).map_or((None, html.len()), |(p, e)| ((!p.rows.is_empty()).then_some(p), e))
}
/// Bytes of a title that are looked at, with its tags: in a file it may never end.
const MAX_TITLE: usize = 4096;
/// The `id` of the table whose tag starts there, and where that tag ends.
pub(crate) fn table_id(html: &str, start: usize) -> (Option<String>, usize) {
    let end = html[start..].find('>').map_or(html.len(), |k| start + k);
    (attr(&attributes(&html[start + 1..end]), "id").map(str::trim).filter(|s| !s.is_empty()).map(String::from), end)
}
/// The text of the title of the table whose tag ends at `end`, and how much has been looked at.
pub(crate) fn table_title(html: &str, lower: &str, end: usize) -> (Option<String>, usize) {
    let most = (0..=lower.len().min(end + MAX_TITLE)).rev().find(|k| lower.is_char_boundary(*k)).unwrap_or(0).max(end);
    let lower = &lower[..most];
    let rest = most - lower[end..].trim_start_matches(|c: char| c == '>' || c.is_whitespace()).len();
    if !lower[rest..].starts_with("<caption") {
        return (None, rest - end);
    }
    let stop = lower[rest..].find("</table").map_or(most, |k| rest + k);
    let to = lower[rest..stop].find("</caption").map_or(rest, |k| rest + k);
    let mut o = String::new();
    for part in html[rest..to].split('<').skip(1) {
        o += part.split_once('>').map_or("", |x| x.1);
        if o.len() > 1000 {
            break;
        }
    }
    let title = unescape(&o).split_whitespace().collect::<Vec<_>>().join(" ");
    (Some(title).filter(|s| !s.is_empty()), stop - end)
}
/// How wide an element says that it is, in points.
fn width(rules: &Css, tag: &str, a: &[(String, String)]) -> Option<f32> {
    said(rules, tag, a).get("width").and_then(css::length).or_else(|| css::length(attr(a, "width")?.trim())).filter(|w| *w > 0.)
}
/// The merged cells of a table that has been read, within its rows and its columns: a title over «100 columns»
/// is over those that the other rows have.
fn settle(merged: &mut Vec<Range>, grid: &[Vec<Option<PastedCell>>], (first, from): (usize, usize), widths: &[Option<f32>]) {
    if merged.len() == from {
        return;
    }
    let several = |r: &&Vec<Option<PastedCell>>| r.iter().flatten().nth(1).is_some();
    let rows = &grid[first..];
    let cols = rows.iter().filter(several).map(Vec::len).max().map_or(MAX_SPAN as usize, |n| n.max(widths.len())) as u32;
    let mut k = 0;
    merged.retain_mut(|m| {
        k += 1;
        if k > from {
            (m.f1, m.c1) = (m.f1.min((grid.len() as u32).max(1) - 1), m.c1.min(cols.max(1) - 1).max(m.c0));
        }
        m.f1 >= m.f0 && (m.f1 > m.f0 || m.c1 > m.c0)
    });
}
/// What there is from there on, and where it ends: a table or, with `page`, everything.
fn read_from(html: &str, lower: &str, rules: &Css, start: usize, page: bool) -> Option<(Pasted, usize)> {
    let cut = std::cell::Cell::new(false);
    let usual = Usual::of(html, rules);
    // What its row says of a cell.
    let mut row_look = Look::default();
    let mut widths: Vec<Option<f32>> = vec![];
    let mut tables = 0;
    let mut grid: Vec<Vec<Option<PastedCell>>> = vec![];
    let mut merged: Vec<Range> = vec![];
    // Where the table being read begins, in rows and in `merged`.
    let mut begins = (0, 0);
    // For each column, the first row not covered by a span from above.
    let mut busy: Vec<usize> = vec![];
    // Places in the grid so far, spans included: a few bytes of HTML must not become a huge grid.
    let mut area = 0u64;
    let mut cells = 0u64;
    // The pictures of its cells, and whether some are left out.
    let mut pictures: HashSet<Arc<CellPicture>> = HashSet::new();
    let mut lost = false;
    let mut depth = 0usize;
    let mut row: Option<usize> = None;
    let mut cell: Option<Building> = None;
    // Inline formatting open inside the cell: (tag, bold, italic, underline, strike, colour).
    let mut inline: Vec<(String, [bool; 4], Option<u32>, Piece)> = vec![];
    let mut skip = 0usize;
    // In the text over, between or under the tables, or in the title of one.
    let mut caption = false;
    let mut i = if page { 0 } else { start };
    let b = html.as_bytes();
    let finish = |c: Building, grid: &mut Vec<Vec<Option<PastedCell>>>, busy: &mut Vec<usize>, area: &mut u64, merged: &mut Vec<Range>, f: usize| -> bool {
        let mut look = c.look;
        usual.sift(&mut look);
        let n = c.shown.max(1);
        // Inline formatting counts when it covers the whole text.
        look.bold |= c.marks[0] >= n;
        look.italic |= c.marks[1] >= n;
        look.underline |= c.marks[2] >= n;
        look.strike |= c.marks[3] >= n;
        if let Some((k, _)) = c.colors.iter().find(|x| *x.1 >= n) {
            look.color = Some(*k);
        }
        let blank = |c: char| c == ' ' || c == '\n' || c == '\r' || c == '\t';
        let text = c.text.trim_matches(blank).to_string();
        let runs = if c.pieces.len() > 1 { pieces(c.pieces, c.text.len() - c.text.trim_start_matches(blank).len(), text.len()) } else { vec![] };
        let row = &mut grid[f];
        let mut col = row.len();
        while busy.get(col).is_some_and(|b| *b > f) {
            col += 1;
        }
        if col >= MAX_COLS as usize {
            cut.set(true);
            return true;
        }
        let (rs, cs) = (c.span.0.clamp(1, MAX_SPAN) as usize, (c.span.1.clamp(1, MAX_SPAN) as usize).min(MAX_COLS as usize - col));
        // What the cell covers, and the empty places its row gets before it.
        *area += (rs * cs + (col - row.len())) as u64;
        if *area > MAX_CELLS {
            return false;
        }
        if row.len() < col + cs {
            row.resize(col + cs, None);
        }
        row[col] = Some(PastedCell { text, number: c.number, days: c.days, literal: c.literal, look, runs, picture: c.picture });
        // Two of them are never over each other: this one stops where one from above goes on.
        let free = (1..cs).find(|k| busy.get(col + k).is_some_and(|b| *b > f)).unwrap_or(cs);
        if (rs > 1 || free > 1) && merged.len() < MOST_MERGED {
            merged.push(Range { f0: f as u32, c0: col as u32, f1: (f + rs - 1) as u32, c1: (col + free - 1) as u32 });
        }
        if rs > 1 {
            if busy.len() < col + cs {
                busy.resize(col + cs, 0);
            }
            for b in &mut busy[col..col + cs] {
                *b = (*b).max(f + rs);
            }
        }
        true
    };
    while i < b.len() {
        if b[i] != b'<' {
            let e = html[i..].find('<').map_or(b.len(), |k| i + k);
            if page && skip == 0 && cell.is_none() && (depth == 0 || caption) && !unescape(&html[i..e]).trim().is_empty() {
                cells += 1;
                if cells > MAX_CELLS {
                    return None;
                }
                if grid.len() as u32 >= MAX_ROWS {
                    cut.set(true);
                    break;
                }
                grid.push(vec![]);
                row = Some(grid.len() - 1);
                inline.clear();
                cell = Some(Building { text: String::new(), look: Look::default(), number: None, days: false, literal: Literal::No, span: (1, 1), shown: 0, marks: [0; 4], colors: HashMap::new(), pieces: vec![], picture: None });
            }
            if let (Some(c), 0) = (cell.as_mut(), skip) {
                let raw = &html[i..e];
                // Spaces and line ends of the source are only spaces.
                let t = unescape(&raw.split_whitespace().collect::<Vec<_>>().join(" "));
                let t = if raw.starts_with(char::is_whitespace) && !c.text.is_empty() && !c.text.ends_with([' ', '\n']) { format!(" {t}") } else { t };
                let t = if raw.ends_with(char::is_whitespace) && !t.is_empty() && !t.ends_with(' ') { format!("{t} ") } else { t };
                let n = t.chars().filter(|c| !c.is_whitespace()).count();
                c.shown += n;
                let (mut m, mut col) = ([false; 4], None);
                for x in &inline {
                    for k in 0..4 {
                        m[k] |= x.1[k];
                    }
                    col = x.2.or(col);
                }
                for k in 0..4 {
                    if m[k] {
                        c.marks[k] += n;
                    }
                }
                if let Some(k) = col {
                    *c.colors.entry(k).or_default() += n;
                }
                if c.text.len() < MAX_CELL_TEXT && !t.is_empty() {
                    let mut p = inline.last().map(|x| x.3.clone()).unwrap_or_default();
                    for (m, on) in p.marks.iter_mut().zip([c.look.bold, c.look.italic, c.look.underline, c.look.strike]) {
                        *m = m.or(on.then_some(true));
                    }
                    if c.pieces.len() < MAX_PIECES && c.pieces.last().is_none_or(|x| x.1 != p) {
                        c.pieces.push((c.text.len(), p));
                    }
                    let room = MAX_CELL_TEXT - c.text.len();
                    let k = (0..=t.len().min(room)).rev().find(|k| t.is_char_boundary(*k)).unwrap_or(0);
                    c.text += &t[..k];
                }
            }
            i = e;
            continue;
        }
        if html[i..].starts_with("<!--") {
            i = html[i..].find("-->").map_or(b.len(), |k| i + k + 3);
            continue;
        }
        let e = html[i..].find('>').map_or(b.len(), |k| i + k);
        let tag = &html[i + 1..e.max(i + 1)];
        i = e + 1;
        let closing = tag.starts_with('/');
        let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric() || *c == ':').collect::<String>().to_ascii_lowercase();
        if page && !closing && matches!(name.as_str(), "script" | "style") {
            // What is inside is not HTML: a «<» there opens nothing.
            let close = if name == "script" { "</script" } else { "</style" };
            i = lower[i.min(b.len())..].find(close).map_or(b.len(), |k| i + k);
            i = html[i..].find('>').map_or(b.len(), |k| i + k + 1);
            continue;
        }
        if name == "body" || name == "table" && !closing && depth == 0 {
            // A head without its end.
            skip = 0;
        }
        if page && (depth == 0 || caption) && (is_block(&name) || name == "table") {
            if let (Some(c), Some(f)) = (cell.take(), row) {
                if !finish(c, &mut grid, &mut busy, &mut area, &mut merged, f) {
                    return None;
                }
            }
            row = None;
        }
        if name == "caption" && depth == 1 {
            caption = !closing;
        }
        if matches!(name.as_str(), "script" | "style" | "head" | "title") {
            if closing {
                skip = skip.saturating_sub(1);
            } else if !tag.ends_with('/') {
                skip += 1;
            }
            continue;
        }
        if skip > 0 {
            continue;
        }
        match (name.as_str(), closing) {
            ("table", false) => {
                depth += 1;
                if depth > 64 {
                    return None;
                }
                tables += (depth == 1) as usize;
            }
            ("table", true) => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    if let (Some(c), Some(f)) = (cell.take(), row) {
                        if !finish(c, &mut grid, &mut busy, &mut area, &mut merged, f) {
                        return None;
                    }
                    }
                    if !page {
                        break;
                    }
                    row = None;
                    settle(&mut merged, &grid, begins, &widths);
                    begins = (grid.len(), merged.len());
                    busy.clear();
                    caption = false;
                }
            }
            ("tr", false) if depth == 1 => {
                if let (Some(c), Some(f)) = (cell.take(), row) {
                    if !finish(c, &mut grid, &mut busy, &mut area, &mut merged, f) {
                        return None;
                    }
                }
                if grid.len() as u32 >= MAX_ROWS {
                    cut.set(true);
                    break;
                }
                grid.push(vec![]);
                row = Some(grid.len() - 1);
                inline.clear();
                let a = attributes(tag);
                row_look = Look { fill: attr(&a, "bgcolor").and_then(color), ..Default::default() };
                row_look.align = attr(&a, "align").and_then(|v| side(&v.to_ascii_lowercase()));
                apply_css(&mut row_look, &said(rules, "tr", &a));
                row_look.borders = Default::default();
            }
            ("col", false) if depth == 1 && tables == 1 => {
                let a = attributes(tag);
                let n = attr(&a, "span").and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(1).clamp(1, 1000);
                let n = n.min((MAX_COLS as usize).saturating_sub(widths.len()));
                widths.extend(std::iter::repeat_n(width(rules, "col", &a), n));
            }
            ("td" | "th", false) if depth == 1 => {
                if row.is_none() {
                    grid.push(vec![]);
                    row = Some(grid.len() - 1);
                }
                if let (Some(c), Some(f)) = (cell.take(), row) {
                    if !finish(c, &mut grid, &mut busy, &mut area, &mut merged, f) {
                        return None;
                    }
                }
                cells += 1;
                if cells > MAX_CELLS {
                    return None;
                }
                inline.clear();
                let a = attributes(tag);
                let mut look = row_look.clone();
                look.bold |= name == "th";
                look.fill = attr(&a, "bgcolor").and_then(color).or(look.fill);
                look.align = attr(&a, "align").and_then(|v| side(&v.to_ascii_lowercase())).or(look.align);
                let says = said(rules, &name, &a);
                apply_css(&mut look, &says);
                let span = |k: &str| attr(&a, k).and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(1);
                let number = exact_number(&a, "");
                // Right is where numbers go anyway: not kept as a choice of the cell.
                if number.is_some() && look.align == Some(HAlign::Right) {
                    look.align = None;
                }
                cell = Some(Building { text: String::new(), look, number, days: attr(&a, DAYS).is_some(), literal: literal(&a, &says), span: (span("rowspan"), span("colspan")), shown: 0, marks: [0; 4], colors: HashMap::new(), pieces: vec![], picture: None });
            }
            ("td" | "th", true) if depth == 1 => {
                if let (Some(c), Some(f)) = (cell.take(), row) {
                    if !finish(c, &mut grid, &mut busy, &mut area, &mut merged, f) {
                        return None;
                    }
                }
            }
            ("img", false) if cell.is_some() => {
                if let Some(c) = cell.as_mut().filter(|c| c.picture.is_none()) {
                    if let Some(p) = picture_inside(&attributes(tag)) {
                        c.picture = pictures.get(&p).cloned();
                        if c.picture.is_none() && pictures.len() < MOST_PICTURES {
                            pictures.insert(p.clone());
                            c.picture = Some(p);
                        }
                        lost |= c.picture.is_none();
                    }
                }
            }
            ("br", _) => {
                if let Some(c) = cell.as_mut() {
                    new_line(&mut c.text);
                }
            }
            ("p" | "div" | "li" | "tr", false) => {
                // A block inside a cell (or a nested table's row) starts a new line.
                if let Some(c) = cell.as_mut().filter(|c| !c.text.trim().is_empty() && !c.text.ends_with('\n')) {
                    new_line(&mut c.text);
                }
                // Word processors align the paragraph, and not the cell.
                if let Some(c) = cell.as_mut().filter(|c| c.look.align.is_none() && c.number.is_none() && c.text.trim().is_empty()) {
                    let a = attributes(tag);
                    c.look.align = said(rules, &name, &a).get("text-align").and_then(side).or_else(|| side(&attr(&a, "align")?.to_ascii_lowercase()));
                }
            }
            ("td" | "th", false) => {
                if let Some(c) = cell.as_mut().filter(|c| !c.text.is_empty() && !c.text.ends_with([' ', '\n', '\t'])) {
                    c.text.push(' ');
                }
            }
            (n, false) if cell.is_some() && !tag.ends_with('/') && inline.len() < 256 => {
                let a = attributes(tag);
                let mut l = Look::default();
                // What it says goes on top of what those around it do.
                let mut p = inline.last().map(|x| x.3.clone()).unwrap_or_default();
                match n {
                    "b" | "strong" => (l.bold, p.marks[0]) = (true, Some(true)),
                    "i" | "em" => (l.italic, p.marks[1]) = (true, Some(true)),
                    "u" | "ins" => (l.underline, p.marks[2]) = (true, Some(true)),
                    "s" | "strike" | "del" => (l.strike, p.marks[3]) = (true, Some(true)),
                    "sup" => p.position = Some(1),
                    "sub" => p.position = Some(-1),
                    _ => {}
                }
                l.color = attr(&a, "color").and_then(color);
                p.color = l.color.or(p.color);
                p.font = attr(&a, "face").and_then(css::family).map(Into::into).or(p.font.take());
                let s = said(rules, n, &a);
                apply_css(&mut l, &s);
                piece_css(&mut p, &s);
                inline.push((n.to_string(), [l.bold, l.italic, l.underline, l.strike], l.color, p));
            }
            (n, true) if cell.is_some() => {
                if let Some(k) = inline.iter().rposition(|x| x.0 == n) {
                    inline.truncate(k);
                }
            }
            _ => {}
        }
    }
    if let (Some(c), Some(f)) = (cell.take(), row) {
        if !finish(c, &mut grid, &mut busy, &mut area, &mut merged, f) {
                        return None;
                    }
    }
    // Rows a span reaches below the last one written are not needed.
    while grid.last().is_some_and(|r| r.iter().all(Option::is_none)) {
        grid.pop();
    }
    begins.0 = begins.0.min(grid.len());
    settle(&mut merged, &grid, begins, &widths);
    Some((Pasted { rows: grid, merged, cut: cut.get(), pictures: lost, widths }, i.min(b.len())))
}

impl Pasted {
    /// Whether it can be pasted there: not too many cells, and within the sheet.
    pub fn fits(&self, at: (u32, u32)) -> bool {
        self.misfit(at).is_none()
    }
    fn misfit(&self, at: (u32, u32)) -> Option<&'static str> {
        let rows = self.rows.len() as u64;
        let cols = self.rows.iter().map(|r| r.len()).max().unwrap_or(0) as u64;
        if rows * cols.max(1) > MAX_CELLS {
            Some("Son demasiadas celdas de una vez")
        } else if at.0 as u64 + rows > MAX_ROWS as u64 || at.1 as u64 + cols > MAX_COLS as u64 {
            Some("No cabe en la hoja")
        } else {
            None
        }
    }
}

impl Editor {
    /// The merged cells that arrive with a table, but for those that would cut a table, a matrix or another merged
    /// one. `None` if there are neither these nor others there that would hide what arrives.
    fn merged_there(&self, h: &Sheet, to: Range, t: &Pasted) -> Option<Vec<Range>> {
        let over = |a: &Range, b: &Range| crate::areas::intersect(*a, *b).is_some();
        let cut: Vec<&Range> = h.merged.iter().filter(|m| over(m, &to) && !crate::areas::inside(**m, to)).collect();
        let free = |m: &Range| !cut.iter().any(|x| over(x, m)) && !h.tables.iter().any(|x| over(&x.range, m)) && !h.arrays.wide().any(|x| over(&x.range, m));
        let v: Vec<Range> = t.merged.iter().map(|m| Range { f0: m.f0 + to.f0, f1: m.f1 + to.f0, c0: m.c0 + to.c0, c1: m.c1 + to.c0 }).filter(free).collect();
        (!v.is_empty() || h.merged.iter().any(|m| crate::areas::inside(*m, to))).then_some(v)
    }
    /// Pastes a table from another program at `at`: values as if typed (numbers, dates and
    /// percentages in the language set), the exact number where the program wrote one, and bold,
    /// italic, underline, colours and alignment. One step to undo. Returns the cells written.
    pub fn paste_table(&mut self, l: &mut Workbook, i: usize, at: (u32, u32), t: &Pasted, formats: bool) -> R<Range> {
        let rows = t.rows.len() as u64;
        let cols = t.rows.iter().map(|r| r.len()).max().unwrap_or(0) as u64;
        if let Some(why) = t.misfit(at) {
            return Err(why.into());
        }
        let focus = Range { f0: at.0, c0: at.1, f1: at.0 + rows.max(1) as u32 - 1, c1: at.1 + cols.max(1) as u32 - 1 };
        let merged = if formats && !self.is_csv() { self.merged_there(&l.sheets[i], focus, t) } else { None };
        let over = if self.is_csv() { vec![] } else { Self::may_hide(&l.sheets[i], focus, merged.is_none()) };
        // A picture, or merged cells, change more than the cells.
        if (merged.is_some() || !over.is_empty()) && self.within == 0 {
            return self.whole(l, (i, focus), |s, l| s.unrecorded(|s| s.paste_table(l, i, at, t, formats)));
        }
        let mut pictures = Default::default();
        if !self.is_csv() && t.rows.iter().flatten().flatten().any(|x| x.picture.is_some()) {
            if self.within == 0 {
                return self.whole(l, (i, focus), |s, l| s.unrecorded(|s| s.paste_table(l, i, at, t, formats)));
            }
            pictures = self.bring_pictures(l, t.rows.iter().flatten().flatten().filter_map(|x| x.picture.as_ref()))?;
        }
        if formats {
            self.table_styles()?;
        }
        let csv = self.csv.is_some();
        let mut memo: HashMap<(u16, usize, Option<std::borrow::Cow<'static, str>>), u16> = HashMap::new();
        // Formats told apart by what they are: thousands of cells may share a handful.
        let mut looks: HashMap<String, usize> = HashMap::new();
        let mut letters: HashMap<u16, std::sync::Arc<crate::rich::RunFont>> = HashMap::new();
        let mut v = Vec::with_capacity((rows * cols) as usize);
        for (df, row) in t.rows.iter().enumerate() {
            for (dc, x) in row.iter().enumerate() {
                let (f, c) = (at.0 + df as u32, at.1 + dc as u32);
                let Some(x) = x else {
                    v.push((f, c, Some(Content::empty()), None));
                    continue;
                };
                // Another program's `=…` is text: a web page must not write formulas here.
                let as_text = x.text.starts_with('=') || !x.text.is_empty() && x.literal != Literal::No || x.number.is_none() && crate::input::loses_digits(&x.text);
                let (mut content, mut fmt) = if as_text {
                    let text = Content::from_value(Value::Txt(x.text.chars().take(MAX_CELL_TEXT).collect()));
                    (text, (formats && !csv && x.literal == Literal::Format).then(|| "@".into()))
                } else {
                    let figure = crate::input::plain_figure(&x.text, true).map(|t| self.read(l, i, f, c, &t)).transpose()?;
                    match figure.filter(|r| matches!(r.0.value, Value::Num(_))) {
                        Some(r) => r,
                        None => self.read(l, i, f, c, &x.text)?,
                    }
                };
                // Where the text read means something else than the value the program wrote
                // (another language, fewer decimals shown), the value wins.
                if let Some(mut n) = x.number {
                    // The date that is read in a workbook that counts from 1904.
                    if l.f1904 && (x.days || matches!(content.value, Value::Num(m) if (m - (n - TO_1904)).abs() < 1.)) {
                        n -= TO_1904;
                    }
                    let same = matches!(content.value, Value::Num(m) if (m - n).abs() <= 1e-9 * n.abs().max(1.)) && content.formula.is_none();
                    if !same && !csv {
                        (content, fmt) = (Content::from_value(Value::Num(n)), None);
                    }
                }
                if let Some(p) = &x.picture {
                    let error = || Content::from_value(Value::Error(crate::error_code("#VALUE!")));
                    (content, fmt) = (pictures.content(p).unwrap_or_else(error), None);
                }
                let base = l.sheets[i].style(f, c);
                let style = if formats || fmt.is_some() {
                    let n = looks.len();
                    let k = *looks.entry(format!("{:?}", x.look)).or_insert(n);
                    let key = (base, if formats { k } else { usize::MAX }, fmt.clone());
                    match memo.get(&key) {
                        Some(s) => Some(*s),
                        None => {
                            let mut s = base;
                            if formats {
                                for r in x.look.restyles() {
                                    s = self.derive(l, s, &r)?;
                                }
                            }
                            if let Some(k) = fmt {
                                s = self.derive(l, s, &Restyle::Format(k.into()))?;
                            }
                            memo.insert(key, s);
                            Some(s)
                        }
                    }
                } else {
                    None
                };
                if formats && !csv && !x.runs.is_empty() && matches!(&content.value, Value::Txt(t) if *t == x.text) {
                    let s = style.unwrap_or(base);
                    let letters = match letters.get(&s) {
                        Some(k) => k.clone(),
                        None => {
                            let k = self.letters_of(l, s)?;
                            letters.insert(s, k.clone());
                            k
                        }
                    };
                    let r = Rich::with_pieces(&x.text, &x.runs, letters);
                    content = self.rich_content(l, s, content, &r)?.0;
                }
                v.push((f, c, Some(content), style.filter(|s| *s != base)));
            }
        }
        let r = focus;
        if let Some(m) = merged.as_ref().filter(|m| !m.is_empty()) {
            // All of a merged cell looks like its first one: its borders are those of the ones at the edges.
            let mut firsts: HashMap<(u32, u32), Option<u16>> = m.iter().map(|m| ((m.f0, m.c0), None)).collect();
            for (f, c, _, style) in &v {
                if let Some(x) = firsts.get_mut(&(*f, *c)) {
                    *x = *style;
                }
            }
            let mut covered: HashMap<(u32, u32), Option<u16>> = HashMap::new();
            for m in m {
                let style = firsts.get(&(m.f0, m.c0)).copied().flatten();
                covered.extend((m.f0..=m.f1).flat_map(|f| (m.c0..=m.c1).map(move |c| (f, c))).skip(1).map(|p| (p, style)));
            }
            v.retain(|x| !covered.contains_key(&(x.0, x.1)));
            v.extend(covered.into_iter().map(|((f, c), style)| (f, c, Some(Content::empty()), style)));
            v.sort_unstable_by_key(|x| (x.0, x.1));
        }
        self.change(l, i, v, r)?;
        self.unmerge_hiding(l, i, r, &over);
        if let Some(m) = merged {
            self.merge_pasted(l, i, r, m)?;
        }
        self.heights(l, i, (r.f0..=r.f1).collect());
        Ok(r)
    }
}

#[cfg(test)]
#[path = "clip_table_tests.rs"]
mod tests;
