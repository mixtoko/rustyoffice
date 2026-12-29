//! Web pages. Of the head of the page only the simple rules of its styles are read, for the look of what
//! they name: when saving it is taken again from the file. Pictures, forms, scripts and the like stay as source text.
use super::{is_safe_link, push, Cell, Encoding, Item, Kind, Letters, Lines, Node, Para, Picture, Run, Told, MAX_LEVEL};
use crate::export::escape;
use crate::html::{attribute, unescape};
use crate::Align;
use ooxml::css::{self, Css, Said};

/// Open elements that are remembered.
const MAX_OPEN: usize = 400;
/// Kept whole, from their tag to the one that closes them.
const WHOLE: &[&str] = &[
    "script", "style", "svg", "iframe", "video", "audio", "canvas", "object", "form", "select", "textarea", "button", "math", "noscript", "template", "map", "picture", "title", "applet", "dialog",
];
/// Kept as they are; they have no end.
const VOID: &[&str] = &["img", "input", "embed", "link", "meta", "base", "wbr", "source", "track", "area", "param", "frame", "col"];
const BLOCKS: &[&str] = &[
    "p", "div", "h1", "h2", "h3", "h4", "h5", "h6", "li", "ul", "ol", "menu", "dl", "dt", "dd", "blockquote", "pre", "section", "article", "header", "footer", "nav", "main", "aside", "address", "figure", "figcaption",
    "hr", "table", "caption", "thead", "tbody", "tfoot", "tr", "td", "th", "details", "summary", "center", "body", "html", "fieldset", "legend", "hgroup",
];

/// Text of the page with the encoding it declares, if nothing says another thing.
pub(super) fn decode(b: &[u8]) -> String {
    let head = String::from_utf8_lossy(&b[..b.len().min(2048)]).to_ascii_lowercase();
    let old = charset(&head).is_some_and(|(_, _, c)| matches!(c, "iso-8859-1" | "windows-1252" | "latin1" | "iso-8859-15" | "us-ascii"));
    if old && super::encoding(b) == (Encoding::Utf8 { bom: false }) && !b.is_ascii() {
        // It says one thing and its bytes are valid as the other: UTF-8 is not valid by chance.
        return String::from_utf8_lossy(b).into_owned();
    }
    super::decode(b)
}
/// Where the head says its encoding.
fn charset(head: &str) -> Option<(usize, usize, &str)> {
    let i = head.find("charset=")? + 8;
    let i = i + head[i..].len() - head[i..].trim_start_matches(['"', '\'']).len();
    let n = head[i..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).unwrap_or(head.len() - i);
    (n > 0).then(|| (i, i + n, &head[i..i + n]))
}

/// Finds without telling upper from lower case letters, from a position. `n` is in lower case.
fn find(s: &str, n: &str, from: usize) -> Option<usize> {
    let (b, n) = (s.as_bytes(), n.as_bytes());
    let mut i = from;
    while i + n.len() <= b.len() {
        i += b[i..].iter().position(|c| c.eq_ignore_ascii_case(&n[0]))?;
        if b.get(i..i + n.len())?.eq_ignore_ascii_case(n) {
            return Some(i);
        }
        i += 1;
    }
    None
}
/// Where the content of the page starts and ends.
fn body(s: &str) -> (usize, usize) {
    let tag_end = |i: usize| s[i..].find('>').map_or(s.len(), |k| i + k + 1);
    let begin = find(s, "<body", 0).map(tag_end).or_else(|| find(s, "</head>", 0).map(tag_end));
    let begin = begin.unwrap_or_else(|| {
        // Only the declaration and the root.
        let mut i = 0;
        for t in ["<!doctype", "<html"] {
            let j = i + s[i..].len() - s[i..].trim_start().len();
            if s[j..].get(..t.len()).is_some_and(|x| x.eq_ignore_ascii_case(t)) {
                i = tag_end(j);
            }
        }
        i
    });
    let tail = rfind(s, "</body", begin).or_else(|| rfind(s, "</html", begin)).unwrap_or(s.len());
    (begin, tail)
}
fn rfind(s: &str, n: &str, from: usize) -> Option<usize> {
    let b = s.as_bytes();
    (from..=b.len().checked_sub(n.len())?).rev().find(|i| b[*i] == b'<' && b[*i..*i + n.len()].eq_ignore_ascii_case(n.as_bytes()))
}

/// The attributes of a tag (`img src="…"`) and their values as they are written. `None` if it is badly written.
fn attributes(tag: &str) -> Option<Vec<(&str, &str)>> {
    let mut v = vec![];
    let mut r = tag.trim_start_matches(|c: char| c.is_ascii_alphanumeric());
    loop {
        r = r.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
        if r.is_empty() {
            return Some(v);
        }
        let n = r.find(|c: char| c.is_ascii_whitespace() || matches!(c, '=' | '/')).unwrap_or(r.len());
        let (name, after) = r.split_at(n);
        if name.is_empty() || v.len() >= 100 {
            return None;
        }
        let Some(x) = after.trim_ascii_start().strip_prefix('=') else {
            v.push((name, ""));
            r = after;
            continue;
        };
        let x = x.trim_ascii_start();
        let (value, after) = match x.chars().next() {
            Some(q @ ('"' | '\'')) => x[1..].split_once(q)?,
            _ => x.split_at(x.find(|c: char| c.is_ascii_whitespace()).unwrap_or(x.len())),
        };
        v.push((name, value));
        r = after;
    }
}

#[derive(Clone, Default)]
struct Style {
    run: Run,
    align: Align,
    rtl: bool,
    /// What is behind its paragraphs.
    fill: Option<u32>,
    /// What it is inside of, for the rules that ask for it.
    around: css::Around,
}
struct Open {
    name: String,
    /// The one before it.
    style: Style,
    quote: u8,
}

struct Table {
    /// Its tag, as it is written.
    tag: String,
    /// What it says of its columns before the first row, as it is written.
    head: String,
    rows: Vec<Vec<Cell>>,
    cell: Option<Cell>,
    quote: u8,
    float: Option<crate::html::HtmlFloat>,
    rtl: bool,
    /// How many of its cells have lines of their own, and how many it has.
    ruled: (usize, usize),
    /// Its titles, and whether they go below.
    titles: Vec<(Cell, bool)>,
    /// `cell` is one of them.
    title: Option<bool>,
}

