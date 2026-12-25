//! What a pivot table does with its values: how each one is shown, and how they sort the items of
//! a field or leave only the biggest or the smallest ones.
use ooxml::light_sort::LightSort;
use super::{fields, Acc, Definition, Function, ACC};
use crate::{eval::Value, Workbook};
use ooxml::tree::escape;
use ooxml::xml::Node;
use std::collections::BTreeMap;
use std::fmt::Write;

/// The value of a cell as a part of another one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Show {
    #[default]
    Plain,
    OfTotal,
    OfRow,
    OfColumn,
}
/// With the names of `showDataAs`.
const SHOWN: [(Show, &str); 4] = [(Show::Plain, "normal"), (Show::OfTotal, "percentOfTotal"), (Show::OfRow, "percentOfRow"), (Show::OfColumn, "percentOfCol")];

/// A value of the table: a column of the source and what is done with it.
#[derive(Clone, Debug, PartialEq)]
pub struct Data {
    pub field: usize,
    pub function: Function,
    pub show: Show,
    /// Its title, if it is not the usual one.
    pub name: Option<String>,
    /// Number format of its own, by the `numFmtId` the file has.
    pub format: Option<u32>,
}
impl Show {
    pub const ALL: [Show; 4] = [Show::Plain, Show::OfTotal, Show::OfRow, Show::OfColumn];
}
impl Data {
    pub fn new(field: usize, function: Function) -> Data {
        Data { field, function, show: Show::Plain, name: None, format: None }
    }
    /// The number format of its cells: a percentage is 0.00% if nothing else is said.
    pub(crate) fn number_format(&self) -> Option<u32> {
        self.format.or((self.show != Show::Plain).then_some(10))
    }
}
/// How the items of a field are sorted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    pub descending: bool,
    /// By that value instead of by their names.
    pub by: Option<usize>,
}
/// Only the items with the biggest values, or the smallest ones. Those that tie with the last one
/// go in too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Top {
    pub count: u32,
    pub smallest: bool,
    pub by: usize,
}

/// Titles of the values: two cannot have the same one, nor that of a field.
pub fn titles(l: &Workbook, d: &Definition) -> Vec<String> {
    let mut used: std::collections::HashSet<String> = fields(l, d).into_iter().chain(d.names.values().cloned()).map(|n| n.to_lowercase()).collect();
    let names = fields(l, d);
    let mut o = vec![];
    // The number each repeated title goes for: they may be many.
    let mut next: std::collections::HashMap<String, u32> = Default::default();
    for v in &d.values {
        let t = v.name.clone().unwrap_or_else(|| crate::labels::label_for(v.function.name(), names.get(v.field).map_or("", |n| n)));
        let mut n = t.clone();
        while !used.insert(n.to_lowercase()) {
            let k = next.entry(t.to_lowercase()).or_insert(1);
            *k += 1;
            n = format!("{t}{k}");
        }
        o.push(n);
    }
    o
}

impl Definition {
    /// Takes a value away; what sorted or chose by it no longer does.
    pub fn remove_value(&mut self, k: usize) {
        if k >= self.values.len() {
            return;
        }
        self.values.remove(k);
        let to = |b: usize| (b != k).then(|| b - (b > k) as usize);
        self.order.retain(|_, o| match o.by.map(to) {
            Some(None) => false,
            Some(b) => {
                o.by = b;
                true
            }
            None => true,
        });
        self.top.retain(|_, t| to(t.by).map(|b| t.by = b).is_some());
    }
    /// What it sorts and chooses is on an axis, and what by is there.
    pub(crate) fn drop_lost_values(&mut self) {
        let n = self.values.len();
        let on = |f: &usize| self.rows.contains(f) || self.columns.contains(f);
        self.order.retain(|f, o| on(f) && o.by.is_none_or(|b| b < n) && *o != Order { descending: false, by: None });
        self.top.retain(|f, t| on(f) && t.by < n);
    }
}

/// A value as part of the total it is compared with.
pub(super) fn part(v: Value, of: &Value) -> Value {
    match (v, of.clone()) {
        (Value::Num(a), Value::Num(b)) if b != 0. => Value::Num(a / b),
        (e @ Value::Error(_), _) | (_, e @ Value::Error(_)) => e,
        _ => Value::Error(crate::eval::DIV0),
    }
}

/// A leaf of an axis: its path, where it was and its values, all the other axis together.
pub(super) type Leaf = (Box<[u32]>, u32, Vec<Acc>);

/// A value of the table, by its place, with what gives each thing that was added up.
pub(super) type ValueOf<'a> = &'a dyn Fn(usize, &dyn Fn(usize) -> Acc) -> Value;

