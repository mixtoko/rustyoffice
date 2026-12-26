//! Pivot tables of an ODS (`table:data-pilot-tables`) as `pivotTableDefinition` and its cache.
//!
//! ODF only lists the items of a field that have something special, but OOXML needs them all, in
//! order: they are read again from the cells of the source.
use ooxml::light_sort::LightSort as _;
use super::super::civil;
use super::super::pivot::*;
use super::{date_serial, formulas, Ods, Sheet, MAX_COLS, MAX_ROWS};
use crate::sheets::{cell, days, escaped};
use ooxml::groups::{by_name, months, Steps, Unit, MAX_IN_ALL};
use ooxml::xml::{Ev, Node, Reader};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::io::Read;

/// Bytes of rows read again for all the pivot tables of a workbook.
const MAX_READ: usize = 1 << 30;

type Area = (u32, u32, u32, u32);

/// The parts ready to be written.
#[derive(Default)]
pub(super) struct Pivots {
    /// Sheet where it is, its `pivotTableDefinition` and the cache it uses.
    pub tables: Vec<(usize, String, usize)>,
    /// `pivotCacheDefinition` of each cache; its records are `rId1`.
    pub caches: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
enum Val {
    Num(f64),
    Txt(String),
    Bool(bool),
    Err(String),
    Empty,
}
impl Val {
    fn class(&self) -> u8 {
        match self {
            Val::Num(_) => 0,
            Val::Txt(_) => 1,
            Val::Bool(_) => 2,
            Val::Err(_) => 3,
            Val::Empty => 4,
        }
    }
    /// The order of Excel's items.
    fn compare(&self, o: &Val) -> Ordering {
        match (self, o) {
            (Val::Num(a), Val::Num(b)) => a.total_cmp(b),
            (Val::Txt(a), Val::Txt(b)) => a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)),
            (Val::Bool(a), Val::Bool(b)) => a.cmp(b),
            (Val::Err(a), Val::Err(b)) => a.cmp(b),
            _ => self.class().cmp(&o.class()),
        }
    }
    fn key(&self) -> (u8, String) {
        (
            self.class(),
            match self {
                Val::Num(v) => number(*v),
                Val::Txt(t) => t.to_lowercase(),
                Val::Bool(b) => b.to_string(),
                Val::Err(e) => e.clone(),
                Val::Empty => String::new(),
            },
        )
    }
}

/// Group of a field: how the cache tells it and the names of its items.
struct Group {
    xml: String,
    names: Vec<String>,
    /// Of dates.
    unit: Option<Unit>,
}

/// A field of the cache: a column of the source, or a group over one.
#[derive(Default)]
struct Field<'a> {
    name: String,
    base: Option<usize>,
    /// How it is used on an axis.
    axis: Option<&'a Node>,
    items: Vec<Val>,
    group: Option<Group>,
    needs_items: bool,
    /// Where each item is, by the name ODF gives it.
    by_name: HashMap<String, usize>,
}
impl Field<'_> {
    fn count(&self) -> usize {
        self.group.as_ref().map_or(self.items.len(), |g| g.names.len())
    }
    fn index_items(&mut self) {
        self.by_name = match &self.group {
            // The blanks have no name in ODF.
            Some(g) => g.names.iter().enumerate().rev().map(|(i, n)| (if n == "(blank)" { String::new() } else { n.to_lowercase() }, i)).collect(),
            None => self.items.iter().enumerate().rev().map(|(i, v)| (v.key().1, i)).collect(),
        };
        // Those of the months may have the names of the language of who wrote them.
        if self.group.as_ref().is_some_and(|g| g.unit == Some(Unit::Months)) {
            for (name, k) in months() {
                self.by_name.entry(name).or_insert(k);
            }
        }
    }
    /// The item ODF calls `name`: numbers may come with a comma and dates in ISO form.
    fn position(&self, name: &str, f1904: bool) -> Option<usize> {
        let at = |k: &str| self.by_name.get(k).copied();
        // Groups of dates have the names of the language of who wrote them.
        let other = || by_name(self.group.as_ref()?.unit?, name);
        at(&name.to_lowercase()).or_else(other).or_else(|| {
            let numbers = |k: String| at(&k).filter(|i| self.group.is_none() && matches!(self.items[*i], Val::Num(_)));
            numbers(name.trim().replace(',', ".")).or_else(|| numbers(number(date_serial(name, f1904)?)))
        })
    }
}

/// The next field of the rows goes in the same column.
fn compact_form(field: &Node) -> bool {
    let info = field.child("data-pilot-level").and_then(|l| l.child("data-pilot-layout-info"));
    info.is_some_and(|x| ["loext:layout-mode", "layout-mode"].iter().any(|k| x.attr(k) == Some("compact-layout")))
}

fn yes(n: &Node, k: &str) -> bool {
    n.attr(k) == Some("true")
}

/// Sheet and corners of an ODF range.
fn area(s: &str) -> Option<(String, Area)> {
    let r = formulas::read_ref_odf(s.trim()).ok()?;
    let b = r.b.unwrap_or(r.a);
    let (c0, f0, c1, f1) = (r.a.col?.0, r.a.row?.0, b.col?.0, b.row?.0);
    let a = (f0.min(f1), c0.min(c1), f0.max(f1), c0.max(c1));
    (a.2 < MAX_ROWS && a.3 < MAX_COLS).then_some((r.sheet?, a))
}

