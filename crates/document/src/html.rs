//! Tolerant reading of the HTML other applications leave on the clipboard: paragraphs with
//! bold, italic, underline, strikethrough, links, headings, lists and simple tables.
//! It is untrusted data: limited size and depth, no scripts or styles.

mod looks;
pub mod maths;
use crate::ruby::HtmlRuby;
pub use looks::from_office;

pub(crate) const MAX: usize = 4 << 20;
pub(crate) const MAX_BLOCKS: usize = 20_000;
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
    /// Its look only says what somebody chose for these letters: see `looks`.
    pub color: Option<u32>,
    /// Behind the letters.
    pub highlight: Option<u32>,
    pub font: Option<String>,
    /// In points.
    pub size: Option<f32>,
    /// The equation (`math`) that these letters say.
    pub equation: Option<Box<equations::Equation>>,
    /// The phonetic guide over it. One with no text is none.
    pub ruby: Option<std::sync::Arc<HtmlRuby>>,
}
impl HtmlRun {
    /// All but its text is the same.
    fn alike(&self, o: &HtmlRun) -> bool {
        let look = |r: &HtmlRun| (r.bold, r.italic, r.underline, r.strike, r.overline, r.raised, r.code, r.color, r.highlight, r.size);
        self.equation.is_none() && o.equation.is_none() && look(self) == look(o) && self.link == o.link && self.font == o.font && HtmlRuby::same(&self.ruby, &o.ruby)
    }
}
/// Longest `math` that is read.
const MAX_MATH: usize = 1 << 20;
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
        /// Only of a page of an office program.
        align: Option<crate::Align>,
        chunks: Vec<HtmlRun>,
    },
    /// Rows of cells, one for each column, and its place if the text goes round it.
    Table(Vec<Vec<HtmlCell>>, Option<HtmlFloat>),
}
impl HtmlFloat {
    /// What it measures across, in points: what it says, or what its text needs. `longest`: the
    /// letters of the longest cell of each column.
    pub(crate) fn wide(&self, room: f32, longest: impl Iterator<Item = usize>) -> f32 {
        let w = match self.width {
            Some((v, part)) => if part { v * room } else { v },
            None => longest.map(|n| n.min(100) as f32 * 6. + 12.).sum::<f32>().min(room * 0.6),
        };
        w.clamp(10., room.max(10.))
    }
    pub(crate) fn css(&self) -> String {
        let [top, right, bottom, left] = self.distance.map(|v| (v * 10.).round() / 10.);
        let width = self.width.map_or(String::new(), |(v, part)| if part { format!(";width:{}%", (v * 100.).round()) } else { format!(";width:{}pt", v.round()) });
        format!("float:{};margin:{top}pt {right}pt {bottom}pt {left}pt{width}", if self.right { "right" } else { "left" })
    }
    /// How a DOCX says it.
    pub(crate) fn place(&self) -> String {
        let [top, right, bottom, left] = self.distance.map(|v| (v * 20.) as i32);
        let side = if self.right { "right" } else { "left" };
        format!("<w:tblpPr w:leftFromText=\"{left}\" w:rightFromText=\"{right}\" w:topFromText=\"{top}\" w:bottomFromText=\"{bottom}\" w:vertAnchor=\"text\" w:horzAnchor=\"text\" w:tblpXSpec=\"{side}\" w:tblpY=\"1\"/>")
    }
}
/// A table at a side, with the text round it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HtmlFloat {
    pub right: bool,
    /// In points: top, right, bottom and left.
    pub distance: [f32; 4],
    /// In points, or in parts of the room there is.
    pub width: Option<(f32, bool)>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HtmlCell {
    pub chunks: Vec<HtmlRun>,
    pub merge: Merge,
    pub fill: Option<u32>,
    pub align: Option<crate::Align>,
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
    color: Option<u32>,
    highlight: Option<u32>,
    font: Option<String>,
    size: Option<f32>,
}
impl Style {
    fn run(&self, text: String) -> HtmlRun {
        let e = self.clone();
        HtmlRun { text, bold: e.bold, italic: e.italic, underline: e.underline, strike: e.strike, overline: e.overline, link: e.link, raised: e.raised, code: e.code, color: e.color, highlight: e.highlight, font: e.font, size: e.size, equation: None, ruby: None }
    }
    /// The font, the size and what is behind the letters, of a tag that is not a block.
    fn dress_letters(&mut self, tag: &str, st: &str) {
        if let Some(c) = said(st, "background-color").or_else(|| said(st, "background")) {
            self.highlight = color(c);
        }
        self.dress_font(tag, st);
    }
    fn dress_font(&mut self, tag: &str, st: &str) {
        self.size = said(st, "font-size").and_then(looks::points).or(self.size);
        if st.contains("font-family:") {
            // As it is written: with its capitals and its spaces.
            let own = attribute(tag, "style").unwrap_or_default();
            let name = own.split(';').filter_map(|p| p.split_once(':')).rfind(|p| p.0.trim().eq_ignore_ascii_case("font-family"));
            self.font = name.and_then(|p| looks::family(p.1)).or(self.font.take());
        }
    }
    /// What a `style` says, without spaces and in lower case.
    fn dress(&mut self, st: &str) {
        if ["bold", "600", "700", "800"].iter().any(|w| st.contains(&format!("font-weight:{w}"))) {
            self.bold = true;
        }
        if st.contains("font-weight:normal") || st.contains("font-weight:400") {
            self.bold = false;
        }
        if st.contains("font-style:italic") {
            self.italic = true;
        }
        if st.contains("text-decoration:underline") || st.contains("text-decoration-line:underline") {
            self.underline = true;
        }
        if st.contains("text-decoration") && st.contains("overline") {
            self.overline = true;
        }
        if st.contains("line-through") {
            self.strike = true;
        }
        if let Some(c) = said(st, "color").and_then(color) {
            self.color = Some(c);
        }
    }
}
/// What a `style` without spaces says of a property.
fn said<'a>(st: &'a str, property: &str) -> Option<&'a str> {
    st.split(';').filter_map(|p| p.split_once(':')).rfind(|p| p.0 == property).map(|p| p.1)
}
/// A colour in lower case, as the programs that copy tables write them. `None` if it is another
/// thing, or nothing is seen of it.
fn color(s: &str) -> Option<u32> {
    if let Some(h) = s.strip_prefix('#') {
        let v = u32::from_str_radix(h, 16).ok()?;
        return match h.len() {
            6 => Some(v),
            3 => Some((v >> 8 & 15) * 0x11_0000 + (v >> 4 & 15) * 0x1100 + (v & 15) * 0x11),
            _ => None,
        };
    }
    if let Some(v) = s.strip_prefix("rgb(").or_else(|| s.strip_prefix("rgba(")) {
        let v: Vec<f32> = v.trim_end_matches(')').split(',').map_while(|n| n.parse().ok()).collect();
        let [r, g, b, a @ ..] = &v[..] else { return None };
        return (a.first() != Some(&0.)).then(|| [r, g, b].iter().fold(0, |c, n| c << 8 | n.clamp(0., 255.) as u32));
    }
    Some(match s {
        "black" => 0,
        "white" => 0xFF_FFFF,
        "red" => 0xFF_0000,
        "green" => 0x8000,
        "blue" => 0xFF,
        "yellow" => 0xFF_FF00,
        "gray" | "grey" => 0x80_8080,
        _ => return None,
    })
}
/// The background that a cell or a row says.
fn background(tag: &str, st: &str) -> Option<u32> {
    said(st, "background-color").or_else(|| said(st, "background")).and_then(color).or_else(|| color(&attribute(tag, "bgcolor")?.trim().to_lowercase()))
}
/// How a cell or a paragraph says it is aligned.
fn side(tag: &str, st: &str) -> Option<crate::Align> {
    match said(st, "text-align").filter(|a| *a != "general").map(String::from).or_else(|| attribute(tag, "align").map(|a| a.trim().to_lowercase()))?.as_str() {
        "left" | "start" => Some(crate::Align::Left),
        "center" => Some(crate::Align::Center),
        "right" | "end" => Some(crate::Align::Right),
        "justify" => Some(crate::Align::Justified),
        _ => None,
    }
}
/// The place of a table with the text round it, as `align` or `float` say. One as wide as the page has
/// nothing round it.
pub(crate) fn float(tag: &str) -> Option<HtmlFloat> {
    let st = attribute(tag, "style").unwrap_or_default().to_lowercase();
    let st = |k: &str| st.split(';').filter_map(|p| p.split_once(':')).rfind(|p| p.0.trim() == k).map(|p| p.1.trim().to_string());
    let own = |k: &str| attribute(tag, k).map(|v| v.trim().to_lowercase());
    let right = match st("float").or_else(|| own("align"))?.as_str() {
        "left" => false,
        "right" => true,
        _ => return None,
    };
    // Without a unit they are the dots of an attribute.
    let size = |v: &str| {
        let n = v.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        let unit = match &v[n.len()..] {
            "" | "px" => 0.75,
            "pt" => 1.,
            "em" | "rem" => 12.,
            "cm" => 72. / 2.54,
            "mm" => 72. / 25.4,
            "in" => 72.,
            _ => return None,
        };
        n.parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| v * unit)
    };
    let width = st("width").or_else(|| own("width")).and_then(|v| match v.strip_suffix('%') {
        Some(n) => n.trim().parse::<f32>().ok().map(|v| (v / 100., true)),
        None => size(&v).map(|v| (v, false)),
    });
    let width = width.filter(|w| w.0 > 0.).map(|w| if w.1 { w } else { (w.0.clamp(10., 1500.), false) });
    if width.is_some_and(|w| w.1 && w.0 > 0.95) {
        return None;
    }
    let all = st("margin").unwrap_or_default();
    let all: Vec<&str> = all.split_whitespace().take(4).collect();
    let around = ["vspace", "hspace"].map(|k| own(k).and_then(|v| size(&v)).unwrap_or(0.));
    let mut distance = [0f32; 4];
    for (k, d) in distance.iter_mut().enumerate() {
        let short = all.get(k).or_else(|| if k == 3 { all.get(1) } else { None }).or_else(|| if k >= 2 { all.get(k - 2) } else { None }).or(all.first());
        let one = st(["margin-top", "margin-right", "margin-bottom", "margin-left"][k]);
        *d = one.as_deref().or(short.copied()).and_then(size).unwrap_or(around[k % 2]).clamp(0., 200.);
    }
    Some(HtmlFloat { right, distance, width })
}
/// The `style` of a tag, without spaces and in lower case.
fn style_of(tag: &str) -> String {
    attribute(tag, "style").unwrap_or_default().to_lowercase().replace(' ', "")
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
        "plusmn" => '±',
        "times" => '×',
        "divide" => '÷',
        "minus" => '−',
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
    let page = looks::Page::of(html);
    let html = &html[..html.floor_char_boundary(MAX)];
    let start = html.find("<!--StartFragment-->").unwrap_or(0);
    let around = open_table(&html[..start]);
    let classes = if page.origin == looks::Origin::Office { looks::classes(&html[..start]) } else { Default::default() };
    // What is between the fragment markers, if there are any.
    let html = match (html.find("<!--StartFragment-->"), html.find("<!--EndFragment-->")) {
        (Some(a), Some(b)) if a < b => &html[a + 20..b],
        _ => html,
    };
    let mut l = Reader { v: vec![], current: vec![], stack: vec![Style::default()], title: None, lists: vec![], count: 0, table: None, float: None, wide: 1, cells: MAX_CELLS, down: vec![], span: (1, 1), look: (None, None), row_fill: None, cell: None, next_paragraph: false, pre: false, hidden: None, side: None, drawn: None, drawn_over: None, ruby: Default::default(), classes };
    if let Some(tag) = around {
        l.on_tag("table", tag, false);
    }
    let mut r = html;
    // How much was left after the end of a `math` that could not be read: those inside it cannot either.
    let mut tried = usize::MAX;
    // After an equation of Word comes what is seen by those who do not know it: how deep it is.
    let (mut known, mut instead) = (false, 0usize);
    while !r.is_empty() && l.v.len() < MAX_BLOCKS {
        if let Some(c) = r.strip_prefix("<!--") {
            let end = c.find("-->");
            if let Some(e) = end.filter(|_| instead == 0).and_then(|f| maths::read(&c[..f])) {
                l.equation(e);
                known = true;
            }
            r = end.map_or("", |f| &c[f + 3..]);
            continue;
        }
        let Some(i) = r.find('<') else {
            l.text(r);
            break;
        };
        if instead == 0 {
            known &= r[..i].trim().is_empty();
            l.text(&r[..i]);
        }
        r = &r[i..];
        if i > 0 {
            // It may be a comment, which ends in its own way.
            continue;
        }
        let Some(f) = r.find('>') else { break };
        let tag = &r[1..f];
        r = &r[f + 1..];
        let closes = tag.starts_with('/');
        let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        if tag.starts_with("![") {
            match tag.strip_prefix("![if") {
                Some(c) if instead > 0 || known && c.contains("!msEquation") => instead += 1,
                None => instead = instead.saturating_sub(1),
                _ => {}
            }
            known = false;
            continue;
        }
        if instead > 0 {
            // One that does not end, ends with its paragraph.
            if !matches!(name.as_str(), "p" | "div" | "li" | "td" | "th" | "tr" | "table") {
                continue;
            }
            instead = 0;
        }
        // Scripts and styles are not read.
        if !closes && matches!(name.as_str(), "script" | "style" | "head" | "title") {
            let end = format!("</{name}");
            r = r.to_ascii_lowercase().find(&end).map_or("", |k| {
                let rest = &r[k..];
                rest.find('>').map_or("", |g| &rest[g + 1..])
            });
            continue;
        }
        // Its text says little without its places: what it says in one line is taken instead.
        if name == "math" && !closes && r.len() <= tried {
            let end = r.find("</math>");
            let whole = end.filter(|k| *k <= MAX_MATH);
            let read = whole.and_then(|k| equations::mathml::read_xml(format!("<{tag}>{}</math>", &r[..k]).as_bytes()));
            if let Some((e, k)) = read.filter(|e| !e.root.is_empty()).zip(whole) {
                r = &r[k + 7..];
                l.equation(e);
                continue;
            }
            tried = end.map_or(0, |k| r.len() - k);
        }
        l.on_tag(&name, tag, closes);
    }
    // A table that does not end, or ends past what was copied.
    if l.table.is_some() {
        if l.cell.is_some() {
            l.on_tag("td", "/td", true);
        }
        l.on_tag("table", "/table", true);
    }
    l.close_paragraph();
    page.sift(&mut l.v);
    l.v
}

