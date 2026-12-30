//! Excel tables (ListObjects): how they are read from their part and written back into it, and
//! their structured references (`Table1[Price]`, `[@Price]`, `Table1[#Totals]`) as the file
//! stores them and as the locale shows them.
use crate::filter::Filter;
use crate::functions::{tokens, Token};
use crate::{letters, Range, Table, MAX_COLS, MAX_ROWS};
use ooxml::regional::{Conventions, Language};
use ooxml::tree::{insert, Child, Elem, Tree};
use ooxml::xml::Node;

/// Most bytes read of a table part: more is not a table.
pub(crate) const MAX_PART: usize = 1 << 20;
/// Most tables a workbook may have.
pub const MAX_TABLES: usize = 1000;
pub const CONTENT_TYPE: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml";
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
/// Order of the children of `table`.
const ORDER: &[&str] = &["autoFilter", "sortState", "tableColumns", "tableStyleInfo", "extLst"];

/// What the totals row shows under a column.
#[derive(Clone, Debug, PartialEq)]
pub enum Total {
    None,
    Label(String),
    Function(Function),
    /// Any formula, in English.
    Custom(String),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Function {
    Sum,
    Average,
    Count,
    CountNums,
    Max,
    Min,
    StdDev,
    Var,
}
/// Each function, its name in the file and its code for `SUBTOTAL`.
pub const FUNCTIONS: [(Function, &str, u32); 8] = [
    (Function::Sum, "sum", 109),
    (Function::Average, "average", 101),
    (Function::Count, "count", 103),
    (Function::CountNums, "countNums", 102),
    (Function::Max, "max", 104),
    (Function::Min, "min", 105),
    (Function::StdDev, "stdDev", 107),
    (Function::Var, "var", 110),
];
impl Function {
    pub fn code(self) -> u32 {
        FUNCTIONS.iter().find(|x| x.0 == self).map_or(109, |x| x.2)
    }
    fn xml(self) -> &'static str {
        FUNCTIONS.iter().find(|x| x.0 == self).map_or("sum", |x| x.1)
    }
}
impl Total {
    /// The formula of its cell in the totals row, in English.
    pub fn formula(&self, table: &str, column: &str) -> Option<String> {
        match self {
            Total::Function(f) => Some(format!("SUBTOTAL({},{table}[{}])", f.code(), escape_item(column))),
            Total::Custom(f) => Some(f.clone()),
            _ => None,
        }
    }
}

/// The table of a part, if it makes sense.
pub(crate) fn read(n: &Node, part: &str, dxfs: &[crate::styles::Dxf]) -> Option<Table> {
    let range = Range::read(n.attr("ref")?)?;
    let style = n.child("tableStyleInfo");
    let flag = |k: &str| style.is_some_and(|e| matches!(e.attr(k), Some("1" | "true")));
    let header = n.attr("headerRowCount") != Some("0");
    // In a table of one row there is no room for totals: taking them away would leave no rows.
    let totals = n.num::<u32>("totalsRowCount").unwrap_or(0) > 0 && range.f1 > range.f0;
    if range.f1 < range.f0 + header as u32 + totals as u32 && range.f1 != range.f0 {
        return None;
    }
    let (mut columns, mut ids, mut totals_row, mut calculated) = (vec![], vec![], vec![], vec![]);
    for c in n.child("tableColumns").into_iter().flat_map(|c| c.all_items("tableColumn")) {
        columns.push(c.attr("name").unwrap_or("").replace("_x000a_", "\n").replace("_x000d_", "\r"));
        ids.push(c.num::<u32>("id"));
        let text = |k: &str| c.child(k).map(|x| x.text.trim().trim_start_matches('=').to_string());
        totals_row.push(match (c.attr("totalsRowFunction"), c.attr("totalsRowLabel")) {
            (Some("custom"), _) => text("totalsRowFormula").map_or(Total::None, Total::Custom),
            (Some(f), _) => FUNCTIONS.iter().find(|x| x.1 == f).map_or(Total::None, |x| Total::Function(x.0)),
            (None, Some(t)) => Total::Label(t.to_string()),
            _ => Total::None,
        });
        calculated.push(text("calculatedColumnFormula").filter(|t| !t.is_empty()));
    }
    // A table has as many columns as its range.
    let width = (range.c1 - range.c0 + 1) as usize;
    if columns.len() > width || width > MAX_COLS as usize {
        return None;
    }
    while columns.len() < width {
        columns.push(format!("Column{}", columns.len() + 1));
        ids.push(None);
        totals_row.push(Total::None);
        calculated.push(None);
    }
    Some(Table {
        name: n.attr("displayName").or(n.attr("name")).unwrap_or("").into(),
        id: n.num("id").unwrap_or(0),
        columns,
        column_ids: distinct_ids(ids),
        totals_row,
        calculated,
        range,
        header,
        totals,
        banded_rows: flag("showRowStripes"),
        banded_columns: flag("showColumnStripes"),
        first_column: flag("showFirstColumn"),
        last_column: flag("showLastColumn"),
        style: style.and_then(|e| e.attr("name")).filter(|s| !s.is_empty()).map(String::from),
        filter: n.child("autoFilter").and_then(|f| Filter::read(f, dxfs)).map(|mut g| {
            n.child("extLst").inspect(|x| g.read_any(x, dxfs));
            g.range = filtered(range, totals, g.range);
            g
        }),
        part: part.into(),
    })
}

