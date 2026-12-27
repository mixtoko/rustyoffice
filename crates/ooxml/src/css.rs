//! The simple rules of the `<style>` of a page: `td`, `.xl65`, `p.note`, `table.t td` and lists of them,
//! with their order and their priority. Excel and Word say there how their cells and paragraphs look, and so do
//! most web pages. It is untrusted data: what does not fit in the limits is left out, and what is
//! asked for each element is worked out once.
use crate::light_sort::LightSort;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// Rules that are read, names of one of them, and names of all of them together.
const RULES: usize = 10_000;
const NAMES: usize = 64;
const KEYS: usize = 20_000;
/// The longest name and the longest value that are kept, and what all the values take.
const NAME: usize = 60;
const VALUE: usize = 200;
const TOTAL: usize = 1 << 20;
/// Classes of one element that are looked at.
const CLASSES: usize = 8;
/// Elements that a rule may ask to be around its own, all of them together, and the rules that ask for some of a tag.
const AROUND: usize = Around::BITS as usize;
const DEEP: usize = 200;
/// Names in `div.a table.t tr td`.
const PARTS: usize = 6;
/// What is copied from the rules to the elements of a page, in bytes: past that, they say nothing.
const WORK: usize = 256 << 20;

/// What is understood of an element. Those not here are not kept.
const KNOWN: [&str; 16] =
    [NUMBER_FORMAT, "color", "background-color", "font-weight", "font-style", "font-size", "font-family", "text-align", "text-decoration", "vertical-align", "caption-side", "width", "border-top", "border-right", "border-bottom", "border-left"];
/// The number format of a cell of Excel: `mso-number-format:"\@"`.
const NUMBER_FORMAT: &str = "mso-number-format";
/// The sides, in the order of CSS.
pub const SIDES: [&str; 4] = ["border-top", "border-right", "border-bottom", "border-left"];

