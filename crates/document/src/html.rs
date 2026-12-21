//! Tolerant reading of the HTML other applications leave on the clipboard: paragraphs with
//! bold, italic, underline, strikethrough, links, headings, lists and simple tables.
//! It is untrusted data: limited size and depth, no scripts or styles.

const MAX: usize = 4 << 20;
const MAX_BLOCKS: usize = 20_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HtmlRun {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub link: Option<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum HtmlBlock {
    Paragraph {
        /// Heading level: 0 is `h1`.
        title: Option<u8>,
        /// Numbered or bulleted.
        list: Option<bool>,
        chunks: Vec<HtmlRun>,
    },
    /// Rows of cells, each with its text.
    Table(Vec<Vec<Vec<HtmlRun>>>),
}

#[derive(Clone, Default)]
struct Style {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    link: Option<String>,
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
    let mut l = Reader { v: vec![], current: vec![], stack: vec![Style::default()], title: None, lists: vec![], table: None, cell: None, skip: 0 };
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

struct Reader {
    v: Vec<HtmlBlock>,
    current: Vec<HtmlRun>,
    stack: Vec<Style>,
    title: Option<u8>,
    /// Open lists: numbered or not.
    lists: Vec<bool>,
    table: Option<Vec<Vec<Vec<HtmlRun>>>>,
    cell: Option<Vec<HtmlRun>>,
    skip: usize,
}
impl Reader {
    fn text(&mut self, s: &str) {
        if s.is_empty() || self.skip > 0 {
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
        if d.is_empty() || d.last().is_some_and(|t| t.text.ends_with(['\n', ' '])) {
            x = x.trim_start().to_string();
        }
        if x.is_empty() {
            return;
        }
        let e = self.stack.last().cloned().unwrap_or_default();
        let new = HtmlRun { text: x, bold: e.bold, italic: e.italic, underline: e.underline, strike: e.strike, link: e.link };
        match d.last_mut() {
            Some(u) if HtmlRun { text: String::new(), ..u.clone() } == HtmlRun { text: String::new(), ..new.clone() } => u.text.push_str(&new.text),
            _ => d.push(new),
        }
    }
    fn close_paragraph(&mut self) {
        if let Some(u) = self.current.last_mut() {
            let t = u.text.trim_end().to_string();
            u.text = t;
        }
        self.current.retain(|t| !t.text.is_empty());
        if self.current.is_empty() {
            return;
        }
        let chunks = std::mem::take(&mut self.current);
        self.v.push(HtmlBlock::Paragraph { title: self.title, list: self.lists.last().copied().filter(|_| self.title.is_none()), chunks });
    }
    fn on_tag(&mut self, n: &str, tag: &str, closes: bool) {
        let block = matches!(n, "p" | "div" | "li" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "blockquote" | "pre" | "section" | "article" | "header" | "footer" | "ul" | "ol" | "table" | "tr");
        if block && self.cell.is_none() {
            self.close_paragraph();
        }
        match n {
            "br" => {
                let d = if self.cell.is_some() { self.cell.as_mut() } else { None };
                match d {
                    Some(c) => c.push(HtmlRun { text: " ".into(), ..Default::default() }),
                    None => self.close_paragraph(),
                }
                return;
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.title = (!closes).then(|| n[1..].parse::<u8>().unwrap_or(1).saturating_sub(1).min(2));
                return;
            }
            "ul" | "ol" => {
                if closes {
                    self.lists.pop();
                } else if self.lists.len() < 10 {
                    self.lists.push(n == "ol");
                }
                return;
            }
            "table" => {
                if closes {
                    if let Some(t) = self.table.take().filter(|t| !t.is_empty()) {
                        self.v.push(HtmlBlock::Table(t));
                    }
                } else if self.table.is_none() {
                    self.table = Some(vec![]);
                } else {
                    // Tables inside tables: their text goes to the cell.
                }
                return;
            }
            "tr" => {
                if let (false, Some(t)) = (closes, self.table.as_mut()) {
                    if t.len() < 1000 {
                        t.push(vec![]);
                    }
                }
                return;
            }
            "td" | "th" => {
                if closes {
                    let c = self.cell.take().unwrap_or_default();
                    if let Some(f) = self.table.as_mut().and_then(|t| t.last_mut()).filter(|f| f.len() < 64) {
                        f.push(c);
                    }
                    self.stack.truncate(1);
                } else if self.table.is_some() {
                    if self.table.as_ref().is_some_and(|t| t.is_empty()) {
                        self.table.as_mut().map(|t| t.push(vec![]));
                    }
                    self.cell = Some(vec![]);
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
        assert_eq!(v.len(), 8, "{v:#?}");
        assert!(matches!(&v[0], HtmlBlock::Paragraph { title: Some(0), .. }));
        let HtmlBlock::Paragraph { chunks, .. } = &v[1] else { panic!() };
        let t: Vec<(&str, bool, bool, Option<&str>)> = chunks.iter().map(|t| (t.text.as_str(), t.bold, t.italic, t.link.as_deref())).collect();
        assert_eq!(t, [("Hola ", false, false, None), ("negrita", true, false, None), (" y ", false, false, None), ("cursiva", false, true, None), (" & ", false, false, None), ("enlace", false, false, Some("https://x.es")), ("malo", false, false, None)]);
        assert!(matches!(&v[2], HtmlBlock::Paragraph { list: Some(false), .. }));
        assert!(matches!(&v[4], HtmlBlock::Paragraph { list: Some(true), .. }));
        let HtmlBlock::Table(t) = &v[5] else { panic!() };
        assert_eq!(t.len(), 2);
        assert!(t[0][0][0].bold && t[1][1][0].text == "D <");
        assert!(matches!(&v[6], HtmlBlock::Paragraph { chunks, .. } if chunks[0].text == "fin"));
        assert!(matches!(&v[7], HtmlBlock::Paragraph { chunks, .. } if chunks[0].text == "línea"));
    }
    #[test]
    fn broken_input_does_not_fail() {
        for h in ["<", "<b", "&#xFFFFFFFF;", "&#0;<p>a", "<table><td>x", "</b></b></i><p>", &"<b>".repeat(10_000), "<a href=>x</a>", "<p style=>x", "ñ<p>á&"] {
            let _ = read(h);
        }
    }
}
