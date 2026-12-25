//! Formulas that read other workbooks (`[1]Sheet!A1` in the file, `'folder/[book.xlsx]Sheet'!A1`
//! on screen). What they read is a copy of those cells kept in this file. Nothing here touches
//! the disk: whoever updates a link reads the other workbook and gives it.
use ooxml::light_sort::LightSort as _;
use crate::eval::{cell_value, Value};
use crate::functions::{self, quote_sheet, tokens, Token};
use crate::parse::{bbox, read_ref, sheet_name};
use crate::{Cell, Kind, Range, Sheet, Workbook, MAX_COLS, MAX_ROWS};
use ooxml::xml::{Ev, Reader};
use ooxml::{Error, Package};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use ranges::{Index, Ranges};
use std::sync::{Arc, OnceLock};

#[path = "books_edit.rs"]
mod edit;
pub use edit::Taken;
#[path = "books_paths.rs"]
mod paths;
#[path = "books_ranges.rs"]
mod ranges;
pub use paths::is_network;
#[cfg(test)]
#[path = "books_tests.rs"]
mod tests;

/// Links of a file.
pub const MAX_BOOKS: usize = 1_000;
/// Cells and bytes of text kept from other workbooks, for all of them.
const MAX_KEPT: usize = 2_000_000;
const MAX_TEXT: usize = 64 << 20;
/// Sheets of another workbook that are written down.
const MAX_SHEETS: usize = 10_000;
/// Cells looked at to know whether what new formulas read is already kept.
const MAX_LOOKED: u64 = 4_000_000;

/// The other workbooks that this one reads.
#[derive(Clone, Debug, Default)]
pub struct Books {
    pub list: Vec<Book>,
    /// Folder that relative targets start from.
    pub folder: Option<PathBuf>,
    names: OnceLock<Names>,
}
/// Where the workbooks of the list are, by what tells them apart.
#[derive(Clone, Debug, Default)]
struct Names {
    paths: HashMap<String, usize>,
    /// By name in lower case; none if there are several.
    names: HashMap<String, Option<usize>>,
}
#[derive(Clone, Debug)]
pub struct Book {
    /// As the relationship of the file writes it.
    pub target: String,
    /// It is a workbook, and not a program (DDE, OLE).
    pub is_file: bool,
    pub(crate) sheets: Vec<Far>,
    /// Where each of them is, by its name in lower case.
    index: HashMap<String, usize>,
    /// Not as its part has it.
    pub(crate) changed: bool,
    /// Its target is another one than that of its part.
    pub(crate) moved: bool,
    /// Made here: if nothing uses it in the end, it is not written.
    pub(crate) added: bool,
}
/// A sheet of another workbook: the cells of it that are kept.
#[derive(Clone, Debug)]
pub(crate) struct Far {
    pub name: String,
    pub cells: Arc<Sheet>,
    /// There is a copy of its cells: what is not there was empty.
    pub known: bool,
    /// Places read by some formula that nobody has looked at yet.
    pub missing: Index,
}
impl Book {
    fn new(target: String, is_file: bool) -> Book {
        Book { target, is_file, sheets: vec![], index: HashMap::new(), changed: false, moved: false, added: false }
    }
    fn set_sheets(&mut self, v: Vec<Far>) {
        self.index.clear();
        for (i, h) in v.iter().enumerate() {
            self.index.entry(h.name.to_lowercase()).or_insert(i);
        }
        self.sheets = v;
    }
    fn find(&self, sheet: &str) -> Option<&Far> {
        self.sheets.get(*self.index.get(&sheet.to_lowercase())?)
    }
}
impl Far {
    fn new(name: &str, known: bool) -> Far {
        Far { name: name.into(), cells: Arc::new(Sheet { name: name.into(), loaded: true, ..Default::default() }), known, missing: Index::default() }
    }
    pub(crate) fn unknown(&self, r: Range) -> bool {
        !self.known || self.missing.touches(r)
    }
}

/// `[1]Sheet` as the number of the workbook, from zero, and the sheet.
pub(crate) fn split(name: &str) -> Option<(usize, &str)> {
    let (n, sheet) = name.strip_prefix('[')?.split_once(']')?;
    let plain = !n.is_empty() && n.len() < 6 && n.bytes().all(|b| b.is_ascii_digit()) && !sheet.is_empty() && !sheet.contains(['[', ']', ':']);
    plain.then(|| n.parse::<usize>().ok()?.checked_sub(1)).flatten().map(|n| (n, sheet))
}

