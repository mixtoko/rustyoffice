//! Mail merge: `MERGEFIELD` fields, the data table and one copy of the document per record.
//!
//! Generation works on the XML: the template is written once with markers in place of each
//! field and then each record only pastes pieces of text. So 500 letters take as long as it takes
//! to write them, without parsing anything again.
use crate::*;
use ooxml::tree::{escape, insert, Tree, Elem, Child};
use ooxml::Package;
use ooxml::condition::{self, Condition};
use crate::fields::{days, format_date};
use crate::table_formula::{format_number, parse_number_in};
use ooxml::word_fields::words;
pub use ooxml::word_fields::merge_instruction as instruction;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const MAX_RECORDS: usize = 100_000;
pub const MAX_FIELDS: usize = 256;
/// Maximum size of the texts of a data table.
const MAX_TEXT: usize = 256 << 20;
/// Maximum size of the generated document.
const MAX_OUTPUT: usize = 1 << 30;
/// Markers in the template XML: private-use characters that do not appear in a normal document.
const FIELD: char = '\u{E000}';
const FIELD_END: char = '\u{E001}';
const ID: char = '\u{E002}';
const BODY: char = '\u{E003}';
/// Around the paragraphs of a cell that go if they are empty.
const OPTIONAL: char = '\u{E004}';
/// Around a cell with `NEXT`; its empty version comes first.
const CELL: char = '\u{E005}';
/// Around the number of a chain of text boxes.
const LINK: char = '\u{E006}';
/// Around the number of something that each copy has of its own: see [`own`].
const OWN: char = '\u{E007}';
/// Around what is only in the copies after the first one.
const LATER: char = '\u{E008}';
const RESERVED: [char; 9] = [FIELD, FIELD_END, ID, BODY, OPTIONAL, CELL, LINK, OWN, LATER];
#[path = "merge_own.rs"]
mod own;
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

// ---------- Data ----------

/// Data table: field names and one text per cell.
#[derive(Clone, Debug, Default)]
pub struct Data {
    pub fields: Vec<String>,
    /// All cells in a row, row by row: a single allocation even if there are thousands.
    text: String,
    end: Vec<u32>,
    /// Not everything fitted and it was cut.
    pub cut: bool,
}
/// Name for comparing: Word changes the spaces of headers into underscores.
pub fn key(s: &str) -> String {
    s.trim().chars().map(|c| if c.is_whitespace() { '_' } else { c }).flat_map(char::to_lowercase).collect()
}
impl Data {
    /// The first row with something gives the names; empty rows do not count.
    pub fn new_ones(rows: impl IntoIterator<Item = Vec<String>>) -> Data {
        let mut d = Data::default();
        let mut rows = rows.into_iter().filter(|f| f.iter().any(|c| !c.trim().is_empty()));
        let Some(header) = rows.next() else { return d };
        let n = header.iter().rposition(|c| !c.trim().is_empty()).map_or(0, |i| i + 1).min(MAX_FIELDS);
        d.cut = header.len() > MAX_FIELDS && header[MAX_FIELDS..].iter().any(|c| !c.trim().is_empty());
        for (i, c) in header.into_iter().take(n).enumerate() {
            let c: String = c.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(100).collect();
            let mut name = if c.is_empty() { format!("{}{}", ooxml::word("Campo"), i + 1) } else { c };
            let base = name.clone();
            let mut k = 2;
            while d.fields.iter().any(|x| key(x) == key(&name)) {
                name = format!("{base} {k}");
                k += 1;
            }
            d.fields.push(name);
        }
        for f in rows {
            if d.rows() >= MAX_RECORDS || d.text.len() > MAX_TEXT {
                d.cut = true;
                break;
            }
            let mut f = f.into_iter();
            for _ in 0..n {
                let c = f.next().unwrap_or_default();
                d.text.push_str(&c);
                d.end.push(d.text.len() as u32);
            }
        }
        d
    }
    pub fn rows(&self) -> usize {
        if self.fields.is_empty() { 0 } else { self.end.len() / self.fields.len() }
    }
    pub fn cell(&self, f: usize, c: usize) -> &str {
        let i = f * self.fields.len() + c;
        if c >= self.fields.len() {
            return "";
        }
        let a = if i == 0 { 0 } else { self.end.get(i - 1).copied().unwrap_or(0) as usize };
        self.end.get(i).and_then(|b| self.text.get(a..*b as usize)).unwrap_or("")
    }
    /// Column of a field by its name, ignoring case and treating spaces as underscores.
    pub fn column(&self, name: &str) -> Option<usize> {
        let k = key(name);
        self.fields.iter().position(|c| key(c) == k)
    }
}

// ---------- Fields ----------