/// Those of a new table in a page whose rules give none to its cells.
const LINES: &str = " border=\"1\" cellspacing=\"0\" cellpadding=\"4\" style=\"border-collapse:collapse\"";
/// The attributes of a tag that `keep` keeps, some other way if it says so, to write them again.
fn kept(tag: &str, keep: impl Fn(&str, &str) -> Option<String>) -> String {
    let mut o = String::new();
    let mut seen = vec![];
    for (n, v) in attributes(tag).unwrap_or_default() {
        let n = n.to_ascii_lowercase();
        // The first of two that are the same is the one that counts.
        if v.len() > 1000 || seen.contains(&n) {
            continue;
        }
        let Some(v) = keep(&n, v) else { continue };
        // As it was if it can be, and always closed.
        let v = if n == "style" || v.contains(['"', '<', '>']) { escape(&unescape(&v)) } else { v };
        o += &format!(" {n}=\"{v}\"");
        seen.push(n);
    }
    o
}
/// What the tag of a table says of its lines and of the room around the text of its cells. Any other thing goes.
fn lines_of(tag: &str) -> String {
    kept(tag, |n, v| match n {
        "border" | "cellspacing" | "cellpadding" | "rules" | "frame" | "bordercolor" => Some(v.to_string()),
        "style" => {
            let v = unescape(v);
            let of_lines = |d: &&str| d.split_once(':').map(|x| x.0.trim().to_ascii_lowercase()).is_some_and(|k| k.starts_with("border") && !k.starts_with("border-image"));
            Some(v.split(';').filter(of_lines).map(str::trim).collect::<Vec<_>>().join(";")).filter(|v| !v.is_empty())
        }
        _ => None,
    })
}
/// The same for a table that has no lines now.
fn without_lines(lines: &str) -> String {
    kept(lines, |n, v| matches!(n, "cellspacing" | "cellpadding").then(|| v.to_string())) + NO_LINES
}
const NO_LINES: &str = " border=\"0\"";
/// Whether the tag of a table says that it has none.
fn says_no_lines(tag: &str) -> bool {
    let of = |n: &str| attribute(tag, n);
    of("border").is_some_and(|b| b.trim() == "0") && of("rules").is_none() && of("frame").is_none() && Said::of(&of("style").unwrap_or_default()).borders().is_none_or(|b| b.iter().all(Option::is_none))
}
/// What goes before the first row of a table, if it is that of the page or only says how its columns are: a document of
/// others may say anything there. `known`: see `column_tags`.
fn safe_head<'a>(head: &'a str, known: &std::collections::HashSet<&str>) -> &'a str {
    let columns = |t: &str| {
        let tag = t.strip_prefix('<').and_then(|t| t.strip_suffix('>')).filter(|t| !t.contains(['<', '>']));
        tag.is_some_and(|t| matches!(t, "/colgroup" | "/col") || ["col", "colgroup"].iter().any(|n| t.split(|c: char| !c.is_ascii_alphanumeric()).next().is_some_and(|x| x.eq_ignore_ascii_case(n))) && attributes(t).is_some_and(|v| v.iter().all(|a| !a.0.get(..2).is_some_and(|n| n.eq_ignore_ascii_case("on")))))
    };
    let mut rest = head.trim();
    while !rest.is_empty() {
        let end = rest.get(1..).and_then(|r| r.find('<')).map_or(rest.len(), |i| i + 1);
        let t = rest[..end].trim();
        if !columns(t) && !known.contains(t) {
            return "";
        }
        rest = &rest[end..];
    }
    head
}
/// What a page says of the columns of its tables and its comments, each tag once.
fn column_tags(s: &str) -> std::collections::HashSet<&str> {
    let of = |t: &str| t.get(..4).is_some_and(|x| x.eq_ignore_ascii_case("<col")) || t.get(..5).is_some_and(|x| x.eq_ignore_ascii_case("</col")) || t.starts_with("<!");
    let mut at = s.find('<');
    let mut o = std::collections::HashSet::new();
    while let Some(i) = at {
        at = s[i + 1..].find('<').map(|k| i + 1 + k);
        o.extend(Some(s[i..at.unwrap_or(s.len())].trim()).filter(|t| of(t)));
    }
    o
}
/// What is behind the letters of a `mark`, if no rule says something else.
const MARKED: u32 = 0xFF_FF00;
/// The longest look of a line across that goes with it.
const LOOK: usize = 200;
/// What the tag of a line across says of its look, and whether that is all it says.
fn look_of_rule(tag: &str) -> (String, bool) {
    let o = kept(tag, |n, v| ["style", "width", "size", "color", "align", "noshade"].contains(&n).then(|| v.split_whitespace().collect::<Vec<_>>().join(" ")));
    let all = attributes(tag).is_some_and(|v| v.iter().all(|a| !["class", "id"].iter().any(|n| a.0.eq_ignore_ascii_case(n))));
    if o.len() > LOOK || o.contains(char::is_control) { (String::new(), false) } else { (o, all) }
}
/// Whether something that the style of a tag says is written again: only as it is written here.
fn goes_back(tag: &str, said: &str) -> bool {
    let Some((k, v)) = said.split_once(':') else { return said.trim().is_empty() };
    let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
    let color = || v.strip_prefix('#').is_some_and(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()));
    match (tag, k.as_str()) {
        ("table", k) => k.starts_with("border") && !k.starts_with("border-image"),
        (_, "text-align") => tag != "span",
        ("caption", "caption-side") => matches!(v.to_ascii_lowercase().as_str(), "top" | "bottom"),
        ("td" | "th", "border") => v.eq_ignore_ascii_case("none"),
        ("span", "color" | "background-color") | ("td" | "th", "background" | "background-color") => color(),
        ("p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6", "background-color") => color(),
        ("span", "font-size") => v.strip_suffix("pt").is_some_and(|n| n.parse::<f32>().is_ok()),
        ("span", "font-family") => v.len() > 2 && v.starts_with('\'') && v.ends_with('\'') && !v.contains(','),
        _ => false,
    }
}
struct Reader {
    out: Vec<Node>,
    runs: Vec<Run>,
    style: Style,
    open: Vec<Open>,
    heading: Option<u8>,
    quote: u8,
    /// Open lists: their number, whether they are ordered and the next number.
    lists: Vec<(u32, bool, u32)>,
    /// The next paragraph is the first of an item.
    item: Option<Item>,
    count: u32,
    table: Option<Table>,
    ruby: crate::ruby::HtmlReader,
    attributes: bool,
    flattened: bool,
    pictures: Vec<Picture>,
    css: Css,
}

pub(super) fn read(s: &str, warnings: &mut Vec<String>, pictures: &mut Vec<Picture>) -> Vec<Node> {
    let (a, b) = body(s);
    let mut r = Reader::of(s);
    r.content(&s[a..b.max(a)]);
    r.end_paragraph();
    r.close("table");
    *pictures = r.pictures;
    if r.attributes {
        warnings.push("Al guardar esta página web, sus elementos pierden las clases, los identificadores y los estilos propios.".into());
    }
    if r.flattened {
        warnings.push("Al guardar esta página web, las listas y los títulos de dentro de las tablas quedan como texto.".into());
    }
    r.out
}