/// What the filter of a table goes over: all of it but its totals.
fn filtered(table: Range, totals: bool, was: Range) -> Range {
    Range { f0: was.f0.clamp(table.f0, table.f1 - totals as u32), f1: table.f1 - totals as u32, ..table }
}
/// The same in its part, once its lines have moved: each range moves by itself, and a row that comes just before the
/// totals is of the table, but not among those that its filter had.
pub(crate) fn fit_filter(table: &mut Elem) {
    let Some(r) = table.attr("ref").as_deref().and_then(Range::read) else { return };
    let totals = table.attr("totalsRowCount").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) > 0 && r.f1 > r.f0;
    let Some(g) = table.child_mut("autoFilter") else { return };
    if let Some(was) = g.attr("ref").as_deref().and_then(Range::read) {
        g.set_attr("ref", &filtered(r, totals, was).a1());
    }
}

/// The ids of the columns, which have to be distinct: those missing or repeated get a new one.
fn distinct_ids(v: Vec<Option<u32>>) -> Vec<u32> {
    let mut next = v.iter().flatten().copied().max().unwrap_or(0);
    let mut seen = std::collections::HashSet::new();
    v.into_iter()
        .map(|x| match x.filter(|x| *x > 0 && seen.insert(*x)) {
            Some(x) => x,
            None => {
                next = next.saturating_add(1);
                next
            }
        })
        .collect()
}

/// Names in the file: line breaks as `_x000a_`.
fn file_name(s: &str) -> String {
    s.replace('\n', "_x000a_").replace('\r', "_x000d_")
}

/// Puts the table into the tree of its part, keeping whatever else it has.
pub(crate) fn write(a: &mut Tree, t: &Table) {
    let pre = a.root.prefix().to_string();
    let pre = if pre.is_empty() { String::new() } else { format!("{pre}:") };
    let r = &mut a.root;
    r.set_attr("id", &t.id.to_string());
    r.set_attr("name", &t.name);
    r.set_attr("displayName", &t.name);
    r.set_attr("ref", &t.range.a1());
    if t.header {
        r.remove_attr("headerRowCount");
    } else {
        r.set_attr("headerRowCount", "0");
    }
    if t.totals {
        r.set_attr("totalsRowCount", "1");
        r.remove_attr("totalsRowShown");
    } else {
        r.remove_attr("totalsRowCount");
        if t.totals_row.iter().any(|x| *x != Total::None) {
            r.set_attr("totalsRowShown", "0");
        }
    }
    // The filter: without a header, none.
    let filter = t.filter.as_ref().filter(|_| t.header).map(|g| {
        let mut g = g.clone();
        g.range = Range { f1: t.range.f1 - t.totals as u32, ..t.range };
        (g.write(a, &pre), g)
    });
    a.root.remove("autoFilter");
    Filter::write_any(filter.as_ref().map(|x| &x.1), a, &pre);
    if let Some((e, _)) = filter {
        insert(&mut a.root, e, ORDER);
    }
    if a.root.child("sortState").and_then(|s| s.attr("ref")).and_then(|s| Range::read(&s)).is_some_and(|s| !crate::areas::inside(s, t.range)) {
        a.root.remove("sortState");
    }
    // The columns: those that were there, by their id, keep what is not understood here.
    let old: Vec<ooxml::tree::Elem> = a.root.child("tableColumns").map(|c| c.elems().filter(|e| e.is("tableColumn")).cloned().collect()).unwrap_or_default();
    let ids = distinct_ids(old.iter().map(|e| e.attr("id")?.trim().parse().ok()).collect());
    let mut cols = a.new(&format!("{pre}tableColumns"));
    cols.set_attr("count", &t.columns.len().to_string());
    for (k, name) in t.columns.iter().enumerate() {
        let id = t.column_ids.get(k).copied().unwrap_or(k as u32 + 1);
        let mut e = match ids.iter().position(|x| *x == id) {
            Some(j) => old[j].clone(),
            None => a.new(&format!("{pre}tableColumn")),
        };
        e.set_attr("id", &id.to_string());
        e.set_attr("name", &file_name(name));
        for k in ["totalsRowFunction", "totalsRowLabel"] {
            e.remove_attr(k);
        }
        e.children.retain(|x| !matches!(x, Child::E(y) if y.is("calculatedColumnFormula") || y.is("totalsRowFormula")));
        let add = |a: &mut Tree, e: &mut ooxml::tree::Elem, n: &str, f: &str| {
            let mut x = a.new(&format!("{pre}{n}"));
            x.set_text(f);
            // Before what is not understood (`xmlColumnPr`, `extLst`).
            e.children.insert(0, Child::E(x));
        };
        match t.totals_row.get(k).unwrap_or(&Total::None) {
            Total::None => {}
            Total::Label(s) => e.set_attr("totalsRowLabel", s),
            Total::Function(f) => e.set_attr("totalsRowFunction", f.xml()),
            Total::Custom(f) => {
                e.set_attr("totalsRowFunction", "custom");
                add(a, &mut e, "totalsRowFormula", f);
            }
        }
        if let Some(f) = t.calculated.get(k).cloned().flatten() {
            add(a, &mut e, "calculatedColumnFormula", &f);
        }
        cols.children.push(Child::E(e));
    }
    a.root.remove("tableColumns");
    insert(&mut a.root, cols, ORDER);
    let mut info = a.root.child("tableStyleInfo").cloned().unwrap_or_else(|| a.new(&format!("{pre}tableStyleInfo")));
    match &t.style {
        Some(s) => info.set_attr("name", s),
        None => info.remove_attr("name"),
    }
    for (k, on) in [("showFirstColumn", t.first_column), ("showLastColumn", t.last_column), ("showRowStripes", t.banded_rows), ("showColumnStripes", t.banded_columns)] {
        info.set_attr(k, if on { "1" } else { "0" });
    }
    a.root.remove("tableStyleInfo");
    insert(&mut a.root, info, ORDER);
}