/// Merge field, read from its instructions.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Field {
    pub name: String,
    /// Text before and after the value if it is not empty (`\b` and `\f`).
    pub before: String,
    pub after: String,
    /// `\* Upper`, `Lower`, `FirstCap` or `Caps`.
    pub shift: Case,
    /// How a number is written (`\\#`).
    pub picture: Option<String>,
    /// How a date is written (`\\@`).
    pub date: Option<String>,
    /// It is `NEXT` and shows nothing: what follows belongs to the next record.
    pub next: bool,
    /// It is an `IF` with merge fields inside, and gives one of its two texts.
    pub condition: Option<Box<Condition>>,
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Case {
    #[default]
    Equals,
    Upper,
    Lowercase,
    First,
    Words,
}
/// Reads an `IF`, with its nested fields between marks, if it depends on the data or on what the
/// document keeps. Any other stays as it is.
fn parse_condition(instr: &str) -> Option<Field> {
    let c = condition::parse(instr)?;
    let mut alive = false;
    c.each_field(&mut |i| alive |= parse_field(i).is_some_and(|f| !f.next) || matches!(crate::fields::parse(i), Some(crate::fields::LiveField::Property(_) | crate::fields::LiveField::Variable { .. })));
    alive.then(|| Field { condition: Some(Box::new(c)), ..Default::default() })
}
/// Reads `MERGEFIELD Name \b "Sr. " \* Upper`, or `NEXT`. `None` if it is another field.
pub fn parse_field(instr: &str) -> Option<Field> {
    let v = words(instr);
    if v.first()?.eq_ignore_ascii_case("NEXT") {
        return Some(Field { next: true, ..Default::default() });
    }
    if !v.first()?.eq_ignore_ascii_case("MERGEFIELD") {
        return None;
    }
    let name = v.get(1).filter(|n| !n.starts_with('\\'))?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    let mut c = Field { name, ..Default::default() };
    let mut i = 2;
    while i < v.len() {
        let next = v.get(i + 1).cloned().unwrap_or_default();
        match v[i].to_ascii_lowercase().as_str() {
            "\\b" => c.before = next,
            "\\f" => c.after = next,
            "\\*" => {
                c.shift = match next.to_ascii_lowercase().as_str() {
                    "upper" => Case::Upper,
                    "lower" => Case::Lowercase,
                    "firstcap" => Case::First,
                    "caps" => Case::Words,
                    _ => c.shift,
                }
            }
            "\\#" => c.picture = Some(next).filter(|p| p.contains(['0', '#']) && p.len() <= 60),
            "\\@" => c.date = Some(next).filter(|p| !p.is_empty() && p.len() <= 60),
            _ => {
                i += 1;
                continue;
            }
        }
        i += 2;
    }
    Some(c)
}
/// The seconds from 1970 of a date as a sheet shows it: `2027-01-15`, or with the day and the
/// month in the order of the interface.
pub(crate) fn date_in(v: &str) -> Option<i64> {
    let mut p = v.trim().split(['/', '-', '.']).map(|x| if x.bytes().all(|c| c.is_ascii_digit()) { x.parse::<i64>().ok().map(|n| (n, x.len())) } else { None });
    let (a, b, c) = (p.next()??, p.next()??, p.next()??);
    if p.next().is_some() {
        return None;
    }
    let (y, m, d) = match (a.1, c.1) {
        (4, 1..=2) => (a.0, b.0, c.0),
        (1..=2, 4) if ooxml::regional::current().day_first => (c.0, b.0, a.0),
        (1..=2, 4) => (c.0, a.0, b.0),
        _ => return None,
    };
    let known = (1..=12).contains(&m) && (1..=31).contains(&d);
    known.then(|| days(y, m, d)).flatten().map(|x| x * 86_400)
}
impl Case {
    /// A text with these letters.
    pub(crate) fn of(self, v: &str) -> String {
        match self {
            Case::Equals => v.to_string(),
            Case::Upper => v.to_uppercase(),
            Case::Lowercase => v.to_lowercase(),
            Case::First => {
                let mut c = v.chars();
                c.next().map(|p| p.to_uppercase().chain(c).collect()).unwrap_or_default()
            }
            Case::Words => {
                let mut o = String::with_capacity(v.len());
                let mut fresh = true;
                for c in v.chars() {
                    if fresh && c.is_alphabetic() {
                        o.extend(c.to_uppercase());
                    } else {
                        o.push(c);
                    }
                    fresh = c.is_whitespace() || c == '-';
                }
                o
            }
        }
    }
}
/// What a field without data shows.
pub fn label(name: &str) -> String {
    format!("«{name}»")
}
impl Field {
    /// Text shown with the value of the cell.
    pub fn value(&self, v: &str) -> String {
        if v.is_empty() {
            return String::new();
        }
        // The data come as the sheet shows them, in the language of the interface.
        let decimal = ooxml::regional::current().decimal;
        let number = self.picture.as_deref().and_then(|p| Some(format_number(parse_number_in(v, decimal)?, Some(p), decimal == ',')));
        let date = self.date.as_deref().and_then(|p| Some(format_date(date_in(v)?, p, ooxml::regional::current().code)));
        let v = number.or(date).unwrap_or_else(|| v.to_string());
        format!("{}{}{}", self.before, self.shift.of(&v), self.after)
    }
    /// Value of record `row`; empty if the data does not have that field.
    pub fn value_in(&self, d: &Data, row: usize) -> String {
        if self.next {
            return String::new();
        }
        if let Some(c) = &self.condition {
            return c.evaluate(&|i| parse_field(i).map(|f| f.value_in(d, row)));
        }
        d.column(&self.name).map(|c| self.value(d.cell(row, c))).unwrap_or_default()
    }
    /// Names of the data it uses: its own, or those of its condition.
    fn names(&self, f: &mut dyn FnMut(&str)) {
        match &self.condition {
            Some(c) => c.each_field(&mut |i| {
                if let Some(x) = parse_field(i).filter(|x| !x.next) {
                    f(&x.name)
                }
            }),
            None if !self.next => f(&self.name),
            None => {}
        }
    }
}

/// Gives the conditions what the document keeps now, which may not be what their fields showed.
pub(crate) fn refresh_conditions<'a>(v: impl Iterator<Item = &'a mut Field>, own: crate::fields::Custom) {
    let d = crate::fields::FieldData { custom: own.into(), ..Default::default() };
    for c in v.filter_map(|f| f.condition.as_mut()) {
        c.refresh(&|i| d.of(i, ooxml::regional::current().code));
    }
}

/// Merge field as shown: paragraph and the stretch of its text (`Paragraph::logical`) it takes.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldView {
    pub p: u32,
    pub a: u32,
    pub b: u32,
    pub field: Field,
    /// How many `NEXT` there are before it: which record after the current one it shows.
    pub ahead: u32,
}