impl Reader {
    fn of(s: &str) -> Reader {
        let mut r = Reader { out: vec![], runs: vec![], style: Style::default(), open: vec![], heading: None, quote: 0, lists: vec![], item: None, count: 0, table: None, attributes: false, flattened: false, pictures: vec![], ruby: Default::default(), css: Css::of(s) };
        r.style.around = r.css.inside(0, "body", "");
        r.style.rtl = is_rtl(s, &r.css);
        r
    }
    /// What a table says before its first row.
    fn head(&mut self) -> Option<&mut String> {
        self.table.as_mut().filter(|t| t.cell.is_none() && t.rows.is_empty()).map(|t| &mut t.head)
    }
    fn content(&mut self, s: &str) {
        let mut i = 0;
        // Ends that are not there: they are not looked for again.
        let mut missing: Vec<String> = vec![];
        while i < s.len() {
            let Some(k) = s[i..].find('<') else {
                self.text(&s[i..]);
                return;
            };
            self.text(&s[i..i + k]);
            i += k;
            let r = &s[i..];
            if r.starts_with("<!--") {
                let end = r.find("-->").map_or(r.len(), |k| k + 3);
                if matches!(&r[..end], "<!--StartFragment-->" | "<!--EndFragment-->") {
                    // Where what was copied began and ended.
                } else if let Some(h) = self.head() {
                    h.push_str(&r[..end]);
                } else {
                    self.source(&r[..end], true);
                }
                i += end;
                continue;
            }
            let c = r.as_bytes().get(1).copied().unwrap_or(0);
            if !(c.is_ascii_alphabetic() || matches!(c, b'/' | b'!' | b'?')) {
                self.text("<");
                i += 1;
                continue;
            }
            let Some(end) = tag_end(r, super::MAX) else {
                self.text(r);
                return;
            };
            let tag = &r[1..end - 1];
            let closes = tag.starts_with('/');
            let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
            if name.is_empty() {
                i += end;
                continue;
            }
            let nested = name == "table" && self.table.as_ref().is_some_and(|t| t.cell.is_some());
            if !closes && (WHOLE.contains(&name.as_str()) || nested || name == "pre") {
                let to = if tag.ends_with('/') || missing.contains(&name) { None } else { closing(r, &name, end) };
                if to.is_none() && !tag.ends_with('/') && !missing.contains(&name) {
                    missing.push(name.clone());
                }
                let to = to.unwrap_or(if matches!(name.as_str(), "script" | "style") { r.len() } else { end });
                if name == "pre" && self.table.is_none() && to > end {
                    self.preformatted(&r[..to], end);
                } else if name == "pre" {
                    i += end;
                    continue;
                } else {
                    self.source(&r[..to], !nested && !matches!(name.as_str(), "svg" | "math" | "button" | "select" | "textarea" | "picture"));
                }
                i += to;
                continue;
            }
            i += end;
            if matches!(name.as_str(), "col" | "colgroup") {
                self.close("caption");
                if let Some(h) = self.head() {
                    h.push_str(&r[..end]);
                    continue;
                }
            }
            if VOID.contains(&name.as_str()) {
                if !closes && !(name == "img" && self.picture(tag)) {
                    self.source(&r[..end], false);
                }
                continue;
            }
            self.on_tag(&name, tag, closes);
        }
    }
    /// A picture that comes inside the page. Any other stays as its source: it is not downloaded.
    fn picture(&mut self, tag: &str) -> bool {
        // Its data is looked at only if it may be one.
        if find(&tag[..tag.floor_char_boundary(1000)], "data:image/", 0).is_none() {
            return false;
        }
        // What it says that a picture of a document does not have would be lost: it stays as it was.
        let Some(has) = attributes(tag) else { return false };
        let value = |n: &str| has.iter().find(|a| a.0.eq_ignore_ascii_case(n)).map(|a| a.1);
        let known = ["src", "alt", "width", "height"];
        if has.iter().any(|a| !known.iter().any(|k| a.0.eq_ignore_ascii_case(k))) || has.len() > known.len() {
            return false;
        }
        let Some(data) = value("src").and_then(|v| v.trim().get(..11).filter(|s| s.eq_ignore_ascii_case("data:image/")).and_then(|_| crate::carried::data(&v.trim()[11..]))) else { return false };
        let Some(kind) = crate::carried::kind(&data) else { return false };
        let side = |n: &str| value(n).and_then(|v| v.trim().trim_end_matches("px").parse::<f64>().ok()).filter(|v| (1. ..=20_000.).contains(v)).map(|v| v * 0.75);
        // `50%`.
        if ["width", "height"].iter().any(|n| value(n).is_some() && side(n).is_none()) {
            return false;
        }
        let own = ooxml::picture::dimensions(&data).map(|(w, h, dx, dy)| (w as f64 / dx * 72., h as f64 / dy * 72.)).filter(|(w, h)| *w > 0. && *h > 0. && *w <= 15_000. && *h <= 15_000.);
        let size = match (side("width"), side("height"), own) {
            (Some(w), Some(h), _) => (w, h),
            (Some(w), None, Some(o)) => (w, o.1 * w / o.0),
            (None, Some(h), Some(o)) => (o.0 * h / o.1, h),
            (None, None, Some(o)) => o,
            _ => return false,
        };
        self.pictures.push(Picture { data, kind, alt: value("alt").map(unescape).unwrap_or_default(), size });
        let r = Run { text: "\u{fffc}".into(), link: self.style.run.link.clone(), picture: self.pictures.len(), ..Default::default() };
        push(self.target(), r);
        true
    }
    /// Source that is kept, on its own or inside the text.
    fn source(&mut self, s: &str, block: bool) {
        if block && self.runs.iter().all(|r| r.text.trim().is_empty()) && self.table.is_none() && self.item.is_none() {
            self.runs.clear();
            if matches!(self.out.last(), Some(Node::Para(Para { kind: Kind::Raw, .. }))) && self.lists.is_empty() {
                // Goes on with the one above.
            }
            for l in super::lines(s) {
                let mut runs = vec![];
                push(&mut runs, Run { text: l.into(), ..Default::default() });
                self.out.push(Node::Para(Para { kind: Kind::Raw, quote: self.quote, inside: self.lists.len().min(MAX_LEVEL as usize) as u8, runs, ..Default::default() }));
            }
            return;
        }
        let link = self.style.run.link.clone();
        let r = Run { text: s.replace("\r\n", "\n"), raw: true, link, ..Default::default() };
        push(self.target(), r);
    }
    fn target(&mut self) -> &mut Vec<Run> {
        match &mut self.table {
            Some(Table { cell: Some(c), .. }) => &mut c.runs,
            _ => &mut self.runs,
        }
    }
    fn text(&mut self, s: &str) {
        // What is in a table and in none of its cells goes before it.
        let loose = self.table.as_ref().is_some_and(|t| t.cell.is_none());
        if s.is_empty() || loose && unescape(s).trim().is_empty() || self.ruby.takes(s) {
            return;
        }
        let t = unescape(s);
        let mut x = String::with_capacity(t.len());
        for c in t.chars() {
            if c.is_ascii_whitespace() {
                if !x.ends_with(' ') {
                    x.push(' ');
                }
            } else {
                x.push(c);
            }
        }
        let style = Run { ruby: self.ruby.open.clone(), ..self.style.run.clone() };
        let v = self.target();
        // Spaces at the start of a line or after another space do not count.
        if v.last().is_none_or(|r| !r.raw && r.text.ends_with([' ', '\n'])) {
            x.drain(..x.len() - x.trim_start_matches(' ').len());
        }
        push(v, Run { text: x, ..style });
    }
    fn preformatted(&mut self, whole: &str, begin: usize) {
        self.end_paragraph();
        let end = whole.rfind("</").unwrap_or(whole.len()).max(begin);
        let inner = &whole[begin..end];
        let class = |t: &str| attribute(t, "class").and_then(|c| c.split_whitespace().find_map(|c| c.strip_prefix("language-").or(c.strip_prefix("lang-")).map(String::from)));
        let first = inner.trim_start();
        let lang = first.strip_prefix("<code").and_then(|r| class(&r[..r.find('>')?])).or_else(|| class(&whole[1..begin - 1])).filter(|l| l.len() <= 40).unwrap_or_default();
        // Its tags give colours: only the text counts.
        let mut t = String::new();
        let mut r = inner;
        while let Some(i) = r.find('<') {
            t.push_str(&r[..i]);
            match tag_end(&r[i..], 1 << 20) {
                Some(e) => {
                    if r[i..].get(..3).is_some_and(|x| x.eq_ignore_ascii_case("<br")) {
                        t.push('\n');
                    }
                    r = &r[i + e..];
                }
                None => {
                    t.push('<');
                    r = &r[i + 1..];
                }
            }
        }
        t.push_str(r);
        let t = unescape(&t);
        // The break after `<pre>` does not count.
        let t = t.strip_prefix("\r\n").or_else(|| t.strip_prefix('\n')).unwrap_or(&t);
        let t = t.strip_suffix('\n').unwrap_or(t);
        if matches!(self.out.last(), Some(Node::Para(Para { kind: Kind::Code(l), .. })) if *l == lang) {
            self.out.push(Node::Para(Para { quote: self.quote, ..Default::default() }));
        }
        if let Some(item) = self.item.take() {
            self.out.push(Node::Para(Para { quote: self.quote, item: Some(item), ..Default::default() }));
        }
        let inside = self.lists.len().min(MAX_LEVEL as usize) as u8;
        for l in super::lines(t) {
            let mut runs = vec![];
            push(&mut runs, Run { text: l.into(), ..Default::default() });
            self.out.push(Node::Para(Para { kind: Kind::Code(lang.clone()), quote: self.quote, inside, runs, ..Default::default() }));
        }
    }
    fn end_paragraph(&mut self) {
        if let Some(Table { cell: Some(c), .. }) = &mut self.table {
            // Paragraphs of a cell: one under another.
            if c.runs.last().is_some_and(|r| !r.text.ends_with('\n')) {
                push(&mut c.runs, Run { text: "\n".into(), ..Default::default() });
            }
            return;
        }
        let mut runs = std::mem::take(&mut self.runs);
        trim(&mut runs);
        if runs.is_empty() {
            return;
        }
        // `<p><br></p>` is how an empty paragraph is written.
        if runs.len() == 1 && runs[0].text == "\n" {
            runs.clear();
        }
        let item = self.item.take();
        let inside = if item.is_some() { 0 } else { self.lists.len().min(MAX_LEVEL as usize) as u8 };
        self.out.push(Node::Para(Para { kind: self.heading.map_or(Kind::Normal, Kind::Heading), quote: self.quote, inside, item, align: self.style.align, rtl: self.style.rtl, fill: self.style.fill, runs }));
    }
    /// Closes the last open element with that name and those inside it.
    fn close(&mut self, n: &str) {
        // An end of a paragraph or of a format does not go through a cell.
        let limit = if matches!(n, "table" | "tr" | "td" | "th" | "tbody" | "thead" | "tfoot" | "caption") { 0 } else { self.open.iter().rposition(|o| matches!(o.name.as_str(), "td" | "th" | "caption")).map_or(0, |i| i + 1) };
        let Some(i) = self.open.iter().rposition(|o| o.name == n).filter(|i| *i >= limit) else {
            return;
        };
        for o in self.open.split_off(i).into_iter().rev() {
            self.style = o.style;
            match o.name.as_str() {
                "blockquote" => self.quote = o.quote,
                "ul" | "ol" | "menu" => {
                    self.lists.pop();
                    self.item = None;
                }
                "li" => {
                    if let Some(item) = self.item.take() {
                        self.out.push(Node::Para(Para { quote: self.quote, item: Some(item), ..Default::default() }));
                    }
                }
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => self.heading = None,
                "td" | "th" => {
                    if let Some(t) = &mut self.table {
                        if let Some(mut c) = t.cell.take() {
                            trim(&mut c.runs);
                            if t.rows.is_empty() {
                                t.rows.push(vec![]);
                            }
                            t.rows.last_mut().unwrap().push(c);
                        }
                    }
                }
                "caption" => {
                    if let Some(t) = self.table.as_mut().filter(|t| t.title.is_some()) {
                        let (cell, below) = (t.cell.take(), t.title.take());
                        if let Some(mut c) = cell {
                            trim(&mut c.runs);
                            t.titles.push((c, below == Some(true)));
                        }
                    }
                }
                "table" => {
                    if let Some(mut t) = self.table.take() {
                        let mut titles = |below: bool, o: &mut Vec<Node>| {
                            for (c, _) in t.titles.iter_mut().filter(|c| c.1 == below && !c.0.runs.is_empty()) {
                                o.push(Node::Para(Para { kind: Kind::Caption(below), quote: t.quote, align: c.align, runs: std::mem::take(&mut c.runs), ..Default::default() }));
                            }
                        };
                        titles(false, &mut self.out);
                        let rows: Vec<Vec<Cell>> = t.rows.into_iter().filter(|r| !r.is_empty()).collect();
                        if !rows.is_empty() {
                            // A line under some of them is not a grid.
                            let ruled = t.ruled.0 > 0 && t.ruled.0 * 2 >= t.ruled.1;
                            let drawn = ruled || !says_no_lines(&t.tag);
                            // Those that a class gives to its cells, or each one its own, are not written again there.
                            let lines = if ruled && cells_ruled(&self.css) != Some(true) { LINES.into() } else { lines_of(&t.tag) };
                            let web = Told { drawn, columns: columns_of(&rows), lines: &lines, head: &t.head }.write();
                            self.out.push(Node::Table(rows, t.quote, t.float, Lines { drawn, rtl: t.rtl, other: false, web: Some(web.into()) }));
                        }
                        titles(true, &mut self.out);
                    }
                }
                _ => {}
            }
        }
    }
    #[allow(clippy::too_many_lines)]
    fn on_tag(&mut self, n: &str, tag: &str, closes: bool) {
        let block = BLOCKS.contains(&n);
        if block {
            self.ruby.leave();
            self.end_paragraph();
        }
        let runs = match &mut self.table {
            Some(Table { cell: Some(c), .. }) => &mut c.runs,
            _ => &mut self.runs,
        };
        if self.ruby.on_tag(n, tag, closes, runs.iter_mut().rev().map(|r| &mut r.ruby)) {
            return;
        }
        if closes {
            self.close(n);
            return;
        }
        match n {
            "br" => {
                let r = Run { text: "\n".into(), ..Default::default() };
                push(self.target(), r);
                return;
            }
            "hr" => {
                if self.table.is_none() {
                    let (look, all) = look_of_rule(tag);
                    self.attributes |= !all;
                    self.out.push(Node::Para(Para { kind: Kind::Rule(look), quote: self.quote, inside: self.lists.len().min(MAX_LEVEL as usize) as u8, ..Default::default() }));
                }
                return;
            }
            // Those that the next one closes.
            "p" => self.close("p"),
            "li" if self.open.iter().rposition(|o| o.name == "li") > self.open.iter().rposition(|o| matches!(o.name.as_str(), "ul" | "ol" | "menu")) => self.close("li"),
            "tbody" | "thead" | "tfoot" => self.close("caption"),
            "tr" => {
                self.close("caption");
                self.close("td");
                self.close("th");
                self.close("tr");
            }
            "td" | "th" => {
                self.close("caption");
                self.close("td");
                self.close("th");
            }
            "dt" | "dd" => {
                self.close("dt");
                self.close("dd");
            }
            _ => {}
        }
        if self.open.len() >= MAX_OPEN {
            return;
        }
        self.attributes |= ["class", "id"].iter().any(|a| attribute(tag, a).is_some_and(|v| !(n == "code" && v.starts_with("language-")))) || attribute(tag, "style").is_some_and(|v| !v.split(';').all(|d| goes_back(n, d)));
        self.open.push(Open { name: n.into(), style: self.style.clone(), quote: self.quote });
        let in_cell = self.table.as_ref().is_some_and(|t| t.cell.is_some());
        let class = if self.css.is_empty() { None } else { attribute(tag, "class") };
        let class = class.as_deref().unwrap_or("");
        let said = self.css.said_in(self.style.around, n, class, &attribute(tag, "style").unwrap_or_default());
        let e = &mut self.style;
        e.around = self.css.inside(e.around, n, class);
        if let Some(r) = direction(tag, &said).filter(|_| block || matches!(n, "html" | "body" | "table" | "tbody" | "thead" | "tfoot" | "tr" | "td" | "th" | "ul" | "ol")) {
            e.rtl = r;
        }
        let rtl = e.rtl;
        match n {
            "b" | "strong" => e.run.bold = true,
            "i" | "em" | "cite" | "var" | "dfn" => e.run.italic = true,
            "u" | "ins" => e.run.underline = true,
            "s" | "strike" | "del" => e.run.strike = true,
            "mark" => e.run.look.fill = Some(MARKED),
            "code" | "kbd" | "samp" | "tt" => e.run.code = true,
            "sup" => e.run.position = 1,
            "sub" => e.run.position = -1,
            "a" => {
                e.run.link = attribute(tag, "href").map(|h| h.trim().replace(' ', "%20")).filter(|h| is_safe_link(h));
                self.attributes |= e.run.link.is_none() || attribute(tag, "name").is_some();
            }
            "center" => e.align = Align::Center,
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.flattened |= in_cell;
                if !in_cell {
                    self.heading = Some(n.as_bytes()[1] - b'0');
                }
            }
            "blockquote" => self.quote = (self.quote + 1).min(MAX_LEVEL),
            "ul" | "ol" | "menu" => {
                self.count += 1;
                let first = attribute(tag, "start").and_then(|s| s.trim().parse().ok()).unwrap_or(1);
                self.lists.push((self.count, n == "ol", first));
                // The text of the item above it goes first.
                if let Some(item) = self.item.take() {
                    self.out.push(Node::Para(Para { quote: self.quote, item: Some(item), ..Default::default() }));
                }
            }
            "li" if in_cell => {
                self.flattened = true;
                self.text("• ");
            }
            "li" => {
                let level = self.lists.len().saturating_sub(1).min(MAX_LEVEL as usize) as u8;
                if self.lists.is_empty() {
                    self.count += 1;
                }
                let (list, ordered, number) = match self.lists.last_mut() {
                    Some(l) => {
                        l.2 = l.2.saturating_add(1);
                        (l.0, l.1, l.2 - 1)
                    }
                    None => (self.count, false, 1),
                };
                self.item = Some(Item { list, ordered, level, number });
            }
            "table" => self.table = Some(Table { tag: tag.into(), head: String::new(), rows: vec![], cell: None, quote: self.quote, float: crate::html::float(tag), rtl, ruled: (0, 0), titles: vec![], title: None }),
            "caption" if !in_cell => {
                let below = said.get("caption-side").map(String::from).or_else(|| self.css.said("table", "", "").get("caption-side").map(String::from)).or_else(|| attribute(tag, "align"));
                if let Some(t) = &mut self.table {
                    t.title = Some(below.is_some_and(|v| v.eq_ignore_ascii_case("bottom")));
                    t.cell = Some(Cell { align: alignment(tag, &said, rtl).unwrap_or(Align::Center), rtl, cols: 1, rows: 1, ..Default::default() });
                }
                self.style.run = Run::default();
            }
            "tr" => {
                if let Some(t) = &mut self.table {
                    t.rows.push(vec![]);
                }
            }
            "td" | "th" => {
                let span = |a: &str| attribute(tag, a).and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(1).clamp(1, 1000);
                let align = alignment(tag, &said, rtl).unwrap_or_default();
                let fill = said.get("background-color").and_then(css::color).or_else(|| css::color(&attribute(tag, "bgcolor")?));
                if let Some(t) = &mut self.table {
                    t.ruled.0 += said.borders().is_some_and(|b| b.iter().any(Option::is_some)) as usize;
                    t.ruled.1 += 1;
                    t.cell = Some(Cell { runs: vec![], header: n == "th", align, rtl, cols: span("colspan"), rows: span("rowspan"), fill });
                }
                self.style.run = Run::default();
            }
            _ => {}
        }
        if block {
            if let Some(c) = self.table.as_mut().and_then(|t| t.cell.as_mut()).filter(|c| in_cell && c.runs.is_empty()) {
                c.rtl = rtl;
            }
            if let Some(a) = alignment(tag, &said, rtl) {
                self.style.align = a;
                // A cell goes as its first paragraph: this is how other programs, and the pages of the exports, say it.
                if let Some(c) = self.table.as_mut().and_then(|t| t.cell.as_mut()).filter(|c| in_cell && c.runs.is_empty()) {
                    c.align = a;
                }
            }
        }
        // What is behind a block is behind the paragraphs in it; that of a table and its parts is of its cells.
        if let Some(c) = said.get("background-color").filter(|_| block && !matches!(n, "table" | "caption" | "tbody" | "thead" | "tfoot" | "tr" | "td" | "th")) {
            self.style.fill = css::color(c).or(self.style.fill);
            if let Some(c) = self.table.as_mut().and_then(|t| t.cell.as_mut()).filter(|c| in_cell && c.runs.is_empty()) {
                c.fill = c.fill.or(self.style.fill);
            }
        }
        let e = &mut self.style.run;
        // `th` and the headings are bold by themselves.
        let strong = self.heading.is_some() || self.table.as_ref().and_then(|t| t.cell.as_ref()).is_some_and(|c| c.header);
        e.look.light = said.bold().map_or(e.look.light, |b| strong && !b) && !matches!(n, "b" | "strong");
        e.bold = said.bold().filter(|_| !strong).unwrap_or(e.bold);
        e.italic = said.italic().unwrap_or(e.italic);
        if let Some(d) = said.get("text-decoration") {
            e.underline |= d.contains("underline");
            e.strike |= d.contains("line-through");
        }
        let own = letters(&said, !block && !matches!(n, "tbody" | "thead" | "tfoot" | "caption"));
        let font = |a: &str| if n == "font" { attribute(tag, a) } else { None };
        e.look.color = own.color.or_else(|| css::color(&font("color")?)).or(e.look.color);
        e.look.font = own.font.or_else(|| css::family(&font("face")?)).or(e.look.font.take());
        (e.look.size, e.look.fill) = (own.size.or(e.look.size), own.fill.or(e.look.fill));
    }
}