/// Cells of a sheet of another workbook.
pub(crate) type Cells = Vec<(u32, u32, Value)>;
pub(crate) fn sheet_of(name: &str, mut v: Cells) -> Sheet {
    let mut h = Sheet { name: name.into(), loaded: true, ..Default::default() };
    v.light_sort_by_key(|x| (x.0, x.1));
    v.dedup_by_key(|x| (x.0, x.1));
    let items = v
        .into_iter()
        .map(|(f, c, v)| {
            let (kind, datum) = match v {
                Value::Num(n) => (Kind::Num, n.to_bits()),
                Value::Log(b) => (Kind::Bool, b as u64),
                Value::Error(e) => (Kind::Error, e as u64),
                Value::Txt(t) => (Kind::Inline, h.save_text(&t)),
                Value::Empty => (Kind::Blank, 0),
            };
            (f, c, Some(Cell { datum, col: c as u16, style: 0, kind, formula: false }), None)
        })
        .collect();
    h.set_many(items);
    h
}

/// A sheet of another workbook that is read, and what is read of it.
pub(crate) struct Place {
    book: usize,
    sheet: String,
    ranges: Index,
}
fn place_key(book: usize, sheet: &str) -> String {
    format!("{book}]{}", sheet.to_lowercase())
}
/// Those of many formulas.
#[derive(Default)]
struct Places {
    at: HashMap<(usize, String), usize>,
    v: Vec<(usize, String, Ranges)>,
}
impl Places {
    /// What the formula reads.
    fn read(&mut self, f: &str) {
        places(f, |k, sheet, r| self.add(k, sheet, r));
    }
    fn add(&mut self, k: usize, sheet: &str, r: Range) {
        // Nearly always the same one as before.
        if let Some(x) = self.v.last_mut().filter(|x| x.0 == k && x.1 == sheet) {
            return x.2.add(r);
        }
        let i = *self.at.entry((k, sheet.to_lowercase())).or_insert_with(|| {
            self.v.push((k, sheet.into(), Ranges::default()));
            self.v.len() - 1
        });
        self.v[i].2.add(r);
    }
    fn done(self) -> Vec<Place> {
        self.v.into_iter().map(|(book, sheet, r)| Place { book, sheet, ranges: r.index() }).collect()
    }
}
/// What a formula reads of other workbooks.
pub(crate) fn places(f: &str, mut put: impl FnMut(usize, &str, Range)) {
    if !f.contains('[') {
        return;
    }
    let v: Vec<Token> = tokens(f).into_iter().filter(|x| !matches!(x, Token::Op(o) if o.trim().is_empty())).collect();
    for (i, x) in v.iter().enumerate() {
        let Token::Ident(t) = x else { continue };
        if !t.ends_with('!') || !t.contains('[') {
            continue;
        }
        let n = sheet_name(t);
        if let (Some((k, sheet)), Some((a, b, _))) = (split(&n), read_ref(&v, i + 1)) {
            put(k, sheet, bbox(&a, &b));
        }
    }
}
/// Whether the formula names a workbook of the list, also for something this program cannot read.
pub(crate) fn names_book(f: &str, k: usize) -> bool {
    books_in(f).contains(&k)
}
/// The workbooks a formula names, each once.
fn books_in(f: &str) -> Vec<usize> {
    let mut v = vec![];
    if f.contains('[') {
        for x in tokens(f) {
            let Token::Ident(t) = x else { continue };
            if !t.contains('!') || !t.contains('[') {
                continue;
            }
            let n = sheet_name(t);
            v.extend(n.strip_prefix('[').and_then(|r| r.split_once(']')?.0.parse::<usize>().ok()?.checked_sub(1)));
        }
        v.light_sort();
        v.dedup();
    }
    v
}

