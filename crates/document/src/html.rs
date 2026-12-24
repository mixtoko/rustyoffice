//! Tolerant reading of the HTML other applications leave on the clipboard: paragraphs with
//! bold, italic, underline, strikethrough, links, headings, lists and simple tables.
//! It is untrusted data: limited size and depth, no scripts or styles.

const MAX: usize = 4 << 20;
const MAX_BLOCKS: usize = 20_000;
/// Cells of all the tables together, with the empty ones that even up their rows.
const MAX_CELLS: usize = 100_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HtmlRun {
    /// With `\n` where a line breaks and, in a cell, [`PARAGRAPH`] where another paragraph starts.
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub overline: bool,
    pub link: Option<String>,
    /// Superscript (1) or subscript (-1).
    pub raised: i8,
    /// Program text, in a fixed-width font.
    pub code: bool,
}
/// Between two paragraphs of a cell.
pub const PARAGRAPH: char = '\u{2029}';
/// The list an item belongs to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HtmlList {
    pub numbered: bool,
    pub level: u8,
    /// Which list of the page, counting only the outermost ones: each has its own numbers.
    pub index: u16,
    /// The number where that outermost one begins.
    pub start: u16,
}
#[derive(Clone, Debug, PartialEq)]
pub enum HtmlBlock {
    Paragraph {
        /// Heading level: 0 is `h1`.
        title: Option<u8>,
        list: Option<HtmlList>,
        chunks: Vec<HtmlRun>,
    },
    /// Rows of cells, one for each column.
    Table(Vec<Vec<HtmlCell>>),
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HtmlCell {
    pub chunks: Vec<HtmlRun>,
    pub merge: Merge,
}
/// How a cell takes part in those that are merged.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Merge {
    #[default]
    Alone,
    /// The first one: the columns it takes, and whether it goes on below.
    First(u16, bool),
    /// Goes on from the row above, with the same columns.
    Up(u16),
    /// Taken by the one on its left.
    Left,
}

#[derive(Clone, Default)]
struct Style {
    bold: bool,
    italic: bool,
    underline: bool,
    overline: bool,
    strike: bool,
    link: Option<String>,
    raised: i8,
    code: bool,
}