/// The tag of the table that is open at the end of a page: Excel says that what was copied starts inside it.
fn open_table(before: &str) -> Option<&str> {
    let low = before.to_ascii_lowercase();
    let i = low.rfind("<table").filter(|i| low.rfind("</table").is_none_or(|k| k < *i))?;
    before[i + 1..].split('>').next()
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
    float: Option<HtmlFloat>,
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
    /// Its background and how it is aligned, and the background of its row.
    look: (Option<u32>, Option<crate::Align>),
    row_fill: Option<u32>,
    /// Inside `pre`: spaces and lines as they are.
    pre: bool,
    /// Inside something not shown: its tag and how many of them are open.
    hidden: Option<(String, u32)>,
    /// How the open paragraph says it is aligned.
    side: Option<crate::Align>,
    /// Where the letters that draw an equation begin, if it comes after them, and once it is known that it does.
    drawn: Option<Mark>,
    drawn_over: Option<Mark>,
    ruby: crate::ruby::HtmlReader,
    /// What the page of an office program says of each class: Excel says there all of its cells.
    classes: std::collections::HashMap<String, String>,
}
/// A place in what is read: whether it is in a cell, its block, its run and how long that one was.
type Mark = (bool, usize, usize, usize);
impl Reader {
    fn style_of(&self, tag: &str) -> String {
        let own = style_of(tag);
        let class = if self.classes.is_empty() { None } else { attribute(tag, "class") };
        match class.and_then(|c| self.classes.get(&c.trim().to_lowercase())) {
            // The last one said wins.
            Some(c) => format!("{c};{own}"),
            None => own,
        }
    }
    fn mark(&self) -> Mark {
        let v = self.cell.as_ref().unwrap_or(&self.current);
        (self.cell.is_some(), self.v.len(), v.len(), v.last().map_or(0, |u| u.text.len()))
    }
    /// The pages that draw their equations with letters have them as such too, for who cannot see them.
    fn on_drawn(&mut self, n: &str, tag: &str) {
        if n == "nobr" && tag.contains("aria-hidden") {
            self.drawn = Some(self.mark());
        } else if tag.contains("MJX_Assistive") {
            self.drawn_over = self.drawn.take();
        }
    }
    fn equation(&mut self, e: equations::Equation) {
        let said = e.said();
        if self.hidden.is_some() {
            return;
        }
        let style = self.stack.last().cloned().unwrap_or_default();
        let (over, now) = (self.drawn_over.take(), self.mark());
        let target = self.cell.as_mut().unwrap_or(&mut self.current);
        if let Some(m) = over.filter(|m| (m.0, m.1) == (now.0, now.1) && m.2 <= now.2) {
            target.truncate(m.2);
            if let Some(u) = target.last_mut().filter(|u| u.text.is_char_boundary(m.3)) {
                u.text.truncate(m.3);
            }
        }
        if std::mem::take(&mut self.next_paragraph) {
            if let Some(u) = target.last_mut() {
                u.text.truncate(u.text.trim_end().len());
                u.text.push(PARAGRAPH);
            }
        }
        target.push(HtmlRun { equation: Some(Box::new(e)), ..style.run(said) });
    }
    fn text(&mut self, s: &str) {
        if s.is_empty() || self.hidden.is_some() || self.ruby.takes(s) {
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
                    self.current.push(HtmlRun { code: true, ..e.run(l.into()) });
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
        let in_cell = self.cell.is_some();
        let target = if in_cell { self.cell.as_mut() } else { Some(&mut self.current) };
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
        let new = HtmlRun { ruby: self.ruby.open.clone(), ..e.run(x) };
        match d.last_mut() {
            Some(u) if u.alike(&new) => u.text.push_str(&new.text),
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
        self.v.push(HtmlBlock::Paragraph { title: self.title, list, align: self.side, chunks });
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
                f.push(HtmlCell { merge, ..Default::default() });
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
        if !closes && !matches!(n, "br" | "img" | "hr" | "meta" | "link" | "input" | "col" | "wbr" | "li" | "td" | "th" | "tr") && attribute(tag, "style").is_some_and(|s| s.to_lowercase().replace(' ', "").contains("display:none")) && !tag.contains("mwe-math") {
            self.hidden = Some((n.into(), 1));
            return;
        }
        if !closes {
            let last = self.cell.as_ref().unwrap_or(&self.current).last();
            if tag.contains("katex-html") && last.is_some_and(|r| r.equation.is_some()) {
                self.hidden = Some((n.into(), 1));
                return;
            }
            self.on_drawn(n, tag);
        }
        let block = matches!(n, "p" | "div" | "li" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "blockquote" | "pre" | "section" | "article" | "header" | "footer" | "ul" | "ol" | "table" | "tr");
        if block {
            self.ruby.leave();
        }
        let runs = self.cell.as_mut().unwrap_or(&mut self.current).iter_mut().rev().map(|r| &mut r.ruby);
        if self.ruby.on_tag(n, tag, closes, runs) {
            return;
        }
        if block && self.cell.is_none() {
            self.close_paragraph();
            self.side = if closes { None } else { side(tag, &self.style_of(tag)).or(self.side) };
        } else if block && self.cell.as_ref().is_some_and(|c| !c.is_empty()) {
            self.next_paragraph = true;
        } else if block && !closes && self.cell.is_some() && self.look.1.is_none() {
            self.look.1 = side(tag, &self.style_of(tag));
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
                        self.v.push(HtmlBlock::Table(t, self.float.take()));
                    }
                } else if self.table.is_none() {
                    self.table = Some(vec![]);
                    self.float = float(tag);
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
                self.row_fill = if closes { None } else { background(tag, &self.style_of(tag)) };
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
                        let (fill, align) = std::mem::take(&mut self.look);
                        // On the paper, letters for a dark background that is not here are not seen.
                        c.iter_mut().filter(|r| fill.is_none() && r.color.is_some_and(looks::pale)).for_each(|r| r.color = None);
                        f.push(HtmlCell { chunks: c, merge, fill, align });
                        f.resize(end, HtmlCell { merge: Merge::Left, ..Default::default() });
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
                    let st = self.style_of(tag);
                    // The numbers of a spreadsheet go to the right.
                    let align = side(tag, &st).or_else(|| attribute(tag, "sdval").map(|_| crate::Align::Right));
                    self.look = (background(tag, &st).or(self.row_fill), align);
                    let mut e = self.stack.last().cloned().unwrap_or_default();
                    e.bold |= n == "th";
                    e.dress(&st);
                    e.dress_font(tag, &st);
                    if self.stack.len() < 200 {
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
            "mark" => e.highlight = Some(0xFF_FF00),
            "code" | "kbd" | "samp" | "tt" => e.code = true,
            "a" => e.link = attribute(tag, "href").filter(|h| crate::edit::is_valid_target(h).is_some()),
            _ => {}
        }
        if n == "font" {
            e.color = attribute(tag, "color").and_then(|c| color(&c.trim().to_lowercase())).or(e.color);
            e.font = attribute(tag, "face").and_then(|f| looks::family(&f)).or(e.font);
        }
        let st = self.style_of(tag);
        e.dress(&st);
        e.dress_letters(tag, &st);
        // What is not closed (or closed badly) must not grow without limit.
        if self.stack.len() < 200 {
            self.stack.push(e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// It is cut where a letter starts.
    #[test]
    fn a_page_that_is_too_long() {
        for n in 0..3 {
            assert!(!read(&format!("<p>{}{}", "a".repeat(n), "\u{fffd}".repeat(MAX / 3 + 2))).is_empty());
        }
    }
    #[test]
    fn an_equation_that_never_ends_is_not_read_again_and_again() {
        let clock = testdir::CpuTimer::start();
        for (one, times) in [("<math/>", 200_000), ("<math>", 200_000), ("<math><mi>x</mi><mi>x</mi><mi>x</mi>", 40_000)] {
            assert_eq!(read(&format!("<p>a {}</math> b</p>", one.repeat(times))).len(), 1);
        }
        assert!(clock.elapsed().as_secs() < 3, "{:?}", clock.elapsed());
        // Those that come after a broken one are read.
        let v = read("<p><math><mi>a</math> <math><mi>b</mi></math></p>");
        let HtmlBlock::Paragraph { chunks, .. } = &v[0] else { panic!("{v:?}") };
        assert_eq!(chunks.iter().filter(|r| r.equation.is_some()).count(), 1, "{v:?}");
    }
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
        let HtmlBlock::Table(t, _) = &v[5] else { panic!() };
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
        let HtmlBlock::Table(t, _) = &v[9] else { panic!("{v:?}") };
        let rows: Vec<String> = t.iter().map(|f| f.iter().map(|c| c.chunks.first().map_or("-", |r| r.text.as_str())).collect()).collect();
        assert_eq!(rows, ["12-3", "-456"]);
        assert_eq!([t[0][0].merge, t[0][1].merge, t[0][2].merge, t[1][0].merge, t[1][1].merge], [Merge::First(1, true), Merge::First(2, false), Merge::Left, Merge::Up(1), Merge::Alone]);
        // Several paragraphs in a cell.
        let v = read("<table><tr><td><p>a <b>b</b></p><p>c<br>d<br></p></td></tr></table>");
        let HtmlBlock::Table(t, _) = &v[0] else { panic!("{v:?}") };
        assert_eq!(t[0][0].chunks.iter().map(|r| r.text.as_str()).collect::<String>(), "a b\u{2029}c\nd");
    }
    #[test]
    fn cells_keep_their_look() {
        let v = read("<p style='color:red'>x</p><table><tr bgcolor='#eee'><td style=\"font-weight:bold; color:#FFFFFF; background:#1F3864;\">a</td><td sdval=\"3\">3</td><td><p align=center>b</p></td></tr><tr><td style='color:white'>c</td><td><span style='color:rgb(255, 0, 10)'>d</span><font color=blue>e</font></td><td style='background-color:rgba(0,0,0,0)'>f</td></tr></table>");
        assert!(matches!(&v[0], HtmlBlock::Paragraph { chunks, .. } if chunks[0].color.is_none()));
        let HtmlBlock::Table(t, _) = &v[1] else { panic!("{v:?}") };
        let look = |c: &HtmlCell| (c.fill, c.align, c.chunks.iter().map(|r| r.color).collect::<Vec<_>>());
        assert_eq!(look(&t[0][0]), (Some(0x1F3864), None, vec![Some(0xFFFFFF)]));
        assert!(t[0][0].chunks[0].bold && !t[0][1].chunks[0].bold);
        assert_eq!(look(&t[0][1]), (Some(0xEEEEEE), Some(crate::Align::Right), vec![None]));
        assert_eq!(look(&t[0][2]), (Some(0xEEEEEE), Some(crate::Align::Center), vec![None]));
        assert_eq!(look(&t[1][0]), (None, None, vec![None]), "white on nothing");
        assert_eq!(look(&t[1][1]), (None, None, vec![Some(0xFF000A), Some(0xFF)]));
        assert_eq!(look(&t[1][2]), (None, None, vec![None]));
    }
    #[test]
    fn tables_do_not_grow_without_limit() {
        let big = format!("<table><tr><td colspan=64 rowspan=1000>x</td></tr>{}</table>", "<tr>".repeat(1000));
        let uneven = format!("<table>{}<tr><td colspan=64>x</td></tr></table>", "<tr>".repeat(999));
        for h in [big.repeat(50), uneven.repeat(50), "<table><tr><td>x</td></tr></table>".repeat(200), "<table><tr></table>".repeat(200_000)] {
            let v = read(&h);
            let cells: usize = v.iter().map(|b| if let HtmlBlock::Table(t, _) = b { t.len() * t.iter().map(|f| f.len()).max().unwrap_or(0).max(1) } else { 0 }).sum();
            assert!(!v.is_empty() && cells <= MAX_CELLS, "{cells}");
        }
    }
    #[test]
    fn broken_input_does_not_fail() {
        for h in ["<", "<b", "&#xFFFFFFFF;", "&#0;<p>a", "<table><td>x", "</b></b></i><p>", &"<b>".repeat(10_000), "<a href=>x</a>", "<p style=>x", "ñ<p>á&", "<table><tr><td colspan=9999 rowspan=9999>x</td></tr><tr></tr></table>", "<p style=display:none>x"] {
            let _ = read(h);
        }
    }

    #[test]
    fn a_table_at_a_side() {
        let float = |tag: &str| match read(&format!("<table {tag}><tr><td>x</td></tr></table><p>round</p>")).remove(0) {
            HtmlBlock::Table(_, f) => f,
            _ => panic!(),
        };
        assert_eq!(float("align=center"), None);
        assert_eq!(float("align=left width='100%'"), None);
        assert_eq!(float("align=\"Left\" hspace=8 width=200"), Some(HtmlFloat { right: false, distance: [0., 6., 0., 6.], width: Some((150., false)) }));
        assert_eq!(float("style='Float: right; margin: 1pt 2pt; margin-left: 1in; width: 40%'"), Some(HtmlFloat { right: true, distance: [1., 2., 1., 72.], width: Some((0.4, true)) }));
        // Nothing odd comes out of what makes no sense.
        for t in ["float:left;margin:-5px 1e99pt x é;width:-3px", "float:left;width:NaNpx;margin:infpt", "float:left;width:9999999cm;margin:9999cm"] {
            let f = float(&format!("style='{t}'")).unwrap();
            assert!(f.distance.iter().all(|d| (0. ..=200.).contains(d)) && f.width.is_none_or(|w| w.0 <= 1500.), "{f:?}");
        }
        // Each one has its own.
        let v = read("<table align=left><tr><td>x</td></tr></table><table><tr><td>y</td></tr></table>");
        assert!(matches!((&v[0], &v[1]), (HtmlBlock::Table(_, Some(_)), HtmlBlock::Table(_, None))));
    }
}