/// What is said of an element: each property once, its value without `!important`, in lower case but
/// for the names of the fonts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said(Vec<(&'static str, String)>);
impl Said {
    /// What a `style` says.
    pub fn of(style: &str) -> Said {
        let mut o = Said::default();
        o.add_own(style);
        o
    }
    fn add_own(&mut self, style: &str) {
        let mut strong = vec![];
        declarations(style, &mut |k, v, important| if important { strong.push((k, v)) } else { self.set(k, v) });
        strong.into_iter().for_each(|(k, v)| self.set(k, v));
    }
    fn set(&mut self, k: &'static str, v: String) {
        match self.0.iter_mut().find(|x| x.0 == k) {
            Some(x) => x.1 = v,
            None => self.0.push((k, v)),
        }
    }
    pub fn get(&self, k: &str) -> Option<&str> {
        self.0.iter().find(|x| x.0 == k).map(|x| x.1.as_str())
    }
    pub fn iter(&self) -> impl Iterator<Item = (&'static str, &str)> {
        self.0.iter().map(|x| (x.0, x.1.as_str()))
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn bold(&self) -> Option<bool> {
        self.get("font-weight").map(is_bold)
    }
    pub fn italic(&self) -> Option<bool> {
        self.get("font-style").map(is_italic)
    }
    /// Whether what a cell of Excel has is a text, though it looks like a number.
    pub fn is_text(&self) -> bool {
        self.get(NUMBER_FORMAT).is_some_and(|v| v.chars().filter(|c| !matches!(c, '"' | '\'' | '\\' | ' ')).eq(['@']))
    }
    /// The four sides, if it says something of any of them.
    pub fn borders(&self) -> Option<[Option<Edge>; 4]> {
        SIDES.iter().any(|k| self.get(k).is_some()).then(|| SIDES.map(|k| self.get(k).and_then(edge)))
    }
}
pub fn is_bold(v: &str) -> bool {
    v.starts_with("bold") || v.parse::<u32>().is_ok_and(|n| n >= 600)
}
pub fn is_italic(v: &str) -> bool {
    v.starts_with("italic") || v.starts_with("oblique")
}

/// What a name gives, with the place where each thing was said.
type Rule = Vec<(&'static str, String, u32, bool)>;
/// Which of the elements that some rule asks for are around another: see [`Css::inside`].
pub type Around = u128;
/// What is said of a tag when some elements are around it: which, how much it weighs, and what.
type Deep = (Around, u8, Rule);
struct Found {
    usual: Said,
    /// What is said with `!important`: it goes over the `style` of the element.
    strong: Said,
    size: usize,
}
#[derive(Default)]
pub struct Css {
    rules: HashMap<String, Rule>,
    /// Those of a tag inside of others, and all that they ask for.
    deep: HashMap<String, (Around, Vec<Deep>)>,
    /// The place in `Around` of each element that they ask for, by its name.
    around: HashMap<String, u32>,
    order: u32,
    total: usize,
    found: RefCell<HashMap<String, Rc<Found>>>,
    work: Cell<usize>,
}
impl Css {
    /// The rules of all the `<style>` of a page.
    pub fn of(html: &str) -> Css {
        let mut o = Css { work: Cell::new(WORK), ..Default::default() };
        let mut rest = html;
        while let Some(i) = find(rest, "<style") {
            rest = &rest[i + 6..];
            let Some(k) = rest.find('>') else { break };
            let body = &rest[k + 1..];
            let end = find(body, "</style").unwrap_or(body.len());
            o.read(&body[..end]);
            rest = &body[end..];
        }
        o
    }
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty() && self.deep.is_empty()
    }
    fn read(&mut self, css: &str) {
        let clean = without_comments(css);
        let mut r = clean.trim_start();
        while !r.is_empty() && (self.order as usize) < RULES {
            let Some(a) = r.find(['{', ';', '}']).filter(|a| r.as_bytes()[*a] == b'{' || r.starts_with('@')) else {
                // Something without a block: what comes after its end is read.
                r = r.find([';', '}']).map_or("", |k| &r[k + 1..]).trim_start();
                continue;
            };
            if r.as_bytes()[a] != b'{' {
                r = r[a + 1..].trim_start();
                continue;
            }
            let b = block_end(r, a + 1, r.starts_with('@'));
            if !r.starts_with('@') {
                self.rule(&r[..a], &r[a + 1..b]);
            }
            r = r.get(b + 1..).unwrap_or("").trim_start();
        }
    }
    fn rule(&mut self, names: &str, says: &str) {
        self.order += 1;
        let mut said = vec![];
        declarations(says, &mut |k, v, important| said.push((k, v, important)));
        if said.is_empty() {
            return;
        }
        let mut seen: Vec<String> = vec![];
        for name in names.split(',') {
            if seen.len() >= NAMES {
                break;
            }
            let Some(name) = key(name) else {
                if let Some((out, last)) = deep(name) {
                    let name = format!("{} {last}", out.join(" "));
                    if !seen.contains(&name) {
                        seen.push(name);
                        self.deep_rule(&out, last, &said);
                    }
                }
                continue;
            };
            // `.a,.a` is one rule, and not two.
            if seen.contains(&name) {
                continue;
            }
            seen.push(name.clone());
            if self.rules.len() >= KEYS && !self.rules.contains_key(&name) {
                continue;
            }
            put(self.rules.entry(name).or_default(), &said, self.order, &mut self.total);
        }
    }
    /// One that is only for the elements with others around.
    fn deep_rule(&mut self, out: &[String], last: String, said: &[(&'static str, String, bool)]) {
        let mut asks = 0;
        for name in out {
            let next = self.around.len();
            let bit = match self.around.get(name) {
                Some(b) => *b,
                None if next < AROUND => {
                    self.around.insert(name.clone(), next as u32);
                    next as u32
                }
                None => return,
            };
            asks |= 1 << bit;
        }
        if self.deep.len() >= DEEP && !self.deep.contains_key(&last) {
            return;
        }
        // Each class counts more than all the tags.
        let weight = out.iter().map(|n| 16 * n.contains('.') as u8 + !n.starts_with('.') as u8).sum::<u8>() + 1;
        let (all, v) = self.deep.entry(last).or_default();
        let k = match v.iter().position(|d| (d.0, d.1) == (asks, weight)) {
            Some(k) => k,
            None if v.len() < DEEP => {
                v.push((asks, weight, vec![]));
                v.len() - 1
            }
            None => return,
        };
        *all |= asks;
        put(&mut v[k].2, said, self.order, &mut self.total);
    }
    /// What is around the elements inside of one, given what is around it.
    pub fn inside(&self, around: Around, tag: &str, class: &str) -> Around {
        if self.around.is_empty() {
            return around;
        }
        let bit = |name: &str| self.around.get(name).map_or(0, |b| 1 << b);
        let class = class[..class.floor_char_boundary(512)].to_lowercase();
        class.split_whitespace().take(CLASSES).fold(around | bit(tag), |o, c| o | bit(&format!(".{c}")) | bit(&format!("{tag}.{c}")))
    }
    fn found(&self, around: Around, tag: &str, class: &str) -> Rc<Found> {
        let class = &class[..class.floor_char_boundary(512)];
        let deep = self.deep.get(tag);
        // Only what is asked for this tag tells one from another.
        let around = deep.map_or(0, |d| d.0 & around);
        let name = if around == 0 { format!("{tag}.{class}") } else { format!("{tag}.{class}\n{around:x}") };
        if let Some(f) = self.found.borrow().get(&name) {
            return f.clone();
        }
        if self.work.get() == 0 {
            return Rc::new(Found { usual: Said::default(), strong: Said::default(), size: 1 });
        }
        // How much each one weighs, and its place.
        let mut all: Vec<(u8, u32, bool, &'static str, &str)> = vec![];
        let mut add = |k: &str, weight: u8| all.extend(self.rules.get(k).into_iter().flatten().map(|x| (weight, x.2, x.3, x.0, x.1.as_str())));
        add(tag, 1);
        let low = class.to_lowercase();
        let mut before: Vec<&str> = vec![];
        for c in low.split_whitespace().take(CLASSES) {
            if !before.contains(&c) {
                add(&format!(".{c}"), 16);
                add(&format!("{tag}.{c}"), 17);
                before.push(c);
            }
        }
        for (_, weight, rule) in deep.into_iter().flat_map(|d| &d.1).filter(|d| d.0 & around == d.0) {
            all.extend(rule.iter().map(|x| (*weight, x.2, x.3, x.0, x.1.as_str())));
        }
        // A page may have another name for each element: working it out counts too.
        self.work.set(self.work.get().saturating_sub(all.len() * 40));
        // There are few, and in order those that say the same.
        all.light_sort_by_key(|x| (x.0, x.1));
        let mut f = Found { usual: Said::default(), strong: Said::default(), size: 0 };
        for (_, _, important, k, v) in all {
            (if important { &mut f.strong } else { &mut f.usual }).set(k, v.to_string());
        }
        f.size = f.usual.0.iter().chain(&f.strong.0).map(|x| x.1.len() + 40).sum();
        let f = Rc::new(f);
        let mut known = self.found.borrow_mut();
        if known.len() < KEYS {
            known.insert(name, f.clone());
        }
        f
    }
    /// What is said of an element: its tag (in lower case), its `class` and its `style`.
    pub fn said(&self, tag: &str, class: &str, style: &str) -> Said {
        self.said_in(0, tag, class, style)
    }
    /// The same of one inside of others.
    pub fn said_in(&self, around: Around, tag: &str, class: &str, style: &str) -> Said {
        if self.is_empty() {
            return Said::of(style);
        }
        let f = self.found(around, tag, class);
        let left = self.work.get();
        if f.size > left {
            return Said::of(style);
        }
        self.work.set(left - f.size);
        let mut o = f.usual.clone();
        o.add_own(style);
        for (k, v) in &f.strong.0 {
            o.set(k, v.clone());
        }
        o
    }
}

/// The start of a page, where it says who wrote it.
const HEAD: usize = 4096;
/// Whether an office program wrote a page: Word, Excel, LibreOffice or one of ours.
pub fn from_office(html: &str) -> bool {
    let head = html[..html.floor_char_boundary(HEAD)].split("<!--StartFragment-->").next().unwrap_or("").to_ascii_lowercase();
    let says = |m: &str| {
        let who = ["rustyoffice", "libreoffice", "openoffice", "microsoft word", "microsoft excel", "microsoft powerpoint", "wps office"];
        m.contains("generator") && who.iter().any(|w| m.contains(w)) || m.contains("progid") && ["excel.", "word.", "powerpoint."].iter().any(|w| m.contains(w))
    };
    head.split("<meta").skip(1).filter_map(|m| m.split('>').next()).any(says)
}

/// Finds without telling upper from lower case letters.
fn find(s: &str, what: &str) -> Option<usize> {
    let (b, w) = (s.as_bytes(), what.as_bytes());
    let mut i = 0;
    loop {
        i += b.get(i..)?.iter().position(|c| *c == w[0])?;
        if b.get(i..i + w.len())?.eq_ignore_ascii_case(w) {
            return Some(i);
        }
        i += 1;
    }
}
/// Without `/* … */` and without the signs of HTML that hid the rules from old browsers.
fn without_comments(css: &str) -> String {
    let mut o = String::with_capacity(css.len());
    let mut r = css;
    while let Some(i) = r.find("/*") {
        o.push_str(&r[..i]);
        r = r[i + 2..].find("*/").map_or("", |k| &r[i + 4 + k..]);
    }
    o.push_str(r);
    o.replace("<!--", " ").replace("-->", " ")
}
/// Where a block that is already open ends: its `}`, minding what is between quotes. With `inner`,
/// it has others inside.
fn block_end(s: &str, from: usize, inner: bool) -> usize {
    let (mut quote, mut depth, mut skip) = (None, 1, false);
    for (i, c) in s.bytes().enumerate().skip(from) {
        if std::mem::take(&mut skip) {
            continue;
        }
        match (quote, c) {
            (_, b'\\') => skip = true,
            // A line ends what is between quotes.
            (Some(q), c) if c == q || c == b'\n' => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(c),
            (None, b'{') if inner => depth += 1,
            (None, b'}') => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
    }
    s.len()
}
/// `td`, `.xl65` or `td.xl65`, if the name is one of those. Of one with others before it (`.sheet .s0`),
/// the class of the last one.
fn key(name: &str) -> Option<String> {
    let name = name.trim();
    let last = name.rsplit([' ', '\t', '\n', '\r', '>']).next()?;
    if last.len() > NAME * 2 || last.len() < name.len() && !last.contains('.') {
        return None;
    }
    let (tag, class) = last.split_once('.').map_or((last, None), |(t, c)| (t, Some(c)));
    let good = |s: &str, more: &[char]| s.len() <= NAME && s.chars().all(|c| c.is_alphanumeric() || more.contains(&c));
    (good(tag, &[]) && class.map_or(!tag.is_empty(), |c| !c.is_empty() && good(c, &['-', '_']))).then(|| last.to_lowercase())
}

/// `table.t td`: the names of those around, and the tag inside of all of them. One that has to be right inside
/// of another (`>`) may be deeper too.
fn deep(name: &str) -> Option<(Vec<String>, String)> {
    let mut v = name.split([' ', '\t', '\n', '\r', '>']).filter(|s| !s.is_empty()).take(PARTS + 1).map(key).collect::<Option<Vec<_>>>()?;
    let last = v.pop()?;
    v.light_sort();
    v.dedup();
    (!v.is_empty() && v.len() < PARTS && !last.contains('.')).then_some((v, last))
}
/// Adds what a rule says to what others said with the same name.
fn put(rule: &mut Rule, said: &[(&'static str, String, bool)], order: u32, total: &mut usize) {
    for (k, v, important) in said {
        match rule.iter_mut().find(|x| (x.0, x.3) == (*k, *important)) {
            Some(x) => (x.1, x.2) = (v.clone(), order),
            None if *total + v.len() < TOTAL => {
                *total += v.len();
                rule.push((k, v.clone(), order, *important));
            }
            None => {}
        }
    }
}

/// Gives each thing that is said (`a:b;c:d`) and is known, and whether it goes over the others.
fn declarations(s: &str, each: &mut dyn FnMut(&'static str, String, bool)) {
    let mut from = 0;
    let (mut quote, mut skip) = (None, false);
    for (i, c) in s.bytes().chain([b';']).enumerate() {
        if std::mem::take(&mut skip) && i < s.len() {
            continue;
        }
        match (quote, c) {
            (_, b'\\') => skip = true,
            (Some(q), c) if c == q || c == b'\n' => quote = None,
            (Some(_), _) if i < s.len() => {}
            (None, b'"' | b'\'') => quote = Some(c),
            (_, b';') => {
                // One cut at a letter that takes several bytes does not happen: `;` is not in them.
                declaration(&s[from..i], each);
                from = i + 1;
            }
            _ => {}
        }
        if i >= s.len() {
            break;
        }
    }
}
fn declaration(s: &str, each: &mut dyn FnMut(&'static str, String, bool)) {
    let Some((k, v)) = s.split_once(':') else { return };
    let k = k.trim();
    let name = |n: &str| k.eq_ignore_ascii_case(n);
    let (font, back, all, line, letters) = (name("font-family"), name("background"), name("border"), name("text-decoration-line"), name("font"));
    let known = KNOWN.iter().find(|x| name(x));
    if known.is_none() && !(back || all || line || letters) || v.len() > VALUE * 4 {
        return;
    }
    let v = v.trim();
    let bare = v.rsplit_once('!').filter(|x| x.1.trim().eq_ignore_ascii_case("important")).map(|x| x.0.trim_end());
    let (v, important) = (bare.unwrap_or(v), bare.is_some());
    let low = |v: &str| v.split_whitespace().collect::<Vec<_>>().join(" ").to_ascii_lowercase();
    let v = if font { v.to_string() } else if letters { v.split_whitespace().collect::<Vec<_>>().join(" ") } else { low(v) };
    if v.is_empty() || v.len() > VALUE || ["inherit", "initial", "unset", "revert"].iter().any(|x| v.eq_ignore_ascii_case(x)) {
        return;
    }
    if all {
        SIDES.iter().for_each(|k| each(k, v.clone(), important));
    } else if back || name("background-color") {
        // Excel says after it how its pattern is.
        let c = words(&v).find_map(color).map_or("transparent".into(), |c| format!("#{c:06x}"));
        each("background-color", c, important);
    } else if line {
        each("text-decoration", v, important);
    } else if letters {
        shorthand(&v, &mut |k, v| each(k, v, important));
    } else if let Some(k) = known {
        each(k, v, important);
    }
}
/// What `font` says at once: `italic bold 12pt/1.5 Arial, sans-serif`.
pub fn shorthand(v: &str, each: &mut dyn FnMut(&'static str, String)) {
    let mut at = 0;
    let (mut bold, mut italic) = ("normal", "normal");
    for w in v.split(' ') {
        let low = w.to_ascii_lowercase();
        at += w.len() + 1;
        let size = low.split('/').next().unwrap_or("");
        if points(size).is_some() {
            each("font-size", size.into());
            each("font-weight", bold.into());
            each("font-style", italic.into());
            if let Some(f) = v.get(at..).filter(|f| !f.is_empty()) {
                each("font-family", f.into());
            }
            return;
        }
        if is_bold(&low) {
            bold = "bold";
        } else if is_italic(&low) {
            italic = "italic";
        }
    }
}
/// The words of a value: the spaces between brackets do not count.
fn words(v: &str) -> impl Iterator<Item = &str> {
    let mut depth = 0;
    v.split(move |c: char| {
        depth += (c == '(') as i32 - (c == ')') as i32;
        c == ' ' && depth <= 0
    })
    .filter(|w| !w.is_empty())
}

const NAMED: [(&str, u32); 20] = [
    ("black", 0x000000), ("white", 0xFFFFFF), ("red", 0xFF0000), ("green", 0x008000), ("blue", 0x0000FF), ("yellow", 0xFFFF00), ("gray", 0x808080),
    ("grey", 0x808080), ("silver", 0xC0C0C0), ("maroon", 0x800000), ("navy", 0x000080), ("purple", 0x800080), ("teal", 0x008080), ("olive", 0x808000),
    ("lime", 0x00FF00), ("aqua", 0x00FFFF), ("cyan", 0x00FFFF), ("fuchsia", 0xFF00FF), ("magenta", 0xFF00FF), ("orange", 0xFFA500),
];
/// A colour of CSS or of an attribute: `#rgb`, `#rrggbb`, `rgb(…)`, `rgba(…)` not transparent, or a basic name.
pub fn color(s: &str) -> Option<u32> {
    let s = s.trim().trim_end_matches("!important").trim();
    if let Some(h) = s.strip_prefix('#') {
        let h: String = h.chars().take_while(char::is_ascii_hexdigit).take(9).collect();
        return match h.len() {
            3 => u32::from_str_radix(&h.chars().flat_map(|c| [c, c]).collect::<String>(), 16).ok(),
            6 | 8 => u32::from_str_radix(&h[..6], 16).ok(),
            _ => None,
        };
    }
    let s = s.to_ascii_lowercase();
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
/// The size of some letters, in points.
pub fn points(s: &str) -> Option<f32> {
    let n = |u: &str| s.strip_suffix(u).and_then(|n| n.trim_end().parse::<f32>().ok());
    n("pt").or_else(|| n("px").map(|x| x * 0.75)).or_else(|| n("rem").map(|x| x * 12.)).map(|s| (s * 10.).round() / 10.).filter(|s| (1. ..=409.).contains(s))
}
/// A length, in points. One without a unit is in the dots of an attribute.
pub fn length(s: &str) -> Option<f32> {
    let n = s.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let unit = match &s[n.len()..] {
        "" | "px" => 0.75,
        "pt" => 1.,
        "cm" => 72. / 2.54,
        "mm" => 72. / 25.4,
        "in" => 72.,
        _ => return None,
    };
    n.trim_end().parse::<f32>().ok().map(|v| v * unit).filter(|v| (0. ..=20_000.).contains(v))
}
/// The font that a `font-family` or a `face` begins with, if it is one.
pub fn family(s: &str) -> Option<String> {
    let n = s.split(',').next()?.trim().trim_matches(['\'', '"']).trim();
    let general = ["inherit", "initial", "unset", "serif", "sans-serif", "monospace", "cursive", "fantasy", "system-ui"];
    (!n.is_empty() && n.len() < 100 && !n.starts_with(['-', '+']) && !general.contains(&n.to_ascii_lowercase().as_str())).then(|| n.to_string())
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Line {
    Solid,
    Dashed,
    Dotted,
    Double,
}
/// One side of a cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    /// In points.
    pub width: f32,
    pub color: u32,
    pub line: Line,
}
/// `.5pt solid windowtext`. Nothing if there is no line.
pub fn edge(v: &str) -> Option<Edge> {
    let mut o = Edge { width: 1.5, color: 0, line: Line::Solid };
    let mut seen = false;
    for w in words(v) {
        match w {
            "none" | "hidden" => return None,
            "solid" | "inset" | "outset" | "groove" | "ridge" => seen = true,
            "dashed" | "dot-dash" | "dot-dot-dash" => (o.line, seen) = (Line::Dashed, true),
            "dotted" | "hairline" => (o.line, seen) = (Line::Dotted, true),
            "double" => (o.line, seen) = (Line::Double, true),
            "thin" => o.width = 0.75,
            "medium" => o.width = 1.5,
            "thick" => o.width = 3.,
            _ => match length(w) {
                Some(n) => o.width = n.min(20.),
                None => o.color = color(w).unwrap_or(o.color),
            },
        }
    }
    (seen && o.width > 0.).then_some(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn css(s: &str) -> Css {
        Css::of(&format!("<html><head><STYLE type='text/css'>{s}</style></head>"))
    }
    #[test]
    fn tags_classes_and_lists_in_their_order() {
        let c = css("<!-- td, th {font-weight:400; color:black; text-align:general}\n .a{color:red} td.a{color:blue}\n.b{color:lime;font-weight:700}\n.a{font-style:italic} h1.x, p.Note , li{text-align:center} -->");
        let is = |tag: &str, class: &str, style: &str, k: &str| c.said(tag, class, style).get(k).map(String::from);
        assert_eq!(is("td", "", "", "color").as_deref(), Some("black"));
        assert_eq!(is("td", "a", "", "color").as_deref(), Some("blue"), "a tag with its class goes over the class");
        assert_eq!(is("span", "a", "", "color").as_deref(), Some("red"));
        assert_eq!(is("span", "b a", "", "color").as_deref(), Some("lime"), "the last rule, whatever the order in the element");
        assert_eq!(is("td", "a b", "color:#123456", "color").as_deref(), Some("#123456"));
        assert_eq!((c.said("td", "b", "").bold(), c.said("th", "", "").bold(), c.said("p", "", "").bold()), (Some(true), Some(false), None));
        assert_eq!(is("p", "note", "", "text-align").as_deref(), Some("center"));
        assert_eq!(is("p", "", "", "text-align"), None);
        assert!(c.said("div", "a", "").italic() == Some(true));
    }
    #[test]
    fn what_is_important_goes_over_the_style() {
        let c = css(".a{color:red!important; font-size:12pt} .b{color:blue}");
        let s = c.said("td", "a b", "color:lime;font-size:14px");
        assert_eq!((s.get("color"), s.get("font-size")), (Some("red"), Some("14px")));
        assert_eq!(Said::of("color:red !important;color:blue").get("color"), Some("red"));
    }
    #[test]
    fn what_is_not_simple_is_not_mistaken() {
        let c = css("/* td{color:red} */ @media print{td{color:red} .p{color:red}} @import url(x.css); .q:hover, #i, a[href], .n td, .m.k, *{color:red} .sheet .s0{color:blue} .f{mso-number-format:\"\\}\\;color:red\";color:lime} tr{height:1pt}");
        let color = |tag: &str, class: &str| c.said(tag, class, "").get("color").map(String::from);
        for (t, k) in [("td", "p"), ("td", "q"), ("td", "m k n"), ("a", ""), ("i", "")] {
            assert_eq!(color(t, k), None, "{t}.{k}");
        }
        assert_eq!(color("td", "s0").as_deref(), Some("blue"));
        assert_eq!(color("td", "f").as_deref(), Some("lime"));
    }
    #[test]
    fn what_is_inside_of_others() {
        let c = css("td{color:black} table.t td{color:red;border:1px solid #999} table.t>thead>tr>th{background:navy} .a .b p, .b p{color:lime} td.y{color:blue} table td{font-weight:700} ul~p i, #x td, .t:hover td, p + p b{color:red}");
        let color = |around: Around, tag: &str, class: &str| c.said_in(around, tag, class, "").get("color").map(String::from);
        let table = c.inside(c.inside(0, "table", "x T"), "tr", "");
        assert_eq!(color(table, "td", "").as_deref(), Some("red"));
        assert_eq!(color(table, "td", "y").as_deref(), Some("red"), "it has a class and two tags");
        assert_eq!(color(c.inside(0, "table", ""), "td", "").as_deref(), Some("black"));
        assert!(c.said_in(c.inside(0, "table", ""), "td", "", "").bold() == Some(true) && c.said("td", "", "").bold().is_none());
        assert!(c.said_in(table, "td", "", "").borders().is_some() && c.said_in(table, "td", "", "border:none").borders() == Some([None; 4]));
        assert!(c.said_in(table, "th", "", "").is_empty(), "there is no thead");
        assert_eq!(c.said_in(c.inside(table, "thead", ""), "th", "", "").get("background-color"), Some("#000080"));
        assert_eq!(color(c.inside(0, "div", "b"), "p", "").as_deref(), Some("lime"));
        for (tag, around) in [("i", "p"), ("b", "p"), ("p", "ul")] {
            assert_eq!(color(c.inside(0, around, ""), tag, ""), None, "{tag}");
        }
    }
    #[test]
    fn values() {
        let s = Said::of("background: url(x.png) RGB(1, 2, 3) none; font: Bold 12pt/1.5 \"My Font\", serif; border:.5pt solid windowtext; border-left:none; color: inherit; text-decoration-line:Underline");
        assert_eq!(s.get("background-color"), Some("#010203"));
        assert_eq!((s.bold(), s.get("font-size"), s.get("font-family").and_then(family).as_deref()), (Some(true), Some("12pt"), Some("My Font")));
        assert_eq!((s.get("color"), s.get("text-decoration")), (None, Some("underline")));
        let line = Some(Edge { width: 0.5, color: 0, line: Line::Solid });
        assert_eq!(s.borders(), Some([line, line, line, None]));
        assert_eq!(edge("1px dashed rgb(255, 0, 0)"), Some(Edge { width: 0.75, color: 0xFF0000, line: Line::Dashed }));
        assert_eq!((edge("0"), edge("0 solid"), edge("3px")), (None, None, None));
        assert_eq!((length("64"), length("48pt"), length("50%"), length("NaNpx"), length("-3px")), (Some(48.), Some(48.), None, None, None));
        assert_eq!(Said::of("background:none").get("background-color"), Some("transparent"));
        // Broken ones say what can be understood.
        for s in ["", ";", ":", "color", "color:", "color:\"", "a:b;\\", "color:'é;color:red", "font:12pt", "font: ", "ñ:ñ;color:red\\"] {
            let _ = Said::of(s);
        }
        for s in ["", "{", "}", "{}", "@", "@media{", ".a{color:red", ".a{'", "/*", "a{}}}b{color:red}", ";;;", "é{color:red}", ".é{color:red}"] {
            css(s).said("td", "a é", "");
        }
    }
    #[test]
    fn a_page_of_rules_does_not_grow_without_limit() {
        let clock = testdir::CpuTimer::start();
        let many = (0..200_000).map(|i| format!(".c{}{{color:red;font-family:{}}}", i % 30_000, "x".repeat(150))).collect::<String>();
        let c = css(&many);
        assert!(c.total <= TOTAL && c.rules.len() <= KEYS);
        // The same ones for every element, and each one with others.
        let class = (0..CLASSES).map(|i| format!("c{i} ")).collect::<String>() + &"z ".repeat(5000);
        for i in 0..300_000 {
            c.said("td", if i % 2 == 0 { &class } else { "c1" }, "");
            if i < 60_000 {
                c.said("td", &format!("c{i}"), "");
            }
        }
        // One for each of a thousand tables, and cells that are in all of them, each with its name.
        let c = css(&(0..60_000).map(|i| format!(".c{} .c{} td{{color:red;font-family:{}{i}}}", i % 1000, i % 7, "x".repeat(100))).collect::<String>());
        assert!(c.around.len() <= AROUND && c.deep["td"].1.len() <= DEEP && c.total <= TOTAL);
        let all = (0..1000).fold(0, |o, i| c.inside(o, "table", &format!("c{i}")));
        for i in 0..1_000_000 {
            c.said_in(all, "td", &format!("c{i}"), "");
        }
        for bad in ["a ".repeat(500_000) + "td{color:red}", "a td{color:red}".repeat(100_000), "a b,".repeat(300_000) + "a b{color:red}", ".a,".repeat(300_000), "{".repeat(1 << 20), "@media{".repeat(200_000), "/*".repeat(500_000), "\"".repeat(1 << 20), "<style>".repeat(100_000)] {
            css(&bad);
            Css::of(&bad);
        }
        assert!(clock.elapsed().as_secs() < 8, "{:?}", clock.elapsed());
    }
}
