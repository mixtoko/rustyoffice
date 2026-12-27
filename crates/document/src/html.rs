//! Tolerant reading of the HTML other applications leave on the clipboard: paragraphs with
//! bold, italic, underline, strikethrough, links, headings, lists and simple tables, with what the
//! simple rules of its `<style>` say of them.
//! It is untrusted data: limited size and depth, no scripts.

mod looks;
pub mod maths;
use crate::ruby::HtmlRuby;
use std::collections::HashMap;
use ooxml::css::{self, color, Css, Edge, Said};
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
        /// What is behind it and its lines, top, right, bottom and left: as `align`, and if all of its look is asked for.
        fill: Option<u32>,
        lines: Option<[Option<Edge>; 4]>,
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
    /// Top, right, bottom and left, if the page says something of them.
    pub borders: Option<[Option<Edge>; 4]>,
    /// How wide its column is, in points.
    pub width: Option<f32>,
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
    /// That of the paragraph.
    align: Option<crate::Align>,
    fill: Option<u32>,
    lines: Option<[Option<Edge>; 4]>,
    /// What it is inside of, for the rules that ask for it.
    around: css::Around,
}
impl Style {
    fn run(&self, text: String) -> HtmlRun {
        let e = self.clone();
        HtmlRun { text, bold: e.bold, italic: e.italic, underline: e.underline, strike: e.strike, overline: e.overline, link: e.link, raised: e.raised, code: e.code, color: e.color, highlight: e.highlight, font: e.font, size: e.size, equation: None, ruby: None }
    }
    /// As it was before something that ends said what it did.
    fn without(&mut self, gone: &Style, before: &Style) {
        macro_rules! back {
            ($($field:ident)*) => {$(
                if self.$field == gone.$field && gone.$field != before.$field {
                    self.$field = before.$field.clone();
                }
            )*};
        }
        back!(bold italic underline overline strike link raised code color highlight font size);
    }
    fn dress_font(&mut self, s: &Said) {
        self.size = s.get("font-size").and_then(css::points).or(self.size);
        self.font = s.get("font-family").and_then(css::family).or(self.font.take());
    }
    fn dress(&mut self, s: &Said) {
        self.bold = s.bold().unwrap_or(self.bold);
        self.italic = s.italic().unwrap_or(self.italic);
        if let Some(d) = s.get("text-decoration") {
            self.underline |= d.contains("underline");
            self.overline |= d.contains("overline");
            self.strike |= d.contains("line-through");
        }
        self.color = s.get("color").and_then(color).or(self.color);
    }
}
/// The background that a cell or a row says.
fn background(tag: &str, s: &Said) -> Option<u32> {
    s.get("background-color").and_then(color).or_else(|| color(&attribute(tag, "bgcolor")?))
}
/// How a cell or a paragraph says it is aligned.
fn side(tag: &str, s: &Said) -> Option<crate::Align> {
    let of = |v: &str| match v {
        "left" | "start" => Some(crate::Align::Left),
        "center" => Some(crate::Align::Center),
        "right" | "end" => Some(crate::Align::Right),
        "justify" => Some(crate::Align::Justified),
        _ => None,
    };
    s.get("text-align").and_then(of).or_else(|| of(&attribute(tag, "align")?.trim().to_lowercase()))
}
/// How wide a cell or a column says it is, in points.
fn width(tag: &str, s: &Said) -> Option<f32> {
    s.get("width").and_then(css::length).or_else(|| css::length(attribute(tag, "width")?.trim())).filter(|w| *w >= 1.)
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

/// What goes where it is pasted: with what somebody chose for its letters, and not the look of the page.
pub fn read(html: &str) -> Vec<HtmlBlock> {
    read_as(html, false)
}
/// `keep`: as it was seen there, with the font, the size and the colour of all of it.
pub fn read_as(html: &str, keep: bool) -> Vec<HtmlBlock> {
    let page = looks::Page::of(html, keep);
    let html = &html[..html.floor_char_boundary(MAX)];
    let start = html.find("<!--StartFragment-->").unwrap_or(0);
    let around = open_table(&html[..start]);
    let css = Css::of(html);
    let page = page.with_rules(&css);
    let mut root = Style::default();
    if keep {
        let s = css.said("body", "", "");
        root.around = css.inside(0, "body", "");
        (root.color, root.size) = (s.get("color").and_then(color), s.get("font-size").and_then(css::points));
        root.font = s.get("font-family").and_then(css::family);
    }
    // The columns of that table, if they were said before too.
    let columns: Vec<&str> = around.map_or(vec![], |(_, i)| html[i..start].split('<').filter(|t| t.get(..3).is_some_and(|n| n.eq_ignore_ascii_case("col"))).take(MAX_COLUMNS).filter_map(|t| t.split('>').next()).collect());
    // What is between the fragment markers, if there are any.
    let html = match (html.find("<!--StartFragment-->"), html.find("<!--EndFragment-->")) {
        (Some(a), Some(b)) if a < b => &html[a + 20..b],
        _ => html,
    };
    let mut l = Reader { v: vec![], current: vec![], stack: vec![(None, root)], base: 1, title: None, lists: vec![], count: 0, table: None, float: None, wide: 1, cells: MAX_CELLS, down: vec![], span: (1, 1), look: HtmlCell::default(), row_fill: None, columns: vec![], frame: None, cell: None, nested: 0, next_paragraph: false, pre: false, hidden: None, drawn: None, drawn_over: None, ruby: Default::default(), css, keep, office: Office::default(), office_lists: OfficeLists::default() };
    if let Some((tag, _)) = around {
        l.on_tag("table", tag, false);
        columns.into_iter().for_each(|t| l.on_tag(if t.get(3..4) == Some("g") { "colgroup" } else { "col" }, t, false));
    }
    let mut low: Option<String> = None;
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
            // All of it at once: a page may have thousands.
            let low = low.get_or_insert_with(|| html.to_ascii_lowercase());
            r = low[html.len() - r.len()..].find(&end).map_or("", |k| {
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
        l.nested = 0;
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
fn open_table(before: &str) -> Option<(&str, usize)> {
    let low = before.to_ascii_lowercase();
    let i = low.rfind("<table").filter(|i| low.rfind("</table").is_none_or(|k| k < *i))?;
    before[i + 1..].split('>').next().map(|t| (t, i))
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

/// A list item as Word and PowerPoint write them: a paragraph whose first letters are its mark.
#[derive(Default)]
struct Office {
    /// The list of Word, and its level.
    said: Option<(String, u8)>,
    /// How far from the edge it is, which is all that PowerPoint says of its level.
    left: f32,
    mark: String,
    /// The mark is being read, and once it has been.
    open: bool,
    any: bool,
}
impl Office {
    fn of(tag: &str) -> Office {
        let Some(s) = attribute(tag, "style").filter(|s| s.len() < 4000).map(|s| s.to_ascii_lowercase()) else { return Office::default() };
        let of = |k: &str| s.split(';').filter_map(|x| x.split_once(':')).find(|x| x.0.trim() == k).map(|x| x.1.trim());
        let said = of("mso-list").and_then(|l| {
            let mut w = l.split_whitespace();
            let (list, level) = (w.next()?, w.next()?.strip_prefix("level")?.parse::<u8>().ok()?);
            Some((format!("{list} {}", w.next().unwrap_or_default()), level.clamp(1, 9) - 1))
        });
        Office { said, left: of("margin-left").and_then(css::length).unwrap_or(0.), ..Office::default() }
    }
    /// Whether the letters of a mark are a number, and which.
    fn number(&self) -> Option<u16> {
        let m = self.mark.trim();
        let word = m.trim_matches(['(', ')', '.', '-', ' ']);
        // An «o» alone is the round bullet of the second level.
        let numbered = word.chars().any(|c| c.is_ascii_digit()) || word.chars().all(|c| c.is_alphabetic()) && !word.is_empty() && word.len() < m.len();
        numbered.then(|| word.rsplit('.').next().and_then(|n| n.parse().ok()).filter(|n| *n <= 32_767).unwrap_or(1))
    }
}
/// The lists of Word and PowerPoint read so far.
#[derive(Default)]
struct OfficeLists {
    /// Which list of the page each one of Word is.
    known: HashMap<String, (u16, u16)>,
    /// The one of the paragraph before, if it was an item, and the edges of its levels.
    last: Option<(u16, u16)>,
    edges: Vec<f32>,
}
struct Reader {
    v: Vec<HtmlBlock>,
    current: Vec<HtmlRun>,
    /// What is open, with its look. The blocks say their name; the others are closed in their order.
    stack: Vec<(Option<&'static str>, Style)>,
    /// How many of them are not of the open cell.
    base: usize,
    title: Option<u8>,
    /// Open lists: numbered or not, and where they begin.
    lists: Vec<(bool, u16)>,
    table: Option<Vec<Vec<HtmlCell>>>,
    float: Option<HtmlFloat>,
    cell: Option<Vec<HtmlRun>>,
    /// Tables open inside of the open cell.
    nested: usize,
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
    /// Its look, and the background of its row.
    look: HtmlCell,
    row_fill: Option<u32>,
    /// How wide the columns of the table are, and the lines of its cells if it says them all at once.
    columns: Vec<Option<f32>>,
    frame: Option<Edge>,
    /// Inside `pre`: spaces and lines as they are.
    pre: bool,
    /// Inside something not shown: its tag and how many of them are open.
    hidden: Option<(String, u32)>,
    /// Where the letters that draw an equation begin, if it comes after them, and once it is known that it does.
    drawn: Option<Mark>,
    drawn_over: Option<Mark>,
    ruby: crate::ruby::HtmlReader,
    css: Css,
    keep: bool,
    office: Office,
    office_lists: OfficeLists,
}
/// Those that have a paragraph of their own.
const BLOCKS: [&str; 20] = ["p", "div", "li", "h1", "h2", "h3", "h4", "h5", "h6", "blockquote", "pre", "section", "article", "header", "footer", "ul", "ol", "table", "tr", "center"];
/// Those that have no end.
const VOID: [&str; 11] = ["img", "hr", "meta", "link", "input", "col", "wbr", "base", "source", "area", "embed"];
/// Open elements that are remembered.
const MAX_OPEN: usize = 200;
/// Columns whose width is read.
const MAX_COLUMNS: usize = 64;
/// A place in what is read: whether it is in a cell, its block, its run and how long that one was.
type Mark = (bool, usize, usize, usize);
impl Reader {
    fn said(&self, n: &str, tag: &str) -> Said {
        let class = if self.css.is_empty() { None } else { attribute(tag, "class") };
        self.css.said_in(self.around(), n, class.as_deref().unwrap_or(""), &attribute(tag, "style").unwrap_or_default())
    }
    /// What the open elements are, for the rules.
    fn around(&self) -> css::Around {
        self.stack.last().map_or(0, |x| x.1.around)
    }
    /// The same with one more.
    fn within(&self, n: &str, tag: &str) -> css::Around {
        let class = if self.css.is_empty() { None } else { attribute(tag, "class") };
        self.css.inside(self.around(), n, class.as_deref().unwrap_or(""))
    }
    fn style(&self) -> Style {
        self.stack.last().map(|x| x.1.clone()).unwrap_or_default()
    }
    fn push(&mut self, name: Option<&'static str>, e: Style) {
        // What is not closed (or closed badly) must not grow without limit.
        if self.stack.len() < MAX_OPEN {
            self.stack.push((name, e));
        }
    }
    /// Takes out the last block with that name that is open in this cell, if none of those is inside it.
    fn leave(&mut self, name: &str, not_past: &[&str]) {
        let base = self.base.min(self.stack.len());
        let found = self.stack[base..].iter().rposition(|x| x.0.is_some_and(|n| n == name || not_past.contains(&n)));
        if let Some(i) = found.map(|i| i + base).filter(|i| self.stack[*i].0 == Some(name)) {
            if matches!(name, "table" | "tr") {
                self.stack.truncate(i);
            } else {
                self.stack.remove(i);
            }
        }
    }
    /// A block starts or ends: its look is that of what it has inside.
    fn on_block(&mut self, n: &'static str, tag: &str, closes: bool) {
        if closes {
            return self.leave(n, &[]);
        }
        // Those whose end may not be said.
        match n {
            "tr" => self.leave("tr", &["table"]),
            _ => self.leave("p", &["table", "tr"]),
        }
        if n == "li" {
            self.leave("li", &["ul", "ol", "table", "tr"]);
        }
        let s = self.said(n, tag);
        let mut e = self.style();
        // A title has the look of the titles of the document.
        if self.keep || !n.starts_with('h') {
            e.dress(&s);
        }
        if self.keep {
            e.dress_font(&s);
        }
        e.align = if n == "center" { Some(crate::Align::Center) } else { side(tag, &s).or(e.align) };
        e.around = self.within(n, tag);
        // White is that of the paper.
        e.fill = s.get("background-color").and_then(color).map_or(e.fill, |c| Some(c).filter(|c| *c != 0xFF_FFFF));
        e.lines = s.borders().filter(|b| b.iter().any(Option::is_some)).or(e.lines);
        if n == "table" {
            // Its place, its background and its frame are not those of its text.
            (e.align, e.fill, e.lines) = (None, None, None);
        }
        self.push(Some(n), e);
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
        let style = self.style();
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
        if self.office.open && self.office.mark.len() < 40 {
            self.office.mark.push_str(&unescape(s).replace('\u{a0}', " "));
        }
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
                    let e = self.style();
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
        let e = self.style();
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
        let list = self.lists.last().filter(|_| self.title.is_none()).map(|n| HtmlList { numbered: n.0, level: (self.lists.len() - 1).min(8) as u8, index: self.count, start: self.lists[0].1 }).or_else(|| self.office_item());
        let (align, fill, lines) = self.stack.last().map_or((None, None, None), |x| (x.1.align, x.1.fill, x.1.lines));
        self.v.push(HtmlBlock::Paragraph { title: self.title, list, align, fill, lines, chunks });
    }
    /// The list of the paragraph that ends, if Word or PowerPoint said that it is an item.
    fn office_item(&mut self) -> Option<HtmlList> {
        if !self.office.any || self.title.is_some() {
            self.office_lists.last = None;
            return None;
        }
        let (o, l) = (&self.office, &mut self.office_lists);
        let number = o.number();
        let known = o.said.as_ref().and_then(|s| l.known.get(&s.0).copied()).or(l.last.filter(|_| o.said.is_none()));
        let (index, start) = known.unwrap_or_else(|| {
            self.count = self.count.saturating_add(1);
            l.edges.clear();
            (self.count, number.unwrap_or(1))
        });
        l.last = Some((index, start));
        let level = match &o.said {
            Some((list, level)) => {
                if l.known.len() < 1000 {
                    l.known.insert(list.clone(), (index, start));
                }
                *level
            }
            None => {
                while l.edges.last().is_some_and(|e| *e > o.left + 1.) {
                    l.edges.pop();
                }
                if l.edges.last().is_none_or(|e| *e < o.left - 1.) {
                    l.edges.push(o.left);
                }
                (l.edges.len() - 1).min(8) as u8
            }
        };
        Some(HtmlList { numbered: number.is_some(), level, index, start })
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
                // The lines go round all of it.
                f.push(HtmlCell { merge, borders: above.get(k).and_then(|c| c.borders), ..Default::default() });
            }
        }
    }
    fn on_tag(&mut self, n: &str, tag: &str, closes: bool) {
        if let Some((name, open)) = &mut self.hidden {
            if name == n {
                *open = if closes { *open - 1 } else { *open + 1 };
                if *open == 0 {
                    self.hidden = None;
                    self.office.open = false;
                }
            }
            return;
        }
        if !closes && n == "span" && self.cell.is_none() && self.lists.is_empty() && !self.office.any && self.current.iter().all(|r| r.text.trim().is_empty()) {
            let style = attribute(tag, "style").map(|s| s.to_ascii_lowercase().replace(' ', "")).unwrap_or_default();
            if style.contains("mso-list:ignore") || style.contains("mso-special-format:bullet") || style.contains("mso-special-format:numbullet") || style.contains("mso-special-format:\"numbullet") {
                self.hidden = Some((n.into(), 1));
                (self.office.open, self.office.any) = (true, true);
                return;
            }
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
        // The end of a cell may not be said: the next one, its row or its table say it.
        if self.nested == 0 && self.cell.is_some() && if closes { matches!(n, "tr" | "table" | "tbody" | "thead" | "tfoot") } else { matches!(n, "td" | "th" | "tr" | "tbody" | "thead" | "tfoot") } {
            self.on_tag("td", "/td", true);
        }
        let known = BLOCKS.iter().find(|b| **b == n).copied();
        let block = known.is_some();
        if block {
            self.ruby.leave();
        }
        let runs = self.cell.as_mut().unwrap_or(&mut self.current).iter_mut().rev().map(|r| &mut r.ruby);
        if self.ruby.on_tag(n, tag, closes, runs) {
            return;
        }
        if block && self.cell.is_none() {
            self.close_paragraph();
        } else if block && self.cell.as_ref().is_some_and(|c| !c.is_empty()) {
            self.next_paragraph = true;
        } else if block && !closes && self.cell.is_some() && self.look.align.is_none() {
            self.look.align = side(tag, &self.said(n, tag));
        }
        if let Some(b) = known {
            if self.cell.is_none() {
                self.office = if closes { Office::default() } else { Office::of(tag) };
            }
            self.on_block(b, tag, closes);
        }
        // Tables inside tables: their text goes to the cell.
        if self.cell.is_some() && matches!(n, "table" | "tr" | "td" | "th" | "col") && (self.nested > 0 || n == "table") {
            match (n, closes) {
                ("table", false) => self.nested += 1,
                ("table", true) => self.nested -= 1,
                ("td" | "th", false) => {
                    let last = self.cell.as_mut().and_then(|c| c.last_mut()).filter(|u| !u.text.ends_with(['\n', ' ', PARAGRAPH]));
                    last.into_iter().for_each(|u| u.text.push(' '));
                }
                _ => {}
            }
            return;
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
                    self.columns.clear();
                    let line = attribute(tag, "border").is_some_and(|b| b.trim().parse::<u32>().unwrap_or(1) > 0);
                    self.frame = (line && self.keep).then_some(Edge { width: 0.75, color: 0x80_8080, line: css::Line::Solid });
                }
                return;
            }
            "col" => {
                if self.table.as_ref().is_some_and(|t| t.is_empty()) {
                    let n = attribute(tag, "span").and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(1).clamp(1, MAX_COLUMNS);
                    self.columns.extend(std::iter::repeat_n(width(tag, &self.said("col", tag)), n));
                    self.columns.truncate(MAX_COLUMNS);
                }
                return;
            }
            "tr" => {
                if !closes && self.table.as_ref().is_some_and(|t| !t.is_empty()) {
                    self.taken(true);
                }
                self.row_fill = if closes { None } else { background(tag, &self.said(n, tag)) };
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
                        let look = std::mem::take(&mut self.look);
                        let width = if end > k + 1 { None } else { look.width.or(self.columns.get(k).copied().flatten()) };
                        // On the paper, letters for a dark background that is not here are not seen.
                        c.iter_mut().filter(|r| look.fill.is_none() && r.color.is_some_and(looks::pale)).for_each(|r| r.color = None);
                        f.push(HtmlCell { chunks: c, merge, width, ..look });
                        f.resize(end, HtmlCell { merge: Merge::Left, ..Default::default() });
                        if self.down.len() < end {
                            self.down.resize(end, 0);
                        }
                        self.down[k..end].fill(rows - 1);
                    }
                    self.stack.truncate(self.base);
                    self.base = 1;
                } else if self.table.is_some() {
                    if self.table.as_ref().is_some_and(|t| t.is_empty()) && self.fits(1, true) {
                        self.table.as_mut().map(|t| t.push(vec![]));
                    }
                    self.cell = Some(vec![]);
                    self.next_paragraph = false;
                    let n_of = |a: &str| attribute(tag, a).and_then(|v| v.trim().parse::<u16>().ok()).unwrap_or(1).clamp(1, 1000);
                    self.span = (n_of("colspan"), n_of("rowspan"));
                    if self.base > 1 {
                        // The one before did not say its end.
                        self.stack.truncate(self.base);
                    }
                    self.base = self.stack.len();
                    let s = self.said(n, tag);
                    // The numbers of a spreadsheet go to the right.
                    let align = side(tag, &s).or_else(|| attribute(tag, "sdval").map(|_| crate::Align::Right));
                    let borders = s.borders().or(self.frame.map(|e| [Some(e); 4]));
                    self.look = HtmlCell { fill: background(tag, &s).or(self.row_fill), align, borders, width: width(tag, &s), ..Default::default() };
                    let mut e = self.style();
                    e.align = None;
                    e.around = self.within(n, tag);
                    e.bold |= n == "th";
                    e.dress(&s);
                    e.dress_font(&s);
                    self.push(None, e);
                }
                return;
            }
            n if VOID.contains(&n) => return,
            _ => {}
        }
        if block {
            return;
        }
        if closes {
            // The last one that is not a block; the cell has its own.
            if let Some(i) = self.stack.iter().rposition(|x| x.0.is_none()).filter(|i| *i >= self.base.max(1) + self.cell.is_some() as usize) {
                let (_, gone) = self.stack.remove(i);
                // Of the blocks that started inside it and go on, what it said is no more.
                if let Some((_, before)) = i.checked_sub(1).filter(|_| i < self.stack.len()).map(|k| self.stack[k].clone()) {
                    self.stack[i..].iter_mut().for_each(|x| x.1.without(&gone, &before));
                }
            }
            return;
        }
        // Format tags and `span` with a style.
        let mut e = self.style();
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
        e.around = self.within(n, tag);
        if n == "font" {
            e.color = attribute(tag, "color").and_then(|c| color(&c)).or(e.color);
            e.font = attribute(tag, "face").and_then(|f| css::family(&f)).or(e.font);
        }
        let s = self.said(n, tag);
        e.dress(&s);
        e.dress_font(&s);
        match s.get("vertical-align") {
            Some("super") => e.raised = 1,
            Some("sub") => e.raised = -1,
            _ => {}
        }
        // What is behind a part of a table is not behind its letters.
        if !matches!(n, "tbody" | "thead" | "tfoot" | "colgroup" | "caption" | "body" | "html") {
            if let Some(c) = s.get("background-color") {
                e.highlight = color(c);
            }
        }
        self.push(None, e);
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
    /// Word and PowerPoint write the mark of each item as text.
    #[test]
    fn lists_of_word_and_powerpoint() {
        let item = |l: &str, mark: &str, t: &str| format!("<p class=MsoListParagraph style='margin-left:36.0pt;text-indent:-18.0pt;mso-list:{l} lfo1'><![if !supportLists]><span style='font-family:Symbol'><span style='mso-list:Ignore'>{mark}<span style='font:7.0pt \"Times New Roman\"'>&nbsp;&nbsp; </span></span></span><![endif]>{t}<o:p></o:p></p>");
        let v = read(&["<p>x</p>".into(), item("l0 level1", "\u{b7}", "a"), item("l0 level2", "o", "b"), item("l1 level1", "3.", "c"), "<p>y</p>".into(), item("l1 level1", "4.", "d"), item("l1 level2", "a)", "e")].concat());
        let items = |v: &[HtmlBlock]| -> Vec<_> {
            v.iter().map(|b| if let HtmlBlock::Paragraph { list, chunks, .. } = b { (chunks.iter().map(|c| c.text.trim()).collect::<String>(), list.map(|l| (l.numbered, l.level, l.index, l.start))) } else { panic!() }).collect()
        };
        let want = [("x", None), ("a", Some((false, 0, 1, 1))), ("b", Some((false, 1, 1, 1))), ("c", Some((true, 0, 2, 3))), ("y", None), ("d", Some((true, 0, 2, 3))), ("e", Some((true, 1, 2, 3)))];
        assert_eq!(items(&v), want.map(|(t, l)| (t.to_string(), l)));
        let point = |left: &str, mark: &str, t: &str| format!("<div style='margin-left:{left};text-indent:-.25in'><span style='font-size:28pt'><span style='mso-special-format:{mark};font-family:Arial'>•</span></span><span>{t}</span></div>");
        let v = read(&[point(".25in", "bullet", "a"), point(".75in", "bullet", "b"), point("1.25in", "bullet", "c"), point(".25in", "bullet", "d"), "<div>x</div>".into(), point(".25in", "bullet", "e")].concat());
        let want = [("a", Some((false, 0, 1, 1))), ("b", Some((false, 1, 1, 1))), ("c", Some((false, 2, 1, 1))), ("d", Some((false, 0, 1, 1))), ("x", None), ("e", Some((false, 0, 2, 1)))];
        assert_eq!(items(&v), want.map(|(t, l)| (t.to_string(), l)));
        // Marks that do not end, and levels that are not.
        for h in ["<p style='mso-list:l0 level99 lfo1'><span style='mso-list:Ignore'>1.", "<p style='mso-list:l0 levelx'><span style='mso-list:Ignore'></span>a</p>", "<p style='mso-list:'>a</p>"] {
            read(h);
        }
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