/// The part of a new table.
pub(crate) fn new_part(t: &Table) -> Vec<u8> {
    let s = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<table xmlns=\"{MAIN}\" id=\"{}\" name=\"x\" displayName=\"x\" ref=\"A1\"/>", t.id);
    let mut a = Tree::read(s.as_bytes()).expect("own XML");
    write(&mut a, t);
    a.write()
}

impl Table {
    /// Rows of data, without the header and the totals.
    pub fn data(&self) -> Option<(u32, u32)> {
        let a = self.range.f0 + self.header as u32;
        let b = (self.range.f1 + 1).checked_sub(self.totals as u32 + 1)?;
        (a <= b).then_some((a, b))
    }
    /// An id no column has.
    pub(crate) fn free_id(&self) -> u32 {
        self.column_ids.iter().copied().max().unwrap_or(0).saturating_add(1)
    }
    /// Column of the table with that name, without caring about capitals.
    pub fn column(&self, n: &str) -> Option<u32> {
        let n = n.to_lowercase();
        self.columns.iter().position(|c| c.to_lowercase() == n).map(|k| self.range.c0 + k as u32)
    }
}

// ---------- Structured references ----------

/// `#All`, `#Data`, `#Headers`, `#Totals`, `#This Row`.
const SPECIALS: [&str; 5] = ["#All", "#Data", "#Headers", "#Totals", "#This Row"];
pub(crate) const THIS_ROW: usize = 4;
/// The same in each language of the interface.
fn specials(l: Language) -> [&'static str; 5] {
    match l {
        Language::Es => ["#Todo", "#Datos", "#Encabezados", "#Totales", "#Esta fila"],
        Language::En => SPECIALS,
        Language::Fr => ["#Tout", "#Données", "#En-têtes", "#Totaux", "#Cette ligne"],
        Language::De => ["#Alle", "#Daten", "#Kopfzeilen", "#Ergebnisse", "#Diese Zeile"],
        Language::It => ["#Tutti", "#Dati", "#Intestazioni", "#Totali", "#Questa riga"],
        Language::Pt | Language::PtBr => ["#Tudo", "#Dados", "#Cabeçalhos", "#Totais", "#Esta Linha"],
        Language::Gl => ["#Todo", "#Datos", "#Cabeceiras", "#Totais", "#Esta fila"],
        // As LibreOffice, which keeps the English ones in Basque.
        Language::Eu => SPECIALS,
        Language::Nl => ["#Alles", "#Gegevens", "#Kopteksten", "#Totalen", "#Deze rij"],
        Language::Pl => ["#Wszystko", "#Dane", "#Główki", "#Sumy", "#Ten wiersz"],
        Language::Ca => ["#Tot", "#Dades", "#Capçaleres", "#Totals", "#Aquesta fila"],
    }
}
fn special(s: &str, l: Language) -> Option<usize> {
    let s = s.trim();
    let find = |v: [&str; 5]| v.iter().position(|x| x.eq_ignore_ascii_case(s) || x.to_lowercase() == s.to_lowercase());
    find(SPECIALS).or_else(|| find(specials(l)))
}

/// A piece of what goes between the brackets.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Part {
    Special(usize),
    Column(String),
    /// Between two columns: all those from one to the other.
    To,
}

/// `'` in front of the characters that mean something inside the brackets.
pub fn escape_item(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '[' | ']' | '#' | '\'') {
            o.push('\'');
        }
        o.push(c);
    }
    o
}
fn unescape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut c = s.chars();
    while let Some(x) = c.next() {
        if x == '\'' {
            if let Some(y) = c.next() {
                o.push(y);
            }
        } else {
            o.push(x);
        }
    }
    o
}

