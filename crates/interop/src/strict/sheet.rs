//! Workbooks: names, cells in their order, and references to styles, texts, tables and pivot tables.
use super::tree::Element;
use super::{Bad, Book};
use std::collections::{HashMap, HashSet};

/// `AB12`, with `$` or without: its column and its row, from 1.
fn cell(s: &str) -> Option<(u32, u32)> {
    let s = s.strip_prefix('$').unwrap_or(s);
    let k = s.bytes().take_while(|b| b.is_ascii_uppercase()).count();
    let r = s[k..].strip_prefix('$').unwrap_or(&s[k..]);
    let col = s[..k].bytes().fold(0u32, |a, b| a.saturating_mul(26).saturating_add((b - b'A') as u32 + 1));
    let row: u32 = if r.starts_with(['0', '+']) { None } else { r.parse().ok() }?;
    ((1..=16384).contains(&col) && (1..=1_048_576).contains(&row)).then_some((col, row))
}
/// `A1:B2` or `A1`, also whole columns or rows: first column and row, and last ones.
fn area(s: &str) -> Option<[u32; 4]> {
    let (a, b) = s.split_once(':').unwrap_or((s, s));
    let r = match (cell(a), cell(b)) {
        (Some(a), Some(b)) => [a.0, a.1, b.0, b.1],
        _ => {
            let col = |x: &str| cell(&format!("{x}1")).map(|c| c.0);
            let row = |x: &str| cell(&format!("A{x}")).map(|c| c.1);
            match (col(a), col(b)) {
                (Some(a), Some(b)) => [a, 1, b, 1_048_576],
                _ => [1, row(a)?, 16384, row(b)?],
            }
        }
    };
    (r[0] <= r[2] && r[1] <= r[3]).then_some(r)
}
fn meet(a: &[u32; 4], b: &[u32; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

/// Functions that are written with `_xlfn.` before: without it, Excel does not know them.
const NEW: &[&str] = &[
    "ACOT", "ARABIC", "ARRAYTOTEXT", "BASE", "BITAND", "BITOR", "BITXOR", "BYCOL", "BYROW", "CHOOSECOLS", "CHOOSEROWS", "CONCAT", "COT", "CSC", "DAYS", "DECIMAL", "DROP", "EXPAND", "FILTERXML", "FORMULATEXT", "HSTACK", "IFNA", "IFS", "ISFORMULA", "ISOWEEKNUM", "LAMBDA", "LET", "MAKEARRAY", "MAXIFS", "MINIFS", "NUMBERVALUE", "PDURATION", "RANDARRAY", "REDUCE", "RRI", "SCAN", "SEC", "SEQUENCE", "SHEET", "SHEETS", "SORTBY", "SWITCH", "TAKE", "TEXTAFTER", "TEXTBEFORE", "TEXTJOIN", "TEXTSPLIT", "TOCOL", "TOROW", "UNICHAR", "UNICODE", "UNIQUE", "VALUETOTEXT", "VSTACK", "WEBSERVICE", "WRAPCOLS", "WRAPROWS", "XLOOKUP", "XMATCH", "XOR",
];

/// What keeps Excel from reading a formula, as far as it is seen without understanding it.
fn formula(f: &str) -> Result<(), String> {
    if f.is_empty() || f.starts_with('=') {
        return Err("is empty or starts with =".into());
    }
    if f.chars().count() > 8192 {
        return Err("has more than 8192 characters".into());
    }
    let (mut open, mut quote, mut word) = (vec![], None, String::new());
    let mut it = f.chars().peekable();
    while let Some(c) = it.next() {
        if let Some(q) = quote {
            if c == q {
                quote = if it.peek() == Some(&q) { it.next().map(|_| q) } else { None };
            }
            continue;
        }
        if c.is_alphanumeric() || matches!(c, '_' | '.') {
            word.push(c);
            continue;
        }
        let name = std::mem::take(&mut word);
        match c {
            '"' => quote = Some(c),
            // Inside of `[ ]` a quote is a mark of the name of a column.
            '\'' if open.last() != Some(&'[') => quote = Some(c),
            '\'' => drop(it.next()),
            '(' if NEW.contains(&name.to_uppercase().as_str()) => return Err(format!("uses {name} without _xlfn.")),
            '(' | '{' | '[' => open.push(c),
            ')' | '}' | ']' => {
                let o = open.pop();
                if o != Some(match c {
                    ')' => '(',
                    '}' => '{',
                    _ => '[',
                }) {
                    return Err(format!("closes {c} and it was not open"));
                }
            }
            ';' if !open.contains(&'{') && !open.contains(&'[') => return Err("has ; between its arguments".into()),
            _ => {}
        }
    }
    if quote.is_some() || !open.is_empty() {
        return Err("does not close what it opens".into());
    }
    Ok(())
}
fn check_formula(n: &str, what: &str, f: &str, bad: &mut Bad) {
    if let Err(e) = formula(f) {
        let x: String = f.chars().take(60).collect();
        bad.say(n, format!("the formula of {what} {e}: {x}"));
    }
}

/// How many there are of each thing the cells refer to.
struct Counts {
    formats: usize,
    differences: usize,
    texts: usize,
}

pub fn check(o: &Book, main: &str, b: &Element, bad: &mut Bad) {
    let part = |kind: &'static str| o.of(main, kind).next();
    let mut counts = Counts { formats: 1, differences: 0, texts: 0 };
    if let Some((n, e)) = part("styles") {
        counts.formats = e.under("cellXfs").len();
        counts.differences = e.under("dxfs").len();
        styles(n, e, bad);
    }
    if let Some((n, e)) = part("sharedStrings") {
        counts.texts = e.all("si").count();
        for s in e.all("si") {
            let len: usize = s.found("t").iter().map(|t| t.text.encode_utf16().count()).sum();
            if len > 32767 {
                bad.say(n, "a text of more than 32767 characters");
            }
        }
    }
    let sheets = b.under("sheets");
    let names: Vec<&str> = sheets.iter().filter_map(|s| s.get("name")).collect();
    for s in &names {
        if s.is_empty() || s.encode_utf16().count() > 31 || s.contains(['[', ']', ':', '*', '?', '/', '\\']) || s.starts_with('\'') || s.ends_with('\'') {
            bad.say(main, format!("a sheet cannot be called {s:?}"));
        }
    }
    bad.twice(main, "the sheet", names.iter().map(|s| s.to_lowercase()));
    bad.twice(main, "the number of sheet", sheets.iter().filter_map(|s| s.get("sheetId")));
    if sheets.iter().all(|s| s.get("state").is_some_and(|s| s != "visible")) {
        bad.say(main, "no sheet can be seen");
    }
    let active = b.under("bookViews").first().and_then(|v| v.num("activeTab")).unwrap_or(0);
    if sheets.get(active as usize).is_none_or(|s| s.get("state").is_some_and(|s| s != "visible")) {
        bad.say(main, "the active sheet is hidden or is not there");
    }

    // Names, that share their space with the tables.
    let defined = b.under("definedNames");
    bad.twice(main, "the name", defined.iter().filter_map(|d| Some(format!("{} of {}", d.get("name")?.to_lowercase(), d.get("localSheetId").unwrap_or("all")))));
    for d in defined {
        let name = d.get("name").unwrap_or_default();
        let good = name.chars().next().is_some_and(|c| c.is_alphabetic() || matches!(c, '_' | '\\')) && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '\\' | '?')) && name.chars().count() < 256;
        if !good || cell(&name.to_uppercase()).is_some() || matches!(name, "R" | "C" | "r" | "c") {
            bad.say(main, format!("a name cannot be {name:?}"));
        }
        if d.num("localSheetId").is_some_and(|i| i as usize >= sheets.len()) {
            bad.say(main, format!("the name {name} is of a sheet that is not there"));
        }
        check_formula(main, &format!("the name {name}"), &d.text, bad);
    }

    let mut tables: Vec<(&str, &Element)> = vec![];
    let mut formulas: HashSet<(String, String)> = HashSet::new();
    for s in sheets {
        let Some((n, e)) = s.rel("id").and_then(|id| o.to(main, id)) else { continue };
        if e.name == "worksheet" {
            sheet(o, n, e, &counts, s.get("sheetId").unwrap_or_default(), &mut formulas, bad);
            tables.extend(o.of(n, "table"));
        }
    }
    bad.twice(main, "the number of table", tables.iter().filter_map(|t| t.1.get("id")));
    let all = tables.iter().filter_map(|t| t.1.get("displayName")).chain(defined.iter().filter(|d| d.get("localSheetId").is_none()).filter_map(|d| d.get("name")));
    bad.twice(main, "the name or table", all.map(str::to_lowercase));
    if let Some((n, e)) = part("calcChain") {
        let mut at = String::new();
        for c in &e.children {
            if let Some(i) = c.get("i") {
                at = i.into();
            }
            let r = c.get("r").unwrap_or_default().to_string();
            if !formulas.contains(&(at.clone(), r.clone())) {
                bad.say(n, format!("{r} of the sheet {at} has no formula"));
            }
        }
    }
    pivots(o, main, b, bad);
    slicers(o, main, b, bad);
}