/// How the workbook writes the whole path of a file of this computer, if it can.
pub fn target_of(path: &Path) -> Option<String> {
    paths::to_target(path.to_str()?, None).ok().filter(|t| t.starts_with("file://"))
}
/// The path in a target, to be seen: what is not seen, or turns the rest round, is marked.
pub fn shown_target(t: &str) -> String {
    let hidden = |c: char| c.is_control() || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
    paths::path_of(t).chars().map(|c| if hidden(c) { '\u{fffd}' } else { c }).collect()
}

impl Books {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
    pub(crate) fn find(&self, k: usize, sheet: &str) -> Option<&Far> {
        self.list.get(k)?.find(sheet)
    }
    /// How a workbook is written in a formula: its folder and its name. The ones that cannot be
    /// typed go by their number.
    fn shown(&self, k: usize) -> String {
        let Some(b) = self.list.get(k).filter(|b| b.is_file) else { return format!("[{}]", k + 1) };
        let (folder, name) = paths::shown(&b.target);
        if name.is_empty() || name.contains(['[', ']']) || format!("{folder}{name}").chars().any(|c| c.is_control() || c == '"') {
            return format!("[{}]", k + 1);
        }
        format!("{folder}[{name}]")
    }
    /// What the user reads: the path without its codes.
    pub fn path_text(&self, k: usize) -> String {
        self.list.get(k).map(|b| paths::shown(&b.target)).map(|(d, n)| d + &n).unwrap_or_default()
    }
    /// A formula of the file with the names of the workbooks instead of their numbers.
    pub(crate) fn named(&self, f: &str) -> Option<String> {
        if self.list.is_empty() || !f.contains('[') {
            return None;
        }
        let mut any = false;
        let mut o = String::with_capacity(f.len() + 32);
        for x in tokens(f) {
            if let Token::Ident(t) = x {
                if t.ends_with('!') && t.contains('[') {
                    if let Some((k, sheet)) = split(&sheet_name(t)) {
                        let book = self.shown(k);
                        any = true;
                        let plain = book[1..book.len() - 1].chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.')) && book.starts_with('[') && !quote_sheet(sheet).starts_with('\'');
                        if plain {
                            o.push_str(&format!("{book}{sheet}!"));
                        } else {
                            o.push_str(&format!("'{}'!", format!("{book}{sheet}").replace('\'', "''")));
                        }
                        continue;
                    }
                }
            }
            o.push_str(x.text());
        }
        any.then_some(o)
    }
    /// A formula of the file as the locale shows it.
    pub fn local(&self, f: &str) -> String {
        functions::to_local(self.named(f).as_deref().unwrap_or(f))
    }