/// The parts between the outer brackets, in the file's form or as typed.
pub(crate) fn parse_body(body: &str, l: Language) -> Option<Vec<Part>> {
    let b = body.trim();
    if b.is_empty() {
        return Some(vec![]);
    }
    if let Some(r) = b.strip_prefix('@') {
        let mut v = vec![Part::Special(THIS_ROW)];
        let r = r.trim();
        if r.starts_with('[') {
            v.extend(items(r, l)?);
        } else if !r.is_empty() {
            v.push(Part::Column(unescape(r)));
        }
        return Some(v);
    }
    if b.starts_with('[') {
        return items(b, l);
    }
    if b.starts_with('#') {
        return Some(vec![Part::Special(special(b, l)?)]);
    }
    Some(vec![Part::Column(unescape(b))])
}
/// `[#Headers],[A]:[B]`.
fn items(b: &str, l: Language) -> Option<Vec<Part>> {
    let mut v = vec![];
    let mut c = b.chars().peekable();
    while let Some(x) = c.next() {
        match x {
            '[' => {
                let mut t = String::new();
                loop {
                    match c.next()? {
                        '\'' => {
                            t.push('\'');
                            t.push(c.next()?);
                        }
                        ']' => break,
                        y => t.push(y),
                    }
                }
                let t = t.trim();
                v.push(if t.starts_with('#') { Part::Special(special(t, l)?) } else { Part::Column(unescape(t)) });
            }
            ':' => v.push(Part::To),
            ',' | ';' | ' ' => {}
            _ => return None,
        }
    }
    Some(v)
}

/// Whether a column name can go after `@` without brackets.
fn plain(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.'))
}

/// The parts as the file writes them (`[[#This Row],[Price]]`), or as the locale shows them
/// (`[@Price]`, `[[#Encabezados];[Precio]]`).
pub(crate) fn write_body(v: &[Part], cv: Option<&Conventions>) -> String {
    let names = cv.map_or(SPECIALS, |c| specials(c.language));
    let item = |p: &Part| match p {
        Part::Special(k) => format!("[{}]", names[*k]),
        Part::Column(c) => format!("[{}]", escape_item(c)),
        Part::To => ":".into(),
    };
    if cv.is_some() && v.first() == Some(&Part::Special(THIS_ROW)) {
        let rest = &v[1..];
        return match rest {
            [] => "[@]".into(),
            [Part::Column(c)] if plain(c) => format!("[@{}]", escape_item(c)),
            _ => format!("[@{}]", rest.iter().map(item).collect::<String>()),
        };
    }
    match v {
        [] => "[]".into(),
        [Part::Column(c)] => format!("[{}]", escape_item(c)),
        [Part::Special(k)] => format!("[{}]", names[*k]),
        _ => {
            let sep = cv.map_or(',', |c| c.separator);
            let mut o = String::from("[");
            for (i, p) in v.iter().enumerate() {
                if i > 0 && *p != Part::To && v[i - 1] != Part::To {
                    o.push(sep);
                }
                o.push_str(&item(p));
            }
            o.push(']');
            o
        }
    }
}

/// `Table1[...]` split into the name and what is inside the outer brackets.
pub(crate) fn split_ref(t: &str) -> Option<(&str, &str)> {
    let (n, rest) = t.split_once('[')?;
    let body = rest.strip_suffix(']')?;
    (!n.ends_with('!')).then_some((n, body))
}

/// A structured reference of the file as the locale shows it.
pub(crate) fn to_display(t: &str, cv: &Conventions) -> Option<String> {
    let (n, body) = split_ref(t)?;
    let v = parse_body(body, Language::En)?;
    Some(format!("{n}{}", write_body(&v, Some(cv))))
}
/// A structured reference as typed, as the file writes it.
pub(crate) fn to_file(t: &str, cv: &Conventions) -> Option<String> {
    let (n, body) = split_ref(t)?;
    let v = parse_body(body, cv.language)?;
    Some(format!("{n}{}", write_body(&v, None)))
}