fn a1(r: Area) -> String {
    let mut o = String::new();
    cell(&mut o, r.0, r.1);
    if (r.0, r.1) != (r.2, r.3) {
        o.push(':');
        cell(&mut o, r.2, r.3);
    }
    o
}

fn wrapped<'a>(xml: impl Read + 'a) -> impl Read + 'a {
    b"<x>".chain(xml).chain(&b"</x>"[..])
}

/// Texts of the shared strings, in order.
fn strings(xml: &str) -> Vec<String> {
    let mut v = vec![];
    let Ok(mut l) = Reader::new(wrapped(xml.as_bytes())) else { return v };
    let mut t = String::new();
    loop {
        match l.next() {
            Ok(Ev::Open) if l.name() == b"si" => t.clear(),
            Ok(Ev::Open) if l.name() == b"t" => match l.text_until_end() {
                Ok(x) => t.push_str(&x),
                Err(_) => return v,
            },
            Ok(Ev::Close) if l.name() == b"si" => v.push(std::mem::take(&mut t)),
            Ok(Ev::End) | Err(_) => return v,
            _ => {}
        }
    }
}

/// Calls with each cell of a range that has something, from the rows already written.
fn cells(h: &Sheet, r: Area, texts: &[String], f: &mut dyn FnMut(u32, u32, Val, usize)) {
    let Ok(mut l) = Reader::new(wrapped(h.rows())) else { return };
    let (mut row, mut col, mut kind, mut style) = (0u32, 0u32, 0u8, 0usize);
    let mut next = 0;
    loop {
        match l.next() {
            Ok(Ev::Open) => match l.name() {
                b"row" => {
                    row = l.attr_num::<u32>("r").map_or(row + 1, |x| x.saturating_sub(1));
                    if row > r.2 {
                        return;
                    }
                    next = 0;
                }
                b"c" => {
                    let letters: Option<String> = l.attr("r").map(|x| x.chars().take_while(char::is_ascii_alphabetic).collect());
                    col = letters.map_or(next, |x| super::super::col_number(&x).unwrap_or(u32::MAX));
                    next = col.saturating_add(1);
                    style = l.attr_num::<usize>("s").unwrap_or(0);
                    kind = match l.attr_bool(b"t") {
                        Some(b"s") => b's',
                        Some(b"str" | b"inlineStr") => b't',
                        Some(b"b") => b'b',
                        Some(b"e") => b'e',
                        _ => b'n',
                    };
                }
                b"v" | b"t" if row >= r.0 && (r.1..=r.3).contains(&col) => {
                    let Ok(t) = l.text_until_end() else { return };
                    let v = match kind {
                        b's' => t.trim().parse::<usize>().ok().and_then(|i| texts.get(i)).map_or(Val::Empty, |t| Val::Txt(t.clone())),
                        b't' => Val::Txt(t),
                        b'b' => Val::Bool(t.trim() == "1"),
                        b'e' => Val::Err(t),
                        _ => t.trim().parse().map_or(Val::Empty, Val::Num),
                    };
                    if v != Val::Txt(String::new()) && v != Val::Empty {
                        f(row, col, v, style);
                    }
                }
                _ => {}
            },
            Ok(Ev::End) | Err(_) => return,
            _ => {}
        }
    }
}

