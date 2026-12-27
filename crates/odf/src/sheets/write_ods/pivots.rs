//! Pivot tables of the XLSX as `table:data-pilot-table`.
use ooxml::light_sort::LightSort as _;
use super::super::pivot::*;
use super::{dir, escaped, range, range_address, Xlsx};
use super::super::read_ods::date_serial;
use ooxml::xml::{Ev, Node, Reader};
use ooxml::{Package, Relationships};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

type Area = (u32, u32, u32, u32);
/// Rows of the source looked at to know how its numbers are shown.
const MAX_ROWS_LOOKED: u32 = 10_000;

fn on(n: &Node, k: &str) -> bool {
    matches!(n.attr(k), Some("1" | "true"))
}
fn off(n: &Node, k: &str) -> bool {
    matches!(n.attr(k), Some("0" | "false"))
}

/// How ODF calls an item of the cache.
fn item_name(n: &Node) -> String {
    let v = n.attr("v").unwrap_or("");
    match &*n.name {
        "n" => v.parse::<f64>().map_or_else(|_| v.into(), number),
        "b" => if matches!(v, "1" | "true") { "TRUE" } else { "FALSE" }.into(),
        "d" => v.strip_suffix("T00:00:00").unwrap_or(v).into(),
        "m" => String::new(),
        _ => v.into(),
    }
}

/// Where each item of the cache would be in order: numbers, texts and the others.
fn ranks(v: &[Node]) -> Vec<usize> {
    let key = |n: &Node| {
        let v = n.attr("v").unwrap_or("");
        let class = match &*n.name {
            "n" | "d" => 0u8,
            "s" => 1,
            "b" => 2,
            "e" => 3,
            _ => 4,
        };
        (class, if &*n.name == "n" { v.parse::<f64>().unwrap_or(0.) } else { 0. }, v.to_lowercase())
    };
    let keys: Vec<_> = v.iter().map(key).collect();
    let mut order: Vec<usize> = (0..v.len()).collect();
    ooxml::light_sort::sort_positions(&mut order, &mut |a, b| keys[a].0.cmp(&keys[b].0).then(keys[a].1.total_cmp(&keys[b].1)).then_with(|| keys[a].2.cmp(&keys[b].2)));
    let mut out = vec![0; v.len()];
    order.into_iter().enumerate().for_each(|(k, i)| out[i] = k);
    out
}

/// A field of the cache.
struct Field {
    name: String,
    /// Names of its items (those of the groups, if it has them).
    items: Vec<String>,
    /// The place each one would have in order; nothing if they already are.
    ranks: Vec<usize>,
    /// `data-pilot-groups`, if it groups.
    groups: String,
    calculated: bool,
}

/// What is written in the first row of a range, as the names of its fields are read from it.
fn titles(xml: &mut dyn std::io::Read, r: Area, texts: &super::Texts) -> Vec<String> {
    let mut out = vec![String::new(); (r.3 - r.1 + 1) as usize];
    let Ok(mut l) = Reader::new(xml) else { return out };
    let (mut row, mut next) = (0u32, 0u32);
    while let Ok(ev) = l.next() {
        match ev {
            Ev::Open if l.name() == b"row" => {
                row = l.attr_num::<u32>("r").map_or(row + 1, |x| x.saturating_sub(1));
                next = 0;
                if row > r.0 {
                    break;
                }
            }
            Ev::Open if l.name() == b"c" && row == r.0 => {
                let Ok(c) = l.node() else { break };
                let letters: Option<String> = c.attr("r").map(|x| x.chars().take_while(char::is_ascii_alphabetic).collect());
                let col = letters.map_or(next, |x| super::super::col_number(&x).unwrap_or(u32::MAX - 1));
                next = col.saturating_add(1);
                if !(r.1..=r.3).contains(&col) {
                    continue;
                }
                let v = c.child("v").map_or("", |v| v.text.trim());
                out[(col - r.1) as usize] = match c.attr("t").unwrap_or("n") {
                    "s" => v.parse::<usize>().ok().and_then(|i| texts.get(i)).unwrap_or_default().to_string(),
                    "n" => v.parse::<f64>().map_or_else(|_| v.into(), number),
                    "b" => if v == "1" { "TRUE" } else { "FALSE" }.into(),
                    "inlineStr" => {
                        let mut t = String::new();
                        if let Some(x) = c.child("is") {
                            x.walk(&mut |x| if x.is("t") { t.push_str(&x.text) });
                        }
                        ooxml::unescape(&mut t);
                        t
                    }
                    _ => {
                        let mut t = c.child("v").map_or(String::new(), |v| v.text.clone());
                        ooxml::unescape(&mut t);
                        t
                    }
                };
            }
            Ev::End => break,
            _ => {}
        }
    }
    out
}