/// A field in the XML of a paragraph.
pub(crate) struct XmlField {
    pub field: Field,
    /// Element that starts it: the `fldSimple` or the run with the begin mark.
    pub first: u32,
    /// What has to be removed to replace it with its value, besides the first one.
    pub rest: Vec<u32>,
    /// Texts of its result, what is shown.
    pub texts: Vec<u32>,
    /// Format of the result.
    pub rpr: Option<Elem>,
}
/// Merge fields of a paragraph, in order. Those inside other fields do not count.
pub(crate) fn xml_fields(p: &Elem) -> Vec<XmlField> {
    struct Open {
        instr: String,
        result: bool,
        /// What it shows, which is part of the instruction it is in.
        shown: String,
        /// Only the outer one, if it is a merge field.
        xml: Option<XmlField>,
    }
    struct Est {
        v: Vec<XmlField>,
        stack: Vec<Open>,
    }
    fn close(z: &mut Est) {
        let Some(a) = z.stack.pop() else { return };
        if let Some(o) = z.stack.last_mut() {
            if o.result {
                o.shown.push_str(&a.shown);
            } else if o.instr.len() + a.instr.len() + a.shown.len() < condition::MAX_INSTRUCTION {
                o.instr.push_str(&condition::nested(&a.instr, &a.shown));
            } else {
                // Too long to be read: it stays as it is.
                o.instr = "?".repeat(condition::MAX_INSTRUCTION + 1);
            }
        } else if let (Some(mut x), Some(c)) = (a.xml, parse_condition(&a.instr).or_else(|| parse_field(&condition::without_nested(&a.instr)))) {
            x.field = c;
            z.v.push(x);
        }
    }
    fn run(r: &Elem, z: &mut Est) {
        let rpr = r.child("rPr");
        if let Some(c) = z.stack.first_mut().and_then(|a| a.xml.as_mut()) {
            if c.first != r.id && !c.rest.contains(&r.id) {
                c.rest.push(r.id);
            }
        }
        for y in r.elems() {
            match y.local() {
                "fldChar" => match y.attr("fldCharType").as_deref() {
                    Some("begin") if z.stack.len() < 20 => {
                        let xml = z.stack.is_empty().then(|| XmlField { field: Field::default(), first: r.id, rest: vec![], texts: vec![], rpr: rpr.cloned() });
                        z.stack.push(Open { instr: String::new(), result: false, shown: String::new(), xml });
                    }
                    Some("separate") => {
                        if let Some(a) = z.stack.last_mut() {
                            a.result = true;
                        }
                    }
                    Some("end") => {
                        close(z);
                    }
                    _ => {}
                },
                "instrText" => {
                    if let Some(a) = z.stack.last_mut().filter(|a| !a.result && a.instr.len() < condition::MAX_INSTRUCTION) {
                        a.instr.push_str(&condition::unmarked(&y.text()));
                    }
                }
                "t" if z.stack.last().is_some_and(|a| a.result) => {
                    if let Some(a) = z.stack.last_mut().filter(|a| a.xml.is_none() && a.shown.len() < condition::MAX_INSTRUCTION) {
                        a.shown.push_str(&y.text());
                    }
                    // Those of a field in the result of another are part of it.
                    if z.stack.iter().all(|a| a.result) {
                        if let Some(c) = z.stack[0].xml.as_mut() {
                            if c.texts.is_empty() {
                                c.rpr = rpr.cloned();
                            }
                            c.texts.push(y.id);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    fn inspect(e: &Elem, z: &mut Est) {
        for x in e.elems() {
            match x.local() {
                "pPr" | "rPr" | "txbxContent" | "drawing" | "pict" | "object" | "del" | "moveFrom" => {}
                "fldSimple" if z.stack.is_empty() => {
                    let Some(c) = x.attr("instr").and_then(|i| parse_field(&i)) else {
                        inspect(x, z);
                        continue;
                    };
                    let mut k = XmlField { field: c, first: x.id, rest: vec![], texts: vec![], rpr: None };
                    x.walk(&mut |y| {
                        if y.is("t") {
                            k.texts.push(y.id)
                        }
                        if y.is("rPr") && k.rpr.is_none() {
                            k.rpr = Some(y.clone())
                        }
                    });
                    z.v.push(k);
                }
                // One inside another: it goes with it.
                "fldSimple" if z.stack.len() < 20 => {
                    if let Some(c) = z.stack.first_mut().and_then(|a| a.xml.as_mut()) {
                        c.rest.push(x.id);
                    }
                    z.stack.push(Open { instr: condition::unmarked(&x.attr("instr").unwrap_or_default()), result: true, shown: String::new(), xml: None });
                    inspect(x, z);
                    close(z);
                }
                "r" => run(x, z),
                _ => inspect(x, z),
            }
        }
    }
    let mut z = Est { v: vec![], stack: vec![] };
    inspect(p, &mut z);
    z.v
}

/// Replaces pieces of the text of a paragraph, in bytes of `logical`, with others. Sorted and not
/// overlapping. Used for the preview: the resulting paragraph is not edited.
pub fn substitute(p: &Paragraph, changes: &[(u32, u32, String)]) -> Paragraph {
    let mut v: Vec<Run> = Vec::with_capacity(p.chunks.len() + changes.len());
    let (mut pos, mut k) = (0u32, 0usize);
    for t in &p.chunks {
        let (a, b) = (pos, pos + t.content.len() as u32);
        pos = b;
        let mut i = a;
        while i < b {
            while k < changes.len() && changes[k].1 <= i {
                // One that shows nothing now, such as a condition.
                if changes[k].0 == changes[k].1 {
                    value(&mut v, &t.prop, &changes[k].2);
                }
                k += 1;
            }
            let until = match changes.get(k) {
                Some(c) if c.0 <= i => {
                    // Inside a field: its value goes once, with the format of its start.
                    if c.0 == i {
                        value(&mut v, &t.prop, &c.2);
                    }
                    i = c.1.min(b);
                    continue;
                }
                Some(c) => c.0.min(b),
                None => b,
            };
            match &t.content {
                RunContent::Text(s) => {
                    if let Some(x) = s.get((i - a) as usize..(until - a) as usize).filter(|x| !x.is_empty()) {
                        v.push(Run { prop: t.prop.clone(), content: RunContent::Text(x.to_string()) });
                    }
                }
                _ => v.push(t.clone()),
            }
            i = until;
        }
    }
    for c in changes[k..].iter().filter(|c| c.0 == c.1) {
        value(&mut v, p.chunks.last().map_or(&p.end, |t| &t.prop), &c.2);
    }
    Paragraph { chunks: v, fonts: vec![], ..p.clone() }
}

/// A value as runs: line breaks and tabs inside a cell show too.
fn value(v: &mut Vec<Run>, prop: &Arc<PropC>, s: &str) {
    for (i, l) in s.split('\n').enumerate() {
        if i > 0 {
            v.push(Run { prop: prop.clone(), content: RunContent::LineBreak });
        }
        for (j, x) in l.split('\t').enumerate() {
            if j > 0 {
                v.push(Run { prop: prop.clone(), content: RunContent::Tab });
            }
            if !x.is_empty() {
                v.push(Run { prop: prop.clone(), content: RunContent::Text(x.replace('\r', "")) });
            }
        }
    }
}
/// Whether a paragraph has only fields and none gives anything with these changes: the merged
/// document does not have it, so that an address has no empty lines.
pub fn comes_out_empty(p: &Paragraph, changes: &std::collections::HashMap<u32, Vec<(u32, u32, String)>>) -> bool {
    let Some(v) = c_of(changes, p.id).filter(|v| !v.is_empty() && v.iter().all(|x| x.2.is_empty())) else { return false };
    let t = p.logical();
    let mut end = 0;
    let mut only = true;
    for (a, b) in v.iter().map(|x| (x.0 as usize, x.1 as usize)).chain([(t.len(), t.len())]) {
        only &= t.get(end..a.max(end)).is_some_and(|s| s.chars().all(|c| c.is_whitespace() && !c.is_control()));
        end = end.max(b);
    }
    only
}
/// Replaces the fields in the paragraphs of some blocks, tables and text boxes included.
/// `changes` is keyed by paragraph id, as in `substitute`.
pub fn replace_blocks(b: &mut [Block], changes: &std::collections::HashMap<u32, Vec<(u32, u32, String)>>) {
    fn drawing(d: &mut Drawing, c: &std::collections::HashMap<u32, Vec<(u32, u32, String)>>) {
        match d {
            Drawing::Rect { blocks, .. } => replace_blocks(blocks, c),
            Drawing::Turned(d, _) | Drawing::Grows(d) | Drawing::Placed(d, ..) => drawing(d, c),
            Drawing::Group(v) => v.iter_mut().for_each(|x| drawing(&mut x.1, c)),
            _ => {}
        }
    }
    for x in b {
        match x {
            Block::Paragraph(p) => {
                if let Some(v) = c_of(changes, p.id) {
                    *p = substitute(p, v);
                }
                for t in &mut p.chunks {
                    if let RunContent::Object(o) = &mut t.content {
                        if matches!(o.drawing, Drawing::Rect { .. } | Drawing::Turned(..) | Drawing::Grows(_) | Drawing::Group(_) | Drawing::Placed(..)) {
                            drawing(&mut Arc::make_mut(o).drawing, changes);
                        }
                    }
                }
            }
            Block::Table(t) => t.rows.iter_mut().flat_map(|f| &mut f.cells).for_each(|c| {
                // As in the merged document, the last one stays.
                let last = c.blocks.iter().rposition(|b| matches!(b, Block::Paragraph(_))).unwrap_or(0);
                let mut i = 0..;
                c.blocks.retain(|b| i.next() >= Some(last) || !matches!(b, Block::Paragraph(p) if comes_out_empty(p, changes)));
                replace_blocks(&mut c.blocks, changes);
            }),
        }
    }
}
fn c_of(c: &std::collections::HashMap<u32, Vec<(u32, u32, String)>>, id: u32) -> Option<&[(u32, u32, String)]> {
    c.get(&id).map(|v| v.as_slice()).filter(|_| id != 0)
}

// ---------- Data source in the settings ----------

/// Data file linked to the document, saved as Word saves it. The one that a document says comes from whoever wrote
/// it: its path is not to be touched, not even to see if it is there, before checking `read_target` and asking.
#[derive(Clone, Debug, PartialEq)]
pub struct Origin {
    pub path: PathBuf,
    /// Sheet, in a workbook.
    pub sheet: Option<String>,
}
fn settings(q: &mut Package, part: &str) -> Option<String> {
    q.relationships(part).into_values().find(|r| r.kind == "settings" && !r.external).map(|r| r.target)
}
/// A drive of Windows and its folder: `C:\x` or `C:/x`.
fn has_drive(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'/' | b'\\')
}
fn to_url(p: &Path) -> String {
    let s = p.to_string_lossy();
    // `file:///C:/x` and `file://server/x`, as Windows writes them.
    let (mut o, s) = match (has_drive(&s), s.strip_prefix("\\\\")) {
        (true, _) => (format!("file:///{}", &s[..2]), s[2..].replace('\\', "/")),
        (_, Some(r)) => ("file://".to_string(), r.replace('\\', "/")),
        _ => ("file://".to_string(), s.to_string()),
    };
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            o.push(b as char);
        } else {
            o += &format!("%{b:02X}");
        }
    }
    o
}
fn decoded(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |k: usize| b.get(k).and_then(|c| (*c as char).to_digit(16));
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(x), Some(y)) => {
                o.push((x * 16 + y) as u8);
                i += 3;
            }
            (c, _, _) => {
                o.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(o).ok()
}
fn from_url(u: &str) -> Option<PathBuf> {
    let s = match u.strip_prefix("file://") {
        Some(r) => {
            let r = decoded(r.strip_prefix("localhost").unwrap_or(r))?;
            match r.strip_prefix('/') {
                Some(d) if has_drive(d) => d.to_string(),
                // Another computer.
                _ if !r.is_empty() && !r.starts_with('/') && !has_drive(&r) => format!("//{r}"),
                _ => r,
            }
        }
        None => decoded(u)?,
    };
    (!s.is_empty()).then(|| PathBuf::from(s))
}
/// A path that is not an address, written so that it is read as it is.
fn as_target(s: &str) -> String {
    if s.get(..5).is_some_and(|x| x.eq_ignore_ascii_case("file:")) { s.to_string() } else { s.replace('%', "%25").replace('#', "%23") }
}
/// What the document says of where its data are, to be checked before touching anything, and the sheet.
pub fn read_target(q: &mut Package, part: &str) -> Option<(String, Option<String>)> {
    let s = settings(q, part)?;
    let n = q.xml(&s).ok()?;
    let m = n.child("mailMerge")?;
    let val = |k: &str| m.child(k).and_then(|x| x.attr("val")).map(str::to_string);
    let rel = m.child("dataSource").and_then(|d| d.rel("id")).and_then(|i| q.relationships(&s).remove(i)).map(|r| r.target);
    let query = val("query").unwrap_or_default();
    let connection = val("connectString").unwrap_or_default();
    let good = |t: &String| from_url(t).is_some();
    let target = rel
        .filter(good)
        .or_else(|| connection.split(';').find_map(|x| x.trim().strip_prefix("Data Source=")).map(as_target).filter(good))
        .or_else(|| query.split_once(" FROM ").map(|x| x.1.trim().trim_matches('`')).filter(|x| !x.ends_with('$')).map(as_target).filter(good))?;
    // Up to 0.14.1 a path of Windows was written as if its drive were a computer: `file://C%3A%5Cx`.
    let target = match target.strip_prefix("file://").and_then(decoded).filter(|r| has_drive(r)) {
        Some(_) => format!("file:///{}", &target[7..]),
        None => target,
    };
    // SELECT * FROM `Sheet1$`
    let sheet = query.split_once('`').and_then(|x| x.1.split_once('`')).map(|x| x.0.trim_end_matches('$').to_string()).filter(|h| !h.is_empty());
    Some((target, sheet))
}
/// The data source the document has saved, if it is a mail merge main document.
pub fn read_source(q: &mut Package, part: &str) -> Option<Origin> {
    let (target, sheet) = read_target(q, part)?;
    Some(Origin { path: from_url(&target)?, sheet })
}
/// Order of the settings that can go before `mailMerge`.
const BEFORE_MAILMERGE: &[&str] = &[
    "writeProtection", "view", "zoom", "removePersonalInformation", "removeDateAndTime", "doNotDisplayPageBoundaries", "displayBackgroundShape", "printPostScriptOverText",
    "printFractionalCharacterWidth", "printFormsData", "embedTrueTypeFonts", "embedSystemFonts", "saveSubsetFonts", "saveFormsData", "mirrorMargins", "alignBordersAndEdges",
    "bordersDoNotSurroundHeader", "bordersDoNotSurroundFooter", "gutterAtTop", "hideSpellingErrors", "hideGrammaticalErrors", "activeWritingStyle", "proofState", "formsDesign",
    "attachedTemplate", "linkStyles", "stylePaneFormatFilter", "stylePaneSortMethod", "documentType", "mailMerge",
];
/// Saves or removes the data source in the document settings.
pub fn set_source(q: &mut Package, part: &str, o: Option<&Origin>) -> Result<(), Error> {
    let s = match settings(q, part) {
        Some(s) => s,
        None if o.is_none() => return Ok(()),
        None => {
            let dir = part.rsplit_once('/').map_or("word", |d| d.0);
            let s = format!("{dir}/settings.xml");
            let x = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:settings xmlns:w=\"{W}\" xmlns:r=\"{R}\"/>");
            ooxml::parts::add_part(q, part, &s, x.into_bytes(), "settings", "application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml")?;
            s
        }
    };
    let rels = ooxml::parts::rels_path(&s);
    let mut id = None;
    if q.exists(&rels) || o.is_some() {
        if !q.exists(&rels) {
            q.set(&rels, b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>".to_vec());
        }
        id = ooxml::parts::edit(q, &rels, |a| {
            a.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Type").is_some_and(|t| t.ends_with("/mailMergeSource"))));
            let Some(o) = o else { return Ok(None) };
            let used = ooxml::parts::used_ids(&a.root);
            let id = (1..).map(|i| format!("rId{i}")).find(|i| !used.contains(i)).unwrap_or_default();
            let pre = a.root.prefix().to_string();
            let mut e = a.new(&if pre.is_empty() { "Relationship".into() } else { format!("{pre}:Relationship") });
            e.set_attr("Id", &id);
            e.set_attr("Type", &format!("{R}/mailMergeSource"));
            e.set_attr("Target", &to_url(&o.path));
            e.set_attr("TargetMode", "External");
            a.root.children.push(Child::E(e));
            Ok(Some(id))
        })?;
    }
    ooxml::parts::edit(q, &s, |a| {
        a.root.remove("mailMerge");
        let (Some(o), Some(id)) = (o, &id) else { return Ok(()) };
        let csv = o.path.extension().is_some_and(|e| matches!(e.to_ascii_lowercase().to_str(), Some("csv" | "tsv" | "txt")));
        let path = o.path.to_string_lossy();
        let query = match (&o.sheet, csv) {
            (Some(h), false) => format!("SELECT * FROM `{h}$`"),
            _ => format!("SELECT * FROM {path}"),
        };
        let connection = if csv { String::new() } else { format!("<w:connectString w:val=\"{}\"/>", escape(&format!("Provider=Microsoft.ACE.OLEDB.12.0;User ID=Admin;Data Source={path};Mode=Read;Extended Properties=\"HDR=YES;IMEX=1;\";"))) };
        let x = format!(
            "<w:mailMerge><w:mainDocumentType w:val=\"formLetters\"/><w:linkToQuery/><w:dataType w:val=\"{}\"/>{connection}<w:query w:val=\"{}\"/><w:dataSource xmlns:r=\"{R}\" r:id=\"{id}\"/></w:mailMerge>",
            if csv { "textFile" } else { "native" },
            escape(&query)
        );
        let pre = a.root.prefix().to_string();
        let x = if pre == "w" || pre.is_empty() { x } else { x.replace("<w:", &format!("<{pre}:")).replace(" w:", &format!(" {pre}:")) };
        let e = a.from_text(&x);
        insert(&mut a.root, e, BEFORE_MAILMERGE);
        Ok(())
    })
}

// ---------- Generate ----------

#[derive(Clone, Debug)]
enum Piece {
    Xml(String),
    Field(usize),
    /// Unique identifier of a drawing.
    Id,
    /// Number of a chain of linked text boxes, which each copy has of its own.
    Link(usize),
    /// Paragraph of a cell with only fields: it goes if they all come out empty.
    Optional(Vec<Piece>),
    /// Number of a note, a list, a header or a footer of the copy.
    Own(own::What, usize),
    /// What the first copy does not have.
    Later(Vec<Piece>),
    /// Cell that starts another record, and what it is when there are no more.
    Cell(Vec<Piece>, String),
}
/// A block of the body. A paragraph that only has fields is `optional`: if they all come out
/// empty, it is removed (as Word does with addresses).
#[derive(Clone, Debug)]
struct Block2 {
    pieces: Vec<Piece>,
    optional: bool,
}
/// The record being written; `NEXT` moves it.
#[derive(Clone, Copy)]
struct Cursor<'a> {
    data: &'a Data,
    /// Column of each field.
    cols: &'a [Option<usize>],
    /// The same for the names used in conditions.
    names: &'a HashMap<String, Option<usize>>,
    rows: &'a [usize],
    at: usize,
    /// Number of the first chain of text boxes of the copy.
    links: usize,
    /// Which copy it is, from 0.
    copy: usize,
}
impl Cursor<'_> {
    /// What a field gives here.
    fn value(&mut self, fields: &[Field], k: usize) -> String {
        let Some(c) = fields.get(k) else { return String::new() };
        if c.next {
            self.at += 1;
            return String::new();
        }
        if let Some(x) = &c.condition {
            let row = self.rows.get(self.at);
            return x.evaluate(&|i| {
                let f = parse_field(i)?;
                let col = self.names.get(&f.name).copied().flatten();
                Some(col.zip(row).map(|(c, r)| f.value(self.data.cell(*r, c))).unwrap_or_default())
            });
        }
        match (self.cols.get(k).copied().flatten(), self.rows.get(self.at)) {
            (Some(col), Some(row)) => c.value(self.data.cell(*row, col)),
            _ => String::new(),
        }
    }
    /// Whether all the fields of a line are empty, and the record after it.
    fn empty(mut self, fields: &[Field], v: &[Piece]) -> (bool, usize) {
        let mut empty = true;
        for p in v {
            if let Piece::Field(k) = p {
                empty &= self.value(fields, *k).is_empty();
            }
        }
        (empty, self.at)
    }
}
/// Main document prepared to generate copies.
#[derive(Clone, Debug)]
pub struct Template {
    package: Arc<Vec<u8>>,
    part: String,
    pre: String,
    /// Fields that appear in the body, in the order of the markers.
    pub fields: Vec<Field>,
    before: String,
    body: Vec<Block2>,
    /// The last paragraph as is, and with the section break that separates one copy from the next.
    end: Vec<Block2>,
    break_end: Vec<Block2>,
    after: Vec<Piece>,
    /// Chains of text boxes in the body.
    links: usize,
    /// `NEXT` fields in the body.
    nexts: usize,
    own: own::Own,
}
/// Removes what cannot be repeated in each copy and puts markers in the drawing identifiers.
fn clear(e: &mut Elem) {
    e.children.retain(|h| {
        !matches!(h, Child::E(x) if matches!(x.local(), "bookmarkStart" | "bookmarkEnd" | "commentRangeStart" | "commentRangeEnd" | "permStart" | "permEnd")
            || x.is("r") && x.child("commentReference").is_some())
    });
    e.remove_attr("paraId");
    e.remove_attr("textId");
    if e.is("docPr") {
        e.set_attr("id", &ID.to_string());
    }
    e.elems_mut().for_each(clear);
}
/// First number for the chains of text boxes of the copies: headers and footers keep theirs.
const LINKS: usize = 1000;
/// Puts markers in the numbers of the chains of text boxes, and says how many there are.
fn mark_links(body: &mut Elem) -> usize {
    let mut seen: HashMap<String, usize> = HashMap::new();
    body.walk_mut(&mut |x| {
        if x.is("linkedTxbx") || x.is("txbx") {
            if let Some(id) = x.attr("id") {
                let n = seen.len();
                let k = *seen.entry(id.trim().to_string()).or_insert(n);
                x.set_attr("id", &format!("{LINK}{k}{LINK}"));
            }
        }
    });
    seen.len()
}
/// Replaces the `id` element with `new`, or removes it.
fn change(e: &mut Elem, id: u32, new: &mut Option<Elem>) -> bool {
    for i in 0..e.children.len() {
        let Child::E(x) = &mut e.children[i] else { continue };
        if x.id == id {
            match new.take() {
                Some(n) => e.children[i] = Child::E(n),
                None => {
                    e.children.remove(i);
                }
            }
            return true;
        }
        if change(x, id, new) {
            return true;
        }
    }
    false
}
/// Puts a marker in place of each merge field of the paragraphs of `e`.
fn mark(e: &mut Elem, pre: &str, fields: &mut Vec<Field>) {
    if e.is("p") {
        for c in xml_fields(e) {
            let rpr = c.rpr.as_ref().map(|r| {
                let mut s = String::new();
                r.write(&mut s);
                s
            });
            let x = format!("<{pre}:r>{}<{pre}:t xml:space=\"preserve\">{FIELD}{}{FIELD_END}</{pre}:t></{pre}:r>", rpr.unwrap_or_default(), fields.len());
            let Ok(a) = Tree::read(x.as_bytes()) else { continue };
            fields.push(c.field);
            change(e, c.first, &mut Some(a.root));
            for r in c.rest {
                change(e, r, &mut None);
            }
        }
    }
    e.elems_mut().for_each(|x| mark(x, pre, fields));
}
/// XML pieces with their markers.
fn pieces(s: &str) -> Vec<Piece> {
    let mut v = vec![];
    let mut r = s;
    while let Some(i) = r.find([FIELD, ID, OPTIONAL, CELL, LINK, OWN, LATER]) {
        v.push(Piece::Xml(r[..i].to_string()));
        if r[i..].starts_with([OPTIONAL, CELL]) {
            let (m, x) = r[i..].split_at(OPTIONAL.len_utf8());
            let (inside, x) = x.split_once(m).unwrap_or((x, ""));
            if m.starts_with(CELL) {
                let (cell, x) = x.split_once(m).unwrap_or((x, ""));
                v.push(Piece::Cell(pieces(cell), inside.to_string()));
                r = x;
            } else {
                v.push(Piece::Optional(pieces(inside)));
                r = x;
            }
            continue;
        }
        if r[i..].starts_with(LATER) {
            let (inside, x) = r[i + LATER.len_utf8()..].split_once(LATER).unwrap_or_default();
            v.push(Piece::Later(pieces(inside)));
            r = x;
            continue;
        }
        if r[i..].starts_with(OWN) {
            let (p, x) = own::read_mark(&r[i..]);
            v.push(p);
            r = x;
            continue;
        }
        if r[i..].starts_with(LINK) {
            let (n, x) = r[i + LINK.len_utf8()..].split_once(LINK).unwrap_or_default();
            v.push(Piece::Link(n.parse().unwrap_or(0)));
            r = x;
            continue;
        }
        if r[i..].starts_with(ID) {
            v.push(Piece::Id);
            r = &r[i + ID.len_utf8()..];
            continue;
        }
        let rest = &r[i + FIELD.len_utf8()..];
        let f = rest.find(FIELD_END).unwrap_or(rest.len());
        v.push(Piece::Field(rest[..f].parse().unwrap_or(usize::MAX)));
        r = rest.get(f + FIELD_END.len_utf8()..).unwrap_or("");
    }
    v.push(Piece::Xml(r.to_string()));
    v.retain(|p| !matches!(p, Piece::Xml(s) if s.is_empty()));
    v
}
/// Paragraph with only fields and spaces, and the fields it has.
fn only_fields(p: &Elem) -> Option<Vec<usize>> {
    if !p.is("p") {
        return None;
    }
    let mut t = String::new();
    let mut other = false;
    p.walk(&mut |x| match x.local() {
        "t" => t.push_str(&x.text()),
        "drawing" | "pict" | "object" | "tab" | "br" | "sym" | "fldChar" | "fldSimple" => other = true,
        _ => {}
    });
    let v: Vec<usize> = pieces(&t).iter().filter_map(|x| if let Piece::Field(k) = x { Some(*k) } else { None }).collect();
    let rest: String = pieces(&t).iter().filter_map(|x| if let Piece::Xml(s) = x { Some(s.as_str()) } else { None }).collect();
    (!other && !v.is_empty() && rest.trim().is_empty()).then_some(v)
}
/// Marks, in the tables, the lines that go if they are empty and the cells of another record.
fn mark_cells(e: &mut Elem, fields: &[Field]) {
    let mark = |c: char| Child::T(c.to_string().into());
    if e.is("tc") {
        // The last one stays: a cell has to end in a paragraph.
        let last = e.children.iter().rposition(|h| matches!(h, Child::E(x) if x.is("p"))).unwrap_or(0);
        let v = std::mem::take(&mut e.children);
        for (i, h) in v.into_iter().enumerate() {
            let goes = i < last && matches!(&h, Child::E(x) if only_fields(x).is_some());
            if goes {
                e.children.extend([mark(OPTIONAL), h, mark(OPTIONAL)]);
            } else {
                e.children.push(h);
            }
        }
    }
    e.elems_mut().for_each(|x| mark_cells(x, fields));
    if e.is("tr") {
        let v = std::mem::take(&mut e.children);
        for h in v {
            let next = match &h {
                Child::E(x) if x.is("tc") => {
                    let (mut next, mut nested) = (false, false);
                    x.walk(&mut |y| {
                        nested |= y.is("tbl");
                        next |= y.is("t") && pieces(&y.text()).iter().any(|p| matches!(p, Piece::Field(k) if fields.get(*k).is_some_and(|c| c.next)));
                    });
                    next && !nested
                }
                _ => false,
            };
            let Child::E(x) = h else {
                e.children.push(h);
                continue;
            };
            if next {
                let mut empty = x.clone();
                empty.children.retain(|h| matches!(h, Child::E(y) if y.is("tcPr") || y.is("p")));
                let p = empty.children.iter().position(|h| matches!(h, Child::E(y) if y.is("p"))).unwrap_or(0);
                empty.children.truncate(p + 1);
                if let Some(Child::E(p)) = empty.children.last_mut() {
                    p.children.retain(|h| matches!(h, Child::E(y) if y.is("pPr")));
                }
                e.children.extend([mark(CELL), Child::E(empty), mark(CELL), Child::E(x), mark(CELL)]);
            } else {
                e.children.push(Child::E(x));
            }
        }
    }
}
fn block(e: &Elem, optional: bool) -> Block2 {
    let mut s = String::new();
    e.write(&mut s);
    // The one with the end of a section stays: without it two sections, or two copies, would be one.
    let ends = e.child("pPr").is_some_and(|p| p.child("sectPr").is_some());
    Block2 { pieces: pieces(&s), optional: optional && !ends && only_fields(e).is_some() }
}

impl Template {
    /// From a whole document.
    pub fn from_docx(b: Vec<u8>) -> Result<Template, String> {
        let e = |e: Error| e.to_string();
        let mut q = Package::from_bytes(b.clone()).map_err(e)?;
        let part = q.primary().map_err(e)?;
        let a = Tree::read(&q.part(&part).map_err(e)?).map_err(e)?;
        Self::fresh(b, &part, &a)
    }
    /// `package` is the whole document; `tree`, its main part as it is now.
    pub fn fresh(package: Vec<u8>, part: &str, tree: &Tree) -> Result<Template, String> {
        let mut a = tree.clone();
        let pre = a.root.prefix().to_string();
        if pre.is_empty() || !a.root.is("document") {
            return Err("este documento usa una variante de formato que aquí no se puede combinar".into());
        }
        let mut reserved = false;
        a.root.walk(&mut |x| {
            reserved |= x.children.iter().any(|h| matches!(h, Child::T(t) if t.contains(RESERVED)));
        });
        if reserved {
            return Err("el documento tiene caracteres de uso privado que no se pueden combinar".into());
        }
        let body = a.root.child_mut("body").ok_or("el documento no tiene cuerpo")?;
        clear(body);
        let links = mark_links(body);
        let mut fields = vec![];
        mark(body, &pre, &mut fields);
        let nexts = fields.iter().filter(|c| c.next).count();
        let mut q = Package::from_bytes(package.clone()).map_err(|e| e.to_string())?;
        let own = own::Own::read(&mut q, part, body, &pre, &mut fields)?;
        if fields.iter().any(|c| c.condition.is_some()) {
            refresh_conditions(fields.iter_mut(), crate::fields::Custom::read(&mut q, part));
        }
        mark_cells(body, &fields);
        let mut v: Vec<Elem> = std::mem::take(&mut body.children).into_iter().filter_map(|h| if let Child::E(e) = h { Some(e) } else { None }).collect();
        let mut section = match v.last() {
            Some(e) if e.is("sectPr") => v.pop(),
            _ => None,
        }
        .unwrap_or_else(|| Tree::read(format!("<{pre}:sectPr/>").as_bytes()).map(|a| a.root).expect("XML propio"));
        // Each copy starts on a new page even if the document says otherwise.
        let mut removed = false;
        for e in v.iter_mut() {
            e.walk_mut(&mut |x| {
                if !removed && x.is("sectPr") {
                    x.remove("type");
                    removed = true;
                }
            });
        }
        if !removed {
            section.remove("type");
        }
        let last = match v.last() {
            Some(e) if e.is("p") && e.child("pPr").is_none_or(|p| p.child("sectPr").is_none()) => v.pop(),
            _ => None,
        };
        let body: Vec<Block2> = v.iter().map(|e| block(e, true)).collect();
        let (end, break_end) = match last {
            Some(p) => {
                let mut s = p.clone();
                let mut pp = match s.child("pPr") {
                    Some(x) => x.clone(),
                    None => Tree::read(format!("<{pre}:pPr/>").as_bytes()).map(|a| a.root).expect("XML propio"),
                };
                let k = pp.children.iter().position(|h| matches!(h, Child::E(x) if x.is("pPrChange"))).unwrap_or(pp.children.len());
                pp.children.insert(k, Child::E(section.clone()));
                s.remove("pPr");
                s.children.insert(0, Child::E(pp));
                (vec![block(&p, true)], vec![block(&s, true)])
            }
            None => {
                let mut x = format!("<{pre}:p><{pre}:pPr>");
                section.write(&mut x);
                x += &format!("</{pre}:pPr></{pre}:p>");
                (vec![], vec![Block2 { pieces: vec![Piece::Xml(x)], optional: false }])
            }
        };
        let body_elem = a.root.child_mut("body").ok_or("el documento no tiene cuerpo")?;
        body_elem.children = vec![Child::T(BODY.to_string().into()), Child::E(section)];
        let all = String::from_utf8(a.write()).map_err(|e| e.to_string())?;
        let (before, after) = all.split_once(BODY).ok_or("el documento no tiene cuerpo")?;
        Ok(Template { package: Arc::new(package), part: part.to_string(), pre, fields, before: before.into(), body, end, break_end, after: pieces(after), links, nexts, own })
    }
    /// Names of the fields it uses, without repeats.
    pub fn names(&self) -> Vec<String> {
        let mut v: Vec<String> = vec![];
        for c in &self.fields {
            c.names(&mut |n| {
                if !v.iter().any(|x| key(x) == key(n)) {
                    v.push(n.to_string());
                }
            });
        }
        v
    }
    fn xml_value(&self, s: &str, o: &mut String) {
        let p = &self.pre;
        for (i, l) in s.split('\n').enumerate() {
            if i > 0 {
                *o += &format!("</{p}:t><{p}:br/><{p}:t xml:space=\"preserve\">");
            }
            for (j, x) in l.split('\t').enumerate() {
                if j > 0 {
                    *o += &format!("</{p}:t><{p}:tab/><{p}:t xml:space=\"preserve\">");
                }
                o.push_str(&escape(&x.replace('\r', "")));
            }
        }
    }
    fn write(&self, v: &[Block2], c: &mut Cursor, s: &mut own::Out, o: &mut String) {
        for b in v {
            if b.optional {
                self.write_optional(&b.pieces, c, s, o);
            } else {
                self.write_pieces(&b.pieces, c, s, o);
            }
        }
    }
    fn write_optional(&self, v: &[Piece], c: &mut Cursor, s: &mut own::Out, o: &mut String) {
        match c.empty(&self.fields, v) {
            (true, at) => c.at = at,
            _ => self.write_pieces(v, c, s, o),
        }
    }
    fn write_pieces(&self, v: &[Piece], c: &mut Cursor, s: &mut own::Out, o: &mut String) {
        for p in v {
            match p {
                Piece::Xml(x) => o.push_str(x),
                Piece::Field(k) => self.xml_value(&c.value(&self.fields, *k), o),
                Piece::Id => {
                    *o += &s.id.to_string();
                    s.id += 1;
                }
                Piece::Link(k) => *o += &(c.links + k).to_string(),
                Piece::Optional(v) => self.write_optional(v, c, s, o),
                // No records left: not even its fixed text.
                Piece::Cell(_, empty) if c.at + 1 >= c.rows.len() => {
                    c.at = c.rows.len();
                    o.push_str(empty);
                }
                Piece::Cell(v, _) => self.write_pieces(v, c, s, o),
                Piece::Own(w, k) => self.write_own(*w, *k, c, s, o),
                Piece::Later(_) if c.copy == 0 => {}
                Piece::Later(v) => self.write_pieces(v, c, s, o),
            }
        }
    }
    /// How many records each copy takes: one, and another for each `NEXT`.
    pub fn records_per_copy(&self) -> usize {
        1 + self.nexts
    }
    /// XML of the body of the copies of some records; what goes elsewhere is left in `s`.
    fn document(&self, d: &Data, rows: &[usize], s: &mut own::Out, advance: &mut dyn FnMut(usize) -> bool) -> Result<String, String> {
        let cols: Vec<Option<usize>> = self.fields.iter().map(|c| d.column(&c.name)).collect();
        let mut names = HashMap::new();
        for c in self.fields.iter().filter(|c| c.condition.is_some()) {
            c.names(&mut |n| {
                names.entry(n.to_string()).or_insert_with(|| d.column(n));
            });
        }
        let mut o = String::with_capacity(self.before.len() + self.after.len() + 4096 * rows.len().min(10_000));
        o.push_str(&self.before);
        let by = self.records_per_copy();
        for i in (0..rows.len()).step_by(by) {
            if !advance(i) {
                return Err("cancelado".into());
            }
            let mut c = Cursor { data: d, cols: &cols, names: &names, rows, at: i, links: LINKS + i / by * self.links, copy: i / by };
            // The number of a chain has 16 bits.
            if self.links > 0 && c.links + self.links > 65_535 {
                return Err("el resultado sería demasiado grande: elige menos registros".into());
            }
            self.write_beside(&c, s);
            self.write(&self.body, &mut c, s, &mut o);
            if i + by < rows.len() {
                self.write(&self.break_end, &mut c, s, &mut o);
            } else {
                self.write(&self.end, &mut c, s, &mut o);
                self.write_pieces(&self.after, &mut c, s, &mut o);
            }
            if o.len() + s.weight() > MAX_OUTPUT {
                return Err("el resultado sería demasiado grande: elige menos registros".into());
            }
        }
        Ok(o)
    }
    /// A document with one copy per record (or per several, with `NEXT`), in the given order,
    /// separated by page breaks.
    /// `advance` receives how many are done and returns `false` to cancel.
    pub fn generate(&self, d: &Data, rows: &[usize], advance: &mut dyn FnMut(usize) -> bool) -> Result<Vec<u8>, String> {
        Ok(crate::edit::for_word(self.generate_held(d, rows, advance)?)?.0)
    }
    /// The same, as [`crate::edit::Editor::held_bytes`]: to be turned into another format.
    pub fn generate_held(&self, d: &Data, rows: &[usize], advance: &mut dyn FnMut(usize) -> bool) -> Result<Vec<u8>, String> {
        if rows.is_empty() {
            return Err("no hay registros elegidos".into());
        }
        let e = |e: Error| e.to_string();
        let mut q = Package::from_shared(self.package.clone()).map_err(e)?;
        let mut s = self.own.begin(&mut q, &self.part, rows.len().div_ceil(self.records_per_copy()))?;
        let x = self.document(d, rows, &mut s, advance)?;
        q.set(&self.part, x.into_bytes());
        self.finish(&mut q, s);
        // The result is no longer a mail merge main document.
        set_source(&mut q, &self.part, None).map_err(e)?;
        let b = q.write_linked().map_err(e)?;
        advance(rows.len());
        Ok(b)
    }
}

#[cfg(test)]
#[path = "merge_tests.rs"]
mod tests;
