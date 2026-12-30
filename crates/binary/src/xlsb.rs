//! Excel's binary workbook (.xlsb, BIFF12) to XLSX. The package is the same as in an .xlsx, with
//! the workbook, the sheets, the styles, the strings and the notes in binary records: those parts
//! are written as XML and the rest (theme, drawings, charts, pictures) stays as it is.
mod formula;
mod sheet;
mod styles;

use crate::reading::{u16_, u32_, utf16};
use crate::write::{xml_escape, xml_escape_text};
use crate::{Converted, ConvResult};
use ooxml::Package;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const NS: &str = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
const MAX_SHEETS: usize = 10_000;
const MAX_NAMES: usize = 100_000;
pub const MAX_ROWS: u32 = 1 << 20;
pub const MAX_COLUMNS: u32 = 1 << 14;

/// Records of a part, one after another: number and data.
pub(crate) struct Records<'a> {
    b: &'a [u8],
    p: usize,
}
pub(crate) fn records(b: &[u8]) -> Records<'_> {
    Records { b, p: 0 }
}
impl Records<'_> {
    /// Numbers of up to `n` bytes of seven bits.
    fn number(&mut self, n: usize) -> Option<u32> {
        let mut v = 0;
        for k in 0..n {
            let b = *self.b.get(self.p)?;
            self.p += 1;
            v |= (b as u32 & 0x7F) << (7 * k);
            if b & 0x80 == 0 {
                break;
            }
        }
        Some(v)
    }
}
impl<'a> Iterator for Records<'a> {
    type Item = (u32, &'a [u8]);
    fn next(&mut self) -> Option<Self::Item> {
        let kind = self.number(2)?;
        let len = self.number(4)? as usize;
        let d = &self.b[self.p.min(self.b.len())..self.p.saturating_add(len).min(self.b.len())];
        self.p = self.p.saturating_add(len);
        Some((kind, d))
    }
}

/// Length-prefixed string at `*p`, which moves past it. `None` if there is none.
pub(crate) fn string(d: &[u8], p: &mut usize) -> Option<String> {
    let n = u32_(d, *p);
    let begin = p.saturating_add(4);
    if n == u32::MAX || begin > d.len() {
        *p = begin;
        return None;
    }
    let end = begin.saturating_add((n as usize).saturating_mul(2)).min(d.len());
    *p = end;
    Some(utf16(&d[begin..end]))
}

/// Range: first and last row, first and last column.
pub(crate) fn range(d: &[u8], p: usize) -> [u32; 4] {
    [0, 4, 8, 12].map(|i| u32_(d, p + i))
}
/// Its text, as in `A1:B2`. Only if it is inside a sheet.
pub(crate) fn range_text([r0, r1, c0, c1]: [u32; 4]) -> Option<String> {
    if r0 > r1 || c0 > c1 || r1 >= MAX_ROWS || c1 >= MAX_COLUMNS {
        return None;
    }
    let mut o = String::new();
    crate::write::col(&mut o, c0);
    let _ = write!(o, "{}", r0 + 1);
    if (r0, c0) != (r1, c1) {
        o.push(':');
        crate::write::col(&mut o, c1);
        let _ = write!(o, "{}", r1 + 1);
    }
    Some(o)
}

/// Text with its own spaces.
pub(crate) fn text(o: &mut String, s: &str) {
    o.push_str(if s.starts_with(char::is_whitespace) || s.ends_with(char::is_whitespace) || s.contains('\n') { "<t xml:space=\"preserve\">" } else { "<t>" });
    xml_escape_text(o, s);
    o.push_str("</t>");
}

#[derive(Default)]
pub(crate) struct Name {
    pub name: String,
    hidden: bool,
    sheet: Option<usize>,
    /// Not a macro, which are in the list too.
    range: bool,
    formula: Option<String>,
}

/// What the formulas of any part need from the workbook.
#[derive(Default)]
pub(crate) struct Book {
    /// Names of all the sheets, in the order of the file.
    pub sheets: Vec<String>,
    pub names: Vec<Name>,
    /// Books they refer to: is it this one?
    books: Vec<bool>,
    /// Book, first and last sheet of each reference to other sheets.
    pub references: Vec<(usize, i32, i32)>,
    /// Formats of the runs of the strings, as `rPr`.
    pub fonts: Vec<String>,
}

struct Tab {
    name: String,
    id: u32,
    state: u32,
    relation: String,
}

/// A part of the package read as XML and changed: its relationships, with the full types.
struct Rels(Vec<[String; 4]>);
impl Rels {
    fn read(q: &mut Package, part: &str) -> Rels {
        let n = q.xml(&rels_of(part)).unwrap_or_default();
        Rels(n.all_items("Relationship").map(|x| ["Id", "Type", "Target", "TargetMode"].map(|k| x.attr(k).unwrap_or("").to_string())).collect())
    }
    /// The kind of a relationship and its part in the package.
    fn target(&self, part: &str, id: &str) -> Option<(&str, String)> {
        let r = self.0.iter().find(|r| r[0] == id && r[3] != "External")?;
        Some((r[1].rsplit('/').next()?, ooxml::resolve(part.rsplit_once('/').map_or("", |p| p.0), &r[2])))
    }
    /// The relationships that are there, and their part too: the others are not written. All at
    /// once, as a sheet may have thousands of links.
    fn there(&self, q: &Package, part: &str) -> HashSet<&str> {
        let dir = part.rsplit_once('/').map_or("", |p| p.0);
        self.0.iter().filter(|r| r[3] == "External" || q.exists(&ooxml::resolve(dir, &r[2]))).map(|r| r[0].as_str()).collect()
    }
    fn find(&self, part: &str, kind: &str) -> Option<String> {
        let r = self.0.iter().find(|r| r[1].rsplit('/').next() == Some(kind))?;
        self.target(part, &r[0]).map(|t| t.1)
    }
    /// The same ones with the new names; those of parts that are no longer there are left out.
    fn write(&self, q: &mut Package, part: &str, new: &HashMap<String, String>) {
        let mut o = format!("{HEADER}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
        let dir = part.rsplit_once('/').map_or("", |p| p.0);
        for r in &self.0 {
            let mut target = r[2].clone();
            if r[3] != "External" {
                let full = ooxml::resolve(dir, &target);
                match new.get(&full.to_ascii_lowercase()) {
                    Some(n) => target = format!("/{n}"),
                    None if !q.exists(&full) => continue,
                    None => {}
                }
            }
            o.push_str("<Relationship");
            for (k, v) in ["Id", "Type", "Target", "TargetMode"].iter().zip([&r[0], &r[1], &target, &r[3]]).filter(|x| !x.1.is_empty()) {
                let _ = write!(o, " {k}=\"");
                xml_escape(&mut o, v);
                o.push('"');
            }
            o.push_str("/>");
        }
        o.push_str("</Relationships>");
        q.set(&rels_of(&xml_name(part)), o.into_bytes());
    }
}
fn rels_of(part: &str) -> String {
    let (dir, base) = part.rsplit_once('/').unwrap_or(("", part));
    format!("{dir}{}_rels/{base}.rels", if dir.is_empty() { "" } else { "/" })
}
fn xml_name(part: &str) -> String {
    let base = part.strip_suffix(".bin").or(part.strip_suffix(".BIN")).unwrap_or(part);
    format!("{base}.xml")
}

pub(crate) fn warning(v: &mut Vec<String>, a: &str) {
    if !v.iter().any(|x| x == a) {
        v.push(a.into());
    }
}

/// Is it one? It is a ZIP whose workbook is binary.
pub fn is_xlsb(b: &[u8]) -> bool {
    b.starts_with(b"PK") && Package::from_bytes(b.to_vec()).is_ok_and(|mut q| q.primary().is_ok_and(|p| p.to_ascii_lowercase().ends_with(".bin")))
}

/// Translates a .xlsb into XLSX in memory.
pub fn to_xlsx(b: &[u8]) -> ConvResult {
    if b.len() > crate::MAX_FILE {
        return Err("El archivo es demasiado grande para abrirlo con seguridad.".into());
    }
    const BAD: &str = "El libro de Excel está dañado.";
    let mut q = Package::from_bytes(b.to_vec()).map_err(|e| e.to_string())?;
    let main = q.primary().map_err(|e| e.to_string())?;
    if !main.to_ascii_lowercase().ends_with(".bin") {
        return Err("No es un libro binario de Excel.".into());
    }
    let mut warnings = vec![];
    let rels = Rels::read(&mut q, &main);
    let data = q.part(&main).map_err(|e| e.to_string())?;
    let (mut book, tabs, date1904, active) = workbook(&data);
    // New names of the parts and their content types.
    let mut new: HashMap<String, String> = HashMap::new();
    let mut kinds: Vec<(String, &str)> = vec![];
    let done = |q: &mut Package, new: &mut HashMap<String, String>, kinds: &mut Vec<(String, &'static str)>, part: &str, kind, xml: String| {
        let name = xml_name(part);
        q.delete(part);
        q.set(&name, xml.into_bytes());
        kinds.push((name.clone(), kind));
        new.insert(part.to_ascii_lowercase(), name);
    };
    if let Some(p) = rels.find(&main, "styles") {
        let b = q.part(&p).map_err(|_| BAD)?;
        let (x, fonts) = styles::read(&b);
        book.fonts = fonts;
        done(&mut q, &mut new, &mut kinds, &p, "styles", x);
    }
    if let Some(p) = rels.find(&main, "sharedStrings") {
        let b = q.part(&p).map_err(|_| BAD)?;
        done(&mut q, &mut new, &mut kinds, &p, "sharedStrings", strings(&book, &b));
    }
    let mut list = String::new();
    // Place of each sheet among those that are kept.
    let mut places: Vec<Option<usize>> = vec![];
    let mut kept = 0;
    let mut budget = formula::MAX_TOTAL;
    // Formulas that only leave their value.
    let mut lost = 0;
    for t in &tabs {
        places.push(None);
        let Some((kind, part)) = rels.target(&main, &t.relation) else { continue };
        if !matches!(kind, "worksheet" | "chartsheet") {
            warning(&mut warnings, "las hojas de macros antiguas no se traducen");
            continue;
        }
        if !part.to_ascii_lowercase().ends_with(".bin") || new.contains_key(&part.to_ascii_lowercase()) {
            continue;
        }
        let kind = if kind == "worksheet" { "worksheet" } else { "chartsheet" };
        let Ok(b) = q.part(&part) else {
            warning(&mut warnings, "una hoja no se pudo leer");
            continue;
        };
        let srels = Rels::read(&mut q, &part);
        // What a damaged file points to and does not have would make Excel refuse the new one.
        let known = srels.there(&q, &part);
        let there = |id: &str| known.contains(id);
        let xml = if kind == "worksheet" { sheet::read(&book, &b, &there, &mut budget, &mut lost, &mut warnings) } else { sheet::chart(&b, &there) };
        if let Some(p) = srels.find(&part, "comments").filter(|p| p.to_ascii_lowercase().ends_with(".bin") && !new.contains_key(&p.to_ascii_lowercase())) {
            if let Ok(b) = q.part(&p) {
                done(&mut q, &mut new, &mut kinds, &p, "comments", sheet::comments(&book, &b));
            }
        }
        // Tables, pivot tables and printer settings are binary too, and go away.
        for (k, a) in [("table", "las tablas con formato quedan como celdas normales"), ("pivotTable", "las tablas dinámicas quedan como celdas normales")] {
            if srels.find(&part, k).is_some() {
                warning(&mut warnings, a);
            }
        }
        done(&mut q, &mut new, &mut kinds, &part, kind, xml);
        drop_binaries(&mut q, &srels, &part, &new);
        srels.write(&mut q, &part, &new);
        q.delete(&rels_of(&part));
        list.push_str("<sheet name=\"");
        xml_escape(&mut list, &t.name);
        let _ = write!(list, "\" sheetId=\"{}\"{} r:id=\"", t.id, ["", " state=\"hidden\"", " state=\"veryHidden\""][(t.state as usize).min(2)]);
        xml_escape(&mut list, &t.relation);
        list.push_str("\"/>");
        if let Some(p) = places.last_mut() {
            *p = Some(kept);
        }
        kept += 1;
    }
    if kept == 0 {
        return Err("El libro de Excel no tiene hojas de cálculo que se puedan abrir.".into());
    }
    if lost > 0 {
        warnings.push(format!("{lost} fórmulas no se pudieron traducir y se quedan como valor"));
    }
    if rels.find(&main, "vbaProject").is_some() {
        warning(&mut warnings, "las macros no se ejecutan ni se conservan");
    }
    let mut o = format!("{HEADER}<workbook {NS}>");
    if date1904 {
        o.push_str("<workbookPr date1904=\"1\"/>");
    }
    let _ = write!(o, "<bookViews><workbookView activeTab=\"{}\"/></bookViews><sheets>{list}</sheets>", places.get(active).copied().flatten().unwrap_or(0));
    let mut names = String::new();
    for n in book.names.iter().filter(|n| n.range) {
        let place = match n.sheet {
            Some(s) => match places.get(s) {
                Some(Some(p)) => Some(*p),
                _ => continue,
            },
            None => None,
        };
        let Some(f) = &n.formula else {
            warning(&mut warnings, "algunos nombres definidos no se pudieron traducir");
            continue;
        };
        names.push_str("<definedName name=\"");
        xml_escape(&mut names, &n.name);
        names.push('"');
        if let Some(p) = place {
            let _ = write!(names, " localSheetId=\"{p}\"");
        }
        names.push_str(if n.hidden { " hidden=\"1\">" } else { ">" });
        xml_escape(&mut names, crate::xls::output::printed_name(&n.name, f));
        names.push_str("</definedName>");
    }
    if !names.is_empty() {
        let _ = write!(o, "<definedNames>{names}</definedNames>");
    }
    o.push_str("</workbook>");
    done(&mut q, &mut new, &mut kinds, &main, "sheet.main", o);
    drop_binaries(&mut q, &rels, &main, &new);
    rels.write(&mut q, &main, &new);
    q.delete(&rels_of(&main));
    let root = Rels::read(&mut q, "");
    let mut o = String::new();
    root_rels(&mut o, &root, &new);
    q.set("_rels/.rels", o.into_bytes());
    let o = content_types(&mut q, &kinds);
    q.set("[Content_Types].xml", o.into_bytes());
    Ok(Converted { bytes: q.write().map_err(|e| e.to_string())?, warnings })
}

/// Deletes the binary parts of a part that were not translated.
fn drop_binaries(q: &mut Package, rels: &Rels, part: &str, new: &HashMap<String, String>) {
    let dir = part.rsplit_once('/').map_or("", |p| p.0);
    for r in rels.0.iter().filter(|r| r[3] != "External") {
        let t = ooxml::resolve(dir, &r[2]);
        if t.to_ascii_lowercase().ends_with(".bin") && !new.contains_key(&t.to_ascii_lowercase()) {
            q.delete(&t);
            q.delete(&rels_of(&t));
        }
    }
}

fn root_rels(o: &mut String, root: &Rels, new: &HashMap<String, String>) {
    let _ = write!(o, "{HEADER}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    for r in &root.0 {
        let target = new.get(&ooxml::resolve("", &r[2]).to_ascii_lowercase()).unwrap_or(&r[2]);
        o.push_str("<Relationship");
        for (k, v) in [("Id", &r[0]), ("Type", &r[1]), ("Target", target), ("TargetMode", &r[3])] {
            if !v.is_empty() {
                let _ = write!(o, " {k}=\"");
                xml_escape(o, v);
                o.push('"');
            }
        }
        o.push_str("/>");
    }
    o.push_str("</Relationships>");
}

/// The types of the parts that are kept, and those of the new ones.
fn content_types(q: &mut Package, kinds: &[(String, &str)]) -> String {
    let old = q.xml("[Content_Types].xml").unwrap_or_default();
    let mut o = format!("{HEADER}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">");
    let mut item = |tag: &str, key: &str, k: &str, v: &str| {
        let _ = write!(o, "<{tag} {key}=\"");
        xml_escape(&mut o, k);
        o.push_str("\" ContentType=\"");
        xml_escape(&mut o, v);
        o.push_str("\"/>");
    };
    let mut xml = false;
    for d in old.all_items("Default") {
        let (e, t) = (d.attr("Extension").unwrap_or(""), d.attr("ContentType").unwrap_or(""));
        // In these files the usual type of `bin` is the workbook itself.
        if !e.eq_ignore_ascii_case("bin") {
            xml |= e.eq_ignore_ascii_case("xml");
            item("Default", "Extension", e, t);
        }
    }
    item("Default", "Extension", "bin", "application/vnd.openxmlformats-officedocument.oleObject");
    if !xml {
        item("Default", "Extension", "xml", "application/xml");
    }
    for d in old.all_items("Override") {
        let p = d.attr("PartName").unwrap_or("");
        if q.exists(p) && !kinds.iter().any(|k| p.trim_start_matches('/').eq_ignore_ascii_case(&k.0)) {
            item("Override", "PartName", p, d.attr("ContentType").unwrap_or(""));
        }
    }
    for (p, k) in kinds {
        item("Override", "PartName", &format!("/{p}"), &format!("application/vnd.openxmlformats-officedocument.spreadsheetml.{k}+xml"));
    }
    o.push_str("</Types>");
    o
}

/// Sheets, names and references between sheets; whether dates count from 1904, and the sheet in view.
fn workbook(b: &[u8]) -> (Book, Vec<Tab>, bool, usize) {
    let mut book = Book::default();
    let mut tabs = vec![];
    let (mut date1904, mut active) = (false, 0);
    let mut formulas = vec![];
    for (t, d) in records(b) {
        match t {
            153 => date1904 = u32_(d, 0) & 1 != 0,
            158 => active = u32_(d, 24) as usize,
            156 if tabs.len() < MAX_SHEETS => {
                let mut p = 8;
                let relation = string(d, &mut p).unwrap_or_default();
                let name = string(d, &mut p).unwrap_or_default();
                book.sheets.push(name.clone());
                tabs.push(Tab { name, id: u32_(d, 4), state: u32_(d, 0), relation });
            }
            355 | 357 | 358 | 667 => book.books.push(matches!(t, 357 | 358)),
            362 => {
                let n = (u32_(d, 0) as usize).min(d.len() / 12);
                book.references = (0..n).map(|k| (u32_(d, 4 + 12 * k) as usize, u32_(d, 8 + 12 * k) as i32, u32_(d, 12 + 12 * k) as i32)).collect();
            }
            39 if book.names.len() < MAX_NAMES => {
                let flags = u32_(d, 0);
                let mut p = 9;
                let mut name = string(d, &mut p).unwrap_or_default();
                if flags & 0x20 != 0 && !name.starts_with("_xlnm.") {
                    name = format!("_xlnm.{name}");
                }
                formulas.push(formula::Tokens::read(d, p));
                book.names.push(Name { name, hidden: flags & 1 != 0, sheet: Some(u32_(d, 5)).filter(|s| *s != u32::MAX).map(|s| s as usize), range: flags & 0b1010 == 0, formula: None });
            }
            _ => {}
        }
    }
    let mut budget = formula::MAX_TOTAL;
    let texts: Vec<_> = formulas.iter().map(|f| formula::translate(&book, f, (0, 0), &mut budget)).collect();
    book.names.iter_mut().zip(texts).for_each(|(n, f)| n.formula = f);
    (book, tabs, date1904, active)
}

/// A string with its runs of format, without the element around it.
pub(crate) fn rich(o: &mut String, book: &Book, d: &[u8], mut p: usize) {
    let flags = d.get(p).copied().unwrap_or(0);
    p += 1;
    let s = string(d, &mut p).unwrap_or_default();
    let n = if flags & 1 != 0 { (u32_(d, p) as usize).min(d.len().saturating_sub(p + 4) / 4) } else { 0 };
    if n == 0 {
        return text(o, &s);
    }
    let units: Vec<u16> = s.encode_utf16().collect();
    let at = |k: usize| if k < n { (u16_(d, p + 4 + 4 * k) as usize).min(units.len()) } else { units.len() };
    let mut last = 0;
    for k in 0..=n {
        let (a, b) = if k == 0 { (0, at(0)) } else { (at(k - 1), at(k)) };
        if b <= a || a < last {
            continue;
        }
        last = b;
        o.push_str("<r>");
        if let Some(f) = k.checked_sub(1).and_then(|k| book.fonts.get(u16_(d, p + 6 + 4 * k) as usize)) {
            o.push_str(f);
        }
        text(o, &String::from_utf16_lossy(&units[a..b]));
        o.push_str("</r>");
    }
}

fn strings(book: &Book, b: &[u8]) -> String {
    let mut o = format!("{HEADER}<sst {NS}>");
    for (t, d) in records(b) {
        if t == 19 {
            o.push_str("<si>");
            rich(&mut o, book, d, 0);
            o.push_str("</si>");
        }
    }
    o.push_str("</sst>");
    o
}