/// Rewrites the structured references of a formula; `f` gets the table name and the parts and
/// says what to put instead, if anything changes.
pub(crate) fn rewrite(formula: &str, f: &mut dyn FnMut(&str, &[Part]) -> Option<String>) -> Option<String> {
    rewrite_named(formula, None, f)
}
/// Whether token `k` is a word on its own, which can be the name of a table: not a function, nor
/// a name of some sheet.
fn alone(v: &[Token], k: usize) -> bool {
    matches!(&v[k], Token::Ident(t) if !t.contains(['!', '\'', '['])) && !matches!(v.get(k + 1), Some(Token::Op("("))) && !matches!(k.checked_sub(1).map(|j| &v[j]), Some(Token::Ident(p)) if p.ends_with('!'))
}
/// [`rewrite`], which also gives `f` the name of the table `bare` when it is on its own, as in
/// `ROWS(Table1)`: with no parts.
fn rewrite_named(formula: &str, bare: Option<&str>, f: &mut dyn FnMut(&str, &[Part]) -> Option<String>) -> Option<String> {
    if !formula.contains('[') && !bare.is_some_and(|n| mentions(formula, n)) {
        return None;
    }
    let mut o = String::with_capacity(formula.len() + 8);
    let mut changed = false;
    let all = tokens(formula);
    for (k, x) in all.iter().enumerate() {
        if let Token::Ident(t) = x {
            if bare.is_some_and(|n| n.eq_ignore_ascii_case(t)) && alone(&all, k) {
                if let Some(new) = f(t, &[]) {
                    o.push_str(&new);
                    changed = true;
                    continue;
                }
            }
            if let Some((n, body)) = split_ref(t) {
                if let Some(v) = parse_body(body, Language::En) {
                    if let Some(new) = f(n, &v) {
                        o.push_str(&new);
                        changed = true;
                        continue;
                    }
                }
            }
        }
        o.push_str(x.text());
    }
    changed.then_some(o)
}

/// Whether the text has that name in it, in capitals or not.
pub(crate) fn mentions(text: &str, name: &str) -> bool {
    let (t, n) = (text.as_bytes(), name.as_bytes());
    !n.is_empty() && t.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n))
}

/// The name of a reference: the table's, or that of the table the cell is in if it has none.
fn names_table(n: &str, t: &Table, here: bool) -> bool {
    if n.is_empty() { here } else { n.eq_ignore_ascii_case(&t.name) }
}

/// A formula after renaming a table, or some of its columns: each with its old name and the new one.
pub(crate) fn renamed(formula: &str, t: &Table, here: bool, name: &str, columns: &[(String, String)]) -> Option<String> {
    rewrite_named(formula, Some(&t.name), &mut |n, v| {
        if !names_table(n, t, here) {
            return None;
        }
        if v.is_empty() {
            return (n != name).then(|| name.to_string());
        }
        let mut v = v.to_vec();
        let mut changed = !n.is_empty() && n != name;
        for p in v.iter_mut().filter(|_| !columns.is_empty()) {
            if let Part::Column(c) = p {
                let low = c.to_lowercase();
                if let Some((_, new)) = columns.iter().find(|x| x.0.to_lowercase() == low) {
                    *c = new.clone();
                    changed = true;
                }
            }
        }
        let n = if n.is_empty() { "" } else { name };
        changed.then(|| format!("{n}{}", write_body(&v, None)))
    })
}

/// A formula after some columns of the table go away: what named them is `#REF!`, and a span of
/// columns that started or ended in one keeps those that are left.
pub(crate) fn without_columns(formula: &str, t: &Table, here: bool, gone: &dyn Fn(usize) -> bool) -> Option<String> {
    let place = |c: &str| t.column(c).map(|c| (c - t.range.c0) as usize);
    rewrite_named(formula, Some(&t.name), &mut |n, v| {
        if !names_table(n, t, here) {
            return None;
        }
        if (0..t.columns.len()).all(gone) {
            return Some("#REF!".into());
        }
        let (mut out, mut changed, mut k) = (vec![], false, 0);
        while k < v.len() {
            if let (Part::Column(a), Some(Part::To), Some(Part::Column(b))) = (&v[k], v.get(k + 1), v.get(k + 2)) {
                let (Some(x), Some(y)) = (place(a), place(b)) else { return None };
                let left: Vec<usize> = (x.min(y)..=x.max(y)).filter(|j| !gone(*j)).collect();
                let (Some(p), Some(q)) = (left.first(), left.last()) else { return Some("#REF!".into()) };
                let (p, q) = if x <= y { (*p, *q) } else { (*q, *p) };
                changed |= (p, q) != (x, y);
                out.push(Part::Column(t.columns[p].clone()));
                if p != q {
                    out.extend([Part::To, Part::Column(t.columns[q].clone())]);
                }
                k += 3;
                continue;
            }
            if let Part::Column(c) = &v[k] {
                if place(c).is_some_and(gone) {
                    return Some("#REF!".into());
                }
            }
            out.push(v[k].clone());
            k += 1;
        }
        changed.then(|| format!("{n}{}", write_body(&out, None)))
    })
}

/// A formula after the tables that `gone` knows by their names go away: what named them is `#REF!`.
pub(crate) fn without(formula: &str, gone: &dyn Fn(&str) -> bool) -> Option<String> {
    let v = tokens(formula);
    let lost = |k: usize| matches!(&v[k], Token::Ident(t) if split_ref(t).map_or_else(|| alone(&v, k) && gone(t), |x| !x.0.is_empty() && gone(x.0)));
    (0..v.len()).any(lost).then(|| (0..v.len()).map(|k| if lost(k) { "#REF!" } else { v[k].text() }).collect())
}