/// What is said of the letters; `inside`: what is behind it is behind them.
fn letters(s: &Said, inside: bool) -> Letters {
    let color = |k: &str| s.get(k).and_then(css::color);
    Letters { color: color("color"), fill: if inside { color("background-color") } else { None }, font: s.get("font-family").and_then(css::family), size: s.get("font-size").and_then(css::points), light: s.bold() == Some(false), ..Default::default() }
}
/// Whether an element says that it goes from right to left, or that it does not.
fn direction(tag: &str, s: &Said) -> Option<bool> {
    let v = s.get("direction").map(String::from).or_else(|| attribute(tag, "dir"))?;
    if v.eq_ignore_ascii_case("rtl") { Some(true) } else { v.eq_ignore_ascii_case("ltr").then_some(false) }
}
/// Whether all of a page goes from right to left.
fn is_rtl(page: &str, rules: &Css) -> bool {
    let of = |t: &str| {
        let at = find(page, t, 0)?;
        let tag = page[at + 1..].split('>').next()?;
        direction(tag, &rules.said_in(0, &t[1..], "", &attribute(tag, "style").unwrap_or_default()))
    };
    of("<body").or_else(|| of("<html")).unwrap_or(false)
}
/// From the side of the page to where the text begins in one that goes from right to left, or the other way round.
fn turned(a: Align) -> Align {
    match a {
        Align::Left => Align::Right,
        Align::Right => Align::Left,
        a => a,
    }
}
fn alignment(tag: &str, s: &Said, rtl: bool) -> Option<Align> {
    // Those of Excel say `general`, that is not one of them: then what the tag says is seen.
    let known = |v: &&str| matches!(*v, "left" | "start" | "center" | "right" | "end" | "justify");
    let v = s.get("text-align").filter(known).map(String::from).or_else(|| attribute(tag, "align").map(|a| a.to_lowercase()))?;
    Some(match v.as_str() {
        "center" => Align::Center,
        "end" => Align::Right,
        "start" => Align::Left,
        "right" if rtl => Align::Left,
        "left" if rtl => Align::Right,
        "right" => Align::Right,
        "justify" => Align::Justified,
        "left" => Align::Left,
        _ => return None,
    })
}
/// Without spaces at the ends nor the last line break.
fn trim(v: &mut Vec<Run>) {
    while let Some(r) = v.first_mut().filter(|r| !r.raw) {
        let k = r.text.len() - r.text.trim_start_matches(' ').len();
        r.text.drain(..k);
        if !r.text.is_empty() {
            break;
        }
        v.remove(0);
    }
    while let Some(r) = v.last_mut().filter(|r| !r.raw) {
        r.text.truncate(r.text.trim_end_matches(' ').len());
        if v.len() > 1 || v[0].text.len() > 1 {
            let r = v.last_mut().unwrap();
            if r.text.ends_with('\n') {
                r.text.pop();
                r.text.truncate(r.text.trim_end_matches(' ').len());
            }
        }
        if !v.last().unwrap().text.is_empty() {
            break;
        }
        v.pop();
    }
}
/// Where a tag that starts here ends, minding its quotes and looking no further than `most`.
fn tag_end(s: &str, most: usize) -> Option<usize> {
    let mut quote = None;
    for (i, c) in s.bytes().enumerate().skip(1).take(most) {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') if s.as_bytes()[i - 1] == b'=' => quote = Some(c),
            (None, b'>') => return Some(i + 1),
            _ => {}
        }
    }
    // A quote without its pair.
    s.find('>').map(|i| i + 1)
}
/// Where the element that starts at the beginning of `s` ends, with those of its name inside.
fn closing(s: &str, name: &str, from: usize) -> Option<usize> {
    let (open, close) = (format!("<{name}"), format!("</{name}"));
    let nests = !matches!(name, "script" | "style" | "textarea" | "title");
    let mut depth = 1;
    let mut i = from;
    loop {
        let e = find(s, &close, i)?;
        let mut k = i;
        while let Some(o) = nests.then(|| find(&s[..e], &open, k)).flatten() {
            if !s.as_bytes().get(o + open.len()).is_some_and(u8::is_ascii_alphanumeric) {
                depth += 1;
            }
            k = o + open.len();
        }
        depth -= 1;
        i = e + close.len();
        if depth == 0 {
            return Some(s[i..].find('>').map_or(s.len(), |k| i + k + 1));
        }
    }
}