fn styles(n: &str, e: &Element, bad: &mut Bad) {
    let len = |k: &str| e.under(k).len() as i64;
    let formats = e.under("numFmts");
    bad.twice(n, "the number format", formats.iter().filter_map(|f| f.get("numFmtId")));
    let known = |id: i64| id < 164 || formats.iter().any(|f| f.num("numFmtId") == Some(id));
    for list in ["cellXfs", "cellStyleXfs"] {
        for x in e.under(list) {
            for (k, max) in [("fontId", len("fonts")), ("fillId", len("fills")), ("borderId", len("borders")), ("xfId", len("cellStyleXfs"))] {
                if x.num(k).is_some_and(|v| v >= max) {
                    bad.say(n, format!("a {k} is {:?} and there are {max}", x.get(k)));
                }
            }
            if x.num("numFmtId").is_some_and(|v| !known(v)) {
                bad.say(n, format!("the number format {:?} is not there", x.get("numFmtId")));
            }
        }
    }
    let named = e.under("cellStyles");
    bad.twice(n, "the cell style", named.iter().filter_map(|s| s.get("name")).map(str::to_lowercase));
    if named.iter().any(|s| s.num("xfId").is_none_or(|v| v >= len("cellStyleXfs"))) {
        bad.say(n, "a cell style without its format");
    }
    for t in e.under("tableStyles") {
        if t.children.iter().any(|x| x.num("dxfId").is_some_and(|d| d >= len("dxfs"))) {
            bad.say(n, "a table style without its format");
        }
    }
    for f in formats.iter().filter(|f| f.get("formatCode").is_none_or(|c| c.is_empty() || c.chars().count() > 255)) {
        bad.say(n, format!("the number format {:?} is empty or too long", f.get("numFmtId")));
    }
    for (k, v) in [("fonts", 1), ("fills", 2), ("borders", 1), ("cellStyleXfs", 1), ("cellXfs", 1)] {
        if len(k) < v {
            bad.say(n, format!("less than {v} {k}"));
        }
    }
}