/// A formula with each reference to the table replaced by its cells (`$B$2:$B$9`, or `B5` for
/// the row of the cell), as seen from cell `at` of sheet `here`.
pub(crate) fn to_a1(formula: &str, t: &Table, own_sheet: Option<&str>, at: (u32, u32), here: bool) -> Option<String> {
    all_to_a1(formula, at, &|n| names_table(n, t, here).then_some((t, own_sheet)))
}
/// The same for every table `find` knows by its name (none, for the one the cell is in), which
/// says its sheet if it is another one.
pub(crate) fn all_to_a1<'a>(formula: &str, at: (u32, u32), find: &dyn Fn(&str) -> Option<(&'a Table, Option<&'a str>)>) -> Option<String> {
    let v = tokens(formula);
    let mut o = String::with_capacity(formula.len() + 8);
    let mut changed = false;
    for (k, x) in v.iter().enumerate() {
        let new = match x {
            Token::Ident(t) => match split_ref(t) {
                Some((n, body)) => parse_body(body, Language::En).and_then(|p| in_cells(&find(n)?, &p, at)),
                // The name on its own is all its data.
                None => alone(&v, k).then(|| find(t)).flatten().and_then(|t| in_cells(&t, &[], at)),
            },
            _ => None,
        };
        changed |= new.is_some();
        o.push_str(new.as_deref().unwrap_or(x.text()));
    }
    changed.then_some(o)
}
fn in_cells((t, own_sheet): &(&Table, Option<&str>), v: &[Part], at: (u32, u32)) -> Option<String> {
    let r = resolve(t, v, at)?;
    let row = v.contains(&Part::Special(THIS_ROW));
    let corner = |f: u32, c: u32| if row { format!("{}{}", letters(c), f + 1) } else { format!("${}${}", letters(c), f + 1) };
    let mut s = corner(r.f0, r.c0);
    if !r.is_single() {
        s = format!("{s}:{}", corner(r.f1, r.c1));
    }
    Some(match own_sheet {
        Some(h) => format!("{}!{s}", crate::functions::quote_sheet(h)),
        None => s,
    })
}

/// The cells the parts of a reference to `t` take, seen from cell `at`.
pub(crate) fn resolve(t: &Table, v: &[Part], at: (u32, u32)) -> Option<Range> {
    let r = t.range;
    let (header, tot) = (t.header as u32, t.totals as u32);
    let (data0, data1) = (r.f0 + header, (r.f1 + 1).checked_sub(tot + 1)?);
    let mut rows: Option<(u32, u32)> = None;
    let mut cols: Option<(u32, u32)> = None;
    for p in v {
        let f = match p {
            Part::To => continue,
            Part::Special(4) => (data0..=data1).contains(&at.0).then_some((at.0, at.0))?,
            Part::Special(0) => (r.f0, r.f1),
            Part::Special(1) => (data0, data1),
            Part::Special(2) => (header > 0).then_some((r.f0, r.f0))?,
            Part::Special(3) => (tot > 0).then_some((r.f1, r.f1))?,
            Part::Special(_) => return None,
            Part::Column(c) => {
                let c = t.column(c)?;
                cols = Some(cols.map_or((c, c), |k| (k.0.min(c), k.1.max(c))));
                continue;
            }
        };
        rows = Some(rows.map_or(f, |k| (k.0.min(f.0), k.1.max(f.1))));
    }
    let (f0, f1) = rows.unwrap_or((data0, data1));
    let (c0, c1) = cols.unwrap_or((r.c0, r.c1));
    (f0 <= f1 && f1 < MAX_ROWS).then_some(Range { f0, c0, f1, c1 })
}

/// A name for a new table or column: `base` with the first number that is free.
pub(crate) fn free_name(base: &str, taken: &dyn Fn(&str) -> bool) -> String {
    (1..).map(|i| format!("{base}{i}")).find(|n| !taken(n)).unwrap_or_default()
}

/// Whether a table name is valid: a letter, `_` or `\` first, then letters, digits, `_` and `.`;
/// not like a cell or R1C1 reference.
pub fn valid_name(n: &str) -> bool {
    let mut c = n.chars();
    let Some(first) = c.next() else { return false };
    if !(first.is_alphabetic() || first == '_' || first == '\\') || n.chars().count() > 255 {
        return false;
    }
    if !n.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '\\')) {
        return false;
    }
    let u = n.to_uppercase();
    !(crate::cell_ref(n).is_some() || u == "R" || u == "C" || u.starts_with('R') && u[1..].chars().next().is_some_and(|c| c.is_ascii_digit() || c == 'C'))
}

