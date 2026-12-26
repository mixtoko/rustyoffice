//! How a pivot table lays out the fields of its rows: compact, in outline or tabular form, where
//! the subtotals go, labels repeated in each row and an empty line after each item.
use super::{Calc, Definition};
use crate::pivot_layout::SKIPPED;
use ooxml::tree::{insert, Child, Elem, Tree};
use ooxml::xml::Node;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    /// The next field goes in the same column, further in.
    Compact,
    /// Each item in a row of its own, over its detail.
    Outline,
    /// The first detail goes in the row of its item.
    #[default]
    Tabular,
}
impl Shape {
    pub const ALL: [Shape; 3] = [Shape::Compact, Shape::Outline, Shape::Tabular];
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Form {
    pub shape: Shape,
    pub subtotal: bool,
    /// The subtotal is in the row of its item, over the detail. In tabular form it cannot be.
    pub top: bool,
    /// The label is in all the rows of the item, and not only in the first one.
    pub repeat: bool,
    /// An empty row after each item. The innermost field has none.
    pub blank: bool,
}
impl Default for Form {
    fn default() -> Form {
        Form { shape: Shape::Tabular, subtotal: true, top: true, repeat: false, blank: false }
    }
}
impl Form {
    /// Its items have a row of their own.
    pub(crate) fn heads(&self) -> bool {
        self.shape != Shape::Tabular
    }
    pub(crate) fn on_top(&self) -> bool {
        self.heads() && self.top
    }
}

/// Texts of the table that somebody wrote in place of the usual ones.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Captions {
    pub rows: Option<String>,
    pub columns: Option<String>,
    pub total: Option<String>,
}
const CAPTIONS: [&str; 3] = ["rowHeaderCaption", "colHeaderCaption", "grandTotalCaption"];

impl Definition {
    pub fn form_of(&self, field: usize) -> Form {
        self.forms.get(&field).copied().unwrap_or(self.form)
    }
    /// Changes the form of a field.
    pub fn set_form(&mut self, field: usize, f: Form) {
        self.forms.insert(field, f);
        self.join_forms();
    }
    /// Changes something of the form of all the fields.
    pub fn each_form(&mut self, f: impl Fn(&mut Form)) {
        let was = self.form.shape;
        f(&mut self.form);
        if self.form.shape != was {
            self.values_shape = None;
        }
        self.forms.values_mut().for_each(f);
        self.join_forms();
    }
    /// The form of the table is that of its first field, and only those that differ have their own.
    pub(crate) fn join_forms(&mut self) {
        if let Some(first) = self.rows.first().or(self.columns.first()).copied() {
            let all: Vec<(usize, Form)> = self.on_axes().map(|f| (f, self.form_of(f))).collect();
            self.form = self.form_of(first);
            self.forms = ooxml::light_sort::small_map(all.into_iter().filter(|x| x.1 != self.form));
        }
    }
    /// The names of the values follow the form of the table, and have no subtotals.
    pub(crate) fn values_form(&self) -> Form {
        Form { shape: self.values_shape.unwrap_or(self.form.shape), repeat: self.form.repeat, subtotal: false, top: false, blank: false }
    }
    /// The levels of the rows and of the columns: their fields, and nothing for the names of the
    /// values, if there are several.
    pub(crate) fn levels(&self) -> (Vec<Option<usize>>, Vec<Option<usize>>) {
        let all = |v: &[usize], here: bool| {
            let mut v: Vec<Option<usize>> = v.iter().copied().map(Some).collect();
            if here && self.values.len() > 1 {
                v.insert(self.position.unwrap_or(v.len()).min(v.len()), None);
            }
            v
        };
        (all(&self.rows, self.on_rows), all(&self.columns, !self.on_rows))
    }
    /// Column of each level of the rows, and how far in it goes there.
    pub(crate) fn places(&self) -> Vec<(u32, u8)> {
        let (mut at, mut depth) = (0, 0u8);
        let mut v = vec![];
        for f in self.levels().0 {
            v.push((at, depth));
            if f.map_or_else(|| self.values_form(), |f| self.form_of(f)).shape == Shape::Compact {
                depth = depth.saturating_add(1);
            } else {
                (at, depth) = (at + 1, 0);
            }
        }
        v
    }
    /// Something in the rows is not as in a plain table, where the cells tell what they are of.
    pub(crate) fn shaped(&self) -> bool {
        self.on_rows && self.values.len() > 1 || self.rows.iter().map(|f| self.form_of(*f)).any(|f| f.heads() || f.repeat || f.blank)
    }
}

/// Extension of `pivotField` of Excel 2010, with the repeated labels.
const FIELD_EXT: &str = "{2946ED86-A175-432a-8AC1-64E0C546D7DE}";
const X14: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";
/// The extension of a table that hides the row over its values.
pub(crate) const NO_VALUES_ROW: &str = "<extLst><ext uri=\"{962EF5D1-5CA2-4c93-8EF4-DBF5C05439D2}\" xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\"><x14:pivotTableDefinition hideValuesRow=\"1\"/></ext></extLst>";