/// Sorts the leaves of an axis and takes away what is not among the biggest or smallest ones.
/// They come sorted by the place of their items.
pub(super) fn arrange(d: &Definition, axis: &[usize], leaves: Vec<Leaf>, of: ValueOf) -> Vec<Leaf> {
    if !axis.iter().any(|f| d.order.contains_key(f) || d.top.contains_key(f)) {
        return leaves;
    }
    level(d, axis, 0, leaves, of)
}
fn level(d: &Definition, axis: &[usize], at: usize, leaves: Vec<Leaf>, of: ValueOf) -> Vec<Leaf> {
    let Some(field) = axis.get(at) else { return leaves };
    // The leaves of each item of this field.
    let mut groups: Vec<Vec<Leaf>> = vec![];
    for x in leaves {
        match groups.last_mut() {
            Some(g) if g[0].0[at] == x.0[at] => g.push(x),
            _ => groups.push(vec![x]),
        }
    }
    let value = |g: &[Leaf], k: usize| -> f64 {
        let sum = |j: usize| {
            let mut a = ACC;
            g.iter().filter_map(|x| x.2.get(j)).for_each(|x| a.join(x));
            a
        };
        match of(k, &sum) {
            Value::Num(n) => n,
            _ => f64::NAN,
        }
    };
    if let Some(t) = d.top.get(field).filter(|t| t.by < d.values.len()) {
        let v: Vec<f64> = groups.iter().map(|g| value(g, t.by)).collect();
        let mut s: Vec<f64> = v.iter().copied().filter(|x| !x.is_nan()).collect();
        s.sort_by(f64::total_cmp);
        if !t.smallest {
            s.reverse();
        }
        let last = s.get((t.count.max(1) as usize).min(s.len()).wrapping_sub(1)).copied().unwrap_or(f64::NAN);
        let mut k = 0;
        groups.retain(|_| {
            k += 1;
            if t.smallest { v[k - 1] <= last } else { v[k - 1] >= last }
        });
    }
    if let Some(o) = d.order.get(field) {
        match o.by.filter(|b| *b < d.values.len()) {
            Some(b) => {
                let mut v: Vec<(f64, Vec<Leaf>)> = groups.into_iter().map(|g| (value(&g, b), g)).collect();
                // The errors go last; the ties, by their names.
                v.light_sort_by(|a, b| a.0.is_nan().cmp(&b.0.is_nan()).then_with(|| if o.descending { b.0.total_cmp(&a.0) } else { a.0.total_cmp(&b.0) }));
                groups = v.into_iter().map(|x| x.1).collect();
            }
            None if o.descending => groups.reverse(),
            None => {}
        }
    }
    groups.into_iter().flat_map(|g| level(d, axis, at + 1, g, of)).collect()
}

/// Attributes of a `pivotField` with the order of its items.
pub(crate) fn sort_attrs(d: &Definition, field: usize) -> &'static str {
    match d.order.get(&field) {
        Some(o) if o.descending => " sortType=\"descending\"",
        Some(_) => " sortType=\"ascending\"",
        None => "",
    }
}
/// What goes after its items: the value that sorts them.
pub(crate) fn sort_scope(d: &Definition, field: usize) -> String {
    match d.order.get(&field).and_then(|o| o.by) {
        Some(v) => format!("<autoSortScope><pivotArea dataOnly=\"0\" outline=\"0\" fieldPosition=\"0\"><references count=\"1\"><reference field=\"4294967294\" count=\"1\" selected=\"0\"><x v=\"{v}\"/></reference></references></pivotArea></autoSortScope>"),
        None => String::new(),
    }
}
pub(crate) fn filters_xml(d: &Definition) -> String {
    let on: Vec<_> = d.top.iter().filter(|x| d.rows.contains(x.0) || d.columns.contains(x.0)).collect();
    if on.is_empty() {
        return String::new();
    }
    let mut o = format!("<filters count=\"{}\">", on.len());
    for (k, (f, t)) in on.into_iter().enumerate() {
        let small = if t.smallest { " top=\"0\"" } else { "" };
        let _ = write!(o, "<filter fld=\"{f}\" type=\"count\" evalOrder=\"-1\" id=\"{}\" iMeasureFld=\"{}\"><autoFilter ref=\"A1\"><filterColumn colId=\"0\"><top10{small} val=\"{n}\" filterVal=\"{n}\"/></filterColumn></autoFilter></filter>", k + 1, t.by, n = t.count);
    }
    o + "</filters>"
}
pub(crate) fn data_xml(d: &Definition, titles: &[String]) -> String {
    let mut o = format!("<dataFields count=\"{}\">", d.values.len());
    for (v, name) in d.values.iter().zip(titles) {
        let _ = write!(o, "<dataField name=\"{}\" fld=\"{}\"", escape(name), v.field);
        if v.function != Function::Sum {
            let _ = write!(o, " subtotal=\"{}\"", v.function.xml());
        }
        if let Some(s) = SHOWN.iter().find(|s| s.0 == v.show && v.show != Show::Plain) {
            let _ = write!(o, " showDataAs=\"{}\"", s.1);
        }
        o.push_str(" baseField=\"0\" baseItem=\"0\"");
        if let Some(f) = v.number_format() {
            let _ = write!(o, " numFmtId=\"{f}\"");
        }
        o.push_str("/>");
    }
    o + "</dataFields>"
}

