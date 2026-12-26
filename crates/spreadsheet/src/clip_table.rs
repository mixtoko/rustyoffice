//! Cells on the clipboard for other programs: a copied range as tab-separated text and as an HTML
//! table (values, numbers that LibreOffice, Excel and Google Sheets read back exactly, bold,
//! italic, colours, alignment, merged cells and column widths), and HTML tables from spreadsheets
//! and web pages turned into cells. The HTML is untrusted data: size, cell and span limits.
use crate::cell_pictures::CellPicture;
use crate::edit::{Content, Editor, R, MAX_CELLS};
use crate::eval::Value;
use crate::rich::{only_partial, Piece, Rich};
use crate::styles::HAlign;
use crate::stylize::Restyle;
use crate::{Range, Sheet, Workbook, MAX_COLS, MAX_ROWS};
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
    /// Changes that make a cell look like this; the font and size are left to the sheet.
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
        v
    }
}

/// A copied cell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CopiedCell {
    pub col: u32,
    pub text: String,
    pub number: Option<f64>,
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

impl Table {
    /// What is shown in range `r` of sheet `h`, as `copy` puts it on the clipboard.
    pub fn copy(l: &Workbook, h: &Sheet, r: Range) -> Table {
        let mut rows = vec![];
        let mut t = Self::by_rows(l, h, r, &mut |_, row| rows.push(row));
        t.rows.append(&mut rows);
        t
    }
    /// The text of `copy`, without keeping the cells: of a big sheet they take hundreds of MB.
    pub fn text_of(l: &Workbook, h: &Sheet, r: Range) -> String {
        let mut s = String::new();
        let t = Self::by_rows(l, h, r, &mut |cols, row| push_row(&mut s, &row, cols));
        if t.single { t.tsv() } else { s }
    }
    /// Gives each row to `each`, with how many columns are written of it at least. One cell alone goes in what it returns.
    fn by_rows(l: &Workbook, h: &Sheet, r: Range, each: &mut dyn FnMut(u32, Vec<CopiedCell>)) -> Table {
        let mut t = Table::default();
        let mut ids: HashMap<(u16, Option<u32>, bool), u16> = HashMap::new();
        let mut look_of = |style: u16, color: Option<u32>, number: bool, t: &mut Table| -> u16 {
            *ids.entry((style, color, number)).or_insert_with(|| {
                let e = l.styles.style(style);
                let f = l.styles.font(e);
                let base = crate::styles::Font::default();
                t.looks.push(Look {
                    bold: f.bold,
                    italic: f.italic,
                    underline: f.underline,
                    strike: f.strike,
                    color: color.or(f.color).filter(|c| *c & 0xFFFFFF != 0),
                    fill: e.fill,
                    align: match e.h {
                        HAlign::General if number => Some(HAlign::Right),
                        HAlign::General | HAlign::Fill => None,
                        a => Some(a),
                    },
                    font: (f.name != base.name && !f.name.is_empty()).then(|| f.name.clone()),
                    size: (f.size != base.size && f.size > 0.).then_some(f.size),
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
                let look = look_of(x.style, s.formatted.color, s.number.is_some(), &mut t);
                row.push(CopiedCell { col: 0, text: s.formatted.text.replace('\u{2007}', " "), number: s.number, look, span: None, rich: rich(x), picture });
            }
            t.rows.push(row);
            t.widths.push(h.width.size(r.c0) as f32);
            return t;
        }
        let (f1, c1) = (r.f1.min(h.used.0.saturating_sub(1)), r.c1.min(h.used.1.saturating_sub(1)));
        t.cols = c1.max(r.c0) - r.c0 + 1;
        t.widths = (r.c0..=c1.max(r.c0)).map(|c| h.width.size(c) as f32).collect();
        let merges: Vec<Range> = h.merged.iter().filter(|m| m.f0 >= r.f0 && m.c0 >= r.c0 && m.f0 <= f1 && m.c0 <= c1).copied().collect();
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
            let mut row = vec![];
            for x in h.row(f).iter().filter(|x| x.col as u32 >= r.c0 && x.col as u32 <= c1) {
                let s = l.text(h, x);
                let mut text = s.formatted.text;
                if !text.is_ascii() {
                    text = text.replace('\u{2007}', " ");
                }
                size += text.len() + 1;
                let look = look_of(x.style, s.formatted.color, s.number.is_some(), &mut t);
                let picture = t.picture(l, x);
                let c = x.col as u32;
                let span = merges.iter().find(|m| m.f0 == f && m.c0 == c).map(|m| (m.f1.min(f1) - m.f0 + 1, m.c1.min(c1) - m.c0 + 1));
                row.push(CopiedCell { col: c - r.c0, text, number: s.number, look, span, rich: rich(x), picture });
            }
            // Merges whose first cell is empty still cover their area.
            let empty: Vec<Range> = merges.iter().filter(|m| m.f0 == f && !row.iter().any(|x: &CopiedCell| x.col == m.c0 - r.c0)).copied().collect();
            for m in empty {
                let k = row.partition_point(|x| x.col < m.c0 - r.c0);
                row.insert(k, CopiedCell { col: m.c0 - r.c0, span: Some((m.f1.min(f1) - m.f0 + 1, m.c1.min(c1) - m.c0 + 1)), ..Default::default() });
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
                        }
                        let css = match self.looks.get(x.look as usize) {
                            // Each part says how its letters are.
                            Some(k) if x.rich.is_some() => Look { fill: k.fill, align: k.align, ..Default::default() }.css(),
                            k => k.map(Look::css).unwrap_or_default(),
                        };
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
    pub look: Look,
    /// Where the letters change, and what is said of them; empty if they are all the same.
    pub runs: Vec<(usize, Piece)>,
    /// The picture that it is, copied in RustyCalc.
    pub picture: Option<Arc<CellPicture>>,
}
/// Cells by row and column, after spreading the merged ones.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pasted {
    pub rows: Vec<Vec<Option<PastedCell>>>,
    /// It was too much, and some of it is not here.
    pub cut: bool,
    /// Some of its cells were pictures in RustyCalc, and here they are not.
    pub pictures: bool,
}

const MAX_HTML: usize = 16 << 20;
const MAX_SPAN: u32 = 1000;

fn entity(s: &str) -> Option<char> {
    Some(match s {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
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

const NAMED: [(&str, u32); 20] = [
    ("black", 0x000000), ("white", 0xFFFFFF), ("red", 0xFF0000), ("green", 0x008000), ("blue", 0x0000FF), ("yellow", 0xFFFF00), ("gray", 0x808080),
    ("grey", 0x808080), ("silver", 0xC0C0C0), ("maroon", 0x800000), ("navy", 0x000080), ("purple", 0x800080), ("teal", 0x008080), ("olive", 0x808000),
    ("lime", 0x00FF00), ("aqua", 0x00FFFF), ("cyan", 0x00FFFF), ("fuchsia", 0xFF00FF), ("magenta", 0xFF00FF), ("orange", 0xFFA500),
];
/// A CSS or HTML colour: `#rgb`, `#rrggbb`, `rgb(…)`, `rgba(…)` not transparent, or a basic name.
fn color(s: &str) -> Option<u32> {
    let s = s.trim().trim_end_matches("!important").trim().to_ascii_lowercase();
    if let Some(h) = s.strip_prefix('#') {
        let h: String = h.chars().take_while(char::is_ascii_hexdigit).collect();
        return match h.len() {
            3 => u32::from_str_radix(&h.chars().flat_map(|c| [c, c]).collect::<String>(), 16).ok(),
            6 | 8 => u32::from_str_radix(&h[..6], 16).ok(),
            _ => None,
        };
    }
    if let Some(r) = s.strip_prefix("rgba(").or_else(|| s.strip_prefix("rgb(")) {
        let v: Vec<f32> = r.trim_end_matches(')').split([',', ' ', '/']).filter(|x| !x.is_empty()).filter_map(|x| x.trim_end_matches('%').parse().ok()).collect();
        if v.len() < 3 || v.get(3).is_some_and(|a| *a == 0.) {
            return None;
        }
        let c = |x: f32| x.clamp(0., 255.) as u32;
        return Some(c(v[0]) << 16 | c(v[1]) << 8 | c(v[2]));
    }
    NAMED.iter().find(|n| n.0 == s).map(|n| n.1)
}
/// Applies CSS declarations (`a:b;c:d`) to a look.
fn apply_css(l: &mut Look, css: &str) {
    for d in css.split(';') {
        let Some((k, v)) = d.split_once(':') else { continue };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim().to_ascii_lowercase());
        match k.as_str() {
            "font-weight" => l.bold = v.starts_with("bold") || v.parse::<u32>().is_ok_and(|n| n >= 600),
            "font-style" => l.italic = v.starts_with("italic") || v.starts_with("oblique"),
            "text-decoration" | "text-decoration-line" => {
                l.underline |= v.contains("underline");
                l.strike |= v.contains("line-through");
            }
            "color" => l.color = color(&v).or(l.color),
            "background" | "background-color" => {
                // The first colour in the shorthand (Excel adds `mso-pattern` and the like).
                if let Some(c) = v.split_whitespace().find_map(color).or_else(|| color(&v)) {
                    l.fill = Some(c);
                } else if v.contains("transparent") || v == "none" {
                    l.fill = None;
                }
            }
            "text-align" => {
                l.align = match v.as_str() {
                    "left" | "start" => Some(HAlign::Left),
                    "center" => Some(HAlign::Center),
                    "right" | "end" => Some(HAlign::Right),
                    "justify" => Some(HAlign::Justify),
                    _ => l.align,
                }
            }
            _ => {}
        }
    }
}
/// Most CSS kept for one class, and for all of them: Excel's rules are a few hundred bytes.
const MAX_CLASS_CSS: usize = 4 << 10;
const MAX_RULES_CSS: usize = 1 << 20;
/// Classes of one element that are looked at.
const MAX_CLASSES: usize = 8;
/// Simple class rules of a `<style>` block (`.xl65 {…}`, `td.x {…}`), as Excel writes them.
fn class_rules(css: &str, rules: &mut HashMap<String, String>, total: &mut usize) {
    let mut r = css;
    while let Some(a) = r.find('{') {
        let Some(b) = r[a..].find('}').map(|b| a + b) else { break };
        let decls = &r[a + 1..b];
        let mut seen: Vec<&str> = vec![];
        for sel in r[..a].split(',') {
            let sel = sel.trim();
            let Some((_, class)) = sel.rsplit_once('.') else { continue };
            // `.a,.a,.a` is one rule, not three copies of it.
            if class.is_empty() || !class.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') || seen.contains(&class) || seen.len() >= 64 {
                continue;
            }
            seen.push(class);
            if rules.len() >= 10_000 && !rules.contains_key(class) {
                continue;
            }
            let e = rules.entry(class.to_string()).or_default();
            if e.len() + decls.len() < MAX_CLASS_CSS && *total + decls.len() < MAX_RULES_CSS {
                e.push(';');
                e.push_str(decls);
                *total += decls.len() + 1;
            }
        }
        r = &r[b + 1..];
    }
}
/// Where the first table starts, past comments, scripts and style blocks (whose rules are
/// collected): a `<table` inside them is not one.
fn first_table(html: &str, lower: &str, rules: &mut HashMap<String, String>) -> Option<usize> {
    let mut total = 0;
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
            let end = k + r.find(close)?;
            if r.starts_with("<style") {
                if let Some(g) = lower[k..end].find('>') {
                    class_rules(&html[k + g + 1..end], rules, &mut total);
                }
            }
            end + close.len()
        } else {
            k + 1
        };
    }
    None
}
/// What the classes of an element give, worked out once per `class` value.
fn classes_look(cache: &mut HashMap<(String, bool), Look>, rules: &HashMap<String, String>, classes: &str, th: bool) -> Look {
    let key = (classes.chars().take(512).collect::<String>(), th);
    if let Some(l) = cache.get(&key) {
        return l.clone();
    }
    let mut l = Look { bold: th, ..Default::default() };
    for class in key.0.split_whitespace().take(MAX_CLASSES) {
        if let Some(r) = rules.get(class) {
            apply_css(&mut l, r);
        }
    }
    if cache.len() < 10_000 {
        cache.insert(key, l.clone());
    }
    l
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

struct Building {
    text: String,
    look: Look,
    number: Option<f64>,
    span: (u32, u32),
    /// Characters shown, and how many with each inline format.
    shown: usize,
    marks: [usize; 4],
    colors: HashMap<u32, usize>,
    pieces: Vec<(usize, Piece)>,
    picture: Option<Arc<CellPicture>>,
}
/// Letters of an element inside a cell, over those of the ones around it.
fn piece_css(p: &mut Piece, css: &str) {
    for d in css.split(';') {
        let Some((k, v)) = d.split_once(':') else { continue };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
        let low = v.to_ascii_lowercase();
        match k.as_str() {
            "font-weight" => p.marks[0] = Some(low.starts_with("bold") || low.parse::<u32>().is_ok_and(|n| n >= 600)),
            "font-style" => p.marks[1] = Some(low.starts_with("italic") || low.starts_with("oblique")),
            "text-decoration" | "text-decoration-line" => {
                if low.contains("underline") {
                    p.marks[2] = Some(true);
                }
                if low.contains("line-through") {
                    p.marks[3] = Some(true);
                }
            }
            "color" => p.color = color(&low).or(p.color),
            "font-family" => {
                let n = v.split(',').next().unwrap_or("").trim().trim_matches(['\'', '"']);
                if !n.is_empty() && n.len() < 100 && !n.starts_with('-') && !matches!(n, "inherit" | "serif" | "sans-serif" | "monospace") {
                    p.font = Some(n.into());
                }
            }
            "font-size" => {
                let n = |u: &str| low.strip_suffix(u).and_then(|n| n.trim().parse::<f32>().ok());
                p.size = n("pt").or_else(|| n("px").map(|x| x * 0.75)).map(|s| (s * 10.).round() / 10.).filter(|s| (1. ..=409.).contains(s)).or(p.size);
            }
            "vertical-align" => match low.as_str() {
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
    if body.len() > MAX_HTML / 2 || ["<table", "<td", "<th", "</td", "</t"].iter().any(|t| lower.contains(t)) {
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
    // Styles before the table (Excel puts its classes in the head).
    let mut rules = HashMap::new();
    let start = first_table(html, &lower, &mut rules)?;
    let p = read_from(html, &lower, &rules, start, page).map(|x| x.0).filter(|p| !p.rows.is_empty())?;
    Some(Pasted { cut: p.cut || cut, pictures: p.pictures || html[..start].contains(LOST), ..p })
}
/// As much of it as is read.
pub(crate) fn within(html: &str) -> &str {
    let n = html.len().min(MAX_HTML);
    &html[..(0..=n).rev().find(|i| html.is_char_boundary(*i)).unwrap_or(0)]
}
/// Where the next table starts, from `from` on.
pub(crate) fn next_table(html: &str, lower: &str, from: usize) -> Option<usize> {
    let mut from = from;
    loop {
        let k = from + first_table(&html[from..], &lower[from..], &mut HashMap::new())?;
        // `<tablet>` is not one.
        if !lower.as_bytes().get(k + 6).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b':')) {
            return Some(k);
        }
        from = k + 6;
    }
}
/// The table that starts at `start`, without its colours, and where it ends.
pub(crate) fn table_from(html: &str, lower: &str, start: usize) -> (Option<Pasted>, usize) {
    read_from(html, lower, &HashMap::new(), start, false).map_or((None, html.len()), |(p, e)| ((!p.rows.is_empty()).then_some(p), e))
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
/// What there is from there on, and where it ends: a table or, with `page`, everything.
fn read_from(html: &str, lower: &str, rules: &HashMap<String, String>, start: usize, page: bool) -> Option<(Pasted, usize)> {
    let cut = std::cell::Cell::new(false);
    let mut looks_of_classes = HashMap::new();
    let mut grid: Vec<Vec<Option<PastedCell>>> = vec![];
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
    let finish = |c: Building, grid: &mut Vec<Vec<Option<PastedCell>>>, busy: &mut Vec<usize>, area: &mut u64, f: usize| -> bool {
        let mut look = c.look;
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
        row[col] = Some(PastedCell { text, number: c.number, look, runs, picture: c.picture });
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
                cell = Some(Building { text: String::new(), look: Look::default(), number: None, span: (1, 1), shown: 0, marks: [0; 4], colors: HashMap::new(), pieces: vec![], picture: None });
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
                if !finish(c, &mut grid, &mut busy, &mut area, f) {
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
            }
            ("table", true) => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    if let (Some(c), Some(f)) = (cell.take(), row) {
                        if !finish(c, &mut grid, &mut busy, &mut area, f) {
                        return None;
                    }
                    }
                    if !page {
                        break;
                    }
                    row = None;
                    busy.clear();
                    caption = false;
                }
            }
            ("tr", false) if depth == 1 => {
                if let (Some(c), Some(f)) = (cell.take(), row) {
                    if !finish(c, &mut grid, &mut busy, &mut area, f) {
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
            }
            ("td" | "th", false) if depth == 1 => {
                if row.is_none() {
                    grid.push(vec![]);
                    row = Some(grid.len() - 1);
                }
                if let (Some(c), Some(f)) = (cell.take(), row) {
                    if !finish(c, &mut grid, &mut busy, &mut area, f) {
                        return None;
                    }
                }
                cells += 1;
                if cells > MAX_CELLS {
                    return None;
                }
                inline.clear();
                let a = attributes(tag);
                let mut look = classes_look(&mut looks_of_classes, rules, attr(&a, "class").unwrap_or(""), name == "th");
                if let Some(c) = attr(&a, "bgcolor").and_then(color) {
                    look.fill = Some(c);
                }
                if let Some(al) = attr(&a, "align") {
                    apply_css(&mut look, &format!("text-align:{al}"));
                }
                if let Some(s) = attr(&a, "style") {
                    apply_css(&mut look, s);
                }
                let span = |k: &str| attr(&a, k).and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(1);
                let number = exact_number(&a, "");
                // Right is where numbers go anyway: not kept as a choice of the cell.
                if number.is_some() && look.align == Some(HAlign::Right) {
                    look.align = None;
                }
                cell = Some(Building { text: String::new(), look, number, span: (span("rowspan"), span("colspan")), shown: 0, marks: [0; 4], colors: HashMap::new(), pieces: vec![], picture: None });
            }
            ("td" | "th", true) if depth == 1 => {
                if let (Some(c), Some(f)) = (cell.take(), row) {
                    if !finish(c, &mut grid, &mut busy, &mut area, f) {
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
                    let mut l = Look::default();
                    if let Some(al) = attr(&a, "align") {
                        apply_css(&mut l, &format!("text-align:{al}"));
                    }
                    if let Some(s) = attr(&a, "style") {
                        apply_css(&mut l, s);
                    }
                    c.look.align = l.align;
                }
            }
            ("td" | "th", false) => {
                if let Some(c) = cell.as_mut().filter(|c| !c.text.is_empty() && !c.text.ends_with([' ', '\n', '\t'])) {
                    c.text.push(' ');
                }
            }
            (n, false) if cell.is_some() && !tag.ends_with('/') && inline.len() < 256 => {
                let a = attributes(tag);
                // Classes first: the element's own style wins over them, as in CSS.
                let mut l = classes_look(&mut looks_of_classes, rules, attr(&a, "class").unwrap_or(""), false);
                match n {
                    "b" | "strong" => l.bold = true,
                    "i" | "em" => l.italic = true,
                    "u" | "ins" => l.underline = true,
                    "s" | "strike" | "del" => l.strike = true,
                    _ => {}
                }
                if let Some(c) = attr(&a, "color").and_then(color) {
                    l.color = Some(c);
                }
                if let Some(s) = attr(&a, "style") {
                    apply_css(&mut l, s);
                }
                // What it says goes on top of what those around it do.
                let mut p = inline.last().map(|x| x.3.clone()).unwrap_or_default();
                if let Some(c) = attr(&a, "class") {
                    c.split_whitespace().take(MAX_CLASSES).filter_map(|c| rules.get(c)).for_each(|r| piece_css(&mut p, r));
                }
                match n {
                    "b" | "strong" => p.marks[0] = Some(true),
                    "i" | "em" => p.marks[1] = Some(true),
                    "u" | "ins" => p.marks[2] = Some(true),
                    "s" | "strike" | "del" => p.marks[3] = Some(true),
                    "sup" => p.position = Some(1),
                    "sub" => p.position = Some(-1),
                    _ => {}
                }
                if let Some(f) = attr(&a, "face") {
                    piece_css(&mut p, &format!("font-family:{}", f.replace(';', "")));
                }
                p.color = attr(&a, "color").and_then(color).or(p.color);
                if let Some(s) = attr(&a, "style") {
                    piece_css(&mut p, s);
                }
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
        if !finish(c, &mut grid, &mut busy, &mut area, f) {
                        return None;
                    }
    }
    // Rows a span reaches below the last one written are not needed.
    while grid.last().is_some_and(|r| r.iter().all(Option::is_none)) {
        grid.pop();
    }
    Some((Pasted { rows: grid, cut: cut.get(), pictures: lost }, i.min(b.len())))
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
    /// Pastes a table from another program at `at`: values as if typed (numbers, dates and
    /// percentages in the language set), the exact number where the program wrote one, and bold,
    /// italic, underline, colours and alignment. One step to undo. Returns the cells written.
    pub fn paste_table(&mut self, l: &mut Workbook, i: usize, at: (u32, u32), t: &Pasted, formats: bool) -> R<Range> {
        let rows = t.rows.len() as u64;
        let cols = t.rows.iter().map(|r| r.len()).max().unwrap_or(0) as u64;
        if let Some(why) = t.misfit(at) {
            return Err(why.into());
        }
        // A picture changes more than the cells.
        let mut pictures = Default::default();
        if !self.is_csv() && t.rows.iter().flatten().flatten().any(|x| x.picture.is_some()) {
            let focus = Range { f0: at.0, c0: at.1, f1: at.0 + rows.max(1) as u32 - 1, c1: at.1 + cols.max(1) as u32 - 1 };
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
                let (mut content, mut fmt) = if x.text.starts_with('=') { (Content::from_value(Value::Txt(x.text.clone())), None) } else { self.read(l, i, f, c, &x.text)? };
                // Where the text read means something else than the value the program wrote
                // (another language, fewer decimals shown), the value wins.
                if let Some(n) = x.number {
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
        let r = Range { f0: at.0, c0: at.1, f1: at.0 + rows.max(1) as u32 - 1, c1: at.1 + cols.max(1) as u32 - 1 };
        self.change(l, i, v, r)?;
        self.heights(l, i, (r.f0..=r.f1).collect());
        Ok(r)
    }
}

#[cfg(test)]
#[path = "clip_table_tests.rs"]
mod tests;