    /// What was typed, with the numbers of the workbooks it names. `add` gives a number to the
    /// ones that are not in the list, if they can be added.
    pub(crate) fn typed(&self, t: &str, add: &mut dyn FnMut(&str) -> Result<usize, String>) -> Result<Option<String>, String> {
        if !t.contains('[') && !t.contains("'#") {
            return Ok(None);
        }
        let v: Vec<char> = t.chars().collect();
        let mut o = String::with_capacity(t.len());
        let (mut i, mut any) = (0, false);
        // Where the quotes that open at `i` close, and what they say.
        let quoted = |i: usize| -> Option<(usize, String)> {
            let (mut k, mut s) = (i + 1, String::new());
            loop {
                match v.get(k)? {
                    '\'' if v.get(k + 1) == Some(&'\'') => {
                        s.push('\'');
                        k += 2;
                    }
                    '\'' => return Some((k, s)),
                    c => {
                        s.push(*c);
                        k += 1;
                    }
                }
            }
        };
        let word = |i: usize| v[i..].iter().take_while(|c| c.is_alphanumeric() || **c == '_').count();
        while i < v.len() {
            match v[i] {
                '"' => {
                    let end = v[i + 1..].iter().position(|c| *c == '"').map_or(v.len(), |k| i + k + 2);
                    o.extend(&v[i..end]);
                    i = end;
                    continue;
                }
                '\'' => {
                    let Some((end, s)) = quoted(i) else { break };
                    match v.get(end + 1) {
                        Some('!') if s.contains(']') => {
                            let close = s.rfind(']').unwrap_or(0);
                            if let Some(open) = s[..close].rfind('[') {
                                let (path, sheet) = (format!("{}{}", &s[..open], &s[open + 1..close]), &s[close + 1..]);
                                let number = if open == 0 { self.numbered(&path) } else { None };
                                let k = number.map_or_else(|| self.known_or(&path, add), Ok)?;
                                o.push_str(&written(k, sheet)?);
                                any = true;
                                i = end + 2;
                                continue;
                            }
                        }
                        Some('#') => {
                            // As LibreOffice writes it: 'file:///x.ods'#$Sheet.A1.
                            let mut k = end + 2;
                            k += usize::from(v.get(k) == Some(&'$'));
                            let (sheet, after) = if v.get(k) == Some(&'\'') {
                                let Some((e, s)) = quoted(k) else { break };
                                (s, e + 1)
                            } else {
                                let n = word(k.min(v.len()));
                                (v[k.min(v.len())..][..n].iter().collect(), k + n)
                            };
                            if v.get(after) == Some(&'.') {
                                let k = self.known_or(&s, add)?;
                                o.push_str(&written(k, &sheet)?);
                                any = true;
                                i = after + 1;
                                continue;
                            }
                        }
                        _ => {}
                    }
                    o.extend(&v[i..=end]);
                    i = end + 1;
                    continue;
                }
                '[' => {
                    // `Table[Column]` is not a workbook.
                    let loose = !i.checked_sub(1).is_some_and(|k| v[k].is_alphanumeric() || matches!(v[k], '_' | '.' | '[' | '@' | ']'));
                    if let Some(close) = v[i..].iter().position(|c| *c == ']').map(|k| i + k).filter(|_| loose) {
                        let n = word(close + 1);
                        if n > 0 && v.get(close + 1 + n) == Some(&'!') {
                            let path: String = v[i + 1..close].iter().collect();
                            let sheet: String = v[close + 1..close + 1 + n].iter().collect();
                            let k = self.numbered(&path).map_or_else(|| self.known_or(&path, add), Ok)?;
                            o.push_str(&written(k, &sheet)?);
                            any = true;
                            i = close + n + 2;
                            continue;
                        }
                    }
                }
                _ => {}
            }
            o.push(v[i]);
            i += 1;
        }
        if i < v.len() {
            o.extend(&v[i..]);
        }
        Ok(any.then_some(o))
    }
    /// `[2]`: one of the list by its number.
    fn numbered(&self, t: &str) -> Option<usize> {
        let k = (!t.is_empty() && t.len() < 6 && t.bytes().all(|b| b.is_ascii_digit())).then(|| t.parse::<usize>().ok()?.checked_sub(1)).flatten()?;
        (k < self.list.len()).then_some(k)
    }
    fn known_or(&self, path: &str, add: &mut dyn FnMut(&str) -> Result<usize, String>) -> Result<usize, String> {
        let names = self.names.get_or_init(|| {
            let mut n = Names::default();
            for (k, b) in self.list.iter().enumerate().filter(|x| x.1.is_file) {
                n.paths.entry(paths::key_of_target(&b.target, self.folder.as_deref())).or_insert(k);
                n.names.entry(paths::shown(&b.target).1.to_lowercase()).and_modify(|x| *x = None).or_insert(Some(k));
            }
            n
        });
        let found = names.paths.get(&paths::key(path, self.folder.as_deref())).copied();
        // Only its name, and there is one with it in another folder.
        found.or_else(|| *names.names.get(&path.to_lowercase())?).map_or_else(|| add(path), Ok)
    }
    /// The list or its folder change: where each one is has to be looked for again.
    fn forget(&mut self) {
        self.names = OnceLock::new();
    }
    /// The workbook of that path, added to the list if it is not there.
    pub(crate) fn add(&mut self, path: &str) -> Result<usize, String> {
        if self.list.len() >= MAX_BOOKS {
            return Err("Este libro ya lee demasiados libros".into());
        }
        let target = paths::to_target(path, self.folder.as_deref())?;
        self.forget();
        self.list.push(Book { changed: true, moved: true, added: true, ..Book::new(target, true) });
        Ok(self.list.len() - 1)
    }
    /// Moves relative targets to another folder: the file is going to be there.
    pub(crate) fn place(&mut self, folder: &Path) {
        if self.folder.as_deref() == Some(folder) {
            return;
        }
        self.forget();
        if let Some(from) = &self.folder {
            for b in self.list.iter_mut().filter(|b| b.is_file) {
                if let Some(t) = paths::rebase(&b.target, from, folder) {
                    b.target = t;
                    (b.changed, b.moved) = (true, true);
                }
            }
        }
        self.folder = Some(folder.into());
    }
}
/// The sheet of a workbook as the file writes it.
fn written(k: usize, sheet: &str) -> Result<String, String> {
    if sheet.is_empty() || sheet.contains(['[', ']', ':', '*', '?', '/', '\\']) {
        return Err("Ese nombre de hoja no puede ser".into());
    }
    let q = quote_sheet(sheet);
    Ok(if q.starts_with('\'') { format!("'[{}]{}!", k + 1, &q[1..]) } else { format!("[{}]{q}!", k + 1) })
}

