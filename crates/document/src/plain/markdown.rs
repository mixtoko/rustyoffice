//! Markdown: CommonMark with the tables, strikethrough and bare links of GitHub.
//!
//! Images, footnotes, formulas, HTML and the front matter stay as source text.
use super::{is_safe_link, push, Cell, Item, Kind, Lost, Node, Para, Run, MAX_LEVEL};
use crate::html::entity;
use crate::Align;
use std::collections::HashMap;

/// Deeper formats inside formats are left as text.
const MAX_DEPTH: usize = 20;
/// Tags of HTML that start a block (the rest are inside the text).
const BLOCK_TAGS: &[&str] = &[
    "address", "article", "aside", "audio", "base", "blockquote", "body", "caption", "center", "col", "colgroup", "dd", "details", "dialog", "div", "dl", "dt", "fieldset", "figcaption", "figure", "footer", "form",
    "frame", "h1", "h2", "h3", "h4", "h5", "h6", "head", "header", "hr", "html", "iframe", "legend", "li", "link", "main", "menu", "meta", "nav", "noscript", "ol", "p", "pre", "picture", "script", "section", "source",
    "style", "summary", "svg", "table", "tbody", "td", "template", "textarea", "tfoot", "th", "thead", "title", "tr", "track", "ul", "video",
];

type Definitions = HashMap<String, String>;

pub(super) fn read(s: &str) -> Vec<Node> {
    let lines: Vec<String> = super::lines(s).map(expand_tabs).collect();
    let mut out = vec![];
    let mut from = 0;
    // Front matter.
    if lines.first().is_some_and(|l| l.trim_end() == "---") {
        if let Some(end) = lines[1..].iter().take(2000).position(|l| matches!(l.trim_end(), "---" | "...")) {
            from = end + 2;
            lines[..from].iter().for_each(|l| out.push(raw(l)));
        }
    }
    let mut definitions = Definitions::new();
    for l in &lines[from..] {
        if let Some((k, d)) = definition(l) {
            definitions.entry(k).or_insert(d);
        }
    }
    let refs: Vec<&str> = lines[from..].iter().map(String::as_str).collect();
    let mut r = Reader { definitions, lists: 0, out };
    r.blocks(&refs, 0, 0);
    r.out
}

/// Tabs at the start count up to the next multiple of four.
fn expand_tabs(l: &str) -> String {
    let i = l.find(|c: char| c != ' ' && c != '\t').unwrap_or(l.len());
    if !l[..i].contains('\t') {
        return l.into();
    }
    let mut o = String::new();
    for c in l[..i].chars() {
        let n = if c == '\t' { 4 - o.len() % 4 } else { 1 };
        o.extend(std::iter::repeat_n(' ', n));
    }
    o + &l[i..]
}
fn raw(l: &str) -> Node {
    let mut runs = vec![];
    push(&mut runs, Run { text: l.into(), ..Default::default() });
    Node::Para(Para { kind: Kind::Raw, runs, ..Default::default() })
}
fn indent(l: &str) -> usize {
    l.len() - l.trim_start_matches(' ').len()
}
fn blank(l: &str) -> bool {
    l.trim().is_empty()
}
/// `[label]: address "title"`.
fn definition(l: &str) -> Option<(String, String)> {
    if indent(l) > 3 {
        return None;
    }
    let (label, rest) = l.trim().strip_prefix('[')?.split_once("]:")?;
    if label.is_empty() || label.starts_with('^') || label.contains(['[', ']']) {
        return None;
    }
    let d = rest.split_whitespace().next()?;
    Some((key(label), d.trim_start_matches('<').trim_end_matches('>').to_string()))
}
fn key(label: &str) -> String {
    label.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}
/// Fence of code: its character, its length and the language.
fn fence(l: &str) -> Option<(char, usize, &str)> {
    if indent(l) > 3 {
        return None;
    }
    let t = l.trim_start();
    let c = t.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let n = t.len() - t.trim_start_matches(c).len();
    let info = t[n..].trim();
    (n >= 3 && !(c == '`' && info.contains('`'))).then_some((c, n, info))
}
fn heading(l: &str) -> Option<(u8, &str)> {
    if indent(l) > 3 {
        return None;
    }
    let t = l.trim();
    let n = t.len() - t.trim_start_matches('#').len();
    let rest = &t[n..];
    if !(1..=6).contains(&n) || !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
        return None;
    }
    let rest = rest.trim();
    // Closing marks only if a space goes before them.
    let cut = rest.trim_end_matches('#');
    let rest = if cut.is_empty() || cut.ends_with([' ', '\t']) { cut.trim_end() } else { rest };
    Some((n as u8, rest))
}
fn rule(l: &str) -> bool {
    let t = l.trim();
    let Some(c) = t.chars().next().filter(|c| matches!(c, '-' | '*' | '_')) else { return false };
    indent(l) <= 3 && t.chars().filter(|x| *x == c).count() >= 3 && t.chars().all(|x| x == c || x == ' ' || x == '\t')
}
/// Item of a list: its marker, its number and where its text starts.
fn marker(l: &str) -> Option<(char, u32, usize)> {
    let i = indent(l);
    if i > 3 {
        return None;
    }
    let t = &l[i..];
    let (c, n, w) = match t.chars().next()? {
        c @ ('-' | '+' | '*') => (c, 0, 1),
        d if d.is_ascii_digit() => {
            let k = t.bytes().take_while(u8::is_ascii_digit).count();
            let c = t[k..].chars().next().filter(|c| matches!(c, '.' | ')'))?;
            (c, t[..k].parse().ok().filter(|_| k <= 9)?, k + 1)
        }
        _ => return None,
    };
    let rest = &t[w..];
    if rest.is_empty() {
        return Some((c, n, i + w + 1));
    }
    let gap = indent(rest);
    // Five spaces or more: one, and then indented code.
    (gap > 0).then_some((c, n, i + w + if gap > 4 || gap == rest.len() { 1 } else { gap }))
}
/// Name of the tag that starts at `<`.
fn tag_name(t: &str) -> String {
    t.trim_start_matches(['<', '/']).chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase()
}
/// How a block of HTML that starts in this line ends: with a text or with an empty line.
fn html_block(l: &str) -> Option<Option<&'static str>> {
    let t = l.trim();
    if indent(l) > 3 || !t.starts_with('<') {
        return None;
    }
    if t.starts_with("<!--") {
        return Some(Some("-->"));
    }
    if t.starts_with("<!") || t.starts_with("<?") {
        return Some(Some(">"));
    }
    let n = tag_name(t);
    match n.as_str() {
        "script" if !t.starts_with("</") => return Some(Some("</script>")),
        "style" if !t.starts_with("</") => return Some(Some("</style>")),
        "pre" if !t.starts_with("</") => return Some(Some("</pre>")),
        "textarea" if !t.starts_with("</") => return Some(Some("</textarea>")),
        _ => {}
    }
    if BLOCK_TAGS.contains(&n.as_str()) {
        return Some(None);
    }
    // Any other tag, if it is alone in its line.
    (!n.is_empty() && t.find('>') == Some(t.len() - 1) && tag(t).is_some()).then_some(None)
}
/// Cells of a row of a table.
fn row(l: &str) -> Vec<String> {
    let t = l.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = if t.ends_with('|') && !t.ends_with("\\|") { &t[..t.len() - 1] } else { t };
    let mut v = vec![String::new()];
    let mut escaped = false;
    for c in t.chars() {
        match c {
            '|' if !escaped => v.push(String::new()),
            '|' => {
                // `\|` is a bar, also inside code.
                let u = v.last_mut().unwrap();
                u.pop();
                u.push('|');
            }
            c => v.last_mut().unwrap().push(c),
        }
        escaped = c == '\\' && !escaped;
    }
    v.into_iter().map(|c| c.trim().to_string()).collect()
}
fn delimiters(l: &str) -> Option<Vec<Align>> {
    if !l.contains('-') || !l.contains(['|', ':']) || indent(l) > 3 {
        return None;
    }
    row(l)
        .iter()
        .map(|c| {
            let inner = c.trim_start_matches(':').trim_end_matches(':');
            if inner.is_empty() || !inner.bytes().all(|b| b == b'-') || c.len() - inner.len() > 2 {
                return None;
            }
            Some(match (c.starts_with(':'), c.ends_with(':')) {
                (true, true) => Align::Center,
                (false, true) => Align::Right,
                _ => Align::Left,
            })
        })
        .collect()
}
/// This line cuts the paragraph before it.
fn interrupts(l: &str) -> bool {
    fence(l).is_some() || heading(l).is_some() || rule(l) || indent(l) <= 3 && l.trim_start().starts_with('>') || marker(l).is_some_and(|m| m.1 <= 1 && !blank(l.get(m.2..).unwrap_or(""))) || html_block(l).is_some_and(|_| BLOCK_TAGS.contains(&tag_name(l.trim()).as_str()) || l.trim().starts_with("<!--"))
}