/// The first number of each column of a range, which is what says how its items are shown.
fn first_styles(xml: &mut dyn std::io::Read, r: Area) -> Vec<Option<usize>> {
    let mut out = vec![None; (r.3 - r.1 + 1) as usize];
    let Ok(mut l) = Reader::new(xml) else { return out };
    let (mut row, mut at, mut left) = (0u32, None, out.len());
    let mut next = 0u32;
    while left > 0 {
        match l.next() {
            Ok(Ev::Open) => match l.name() {
                b"row" => {
                    row = l.attr_num::<u32>("r").map_or(row + 1, |x| x.saturating_sub(1));
                    next = 0;
                    if row > r.2.min(r.0.saturating_add(MAX_ROWS_LOOKED)) {
                        break;
                    }
                }
                b"c" => {
                    let letters: Option<String> = l.attr("r").map(|x| x.chars().take_while(char::is_ascii_alphabetic).collect());
                    let col = letters.map_or(next, |x| super::super::col_number(&x).unwrap_or(u32::MAX - 1));
                    next = col.saturating_add(1);
                    let plain = matches!(l.attr_bool(b"t"), None | Some(b"n"));
                    at = (plain && row > r.0 && (r.1..=r.3).contains(&col)).then(|| ((col - r.1) as usize, l.attr_num::<usize>("s").unwrap_or(0)));
                }
                b"v" => {
                    if let Some((c, s)) = at.take().filter(|x| out[x.0].is_none()) {
                        out[c] = Some(s);
                        left -= 1;
                    }
                }
                _ => {}
            },
            Ok(Ev::End) | Err(_) => break,
            _ => {}
        }
    }
    out
}

/// `named` gives the names of the items of a column as the cells of its source show them.
fn fields(cache: &Node, named: &dyn Fn(usize, &Node) -> Option<String>) -> Vec<Field> {
    let nodes: Vec<&Node> = cache.child("cacheFields").iter().flat_map(|f| f.all_items("cacheField")).take(MAX_FIELDS).collect();
    let shared = |i: usize| -> Vec<String> {
        let Some(s) = nodes[i].child("sharedItems") else { return vec![] };
        let shown: Vec<String> = s.children.iter().take(MAX_ITEMS).map(|n| named(i, n).unwrap_or_else(|| item_name(n))).collect();
        // Two that look the same would be one: those keep their whole value.
        let mut times: HashMap<String, usize> = HashMap::new();
        shown.iter().for_each(|x| *times.entry(x.to_lowercase()).or_default() += 1);
        s.children.iter().zip(shown).map(|(n, x)| if times[&x.to_lowercase()] > 1 { item_name(n) } else { x }).collect()
    };
    nodes
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let mut x = Field { name: f.attr("name").unwrap_or("").into(), items: vec![], ranks: vec![], groups: String::new(), calculated: f.attr("formula").is_some() };
            let group = f.child("fieldGroup").filter(|g| g.child("groupItems").is_some());
            let Some(g) = group else {
                x.items = shared(i);
                x.ranks = f.child("sharedItems").map(|s| ranks(&s.children[..x.items.len().min(s.children.len())])).unwrap_or_default();
                return x;
            };
            x.items = g.child("groupItems").map(|s| s.children.iter().take(MAX_ITEMS).map(item_name).map(|n| if n == "(blank)" { String::new() } else { n }).collect()).unwrap_or_default();
            let base = g.num::<usize>("base").filter(|b| *b < nodes.len()).unwrap_or(i);
            let source = if base == i { String::new() } else { format!(" table:source-field-name=\"{}\"", escaped(nodes[base].attr("name").unwrap_or(""))) };
            if let Some(r) = g.child("rangePr") {
                let by = r.attr("groupBy").filter(|b| *b != "range");
                let end = |auto: &str, number: &str, date: &str, is_date: bool| match (off(r, auto), r.attr(if is_date { date } else { number })) {
                    (true, Some(v)) => v.to_string(),
                    _ => "auto".into(),
                };
                let dates = by.is_some();
                let (a, b) = (end("autoStart", "startNum", "startDate", dates), end("autoEnd", "endNum", "endDate", dates));
                // LibreOffice says that days go in groups of several by leaving the unit out.
                let several = by == Some("days") && r.num::<f64>("groupInterval").is_some_and(|n| n > 1.);
                let by = by.filter(|_| !several);
                let (a, b) = (a.trim_end_matches("T00:00:00").to_string(), b.trim_end_matches("T00:00:00").to_string());
                let kind = |v: &str| if dates && (several || v != "auto") { "date-" } else { "" };
                let step = r.num::<f64>("groupInterval").unwrap_or(if dates { 0. } else { 1. });
                x.groups = format!(
                    "<table:data-pilot-groups{source}{} table:{}start=\"{}\" table:{}end=\"{}\" table:step=\"{}\"/>",
                    by.map(|b| format!(" table:grouped-by=\"{}\"", escaped(b))).unwrap_or_default(),
                    kind(&a),
                    escaped(&a),
                    kind(&b),
                    escaped(&b),
                    number(step)
                );
            } else if let Some(d) = g.child("discretePr") {
                let base_items = shared(base);
                let mut members: Vec<Vec<&str>> = vec![vec![]; x.items.len()];
                for (k, e) in d.children.iter().enumerate().take(base_items.len()) {
                    if let Some(m) = e.num::<usize>("v").and_then(|v| members.get_mut(v)) {
                        m.push(&base_items[k]);
                    }
                }
                x.groups = format!("<table:data-pilot-groups{source}>");
                for (name, m) in x.items.iter().zip(&members) {
                    // An item alone with its own name is not in any group.
                    if m.is_empty() || m.len() == 1 && m[0] == name {
                        continue;
                    }
                    let _ = write!(x.groups, "<table:data-pilot-group table:name=\"{}\">", escaped(name));
                    for i in m {
                        let _ = write!(x.groups, "<table:data-pilot-group-member table:name=\"{}\"/>", escaped(i));
                    }
                    x.groups.push_str("</table:data-pilot-group>");
                }
                x.groups.push_str("</table:data-pilot-groups>");
            }
            x
        })
        .collect()
}