impl Workbook {
    /// Every formula with its place, those of the names too (without place).
    fn far_formulas(&self) -> impl Iterator<Item = (Option<crate::recalc::Pos>, String)> + '_ {
        let cells = self.sheets.iter().enumerate().flat_map(|(i, h)| {
            h.formulas
                .iter()
                .filter(|(_, _, x)| match x {
                    crate::Formula::Own(t) => t.contains('['),
                    crate::Formula::Shared(on) => h.bases.get(on).is_some_and(|b| b.2.contains('[')),
                })
                .filter_map(move |(f, c, _)| Some((Some((i, *f, *c as u32)), h.formula(*f, *c as u32)?)))
        });
        cells.chain(self.names.iter().filter(|n| n.formula.contains('[')).map(|n| (None, n.formula.clone())))
    }
    /// What the formulas read of other workbooks.
    fn far_places(&self) -> Places {
        let mut v = Places::default();
        self.far_formulas().for_each(|(_, f)| v.read(&f));
        v
    }
    /// Cells of each workbook of the list with some formula that names it, for the user.
    pub fn far_uses(&self) -> Vec<usize> {
        let mut n = vec![0; self.books.list.len()];
        for (_, f) in self.far_formulas() {
            for k in books_in(&f) {
                if let Some(x) = n.get_mut(k) {
                    *x += 1;
                }
            }
        }
        n
    }
    /// The places those new formulas read that neither are kept nor read by the ones there are.
    pub(crate) fn uncovered<'a>(&self, formulas: impl Iterator<Item = &'a str>) -> Vec<Place> {
        let mut new = Places::default();
        let mut left = MAX_LOOKED;
        // Only looked for if something is not kept.
        let read: OnceLock<HashMap<String, Index>> = OnceLock::new();
        for f in formulas {
            places(f, |k, sheet, r| {
                let kept = self.books.find(k, sheet).is_some_and(|h| {
                    let all = (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64;
                    h.known && all <= left && {
                        left -= all;
                        h.cells.in_range(r).count() as u64 == all
                    }
                });
                let read = || read.get_or_init(|| self.far_places().done().into_iter().map(|p| (place_key(p.book, &p.sheet), p.ranges)).collect());
                if !kept && !read().get(&place_key(k, sheet)).is_some_and(|x| x.covers(r)) {
                    new.add(k, sheet, r);
                }
            });
        }
        new.done()
    }
    /// The workbooks with cells that some formula reads and nobody has read yet.
    pub fn far_waiting(&self) -> Vec<usize> {
        let mut waiting = vec![false; self.books.list.len()];
        for p in if self.books.is_empty() { vec![] } else { self.far_places().done() } {
            let waits = |b: &Book| b.is_file && b.find(&p.sheet).map_or(b.sheets.is_empty(), |h| p.ranges.full || p.ranges.list.iter().any(|r| h.unknown(*r)));
            if self.books.list.get(p.book).is_some_and(waits) {
                waiting[p.book] = true;
            }
        }
        waiting.iter().enumerate().filter(|x| *x.1).map(|x| x.0).collect()
    }
    /// The workbooks that this typed formula names and nobody has read yet.
    pub fn books_typed(&self, t: &str) -> Vec<usize> {
        let Ok(Some(f)) = self.books.typed(t, &mut |_| Err(String::new())) else { return vec![] };
        let (mut v, named) = (self.far_waiting(), books_in(&f));
        v.retain(|k| named.contains(k));
        v
    }
    /// Where the file is, for the links that start from its folder.
    pub fn set_folder(&mut self, file: &Path) {
        if let Some(d) = std::path::absolute(file).ok().as_deref().and_then(Path::parent).filter(|d| self.books.folder.as_deref() != Some(d)) {
            let b = Arc::make_mut(&mut self.books);
            b.folder = Some(d.into());
            b.forget();
        }
    }
    pub(crate) fn miss(&mut self, v: Vec<Place>) {
        if v.is_empty() {
            return;
        }
        let books = Arc::make_mut(&mut self.books);
        for Place { book, sheet, ranges } in v {
            let Some(b) = books.list.get_mut(book).filter(|b| b.is_file) else { continue };
            let low = sheet.to_lowercase();
            let i = b.index.get(&low).copied().unwrap_or_else(|| {
                b.sheets.push(Far::new(&sheet, true));
                b.index.insert(low, b.sheets.len() - 1);
                b.changed = true;
                b.sheets.len() - 1
            });
            let h = &mut b.sheets[i];
            if h.known {
                h.missing.full |= ranges.full;
                h.missing.more(ranges.list);
            }
        }
    }
}