/// The values a table brings, and what they sort and choose. The error is what cannot be redone.
pub(crate) fn read(l: &Workbook, d: &mut Definition, t: &Node, columns: usize) -> Result<(), &'static str> {
    for x in t.child("dataFields").into_iter().flat_map(|x| x.all_items("dataField")) {
        if d.values.len() >= super::MAX_VALUES {
            return Err("tiene más de 256 valores");
        }
        let kind = x.attr("showDataAs").unwrap_or("normal");
        let own = x.child("extLst").is_some_and(|e| e.find("dataField").is_some_and(|x| x.attr("pivotShowAs").is_some()));
        let show = SHOWN.iter().find(|s| s.1 == kind && !own).ok_or("enseña los valores como diferencias, acumulados o porcentajes de otro elemento")?.0;
        let field = x.num::<usize>("fld").filter(|f| *f < columns || d.calculated(*f).is_some()).ok_or("tiene un valor de un campo que no existe")?;
        let function = x.attr("subtotal").map_or(Some(Function::Sum), Function::from_xml).ok_or("usa una función que no se conoce aquí")?;
        // The general format is as good as none.
        let format = x.num::<u32>("numFmtId").filter(|f| *f != 0 && !(show != Show::Plain && *f == 10));
        d.values.push(Data { field, function, show, name: x.attr("name").map(String::from), format });
    }
    // The usual titles are made again: they follow the function and the language.
    let given: Vec<Option<String>> = d.values.iter_mut().map(|v| v.name.take()).collect();
    let usual = titles(l, d);
    for ((v, n), u) in d.values.iter_mut().zip(given).zip(usual) {
        v.name = n.filter(|n| *n != u && !n.is_empty());
    }
    let n = d.values.len();
    for (i, p) in t.child("pivotFields").into_iter().flat_map(|x| x.all_items("pivotField")).enumerate() {
        if !d.rows.contains(&i) && !d.columns.contains(&i) {
            continue;
        }
        let by = match p.child("autoSortScope") {
            None => None,
            Some(s) => {
                let r: Vec<&Node> = s.find("references").into_iter().flat_map(|r| r.all_items("reference")).collect();
                match r[..] {
                    [r] if r.attr("field") == Some("4294967294") => Some(r.child("x").and_then(|x| x.num::<usize>("v")).filter(|v| *v < n).ok_or("se ordena por un valor que no tiene")?),
                    _ => return Err("se ordena por los valores de una sola columna"),
                }
            }
        };
        let descending = match p.attr("sortType") {
            Some("descending") => Some(true),
            Some("ascending") => Some(false),
            _ => None,
        };
        if let Some(descending) = descending.filter(|x| *x || by.is_some()) {
            d.order.insert(i, Order { descending, by });
        }
        if matches!(p.attr("autoShow"), Some("1" | "true")) {
            // As Excel 2003 and older say it.
            let by = p.num::<usize>("rankBy").unwrap_or(0);
            if by < n {
                d.top.insert(i, Top { count: p.num("itemPageCount").unwrap_or(10).max(1), smallest: matches!(p.attr("topAutoShow"), Some("0" | "false")), by });
            }
        }
    }
    let dated: BTreeMap<usize, _> = ooxml::light_sort::small_map(crate::timelines::filters(t));
    for f in t.child("filters").into_iter().flat_map(|x| x.all_items("filter")) {
        const OTHER: &str = "tiene filtros por etiqueta o por valor";
        let field = f.num::<usize>("fld").ok_or(OTHER)?;
        if f.attr("type") == Some("dateBetween") && dated.contains_key(&field) {
            continue;
        }
        let ten = f.find("top10").filter(|x| f.attr("type") == Some("count") && !matches!(x.attr("percent"), Some("1" | "true"))).ok_or(OTHER)?;
        let by = f.num::<usize>("iMeasureFld").unwrap_or(0);
        let count = ten.num::<f64>("val").filter(|v| (1. ..=4e9).contains(v)).ok_or(OTHER)? as u32;
        if by >= n || !d.rows.contains(&field) && !d.columns.contains(&field) {
            return Err(OTHER);
        }
        d.top.insert(field, Top { count, smallest: matches!(ten.attr("top"), Some("0" | "false")), by });
    }
    Ok(())
}

#[cfg(test)]
#[path = "pivot_values_tests.rs"]
mod tests;
