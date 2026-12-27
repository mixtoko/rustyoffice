//! Tables brought from an HTML page or an XML file: what there is to choose from, and the cells of
//! what is chosen. The file is untrusted data: nothing it names is followed, a DTD is not read, and
//! there are limits for its size, its cells, its columns and how deep it goes.
use crate::clip_table::{self, Pasted};
use crate::csv::{decode, decode_with, Encoding};
use crate::edit::MAX_CELLS;
use crate::MAX_ROWS;
use ooxml::xml::{unescape, Ev, Reader};
use std::collections::HashMap;

/// Bytes of a file that are read.
pub const MAX_FILE: u64 = 64 << 20;
/// What is offered to choose from.
const MAX_CHOICES: usize = 200;
/// Rows, columns and letters of a sample.
const SAMPLE: (usize, usize, usize) = (8, 12, 120);
/// Different paths of the elements of an XML, attributes of one of them, and columns.
const MAX_PATHS: usize = 10_000;
const MAX_ATTRS: usize = 256;
const MAX_XML_COLUMNS: usize = 1000;
const MAX_NAME: usize = 255;
/// The most text a cell holds.
const MAX_TEXT: usize = 32_767;
/// The most text that is brought at once, all the cells together: what an XML says once can go in
/// every row.
pub const MAX_TOTAL: usize = 64 << 20;

/// What is brought of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Which {
    /// A table of a page by its number, from one, counting the ones inside others.
    Table(u32),
    /// The same by its `id`.
    Id(String),
    /// Every element of an XML with that path (`/rss/channel/item`): each one is a row.
    Rows(String),
}
/// One of the things that can be brought.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub which: Which,
    /// The title of the table, if it has one, or the path of the elements.
    pub name: String,
    pub rows: usize,
    pub columns: usize,
    pub sample: Vec<Vec<String>>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choices {
    pub list: Vec<Choice>,
    /// The one that is most likely wanted.
    pub best: usize,
    /// There was more than what is read.
    pub cut: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Field {
    pub text: String,
    /// The exact value, when the page says it apart from the text.
    pub number: Option<f64>,
    /// The page says that it is a text.
    pub literal: bool,
}
/// The cells of what was chosen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brought {
    pub(crate) rows: Vec<Vec<Option<Field>>>,
    /// Some of it does not fit.
    pub cut: bool,
    /// Its dates and its logical values are written as XML does.
    pub(crate) xml: bool,
}
impl Brought {
    pub fn size(&self) -> (usize, usize) {
        (self.rows.len(), self.rows.iter().map(Vec::len).max().unwrap_or(0))
    }
    /// What the text of its cells takes.
    pub fn bytes(&self) -> usize {
        self.rows.iter().flatten().flatten().map(|x| x.text.len()).sum()
    }
}

/// The text of the file, with the encoding it says.
fn text_of(b: &[u8]) -> Result<String, String> {
    if b.len() as u64 > MAX_FILE {
        return Err("El archivo es demasiado grande".into());
    }
    if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) || std::str::from_utf8(b).is_ok() {
        return Ok(decode(b.to_vec()));
    }
    let head = String::from_utf8_lossy(&b[..b.len().min(2048)]).to_ascii_lowercase();
    let named = ["charset=", "encoding="].iter().find_map(|k| {
        let r = head[head.find(k)? + k.len()..].trim_start_matches(['"', '\'', ' ']);
        Some(r.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).next()?.to_string()).filter(|n| !n.is_empty())
    });
    match named.as_deref() {
        Some("iso-8859-15" | "latin9" | "latin-9") => Ok(decode_with(b, Encoding::Iso885915)),
        Some("iso-8859-1" | "windows-1252" | "latin1" | "cp1252" | "us-ascii" | "ascii") => Ok(decode_with(b, Encoding::Windows1252)),
        Some("utf-8" | "utf8") => Ok(String::from_utf8_lossy(b).into_owned()),
        Some(_) => Err("El archivo tiene una codificación que RustyCalc no sabe leer: guárdalo antes en UTF-8".into()),
        None => Ok(decode(b.to_vec())),
    }
}