// ---------- Writing ----------

/// `there`: what the rules of the page already say of it, with what is behind a `mark` as its fill; `usual`: what it is seen with if they say nothing.
fn inline(v: &[Run], there: &Letters, usual: &Letters) -> String {
    let mut o = String::new();
    let mut link: Option<&str> = None;
    let mut ruby: Option<&crate::ruby::HtmlRuby> = None;
    for r in v {
        let mut l = r.link.as_deref().filter(|l| is_safe_link(l));
        let over = crate::ruby::known(&r.ruby);
        let goes_on = matches!((ruby, over), (Some(a), Some(b)) if a.id == b.id);
        if goes_on {
            l = link;
        } else if let Some(r) = ruby.take() {
            o.push_str(&r.write().1);
        }
        if l != link {
            if link.is_some() {
                o.push_str("</a>");
            }
            if let Some(l) = l {
                o.push_str(&format!("<a href=\"{}\">", escape(l)));
            }
            link = l;
        }
        if let Some(r) = over.filter(|_| !goes_on) {
            o.push_str(&r.write().0);
            ruby = Some(r);
        }
        if r.raw {
            o.push_str(&r.text);
            continue;
        }
        let (mut closes, at) = (String::new(), o.len());
        for (on, t) in [(r.bold, "b"), (r.italic, "i"), (r.underline, "u"), (r.strike, "s"), (r.position > 0, "sup"), (r.position < 0, "sub"), (r.code, "code")] {
            if on {
                o.push_str(&format!("<{t}>"));
                closes.insert_str(0, &format!("</{t}>"));
            }
        }
        // A line break alone has no letters.
        let mut st = if r.text.trim_matches('\n').is_empty() { String::new() } else { look(r, there, usual) };
        if there.fill.is_some_and(|c| st == format!("background-color:#{c:06x}")) {
            o.push_str("<mark>");
            closes.insert_str(0, "</mark>");
            st.clear();
        }
        if !st.is_empty() {
            o.push_str(&format!("<span style=\"{st}\">"));
            closes.insert_str(0, "</span>");
        }
        // Two spaces in a row, or one at an end, would be lost.
        let mut before = o.is_empty() || o.ends_with("<br>") || !st.is_empty() && at == 0;
        for c in r.text.chars() {
            match c {
                '\n' => o.push_str("<br>"),
                ' ' if before => o.push_str("&nbsp;"),
                '\u{a0}' => o.push_str("&nbsp;"),
                '<' => o.push_str("&lt;"),
                '>' => o.push_str("&gt;"),
                '&' => o.push_str("&amp;"),
                c => o.push(c),
            }
            before = c == ' ' || c == '\n';
        }
        o.push_str(&closes);
    }
    if let Some(r) = ruby {
        o.push_str(&r.write().1);
    }
    if link.is_some() {
        o.push_str("</a>");
    }
    o
}
fn look(r: &Run, there: &Letters, usual: &Letters) -> String {
    let l = &r.look;
    let mut v = vec![];
    // What each one says, or what is seen without it.
    let color = |x: &Letters| x.color.or(usual.color).unwrap_or(0);
    if color(l) != color(there) && r.link.is_none() {
        v.push(format!("color:#{:06x}", color(l)));
    }
    v.extend(l.fill.map(|c| format!("background-color:#{c:06x}")));
    let font = |x: &Letters| x.font.clone().or(usual.font.clone());
    if let Some(f) = font(l).filter(|f| !r.code && Some(f) != font(there).as_ref()) {
        v.push(format!("font-family:'{}'", escape(&bare_name(&f))));
    }
    if let Some(s) = l.size.or(usual.size).filter(|s| there.size.or(usual.size).is_none_or(|t| (s - t).abs() > 0.05)) {
        v.push(format!("font-size:{s}pt"));
    }
    if l.light != there.light {
        v.push(if l.light { "font-weight:normal" } else { "font-weight:bold" }.into());
    } else if there.bold && !r.bold {
        v.push("font-weight:normal".into());
    }
    if there.italic && !r.italic {
        v.push("font-style:normal".into());
    }
    v.join(";")
}
/// The colour behind a paragraph that has to be said, with the one that the rules give it.
fn behind(fill: Option<u32>, there: Option<u32>) -> Option<String> {
    match fill {
        _ if fill == there => None,
        Some(c) => Some(format!("background-color:#{c:06x}")),
        None => Some("background-color:transparent".into()),
    }
}
/// The name of a font, without what would end it.
fn bare_name(font: &str) -> String {
    font.replace(['\'', '"', ';', '\\', '<', '{', '}'], "")
}
/// The elements of a page of ours that have letters, with what these are usually seen with.
const WITH_LETTERS: [(&str, Kind); 10] = [("p", Kind::Normal), ("li", Kind::Normal), ("td", Kind::Normal), ("th", Kind::Normal), ("h1", Kind::Heading(1)), ("h2", Kind::Heading(2)), ("h3", Kind::Heading(3)), ("h4", Kind::Heading(4)), ("h5", Kind::Heading(5)), ("h6", Kind::Heading(6))];
/// Whether an item goes alone in its `li`.
fn is_bare(p: &Para) -> bool {
    p.item.is_some() && !p.rtl && p.align == Align::Left && p.fill.is_none() && !matches!(p.kind, Kind::Heading(_))
}
/// The rules of a new page: for each element, the letters that most of its text has. `grid`: the lines of its tables.
fn rules(v: &[Node], grid: Option<(f32, u32)>) -> String {
    let mut o = String::new();
    // Letters of each font, size, colour and weight.
    let mut found: Vec<Vec<(Letters, usize)>> = vec![vec![]; WITH_LETTERS.len()];
    let mut count = |tag: usize, runs: &[Run]| {
        for r in runs.iter().filter(|r| !r.raw) {
            let of = &mut found[tag];
            let n = r.text.chars().filter(|c| !c.is_whitespace()).count();
            // Neither code nor a link says it of the others.
            if n == 0 || r.code || r.link.is_some() {
                continue;
            }
            let l = Letters { fill: None, ..r.look.clone() };
            match of.iter().position(|x| x.0 == l) {
                Some(k) => of[k].1 += n,
                None if of.len() < 100 => of.push((l, n)),
                None => {}
            }
        }
    };
    for n in v {
        match n {
            Node::Para(p) => match p.kind {
                Kind::Heading(n) => count(3 + n.clamp(1, 6) as usize, &p.runs),
                // A quote has a colour of its own.
                Kind::Normal if p.quote == 0 => count(is_bare(p) as usize, &p.runs),
                _ => {}
            },
            Node::Table(t, ..) => t.iter().flatten().for_each(|c| count(2 + c.header as usize, &c.runs)),
        }
    }
    let mut same: Vec<(String, Vec<&str>)> = vec![];
    for ((tag, kind), of) in WITH_LETTERS.iter().zip(&found) {
        let Some((l, _)) = of.iter().max_by_key(|x| x.1) else { continue };
        let usual = Letters::usual(kind, false);
        let mut s = format!("font-family:'{}';font-size:{}pt", bare_name(l.font.as_ref().or(usual.font.as_ref()).map_or("", |f| f)), l.size.or(usual.size).unwrap_or(11.));
        if let Some(c) = l.color.or(usual.color) {
            s += &format!(";color:#{c:06x}");
        }
        if l.light {
            s += ";font-weight:normal";
        }
        match same.iter_mut().find(|x| x.0 == s) {
            Some(x) => x.1.push(tag),
            None => same.push((s, vec![tag])),
        }
    }
    for (s, tags) in same {
        o += &format!("{}{{{s}}}\n", tags.join(","));
    }
    if v.iter().any(|n| matches!(n, Node::Table(..))) {
        if let Some((w, c)) = grid {
            o += &format!("table{{border-collapse:collapse}}\ntd,th{{border:{w}pt solid #{c:06x};padding:0 5pt}}\n");
        }
    }
    if o.is_empty() { o } else { format!("<style>\n{o}</style>\n") }
}
/// `there`: how the rules of the page align it. `rtl`: whether it goes from right to left, and whether the page does.
fn styled(a: Align, rtl: (bool, bool), there: Align, fill: Option<u32>, more: Option<&str>) -> String {
    let dir = match rtl {
        (a, b) if a == b => "",
        (true, _) => " dir=\"rtl\"",
        _ => " dir=\"ltr\"",
    };
    let a = if rtl.0 { turned(a) } else { a };
    // Where it goes if nothing is said.
    let usual = if rtl.0 { Align::Right } else { Align::Left };
    let side = match a {
        Align::Center => "center",
        Align::Justified | Align::JustifiedAll | Align::JustifiedCenter => "justify",
        a if a == usual && there == Align::Left => "",
        Align::Right => "right",
        Align::Left => "left",
    };
    let mut v = vec![];
    v.extend((!side.is_empty()).then(|| format!("text-align:{side}")));
    v.extend(fill.map(|c| format!("background-color:#{c:06x}")));
    v.extend(more.map(String::from));
    if v.is_empty() { dir.into() } else { format!("{dir} style=\"{}\"", v.join(";")) }
}