struct Reader {
    definitions: Definitions,
    lists: u32,
    out: Vec<Node>,
}
impl Reader {
    fn para(&mut self, quote: u8, kind: Kind, runs: Vec<Run>) {
        self.out.push(Node::Para(Para { kind, quote, runs, ..Default::default() }));
    }
    fn code(&mut self, quote: u8, lang: &str, lines: impl Iterator<Item = String>) {
        // Two blocks in a row would look like one.
        if matches!(self.out.last(), Some(Node::Para(Para { kind: Kind::Code(l), .. })) if l == lang) {
            self.para(quote, Kind::Normal, vec![]);
        }
        for l in lines {
            let mut runs = vec![];
            push(&mut runs, Run { text: l, ..Default::default() });
            self.para(quote, Kind::Code(lang.into()), runs);
        }
    }
    fn raw_block(&mut self, quote: u8, lines: &[&str]) {
        if matches!(self.out.last(), Some(Node::Para(Para { kind: Kind::Raw, .. }))) {
            self.para(quote, Kind::Raw, vec![]);
        }
        for l in lines {
            if let Node::Para(p) = raw(l) {
                self.out.push(Node::Para(Para { quote, ..p }));
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    fn blocks(&mut self, v: &[&str], quote: u8, depth: u8) {
        let mut i = 0;
        while i < v.len() {
            let l = v[i];
            if blank(l) {
                i += 1;
                continue;
            }
            if indent(l) >= 4 {
                let mut end = i;
                let mut k = i;
                while k < v.len() && (blank(v[k]) || indent(v[k]) >= 4) {
                    if !blank(v[k]) {
                        end = k + 1;
                    }
                    k += 1;
                }
                self.code(quote, "", v[i..end].iter().map(|l| l.get(4..).unwrap_or("").to_string()));
                i = end;
                continue;
            }
            if let Some((c, n, info)) = fence(l) {
                let margin = indent(l);
                let end = v[i + 1..].iter().position(|l| fence(l).is_some_and(|f| f.0 == c && f.1 >= n && f.2.is_empty())).map_or(v.len(), |k| i + 1 + k);
                let lang = info.split_whitespace().next().unwrap_or("");
                if lang == info && lang.len() <= 40 && lang.chars().all(|c| c.is_alphanumeric() || "+#.-_".contains(c)) {
                    let empty = end == i + 1;
                    self.code(quote, lang, v[i + 1..end].iter().map(|l| l[indent(l).min(margin)..].to_string()).chain(empty.then(String::new)));
                } else {
                    // What follows the language has no other place.
                    self.raw_block(quote, &v[i..(end + 1).min(v.len())]);
                }
                i = end + 1;
                continue;
            }
            if let Some((n, t)) = heading(l) {
                let runs = self.inline(t, 0);
                self.para(quote, Kind::Heading(n), runs);
                i += 1;
                continue;
            }
            if rule(l) {
                self.para(quote, Kind::Rule(String::new()), vec![]);
                i += 1;
                continue;
            }
            if l.trim_start().starts_with('>') {
                let mut inner = vec![];
                while i < v.len() {
                    let t = v[i].trim_start();
                    match t.strip_prefix('>').filter(|_| indent(v[i]) <= 3) {
                        Some(t) => inner.push(t.strip_prefix(' ').unwrap_or(t)),
                        // The paragraph goes on without its mark.
                        None if !blank(v[i]) && !interrupts(v[i]) && inner.last().is_some_and(|l| !blank(l) && !interrupts(l)) => inner.push(v[i]),
                        None => break,
                    }
                    i += 1;
                }
                if quote < MAX_LEVEL {
                    self.blocks(&inner, quote + 1, depth);
                } else {
                    self.raw_block(quote, &inner);
                }
                continue;
            }
            if marker(l).is_some() && depth <= MAX_LEVEL {
                i = self.list(v, i, quote, depth);
                continue;
            }
            if let Some(end) = html_block(l) {
                let k = match end {
                    Some(e) => v[i..].iter().position(|l| l.to_ascii_lowercase().contains(e)).map_or(v.len(), |k| i + k + 1),
                    None => v[i..].iter().position(|l| blank(l)).map_or(v.len(), |k| i + k),
                };
                self.raw_block(quote, &v[i..k]);
                i = k;
                continue;
            }
            if l.trim() == "$$" {
                if let Some(k) = v[i + 1..].iter().position(|l| l.trim_end().ends_with("$$")) {
                    self.raw_block(quote, &v[i..i + k + 2]);
                    i += k + 2;
                    continue;
                }
            }
            if definition(l).is_some() || l.starts_with("[^") && l.contains("]:") {
                let mut k = i + 1;
                while k < v.len() && (indent(v[k]) >= 2 && !blank(v[k])) {
                    k += 1;
                }
                // Followed ones are one block. After an empty line they are not: HTML goes on until there is one,
                // and it would take them in.
                if i > 0 && blank(v[i - 1]) && matches!(self.out.last(), Some(Node::Para(Para { kind: Kind::Raw, .. }))) {
                    self.para(quote, Kind::Raw, vec![]);
                }
                for l in &v[i..k] {
                    if let Node::Para(p) = raw(l) {
                        self.out.push(Node::Para(Para { quote, ..p }));
                    }
                }
                i = k;
                continue;
            }
            if l.contains('|') {
                let head = row(l);
                if let Some(a) = v.get(i + 1).and_then(|d| delimiters(d)).filter(|a| a.len() == head.len()) {
                    let mut rows = vec![self.table_row(&head, &a, true)];
                    i += 2;
                    while i < v.len() && !blank(v[i]) && !interrupts(v[i]) {
                        let c = row(v[i]);
                        rows.push(self.table_row(&c, &a, false));
                        i += 1;
                    }
                    self.out.push(Node::Table(rows, quote, None, Default::default()));
                    continue;
                }
            }
            // A paragraph, or the title of a `===` line.
            let begin = i;
            let mut title = None;
            i += 1;
            while i < v.len() && !blank(v[i]) {
                let t = v[i].trim();
                if indent(v[i]) <= 3 && (t.bytes().all(|b| b == b'=') || t.bytes().all(|b| b == b'-')) {
                    title = Some(if t.starts_with('=') { 1 } else { 2 });
                    break;
                }
                if interrupts(v[i]) {
                    break;
                }
                i += 1;
            }
            let text: Vec<&str> = v[begin..i].iter().map(|l| l.trim_start()).collect();
            let runs = self.inline(text.join("\n").trim_end(), 0);
            self.para(quote, title.map_or(Kind::Normal, Kind::Heading), runs);
            i += title.is_some() as usize;
        }
    }

    /// Reads a list from line `i`; returns the first one that is not in it.
    fn list(&mut self, v: &[&str], mut i: usize, quote: u8, depth: u8) -> usize {
        let Some((kind, first, _)) = marker(v[i]) else { return i + 1 };
        self.lists += 1;
        let id = self.lists;
        let ordered = matches!(kind, '.' | ')');
        let mut number = first;
        while let Some((_, _, from)) = v.get(i).filter(|l| !rule(l)).and_then(|l| marker(l)).filter(|m| m.0 == kind) {
            let mut inner = vec![v[i].get(from..).unwrap_or("")];
            i += 1;
            while i < v.len() {
                let l = v[i];
                if blank(l) {
                    // An empty line is of the item if something of it follows.
                    let next = v[i..].iter().position(|l| !blank(l)).map(|k| i + k);
                    match next {
                        Some(k) if indent(v[k]) >= from => {
                            inner.extend(std::iter::repeat_n("", k - i));
                            i = k;
                            continue;
                        }
                        _ => break,
                    }
                }
                if indent(l) >= from {
                    inner.push(&l[from..]);
                } else if !interrupts(l) && marker(l).is_none() && inner.last().is_some_and(|l| !blank(l)) {
                    inner.push(l);
                } else {
                    break;
                }
                i += 1;
            }
            let at = self.out.len();
            let item = Item { list: id, ordered, level: depth.min(MAX_LEVEL), number };
            // The box of a task.
            let task = ["[ ] ", "[x] ", "[X] "].into_iter().find(|t| inner[0].starts_with(t));
            if let Some(t) = task {
                inner[0] = &inner[0][t.len()..];
            }
            self.blocks(&inner, quote, depth + 1);
            let takes = matches!(self.out.get(at), Some(Node::Para(Para { kind: Kind::Normal | Kind::Heading(_), item: None, inside: 0, quote: q, .. })) if *q == quote);
            if !takes {
                self.out.insert(at, Node::Para(Para { quote, ..Default::default() }));
            }
            if let Some(Node::Para(p)) = self.out.get_mut(at) {
                p.item = Some(item);
                if let Some(t) = task {
                    p.runs.insert(0, Run { text: t.into(), raw: true, ..Default::default() });
                }
            }
            for n in &mut self.out[at + 1..] {
                if let Node::Para(p) = n {
                    if p.item.is_none() && p.inside == 0 {
                        p.inside = depth + 1;
                    }
                }
            }
            number = number.saturating_add(1);
            // Empty lines between items.
            if let Some(k) = v[i..].iter().position(|l| !blank(l)).map(|k| i + k) {
                if marker(v[k]).is_some_and(|m| m.0 == kind) {
                    i = k;
                }
            }
        }
        i
    }

    fn table_row(&self, cells: &[String], a: &[Align], header: bool) -> Vec<Cell> {
        a.iter().enumerate().map(|(i, a)| Cell { runs: cells.get(i).map(|c| self.inline(c, 0)).unwrap_or_default(), header, align: *a, rtl: false, cols: 1, rows: 1, fill: None }).collect()
    }

    // ---------- Inside a paragraph ----------

    #[allow(clippy::too_many_lines)]
    fn inline(&self, s: &str, depth: usize) -> Vec<Run> {
        let b = s.as_bytes();
        let brackets = brackets(s);
        let mut v: Vec<Token> = vec![];
        let mut text = String::new();
        // Lengths of backtick runs that nothing closes, and tags that nothing closes.
        let mut unclosed: Vec<usize> = vec![];
        let mut open_tags: Vec<String> = vec![];
        let mut i = 0;
        fn flush(text: &mut String, v: &mut Vec<Token>) {
            if !text.is_empty() {
                v.push(Token::Run(Run { text: std::mem::take(text), ..Default::default() }));
            }
        }
        while i < b.len() {
            let c = b[i];
            match c {
                b'\\' => match s[i + 1..].chars().next() {
                    Some('\n') => {
                        text.push('\n');
                        i += 2;
                    }
                    Some(p) if p.is_ascii_punctuation() => {
                        text.push(p);
                        i += 2;
                    }
                    _ => {
                        text.push('\\');
                        i += 1;
                    }
                },
                b'\n' => {
                    let hard = text.ends_with("  ");
                    text.truncate(text.trim_end_matches(' ').len());
                    text.push(if hard { '\n' } else { ' ' });
                    i += 1;
                }
                b'`' => {
                    let n = b[i..].iter().take_while(|x| **x == b'`').count();
                    let end = (!unclosed.contains(&n)).then(|| closing_ticks(b, i + n, n)).flatten();
                    match end {
                        Some(e) => {
                            flush(&mut text, &mut v);
                            let t = s[i + n..e].replace('\n', " ");
                            let t = if t.len() > 1 && t.starts_with(' ') && t.ends_with(' ') && !t.trim().is_empty() { t[1..t.len() - 1].to_string() } else { t };
                            v.push(Token::Run(Run { text: t, code: true, ..Default::default() }));
                            i = e + n;
                        }
                        None => {
                            unclosed.push(n);
                            text.push_str(&s[i..i + n]);
                            i += n;
                        }
                    }
                }
                b'<' => {
                    let Some(end) = tag(&s[i..]) else {
                        text.push('<');
                        i += 1;
                        continue;
                    };
                    let whole = &s[i..i + end];
                    let inner = &whole[1..end - 1];
                    let name = tag_name(whole);
                    let address = !inner.contains(char::is_whitespace) && (inner.contains("://") || inner.starts_with("mailto:") || inner.contains('@') && !inner.contains(['=', '/']));
                    if address {
                        let link = if inner.contains(':') { inner.to_string() } else { format!("mailto:{inner}") };
                        if is_safe_link(&link) {
                            flush(&mut text, &mut v);
                            v.push(Token::Run(Run { text: inner.into(), link: Some(link), ..Default::default() }));
                            i += end;
                            continue;
                        }
                    }
                    if name == "br" {
                        text.push('\n');
                        i += end;
                        if b.get(i) == Some(&b'\n') {
                            i += 1;
                        }
                        continue;
                    }
                    let format = FORMATS.iter().find(|f| f.0 == name && inner == name);
                    if let Some(f) = format.filter(|_| depth < MAX_DEPTH && !open_tags.contains(&name)) {
                        let closing = format!("</{name}>");
                        match s[i + end..].find(&closing) {
                            Some(k) => {
                                flush(&mut text, &mut v);
                                for mut r in self.inline(&s[i + end..i + end + k], depth + 1) {
                                    f.1(&mut r);
                                    v.push(Token::Run(r));
                                }
                                i += end + k + closing.len();
                                continue;
                            }
                            None => open_tags.push(name),
                        }
                    }
                    flush(&mut text, &mut v);
                    v.push(raw_token(whole));
                    i += end;
                }
                b'!' if b.get(i + 1) == Some(&b'[') => {
                    let end = brackets.get(&(i + 1)).and_then(|c| match self.target(s, *c) {
                        Some((_, _, e)) => Some(e),
                        None => self.definitions.contains_key(&key(&s[i + 2..*c])).then_some(c + 1),
                    });
                    match end {
                        Some(e) => {
                            flush(&mut text, &mut v);
                            v.push(raw_token(&s[i..e]));
                            i = e;
                        }
                        None => {
                            text.push('!');
                            i += 1;
                        }
                    }
                }
                b'[' => {
                    let Some(&close) = brackets.get(&i) else {
                        text.push('[');
                        i += 1;
                        continue;
                    };
                    let label = &s[i + 1..close];
                    if label.starts_with('^') && label.len() > 1 && !label.contains(char::is_whitespace) {
                        flush(&mut text, &mut v);
                        v.push(raw_token(&s[i..=close]));
                        i = close + 1;
                        continue;
                    }
                    let found = self.target(s, close).or_else(|| self.definitions.get(&key(label)).map(|d| (d.clone(), false, close + 1)));
                    let Some((link, title, end)) = found.filter(|_| depth < MAX_DEPTH) else {
                        text.push('[');
                        i += 1;
                        continue;
                    };
                    flush(&mut text, &mut v);
                    if title || !is_safe_link(&link) || label.trim().is_empty() {
                        v.push(raw_token(&s[i..end]));
                    } else {
                        for mut r in self.inline(label, depth + 1) {
                            if !r.raw {
                                r.link = Some(link.clone());
                            }
                            v.push(Token::Run(r));
                        }
                    }
                    i = end;
                }
                b'*' | b'_' | b'~' => {
                    let n = b[i..].iter().take_while(|x| **x == c).count();
                    let before = s[..i].chars().next_back().unwrap_or(' ');
                    let after = s[i + n..].chars().next().unwrap_or(' ');
                    let (left, right) = flanking(before, after);
                    let (opens, closes) = if c == b'_' { (left && (!right || punctuation(before)), right && (!left || punctuation(after))) } else { (left, right) };
                    if c == b'~' && n != 2 {
                        text.push_str(&s[i..i + n]);
                    } else {
                        flush(&mut text, &mut v);
                        v.push(Token::Mark { c, n, left: n, opens, closes });
                    }
                    i += n;
                }
                b'&' => {
                    let e = s[i + 1..].find(';').filter(|f| (1..=10).contains(f)).and_then(|f| Some((entity(&s[i + 1..i + 1 + f])?, f)));
                    match e {
                        Some((c, f)) => {
                            text.push(c);
                            i += f + 2;
                        }
                        None => {
                            text.push('&');
                            i += 1;
                        }
                    }
                }
                b'$' => {
                    // A formula: no spaces inside its marks nor a digit after.
                    let two = b.get(i + 1) == Some(&b'$');
                    let w = 1 + two as usize;
                    let ok = b.get(i + w).is_some_and(|c| !c.is_ascii_whitespace());
                    let end = ok.then(|| s[i + w..].char_indices().take(1000).find(|(_, c)| matches!(c, '$' | '\n')).map(|x| i + w + x.0)).flatten();
                    match end.filter(|e| b[*e] == b'$' && !b[*e - 1].is_ascii_whitespace() && (!two || b.get(e + 1) == Some(&b'$')) && !b.get(e + w).is_some_and(u8::is_ascii_digit)) {
                        Some(e) => {
                            flush(&mut text, &mut v);
                            v.push(raw_token(&s[i..e + w]));
                            i = e + w;
                        }
                        None => {
                            text.push('$');
                            i += 1;
                        }
                    }
                }
                b'h' if (s[i..].starts_with("http://") || s[i..].starts_with("https://")) && !s[..i].ends_with(char::is_alphanumeric) => {
                    let rest = &s[i..];
                    let u = &rest[..rest.find(|c: char| c.is_whitespace() || matches!(c, '<' | '`' | '*' | '|')).unwrap_or(rest.len())];
                    let mut u = u.trim_end_matches(['.', ',', ':', ';', '!', '?', '"', '\'', '_', '~']);
                    while u.ends_with(')') && u.matches(')').count() > u.matches('(').count() {
                        u = &u[..u.len() - 1];
                    }
                    if u.ends_with("//") || depth > 0 && u.contains(']') || !is_safe_link(u) {
                        text.push('h');
                        i += 1;
                    } else {
                        flush(&mut text, &mut v);
                        v.push(Token::Run(Run { text: u.into(), link: Some(u.into()), ..Default::default() }));
                        i += u.len();
                    }
                }
                _ => {
                    let end = b[i + 1..].iter().position(|c| matches!(c, b'\\' | b'\n' | b'`' | b'<' | b'!' | b'[' | b'*' | b'_' | b'~' | b'&' | b'$' | b'h')).map_or(b.len(), |k| i + 1 + k);
                    text.push_str(&s[i..end]);
                    i = end;
                }
            }
        }
        flush(&mut text, &mut v);
        emphasis(v)
    }
    /// What follows the `]` at `close`: `(address "title")` or `[reference]`. Address, whether it
    /// has a title, and where it ends.
    fn target(&self, s: &str, close: usize) -> Option<(String, bool, usize)> {
        let b = s.as_bytes();
        match b.get(close + 1)? {
            b'(' => {
                let mut i = close + 2;
                let skip = |mut i: usize| {
                    while b.get(i).is_some_and(u8::is_ascii_whitespace) {
                        i += 1;
                    }
                    i
                };
                i = skip(i);
                let begin = i;
                let link = if b.get(i) == Some(&b'<') {
                    let e = s[i..].char_indices().take(4000).find(|x| matches!(x.1, '>' | '\n')).filter(|x| x.1 == '>')?.0 + i;
                    i = e + 1;
                    s[begin + 1..e].to_string()
                } else {
                    let mut depth = 0;
                    while let Some(c) = b.get(i).filter(|c| !c.is_ascii_whitespace()) {
                        match c {
                            b'\\' if b.get(i + 1).is_some_and(u8::is_ascii_punctuation) => i += 1,
                            b'(' => depth += 1,
                            b')' if depth == 0 => break,
                            b')' => depth -= 1,
                            _ => {}
                        }
                        i += 1;
                        if i - begin > 4000 {
                            return None;
                        }
                    }
                    unescape(&s[begin..i])
                };
                i = skip(i);
                let title = matches!(b.get(i), Some(b'"' | b'\'' | b'('));
                if title {
                    let q = if b[i] == b'(' { b')' } else { b[i] };
                    let e = b[i + 1..].iter().take(4000).position(|c| *c == q)?;
                    i = skip(i + e + 2);
                }
                (b.get(i) == Some(&b')')).then_some((link, title, i + 1))
            }
            b'[' => {
                let e = b[close + 2..].iter().take(1000).position(|c| *c == b']')? + close + 2;
                let label = &s[close + 2..e];
                if label.is_empty() {
                    // `[text][]`: its own text is the reference.
                    let open = (0..close).rev().take(1000).find(|i| b[*i] == b'[')?;
                    return Some((self.definitions.get(&key(&s[open + 1..close]))?.clone(), false, e + 1));
                }
                Some((self.definitions.get(&key(label))?.clone(), false, e + 1))
            }
            _ => None,
        }
    }
}

type Format = (&'static str, fn(&mut Run));
const FORMATS: &[Format] = &[
    ("b", |r| r.bold = true),
    ("strong", |r| r.bold = true),
    ("i", |r| r.italic = true),
    ("em", |r| r.italic = true),
    ("u", |r| r.underline = true),
    ("ins", |r| r.underline = true),
    ("s", |r| r.strike = true),
    ("del", |r| r.strike = true),
    ("sup", |r| r.position = 1),
    ("sub", |r| r.position = -1),
];

enum Token {
    Run(Run),
    Mark { c: u8, n: usize, left: usize, opens: bool, closes: bool },
}
fn raw_token(s: &str) -> Token {
    Token::Run(Run { text: s.into(), raw: true, ..Default::default() })
}
fn unescape(s: &str) -> String {
    let mut o = String::new();
    let mut c = s.chars().peekable();
    while let Some(x) = c.next() {
        match c.peek() {
            Some(p) if x == '\\' && p.is_ascii_punctuation() => o.extend(c.next()),
            _ => o.push(x),
        }
    }
    o
}
fn punctuation(c: char) -> bool {
    c.is_ascii_punctuation() || !c.is_alphanumeric() && !c.is_whitespace() && !c.is_control()
}
/// Whether marks between these two characters can open and close.
fn flanking(before: char, after: char) -> (bool, bool) {
    let (bs, asp) = (before.is_whitespace(), after.is_whitespace());
    let (bp, ap) = (punctuation(before), punctuation(after));
    (!asp && (!ap || bs || bp), !bs && (!bp || asp || ap))
}
/// Where the backticks that close `n` start.
fn closing_ticks(b: &[u8], mut i: usize, n: usize) -> Option<usize> {
    while i < b.len() {
        if b[i] == b'`' {
            let k = b[i..].iter().take_while(|x| **x == b'`').count();
            if k == n {
                return Some(i);
            }
            i += k;
        } else {
            i += 1;
        }
    }
    None
}
/// Length of the tag, comment or address between `<` and `>` at the start of the text.
fn tag(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    if s.starts_with("<!--") {
        return s.get(4..)?.find("-->").map(|k| k + 7);
    }
    if !b.get(1).is_some_and(|c| c.is_ascii_alphabetic() || *c == b'/' && b.get(2).is_some_and(u8::is_ascii_alphabetic)) {
        return None;
    }
    let mut quote = None;
    for (i, c) in s.char_indices().skip(1).take(4000) {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '<') => return None,
            (None, '>') => return Some(i + 1),
            _ => {}
        }
    }
    None
}
/// Pairs of brackets, without those escaped or inside code.
fn brackets(s: &str) -> HashMap<usize, usize> {
    let b = s.as_bytes();
    let (mut open, mut pairs) = (vec![], HashMap::new());
    let mut i = 0;
    let mut unclosed: Vec<usize> = vec![];
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1,
            b'`' => {
                let n = b[i..].iter().take_while(|x| **x == b'`').count();
                match (!unclosed.contains(&n)).then(|| closing_ticks(b, i + n, n)).flatten() {
                    Some(e) => i = e + n - 1,
                    None => {
                        unclosed.push(n);
                        i += n - 1;
                    }
                }
            }
            b'[' => open.push(i),
            b']' => {
                if let Some(o) = open.pop() {
                    pairs.insert(o, i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    pairs
}

/// Pairs the marks as CommonMark says and gives their format to what is between them.
fn emphasis(mut v: Vec<Token>) -> Vec<Run> {
    let marks: Vec<usize> = v.iter().enumerate().filter(|(_, t)| matches!(t, Token::Mark { .. })).map(|(i, _)| i).collect();
    // Format that starts or ends at each token: bold, italic, strike.
    let mut steps = vec![[0i32; 3]; v.len() + 1];
    let mut openers: Vec<usize> = vec![];
    // Below here there is no opener for this kind of closer.
    let mut bottom: HashMap<(u8, bool, usize), usize> = HashMap::new();
    for at in marks {
        loop {
            let Token::Mark { c, n, left, opens, closes } = v[at] else { break };
            if !closes || left == 0 {
                break;
            }
            let k = (c, opens, n % 3);
            let floor = bottom.get(&k).copied().unwrap_or(0);
            let found = openers.iter().enumerate().rev().take_while(|(_, i)| **i >= floor).find(|(_, i)| {
                let Token::Mark { c: oc, n: on, left: ol, closes: ocl, .. } = v[**i] else { return false };
                oc == c && ol > 0 && !((opens || ocl) && (n + on) % 3 == 0 && !(n % 3 == 0 && on % 3 == 0) && c != b'~')
            });
            let Some((pos, &from)) = found else {
                bottom.insert(k, at);
                break;
            };
            let Token::Mark { left: ol, .. } = &mut v[from] else { break };
            let take = if *ol >= 2 && left >= 2 { 2 } else { 1 };
            *ol -= take;
            let gone = *ol == 0;
            let slot = if c == b'~' { 2 } else if take == 2 { 0 } else { 1 };
            steps[from][slot] += 1;
            steps[at][slot] -= 1;
            openers.truncate(if gone { pos } else { pos + 1 });
            if let Token::Mark { left, .. } = &mut v[at] {
                *left -= take;
            }
        }
        if let Token::Mark { left, opens: true, .. } = v[at] {
            if left > 0 {
                openers.push(at);
            }
        }
    }
    let mut out = vec![];
    let mut now = [0i32; 3];
    for (i, t) in v.into_iter().enumerate() {
        // What closes here does not reach what is left of the mark, and what opens does not either.
        let opening = steps[i];
        match t {
            Token::Run(mut r) => {
                if !r.raw {
                    r.bold |= now[0] > 0;
                    r.italic |= now[1] > 0;
                    r.strike |= now[2] > 0;
                }
                push(&mut out, r);
            }
            Token::Mark { c, left, .. } => {
                for k in 0..3 {
                    now[k] += opening[k].min(0);
                }
                push(&mut out, Run { text: (c as char).to_string().repeat(left), bold: now[0] > 0, italic: now[1] > 0, strike: now[2] > 0, ..Default::default() });
                for k in 0..3 {
                    now[k] += opening[k].max(0);
                }
            }
        }
    }
    out
}

// ---------- Writing ----------

pub(super) fn write(v: &[Node], lost: &mut Lost) -> String {
    let mut o = String::new();
    // Where the text of the items of each level starts, and the marker of its last list.
    let mut starts = vec![0usize; MAX_LEVEL as usize + 2];
    let mut last: Vec<Option<(u32, bool)>> = vec![None; MAX_LEVEL as usize + 2];
    let mut before: Option<&Para> = None;
    let mut i = 0;
    while i < v.len() {
        let p = match &v[i] {
            Node::Para(p) => p,
            Node::Table(t, quote, ..) => {
                separate(&mut o, *quote, 0);
                table(&mut o, t, &"> ".repeat(*quote as usize), lost);
                before = None;
                last.fill(None);
                i += 1;
                continue;
            }
        };
        let quote = "> ".repeat(p.quote as usize);
        lost.format |= p.align != Align::Left;
        let inside = (p.inside as usize).min(starts.len() - 1);
        let margin = format!("{quote}{}", " ".repeat(starts[inside]));
        if p.item.is_none() && p.inside == 0 && !p.runs.is_empty() {
            last.fill(None);
        }
        match &p.kind {
            Kind::Code(_) | Kind::Raw => {
                let is_raw = p.kind == Kind::Raw;
                let mut lines: Vec<String> = vec![];
                while let Some(Node::Para(x)) = v.get(i).filter(|n| matches!(n, Node::Para(x) if x.kind == p.kind && x.quote == p.quote && x.inside == p.inside)) {
                    let t: String = x.runs.iter().map(|r| r.text.as_str()).collect();
                    lines.extend(t.split('\n').map(String::from));
                    i += 1;
                }
                separate(&mut o, p.quote, p.inside);
                let ticks = lines.iter().map(|l| l.split(|c| c != '`').map(str::len).max().unwrap_or(0)).max().unwrap_or(0).max(2) + 1;
                let fence = "`".repeat(ticks);
                if let Kind::Code(l) = &p.kind {
                    o.push_str(&format!("{margin}{fence}{l}\n"));
                }
                for l in &lines {
                    let whole = format!("{margin}{l}");
                    o.push_str(if is_raw && !l.is_empty() { &whole } else { whole.trim_end() });
                    o.push('\n');
                }
                if !is_raw {
                    o.push_str(&format!("{margin}{fence}\n"));
                }
                before = None;
                continue;
            }
            Kind::Rule(_) => {
                separate(&mut o, p.quote, p.inside);
                // At the start of the file `---` would be the front matter.
                let mark = if o.is_empty() { "***" } else { "---" };
                o.push_str(&format!("{margin}{mark}\n"));
            }
            kind => {
                i += 1;
                if p.runs.is_empty() && p.item.is_none() {
                    continue;
                }
                let title = if let Kind::Heading(n) = kind { format!("{} ", "#".repeat(*n as usize)) } else { String::new() };
                match p.item {
                    Some(it) => {
                        let l = (it.level as usize).min(MAX_LEVEL as usize);
                        // Items of the same list go together, and those of a list inside it too.
                        let same = last[l].map(|x| x.0 == it.list);
                        if same == Some(false) || same.is_none() && !before.is_some_and(|b| b.item.is_some() && b.quote == p.quote) {
                            separate(&mut o, p.quote, p.inside);
                        }
                        // Two lists in a row need different markers.
                        let other = match last[l] {
                            Some((id, other)) if id == it.list => other,
                            Some((_, other)) => !other,
                            None => false,
                        };
                        last[l] = Some((it.list, other));
                        last[l + 1..].fill(None);
                        let marker = match (it.ordered, other) {
                            (false, false) => "- ".to_string(),
                            (false, true) => "* ".to_string(),
                            (true, _) => format!("{}{} ", it.number, if other { ')' } else { '.' }),
                        };
                        o.push_str(&format!("{quote}{}{marker}", " ".repeat(starts[l])));
                        starts[l + 1] = starts[l] + marker.len();
                        let next = format!("{quote}{}", " ".repeat(starts[l + 1]));
                        o.push_str(&title);
                        paragraph(&mut o, &p.runs, &next, !title.is_empty(), lost);
                    }
                    None => {
                        separate(&mut o, p.quote, p.inside);
                        o.push_str(&margin);
                        o.push_str(&title);
                        paragraph(&mut o, &p.runs, &margin, !title.is_empty(), lost);
                    }
                }
                o.truncate(o.trim_end_matches(' ').len());
                o.push('\n');
                before = Some(p);
                continue;
            }
        }
        before = None;
        i += 1;
    }
    o
}
/// The empty line between two blocks: inside a quote it carries its mark.
fn separate(o: &mut String, quote: u8, _inside: u8) {
    if o.is_empty() {
        return;
    }
    let begin = o[..o.len() - 1].rfind('\n').map_or(0, |i| i + 1);
    let last = o[begin..].bytes().filter(|b| *b == b'>').count().min(o[begin..].len() - o[begin..].trim_start_matches(['>', ' ']).len());
    let n = last.min(quote as usize);
    o.push_str("> ".repeat(n).trim_end());
    o.push('\n');
}
fn paragraph(o: &mut String, runs: &[Run], margin: &str, one_line: bool, _lost: &mut Lost) {
    let mut t = String::new();
    spans(&mut t, runs, &mut vec![], ' ', &|r| escaped(r, false));
    let t = t.trim_matches([' ', '\n']);
    for (i, l) in t.split('\n').enumerate() {
        if i > 0 {
            o.push_str(if one_line { "<br>" } else { "  \n" });
            if !one_line {
                o.push_str(margin);
            }
        }
        // A tab or spaces at the start would be code; what looks like a block is not one.
        let l = l.trim_start();
        let first = runs.first().is_some_and(|r| r.raw || r.code) && i == 0;
        let digits = l.bytes().take_while(u8::is_ascii_digit).count();
        let rest = &l[digits..];
        if first || one_line {
            o.push_str(l);
        } else if digits > 0 && digits <= 9 && (rest.starts_with(['.', ')'])) && rest[1..].starts_with([' ', '\t']) | (rest.len() == 1) {
            o.push_str(&format!("{}\\{rest}", &l[..digits]));
        } else if l.starts_with(['#', '>', '=']) || l.starts_with(['-', '+']) && (l.len() == 1 || l[1..].starts_with([' ', '\t', '-'])) || l.starts_with("~~~") || l.starts_with("$$") {
            o.push('\\');
            o.push_str(l);
        } else {
            o.push_str(l);
        }
    }
}
/// Text with the characters that would mean something escaped.
fn escaped(r: &Run, cell: bool) -> String {
    let bar = |s: String| if cell { s.replace('|', "\\|").replace('\n', "<br>") } else { s };
    if r.raw {
        return bar(r.text.clone());
    }
    if r.code {
        let n = r.text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
        // The marks need a length that is not inside.
        let ticks = "`".repeat(if n == 0 { 1 } else { n + 1 });
        let pad = if r.text.starts_with(['`', ' ']) || r.text.ends_with(['`', ' ']) { " " } else { "" };
        return bar(format!("{ticks}{pad}{}{pad}{ticks}", r.text.replace('\n', " ")));
    }
    let mut o = String::with_capacity(r.text.len());
    let c: Vec<char> = r.text.chars().collect();
    let dollars = c.iter().filter(|c| **c == '$').count();
    for (i, x) in c.iter().enumerate() {
        let (a, b) = (i.checked_sub(1).map(|k| c[k]), c.get(i + 1).copied());
        let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        let special = match x {
            '\\' => b.is_none_or(|b| b.is_ascii_punctuation() || b == '\n'),
            '`' | '*' => true,
            '_' => !(word(a) && word(b)),
            '[' | ']' => true,
            '<' => b.is_none_or(|b| b.is_ascii_alphabetic() || matches!(b, '/' | '!' | '?')),
            '&' => c[i + 1..].iter().take(11).any(|c| *c == ';'),
            '~' => a == Some('~') || b == Some('~'),
            '$' => dollars > 1,
            '|' => cell,
            _ => false,
        };
        if special {
            o.push('\\');
        }
        match x {
            '\n' if cell => o.push_str("<br>"),
            '\u{a0}' => o.push_str("&nbsp;"),
            x => o.push(*x),
        }
    }
    o
}

#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Link,
    Bold,
    Italic,
    Strike,
    Underline,
    Super,
    Sub,
}
const MARKS: [Mark; 7] = [Mark::Link, Mark::Bold, Mark::Italic, Mark::Strike, Mark::Underline, Mark::Super, Mark::Sub];
fn has(r: &Run, m: Mark) -> bool {
    match m {
        Mark::Link => r.link.is_some(),
        Mark::Bold => r.bold,
        Mark::Italic => r.italic,
        Mark::Strike => r.strike,
        Mark::Underline => r.underline,
        Mark::Super => r.position > 0,
        Mark::Sub => r.position < 0,
    }
}
/// Writes runs with their formats one inside another. `after` is the character that follows.
fn spans(o: &mut String, runs: &[Run], active: &mut Vec<Mark>, after: char, text: &dyn Fn(&Run) -> String) {
    let mut i = 0;
    while i < runs.len() {
        // The format that reaches furthest goes outside.
        let reach = |m: Mark| runs[i..].iter().take_while(|r| !r.raw && has(r, m) && (m != Mark::Link || r.link == runs[i].link)).count();
        let best = MARKS.iter().filter(|m| !active.contains(m)).map(|m| (reach(*m), *m)).filter(|x| x.0 > 0).fold(None, |b: Option<(usize, Mark)>, x| if b.is_none_or(|b| x.0 > b.0) { Some(x) } else { b });
        let Some((n, m)) = best else {
            o.push_str(&text(&runs[i]));
            i += 1;
            continue;
        };
        let mut span = runs[i..i + n].to_vec();
        i += n;
        let next = runs.get(i).and_then(|r| r.text.chars().next()).unwrap_or(after);
        // Spaces at the ends stay out: with them inside the marks mean nothing.
        let (mut lead, mut trail) = (String::new(), String::new());
        if m != Mark::Link {
            while let Some(r) = span.first_mut() {
                let k = r.text.len() - r.text.trim_start().len();
                lead.push_str(&r.text[..k]);
                r.text.drain(..k);
                if !r.text.is_empty() {
                    break;
                }
                span.remove(0);
            }
            while let Some(r) = span.last_mut() {
                let k = r.text.trim_end().len();
                trail.insert_str(0, &r.text[k..]);
                r.text.truncate(k);
                if !r.text.is_empty() {
                    break;
                }
                span.pop();
            }
        }
        let plain = |s: &str| text(&Run { text: s.into(), ..Default::default() });
        o.push_str(&plain(&lead));
        if span.is_empty() {
            o.push_str(&plain(&trail));
            continue;
        }
        let first = span[0].text.chars().next().unwrap_or(' ');
        let end = span.last().and_then(|r| r.text.chars().next_back()).unwrap_or(' ');
        let prev = o.chars().next_back().unwrap_or(' ');
        let follow = trail.chars().next().unwrap_or(next);
        // A mark that is next to a code span or another format has a mark as its neighbour.
        let marked = |r: &Run| r.code || MARKS.iter().any(|x| *x != m && !active.contains(x) && has(r, *x));
        let first = if marked(&span[0]) { '*' } else { first };
        let end = if span.last().is_some_and(marked) { '*' } else { end };
        let works = flanking(prev, first).0 && flanking(end, follow).1;
        let (a, b): (String, String) = match m {
            Mark::Link => {
                let l = span[0].link.clone().unwrap_or_default();
                let whole: String = span.iter().map(|r| r.text.as_str()).collect();
                let bare = span.len() == 1 && !marked(&span[0]) && (whole == l && l.contains("://") || l.strip_prefix("mailto:") == Some(&whole));
                if bare {
                    o.push_str(&format!("<{whole}>"));
                    continue;
                }
                let l = if l.contains(['(', ')', '<', '>']) { format!("<{}>", l.replace('<', "%3C").replace('>', "%3E")) } else { l };
                ("[".into(), format!("]({l})"))
            }
            Mark::Bold if works => ("**".into(), "**".into()),
            Mark::Italic if works => ("*".into(), "*".into()),
            Mark::Strike if works => ("~~".into(), "~~".into()),
            Mark::Bold => ("<b>".into(), "</b>".into()),
            Mark::Italic => ("<i>".into(), "</i>".into()),
            Mark::Strike => ("<s>".into(), "</s>".into()),
            Mark::Underline => ("<u>".into(), "</u>".into()),
            Mark::Super => ("<sup>".into(), "</sup>".into()),
            Mark::Sub => ("<sub>".into(), "</sub>".into()),
        };
        o.push_str(&a);
        active.push(m);
        spans(o, &span, active, b.chars().next().unwrap_or(' '), text);
        active.pop();
        o.push_str(&b);
        o.push_str(&plain(&trail));
    }
}

fn table(o: &mut String, t: &[Vec<Cell>], margin: &str, lost: &mut Lost) {
    let cols = t.iter().map(|r| r.iter().map(|c| c.cols).sum::<usize>()).max().unwrap_or(1).max(1);
    let mut aligns = vec![Align::Left; cols];
    for (i, r) in t.iter().enumerate() {
        let mut k = 0;
        let mut line = String::from("|");
        for c in r {
            lost.merged |= c.cols > 1 || c.rows > 1;
            let mut x = String::new();
            spans(&mut x, &c.runs, &mut vec![], ' ', &|r| escaped(r, true));
            line.push_str(&format!(" {} |", x.trim()));
            line.push_str(&"  |".repeat(c.cols.saturating_sub(1)));
            if i < 2 && c.align != Align::Left {
                aligns[k.min(cols - 1)] = c.align;
            }
            k += c.cols;
        }
        line.push_str(&"  |".repeat(cols - k.min(cols)));
        o.push_str(&format!("{margin}{line}\n"));
        if i == 0 {
            // Those of the first two rows: the title of a column may be aligned in its own way.
            let below = t.get(1).map(|r| r.iter().map(|c| c.align).collect::<Vec<_>>());
            let marks: Vec<&str> = (0..cols)
                .map(|i| match below.as_ref().and_then(|b| b.get(i)).copied().unwrap_or(aligns[i]) {
                    Align::Center => ":---:",
                    Align::Right => "---:",
                    _ => "---",
                })
                .collect();
            o.push_str(&format!("{margin}| {} |\n", marks.join(" | ")));
        }
    }
}