/// What comes before the first element: its name, and where the DOCTYPE is, if there is one.
struct Prolog<'a> {
    root: &'a str,
    doctype: Option<(usize, usize)>,
}
fn prolog(s: &str) -> Prolog<'_> {
    let (mut i, mut doctype) = (0, None);
    loop {
        i += s[i..].len() - s[i..].trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}').len();
        let r = &s[i..];
        let end = if r.starts_with("<!--") {
            r.find("-->").map(|k| k + 3)
        } else if r.starts_with("<?") {
            r.find("?>").map(|k| k + 2)
        } else if r.get(..9).is_some_and(|x| x.eq_ignore_ascii_case("<!doctype")) {
            // One with declarations inside is left for the reader, which refuses it.
            let end = r.find(['>', '[']).filter(|k| r.as_bytes()[*k] == b'>').map(|k| k + 1);
            let Some(e) = end else {
                let name = r[9..].trim_start();
                let n = name.find(|c: char| c.is_whitespace() || matches!(c, '[' | '>')).unwrap_or(name.len());
                return Prolog { root: &name[..n], doctype };
            };
            doctype = Some((i, i + e));
            Some(e)
        } else {
            let name = r.strip_prefix('<').unwrap_or("");
            let n = name.find(|c: char| c.is_whitespace() || matches!(c, '>' | '/' | '<')).unwrap_or(name.len());
            return Prolog { root: &name[..n], doctype };
        };
        match end {
            Some(e) => i += e,
            None => return Prolog { root: "", doctype },
        }
    }
}
/// Whether a file is a page, and not some other XML.
fn is_page(p: &Prolog, s: &str) -> bool {
    let n = p.root.to_ascii_lowercase();
    // A piece of a page may start with anything, and some names are common in both.
    let has_table = || s.as_bytes().windows(6).any(|w| w.eq_ignore_ascii_case(b"<table"));
    match n.as_str() {
        "" | "html" | "head" | "body" | "table" | "google-sheets-html-origin" => true,
        "meta" | "title" | "style" | "script" | "link" | "div" | "p" | "span" | "center" | "font" | "a" | "b" | "br" | "hr" | "img" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "section" | "article" | "main" | "header" | "nav" | "ul" | "ol" | "form" => has_table(),
        _ => false,
    }
}

/// What can be brought from a file.
pub fn choices(b: &[u8]) -> Result<Choices, String> {
    let s = text_of(b)?;
    let p = prolog(&s);
    if is_page(&p, &s) { tables(&s) } else { Elements::of(&s, p.doctype)?.choices() }
}
/// The cells of one of those things.
pub fn extract(b: &[u8], which: &Which) -> Result<Brought, String> {
    let s = text_of(b)?;
    let p = prolog(&s);
    let r = match which {
        Which::Rows(path) if !is_page(&p, &s) => Elements::of(&s, p.doctype)?.rows(path)?,
        Which::Table(_) | Which::Id(_) if is_page(&p, &s) => table(&s, which).ok_or("El archivo ya no tiene esa tabla")?,
        _ => return Err("El archivo ya no tiene esa tabla".into()),
    };
    if r.rows.is_empty() { Err("La tabla está vacía".into()) } else { Ok(r) }
}
fn short(s: &str) -> String {
    let mut o: String = s.chars().take(SAMPLE.2).map(|c| if c.is_whitespace() { ' ' } else { c }).collect();
    if o.len() < s.len() && s.chars().count() > SAMPLE.2 {
        o.push('…');
    }
    o
}

// ---------- A page as a workbook ----------