fn sheet<'a>(o: &'a Book, n: &str, e: &'a Element, counts: &Counts, id: &str, formulas: &mut HashSet<(String, String)>, bad: &mut Bad) {
    let mut texts: HashMap<(u32, u32), &str> = HashMap::new();
    let strings: Vec<&Element> = o.parts.values().find(|p| p.name == "sst").map(|s| s.children.iter().collect()).unwrap_or_default();
    let mut row = 0;
    for r in e.under("sheetData") {
        let k = r.num("r").unwrap_or(row + 1);
        if k <= row {
            bad.say(n, format!("the row {k} goes after {row}"));
        }
        row = k;
        let mut col = 0;
        for c in &r.children {
            let at = c.get("r").unwrap_or_default();
            let Some((x, y)) = cell(at).filter(|_| !at.contains('$')) else {
                if c.get("r").is_some() {
                    bad.say(n, format!("the cell {at:?} cannot be"));
                }
                continue;
            };
            if y as i64 != row || x <= col {
                bad.say(n, format!("the cell {at} is out of its place"));
            }
            col = x;
            if c.num("s").is_some_and(|s| s as usize >= counts.formats) {
                bad.say(n, format!("the format {:?} is not there", c.get("s")));
            }
            let v = c.child("v").map(|v| v.text.as_str());
            if let Some(s) = c.child("is") {
                texts.insert((x, y), s.child("t").map_or("", |t| &t.text));
            }
            let good = match (c.get("t").unwrap_or("n"), v) {
                (_, None) => true,
                ("s", Some(v)) => {
                    let k = v.parse::<usize>().ok().filter(|k| *k < counts.texts);
                    if let Some(s) = k.and_then(|k| strings.get(k)) {
                        texts.insert((x, y), s.child("t").map_or("", |t| &t.text));
                    }
                    k.is_some()
                }
                ("n", Some(v)) => v.trim().parse::<f64>().is_ok_and(f64::is_finite),
                ("b", Some(v)) => matches!(v, "0" | "1"),
                ("e", Some(v)) => ["#NULL!", "#DIV/0!", "#VALUE!", "#REF!", "#NAME?", "#NUM!", "#N/A", "#GETTING_DATA", "#SPILL!", "#CALC!", "#FIELD!", "#BLOCKED!", "#CONNECT!", "#UNKNOWN!", "#BUSY!"].contains(&v),
                _ => true,
            };
            if !good {
                bad.say(n, format!("the cell {at} cannot be {:?} with the type {:?}", v, c.get("t")));
            }
            if let Some(f) = c.child("f") {
                formulas.insert((id.into(), at.into()));
                if !f.text.is_empty() {
                    check_formula(n, at, &f.text, bad);
                } else if !matches!(f.get("t"), Some("shared" | "dataTable")) {
                    bad.say(n, format!("the formula of {at} is empty"));
                }
            }
        }
    }
    let mut last = 0;
    for c in e.all("cols").flat_map(|c| &c.children) {
        let (a, b) = (c.num("min").unwrap_or(0), c.num("max").unwrap_or(0));
        if a <= last || b < a || b > 16384 {
            bad.say(n, format!("the columns {a} to {b} are out of their place"));
        }
        if c.num("style").is_some_and(|s| s as usize >= counts.formats) {
            bad.say(n, "a column with a format that is not there");
        }
        last = b;
    }
    let areas = |bad: &mut Bad, v: Vec<&str>, what: &str| -> Vec<[u32; 4]> {
        let v: Vec<Option<[u32; 4]>> = v.iter().map(|r| area(r).filter(|_| !r.contains('$')).or_else(|| (bad.say(n, format!("the range {r:?} of {what} cannot be")), None).1)).collect();
        v.into_iter().flatten().collect()
    };
    let merged = areas(bad, e.under("mergeCells").iter().filter_map(|m| m.get("ref")).collect(), "merged cells");
    for (k, a) in merged.iter().enumerate() {
        if merged[..k].iter().any(|b| meet(a, b)) {
            bad.say(n, "two groups of merged cells have some in common");
        }
    }
    for c in e.all("conditionalFormatting").chain(e.under("dataValidations")) {
        areas(bad, c.get("sqref").unwrap_or_default().split(' ').collect(), &c.name);
    }
    areas(bad, e.under("hyperlinks").iter().map(|h| h.get("ref").unwrap_or_default()).collect(), "a link");
    for c in e.found("cfRule") {
        if c.num("dxfId").is_some_and(|d| d as usize >= counts.differences) {
            bad.say(n, "a conditional format without its look");
        }
        for f in c.children.iter().filter(|f| matches!(f.name.as_str(), "formula" | "f")) {
            check_formula(n, "a conditional format", &f.text, bad);
        }
        for s in c.found("colorScale") {
            if s.all("cfvo").count() != s.all("color").count() {
                bad.say(n, "a scale with more colours than places, or fewer");
            }
        }
    }
    let rules = e.under("dataValidations");
    if e.child("dataValidations").is_some() && rules.is_empty() || rules.len() > 65534 {
        bad.say(n, "no validation, or too many");
    }
    for v in rules {
        for (k, max) in [("promptTitle", 32), ("errorTitle", 32), ("prompt", 255), ("error", 255)] {
            if v.get(k).is_some_and(|t| t.encode_utf16().count() > max) {
                bad.say(n, format!("the {k} of a validation has more than {max} characters"));
            }
        }
        for f in &v.children {
            check_formula(n, "a validation", &f.text, bad);
            if f.text.starts_with('"') && f.text.encode_utf16().count() > 257 {
                bad.say(n, "the list of a validation has more than 255 characters");
            }
        }
    }
    for h in e.under("headerFooter") {
        if h.text.encode_utf16().count() > 255 {
            bad.say(n, format!("<{}> has more than 255 characters", h.name));
        }
    }
    for f in e.found("filterColumn").iter().chain(&e.found("sortCondition")) {
        if f.found("colorFilter").iter().chain([f]).any(|f| f.num("dxfId").is_some_and(|d| d as usize >= counts.differences)) {
            bad.say(n, "a filter by a colour that is not there");
        }
    }
    for k in ["rowBreaks", "colBreaks"] {
        bad.twice(n, k, e.under(k).iter().filter_map(|b| b.get("id")));
    }
    if o.of(n, "comments").next().is_some() && e.child("legacyDrawing").is_none() {
        bad.say(n, "comments without their boxes");
    }
    for (c, x) in o.of(n, "comments") {
        bad.twice(c, "the comment of", x.under("commentList").iter().filter_map(|c| c.get("ref")));
        let authors = x.under("authors").len() as i64;
        if x.under("commentList").iter().any(|c| c.num("authorId").is_none_or(|a| a >= authors)) {
            bad.say(c, "a comment without its author");
        }
    }
    for (d, x) in o.of(n, "drawing") {
        bad.twice(d, "the object", x.found("cNvPr").iter().filter_map(|c| c.get("id")));
    }
    let mut places = e.child("autoFilter").and_then(|f| area(f.get("ref")?)).into_iter().collect::<Vec<_>>();
    if e.child("tableParts").map_or(0, |t| t.children.len()) != o.of(n, "table").count() {
        bad.say(n, "its tables are not those of its list");
    }
    for (t, x) in o.of(n, "table") {
        let Some(a) = area(x.get("ref").unwrap_or_default()) else {
            bad.say(t, "a table without its place");
            continue;
        };
        if places.iter().chain(&merged).any(|b| meet(&a, b)) {
            bad.say(t, "the table is over another, a filter or merged cells");
        }
        places.push(a);
        table(t, x, a, &texts, counts, bad);
    }
}