/// The workbooks that a file says it reads, with what it keeps of them.
pub(crate) fn read(q: &mut Package, workbook: &ooxml::xml::Node, rels: &ooxml::Relationships) -> Books {
    let folder = q.path.as_deref().map(Path::new).filter(|p| paths::from_root(p)).and_then(Path::parent).map(Path::to_path_buf);
    let mut books = Books { folder, ..Default::default() };
    let Some(refs) = workbook.child("externalReferences") else { return books };
    let (mut cells, mut bytes) = (MAX_KEPT, MAX_TEXT);
    let mut seen = HashSet::new();
    for r in refs.all_items("externalReference").take(MAX_BOOKS) {
        let part = r.rel("id").and_then(|i| rels.get(i)).filter(|r| !r.external).map(|r| r.target.clone()).unwrap_or_default();
        // The place counts even if there is nothing in it: the formulas go by number.
        let mut b = Book::new(String::new(), false);
        if !part.is_empty() && seen.insert(part.to_lowercase()) {
            let own = q.relationships(&part);
            // What was read before something broken stays.
            let _ = q.with_part(&part, |r| {
                read_part(&mut Reader::new(r)?, &mut b, &own, &mut cells, &mut bytes)
            });
        }
        books.list.push(b);
    }
    books
}
fn read_part(l: &mut Reader, b: &mut Book, rels: &ooxml::Relationships, cells: &mut usize, bytes: &mut usize) -> Result<(), Error> {
    let mut at: Option<usize> = None;
    let mut found: HashMap<usize, Cells> = HashMap::new();
    let r = loop {
        let ev = match l.next() {
            Ok(e) => e,
            Err(e) => break Err(e),
        };
        match ev {
            Ev::End => break Ok(()),
            Ev::Open => match l.name() {
                b"externalBook" => {
                    let id = l.attributes().find(|(k, _)| k.contains(&b':') && ooxml::xml::local(k) == b"id").map(|(_, v)| String::from_utf8_lossy(v).into_owned());
                    if let Some(r) = id.and_then(|i| rels.get(&i)).filter(|r| r.external && r.kind.starts_with("externalLinkPath") || r.kind.starts_with("xlExternalLinkPath")) {
                        (b.target, b.is_file) = (r.target.clone(), true);
                    }
                }
                b"sheetName" if b.sheets.len() < MAX_SHEETS => {
                    let n = l.attr("val").map(|v| v.into_owned()).unwrap_or_default();
                    b.sheets.push(Far::new(&n, false));
                }
                b"sheetData" => {
                    at = l.attr_num::<usize>("sheetId").filter(|i| *i < b.sheets.len());
                    let fails = matches!(l.attr_bool(b"refreshError"), Some(b"1" | b"true"));
                    if let Some(i) = at {
                        b.sheets[i].known = !fails;
                        found.entry(i).or_default();
                    }
                }
                b"cell" => {
                    let p = l.attr("r").and_then(|r| crate::cell_ref(&r));
                    let kind = l.attr("t").map(|t| t.into_owned()).unwrap_or_default();
                    let t = match l.text_until_end() {
                        Ok(t) => t,
                        Err(e) => break Err(e),
                    };
                    let (Some(p), Some(i)) = (p, at) else { continue };
                    if *cells == 0 || t.len() > *bytes {
                        // Not all of it: what is missing is not empty.
                        b.sheets.iter_mut().for_each(|h| h.known = false);
                        break Err(Error::Large);
                    }
                    *cells -= 1;
                    *bytes -= t.len();
                    let v = match &*kind {
                        "" | "n" => t.trim().parse::<f64>().ok().filter(|x| x.is_finite()).map(Value::Num),
                        "b" => Some(Value::Log(matches!(t.trim(), "1" | "true"))),
                        "e" => crate::ERRORS.iter().position(|e| e.0 == t.trim()).map(|e| Value::Error(e as u8)),
                        _ => Some(Value::Txt(t)),
                    };
                    if let (Some(v), Some(to)) = (v, found.get_mut(&i)) {
                        to.push((p.0, p.1, v));
                    }
                }
                _ => {}
            },
            _ => {}
        }
    };
    for (i, v) in found {
        let n = b.sheets[i].name.clone();
        b.sheets[i].cells = Arc::new(sheet_of(&n, v));
    }
    let v = std::mem::take(&mut b.sheets);
    b.set_sheets(v);
    r
}