fn iso(v: f64, f1904: bool) -> String {
    let v = v.clamp(0., 2_958_465.);
    let base = if f1904 { days(1904, 1, 1) } else { days(1899, 12, 30) };
    let (y, m, d) = civil(base + v.floor() as i64);
    let s = ((v - v.floor()) * 86400.).round().min(86399.) as i64;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// A number as its cell shows it.
fn shown(code: Option<&ooxml::format::Format>, v: f64, f1904: bool) -> String {
    code.map_or_else(|| ooxml::format::general(v, 11), |c| c.number(v, f1904).text)
}

/// Reads `data-pilot-groups` over the items of its source field. `room` are the groups that can
/// still be made in the file.
fn group(n: &Node, base: &[Val], shown: &dyn Fn(f64) -> String, f1904: bool, room: &mut usize) -> Option<Group> {
    let mut xml = String::new();
    let mut names = vec![];
    if n.child("data-pilot-group").is_some() {
        *room = room.checked_sub(base.len() + 1)?;
        let mut group_of: HashMap<&str, usize> = HashMap::new();
        for (i, g) in n.all_items("data-pilot-group").take(MAX_ITEMS).enumerate() {
            names.push(g.attr("name").unwrap_or("").to_string());
            g.all_items("data-pilot-group-member").filter_map(|m| m.attr("name")).for_each(|m| {
                group_of.entry(m).or_insert(i);
            });
        }
        let _ = write!(xml, "<discretePr count=\"{}\">", base.len());
        for v in base {
            let t = match v {
                Val::Num(x) => number(*x),
                Val::Txt(t) | Val::Err(t) => t.clone(),
                Val::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
                Val::Empty => String::new(),
            };
            let as_shown = || if let Val::Num(x) = v { group_of.get(shown(*x).as_str()) } else { None };
            let i = group_of.get(t.as_str()).or_else(as_shown).copied().unwrap_or_else(|| {
                names.push(t);
                names.len() - 1
            });
            let _ = write!(xml, "<x v=\"{i}\"/>");
        }
        xml.push_str("</discretePr>");
        return Some(Group { xml, names, unit: None });
    }
    let nums = || base.iter().filter_map(|v| if let Val::Num(x) = v { Some(*x) } else { None });
    let (min, max) = nums().fold((f64::INFINITY, f64::NEG_INFINITY), |m, x| (m.0.min(x), m.1.max(x)));
    let end = |number_name: &str, date_name: &str| -> Option<f64> {
        let t = n.attr(date_name).or_else(|| n.attr(number_name)).filter(|t| *t != "auto")?;
        t.parse().ok().or_else(|| date_serial(t, f1904))
    };
    let (start, stop) = (end("start", "date-start"), end("end", "date-end"));
    let (auto0, auto1) = (start.is_none(), stop.is_none());
    // LibreOffice says that days go in groups of several by leaving the unit out.
    let dated = n.attr("date-start").or(n.attr("date-end")).is_some();
    let unit = match n.attr("grouped-by").or(dated.then_some("days")) {
        Some(by) => Some(Unit::from_xml(by)?),
        None => None,
    };
    let a = start.unwrap_or(if unit.is_some() { min.floor() } else { min });
    let b = stop.unwrap_or(if unit.is_some() { max.floor() + 1. } else { max }.max(a));
    let step = n.num::<f64>("step").filter(|s| s.is_finite() && *s > 0.).unwrap_or(1.);
    let whole = nums().all(|x| x.fract() == 0.);
    let steps = Steps::new(unit, a, b, auto1, step, whole, f1904)?;
    *room = room.checked_sub(steps.len())?;
    xml.push_str("<rangePr");
    if !auto0 {
        xml.push_str(" autoStart=\"0\"");
    }
    if !auto1 {
        xml.push_str(" autoEnd=\"0\"");
    }
    let _ = match unit {
        None => write!(xml, " startNum=\"{a}\" endNum=\"{b}\" groupInterval=\"{step}\"/>"),
        Some(u) => {
            let interval = if u == Unit::Days && steps.step > 1. { format!(" groupInterval=\"{}\"", steps.step) } else { String::new() };
            write!(xml, " groupBy=\"{}\" startDate=\"{}\" endDate=\"{}\"{interval}/>", u.xml(), iso(a, f1904), iso(b, f1904))
        }
    };
    names = steps.names();
    if auto0 && base.contains(&Val::Empty) {
        names[0] = "(blank)".into();
    }
    Some(Group { xml, names, unit })
}

impl Ods {
    /// The number format of a cell style already written, unless it is the general one.
    fn format_of(&self, s: usize) -> Option<ooxml::format::Format> {
        let id: u32 = self.x.xfs.get(s)?.split("numFmtId=\"").nth(1)?.split('"').next()?.parse().ok()?;
        self.x.formats.iter().find(|f| f.0 == id).map(|f| f.1.as_str()).or_else(|| ooxml::format::builtin(id)).filter(|c| !c.eq_ignore_ascii_case("general")).map(ooxml::format::Format::parse)
    }
    /// Translates the pivot tables. The sheets have to be complete.
    pub(super) fn pivot_parts(&mut self) -> Pivots {
        let mut out = Pivots::default();
        let nodes = std::mem::take(&mut self.pivots);
        if nodes.is_empty() {
            return out;
        }
        let texts = strings(&self.sst.xml);
        let mut read = 0usize;
        let mut room = MAX_IN_ALL;
        for n in nodes.iter().take(MAX_TABLES) {
            // Each table reads its source: many over a huge one could take forever.
            read += n.child("source-cell-range").and_then(|s| area(s.attr("cell-range-address")?)).and_then(|a| self.sheets.iter().find(|h| h.name == a.0)).map_or(0, |h| h.data.len());
            if read > MAX_READ {
                self.warning("Hay demasiadas tablas dinámicas: algunas se ven como datos normales y no se conservan al guardar.");
                break;
            }
            match self.pivot(n, &texts, &mut room) {
                Ok((sheet, table, cache)) => {
                    // Equal caches are one, as Excel does.
                    let c = out.caches.iter().position(|c| *c == cache).unwrap_or_else(|| {
                        out.caches.push(cache);
                        out.caches.len() - 1
                    });
                    let table = table.replacen("cacheId=\"\"", &format!("cacheId=\"{}\"", c + 1), 1);
                    out.tables.push((sheet, table, c));
                }
                Err(e) => self.warning(e),
            }
        }
        out
    }

    #[allow(clippy::too_many_lines)]
    fn pivot(&mut self, n: &Node, texts: &[String], room: &mut usize) -> Result<(usize, String, String), &'static str> {
        const NOT_HERE: &str = "Una tabla dinámica no se entiende: se ve como datos normales y no se conserva al guardar.";
        let f1904 = self.date1904;
        // Where the data comes from.
        let Some(src) = n.child("source-cell-range") else {
            return Err("Una tabla dinámica toma sus datos de fuera del libro: se ve como datos normales y no se conserva al guardar.");
        };
        if src.child("filter").is_some_and(|f| !f.children.is_empty()) {
            self.warning("El filtro que una tabla dinámica pone a su origen no se conserva al guardar.");
        }
        let index = |x: &Ods, name: &str| x.sheets.iter().position(|h| h.name == name);
        let mut source = src.attr("cell-range-address").and_then(area).and_then(|(h, r)| Some((index(self, &h)?, r)));
        let named = src.attr("name").filter(|n| !n.is_empty());
        if let Some(d) = named.filter(|_| source.is_none()).and_then(|n| self.names.iter().find(|x| x.0.eq_ignore_ascii_case(n))) {
            source = formulas::address_to_odf(&d.2).as_deref().and_then(area).and_then(|(h, r)| Some((index(self, &h)?, r)));
        }
        let (source_sheet, sr) = source.ok_or("El origen de una tabla dinámica ya no existe: se ve como datos normales y no se conserva al guardar.")?;
        let (target_sheet, tr) = n.attr("target-range-address").and_then(area).and_then(|(h, r)| Some((index(self, &h)?, r))).ok_or(NOT_HERE)?;
        let width = (sr.3 - sr.1 + 1) as usize;
        if width > MAX_FIELDS || sr.2 <= sr.0 {
            return Err(NOT_HERE);
        }
        // The columns of the source are the first fields.
        let mut fields: Vec<Field> = (0..width).map(|_| Field::default()).collect();
        cells(&self.sheets[source_sheet], (sr.0, sr.1, sr.0, sr.3), texts, &mut |_, c, v, _| {
            fields[(c - sr.1) as usize].name = match v {
                Val::Txt(t) | Val::Err(t) => t,
                Val::Num(x) => number(x),
                Val::Bool(b) => if b { "TRUE" } else { "FALSE" }.into(),
                Val::Empty => String::new(),
            }
        });
        let mut used = HashSet::new();
        for (i, f) in fields.iter_mut().enumerate() {
            // OOXML needs a different name in each one.
            if f.name.is_empty() {
                f.name = format!("Column{}", i + 1);
            }
            let first = f.name.clone();
            let mut k = 2;
            while !used.insert(f.name.to_lowercase()) {
                f.name = format!("{first}{k}");
                k += 1;
            }
        }
        // How each one is used.
        let (mut rows, mut cols, mut pages) = (vec![], vec![], vec![]);
        let mut values: Vec<(usize, &Node)> = vec![];
        let mut layout: Option<(bool, usize)> = None;
        // The form of the names of the values: as its attributes say it.
        let (mut layout_compact, mut layout_form) = (false, "compactData=\"0\"");
        let mut grouped: Vec<(usize, &Node)> = vec![];
        for f in n.all_items("data-pilot-field").take(MAX_FIELDS) {
            let orientation = f.attr("orientation").unwrap_or("hidden");
            if yes(f, "is-data-layout-field") {
                layout_compact = compact_form(f);
                let mode = f.child("data-pilot-level").and_then(|l| l.child("data-pilot-layout-info")).and_then(|x| x.attr("layout-mode"));
                layout_form = match (layout_compact, mode) {
                    (true, _) => "compactData=\"1\"",
                    (_, Some(m)) if m.starts_with("outline") => "compactData=\"0\" outlineData=\"1\"",
                    _ => layout_form,
                };
                layout = match orientation {
                    "row" => Some((true, rows.len())),
                    "column" => Some((false, cols.len())),
                    _ => None,
                };
                continue;
            }
            let name = f.attr("source-field-name").unwrap_or("");
            let i = match fields.iter().position(|x| x.name == name).or_else(|| fields.iter().position(|x| x.name.eq_ignore_ascii_case(name))) {
                Some(i) => i,
                None => {
                    // A group over another field.
                    let base = f.child("data-pilot-groups").and_then(|g| g.attr("source-field-name")).and_then(|b| fields.iter().position(|x| x.name == b));
                    if base.is_none() {
                        return Err("Una tabla dinámica usa un campo que ya no está en su origen: se ve como datos normales y no se conserva al guardar.");
                    }
                    fields.push(Field { name: name.into(), base, ..Default::default() });
                    fields.len() - 1
                }
            };
            if let Some(g) = f.child("data-pilot-groups") {
                grouped.push((i, g));
                fields[i].needs_items = true;
                if let Some(b) = fields[i].base {
                    fields[b].needs_items = true;
                }
            }
            if orientation == "data" {
                values.push((i, f));
                continue;
            }
            fields[i].axis = Some(f);
            let axis: &mut Vec<usize> = match orientation {
                "row" => &mut rows,
                "column" => &mut cols,
                "page" => &mut pages,
                _ => {
                    fields[i].needs_items |= f.find("data-pilot-member").is_some();
                    continue;
                }
            };
            if !axis.contains(&i) {
                axis.push(i);
            }
            fields[i].needs_items = true;
        }
        if rows.is_empty() && cols.is_empty() && values.is_empty() {
            return Err(NOT_HERE);
        }
        // Their items, from the source.
        let mut seen: Vec<HashMap<(u8, String), Val>> = vec![HashMap::new(); width];
        let mut filled = vec![0u32; width];
        let mut styles: Vec<Option<usize>> = vec![None; width];
        cells(&self.sheets[source_sheet], (sr.0 + 1, sr.1, sr.2, sr.3), texts, &mut |_, c, v, s| {
            let i = (c - sr.1) as usize;
            if matches!(v, Val::Num(_)) {
                styles[i].get_or_insert(s);
            }
            filled[i] += 1;
            if fields[i].needs_items && seen[i].len() < MAX_ITEMS {
                seen[i].entry(v.key()).or_insert(v);
            }
        });
        for (i, s) in seen.into_iter().enumerate() {
            if !fields[i].needs_items {
                continue;
            }
            let mut v: Vec<Val> = s.into_values().collect();
            v.light_sort_by(Val::compare);
            if filled[i] < sr.2 - sr.0 {
                v.push(Val::Empty);
            }
            fields[i].items = v;
        }
        for (i, g) in grouped {
            let base = fields[i].base.unwrap_or(i);
            let code = styles.get(base).copied().flatten().and_then(|s| self.format_of(s));
            match group(g, &fields[base].items, &|v| shown(code.as_ref(), v, f1904), f1904, room) {
                Some(x) => fields[i].group = Some(x),
                None => return Err("Los grupos de una tabla dinámica no se entienden: se ve como datos normales y no se conserva al guardar."),
            }
        }

        for (i, f) in fields.iter_mut().enumerate() {
            f.index_items();
            // LibreOffice calls the numbers and dates as their cells show them.
            let code = styles.get(i).copied().flatten().and_then(|s| self.format_of(s));
            if f.group.is_none() {
                let mut by_shown: HashMap<String, Option<usize>> = HashMap::new();
                for (k, v) in f.items.iter().enumerate() {
                    if let Val::Num(v) = v {
                        by_shown.entry(shown(code.as_ref(), *v, f1904).to_lowercase()).and_modify(|x| *x = None).or_insert(Some(k));
                    }
                }
                for (t, k) in by_shown {
                    if let Some(k) = k {
                        f.by_name.entry(t).or_insert(k);
                    }
                }
            }
        }

        // ---------- The cache ----------
        let mut c = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<pivotCacheDefinition xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:id=\"rId1\" refreshOnLoad=\"1\" createdVersion=\"6\" refreshedVersion=\"6\" minRefreshableVersion=\"3\" recordCount=\"0\"><cacheSource type=\"worksheet\"><worksheetSource ref=\"{}\" sheet=\"{}\"/></cacheSource><cacheFields count=\"{}\">",
            a1(sr),
            escaped(&self.sheets[source_sheet].name),
            fields.len()
        );
        for (i, f) in fields.iter().enumerate() {
            let _ = write!(c, "<cacheField name=\"{}\" numFmtId=\"0\"{}>", escaped(&f.name), if f.base.is_some() { " databaseField=\"0\"" } else { "" });
            let parent = fields.iter().rposition(|x| x.base == Some(i));
            if f.base.is_none() {
                let dates = f.group.as_ref().is_some_and(|g| g.unit.is_some()) || parent.is_some_and(|p| fields[p].group.as_ref().is_some_and(|g| g.unit.is_some()));
                shared_items(&mut c, &f.items, dates, f1904);
            }
            if f.group.is_some() || parent.is_some() {
                c.push_str("<fieldGroup");
                if let Some(p) = parent {
                    let _ = write!(c, " par=\"{p}\"");
                }
                match &f.group {
                    Some(g) => {
                        let _ = write!(c, " base=\"{}\">{}<groupItems count=\"{}\">", f.base.unwrap_or(i), g.xml, g.names.len());
                        for x in &g.names {
                            let _ = write!(c, "<s v=\"{}\"/>", escaped(x));
                        }
                        c.push_str("</groupItems></fieldGroup>");
                    }
                    None => c.push_str("/>"),
                }
            }
            c.push_str("</cacheField>");
        }
        c.push_str("</cacheFields></pivotCacheDefinition>");

        // ---------- The table ----------
        // Several values need an axis of their own; without a place it is the rows, as in LibreOffice.
        if values.len() > 1 {
            match layout.unwrap_or((true, rows.len())) {
                (true, at) => rows.insert(at.min(rows.len()), usize::MAX),
                (false, at) => cols.insert(at.min(cols.len()), usize::MAX),
            }
        }
        let button = n.attr("show-filter-button") != Some("false");
        let above = button as u32 + pages.len() as u32;
        let top = tr.0 + if above > 0 { above + 1 } else { 0 };
        if top > tr.2 {
            return Err(NOT_HERE);
        }
        // What the values are called there.
        let mut labels: Vec<String> = vec![];
        cells(&self.sheets[target_sheet], (top, tr.1, tr.2.min(top + 200), tr.3), texts, &mut |_, _, v, _| {
            if let Val::Txt(t) = v {
                if labels.len() < 2000 && !labels.contains(&t) {
                    labels.push(t);
                }
            }
        });
        let grand = n.attr("grand-total").unwrap_or("both");
        // Unless it says its own, which goes with its words.
        let words = super::super::tables_kept::pivot_words(n);
        let indent = if words.contains(" indent=\"") { "" } else { " indent=\"0\"" };
        let mut o = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<pivotTableDefinition xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" name=\"{}\" cacheId=\"\" applyNumberFormats=\"0\" applyBorderFormats=\"0\" applyFontFormats=\"0\" applyPatternFormats=\"0\" applyAlignmentFormats=\"0\" applyWidthHeightFormats=\"1\" dataCaption=\"Values\" updatedVersion=\"6\" minRefreshableVersion=\"3\" useAutoFormatting=\"1\" itemPrintTitles=\"1\" createdVersion=\"6\"{indent} compact=\"0\" {layout_form} outline=\"1\" multipleFieldFilters=\"0\"",
            escaped(n.attr("name").unwrap_or("Pivot"))
        );
        if !yes(n, "show-drill-down-buttons") {
            o.push_str(" showDrill=\"0\"");
        }
        if rows.contains(&usize::MAX) {
            o.push_str(" dataOnRows=\"1\"");
        }
        if matches!(grand, "column" | "none") {
            o.push_str(" rowGrandTotals=\"0\"");
        }
        if matches!(grand, "row" | "none") {
            o.push_str(" colGrandTotals=\"0\"");
        }
        if let Some(t) = n.attr("grand-total-name").or_else(|| n.child("data-pilot-grand-total").and_then(|g| g.attr("display-name"))) {
            let _ = write!(o, " grandTotalCaption=\"{}\"", escaped(t));
        }
        o += &words;
        let above = |i: &usize| if *i == usize::MAX { layout_compact } else { fields[*i].axis.is_some_and(compact_form) };
        let label_columns = rows.len() - rows.iter().rev().skip(1).filter(|i| above(i)).count();
        // The names of the values can be in the first row.
        let first = !(cols == [usize::MAX] && n.attr("values-row") == Some("false")) as usize;
        let _ = write!(o, "><location ref=\"{}\" firstHeaderRow=\"{first}\" firstDataRow=\"{}\" firstDataCol=\"{}\"", a1((top, tr.1, tr.2, tr.3)), first + cols.len(), label_columns.max(!cols.is_empty() as usize));
        if !pages.is_empty() {
            let _ = write!(o, " rowPageCount=\"{}\" colPageCount=\"1\"", pages.len());
        }
        let _ = write!(o, "/><pivotFields count=\"{}\">", fields.len());
        let mut chosen: HashMap<usize, usize> = HashMap::new();
        let mut tops = vec![];
        for (i, f) in fields.iter().enumerate() {
            let axis = [(&rows, "axisRow"), (&cols, "axisCol"), (&pages, "axisPage")].iter().find(|a| a.0.contains(&i)).map(|a| a.1);
            self.pivot_field(&mut o, f, axis, &values, i, &fields, &mut chosen, &mut tops);
        }
        o.push_str("</pivotFields>");
        for (name, v) in [("rowFields", &rows), ("colFields", &cols)] {
            if !v.is_empty() {
                let _ = write!(o, "<{name} count=\"{}\">", v.len());
                for x in v {
                    let _ = write!(o, "<field x=\"{}\"/>", if *x == usize::MAX { -2 } else { *x as i64 });
                }
                let _ = write!(o, "</{name}>");
            }
        }
        if !pages.is_empty() {
            let _ = write!(o, "<pageFields count=\"{}\">", pages.len());
            for p in &pages {
                let item = chosen.get(p).map(|i| format!(" item=\"{i}\"")).unwrap_or_default();
                let _ = write!(o, "<pageField fld=\"{p}\"{item} hier=\"-1\"/>");
            }
            o.push_str("</pageFields>");
        }
        if !values.is_empty() {
            let _ = write!(o, "<dataFields count=\"{}\">", values.len());
            for (i, v) in &values {
                let function = v.attr("function").unwrap_or("sum");
                let function = if function == "auto" { "sum" } else { function };
                let fx = FUNCTIONS.iter().find(|f| f.1 == function).map(|f| f.0);
                if fx.is_none() {
                    self.warning("Una tabla dinámica usa una función que Excel no tiene (como la mediana): al guardar queda como suma.");
                }
                let fx = fx.unwrap_or("sum");
                let source = &fields[*i].name;
                let name = v.attr("display-name").map(String::from).or_else(|| {
                    let k = labels.iter().position(|t| t.len() > source.len() && t.ends_with(source.as_str()))?;
                    Some(labels.remove(k))
                });
                let _ = write!(o, "<dataField name=\"{}\" fld=\"{i}\"", escaped(&name.unwrap_or_else(|| format!("{fx} - {source}"))));
                if fx != "sum" {
                    let _ = write!(o, " subtotal=\"{fx}\"");
                }
                let mut base = (0, 0u32);
                if let Some(r) = v.child("data-pilot-field-reference") {
                    if let Some(k) = REFERENCES.iter().find(|k| Some(k.1) == r.attr("type")) {
                        let _ = write!(o, " showDataAs=\"{}\"", k.0);
                        if let Some(b) = r.attr("field-name").and_then(|n| fields.iter().position(|f| f.name == n)) {
                            base.0 = b;
                            base.1 = match r.attr("member-type") {
                                Some("previous") => PREVIOUS,
                                Some("next") => NEXT,
                                _ => r.attr("member-name").and_then(|m| fields[b].position(m, f1904)).unwrap_or(0) as u32,
                            };
                        }
                    }
                }
                let percent = v.child("data-pilot-field-reference").and_then(|r| r.attr("type")).is_some_and(|t| t.ends_with("percentage"));
                let _ = write!(o, " baseField=\"{}\" baseItem=\"{}\"{}/>", base.0, base.1, if percent { " numFmtId=\"10\"" } else { "" });
            }
            o.push_str("</dataFields>");
        }
        o += &super::super::tables_kept::pivot_style(n, &self.own_tables.names);
        if !tops.is_empty() {
            let _ = write!(o, "<filters count=\"{}\">{}</filters>", tops.len(), tops.concat());
        }
        let mut own = String::new();
        // What each row is, for the charts not to draw the subtotals; without the last ones, that are totals.
        if (1..=super::pivot_lines::MAX_LEVELS).contains(&rows.len()) {
            let from = top + (first + cols.len()) as u32;
            let mut places = vec![];
            let mut at = tr.1;
            for i in &rows {
                places.push(at);
                at += !above(i) as u32;
            }
            let ends = if matches!(grand, "row" | "none") || rows == [usize::MAX] { 0 } else if rows.contains(&usize::MAX) { values.len() } else { 1 };
            let mut labels: Vec<Vec<(u32, Val)>> = vec![vec![]; (tr.2 + 1).saturating_sub(from).min(super::pivot_lines::MAX_LINES) as usize];
            cells(&self.sheets[target_sheet], (from, tr.1, tr.2, at.saturating_sub(1).max(tr.1)), texts, &mut |f, c, v, _| {
                if let Some(l) = labels.get_mut((f - from) as usize) {
                    l.push((c, v));
                }
            });
            let is = |level: usize, v: &Val| match (rows[level], v) {
                (usize::MAX, Val::Txt(t)) => values.iter().any(|x| x.1.attr("display-name") == Some(t)),
                (usize::MAX, _) => false,
                (i, Val::Txt(t)) => fields[i].position(t, f1904).is_some(),
                (i, v) => fields[i].position(&v.key().1, f1904).is_some(),
            };
            let lines = super::pivot_lines::lines(&labels, &places, ends, &is);
            if from + lines.len() as u32 == tr.2 + 1 {
                let _ = write!(own, " lines=\"{}\"", super::pivot_lines::told(&lines));
            }
        }
        if button {
            own.push_str(" filterButton=\"1\"");
        }
        for k in ["ignore-empty-rows", "identify-categories", "drill-down-on-double-click"] {
            if let Some(v) = n.attr(k).filter(|v| matches!(*v, "true" | "false")) {
                let _ = write!(own, " {k}=\"{v}\"");
            }
        }
        let hides = if first == 0 { format!("<ext uri=\"{TABLE_EXT}\" xmlns:x14=\"{X14_NS}\"><x14:pivotTableDefinition hideValuesRow=\"1\"/></ext>") } else { String::new() };
        if !own.is_empty() || !hides.is_empty() {
            let own = if own.is_empty() { own } else { format!("<ext uri=\"{EXT}\" xmlns:ro=\"{EXT_NS}\"><ro:odf{own}/></ext>") };
            let _ = write!(o, "<extLst>{hides}{own}</extLst>");
        }
        o.push_str("</pivotTableDefinition>");
        Ok((target_sheet, o, c))
    }

    #[allow(clippy::too_many_arguments)]
    fn pivot_field(&self, o: &mut String, f: &Field, axis: Option<&str>, values: &[(usize, &Node)], i: usize, fields: &[Field], chosen: &mut HashMap<usize, usize>, tops: &mut Vec<String>) {
        let f1904 = self.date1904;
        o.push_str("<pivotField");
        let Some(node) = f.axis else {
            if values.iter().any(|v| v.0 == i) {
                o.push_str(" dataField=\"1\"");
            }
            o.push_str(" compact=\"0\" outline=\"0\" showAll=\"0\"/>");
            return;
        };
        if let Some(t) = node.attr("display-name") {
            let _ = write!(o, " name=\"{}\"", escaped(t));
        }
        if let Some(a) = axis {
            let _ = write!(o, " axis=\"{a}\"");
        }
        if values.iter().any(|v| v.0 == i) {
            o.push_str(" dataField=\"1\"");
        }
        let level = node.child("data-pilot-level");
        let sub = |k: &str| level.and_then(|l| l.child(k));
        let info = sub("data-pilot-layout-info");
        // The compact form is in an attribute of LibreOffice, next to the tabular one for the others.
        let compact = compact_form(node);
        let mode = info.filter(|_| !compact).and_then(|x| x.attr("table:layout-mode").or(x.attr("layout-mode"))).unwrap_or(if compact { "compact-layout" } else { "tabular-layout" });
        let _ = write!(o, " compact=\"{}\"", compact as u8);
        if mode == "tabular-layout" {
            o.push_str(" outline=\"0\"");
        }
        if mode == "outline-subtotals-bottom" || compact && info.is_some_and(|x| x.attr("subtotals") == Some("bottom")) {
            o.push_str(" subtotalTop=\"0\"");
        }
        let _ = write!(o, " showAll=\"{}\"", level.is_some_and(|l| yes(l, "show-empty")) as u8);
        if sub("data-pilot-layout-info").is_some_and(|x| yes(x, "add-empty-lines")) {
            o.push_str(" insertBlankRow=\"1\"");
        }
        if axis == Some("axisPage") {
            o.push_str(" multipleItemSelectionAllowed=\"1\"");
        }
        let value_of = |x: Option<&Node>| x.and_then(|x| x.attr("data-field")).and_then(|d| values.iter().position(|v| v.1.attr("display-name") == Some(d) || fields[v.0].name == d));
        let sort = sub("data-pilot-sort-info");
        let sort_mode = sort.and_then(|s| s.attr("sort-mode")).unwrap_or("name");
        if !matches!(sort_mode, "manual" | "none") {
            let _ = write!(o, " sortType=\"{}\"", if sort.and_then(|s| s.attr("order")) == Some("descending") { "descending" } else { "ascending" });
        } else if sort_mode == "manual" && sort.is_some_and(|s| s.attr("ro:order") == Some("descending")) {
            o.push_str(" sortType=\"descending\"");
        }
        if let Some(d) = sub("data-pilot-display-info").filter(|d| yes(d, "enabled") && matches!(axis, Some("axisRow" | "axisCol")) && !values.is_empty()) {
            let small = if d.attr("display-member-mode") == Some("from-bottom") { " top=\"0\"" } else { "" };
            let n = d.num::<u32>("member-count").unwrap_or(10).clamp(1, 100_000);
            tops.push(format!("<filter fld=\"{i}\" type=\"count\" evalOrder=\"-1\" id=\"{}\" iMeasureFld=\"{}\"><autoFilter ref=\"A1\"><filterColumn colId=\"0\"><top10{small} val=\"{n}\" filterVal=\"{n}\"/></filterColumn></autoFilter></filter>", tops.len() + 1, value_of(Some(d)).unwrap_or(0)));
        }
        let subtotals: Vec<&str> = sub("data-pilot-subtotals").iter().flat_map(|s| s.all_items("data-pilot-subtotal")).filter_map(|s| s.attr("function")).collect();
        if !subtotals.contains(&"auto") {
            o.push_str(" defaultSubtotal=\"0\"");
        }
        let own: Vec<_> = SUBTOTALS.iter().filter(|s| subtotals.contains(&s.2)).collect();
        own.iter().for_each(|s| {
            let _ = write!(o, " {}=\"1\"", s.0);
        });
        // The items, in their order.
        let mut state: HashMap<usize, (&Node, usize)> = HashMap::new();
        for (k, m) in sub("data-pilot-members").iter().flat_map(|m| m.all_items("data-pilot-member")).take(MAX_ITEMS).enumerate() {
            if let Some(p) = m.attr("name").and_then(|n| f.position(n, f1904)) {
                state.entry(p).or_insert((m, k));
            }
        }
        let mut order: Vec<usize> = (0..f.count()).collect();
        if sort_mode == "manual" {
            order.light_sort_by_key(|i| state.get(i).map_or(usize::MAX, |s| s.1));
        }
        if let Some(p) = node.attr("selected-page").filter(|p| !p.is_empty() && axis == Some("axisPage") && !yes(node, "ignore-selected-page")) {
            if let Some(k) = f.position(p, f1904).and_then(|x| order.iter().position(|y| *y == x)) {
                chosen.insert(i, k);
            }
        }
        let automatic = subtotals.contains(&"auto");
        let total = order.len() + automatic as usize + own.len();
        if total == 0 {
            o.push_str("/>");
            return;
        }
        let _ = write!(o, "><items count=\"{total}\">");
        for x in order {
            o.push_str("<item");
            if let Some((m, _)) = state.get(&x) {
                if let Some(t) = m.attr("display-name") {
                    let _ = write!(o, " n=\"{}\"", escaped(t));
                }
                if m.attr("display") == Some("false") {
                    o.push_str(" h=\"1\"");
                }
                if m.attr("show-details") == Some("false") {
                    o.push_str(" sd=\"0\"");
                }
            }
            let _ = write!(o, " x=\"{x}\"/>");
        }
        if automatic {
            o.push_str("<item t=\"default\"/>");
        }
        own.iter().for_each(|s| {
            let _ = write!(o, "<item t=\"{}\"/>", s.1);
        });
        o.push_str("</items>");
        if sort_mode == "data" {
            if let Some(v) = value_of(sort) {
                let _ = write!(o, "<autoSortScope><pivotArea dataOnly=\"0\" outline=\"0\" fieldPosition=\"0\"><references count=\"1\"><reference field=\"4294967294\" count=\"1\" selected=\"0\"><x v=\"{v}\"/></reference></references></pivotArea></autoSortScope>");
            }
        }
        if level.is_some_and(|l| yes(l, "repeat-item-labels")) {
            let _ = write!(o, "<extLst><ext uri=\"{X14_EXT}\" xmlns:x14=\"{X14_NS}\"><x14:pivotField fillDownLabels=\"1\"/></ext></extLst>");
        }
        o.push_str("</pivotField>");
    }
}