fn table(t: &str, x: &Element, a: [u32; 4], texts: &HashMap<(u32, u32), &str>, counts: &Counts, bad: &mut Bad) {
    let columns = x.under("tableColumns");
    if columns.len() as u32 != a[2] - a[0] + 1 {
        bad.say(t, format!("{} columns in {:?}", columns.len(), x.get("ref")));
    }
    bad.twice(t, "the column", columns.iter().filter_map(|c| c.get("name")).map(str::to_lowercase));
    bad.twice(t, "the number of column", columns.iter().filter_map(|c| c.get("id")));
    let heads = x.num("headerRowCount").unwrap_or(1);
    let totals = x.num("totalsRowCount").unwrap_or(0);
    if (a[3] - a[1] + 1) as i64 <= heads + totals {
        bad.say(t, "a table without rows of data");
    }
    if heads == 1 {
        for (k, c) in columns.iter().enumerate() {
            // The end of a line is written `_x000a_`.
            let name = c.get("name").unwrap_or_default().replace("_x000a_", "\n").replace("_x000A_", "\n");
            if texts.get(&(a[0] + k as u32, a[1])).is_none_or(|s| s.replace("\r\n", "\n") != name) {
                bad.say(t, format!("the column {name:?} is not what its cell says: {:?}", texts.get(&(a[0] + k as u32, a[1]))));
            }
        }
        // The filter leaves the totals out.
        if let Some(f) = x.child("autoFilter") {
            if area(f.get("ref").unwrap_or_default()) != Some([a[0], a[1], a[2], a[3] - totals as u32]) {
                bad.say(t, format!("its filter is in {:?}", f.get("ref")));
            }
        }
    } else if x.child("autoFilter").is_some() {
        bad.say(t, "a filter without a row for its buttons");
    }
    for c in columns {
        for f in &c.children {
            if f.name.ends_with("Formula") {
                check_formula(t, "a column", &f.text, bad);
            }
        }
        if c.get("totalsRowFunction") == Some("custom") && c.child("totalsRowFormula").is_none() {
            bad.say(t, "a total of its own without a formula");
        }
    }
    if x.found("tableColumn").iter().chain([&x]).any(|c| c.attributes.iter().any(|k| k.1.ends_with("DxfId") && k.2.parse::<usize>().is_ok_and(|d| d >= counts.differences))) {
        bad.say(t, "a format that is not there");
    }
}