/// Whether a file that says it is a workbook is a page: many programs give their tables like that.
pub fn is_page_inside(begin: &[u8]) -> bool {
    let s = decode(begin[..begin.len().min(1024)].to_vec()).to_ascii_lowercase();
    let s = s.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    s.starts_with('<') && ["<html", "<!doctype html", "<table", "<head", "<meta", "<style"].iter().any(|t| s.contains(t)) && !s.contains("<workbook")
}
/// A page as an XLSX, with its tables and the lines around them in a sheet with that name, and what is to
/// be said of it.
pub fn page_to_xlsx(b: &[u8], name: &str) -> Result<(Vec<u8>, Vec<String>), String> {
    let s = text_of(b)?;
    let t = clip_table::read_html_page(&s).ok_or("La página no tiene ninguna tabla")?;
    let mut l = crate::csv::read(String::new(), {
        let n: String = name.chars().filter(|c| !"[]:*?/\\".contains(*c) && !c.is_control()).take(31).collect();
        let n = n.trim_matches(['\'', ' ']);
        if n.is_empty() { "1".into() } else { n.into() }
    });
    let mut e = crate::edit::Editor::from_csv(vec![], false);
    e.to_excel(&mut l)?;
    e.paste_table(&mut l, 0, (0, 0), &t, true)?;
    // As wide as it says, or as what they have.
    let mut longest: Vec<usize> = vec![];
    for (k, x) in t.rows.iter().flat_map(|r| r.iter().enumerate()).filter_map(|(k, x)| Some((k, x.as_ref()?))) {
        if longest.len() <= k {
            longest.resize(k + 1, 0);
        }
        longest[k] = longest[k].max(x.text.lines().map(|l| l.chars().take(60).count()).max().unwrap_or(0));
    }
    let widths: Vec<(u32, u32, f32)> = longest.iter().enumerate().map(|(k, n)| (k as u32, k as u32, t.widths.get(k).copied().flatten().map_or((n * 7 + 12).max(64) as f32, |w| w / 0.75))).collect();
    e.widths_of(&mut l, 0, &widths)?;
    let cut = "la página tiene más de lo que cabe en la hoja: falta una parte";
    Ok((e.bytes(&l)?, if t.cut { vec![cut.into()] } else { vec![] }))
}

// ---------- The tables of a page ----------

fn tables(s: &str) -> Result<Choices, String> {
    let html = clip_table::within(s);
    let lower = html.to_ascii_lowercase();
    let mut r = Choices { cut: html.len() < s.len(), ..Default::default() };
    // One inside another is read twice: what is read in all has its limit too.
    let (mut work, mut cells) = (4 * html.len(), MAX_CELLS as usize);
    let (mut n, mut at) = (0u32, 0);
    let mut ids: HashMap<String, usize> = HashMap::new();
    let mut numbers = vec![];
    while let Some(k) = clip_table::next_table(&lower, at) {
        n += 1;
        at = html[k..].find('>').map_or(html.len(), |e| k + e + 1);
        if r.list.len() >= MAX_CHOICES || work == 0 || cells == 0 {
            r.cut = true;
            break;
        }
        let (id, tag) = clip_table::table_id(html, k);
        let (title, looked) = clip_table::table_title(html, &lower, tag);
        if let Some(id) = &id {
            *ids.entry(id.clone()).or_default() += 1;
        }
        let (t, end) = clip_table::table_from(html, &lower, k);
        work = work.saturating_sub(end - k + looked);
        let Some(t) = t else { continue };
        let columns = t.rows.iter().map(Vec::len).max().unwrap_or(0);
        cells = cells.saturating_sub(t.rows.iter().map(Vec::len).sum());
        let sample = t.rows.iter().take(SAMPLE.0).map(|row| row.iter().take(SAMPLE.1).map(|x| x.as_ref().map(|x| short(&x.text)).unwrap_or_default()).collect()).collect();
        let which = id.filter(|i| i.len() <= MAX_NAME && crate::brought_edit::can_be_kept(i)).map_or(Which::Table(n), Which::Id);
        numbers.push(n);
        r.list.push(Choice { which, name: title.map(|t| short(&t)).unwrap_or_default(), rows: t.rows.len(), columns, sample });
    }
    // An `id` that several have says nothing: those go by their number.
    for (c, n) in r.list.iter_mut().zip(numbers) {
        if matches!(&c.which, Which::Id(i) if ids.get(i).is_some_and(|n| *n > 1)) {
            c.which = Which::Table(n);
        }
    }
    if r.list.is_empty() {
        return Err("La página no tiene ninguna tabla".into());
    }
    // The largest one that is not only the frame of others.
    r.best = (0..r.list.len()).rev().max_by_key(|i| (r.list[*i].rows > 1 && r.list[*i].columns > 1, r.list[*i].rows * r.list[*i].columns)).unwrap_or(0);
    Ok(r)
}
fn table(s: &str, which: &Which) -> Option<Brought> {
    let html = clip_table::within(s);
    let lower = html.to_ascii_lowercase();
    let (mut n, mut at) = (0u32, 0);
    while let Some(k) = clip_table::next_table(&lower, at) {
        n += 1;
        let found = match which {
            Which::Table(m) => *m == n,
            Which::Id(i) => clip_table::table_id(html, k).0.as_ref() == Some(i),
            Which::Rows(_) => false,
        };
        if found {
            let (t, end) = clip_table::table_from(html, &lower, k);
            let cut = end >= html.len() && html.len() < s.len();
            let Pasted { rows, cut: more, .. } = t?;
            let rows = rows.into_iter().map(|r| r.into_iter().map(|x| x.map(|x| Field { literal: x.literal != clip_table::Literal::No, text: x.text, number: x.number })).collect()).collect();
            return Some(Brought { rows, cut: cut || more, xml: false });
        }
        at = html[k..].find('>').map_or(html.len(), |e| k + e + 1);
    }
    None
}