fn shared_items(o: &mut String, v: &[Val], dates: bool, f1904: bool) {
    if v.is_empty() {
        o.push_str("<sharedItems/>");
        return;
    }
    let nums: Vec<f64> = v.iter().filter_map(|x| if let Val::Num(n) = x { Some(*n) } else { None }).collect();
    let texts = v.iter().any(|x| matches!(x, Val::Txt(_) | Val::Bool(_) | Val::Err(_)));
    let empty = v.contains(&Val::Empty);
    o.push_str("<sharedItems");
    if !nums.is_empty() {
        if !texts {
            if !empty {
                o.push_str(" containsSemiMixedTypes=\"0\"");
            }
            if dates {
                o.push_str(" containsNonDate=\"0\" containsDate=\"1\"");
            }
            o.push_str(" containsString=\"0\"");
        } else {
            if dates {
                o.push_str(" containsDate=\"1\"");
            }
            o.push_str(" containsMixedTypes=\"1\"");
        }
        let (a, b) = nums.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |m, x| (m.0.min(*x), m.1.max(*x)));
        if dates {
            let _ = write!(o, " minDate=\"{}\" maxDate=\"{}\"", iso(a, f1904), iso(b.floor() + 1., f1904));
        } else {
            o.push_str(" containsNumber=\"1\"");
            if nums.iter().all(|x| x.fract() == 0.) {
                o.push_str(" containsInteger=\"1\"");
            }
            let _ = write!(o, " minValue=\"{a}\" maxValue=\"{b}\"");
        }
    }
    if empty {
        o.push_str(" containsBlank=\"1\"");
    }
    let _ = write!(o, " count=\"{}\">", v.len());
    for x in v {
        let _ = match x {
            Val::Num(n) if dates => write!(o, "<d v=\"{}\"/>", iso(*n, f1904)),
            Val::Num(n) => write!(o, "<n v=\"{n}\"/>"),
            Val::Txt(t) => write!(o, "<s v=\"{}\"/>", escaped(t)),
            Val::Bool(b) => write!(o, "<b v=\"{}\"/>", *b as u8),
            Val::Err(e) => write!(o, "<e v=\"{}\"/>", escaped(e)),
            Val::Empty => write!(o, "<m/>"),
        };
    }
    o.push_str("</sharedItems>");
}