fn pivots(o: &Book, main: &str, b: &Element, bad: &mut Bad) {
    let mut caches = HashMap::new();
    for c in b.under("pivotCaches").iter().chain(b.found("pivotCaches").iter().flat_map(|x| &x.children)) {
        if let Some((n, e)) = c.rel("id").and_then(|id| o.to(main, id)) {
            caches.insert(c.get("cacheId").unwrap_or_default(), (n, e));
        }
    }
    bad.twice(main, "the pivot cache", b.under("pivotCaches").iter().filter_map(|c| c.get("cacheId")));
    for (n, e) in caches.values() {
        let fields = e.under("cacheFields");
        bad.twice(n, "the field", fields.iter().filter_map(|f| f.get("name")).map(str::to_lowercase));
        let records = o.of(n, "pivotCacheRecords").next();
        if records.is_none() && e.get("saveData") != Some("0") && !e.yes("refreshOnLoad") {
            bad.say(n, "a pivot cache without its records");
        }
        let own: Vec<&Element> = fields.iter().filter(|f| f.get("databaseField") != Some("0")).collect();
        for r in records.iter().flat_map(|r| &r.1.children) {
            if r.children.len() != own.len() {
                bad.say(n, format!("a record of {} values and {} fields", r.children.len(), own.len()));
            }
            for (v, f) in r.children.iter().zip(&own) {
                let shared = f.under("sharedItems").len() as i64;
                if v.name == "x" && v.num("v").is_none_or(|k| k >= shared) || v.name != "x" && shared > 0 {
                    bad.say(n, format!("a record says {} {:?} and the field has {shared} values", v.name, v.get("v")));
                }
            }
        }
        if records.is_some_and(|r| e.num("recordCount").is_some_and(|c| c != r.1.children.len() as i64)) {
            bad.say(n, "the number of records is another");
        }
    }
    for (n, e) in o.parts.iter().filter(|p| p.1.name == "pivotTableDefinition") {
        let Some((c, cache)) = caches.get(e.get("cacheId").unwrap_or_default()) else {
            bad.say(n, format!("its cache {:?} is not there", e.get("cacheId")));
            continue;
        };
        if !o.of(n, "pivotCacheDefinition").any(|x| x.0 == *c) {
            bad.say(n, "it is related to another cache");
        }
        let (own, fields) = (cache.under("cacheFields"), e.under("pivotFields"));
        if own.len() != fields.len() {
            bad.say(n, format!("{} fields and its cache has {}", fields.len(), own.len()));
        }
        for (f, c) in fields.iter().zip(own) {
            let grouped = c.child("fieldGroup").map_or(0, |g| g.under("groupItems").len());
            let values = if grouped > 0 { grouped } else { c.under("sharedItems").len() } as i64;
            let items: Vec<i64> = f.under("items").iter().filter_map(|i| i.num("x")).collect();
            if items.iter().any(|x| *x >= values) {
                bad.say(n, format!("a field has a value beyond the {values} of its cache"));
            }
            bad.twice(n, "the value of a field", items);
        }
        let max = fields.len() as i64;
        let places = ["rowFields", "colFields"].iter().flat_map(|k| e.under(k)).filter_map(|f| f.num("x")).chain(e.under("pageFields").iter().filter_map(|f| f.num("fld")));
        let places: Vec<i64> = places.filter(|x| *x != -2).collect();
        let data: Vec<i64> = e.under("dataFields").iter().filter_map(|f| f.num("fld")).collect();
        if places.iter().chain(&data).any(|x| *x < 0 || *x >= max) {
            bad.say(n, "it uses a field that is not there");
        }
        bad.twice(n, "the place of the field", places);
        // The name of a value cannot be that of a field.
        let names: Vec<String> = own.iter().filter_map(|f| f.get("name")).map(str::to_lowercase).collect();
        for d in e.under("dataFields").iter().filter_map(|f| f.get("name")).filter(|d| names.contains(&d.to_lowercase())) {
            bad.say(n, format!("a value is called {d:?}, as a field"));
        }
        bad.twice(n, "the value", e.under("dataFields").iter().filter_map(|f| f.get("name")).map(str::to_lowercase));
        for k in ["rowItems", "colItems", "pivotFields", "dataFields", "rowFields", "colFields", "pageFields"] {
            if e.child(k).is_some_and(|x| x.children.is_empty() || x.num("count").is_some_and(|c| c != x.children.len() as i64)) {
                bad.say(n, format!("<{k}> is empty or says another number"));
            }
        }
    }
}