/// Turns the header texts into valid, distinct column names.
pub(crate) fn column_names(v: Vec<String>, base: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(v.len());
    // Those there are, and the number each one that is repeated goes for: a table may have as
    // many columns as a sheet.
    let (mut taken, mut next) = (std::collections::HashSet::new(), std::collections::HashMap::new());
    // The ones that are made up do not take a name that another column has further on.
    let given: std::collections::HashSet<String> = if v.iter().any(|t| t.trim().is_empty()) { v.iter().map(|t| t.trim().to_lowercase()).collect() } else { Default::default() };
    for (k, t) in v.into_iter().enumerate() {
        let t = t.trim().chars().take(255).collect::<String>();
        let made_up = t.is_empty();
        let t = if t.is_empty() { format!("{base}{}", k + 1) } else { t };
        let mut n = t.clone();
        while made_up && given.contains(&n.to_lowercase()) || !taken.insert(n.to_lowercase()) {
            let i = next.entry(t.to_lowercase()).or_insert(1u32);
            *i += 1;
            n = format!("{t}{i}");
        }
        out.push(n);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_columns() {
        let names = |v: &[&str]| column_names(v.iter().map(|s| s.to_string()).collect(), "Col");
        assert_eq!(names(&["a", "A", "a2", "", "a", " b "]), ["a", "A2", "a22", "Col4", "a3", "b"]);
        // As many as a sheet has, all the same: it took minutes.
        assert_eq!(names(&["", "Col1", "col12"]), ["Col13", "Col1", "col12"]);
        let v = column_names(vec!["x".into(); 16_384], "Col");
        assert_eq!((v[0].as_str(), v[16_383].as_str()), ("x", "x16384"));
    }
    use ooxml::regional::Regional;

    fn table() -> Table {
        Table {
            name: "Ventas".into(),
            id: 1,
            columns: vec!["Producto".into(), "Precio total".into(), "Uds".into()],
            column_ids: vec![1, 2, 3],
            totals_row: vec![Total::Label("Total".into()), Total::Function(Function::Sum), Total::None],
            calculated: vec![None, None, None],
            range: Range::read("B2:D10").unwrap(),
            header: true,
            totals: true,
            banded_rows: true,
            banded_columns: false,
            first_column: false,
            last_column: false,
            style: Some("TableStyleMedium2".into()),
            filter: None,
            part: "xl/tables/table1.xml".into(),
        }
    }

    #[test]
    fn shown_and_typed() {
        let es = Regional::EsEs.conventions();
        let en = Regional::EnUs.conventions();
        let cases = [
            ("T[[#This Row],[Uds]]", "T[@Uds]", "T[@Uds]"),
            ("T[[#This Row],[Precio total]]", "T[@[Precio total]]", "T[@[Precio total]]"),
            ("T[#Totals]", "T[#Totales]", "T[#Totals]"),
            ("T[[#Headers],[Uds]]", "T[[#Encabezados];[Uds]]", "T[[#Headers],[Uds]]"),
            ("T[[#All],[A]:[B]]", "T[[#Todo];[A]:[B]]", "T[[#All],[A]:[B]]"),
            ("T[Uds]", "T[Uds]", "T[Uds]"),
            ("T[]", "T[]", "T[]"),
            ("T[[#This Row],[A]:[B]]", "T[@[A]:[B]]", "T[@[A]:[B]]"),
        ];
        for (file, shown_es, shown_en) in cases {
            assert_eq!(to_display(file, es).as_deref(), Some(shown_es), "{file}");
            assert_eq!(to_display(file, en).as_deref(), Some(shown_en), "{file}");
            assert_eq!(to_file(shown_es, es).as_deref(), Some(file), "{shown_es}");
            assert_eq!(to_file(shown_en, en).as_deref(), Some(file), "{shown_en}");
        }
        // English always works, and the brackets of a name are escaped.
        assert_eq!(to_file("T[[#Totals];[Uds]]", es).as_deref(), Some("T[[#Totals],[Uds]]"));
        assert_eq!(escape_item("a[1]#'"), "a'[1']'#''");
        assert_eq!(to_file("T[@[a'[1']]]", es).as_deref(), Some("T[[#This Row],[a'[1']]]"));
    }

    #[test]
    fn renames_and_cells() {
        let t = table();
        let f = "SUM(Ventas[Uds])+Ventas[[#This Row],[Uds]]*Otra[Uds]";
        assert_eq!(renamed(f, &t, false, "Pedidos", &[]).unwrap(), "SUM(Pedidos[Uds])+Pedidos[[#This Row],[Uds]]*Otra[Uds]");
        assert_eq!(renamed(f, &t, false, "Ventas", &[("uds".to_string(), "Cantidad".to_string())]).unwrap(), "SUM(Ventas[Cantidad])+Ventas[[#This Row],[Cantidad]]*Otra[Uds]");
        assert_eq!(renamed("[[#This Row],[Uds]]*2", &t, true, "Ventas", &[("Uds".to_string(), "N".to_string())]).unwrap(), "[[#This Row],[N]]*2");
        assert_eq!(renamed("SUM(A1:A3)", &t, false, "X", &[]), None);
        // The name on its own too, but not a function, a name of a sheet, a text or a longer name.
        assert_eq!(renamed("ROWS(ventas)+Ventas()+Hoja1!Ventas&\"Ventas\"+Ventas2", &t, false, "Pedidos", &[]).unwrap(), "ROWS(Pedidos)+Ventas()+Hoja1!Ventas&\"Ventas\"+Ventas2");
        assert_eq!(renamed("ROWS(Ventas)", &t, false, "Ventas", &[("Uds".to_string(), "N".to_string())]), None);
        let a = |f: &str, at| to_a1(f, &t, None, at, false).unwrap();
        assert_eq!(a("SUM(Ventas[Uds])", (0, 0)), "SUM($D$3:$D$9)");
        assert_eq!(a("Ventas[[#This Row],[Precio total]]*2", (4, 7)), "C5*2");
        assert_eq!(a("Ventas[#Totals]", (0, 0)), "$B$10:$D$10");
        assert_eq!(a("Ventas[[#Headers],[Producto]:[Uds]]", (0, 0)), "$B$2:$D$2");
        assert_eq!(to_a1("Ventas[Uds]", &t, Some("Mi hoja"), (0, 0), false).unwrap(), "'Mi hoja'!$D$3:$D$9");
    }

    #[test]
    fn deleted_columns_in_formulas() {
        let t = table();
        let f = |x: &str, v: &[usize]| without_columns(x, &t, false, &|k| v.contains(&k));
        assert_eq!(f("SUM(Ventas[Uds])", &[1]), None);
        assert_eq!(f("SUM(Ventas[Uds])+1", &[2]).unwrap(), "SUM(#REF!)+1");
        assert_eq!(f("SUM(Ventas[[Producto]:[Uds]])", &[2]).unwrap(), "SUM(Ventas[[Producto]:[Precio total]])");
        assert_eq!(f("SUM(Ventas[[#All],[Producto]:[Uds]])", &[0, 1]).unwrap(), "SUM(Ventas[[#All],[Uds]])");
        assert_eq!(f("SUM(Ventas[[Producto]:[Uds]])", &[1]), None);
        assert_eq!(f("ROWS(Ventas)", &[0, 1, 2]).unwrap(), "ROWS(#REF!)");
        assert_eq!(f("ROWS(Ventas)", &[0]), None);
        assert_eq!(f("ROWS(Ventas[#All])+Otra[Uds]", &[0, 1, 2]).unwrap(), "ROWS(#REF!)+Otra[Uds]");
    }

    #[test]
    fn names() {
        assert!(valid_name("Tabla1") && valid_name("_x") && valid_name("Año.2"));
        assert!(!valid_name("A1") && !valid_name("1a") && !valid_name("a b") && !valid_name("R1C1") && !valid_name("C") && !valid_name(""));
        assert_eq!(column_names(vec!["a".into(), "".into(), "A".into(), " b ".into()], "Columna"), ["a", "Columna2", "A2", "b"]);
        assert_eq!(free_name("Tabla", &|n| n == "Tabla1"), "Tabla2");
    }

    #[test]
    fn part_round_trip() {
        let mut t = table();
        t.calculated[2] = Some("Ventas[[#This Row],[Precio total]]*2".into());
        t.totals_row[2] = Total::Custom("MAX(Ventas[Uds])".into());
        t.filter = Some(Filter::new(t.range));
        let b = new_part(&t);
        let n = Node::read(&b).unwrap();
        let mut back = read(&n, "xl/tables/table1.xml", &[]).unwrap();
        // The filter covers the data, not the totals.
        assert_eq!(back.filter.as_ref().unwrap().range, Range::read("B2:D9").unwrap());
        back.filter = t.filter.clone();
        assert_eq!(back, t);
        let x = String::from_utf8(b).unwrap();
        assert!(x.contains("<tableColumn id=\"2\" name=\"Precio total\" totalsRowFunction=\"sum\"/>"), "{x}");
        assert!(x.contains("totalsRowCount=\"1\"") && x.contains("<tableStyleInfo name=\"TableStyleMedium2\" showFirstColumn=\"0\""), "{x}");
        // What is not understood stays.
        let s = x.replace("</table>", "<extLst><ext uri=\"{X}\"/></extLst></table>").replace("<tableColumn id=\"1\"", "<tableColumn xr3:uid=\"{U}\" id=\"1\"");
        let mut a = Tree::read(s.as_bytes()).unwrap();
        t.name = "Otra".into();
        write(&mut a, &t);
        let y = String::from_utf8(a.write()).unwrap();
        assert!(y.contains("xr3:uid=\"{U}\"") && y.ends_with("<extLst><ext uri=\"{X}\"/></extLst></table>") && y.contains("displayName=\"Otra\""), "{y}");
    }

    /// Found by the fuzzer: hiding the totals of a table of one row left it ending above its start.
    #[test]
    fn a_table_of_one_row_has_no_totals() {
        let t = |r: &str| read(&Node::read(format!("<table ref=\"{r}\" displayName=\"T\" totalsRowCount=\"1\"><tableColumns>{}</tableColumns></table>", "<tableColumn id=\"1\" name=\"a\"/>".repeat(4)).as_bytes()).unwrap(), "", &[]).unwrap();
        assert!(!t("A5:D5").totals);
        assert!(t("A5:D7").totals);
    }
}