// ---------- The elements of an XML ----------

const NONE: u32 = u32::MAX;
/// The text of an element, among the numbers of its attributes.
const TEXT: u32 = u32::MAX;
/// All the elements with the same path.
#[derive(Default)]
struct Place {
    name: Box<str>,
    parent: u32,
    depth: u32,
    children: Vec<u32>,
    attrs: Vec<Box<str>>,
    text: bool,
    count: usize,
    /// How many one element has at most, and those of the last one: its number and how many.
    most: usize,
    last: (u64, usize),
}
struct Elements<'a> {
    parts: [&'a str; 2],
    places: Vec<Place>,
    by_name: HashMap<(u32, Box<str>), u32>,
    cut: bool,
}
fn wrong(e: ooxml::Error) -> String {
    match e.to_string() {
        t if t.contains("DOCTYPE") => "El XML trae declaraciones propias (DOCTYPE): por seguridad no se lee".into(),
        t => t,
    }
}
/// The name without its prefix, if it is one that can go in a path.
fn local(raw: &[u8]) -> Option<&str> {
    let n = std::str::from_utf8(raw).ok()?;
    let n = n.rsplit(':').next()?;
    (!n.is_empty() && n.len() <= MAX_NAME && !n.contains(|c: char| c == '/' || c == '@' || c.is_control())).then_some(n)
}
/// Attributes that say something of the XML and not of the data.
fn is_markup(raw: &[u8]) -> bool {
    raw == b"xmlns" || [&b"xmlns:"[..], b"xsi:", b"xml:space"].iter().any(|p| raw.starts_with(p))
}
impl<'a> Elements<'a> {
    fn of(s: &'a str, doctype: Option<(usize, usize)>) -> Result<Elements<'a>, String> {
        let parts = doctype.map_or([s, ""], |(a, b)| [&s[..a], &s[b..]]);
        let mut e = Elements { parts, places: vec![], by_name: HashMap::new(), cut: false };
        e.look().map_err(wrong)?;
        Ok(e)
    }
    /// The XML without its DOCTYPE, which is not read.
    fn reader(parts: [&'a str; 2]) -> Result<Reader<'a>, ooxml::Error> {
        use std::io::Read;
        Reader::new(parts[0].as_bytes().chain(parts[1].as_bytes()))
    }
    /// Goes over it to know which paths there are.
    fn look(&mut self) -> Result<(), ooxml::Error> {
        let mut r = Self::reader(self.parts)?;
        // The path of each open element, and its number.
        let mut open: Vec<(u32, u64)> = vec![];
        let mut serial = 0u64;
        loop {
            match r.next()? {
                Ev::Open => {
                    serial += 1;
                    let (parent, of) = open.last().copied().unwrap_or((NONE, 0));
                    let known = open.is_empty() || parent != NONE;
                    let p = match local(r.name()).filter(|_| known) {
                        Some(n) => self.place(parent, n),
                        None => NONE,
                    };
                    open.push((p, serial));
                    let Some(x) = self.places.get_mut(p as usize) else {
                        self.cut = true;
                        continue;
                    };
                    x.count += 1;
                    x.last = (of, if x.last.0 == of { x.last.1 + 1 } else { 1 });
                    x.most = x.most.max(x.last.1);
                    for (k, _) in r.attributes().filter(|(k, _)| !is_markup(k)) {
                        let Some(k) = local(k) else { continue };
                        if !x.attrs.iter().any(|a| **a == *k) {
                            if x.attrs.len() >= MAX_ATTRS {
                                self.cut = true;
                                break;
                            }
                            x.attrs.push(k.into());
                        }
                    }
                }
                Ev::Text => {
                    if let Some(x) = open.last().and_then(|o| self.places.get_mut(o.0 as usize)).filter(|x| !x.text) {
                        x.text = !r.text().trim().is_empty();
                    }
                }
                Ev::Close => drop(open.pop()),
                Ev::End => return Ok(()),
            }
        }
    }
    fn place(&mut self, parent: u32, name: &str) -> u32 {
        let key = (parent, Box::from(name));
        if let Some(p) = self.by_name.get(&key) {
            return *p;
        }
        if self.places.len() >= MAX_PATHS {
            return NONE;
        }
        let new = self.places.len() as u32;
        let depth = self.places.get(parent as usize).map_or(0, |p| p.depth + 1);
        self.places.push(Place { name: name.into(), parent, depth, last: (u64::MAX, 0), ..Default::default() });
        if let Some(p) = self.places.get_mut(parent as usize) {
            p.children.push(new);
        }
        self.by_name.insert(key, new);
        new
    }
    fn path(&self, mut p: u32) -> String {
        let mut v = vec![];
        while let Some(x) = self.places.get(p as usize) {
            v.push(&*x.name);
            p = x.parent;
        }
        v.iter().rev().fold(String::new(), |o, n| o + "/" + n)
    }
    /// The columns of the rows that `p` gives, no more than `most`: whose each one is and its name.
    fn columns(&self, p: u32, most: usize) -> (Vec<(u32, u32, String)>, bool) {
        let mut v = vec![];
        // The attributes of what it is in, when there are several: `<day date="…"><rate …/><rate …/></day>`.
        let mut up = vec![];
        let mut a = self.places[p as usize].parent;
        while let Some(x) = self.places.get(a as usize) {
            if x.count > 1 {
                up.push(a);
            }
            a = x.parent;
        }
        for a in up.into_iter().rev() {
            let x = &self.places[a as usize];
            v.extend(x.attrs.iter().enumerate().map(|(k, n)| (a, k as u32, format!("{}/@{n}", x.name))));
        }
        // What is inside, in the order of the file.
        let mut left = vec![(p, String::new())];
        while let Some((q, name)) = left.pop() {
            let x = &self.places[q as usize];
            let at = |n: &str| if name.is_empty() { format!("@{n}") } else { format!("{name}/@{n}") };
            v.extend(x.attrs.iter().enumerate().map(|(k, n)| (q, k as u32, at(n))));
            if x.text {
                v.push((q, TEXT, if name.is_empty() { x.name.to_string() } else { name.clone() }));
            }
            if v.len() > most {
                break;
            }
            for c in x.children.iter().rev() {
                let n = &self.places[*c as usize].name;
                // A name as long as a cell says nothing.
                left.push((*c, if name.is_empty() { n.to_string() } else if name.len() > 1000 { name.clone() } else { format!("{name}/{n}") }));
            }
        }
        let cut = v.len() > most;
        v.truncate(most);
        // The sign of the attributes is only there where it is needed to tell two apart.
        let mut times: HashMap<String, usize> = HashMap::new();
        for c in &v {
            *times.entry(c.2.replace('@', "")).or_default() += 1;
        }
        for c in &mut v {
            let plain = c.2.replace('@', "");
            if times[&plain] == 1 {
                c.2 = plain;
            }
        }
        (v, cut)
    }
    fn choices(&self) -> Result<Choices, String> {
        let has_some = |p: usize| {
            let x = &self.places[p];
            !x.attrs.is_empty() || x.text || !x.children.is_empty()
        };
        let mut v: Vec<usize> = (0..self.places.len()).filter(|p| self.places[*p].most > 1 && has_some(*p)).collect();
        if v.is_empty() {
            // Nothing repeats: a single record.
            v = (0..self.places.len()).filter(|p| has_some(*p) && !self.places[*p].children.is_empty()).collect();
        }
        let cut = self.cut || v.len() > MAX_CHOICES;
        // Those that are records, and the ones nearer to the root, go first when there are too many.
        let record = |p: usize| {
            let x = &self.places[p];
            x.children.len() + x.attrs.len() > 1
        };
        let rank = |p: usize| (!record(p), self.places[p].depth, std::cmp::Reverse(self.places[p].count));
        if v.len() > MAX_CHOICES {
            let mut near: Vec<_> = v.iter().map(|p| (rank(*p), *p)).collect();
            near.sort_unstable();
            v = near.into_iter().take(MAX_CHOICES).map(|x| x.1).collect();
            v.sort_unstable();
        }
        let targets: Vec<u32> = v.iter().map(|p| *p as u32).collect();
        let samples = self.collect(&targets, (SAMPLE.0 - 1, SAMPLE.1, SAMPLE.2 * 4 + 4)).map_err(wrong)?;
        let (records, list): (Vec<bool>, Vec<Choice>) = v
            .iter()
            .zip(samples)
            .map(|(p, s)| (record(*p), Choice {
                which: Which::Rows(self.path(*p as u32)),
                name: self.path(*p as u32),
                rows: self.places[*p].count + 1,
                columns: self.columns(*p as u32, MAX_XML_COLUMNS).0.len(),
                sample: s.rows.iter().map(|r| r.iter().map(|x| x.as_ref().map(|x| short(&x.text)).unwrap_or_default()).collect()).collect(),
            }))
            .filter(|c| c.1.columns > 0)
            .unzip();
        if list.is_empty() {
            return Err("El XML no tiene datos que traer".into());
        }
        // The one with the most data, that is not only the frame of others; of several alike, the one nearest to the root.
        let best = (0..list.len()).rev().max_by_key(|i| (records[*i], list[*i].rows.saturating_mul(list[*i].columns))).unwrap_or(0);
        Ok(Choices { list, best, cut })
    }
    fn rows(&self, path: &str) -> Result<Brought, String> {
        let p = (0..self.places.len() as u32).find(|p| self.path(*p) == path).ok_or("El archivo ya no tiene esos elementos")?;
        let r = self.collect(&[p], (MAX_ROWS as usize - 1, MAX_XML_COLUMNS, MAX_TEXT)).map_err(wrong)?.pop().unwrap_or_default();
        Ok(Brought { cut: r.cut || self.cut, ..r })
    }
    /// The rows of each of those paths, with their names on top: at most so many rows, columns and
    /// bytes in a cell.
    fn collect(&self, targets: &[u32], (rows, columns, long): (usize, usize, usize)) -> Result<Vec<Brought>, ooxml::Error> {
        struct Table {
            place: u32,
            /// The column of each part of each path.
            at: HashMap<(u32, u32), usize>,
            now: Option<Vec<Option<Field>>>,
            /// Columns that come from what it is in.
            above: Vec<(u32, u32, usize)>,
            left: usize,
            r: Brought,
        }
        let mut v: Vec<Table> = targets
            .iter()
            .map(|p| {
                let (c, cut) = self.columns(*p, columns);
                let inside = |mut q: u32| loop {
                    if q == *p {
                        return true;
                    }
                    let Some(x) = self.places.get(q as usize) else { return false };
                    q = x.parent;
                };
                let above = c.iter().enumerate().filter(|(_, c)| !inside(c.0)).map(|(i, c)| (c.0, c.1, i)).collect();
                let at = c.iter().enumerate().map(|(i, c)| ((c.0, c.1), i)).collect();
                let most = (MAX_CELLS as usize / c.len().max(1)).saturating_sub(1).min(rows);
                let head = c.into_iter().map(|c| Some(Field { text: c.2, ..Default::default() })).collect();
                Table { place: *p, at, now: None, above, left: most, r: Brought { rows: vec![head], cut, xml: true } }
            })
            .collect();
        let of: HashMap<u32, usize> = v.iter().enumerate().map(|(i, t)| (t.place, i)).collect();
        // The text that still fits in all the tables together.
        let mut free = MAX_TOTAL;
        fn add(cell: &mut Option<Field>, t: &str, long: usize, free: &mut usize) {
            let c = cell.get_or_insert_default();
            let was = c.text.len();
            if was >= long || *free == 0 {
                return;
            }
            if !c.text.is_empty() {
                c.text += "; ";
            }
            let room = long.saturating_sub(c.text.len());
            let k = (0..=t.len().min(room)).rev().find(|k| t.is_char_boundary(*k)).unwrap_or(0);
            c.text += &t[..k];
            *free = free.saturating_sub(c.text.len() - was);
        }
        let mut r = Self::reader(self.parts)?;
        /// An open element: its path, its text, and its attributes if a table wants them.
        struct Open {
            place: u32,
            text: String,
            attrs: Vec<(u32, String)>,
        }
        let mut open: Vec<Open> = vec![];
        // The tables with a row half done, from the outside in.
        let mut active: Vec<usize> = vec![];
        let is_above: std::collections::HashSet<u32> = v.iter().flat_map(|t| t.above.iter().map(|a| a.0)).collect();
        loop {
            match r.next()? {
                Ev::Open => {
                    let parent = open.last().map_or(NONE, |o| o.place);
                    let known = open.is_empty() || parent != NONE;
                    let place = local(r.name()).filter(|_| known).and_then(|n| self.by_name.get(&(parent, Box::from(n))).copied()).unwrap_or(NONE);
                    let mut o = Open { place, text: String::new(), attrs: vec![] };
                    if let Some(t) = of.get(&place) {
                        let x = &mut v[*t];
                        if x.left > 0 && free > 0 {
                            let mut row = vec![None; x.r.rows[0].len()];
                            for (p, k, c) in &x.above {
                                let said = open.iter().rfind(|o| o.place == *p).and_then(|o| o.attrs.iter().find(|a| a.0 == *k));
                                if let Some((_, s)) = said {
                                    add(&mut row[*c], s, long, &mut free);
                                }
                            }
                            x.now = Some(row);
                            x.left -= 1;
                            active.push(*t);
                        } else {
                            x.r.cut = true;
                        }
                    }
                    let kept = is_above.contains(&place);
                    if let Some(x) = self.places.get(place as usize).filter(|x| (kept || !active.is_empty()) && !x.attrs.is_empty()) {
                        for (k, s) in r.attributes().filter(|(k, _)| !is_markup(k)) {
                            let Some(k) = local(k).and_then(|k| x.attrs.iter().position(|a| **a == *k)) else { continue };
                            let s = unescape(s);
                            let s = s.trim();
                            if s.is_empty() {
                                continue;
                            }
                            for t in &active {
                                let t = &mut v[*t];
                                if let (Some(c), Some(row)) = (t.at.get(&(place, k as u32)), &mut t.now) {
                                    add(&mut row[*c], s, long, &mut free);
                                }
                            }
                            if kept {
                                let k = (k as u32, s.chars().take(long).collect());
                                o.attrs.push(k);
                            }
                        }
                    }
                    open.push(o);
                }
                Ev::Text => {
                    if let Some(o) = open.last_mut().filter(|o| !active.is_empty() && self.places.get(o.place as usize).is_some_and(|x| x.text) && o.text.len() < long) {
                        o.text += &r.text();
                    }
                }
                Ev::Close => {
                    let Some(o) = open.pop() else { continue };
                    let s = o.text.trim();
                    if !s.is_empty() {
                        for t in &active {
                            let t = &mut v[*t];
                            if let (Some(c), Some(row)) = (t.at.get(&(o.place, TEXT)), &mut t.now) {
                                add(&mut row[*c], s, long, &mut free);
                            }
                        }
                    }
                    if let Some(t) = active.last().copied().filter(|t| v[*t].place == o.place) {
                        active.pop();
                        if let Some(row) = v[t].now.take() {
                            v[t].r.rows.push(row);
                        }
                        // Samples do not need the rest.
                        if rows < SAMPLE.0 && v.iter().all(|t| t.left == 0 && t.now.is_none()) {
                            break;
                        }
                    }
                }
                Ev::End => break,
            }
            if free == 0 {
                // What is half done is left as it is, and nothing else comes.
                for t in &mut v {
                    t.r.cut = true;
                    t.r.rows.extend(t.now.take());
                }
                break;
            }
        }
        Ok(v.into_iter().map(|t| t.r).collect())
    }
}
