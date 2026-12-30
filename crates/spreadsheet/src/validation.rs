//! Data validation: what can be typed into a cell, and the drop-down list.
use ooxml::light_sort::LightSort as _;
use crate::edit::{err, Editor, R};
use crate::eval::{compare, compile, Ctx, Listed, Value};
use crate::dump::{around, insert, ORDER};
use crate::functions::shift;
use crate::{Sheet, Workbook, Range, Kind};
use ooxml::tree::{escape, Elem, Child};
use ooxml::xml::Node;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Class {
    #[default]
    Any,
    Whole,
    Decimal,
    List,
    Date,
    Hour,
    TextLength,
    Own,
}
impl Class {
    fn xml(self) -> &'static str {
        match self {
            Class::Any => "none",
            Class::Whole => "whole",
            Class::Decimal => "decimal",
            Class::List => "list",
            Class::Date => "date",
            Class::Hour => "time",
            Class::TextLength => "textLength",
            Class::Own => "custom",
        }
    }
    fn from_name(s: &str) -> Class {
        match s {
            "whole" => Class::Whole,
            "decimal" => Class::Decimal,
            "list" => Class::List,
            "date" => Class::Date,
            "time" => Class::Hour,
            "textLength" => Class::TextLength,
            "custom" => Class::Own,
            _ => Class::Any,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Warning {
    /// Does not let it be typed.
    #[default]
    Stop,
    /// Asks whether to go on.
    Warn,
    /// Only informs.
    Inform,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Validation {
    pub ranges: Vec<Range>,
    pub class: Class,
    /// Operator as in the XML (`between`, `greaterThan`…).
    pub operator: String,
    /// Formulas in English, as in the file.
    pub f1: String,
    pub f2: String,
    pub blank: bool,
    /// Arrow to drop down the list.
    pub dropdown: bool,
    pub input: Option<(String, String)>,
    pub error: Option<(String, String)>,
    /// What those two would say, title and text, while they are not shown.
    pub quiet: [Option<(String, String)>; 2],
    pub warning: Warning,
    /// Number in the file, to copy it as it is if it does not change. Those of the extension go after the others.
    pub order: Option<u32>,
}

const MAX_LIST: usize = 10_000;
/// Ranges in all the validations of a sheet.
const MAX_PIECES: usize = 10_000;
const TOO_MANY: &str = "Son demasiados trozos de validación";

/// A message in an attribute, where a line break is written as Excel does.
fn said(t: &str) -> String {
    escape(&ooxml::escape_x(t).replace('\n', "_x000a_")).to_string()
}

/// Reads a `dataValidations` block.
pub fn read(n: &Node) -> Vec<Validation> {
    let mut v = vec![];
    add(n, &mut 0, &mut v);
    v
}
/// Those of the extension of the sheet, where Excel puts the ones that name another sheet. `inside` is how many
/// there are in the other block, with cells or without them.
pub fn outside(ext: &Node, inside: u32, v: &mut Vec<Validation>) {
    let mut k = inside;
    ext.children.iter().flat_map(|e| e.all_items("dataValidations")).for_each(|b| add(b, &mut k, v));
}
fn add(n: &Node, order: &mut u32, v: &mut Vec<Validation>) {
    for d in n.all_items("dataValidation") {
        let k = *order;
        *order += 1;
        let ranges = Range::list(d.attr("sqref").or_else(|| d.child("sqref").map(|s| s.text.as_str())).unwrap_or(""));
        if ranges.is_empty() {
            continue;
        }
        let on = |a: &str| d.attr(a).is_some_and(|x| x == "1" || x == "true");
        // The line breaks come as `_x000a_`.
        let t = |a: &str| {
            let mut t = d.attr(a).unwrap_or("").to_string();
            ooxml::unescape(&mut t);
            t
        };
        let f = |a: &str| d.child(a).map(|x| crate::arrays::known_names(x.child("f").unwrap_or(x).text.trim().into())).unwrap_or_default();
        let quiet = |shown: &str, title: &str, text: &str| (!on(shown)).then(|| (t(title), t(text))).filter(|x| !x.0.is_empty() || !x.1.is_empty());
        v.push(Validation {
            ranges,
            class: Class::from_name(d.attr("type").unwrap_or("none")),
            operator: d.attr("operator").unwrap_or("between").into(),
            f1: f("formula1"),
            f2: f("formula2"),
            blank: on("allowBlank"),
            // The opposite of what the name says: 1 hides the arrow.
            dropdown: !on("showDropDown"),
            input: on("showInputMessage").then(|| (t("promptTitle"), t("prompt"))).filter(|x| !x.0.is_empty() || !x.1.is_empty()),
            error: on("showErrorMessage").then(|| (t("errorTitle"), t("error"))),
            quiet: [quiet("showInputMessage", "promptTitle", "prompt"), quiet("showErrorMessage", "errorTitle", "error")],
            warning: match d.attr("errorStyle") {
                Some("warning") => Warning::Warn,
                Some("information") => Warning::Inform,
                _ => Warning::Stop,
            },
            order: Some(k),
        });
    }
}
/// Leaves in the extension the ones that are still in `list`, with the cells they have now. `inside` is how many the
/// other block had.
fn keep_outside(ext: &mut Elem, inside: u32, list: &[Validation]) {
    let mut k = inside;
    let kept: HashMap<u32, &Validation> = list.iter().filter_map(|v| Some((v.order?, v))).collect();
    let empty = |c: &Child, name: &str| matches!(c, Child::E(e) if e.is(name) && e.elems().next().is_none());
    for e in ext.elems_mut() {
        for b in e.elems_mut().filter(|b| b.is("dataValidations")) {
            b.children.retain_mut(|c| {
                let Child::E(d) = c else { return true };
                if !d.is("dataValidation") {
                    return true;
                }
                k += 1;
                let now = kept.get(&(k - 1));
                if let (Some(v), Some(q)) = (now, d.child_mut("sqref")) {
                    if Range::list(&q.text()) != v.ranges {
                        q.set_text(&sqref(&v.ranges));
                    }
                }
                now.is_some() || d.child("sqref").is_none_or(|q| Range::list(&q.text()).is_empty())
            });
            let n = b.elems().count();
            b.set_attr("count", &n.to_string());
        }
        e.children.retain(|c| !empty(c, "dataValidations"));
    }
    ext.children.retain(|c| !empty(c, "ext"));
}
fn sqref(v: &[Range]) -> String {
    v.iter().map(|r| r.a1()).collect::<Vec<_>>().join(" ")
}

impl Validation {
    fn xml(&self, pre: &str) -> String {
        let mut a = format!(" type=\"{}\"", self.class.xml());
        if self.class != Class::List && self.class != Class::Own && self.class != Class::Any && self.operator != "between" {
            a += &format!(" operator=\"{}\"", escape(&self.operator));
        }
        if !matches!(self.warning, Warning::Stop) {
            a += if self.warning == Warning::Warn { " errorStyle=\"warning\"" } else { " errorStyle=\"information\"" };
        }
        if self.blank {
            a += " allowBlank=\"1\"";
        }
        if self.class == Class::List && !self.dropdown {
            a += " showDropDown=\"1\"";
        }
        if self.input.is_some() {
            a += " showInputMessage=\"1\"";
        }
        if let Some((t, m)) = self.input.as_ref().or(self.quiet[0].as_ref()) {
            a += &format!(" promptTitle=\"{}\" prompt=\"{}\"", said(t), said(m));
        }
        if let Some((t, m)) = self.error.as_ref().or(self.quiet[1].as_ref()) {
            if self.class != Class::Any && self.error.is_some() {
                a += " showErrorMessage=\"1\"";
            }
            a += &format!(" errorTitle=\"{}\" error=\"{}\"", said(t), said(m));
        }
        a += &format!(" sqref=\"{}\"", sqref(&self.ranges));
        let mut inside = String::new();
        if self.class != Class::Any && !self.f1.is_empty() {
            inside += &format!("<{pre}formula1>{}</{pre}formula1>", escape(&self.f1));
            if matches!(self.operator.as_str(), "between" | "notBetween") && !matches!(self.class, Class::List | Class::Own) {
                inside += &format!("<{pre}formula2>{}</{pre}formula2>", escape(&self.f2));
            }
        }
        if inside.is_empty() {
            format!("<{pre}dataValidation{a}/>")
        } else {
            format!("<{pre}dataValidation{a}>{inside}</{pre}dataValidation>")
        }
    }
    /// What it says for another cell: its formulas are written for the first one it is in.
    pub fn at(&self, (f, c): (u32, u32)) -> Validation {
        let a = self.anchor();
        self.moved(f as i64 - a.0 as i64, c as i64 - a.1 as i64)
    }
    fn moved(&self, df: i64, dc: i64) -> Validation {
        if (df, dc) == (0, 0) {
            return self.clone();
        }
        Validation { f1: shift(&self.f1, df, dc), f2: shift(&self.f2, df, dc), ..self.clone() }
    }
    fn anchor(&self) -> (u32, u32) {
        (self.ranges.iter().map(|g| g.f0).min().unwrap_or(0), self.ranges.iter().map(|g| g.c0).min().unwrap_or(0))
    }
    /// Values of the list in that cell: the ones written between quotes, those of a range or what
    /// a formula gives, such as `INDIRECT(A1)` to depend on another cell.
    pub fn options(&self, l: &Workbook, h: &Sheet, cell: (u32, u32)) -> Vec<String> {
        if self.class != Class::List {
            return vec![];
        }
        let f = self.f1.trim();
        if let Some(t) = f.strip_prefix('"').and_then(|t| t.strip_suffix('"')).filter(|t| !t.replace("\"\"", "").contains('"')) {
            return t.replace("\"\"", "\"").split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).take(MAX_LIST).collect();
        }
        let of = |sheet: &Sheet, r: Range| sheet.in_range(r).filter(|(_, c)| c.kind != Kind::Blank).map(|(_, c)| l.text(sheet, c).formatted.text).filter(|s| !s.is_empty()).take(MAX_LIST).collect();
        let a = self.anchor();
        if let Some((sheet, r)) = cell_ref(l, h, &shift(f, cell.0 as i64 - a.0 as i64, cell.1 as i64 - a.1 as i64), 0) {
            return of(sheet, r);
        }
        let Some(e) = crate::parse::compile_cell(f) else { return vec![] };
        match Ctx::new(l, h, cell, a).listed(&e) {
            Some(Listed::Cells(sheet, r)) => of(sheet, r),
            Some(Listed::Values(v)) => v.iter().filter(|v| !v.is_error()).map(Value::txt).filter(|s| !s.is_empty()).take(MAX_LIST).collect(),
            None => vec![],
        }
    }
    /// Is that value valid in that cell?
    pub fn matches(&self, l: &Workbook, h: &Sheet, (f, c): (u32, u32), v: &Value) -> bool {
        let empty = matches!(v, Value::Empty) || matches!(v, Value::Txt(t) if t.is_empty());
        if empty {
            return true;
        }
        let lacking = std::cell::Cell::new(false);
        let mut x = Ctx::new(l, h, (f, c), self.anchor());
        x.lacking = Some(&lacking);
        let eval = |s: &str| compile(s).map(|e| x.known(&e));
        match self.class {
            Class::Any => true,
            Class::List => {
                let t = match v {
                    Value::Num(n) => ooxml::format::general(*n, 15),
                    Value::Txt(t) => t.clone(),
                    Value::Log(b) => crate::logical(*b).into(),
                    _ => return false,
                };
                let ops = self.options(l, h, (f, c));
                let n = v.num().filter(|_| matches!(v, Value::Num(_)));
                ops.iter().any(|o| o.eq_ignore_ascii_case(&t) || n.is_some_and(|n| crate::input::number(o, 0., l.f1904).is_some_and(|x| x.0 == n)))
            }
            Class::Own => eval(&self.f1).is_some_and(|r| r.as_bool()),
            _ => {
                let y = match (self.class, v) {
                    (Class::TextLength, Value::Num(n)) => ooxml::format::general(*n, 15).chars().count() as f64,
                    (Class::TextLength, Value::Txt(t)) => t.chars().count() as f64,
                    (Class::TextLength, Value::Log(b)) => if *b { 9. } else { 5. },
                    (_, Value::Num(n)) => *n,
                    _ => return false,
                };
                if self.class == Class::Whole && y.fract() != 0. {
                    return false;
                }
                if self.class == Class::Hour && !(0. ..1.).contains(&y) {
                    return false;
                }
                let (Some(a), b) = (eval(&self.f1), eval(&self.f2)) else { return false };
                let y = Value::Num(y);
                let ca = compare(&y, &a);
                let between = |b: Option<Value>| ca.is_some_and(|o| o != Ordering::Less) && b.as_ref().and_then(|b| compare(&y, b)).is_some_and(|o| o != Ordering::Greater);
                match self.operator.as_str() {
                    "equal" => ca == Some(Ordering::Equal),
                    "notEqual" => ca.is_some_and(|o| o != Ordering::Equal),
                    "greaterThan" => ca == Some(Ordering::Greater),
                    "lessThan" => ca == Some(Ordering::Less),
                    "greaterThanOrEqual" => matches!(ca, Some(Ordering::Greater | Ordering::Equal)),
                    "lessThanOrEqual" => matches!(ca, Some(Ordering::Less | Ordering::Equal)),
                    "notBetween" => !between(b),
                    _ => between(b),
                }
            }
        }
    }
}

/// Range the text refers to: `A1:A5`, `Sheet2!$A$1:$A$9` or a defined name.
fn cell_ref<'a>(l: &'a Workbook, h: &'a Sheet, f: &str, depth: u8) -> Option<(&'a Sheet, Range)> {
    let f = f.trim().trim_start_matches('=');
    let (sheet, r) = match f.rsplit_once('!') {
        Some((n, r)) => (Some(n.trim_matches('\'').replace("''", "'")), r),
        None => (None, f),
    };
    let r = r.replace('$', "");
    if let Some(g) = Range::read(&r) {
        let h = match sheet {
            Some(n) => &*l.sheets[l.sheet_index(&n)?],
            None => h,
        };
        return Some((h, g));
    }
    // A defined name, at most twice in a row.
    let n = l.names.called(f).next()?;
    (depth < 2).then(|| cell_ref(l, h, &n.formula, depth + 1)).flatten()
}

/// What is left of `a` after removing `b`, as rectangles.
pub fn subtract(a: Range, b: Range) -> Vec<Range> {
    if b.f0 > a.f1 || b.f1 < a.f0 || b.c0 > a.c1 || b.c1 < a.c0 {
        return vec![a];
    }
    let mut v = vec![];
    if b.f0 > a.f0 {
        v.push(Range { f1: b.f0 - 1, ..a });
    }
    if b.f1 < a.f1 {
        v.push(Range { f0: b.f1 + 1, ..a });
    }
    let (f0, f1) = (a.f0.max(b.f0), a.f1.min(b.f1));
    if b.c0 > a.c0 {
        v.push(Range { f0, f1, c0: a.c0, c1: b.c0 - 1 });
    }
    if b.c1 < a.c1 {
        v.push(Range { f0, f1, c0: b.c1 + 1, c1: a.c1 });
    }
    v
}

impl Sheet {
    /// The validation of a cell.
    pub fn validation(&self, f: u32, c: u32) -> Option<&Validation> {
        self.validations.iter().find(|v| v.ranges.iter().any(|r| r.contains(f, c)))
    }
}

impl Workbook {
    /// Cells whose value their validation would not let in, at most `max`, and whether all
    /// were looked at (it gives up after some seconds).
    pub fn invalid_cells(&self, i: usize, max: usize) -> (Vec<(u32, u32)>, bool) {
        let Some(h) = self.sheets.get(i) else { return (vec![], true) };
        let (mut o, begin) = (vec![], std::time::Instant::now());
        for v in &h.validations {
            for r in &v.ranges {
                for (k, (f, c)) in h.in_range(*r).enumerate() {
                    if o.len() >= max || k % 256 == 255 && begin.elapsed().as_secs() >= 3 {
                        return (o, false);
                    }
                    let c = c.col as u32;
                    // What it will be is not known.
                    if !h.no_value.contains(&(f, c)) && !v.matches(self, h, (f, c), &crate::eval::cell_value(self, h, f, c)) {
                        o.push((f, c));
                    }
                }
            }
        }
        o.light_sort();
        o.dedup();
        (o, true)
    }
}
impl Editor {
    /// Sets (or removes, without `v`) the validation of a range, taking the range away from the existing ones.
    pub fn validate(&mut self, l: &mut Workbook, i: usize, r: Range, v: Option<Validation>) -> R<()> {
        self.validate_all(l, i, r, &[], v)
    }
    /// The same, also in `others`. The formulas are written for the first cell of `r`.
    pub fn validate_all(&mut self, l: &mut Workbook, i: usize, r: Range, others: &[Range], v: Option<Validation>) -> R<()> {
        if i >= l.sheets.len() {
            return Err("No existe esa hoja".into());
        }
        if l.sheets[i].protected {
            return Err("La hoja está protegida".into());
        }
        if others.len() > MAX_PIECES {
            return Err(TOO_MANY.into());
        }
        // Where there is none, there is nothing to remove nor to undo.
        let touched = |g: &Range| std::iter::once(&r).chain(others).any(|o| subtract(*g, *o) != [*g]);
        if v.is_none() && !l.sheets[i].validations.iter().flat_map(|x| &x.ranges).any(touched) {
            return Ok(());
        }
        let mut list: Vec<Validation> = vec![];
        for x in &l.sheets[i].validations {
            let mut ranges: Vec<Range> = x.ranges.iter().flat_map(|g| subtract(*g, r)).collect();
            for o in others {
                ranges = ranges.into_iter().flat_map(|g| subtract(g, *o)).collect();
            }
            if ranges.is_empty() {
                continue;
            }
            // Its first cell may be another one now.
            let first = Validation { ranges: ranges.clone(), ..Default::default() }.anchor();
            let mut y = x.at(first);
            if y.f1 != x.f1 || y.f2 != x.f2 {
                y.order = None;
            }
            y.ranges = ranges;
            list.push(y);
        }
        if list.iter().map(|x| x.ranges.len()).sum::<usize>() > MAX_PIECES {
            return Err(TOO_MANY.into());
        }
        if let Some(mut v) = v {
            v.ranges = std::iter::once(r).chain(others.iter().flat_map(|o| subtract(*o, r))).collect();
            let a = v.anchor();
            v = v.moved(a.0 as i64 - r.f0 as i64, a.1 as i64 - r.c0 as i64);
            v.order = None;
            list.push(v);
        }
        self.put_validations(l, i, r, list)
    }
    /// The whole list of validations of a sheet; those with their number are kept as they are.
    pub(crate) fn set_validations(&mut self, l: &mut Workbook, i: usize, list: Vec<Validation>) -> R<()> {
        self.put_validations(l, i, list.first().and_then(|v| v.ranges.first().copied()).unwrap_or(Range::single(0, 0)), list)
    }
    fn put_validations(&mut self, l: &mut Workbook, i: usize, focus: Range, list: Vec<Validation>) -> R<()> {
        self.whole(l, (i, focus), |s, l| {
            s.dump_around(l)?;
            let part = s.parts[i].clone();
            let x = crate::chunks::text(&s.package.part(&part).map_err(err)?).map_err(err)?;
            let (n, (node, ext, inside)) = around(
                &x,
                |a, pre| {
                    let old: Vec<Elem> = a.root.child("dataValidations").map(|d| d.elems().filter(|e| e.is("dataValidation")).cloned().collect()).unwrap_or_default();
                    let block = a.root.child("dataValidations").map(|b| b.childless());
                    a.root.remove("dataValidations");
                    let inside = old.len() as u32;
                    let mut ext = None;
                    if let Some(x) = a.root.child_mut("extLst").filter(|x| x.elems().any(|e| e.child("dataValidations").is_some())) {
                        keep_outside(x, inside, &list);
                        ext = Some(x.to_node());
                        if x.elems().next().is_none() {
                            a.root.remove("extLst");
                        }
                    }
                    let list: Vec<&Validation> = list.iter().filter(|v| v.order.is_none_or(|o| o < inside)).collect();
                    if list.is_empty() {
                        return Ok((None, ext, 0));
                    }
                    let mut b = match block {
                        Some(b) => a.copy(&b),
                        None => a.new(&format!("{pre}dataValidations")),
                    };
                    for v in list.iter().copied() {
                        let e = match v.order.and_then(|o| old.get(o as usize)) {
                            Some(e) => {
                                let mut e = a.copy(e);
                                // The range can be in an attribute or, in Excel 2010, in a child element.
                                e.remove("sqref");
                                e.set_attr("sqref", &sqref(&v.ranges));
                                e
                            }
                            None => a.from_text(&v.xml(pre)),
                        };
                        b.children.push(Child::E(e));
                    }
                    b.set_attr("count", &list.len().to_string());
                    let node = b.to_node();
                    insert(&mut a.root, b, ORDER);
                    Ok((Some(node), ext, list.len() as u32))
                },
                |f, _, o| {
                    o.push_str(f);
                    Ok(())
                },
            )
            .map_err(err)?;
            s.package.set(&part, n.into_bytes());
            let mut v = node.map(|n| read(&n)).unwrap_or_default();
            if let Some(x) = ext {
                outside(&x, inside, &mut v);
            }
            Arc::make_mut(&mut l.sheets[i]).validations = v;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workbook(extra: &str) -> (Editor, Workbook) {
        let mut q = crate::blank::template("Hoja1");
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        let rows: String = ["uno", "dos", "tres"].iter().enumerate().map(|(i, t)| format!("<row r=\"{}\"><c r=\"E{}\" t=\"inlineStr\"><is><t>{t}</t></is></c></row>", i + 1, i + 1)).collect();
        let s = s.replace("<sheetData/>", &format!("<sheetData>{rows}</sheetData>{extra}"));
        q.set("xl/worksheets/sheet1.xml", s.into_bytes());
        let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        (Editor::from_package(q).unwrap(), l)
    }
    fn reread(e: &mut Editor, l: &Workbook) -> Workbook {
        let b = e.bytes(l).unwrap();
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        Workbook::from_package(&mut q, &mut |_| {}).unwrap()
    }

    #[test]
    fn subtract_ranges() {
        let r = |s| Range::read(s).unwrap();
        assert_eq!(subtract(r("A1:C3"), r("B2")), vec![r("A1:C1"), r("A3:C3"), r("A2"), r("C2")]);
        assert_eq!(subtract(r("A1:A3"), r("A1:A3")), vec![]);
        assert_eq!(subtract(r("A1:A3"), r("C1")), vec![r("A1:A3")]);
    }

    /// The list of a cell that depends on what another one says.
    #[test]
    fn lists_that_a_formula_gives() {
        let (mut e, mut l) = workbook("");
        let t = |s: &str| s.to_string();
        e.write(&mut l, 0, vec![(0, 6, t("pear")), (1, 6, t("fig")), (0, 7, t("leek")), (0, 1, t("Fruit")), (1, 1, t("Greens")), (2, 1, t("none"))]).unwrap();
        e.define_name(&mut l, None, "Fruit", None, "$G$1:$G$2").unwrap();
        e.define_name(&mut l, None, "Greens", None, "$H$1").unwrap();
        let list = |f: &str| Some(Validation { class: Class::List, f1: f.into(), dropdown: true, ..Default::default() });
        let of = |l: &Workbook, f: u32| l.sheets[0].validation(f, 2).unwrap().options(l, &l.sheets[0], (f, 2));
        e.validate(&mut l, 0, Range::read("C1:C3").unwrap(), list("INDIRECT(B1)")).unwrap();
        assert_eq!((of(&l, 0), of(&l, 1), of(&l, 2)), (vec![t("pear"), t("fig")], vec![t("leek")], vec![]));
        let v = l.sheets[0].validation(1, 2).unwrap();
        assert!(v.matches(&l, &l.sheets[0], (1, 2), &Value::Txt(t("leek"))) && !v.matches(&l, &l.sheets[0], (1, 2), &Value::Txt(t("fig"))));
        for (f, x) in [("OFFSET($G$1,0,0,COUNTA($G:$G),1)", vec!["pear", "fig"]), ("SORT($G$1:$G$2)", vec!["fig", "pear"]), ("IF(B1=\"Fruit\",$G$1:$G$2,$H$1)", vec!["pear", "fig"])] {
            e.validate(&mut l, 0, Range::read("C1").unwrap(), list(f)).unwrap();
            assert_eq!(of(&l, 0), x, "{f}");
        }
        // A range without dollars is another one in each cell.
        e.validate(&mut l, 0, Range::read("C1:C2").unwrap(), list("G1:H1")).unwrap();
        assert_eq!((of(&l, 0), of(&l, 1)), (vec![t("pear"), t("leek")], vec![t("fig")]));
    }
    #[test]
    fn lists_numbers_and_saving() {
        let dv = "<dataValidations count=\"1\"><dataValidation type=\"whole\" operator=\"between\" allowBlank=\"1\" showErrorMessage=\"1\" errorTitle=\"Ojo\" error=\"De 1 a 10\" sqref=\"A1:A5\"><formula1>1</formula1><formula2>10</formula2></dataValidation></dataValidations>";
        let (mut e, mut l) = workbook(dv);
        let h = l.sheets[0].clone();
        let v = h.validation(2, 0).unwrap();
        assert_eq!((v.class, v.error.clone()), (Class::Whole, Some(("Ojo".into(), "De 1 a 10".into()))));
        assert!(v.matches(&l, &h, (2, 0), &Value::Num(3.)));
        assert!(!v.matches(&l, &h, (2, 0), &Value::Num(3.5)));
        assert!(!v.matches(&l, &h, (2, 0), &Value::Num(11.)));
        assert!(!v.matches(&l, &h, (2, 0), &Value::Txt("x".into())));
        // A list from a range in B2, which splits the one in A in two.
        let list = Validation { class: Class::List, f1: "$E$1:$E$3".into(), dropdown: true, input: Some(("Elige".into(), "Uno de la lista".into())), ..Default::default() };
        e.validate(&mut l, 0, Range::read("A3:B3").unwrap(), Some(list)).unwrap();
        let h = l.sheets[0].clone();
        assert_eq!(h.validations.len(), 2);
        assert_eq!(h.validation(2, 0).unwrap().class, Class::List);
        assert_eq!(h.validation(3, 0).unwrap().class, Class::Whole);
        let x = h.validation(2, 1).unwrap();
        assert_eq!(x.options(&l, &h, (2, 1)), ["uno", "dos", "tres"]);
        assert!(x.matches(&l, &h, (2, 1), &Value::Txt("DOS".into())));
        assert!(!x.matches(&l, &h, (2, 1), &Value::Txt("cuatro".into())));
        let r = reread(&mut e, &l);
        let h = &r.sheets[0];
        assert_eq!(h.validations.len(), 2);
        assert_eq!(h.validation(4, 0).unwrap().error.as_ref().unwrap().1, "De 1 a 10");
        assert_eq!(h.validation(2, 1).unwrap().input.as_ref().unwrap().0, "Elige");
        let many = vec![Range::single(9, 9); MAX_PIECES + 1];
        assert!(e.validate_all(&mut l, 0, Range::single(9, 9), &many, None).is_err());
        // Remove it and undo.
        e.validate(&mut l, 0, Range::read("A1:Z100").unwrap(), None).unwrap();
        assert!(l.sheets[0].validations.is_empty());
        assert!(reread(&mut e, &l).sheets[0].validations.is_empty());
        e.undo(&mut l, false).unwrap();
        assert_eq!(l.sheets[0].validations.len(), 2);
        assert_eq!(reread(&mut e, &l).sheets[0].validations.len(), 2);
    }

    #[test]
    fn typed_lists_and_length() {
        let (_, l) = workbook("");
        let h = &l.sheets[0];
        let v = Validation { class: Class::List, f1: "\"sí,no, quizá\"".into(), ..Default::default() };
        assert_eq!(v.options(&l, h, (0, 0)), ["sí", "no", "quizá"]);
        let n = Validation { class: Class::TextLength, operator: "lessThanOrEqual".into(), f1: "3".into(), ..Default::default() };
        assert!(n.matches(&l, h, (0, 0), &Value::Txt("abc".into())));
        assert!(!n.matches(&l, h, (0, 0), &Value::Txt("abcd".into())));
        let p = Validation { class: Class::Own, f1: "A1>2".into(), ..Default::default() };
        assert!(!p.matches(&l, h, (0, 0), &Value::Num(5.)));
    }
}