fn slicers(o: &Book, main: &str, b: &Element, bad: &mut Bad) {
    let mut names = vec![];
    let caches: Vec<(&str, &Element)> = o.parts.iter().filter(|p| matches!(p.1.name.as_str(), "slicerCacheDefinition" | "timelineCacheDefinition")).map(|p| (p.0.as_str(), p.1)).collect();
    let listed: Vec<&str> = b.found("slicerCache").iter().chain(&b.found("timelineCacheRef")).filter_map(|c| o.to(main, c.rel("id")?)).map(|c| c.0).collect();
    let pivots: Vec<&str> = o.parts.values().filter(|p| p.name == "pivotTableDefinition").filter_map(|p| p.get("name")).collect();
    let sheets: Vec<&str> = b.under("sheets").iter().filter_map(|s| s.get("sheetId")).collect();
    let tables: Vec<&Element> = o.parts.values().filter(|p| p.name == "table").collect();
    for (n, c) in &caches {
        if !listed.contains(n) {
            bad.say(n, "it is not in the list of the workbook");
        }
        // Excel keeps the name of each one for itself.
        let name = c.get("name").unwrap_or_default();
        if !b.under("definedNames").iter().any(|d| d.get("name") == Some(name)) {
            bad.say(n, format!("the name {name} is not defined"));
        }
        for p in c.under("pivotTables") {
            if !p.get("name").is_some_and(|x| pivots.contains(&x)) || !p.get("tabId").is_some_and(|x| sheets.contains(&x)) {
                bad.say(n, "it is of a pivot table that is not there");
            }
        }
        for t in c.found("tableSlicerCache") {
            let table = tables.iter().find(|x| x.get("id") == t.get("tableId"));
            if !table.is_some_and(|x| x.under("tableColumns").iter().any(|c| c.get("id") == t.get("column"))) {
                bad.say(n, "it is of a column that is not there");
            }
        }
    }
    bad.twice(main, "the cache of slicers", caches.iter().filter_map(|c| c.1.get("name")));
    for (n, e) in o.parts.iter().filter(|p| matches!(p.1.name.as_str(), "slicers" | "timelines")) {
        for s in &e.children {
            names.extend(s.get("name"));
            if !caches.iter().any(|c| c.1.get("name") == s.get("cache")) {
                bad.say(n, format!("the cache {:?} is not there", s.get("cache")));
            }
        }
    }
    for (n, e) in o.parts.iter().filter(|p| p.1.name == "wsDr") {
        for s in e.found("slicer").iter().chain(&e.found("timeslicer")) {
            if !s.get("name").is_some_and(|x| names.contains(&x)) {
                bad.say(n, format!("the slicer {:?} is not there", s.get("name")));
            }
        }
    }
    bad.twice(main, "the slicer", names);
}