/// Another workbook as it has been read, cut down to the cells that the formulas ask for.
pub struct Asked(Vec<Place>);
impl Workbook {
    /// What the formulas read of workbook `k`, to look for it in its file.
    pub fn asked_of(&self, k: usize) -> Asked {
        let mut v = self.far_places();
        for h in self.books.list.get(k).into_iter().flat_map(|b| &b.sheets) {
            h.missing.list.iter().for_each(|r| v.add(k, &h.name, *r));
        }
        v.v.retain(|x| x.0 == k);
        Asked(v.done())
    }
}
impl Asked {
    /// Takes those cells from the workbook. Its own links are not followed: what counts is the
    /// value it was saved with.
    pub fn take(&self, l: &Workbook) -> Result<Taken, String> {
        if l.sheets.iter().any(|h| h.truncated) {
            return Err("no se pudo leer entero".into());
        }
        let (mut cells, mut bytes, mut work) = (MAX_KEPT, MAX_TEXT, crate::recalc::MAX_WORK);
        let mut t = Taken { sheets: vec![], lost: vec![], names: l.sheets.iter().map(|h| h.name.clone()).collect(), asked: self.0.iter().map(|p| (p.sheet.to_lowercase(), p.ranges.clone())).collect() };
        if self.0.iter().any(|p| p.ranges.full) {
            return Err("son demasiadas celdas".into());
        }
        for Place { sheet: name, ranges, .. } in &self.0 {
            let ranges = &ranges.list;
            let Some(i) = l.sheet_index(name) else {
                t.lost.push(name.clone());
                continue;
            };
            let h = &l.sheets[i];
            let mut seen: HashSet<(u32, u32)> = HashSet::new();
            let mut far = Far::new(&h.name, true);
            let mut v: Cells = vec![];
            let mut unknown = vec![];
            for (f, c) in ranges.iter().flat_map(|r| h.in_range(*r)) {
                let c = c.col as u32;
                work = work.checked_sub(1).ok_or("son demasiadas celdas")?;
                if ranges.len() > 1 && !seen.insert((f, c)) {
                    continue;
                }
                // One that could not be computed is not known.
                if h.no_value.contains(&(f, c)) {
                    unknown.push(Range::single(f, c));
                    continue;
                }
                let x = cell_value(l, h, f, c);
                if x == Value::Empty {
                    continue;
                }
                cells = cells.checked_sub(1).ok_or("son demasiadas celdas")?;
                if let Value::Txt(t) = &x {
                    bytes = bytes.checked_sub(t.len()).ok_or("son demasiadas celdas")?;
                }
                v.push((f, c, x));
            }
            debug_assert!(v.iter().all(|x| x.0 < MAX_ROWS && x.1 < MAX_COLS));
            far.missing.more(unknown);
            far.cells = Arc::new(sheet_of(&h.name, v));
            t.sheets.push(far);
        }
        Ok(t)
    }
}