/// Only the items with the biggest or the smallest values.
struct Top {
    count: u32,
    smallest: bool,
    by: usize,
}
impl Top {
    fn read(f: &Node) -> Option<Top> {
        let ten = f.find("top10").filter(|x| f.attr("type") == Some("count") && !on(x, "percent"))?;
        Some(Top { count: ten.num::<f64>("val").filter(|v| *v >= 1.)? as u32, smallest: off(ten, "top"), by: f.num("iMeasureFld").unwrap_or(0) })
    }
}

impl Xlsx {
    /// Adds the pivot tables of a sheet.
    pub(super) fn pivots(&mut self, q: &mut Package, sheet: &str, rels: &Relationships) {
        let mut parts: Vec<&str> = rels.values().filter(|r| r.kind == "pivotTable").map(|r| r.target.as_str()).collect();
        // `pivotTable10` after `pivotTable9`.
        parts.light_sort_by_key(|p| (p.len(), *p));
        for p in parts.into_iter().take(MAX_TABLES) {
            match self.pivot(q, sheet, p) {
                Ok(x) => self.pivots.push_str(&x),
                Err(e) => self.warning(e),
            }
        }
    }

    /// Range the cache takes its data from, as an ODF address.
    fn pivot_source(&self, q: &mut Package, cache: &Node) -> Result<(String, Area), &'static str> {
        const OUTSIDE: &str = "Una tabla dinámica toma sus datos de fuera del libro: en ODS se guarda como datos normales.";
        const GONE: &str = "El origen de una tabla dinámica ya no existe: en ODS se guarda como datos normales.";
        let s = cache.child("cacheSource").ok_or(OUTSIDE)?;
        let w = s.child("worksheetSource").filter(|w| s.attr("type").is_none_or(|t| t == "worksheet") && w.rel("id").is_none()).ok_or(OUTSIDE)?;
        if let Some(r) = w.attr("ref").and_then(range) {
            let h = w.attr("sheet").and_then(|n| self.sheets.iter().find(|h| h.eq_ignore_ascii_case(n))).ok_or(GONE)?;
            return Ok((h.clone(), r));
        }
        let name = w.attr("name").ok_or(GONE)?;
        // A table of the workbook or a defined name.
        let part = q.primary().map_err(|_| GONE)?;
        let workbook = q.xml(&part).map_err(|_| GONE)?;
        let book_rels = q.relationships(&part);
        for h in workbook.child("sheets").iter().flat_map(|s| s.all_items("sheet")) {
            let Some(target) = h.rel("id").and_then(|i| book_rels.get(i)).map(|r| r.target.clone()) else { continue };
            for t in q.relationships(&target).values().filter(|r| r.kind == "table") {
                let Ok(t) = q.xml(&t.target) else { continue };
                if t.attr("displayName").or(t.attr("name")).is_some_and(|n| n.eq_ignore_ascii_case(name)) {
                    let mut r = t.attr("ref").and_then(range).ok_or(GONE)?;
                    r.2 -= t.num::<u32>("totalsRowCount").unwrap_or(0).min(r.2 - r.0);
                    return Ok((h.attr("name").unwrap_or("").into(), r));
                }
            }
        }
        let d = workbook.child("definedNames").iter().flat_map(|d| d.all_items("definedName")).find(|d| d.attr("name").is_some_and(|n| n.eq_ignore_ascii_case(name))).ok_or(GONE)?;
        let (h, r) = d.text.trim().rsplit_once('!').ok_or(GONE)?;
        let h = h.trim_matches('\'').replace("''", "'");
        let h = self.sheets.iter().find(|x| x.eq_ignore_ascii_case(&h)).ok_or(GONE)?;
        Ok((h.clone(), range(r).ok_or(GONE)?))
    }

    /// The part of a sheet.
    fn part_of(q: &mut Package, sheet: &str) -> Option<String> {
        let part = q.primary().ok()?;
        let id = q.xml(&part).ok()?.child("sheets")?.all_items("sheet").find(|h| h.attr("name") == Some(sheet))?.rel("id")?.to_string();
        q.relationships(&part).get(&id).map(|r| r.target.clone())
    }

    /// OpenDocument finds the fields by the titles there are now in the source: if somebody has written
    /// other ones since the table was made, those are their names.
    fn rename_fields(&self, q: &mut Package, (sheet, r): &(String, Area), cache: &mut Node) -> Result<(), &'static str> {
        const MOVED: &str = "Las columnas del origen de una tabla dinámica ya no son las que eran: en ODS se guarda como datos normales.";
        let Some(p) = Self::part_of(q, sheet) else { return Ok(()) };
        q.rows_again();
        let now = q.with_rows(&p, |x| Ok(titles(x, *r, &self.texts))).unwrap_or_default();
        let Some(all) = cache.children.iter_mut().find(|x| x.is("cacheFields")) else { return Ok(()) };
        let mut own: Vec<&mut Node> = all.children.iter_mut().filter(|f| f.is("cacheField") && !off(f, "databaseField")).collect();
        let is = |f: &Node, t: &str| f.attr("name").unwrap_or("").trim().eq_ignore_ascii_case(t.trim());
        if own.len() != now.len() {
            // Some came or went: only those that are still there can be found.
            return if own.iter().all(|f| now.iter().any(|t| is(f, t))) { Ok(()) } else { Err(MOVED) };
        }
        let other: Vec<usize> = (0..now.len()).filter(|i| !is(own[*i], &now[*i])).collect();
        // They are the same ones in another order.
        if other.iter().any(|i| own.iter().any(|f| is(f, &now[*i]))) {
            return if own.iter().all(|f| now.iter().any(|t| is(f, t))) { Ok(()) } else { Err(MOVED) };
        }
        for i in other {
            // One without a title has the name that is given to it when it is read.
            let name = if now[i].is_empty() { format!("Column{}", i + 1) } else { now[i].clone() };
            own[i].set_attr("name", &name);
        }
        Ok(())
    }

    /// The styles of the numbers of each column of the source.
    fn source_styles(&mut self, q: &mut Package, (sheet, r): &(String, Area)) -> Vec<Option<usize>> {
        let part = Self::part_of(q, sheet);
        let mut out = vec![];
        if let Some(p) = part {
            q.rows_again();
            let _ = q.with_rows(&p, |x| {
                out = first_styles(x, *r);
                Ok(())
            });
        }
        out.iter().flatten().for_each(|s| {
            self.class(*s);
        });
        out
    }

    #[allow(clippy::too_many_lines)]
    fn pivot(&mut self, q: &mut Package, sheet: &str, part: &str) -> Result<String, &'static str> {
        const BAD: &str = "Una tabla dinámica está dañada: en ODS se guarda como datos normales.";
        let t = q.xml(part).map_err(|_| BAD)?;
        let cache = q.relationships(part).values().find(|r| r.kind == "pivotCacheDefinition").map(|r| r.target.clone()).ok_or(BAD)?;
        let mut cache = q.xml(&cache).map_err(|_| BAD)?;
        let source = self.pivot_source(q, &cache)?;
        self.rename_fields(q, &source, &mut cache)?;
        let styles = self.source_styles(q, &source);
        let source = range_address(&source.0, &source.1);
        let fields = fields(&cache, &|i, n| {
            let v = n.attr("v")?;
            let v = match &*n.name {
                "n" => v.parse().ok()?,
                "d" => date_serial(v, self.f1904)?,
                _ => return None,
            };
            Some(self.show((*styles.get(i)?)?.min(self.xfs.len() - 1), v)).filter(|t| !t.is_empty() && !t.starts_with('#'))
        });
        let loc = t.child("location").ok_or(BAD)?;
        let at: Area = loc.attr("ref").and_then(range).ok_or(BAD)?;
        let own = t.child("extLst").and_then(|e| e.all_items("ext").find(|e| e.attr("uri") == Some(EXT))).and_then(|e| e.child("odf"));
        let filters: Vec<&Node> = t.child("filters").iter().flat_map(|f| f.all_items("filter")).collect();
        let tops: HashMap<usize, Top> = filters.iter().filter_map(|f| Some((f.num("fld")?, Top::read(f)?))).collect();
        if tops.len() < filters.len() {
            self.warning("Los filtros por etiqueta o por valor de una tabla dinámica no se guardan en ODS.");
        }
        let axis = |n: &str| -> Vec<Option<usize>> {
            t.child(n)
                .iter()
                .flat_map(|x| x.all_items("field"))
                .filter_map(|f| f.num::<i64>("x"))
                .filter(|x| *x == -2 || (0..fields.len() as i64).contains(x))
                .map(|x| usize::try_from(x).ok())
                .take(MAX_FIELDS)
                .collect()
        };
        let (rows, cols) = (axis("rowFields"), axis("colFields"));
        let pages: Vec<(usize, Option<usize>)> = t.child("pageFields").iter().flat_map(|p| p.all_items("pageField")).filter_map(|p| Some((p.num::<usize>("fld").filter(|f| *f < fields.len())?, p.num("item")))).take(MAX_FIELDS).collect();
        let values: Vec<&Node> = t.child("dataFields").iter().flat_map(|d| d.all_items("dataField")).take(MAX_FIELDS).collect();
        let table_fields: Vec<&Node> = t.child("pivotFields").iter().flat_map(|p| p.all_items("pivotField")).take(fields.len()).collect();
        let calculated = |i: usize| fields.get(i).is_some_and(|f| f.calculated);
        if fields.iter().any(|f| f.calculated) {
            self.warning("Los campos calculados de una tabla dinámica no se guardan en ODS.");
        }

        // Where it is: the filters go above, with an empty row, and the button above them.
        let page_rows = if pages.is_empty() { 0 } else { loc.num::<u32>("rowPageCount").unwrap_or(pages.len() as u32).max(1) };
        let button = own.is_some_and(|o| on(o, "filterButton"));
        let above = page_rows + button as u32;
        let up = if above > 0 { above + 1 } else { 0 };
        let (button, up) = if up <= at.0 { (button, up) } else { (false, if page_rows > 0 { page_rows + 1 } else { 0 }.min(at.0)) };
        let first = at.0 - up;
        let mut buttons = vec![];
        if button {
            buttons.push((first, at.1));
        }
        buttons.extend((0..pages.len() as u32).map(|i| (first + button as u32 + i, at.1)).filter(|p| p.0 < at.0));
        let names_row = at.0 + cols.len() as u32;
        buttons.extend((0..rows.len() as u32).map(|i| (names_row, at.1 + i)));
        buttons.extend((0..cols.len() as u32).map(|i| (at.0, at.1 + rows.len().max(1) as u32 + i)));
        let buttons: Vec<String> = buttons.into_iter().filter(|b| b.0 <= at.2 && b.1 <= at.3).map(|b| dir(sheet, b.0, b.1)).collect();
        let mut o = format!(
            "<table:data-pilot-table table:name=\"{}\" table:target-range-address=\"{}\" table:buttons=\"{}\"",
            escaped(t.attr("name").unwrap_or("DataPilot")),
            escaped(&format!("{}:{}", dir(sheet, first, at.1), dir(sheet, at.2, at.3))),
            escaped(&buttons.join(" "))
        );
        match (off(&t, "rowGrandTotals"), off(&t, "colGrandTotals")) {
            (false, false) => {}
            (false, true) => o.push_str(" table:grand-total=\"row\""),
            (true, false) => o.push_str(" table:grand-total=\"column\""),
            (true, true) => o.push_str(" table:grand-total=\"none\""),
        }
        if !button {
            o.push_str(" table:show-filter-button=\"false\"");
        }
        if !off(&t, "showDrill") {
            o.push_str(" loext:show-drill-down-buttons=\"true\"");
        }
        o += &super::super::tables_kept::pivot_look(&t, &self.own_tables);
        for k in ["ignore-empty-rows", "identify-categories", "drill-down-on-double-click"] {
            if let Some(v) = own.and_then(|o| o.attr(k)) {
                let _ = write!(o, " table:{k}=\"{}\"", escaped(v));
            }
        }
        o.push('>');
        if let Some(c) = t.attr("grandTotalCaption") {
            let _ = write!(o, "<tableooo:data-pilot-grand-total table:display=\"true\" table:orientation=\"both\" tableooo:display-name=\"{}\"/>", escaped(c));
        }
        let _ = write!(o, "<table:source-cell-range table:cell-range-address=\"{}\"/>", escaped(&source));
        let mut written = HashSet::new();
        // The names of the values take the form of the table.
        let form = if !off(&t, "compactData") {
            "table:layout-mode=\"tabular-layout\" loext:layout-mode=\"compact-layout\""
        } else if on(&t, "outlineData") {
            "table:layout-mode=\"outline-subtotals-top\""
        } else {
            "table:layout-mode=\"tabular-layout\""
        };
        let layout = |o: &mut String, orientation: &str| {
            let _ = write!(o, "<table:data-pilot-field table:source-field-name=\"\" table:is-data-layout-field=\"true\" table:orientation=\"{orientation}\" table:used-hierarchy=\"-1\" table:function=\"auto\"><table:data-pilot-level table:show-empty=\"false\"><table:data-pilot-layout-info table:add-empty-lines=\"false\" {form}/></table:data-pilot-level></table:data-pilot-field>");
        };
        let mut layout_done = false;
        for (list, orientation) in [(&rows, "row"), (&cols, "column")] {
            for f in list {
                match f {
                    Some(f) if !calculated(*f) => {
                        written.insert(*f);
                        self.pivot_field(&mut o, orientation, &fields, *f, table_fields.get(*f).copied(), &values, tops.get(f), "");
                    }
                    Some(_) => {}
                    None => {
                        layout(&mut o, orientation);
                        layout_done = true;
                    }
                }
            }
        }
        if values.len() > 1 && !layout_done {
            layout(&mut o, if on(&t, "dataOnRows") { "row" } else { "column" });
        }
        for (f, item) in pages.iter().filter(|p| !calculated(p.0)) {
            written.insert(*f);
            let x = table_fields.get(*f).copied();
            // The position counts in the items of the table, that point to those of the cache.
            let page = item.and_then(|i| x?.child("items")?.all_items("item").nth(i)?.num::<usize>("x")).and_then(|x| fields[*f].items.get(x));
            let page = page.map(|p| format!(" table:selected-page=\"{}\"", escaped(p))).unwrap_or_default();
            self.pivot_field(&mut o, "page", &fields, *f, x, &values, None, &page);
        }
        // Fields out of the axes keep their groups and hidden items.
        for (i, x) in table_fields.iter().enumerate() {
            if !written.contains(&i) && !calculated(i) && (!fields[i].groups.is_empty() || x.attr("name").is_some_and(|n| n != fields[i].name) || x.child("items").is_some_and(|l| l.children.iter().any(|e| on(e, "h") || e.attr("n").is_some()))) {
                self.pivot_field(&mut o, "hidden", &fields, i, Some(x), &values, None, "");
            }
        }
        for v in &values {
            let Some(f) = v.num::<usize>("fld").filter(|f| *f < fields.len() && !calculated(*f)) else { continue };
            let name = &fields[f].name;
            let function = FUNCTIONS.iter().find(|k| Some(k.0) == v.attr("subtotal")).map_or("sum", |k| k.1);
            let _ = write!(o, "<table:data-pilot-field table:source-field-name=\"{}\" table:orientation=\"data\" table:used-hierarchy=\"-1\" table:function=\"{function}\"", escaped(name));
            // LibreOffice makes up `Sum - Field` by itself, in its own language.
            if let Some(n) = v.attr("name").filter(|n| !n.ends_with(&format!(" - {name}"))) {
                let _ = write!(o, " tableooo:display-name=\"{}\"", escaped(n));
            }
            o.push_str("><table:data-pilot-level table:show-empty=\"false\"/>");
            match v.attr("showDataAs").filter(|s| *s != "normal") {
                None => {}
                Some(s) => match REFERENCES.iter().find(|k| k.0 == s) {
                    Some(k) => {
                        let _ = write!(o, "<table:data-pilot-field-reference table:type=\"{}\"", k.1);
                        if let Some(b) = v.num::<usize>("baseField").filter(|_| BASED.contains(&s)).and_then(|b| fields.get(b)) {
                            let _ = write!(o, " table:field-name=\"{}\"", escaped(&b.name));
                            match v.num::<u32>("baseItem").unwrap_or(0) {
                                PREVIOUS => o.push_str(" table:member-type=\"previous\""),
                                NEXT => o.push_str(" table:member-type=\"next\""),
                                i => {
                                    let _ = write!(o, " table:member-type=\"named\" table:member-name=\"{}\"", escaped(b.items.get(i as usize).map_or("", |s| s)));
                                }
                            }
                        }
                        o.push_str("/>");
                    }
                    None => self.warning("Una tabla dinámica enseña sus valores de una forma que ODS no tiene: se guardan tal cual."),
                },
            }
            o.push_str("</table:data-pilot-field>");
        }
        o.push_str("</table:data-pilot-table>");
        Ok(o)
    }

    #[allow(clippy::too_many_arguments)]
    fn pivot_field(&mut self, o: &mut String, orientation: &str, fields: &[Field], i: usize, x: Option<&Node>, values: &[&Node], top: Option<&Top>, extra: &str) {
        let f = &fields[i];
        let _ = write!(o, "<table:data-pilot-field table:source-field-name=\"{}\" table:orientation=\"{orientation}\" table:used-hierarchy=\"-1\" table:function=\"auto\"{extra}", escaped(&f.name));
        if let Some(n) = x.and_then(|x| x.attr("name")).filter(|n| *n != f.name) {
            let _ = write!(o, " tableooo:display-name=\"{}\"", escaped(n));
        }
        o.push('>');
        let Some(x) = x else {
            let _ = write!(o, "<table:data-pilot-level table:show-empty=\"false\"/>{}</table:data-pilot-field>", f.groups);
            return;
        };
        let repeat = x.child("extLst").and_then(|e| e.find("pivotField")).is_some_and(|p| on(p, "fillDownLabels"));
        // In OOXML it is on unless it says otherwise; Excel and LibreOffice write it always.
        let _ = write!(o, "<table:data-pilot-level table:show-empty=\"{}\"{}>", x.attr("showAll").is_some() && !off(x, "showAll"), if repeat { " calcext:repeat-item-labels=\"true\"" } else { "" });
        let list: Vec<&Node> = x.child("items").iter().flat_map(|l| l.all_items("item")).take(MAX_ITEMS + SUBTOTALS.len()).collect();
        let mut subtotals = String::new();
        let mut sub = |f: &str| {
            let _ = write!(subtotals, "<table:data-pilot-subtotal table:function=\"{f}\"/>");
        };
        let own: Vec<_> = SUBTOTALS.iter().filter(|s| on(x, s.0)).collect();
        if own.is_empty() && !off(x, "defaultSubtotal") && matches!(orientation, "row" | "column") {
            sub("auto");
        }
        own.iter().for_each(|s| sub(s.2));
        if !subtotals.is_empty() {
            let _ = write!(o, "<table:data-pilot-subtotals>{subtotals}</table:data-pilot-subtotals>");
        }
        // Only those with something to say, unless their order is by hand.
        let members: Vec<(&Node, &str)> = list.iter().filter(|e| e.attr("t").is_none_or(|t| t == "data")).filter_map(|e| Some((*e, f.items.get(e.num::<usize>("x")?)?.as_str()))).collect();
        let sort = x.attr("sortType").unwrap_or("manual");
        let positions: Vec<usize> = members.iter().filter_map(|m| m.0.num::<usize>("x")).map(|i| f.ranks.get(i).copied().unwrap_or(i)).collect();
        // Up, but not by their names: Excel has its own lists, as the months.
        let back = sort == "descending";
        let by_hand = (sort == "manual" || x.child("autoSortScope").is_none()) && positions.windows(2).any(|w| w[0] > w[1]) && !(back && positions.windows(2).all(|w| w[0] >= w[1]));
        let mut m = String::new();
        for (e, name) in members {
            let (hidden, folded, shown) = (on(e, "h"), off(e, "sd"), e.attr("n").filter(|n| *n != name));
            if by_hand || hidden || folded || shown.is_some() {
                let _ = write!(m, "<table:data-pilot-member table:name=\"{}\"", escaped(name));
                if let Some(n) = shown {
                    let _ = write!(m, " tableooo:display-name=\"{}\"", escaped(n));
                }
                let _ = write!(m, " table:display=\"{}\" table:show-details=\"{}\"/>", !hidden, !folded);
            }
        }
        if !m.is_empty() {
            let _ = write!(o, "<table:data-pilot-members>{m}</table:data-pilot-members>");
        }
        let value_name = |k: usize| {
            let v = values.get(k)?;
            let fld = v.num::<usize>("fld")?;
            // Of several with the same column, the title says which one.
            let title = v.attr("name").filter(|_| values.iter().position(|v| v.num("fld") == Some(fld)) != Some(k));
            title.map(String::from).or_else(|| Some(fields.get(fld)?.name.clone()))
        };
        // The filter, or as Excel 2003 said it.
        let old = on(x, "autoShow").then(|| Top { count: x.num("itemPageCount").unwrap_or(10), smallest: off(x, "topAutoShow"), by: x.num("rankBy").unwrap_or(0) });
        if let Some(t) = top.or(old.as_ref()) {
            let _ = write!(o, "<table:data-pilot-display-info table:enabled=\"true\" table:member-count=\"{}\" table:display-member-mode=\"{}\"", t.count, if t.smallest { "from-bottom" } else { "from-top" });
            if let Some(n) = value_name(t.by) {
                let _ = write!(o, " table:data-field=\"{}\"", escaped(&n));
            }
            o.push_str("/>");
        }
        let by_value = x.child("autoSortScope").and_then(|s| s.find("reference")).filter(|r| r.attr("field") == Some("4294967294")).and_then(|r| r.child("x")?.num::<usize>("v")).and_then(value_name);
        let order = if sort == "descending" { "descending" } else { "ascending" };
        let _ = match by_value {
            Some(v) if sort != "manual" => write!(o, "<table:data-pilot-sort-info table:order=\"{order}\" table:sort-mode=\"data\" table:data-field=\"{}\"/>", escaped(&v)),
            // Down as in a list: the members are in that order.
            _ if by_hand && back => write!(o, "<table:data-pilot-sort-info table:order=\"ascending\" table:sort-mode=\"manual\" ro:order=\"descending\"/>"),
            _ => write!(o, "<table:data-pilot-sort-info table:order=\"{order}\" table:sort-mode=\"{}\"/>", if by_hand { "manual" } else { "name" }),
        };
        let outline = !off(x, "outline");
        // LibreOffice says it in its own attribute, and gives the others the tabular one; its
        // subtotals are always in the row of the item.
        let compact = match (outline && !off(x, "compact"), off(x, "subtotalTop")) {
            (false, _) => "",
            (true, false) => " loext:layout-mode=\"compact-layout\"",
            (true, true) => " loext:layout-mode=\"compact-layout\" ro:subtotals=\"bottom\"",
        };
        let outline = outline && compact.is_empty();
        let mode = match (outline, off(x, "subtotalTop")) {
            (false, _) => "tabular-layout",
            (true, true) => "outline-subtotals-bottom",
            (true, false) => "outline-subtotals-top",
        };
        let _ = write!(o, "<table:data-pilot-layout-info table:add-empty-lines=\"{}\" table:layout-mode=\"{mode}\"{compact}/></table:data-pilot-level>{}</table:data-pilot-field>", on(x, "insertBlankRow"), f.groups);
    }
}