/// The attributes of a `pivotField`, but for that of the subtotal.
pub(crate) fn field_attrs(f: Form) -> String {
    let mut o = String::from(match f.shape {
        Shape::Compact => "",
        Shape::Outline => " compact=\"0\"",
        Shape::Tabular => " compact=\"0\" outline=\"0\"",
    });
    if !f.top {
        o.push_str(" subtotalTop=\"0\"");
    }
    if f.blank {
        o.push_str(" insertBlankRow=\"1\"");
    }
    o
}
/// What goes last in a `pivotField`.
pub(crate) fn field_ext(f: Form) -> String {
    if !f.repeat {
        return String::new();
    }
    format!("<extLst><ext uri=\"{FIELD_EXT}\" xmlns:x14=\"{X14}\"><x14:pivotField fillDownLabels=\"1\"/></ext></extLst>")
}
/// The attributes of the table.
pub(crate) fn root_attrs(e: &mut Elem, d: &Definition) {
    if d.form.shape == Shape::Compact { e.remove_attr("compact") } else { e.set_attr("compact", "0") }
    if d.form.heads() {
        e.set_attr("outline", "1");
    }
    // That of the names of the values.
    let values = d.values_form();
    if values.shape == Shape::Compact { e.remove_attr("compactData") } else { e.set_attr("compactData", "0") }
    if values.heads() { e.set_attr("outlineData", "1") } else { e.remove_attr("outlineData") }
    // One value alone keeps the place that several would have.
    if d.on_rows { e.set_attr("dataOnRows", "1") } else { e.remove_attr("dataOnRows") }
    match d.position {
        Some(p) => e.set_attr("dataPosition", &p.to_string()),
        None => e.remove_attr("dataPosition"),
    }
    match (d.lists, e.attr("customListSort").as_deref()) {
        (false, None | Some("1" | "true")) => e.set_attr("customListSort", "0"),
        (true, Some("0" | "false")) => e.remove_attr("customListSort"),
        _ => {}
    }
    for (k, v) in CAPTIONS.iter().zip([&d.captions.rows, &d.captions.columns, &d.captions.total]) {
        match v {
            Some(v) => e.set_attr(k, v),
            None => e.remove_attr(k),
        }
    }
}

/// Reads the form of the fields and what goes with it.
pub(crate) fn read(d: &mut Definition, t: &Node, fields: &[&Node]) {
    let is = |n: &Node, a: &str, v: [&str; 2]| n.attr(a).is_some_and(|x| v.contains(&x));
    let (no, yes) = (["0", "false"], ["1", "true"]);
    let form = |n: &Node| Form {
        shape: if is(n, "outline", no) { Shape::Tabular } else if is(n, "compact", no) { Shape::Outline } else { Shape::Compact },
        subtotal: !is(n, "defaultSubtotal", no) || super::Function::all().any(|f| is(n, f.subtotal().0, yes)),
        top: !is(n, "subtotalTop", no),
        repeat: n.child("extLst").and_then(|e| e.find("pivotField")).is_some_and(|p| is(p, "fillDownLabels", yes)),
        blank: is(n, "insertBlankRow", yes),
    };
    let own = |n: &Node| super::Function::all().filter(|f| is(n, f.subtotal().0, yes)).collect::<Vec<_>>();
    d.subtotals = ooxml::light_sort::small_map(d.rows.iter().chain(&d.columns).filter_map(|i| Some((*i, own(fields.get(*i)?)))).filter(|x| !x.1.is_empty()));
    d.forms = ooxml::light_sort::small_map(d.on_axes().filter_map(|i| Some((i, form(fields.get(i)?)))));
    // The filters have neither rows nor subtotals.
    let first = d.rows.first().or(d.columns.first()).or(d.filters.first()).copied();
    d.form = first.map_or_else(Form::default, |f| d.form_of(f));
    let form = d.form;
    for f in &d.filters {
        d.forms.insert(*f, form);
    }
    d.join_forms();
    let text = |k: &str| t.attr(k).map(String::from);
    let [rows, columns, total] = CAPTIONS.map(text);
    d.captions = Captions { rows, columns, total };
    // Where the values go: as one more field, or as the table says if there is only one.
    let place = |n: &str| t.child(n).and_then(|x| x.all_items("field").position(|f| f.attr("x") == Some("-2")));
    let (rows, columns) = (place("rowFields"), place("colFields"));
    d.on_rows = rows.is_some() || columns.is_none() && is(t, "dataOnRows", yes);
    let at = rows.or(columns).or(t.num("dataPosition"));
    d.place_values(d.on_rows, at.unwrap_or(usize::MAX));
    let shape = if !is(t, "compactData", no) { Shape::Compact } else if is(t, "outlineData", yes) { Shape::Outline } else { Shape::Tabular };
    // Only told where it is seen.
    d.values_shape = Some(shape).filter(|s| *s != d.form.shape && rows.is_some() && !d.rows.is_empty());
    // Only Excel 2010 and later say it, and hide it in the tables they make.
    d.values_row = !t.child("extLst").and_then(|e| e.find("pivotTableDefinition")).is_some_and(|x| is(x, "hideValuesRow", yes));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Data,
    Subtotal,
    Blank,
    Total,
}
/// What a row or a column of the data is of.
#[derive(Clone, Debug)]
pub(crate) struct Line {
    pub kind: Kind,
    /// The function of a subtotal, if it is not that of the value.
    pub by: Option<super::Function>,
    /// Items from the outermost level, by their place among those of the field, or `SKIPPED`; and
    /// which value, at the level of their names.
    pub path: Box<[u32]>,
    pub value: u32,
}
/// With more lines than these the file does not say what they are of.
pub(crate) const MAX_LINES: usize = 100_000;