pub(crate) fn entity(s: &str) -> Option<char> {
    Some(match s {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "laquo" => '«',
        "raquo" => '»',
        "iexcl" => '¡',
        "iquest" => '¿',
        "euro" => '€',
        "copy" => '©',
        "reg" => '®',
        "deg" => '°',
        "middot" => '·',
        "bull" => '•',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        _ => {
            let n = s.strip_prefix('#')?;
            let v = match n.strip_prefix(['x', 'X']) {
                Some(h) => u32::from_str_radix(h, 16).ok()?,
                None => n.parse().ok()?,
            };
            char::from_u32(v).filter(|c| !c.is_control() || matches!(c, '\t' | '\n'))?
        }
    })
}
pub(crate) fn unescape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut r = s;
    while let Some(i) = r.find('&') {
        o.push_str(&r[..i]);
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
    o.push_str(r);
    o
}
/// Value of an attribute of a tag already in lower case.
pub(crate) fn attribute(tag: &str, name: &str) -> Option<String> {
    let l = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = l[from..].find(name).map(|i| i + from) {
        from = i + name.len();
        let before = l[..i].chars().last();
        if !before.is_some_and(char::is_whitespace) {
            continue;
        }
        let rest = l[from..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else { continue };
        let rest = rest.trim_start();
        let k = tag.len() - rest.len();
        let original = &tag[k..];
        let v = match original.chars().next() {
            Some(q @ ('"' | '\'')) => original[1..].split(q).next().unwrap_or(""),
            _ => original.split(|c: char| c.is_whitespace() || c == '>').next().unwrap_or(""),
        };
        return Some(unescape(v));
    }
    None
}

pub fn read(html: &str) -> Vec<HtmlBlock> {
    let html = &html[..html.len().min(MAX)];
    let html = &html[..(0..=html.len()).rev().find(|i| html.is_char_boundary(*i)).unwrap_or(0)];
    // What is between the fragment markers, if there are any.
    let html = match (html.find("<!--StartFragment-->"), html.find("<!--EndFragment-->")) {
        (Some(a), Some(b)) if a < b => &html[a + 20..b],
        _ => html,
    };
    let mut l = Reader { v: vec![], current: vec![], stack: vec![Style::default()], title: None, lists: vec![], count: 0, table: None, wide: 1, cells: MAX_CELLS, down: vec![], span: (1, 1), cell: None, next_paragraph: false, pre: false, hidden: None };
    let mut r = html;
    while !r.is_empty() && l.v.len() < MAX_BLOCKS {
        if let Some(c) = r.strip_prefix("<!--") {
            r = c.find("-->").map_or("", |f| &c[f + 3..]);
            continue;
        }
        let Some(i) = r.find('<') else {
            l.text(r);
            break;
        };
        l.text(&r[..i]);
        r = &r[i..];
        let Some(f) = r.find('>') else { break };
        let tag = &r[1..f];
        r = &r[f + 1..];
        let closes = tag.starts_with('/');
        let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        // Scripts and styles are not read.
        if !closes && matches!(name.as_str(), "script" | "style" | "head" | "title") {
            let end = format!("</{name}");
            r = r.to_ascii_lowercase().find(&end).map_or("", |k| {
                let rest = &r[k..];
                rest.find('>').map_or("", |g| &rest[g + 1..])
            });
            continue;
        }
        l.on_tag(&name, tag, closes);
    }
    l.close_paragraph();
    l.v
}

/// Without the spaces and the line breaks at the end.
fn trim_end(v: &mut Vec<HtmlRun>) {
    while let Some(u) = v.last_mut() {
        u.text.truncate(u.text.trim_end().len());
        if !u.text.is_empty() {
            break;
        }
        v.pop();
    }
    v.retain(|t| !t.text.is_empty());
}

struct Reader {
    v: Vec<HtmlBlock>,
    current: Vec<HtmlRun>,
    stack: Vec<Style>,
    title: Option<u8>,
    /// Open lists: numbered or not, and where they begin.
    lists: Vec<(bool, u16)>,
    table: Option<Vec<Vec<HtmlCell>>>,
    cell: Option<Vec<HtmlRun>>,
    /// What comes next in the cell is another paragraph.
    next_paragraph: bool,
    /// Columns of the widest row of the table.
    wide: usize,
    /// Cells that the tables from here on may have.
    cells: usize,
    /// Outermost lists so far.
    count: u16,
    /// Rows each column of the table is still taken by a cell from above.
    down: Vec<u16>,
    /// Columns and rows of the open cell.
    span: (u16, u16),
    /// Inside `pre`: spaces and lines as they are.
    pre: bool,
    /// Inside something not shown: its tag and how many of them are open.
    hidden: Option<(String, u32)>,
}
impl Reader {
    fn text(&mut self, s: &str) {
        if s.is_empty() || self.hidden.is_some() {
            return;
        }
        if self.pre && self.cell.is_none() {
            for (i, l) in unescape(s).lines().enumerate() {
                if self.v.len() >= MAX_BLOCKS {
                    return;
                }
                if i > 0 {
                    self.close_paragraph();
                }
                if !l.is_empty() {
                    let e = self.stack.last().cloned().unwrap_or_default();
                    self.current.push(HtmlRun { text: l.into(), bold: e.bold, italic: e.italic, underline: e.underline, strike: e.strike, overline: e.overline, link: e.link, raised: e.raised, code: true });
                }
            }
            if s.ends_with('\n') {
                self.close_paragraph();
            }
            return;
        }
        // HTML whitespace counts as one space.
        let t = unescape(s);
        let mut x = String::with_capacity(t.len());
        for c in t.chars() {
            if c.is_whitespace() && c != '\u{a0}' {
                if !x.ends_with(' ') {
                    x.push(' ');
                }
            } else {
                x.push(if c == '\u{a0}' { ' ' } else { c });
            }
        }
        let target = if self.cell.is_some() { self.cell.as_mut() } else { Some(&mut self.current) };
        let Some(d) = target else { return };
        if self.next_paragraph && !x.trim().is_empty() {
            if let Some(u) = d.last_mut() {
                u.text.truncate(u.text.trim_end().len());
                u.text.push(PARAGRAPH);
            }
            self.next_paragraph = false;
        }
        if d.is_empty() || d.last().is_some_and(|t| t.text.ends_with(['\n', ' ', PARAGRAPH])) {
            x = x.trim_start().to_string();
        }
        if x.is_empty() {
            return;
        }
        let e = self.stack.last().cloned().unwrap_or_default();
        let new = HtmlRun { text: x, bold: e.bold, italic: e.italic, underline: e.underline, strike: e.strike, overline: e.overline, link: e.link, raised: e.raised, code: e.code };
        match d.last_mut() {
            Some(u) if HtmlRun { text: String::new(), ..u.clone() } == HtmlRun { text: String::new(), ..new.clone() } => u.text.push_str(&new.text),
            _ => d.push(new),
        }
    }
    fn close_paragraph(&mut self) {
        trim_end(&mut self.current);
        if self.current.is_empty() {
            return;
        }
        let chunks = std::mem::take(&mut self.current);
        let list = self.lists.last().filter(|_| self.title.is_none()).map(|n| HtmlList { numbered: n.0, level: (self.lists.len() - 1).min(8) as u8, index: self.count, start: self.lists[0].1 });
        self.v.push(HtmlBlock::Paragraph { title: self.title, list, chunks });
    }
    /// Whether the table may have a row of that width, or one row more.
    fn fits(&self, width: usize, more: bool) -> bool {
        let rows = self.table.as_ref().map_or(0, |t| t.len()) + more as usize;
        rows * self.wide.max(width) <= self.cells
    }
    /// Leaves empty the columns the cells from above still take.
    fn taken(&mut self, whole_row: bool) {
        while let Some(k) = self.table.as_ref().and_then(|t| t.last()).map(|f| f.len()) {
            if !self.fits(k + 1, false) {
                return;
            }
            match self.down.get_mut(k) {
                Some(d) if *d > 0 => *d -= 1,
                Some(_) if whole_row => {}
                _ => return,
            }
            self.wide = self.wide.max(k + 1);
            if let Some([.., above, f]) = self.table.as_deref_mut() {
                let merge = match above.get(k).map(|c| c.merge) {
                    Some(Merge::First(n, _) | Merge::Up(n)) => Merge::Up(n),
                    Some(Merge::Left) => Merge::Left,
                    _ => Merge::Alone,
                };
                f.push(HtmlCell { chunks: vec![], merge });
            }
        }
    }
    fn on_tag(&mut self, n: &str, tag: &str, closes: bool) {
        if let Some((name, open)) = &mut self.hidden {
            if name == n {
                *open = if closes { *open - 1 } else { *open + 1 };
                if *open == 0 {
                    self.hidden = None;
                }
            }
            return;
        }
        if !closes && !matches!(n, "br" | "img" | "hr" | "meta" | "link" | "input" | "col" | "wbr" | "li" | "td" | "th" | "tr") && attribute(tag, "style").is_some_and(|s| s.to_lowercase().replace(' ', "").contains("display:none")) {
            self.hidden = Some((n.into(), 1));
            return;
        }
        let block = matches!(n, "p" | "div" | "li" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "blockquote" | "pre" | "section" | "article" | "header" | "footer" | "ul" | "ol" | "table" | "tr");
        if block && self.cell.is_none() {
            self.close_paragraph();
        } else if block && self.cell.as_ref().is_some_and(|c| !c.is_empty()) {
            self.next_paragraph = true;
        }
        match n {
            "br" => {
                // At the start of a paragraph there is no line to end.
                let d = self.cell.as_mut().unwrap_or(&mut self.current);
                if let Some(u) = d.last_mut().filter(|_| !self.next_paragraph) {
                    u.text.push('\n');
                }
                return;
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.title = (!closes).then(|| n[1..].parse::<u8>().unwrap_or(1).saturating_sub(1).min(2));
                return;
            }
            "pre" => {
                self.pre = !closes;
                return;
            }
            "ul" | "ol" => {
                if !closes && self.lists.is_empty() {
                    self.count = self.count.saturating_add(1);
                }
                if closes {
                    self.lists.pop();
                } else if self.lists.len() < 10 {
                    // Up to the highest that Word takes.
                    let start = attribute(tag, "start").filter(|_| n == "ol").and_then(|v| v.trim().parse().ok()).filter(|n| *n <= 32_767);
                    self.lists.push((n == "ol", start.unwrap_or(1)));
                }
                return;
            }
            "table" => {
                if closes {
                    if let Some(t) = self.table.take().filter(|t| !t.is_empty()) {
                        self.cells = self.cells.saturating_sub(t.len() * self.wide);
                        self.v.push(HtmlBlock::Table(t));
                    }
                } else if self.table.is_none() {
                    self.table = Some(vec![]);
                    self.wide = 1;
                    self.down.clear();
                } else {
                    // Tables inside tables: their text goes to the cell.
                }
                return;
            }
            "tr" => {
                if !closes && self.table.as_ref().is_some_and(|t| !t.is_empty()) {
                    self.taken(true);
                }
                let fits = self.fits(1, true);
                if let (true, false, Some(t)) = (fits, closes, self.table.as_mut()) {
                    if t.len() < 1000 {
                        t.push(vec![]);
                    }
                }
                return;
            }
            "td" | "th" => {
                if closes {
                    let mut c = self.cell.take().unwrap_or_default();
                    trim_end(&mut c);
                    self.next_paragraph = false;
                    self.taken(false);
                    let (cols, rows) = std::mem::replace(&mut self.span, (1, 1));
                    let k = self.table.as_ref().and_then(|t| t.last()).map_or(64, |f| f.len());
                    let end = (k + cols as usize).min(64);
                    let fits = k < 64 && self.fits(end, false);
                    if let Some(f) = self.table.as_mut().and_then(|t| t.last_mut()).filter(|_| fits) {
                        self.wide = self.wide.max(end);
                        let merge = if end > k + 1 || rows > 1 { Merge::First((end - k) as u16, rows > 1) } else { Merge::Alone };
                        f.push(HtmlCell { chunks: c, merge });
                        f.resize(end, HtmlCell { chunks: vec![], merge: Merge::Left });
                        if self.down.len() < end {
                            self.down.resize(end, 0);
                        }
                        self.down[k..end].fill(rows - 1);
                    }
                    self.stack.truncate(1);
                } else if self.table.is_some() {
                    if self.table.as_ref().is_some_and(|t| t.is_empty()) && self.fits(1, true) {
                        self.table.as_mut().map(|t| t.push(vec![]));
                    }
                    self.cell = Some(vec![]);
                    self.next_paragraph = false;
                    let n_of = |a: &str| attribute(tag, a).and_then(|v| v.trim().parse::<u16>().ok()).unwrap_or(1).clamp(1, 1000);
                    self.span = (n_of("colspan"), n_of("rowspan"));
                    if n == "th" {
                        let mut e = self.stack.last().cloned().unwrap_or_default();
                        e.bold = true;
                        self.stack.push(e);
                    }
                }
                return;
            }
            "img" | "hr" | "meta" | "link" | "input" => return,
            _ => {}
        }
        if block {
            return;
        }
        if closes {
            if self.stack.len() > 1 {
                self.stack.pop();
            }
            return;
        }
        // Format tags and `span` with a style.
        let mut e = self.stack.last().cloned().unwrap_or_default();
        match n {
            "b" | "strong" => e.bold = true,
            "i" | "em" | "cite" | "var" => e.italic = true,
            "u" | "ins" => e.underline = true,
            "s" | "strike" | "del" => e.strike = true,
            "sup" => e.raised = 1,
            "sub" => e.raised = -1,
            "code" | "kbd" | "samp" | "tt" => e.code = true,
            "a" => e.link = attribute(tag, "href").filter(|h| crate::edit::is_valid_target(h).is_some()),
            _ => {}
        }
        if let Some(st) = attribute(tag, "style") {
            let st = st.to_lowercase().replace(' ', "");
            if st.contains("font-weight:bold") || st.contains("font-weight:700") || st.contains("font-weight:600") || st.contains("font-weight:800") {
                e.bold = true;
            }
            if st.contains("font-weight:normal") || st.contains("font-weight:400") {
                e.bold = false;
            }
            if st.contains("font-style:italic") {
                e.italic = true;
            }
            if st.contains("text-decoration:underline") || st.contains("text-decoration-line:underline") {
                e.underline = true;
            }
            if st.contains("text-decoration") && st.contains("overline") {
                e.overline = true;
            }
            if st.contains("line-through") {
                e.strike = true;
            }
        }
        // What is not closed (or closed badly) must not grow without limit.
        if self.stack.len() < 200 {
            self.stack.push(e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_format_headings_lists_and_tables() {
        let h = "<html><head><style>p{}</style></head><body><!--StartFragment--><h1>Título</h1><p>Hola <b>negrita</b> y <span style=\"font-style: italic\">cursiva</span> &amp; <a href=\"https://x.es\">enlace</a><a href=\"javascript:x\">malo</a></p>\
                 <ul><li>uno</li><li>dos</li></ul><ol><li>tres</li></ol><table><tr><th>A</th><td>B</td></tr><tr><td>C</td><td>D &lt;</td></tr></table><p>fin<br>línea</p><script>alert(1)</script><!--EndFragment--></body></html>";
        let v = read(h);
        assert_eq!(v.len(), 7, "{v:#?}");
        assert!(matches!(&v[0], HtmlBlock::Paragraph { title: Some(0), .. }));
        let HtmlBlock::Paragraph { chunks, .. } = &v[1] else { panic!() };
        let t: Vec<(&str, bool, bool, Option<&str>)> = chunks.iter().map(|t| (t.text.as_str(), t.bold, t.italic, t.link.as_deref())).collect();
        assert_eq!(t, [("Hola ", false, false, None), ("negrita", true, false, None), (" y ", false, false, None), ("cursiva", false, true, None), (" & ", false, false, None), ("enlace", false, false, Some("https://x.es")), ("malo", false, false, None)]);
        assert!(matches!(&v[2], HtmlBlock::Paragraph { list: Some(HtmlList { numbered: false, .. }), .. }));
        assert!(matches!(&v[4], HtmlBlock::Paragraph { list: Some(HtmlList { numbered: true, .. }), .. }));
        let HtmlBlock::Table(t) = &v[5] else { panic!() };
        assert_eq!(t.len(), 2);
        assert!(t[0][0].chunks[0].bold && t[1][1].chunks[0].text == "D <");
        assert!(matches!(&v[6], HtmlBlock::Paragraph { chunks, .. } if chunks[0].text == "fin\nlínea"));
    }
    #[test]
    fn reads_nested_lists_code_spans_and_hidden_parts() {
        let h = "<ul><li>a<ul><li>b</li></ul></li><li>c</li></ul><ol><li>d</li></ol><ol><li>e</li></ol>\
                 <pre>x {\n  y\n}</pre><p>m<sup>2</sup></p><div style='display: none'><div>no</div>no</div>\
                 <table><tr><td rowspan=2>1</td><td colspan=2>2</td><td>3</td></tr><tr><td>4</td><td>5</td><td>6</td></tr></table>";
        let v = read(h);
        let lists: Vec<_> = v.iter().filter_map(|b| if let HtmlBlock::Paragraph { list: Some(l), .. } = b { Some((l.numbered, l.level, l.index)) } else { None }).collect();
        assert_eq!(lists, [(false, 0, 1), (false, 1, 1), (false, 0, 1), (true, 0, 2), (true, 0, 3)]);
        let text = |b: &HtmlBlock| if let HtmlBlock::Paragraph { chunks, .. } = b { chunks.iter().map(|c| c.text.as_str()).collect() } else { String::new() };
        assert_eq!(v[5..9].iter().map(text).collect::<Vec<_>>(), ["x {", "  y", "}", "m2"]);
        assert!(matches!(&v[8], HtmlBlock::Paragraph { chunks, .. } if chunks[1].raised == 1));
        let HtmlBlock::Table(t) = &v[9] else { panic!("{v:?}") };
        let rows: Vec<String> = t.iter().map(|f| f.iter().map(|c| c.chunks.first().map_or("-", |r| r.text.as_str())).collect()).collect();
        assert_eq!(rows, ["12-3", "-456"]);
        assert_eq!([t[0][0].merge, t[0][1].merge, t[0][2].merge, t[1][0].merge, t[1][1].merge], [Merge::First(1, true), Merge::First(2, false), Merge::Left, Merge::Up(1), Merge::Alone]);
        // Several paragraphs in a cell.
        let v = read("<table><tr><td><p>a <b>b</b></p><p>c<br>d<br></p></td></tr></table>");
        let HtmlBlock::Table(t) = &v[0] else { panic!("{v:?}") };
        assert_eq!(t[0][0].chunks.iter().map(|r| r.text.as_str()).collect::<String>(), "a b\u{2029}c\nd");
    }
    #[test]
    fn tables_do_not_grow_without_limit() {
        let big = format!("<table><tr><td colspan=64 rowspan=1000>x</td></tr>{}</table>", "<tr>".repeat(1000));
        let uneven = format!("<table>{}<tr><td colspan=64>x</td></tr></table>", "<tr>".repeat(999));
        for h in [big.repeat(50), uneven.repeat(50), "<table><tr><td>x</td></tr></table>".repeat(200), "<table><tr></table>".repeat(200_000)] {
            let v = read(&h);
            let cells: usize = v.iter().map(|b| if let HtmlBlock::Table(t) = b { t.len() * t.iter().map(|f| f.len()).max().unwrap_or(0).max(1) } else { 0 }).sum();
            assert!(!v.is_empty() && cells <= MAX_CELLS, "{cells}");
        }
    }
    #[test]
    fn broken_input_does_not_fail() {
        for h in ["<", "<b", "&#xFFFFFFFF;", "&#0;<p>a", "<table><td>x", "</b></b></i><p>", &"<b>".repeat(10_000), "<a href=>x</a>", "<p style=>x", "ñ<p>á&", "<table><tr><td colspan=9999 rowspan=9999>x</td></tr><tr></tr></table>", "<p style=display:none>x"] {
            let _ = read(h);
        }
    }
}