/// Whether the rules of a page say lines for its cells, whatever their class is, or that they have none, as in those
/// of Excel.
fn cells_ruled(rules: &Css) -> Option<bool> {
    rules.said_in(["body", "table", "tr"].iter().fold(0, |a, t| rules.inside(a, t, "")), "td", "", "").borders().map(|b| b.iter().any(Option::is_some))
}
/// How many columns the first row of a table takes.
fn columns_of(t: &[Vec<Cell>]) -> usize {
    t.first().map_or(0, |r| r.iter().map(|c| c.cols).sum())
}
/// The page, with the head and the end it had (`old`), and whether some table had other lines there. `grid`: the
/// lines of the tables of a new one.
pub(super) fn write(v: &[Node], old: &str, title: &str, grid: Option<(f32, u32)>) -> (String, bool) {
    let mut o = String::new();
    let style = if old.trim().is_empty() { rules(v, grid) } else { String::new() };
    let rules = Css::of(if style.is_empty() { &old[..body(old).0] } else { &style });
    let marked = {
        let s = rules.said_in(rules.inside(0, "body", ""), "mark", "", "");
        match (s.get("background-color"), s.get("color")) {
            (None, None) => Some(MARKED),
            (c, None) => c.and_then(css::color),
            _ => None,
        }
    };
    let there = |tag: &str| {
        // Without its class, that is not written.
        let out = match tag {
            "td" | "th" => &["body", "table", "tr"][..],
            _ => &["body"],
        };
        let s = rules.said_in(out.iter().fold(0, |a, t| rules.inside(a, t, "")), tag, "", "");
        // Only of what is bold by itself is it said that it is not.
        let strong = tag == "th" || tag.starts_with('h');
        let l = letters(&s, false);
        (Letters { light: l.light && strong, bold: !strong && s.bold() == Some(true), italic: s.italic() == Some(true), fill: marked, ..l }, alignment("", &s, false).unwrap_or_default())
    };
    let page_rtl = is_rtl(old, &rules);
    let fills = |tag: &str| rules.said_in(rules.inside(0, "body", ""), tag, "", "").get("background-color").and_then(css::color);
    let ruled = cells_ruled(&rules);
    // The title of a table goes in its tag if it is beside it.
    let caption = |p: &Para, below: bool| {
        let s = rules.said("caption", "", "");
        let side = s.get("caption-side").map(String::from).or_else(|| rules.said("table", "", "").get("caption-side").map(String::from));
        let other = below != side.is_some_and(|v| v == "bottom");
        let at = other.then_some(if below { "caption-side:bottom" } else { "caption-side:top" });
        let x = inline(&p.runs, &Letters { light: false, fill: marked, ..letters(&s, false) }, &Letters::usual(&p.kind, false));
        let usual = alignment("", &s, false).unwrap_or(Align::Center);
        let align = if p.align == usual && p.rtl == page_rtl { String::new() } else { styled(p.align, (p.rtl, page_rtl), usual, None, at) };
        let align = if align.is_empty() { at.map_or(align, |a| format!(" style=\"{a}\"")) } else { align };
        if x.is_empty() { x } else { format!("<caption{align}>{x}</caption>\n") }
    };
    let titled = |i: usize, below: bool| v.get(i).and_then(|n| if let Node::Para(p) = n { Some(p) } else { None }).filter(|p| p.kind == Kind::Caption(below));
    let (mut other_lines, mut known) = (false, None);
    let mut quote = 0u8;
    // Open lists, each with an item open.
    let mut lists: Vec<(u32, bool)> = vec![];
    fn close_lists(o: &mut String, lists: &mut Vec<(u32, bool)>, n: usize) {
        while lists.len() > n {
            let l = lists.pop().unwrap();
            o.push_str(if l.1 { "</li>\n</ol>\n" } else { "</li>\n</ul>\n" });
        }
    }
    let mut i = 0;
    while i < v.len() {
        let (q, item, inside) = match &v[i] {
            Node::Para(p) => (p.quote, p.item, p.inside),
            Node::Table(_, q, ..) => (*q, None, 0),
        };
        if q != quote {
            close_lists(&mut o, &mut lists, 0);
            while quote > q {
                o.push_str("</blockquote>\n");
                quote -= 1;
            }
            while quote < q {
                o.push_str("<blockquote>\n");
                quote += 1;
            }
        }
        match item {
            Some(it) => {
                let l = it.level as usize;
                close_lists(&mut o, &mut lists, l + 1);
                if lists.len() == l + 1 && lists[l] != (it.list, it.ordered) {
                    close_lists(&mut o, &mut lists, l);
                }
                if lists.len() == l + 1 {
                    o.push_str("</li>\n<li>");
                }
                while lists.len() < l + 1 {
                    if !o.is_empty() && !o.ends_with('\n') {
                        o.push('\n');
                    }
                    let first = if it.ordered && it.number != 1 && lists.len() == l { format!(" start=\"{}\"", it.number) } else { String::new() };
                    o.push_str(&if it.ordered { format!("<ol{first}>\n<li>") } else { "<ul>\n<li>".to_string() });
                    lists.push((it.list, it.ordered));
                }
            }
            None => {
                let n = inside as usize;
                close_lists(&mut o, &mut lists, n);
                if !lists.is_empty() && !o.ends_with('\n') {
                    o.push('\n');
                }
            }
        }
        match &v[i] {
            Node::Table(t, _, float, lines) => {
                other_lines |= lines.web.is_some() && lines.other;
                let was = lines.web.as_deref().map(Told::of);
                let said = match &was {
                    // They are those that were there.
                    Some(w) if w.drawn == lines.drawn => lines_of(&format!("table{}", w.lines)),
                    Some(w) if !lines.drawn => without_lines(&format!("table{}", w.lines)),
                    None if !lines.drawn => NO_LINES.into(),
                    _ if ruled == Some(true) => String::new(),
                    _ => LINES.into(),
                };
                let mut head = was.map_or(String::new(), |w| if w.head.is_empty() || w.columns != columns_of(t) { String::new() } else { safe_head(w.head, known.get_or_insert_with(|| column_tags(old))).to_string() });
                if !head.is_empty() {
                    head.push('\n');
                }
                let above = i.checked_sub(1).and_then(|k| titled(k, false));
                let below = if above.is_none() { titled(i + 1, true) } else { None };
                let inside = above.map(|p| caption(p, false)).or_else(|| below.map(|p| caption(p, true))).unwrap_or_default();
                // The rules of the page would put them back.
                table(&mut o, t, *float, &there, &(inside + &head), &said, (lines.rtl, page_rtl), match (ruled, lines.drawn) {
                    (Some(true), false) => Some("border:none"),
                    // Not to a table that only had them around.
                    (Some(false), true) if said == LINES => Some("border:.5pt solid"),
                    _ => None,
                });
                i += below.is_some() as usize;
            },
            Node::Para(p) => match &p.kind {
                Kind::Code(_) | Kind::Raw => {
                    let mut text = String::new();
                    let begin = i;
                    while let Some(Node::Para(x)) = v.get(i).filter(|n| matches!(n, Node::Para(x) if x.kind == p.kind && x.quote == p.quote && x.inside == p.inside)) {
                        if i > begin {
                            text.push('\n');
                        }
                        x.runs.iter().for_each(|r| text.push_str(&r.text));
                        i += 1;
                    }
                    match &p.kind {
                        Kind::Code(l) => {
                            let class = if l.is_empty() { String::new() } else { format!(" class=\"language-{}\"", escape(l)) };
                            // `<pre>` skips a first line break.
                            let gap = if text.starts_with('\n') { "\n" } else { "" };
                            o.push_str(&format!("<pre>{gap}<code{class}>{}</code></pre>\n", text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")));
                        }
                        _ => {
                            o.push_str(&text);
                            o.push('\n');
                        }
                    }
                    continue;
                }
                Kind::Rule(look) => o.push_str(&format!("<hr{}>\n", look_of_rule(&format!("hr{look}")).0)),
                Kind::Caption(false) if matches!(v.get(i + 1), Some(Node::Table(..))) => {}
                kind => {
                    let tag = if let Kind::Heading(n) = kind { format!("h{n}") } else { "p".into() };
                    let bare = is_bare(p);
                    let (letters, align) = there(if bare { "li" } else { &tag });
                    let x = inline(&p.runs, &letters, &Letters::usual(kind, tag == "p" && q > 0 && item.is_none() && inside == 0));
                    let code = |n: Option<&Node>| matches!(n, Some(Node::Para(Para { kind: Kind::Code(_), .. })));
                    if x.is_empty() && item.is_none() && i > 0 && code(v.get(i - 1)) && code(v.get(i + 1)) {
                        // Only separates two blocks of code.
                    } else if bare {
                        o.push_str(&x);
                    } else {
                        let x = if x.is_empty() { "<br>" } else { &x };
                        o.push_str(&format!("<{tag}{}>{x}</{tag}>", styled(p.align, (p.rtl, page_rtl), align, None, behind(p.fill, fills(&tag)).as_deref())));
                        if item.is_none() {
                            o.push('\n');
                        }
                    }
                }
            },
        }
        i += 1;
    }
    close_lists(&mut o, &mut lists, 0);
    o.push_str(&"</blockquote>\n".repeat(quote as usize));
    if old.trim().is_empty() {
        return (format!("<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>{}</title>\n{style}</head>\n<body>\n{o}</body>\n</html>\n", escape(title)), other_lines);
    }
    let (a, b) = body(old);
    let mut head = old[..a].to_string();
    let low = head.to_ascii_lowercase();
    if let Some((from, to, _)) = charset(&low) {
        head.replace_range(from..to, "utf-8");
    }
    let gap = if head.is_empty() || head.ends_with('\n') { "" } else { "\n" };
    // Its line breaks become the ones of this file at the end.
    (format!("{head}{gap}{o}{}", &old[b.max(a)..]).replace("\r\n", "\n"), other_lines)
}

fn table(o: &mut String, t: &[Vec<Cell>], float: Option<crate::html::HtmlFloat>, there: &dyn Fn(&str) -> (Letters, Align), head: &str, lines: &str, (rtl, page_rtl): (bool, bool), cells: Option<&str>) {
    let known = [there("td"), there("th")];
    let dir = if rtl == page_rtl { "" } else if rtl { " dir=\"rtl\"" } else { " dir=\"ltr\"" };
    let usual = Letters::usual(&Kind::Normal, false);
    match float {
        // The two that it says, in one.
        Some(f) => o.push_str(&match lines.split_once(" style=\"") {
            Some((a, b)) => format!("<table{dir}{a} style=\"{};{b}>\n", f.css()),
            None => format!("<table{dir}{lines} style=\"{}\">\n", f.css()),
        }),
        None => o.push_str(&format!("<table{dir}{lines}>\n")),
    }
    o.push_str(head);
    for r in t {
        o.push_str("<tr>");
        for c in r.iter().filter(|c| c.rows > 0) {
            let tag = if c.header { "th" } else { "td" };
            let mut a = String::new();
            for (n, v) in [("colspan", c.cols), ("rowspan", c.rows)] {
                if v > 1 {
                    a.push_str(&format!(" {n}=\"{v}\""));
                }
            }
            let (letters, align) = &known[c.header as usize];
            o.push_str(&format!("<{tag}{a}{}>{}</{tag}>", styled(c.align, (c.rtl, rtl), *align, c.fill, cells), inline(&c.runs, letters, &usual)));
        }
        o.push_str("</tr>\n");
    }
    o.push_str("</table>\n");
}