/// Writes what each row and column is of (`rowItems` and `colItems`), if all its items are among
/// those of the file. `place` tells where each item of a field is in its cache.
pub(crate) fn put_lines(a: &mut Tree, d: &Definition, calc: &Calc, place: &dyn Fn(usize, u32) -> Option<usize>, order: &[&str]) -> bool {
    for n in ["rowItems", "colItems"] {
        while a.root.remove(n) {}
    }
    // Nor are those of the ODS it came from true any more.
    a.root.child_mut("extLst").into_iter().flat_map(|e| e.elems_mut()).filter_map(|e| e.child_mut("odf")).for_each(|o| o.remove_attr("lines"));
    let pre = match a.root.prefix() {
        "" => String::new(),
        p => format!("{p}:"),
    };
    // The items of each field are asked for by their place in the table, not in the cache.
    let mut spots: HashMap<usize, HashMap<usize, u32>> = HashMap::new();
    let all = a.root.child("pivotFields");
    for (i, e) in all.iter().flat_map(|x| x.elems()).filter(|e| e.is("pivotField")).enumerate() {
        if d.rows.contains(&i) || d.columns.contains(&i) {
            let list = e.child("items");
            let items = list.iter().flat_map(|l| l.elems()).filter(|e| e.is("item")).enumerate();
            spots.insert(i, items.filter_map(|(k, e)| Some((e.attr("x")?.parse().ok()?, k as u32))).collect());
        }
    }
    let mut list = |name: &str, levels: &[Option<usize>], lines: &[Line]| -> Option<Elem> {
        let mut before: Vec<u32> = vec![];
        let mut list = a.new(&format!("{pre}{name}"));
        list.set_attr("count", &lines.len().to_string());
        let (i, x) = (a.new(&format!("{pre}i")), a.new(&format!("{pre}x")));
        for l in lines {
            let of = |(k, f): (&u32, &Option<usize>)| match f {
                Some(f) if *k != SKIPPED => spots.get(f)?.get(&place(*f, *k)?).copied(),
                _ => Some(*k),
            };
            let mut path = l.path.iter().zip(levels).map(of).collect::<Option<Vec<u32>>>()?;
            let mut e = i.clone();
            if l.kind == Kind::Total {
                path = vec![0];
            }
            if let Some(f) = l.by {
                e.set_attr("t", f.subtotal().1);
            } else if let Some(t) = [(Kind::Subtotal, "default"), (Kind::Blank, "blank"), (Kind::Total, "grand")].iter().find(|x| x.0 == l.kind) {
                e.set_attr("t", t.1);
            }
            let same = before.iter().zip(&path).take_while(|(a, b)| a == b).count().min(path.len().saturating_sub(1));
            let same = if l.kind == Kind::Total { 0 } else { same };
            if same > 0 {
                e.set_attr("r", &same.to_string());
            }
            if l.value > 0 {
                e.set_attr("i", &l.value.to_string());
            }
            for k in &path[same..] {
                let mut x = x.clone();
                if *k > 0 {
                    x.set_attr("v", &k.to_string());
                }
                e.children.push(Child::E(x));
            }
            list.children.push(Child::E(e));
            before = path;
        }
        Some(list)
    };
    let (rows, cols) = d.levels();
    let (Some(rows), Some(cols)) = (list("rowItems", &rows, &calc.row_lines), list("colItems", &cols, &calc.col_lines)) else { return false };
    if calc.row_lines.is_empty() || calc.col_lines.is_empty() {
        return false;
    }
    insert(&mut a.root, rows, order);
    insert(&mut a.root, cols, order);
    true
}

#[cfg(test)]
#[path = "pivot_form_tests.rs"]
mod tests;
