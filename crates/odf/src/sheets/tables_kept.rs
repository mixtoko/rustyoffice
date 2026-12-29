//! What an Excel table has and a database range does not: its style, its totals row and its
//! calculated columns, in `ro:` attributes and elements of the range; and the formulas that name
//! tables, in `ro:structured` next to the one with references to cells.
use super::{escaped, xml_escape};
use ooxml::xml::Node;
use std::collections::HashMap;

/// The part `spreadsheet::for_ods` leaves with the formulas that named tables.
const NOTES: &str = "rustyoffice/structured.xml";
/// Columns of all the tables of a workbook: a database range takes a line, its table one per column.
pub(super) const MAX_COLUMNS: u32 = 1 << 17;
/// More than Excel takes in a formula.
const MAX_FORMULA: usize = 4 * 8192;

const FUNCTIONS: [&str; 9] = ["sum", "average", "count", "countNums", "max", "min", "stdDev", "var", "custom"];
const LOOKS: [(&str, &str); 4] = [("first", "showFirstColumn"), ("last", "showLastColumn"), ("rows", "showRowStripes"), ("columns", "showColumnStripes")];

/// The tables a formula names; `None` if some reference has no name, is to another workbook or is
/// not closed.
pub(super) fn named(f: &str) -> Option<Vec<&str>> {
    if f.len() > MAX_FORMULA {
        return None;
    }
    let b = f.as_bytes();
    let (mut v, mut i, mut word) = (vec![], 0, 0);
    while i < b.len() {
        match b[i] {
            q @ (b'"' | b'\'') => {
                i += 1 + b[i + 1..].iter().position(|c| *c == q)? + 1;
                word = i;
            }
            b'[' => {
                if word == i {
                    return None;
                }
                v.push(&f[word..i]);
                let mut depth = 0;
                loop {
                    match b.get(i)? {
                        // The next one is a letter of a name.
                        b'\'' => i += 1,
                        b'[' => depth += 1,
                        b']' => depth -= 1,
                        _ => {}
                    }
                    i += 1;
                    if depth == 0 {
                        break;
                    }
                }
                word = i;
            }
            c => {
                i += 1;
                if !(c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'\\') || c >= 0x80) {
                    word = i;
                }
            }
        }
    }
    Some(v)
}

/// The formulas that named tables, as they were.
#[derive(Default)]
pub(super) struct Formulas {
    cells: HashMap<String, HashMap<(u32, u32), String>>,
    /// Those of the sheet being written.
    here: HashMap<(u32, u32), String>,
    names: HashMap<(String, Option<usize>), String>,
}
impl Formulas {
    pub fn read(q: &mut ooxml::Package) -> Formulas {
        let mut o = Formulas::default();
        if !q.exists(NOTES) {
            return o;
        }
        let Ok(n) = q.xml(NOTES) else { return o };
        for s in n.children {
            if s.is("n") {
                if let Some(k) = s.attr("name").filter(|_| named(&s.text).is_some()) {
                    o.names.insert((k.to_string(), s.num("s")), s.text);
                }
                continue;
            }
            let Some(k) = s.attr("name").map(String::from) else { continue };
            let v = s.children.into_iter().filter(|f| named(&f.text).is_some()).filter_map(|f| Some(((f.num("r")?, f.num("c")?), f.text)));
            o.cells.insert(k, v.collect());
        }
        o
    }
    pub fn sheet(&mut self, name: &str) {
        self.here = self.cells.remove(name).unwrap_or_default();
    }
    pub fn cell(&self, at: (u32, u32), o: &mut String) {
        if let Some(f) = self.here.get(&at) {
            o.push_str(" ro:structured=\"");
            xml_escape(o, f);
            o.push('"');
        }
    }
    pub fn name(&self, name: &str, sheet: Option<usize>) -> String {
        self.names.get(&(name.to_string(), sheet)).map(|f| format!(" ro:structured=\"{}\"", escaped(f))).unwrap_or_default()
    }
}

/// Whether Excel has a table style with that name, without the workbook defining it.
pub(super) fn built_in(name: &str) -> bool {
    let k = |p: &str, n: u32| name.strip_prefix("TableStyle").and_then(|s| s.strip_prefix(p)).filter(|s| !s.starts_with(['0', '+'])).and_then(|s| s.parse::<u32>().ok()).is_some_and(|k| (1..=n).contains(&k));
    k("Light", 21) || k("Medium", 28) || k("Dark", 11)
}

/// What a database range that Excel has no table nor filter for says of itself, with how many
/// columns it had: it goes as a name for its cells, in `ro:database`, and comes back from there.
pub(super) fn plain_range(b: &Node, columns: u32) -> Option<String> {
    let mut o = format!("<r columns=\"{columns}\">");
    written(b, 0, &mut o);
    o.push_str("</r>");
    (o.len() <= MAX_PLAIN).then_some(o)
}
/// The same as an element of an ODS, for the cells `r`. `name`: the one it has now, if it can be seen.
pub(super) fn plain_range_back(kept: &str, name: Option<&str>, address: &str, columns: u32) -> Option<String> {
    let mut n = Node::read(kept.as_bytes()).ok().filter(|_| kept.len() <= MAX_PLAIN)?;
    // Its filter counts the columns.
    let same = n.num::<u32>("columns") == Some(columns);
    let b = n.children.first_mut().filter(|b| b.is("database-range"))?;
    if !same {
        b.children.clear();
    }
    b.set_attr("table:target-range-address", address);
    if let Some(n) = name {
        b.set_attr("table:name", n);
    }
    let mut o = String::new();
    written(b, 0, &mut o);
    Some(o)
}
const MAX_PLAIN: usize = 1 << 16;
const PLAIN: [&str; 15] = [
    "database-range", "filter", "filter-or", "filter-and", "filter-condition", "filter-set-item", "sort", "sort-by", "subtotal-rules", "sort-groups", "subtotal-rule", "subtotal-field", "database-source-sql",
    "database-source-table", "database-source-query",
];
fn written(n: &Node, depth: usize, o: &mut String) {
    if !PLAIN.contains(&&*n.name) || depth > 32 || o.len() > MAX_PLAIN {
        return;
    }
    o.push_str(&format!("<table:{}", n.name));
    let ours = |k: &str| k.split_once(':').is_some_and(|(p, k)| matches!(p, "table" | "calcext" | "tableooo") && k.bytes().all(|c| c.is_ascii_lowercase() || c == b'-'));
    for (k, v) in n.attributes().filter(|a| ours(a.0)) {
        o.push_str(&format!(" {k}=\"{}\"", escaped(v)));
    }
    o.push('>');
    n.children.iter().for_each(|c| written(c, depth + 1, o));
    o.push_str(&format!("</table:{}>", n.name));
}

/// What a pivot table shows of its style, and how Excel calls it.
const PIVOT_LOOKS: [(&str, &str); 4] = [("row-headers", "showRowHeaders"), ("column-headers", "showColHeaders"), ("rows", "showRowStripes"), ("columns", "showColStripes")];

fn built_in_pivot(name: &str) -> bool {
    let k = |p: &str| name.strip_prefix("PivotStyle").and_then(|s| s.strip_prefix(p)).is_some_and(|s| (1..=28).any(|k| k.to_string() == s));
    k("Light") || k("Medium") || k("Dark")
}
/// Words of its own and how far in its labels go.
const PIVOT_WORDS: [(&str, &str); 3] = [("row-caption", "rowHeaderCaption"), ("column-caption", "colHeaderCaption"), ("indent", "indent")];
/// The attributes of a `pivotTableDefinition` for what `pivot_look` kept of them.
pub(super) fn pivot_words(n: &Node) -> String {
    let kept = |(k, a): &(&str, &str)| n.attr(k).filter(|v| *k != "indent" || v.parse::<u8>().is_ok()).map(|v| format!(" {a}=\"{}\"", escaped(v)));
    PIVOT_WORDS.iter().filter_map(kept).collect()
}
/// The attributes for the style of a pivot table, and for what is only of Excel.
pub(super) fn pivot_look(t: &Node, styles: &[String]) -> String {
    let mut o: String = PIVOT_WORDS.iter().filter_map(|(k, a)| t.attr(a).filter(|v| *a != "indent" || *v != "0").map(|v| format!(" ro:{k}=\"{}\"", escaped(v)))).collect();
    if t.child("extLst").and_then(|e| e.find("pivotTableDefinition")).is_some_and(|x| matches!(x.attr("hideValuesRow"), Some("1" | "true"))) {
        o.push_str(" ro:values-row=\"false\"");
    }
    o + &pivot_style_name(t, styles)
}
fn pivot_style_name(t: &Node, styles: &[String]) -> String {
    let Some(i) = t.child("pivotTableStyleInfo") else { return String::new() };
    let Some(s) = i.attr("name").filter(|s| built_in_pivot(s) || styles.iter().any(|n| n == s)) else { return String::new() };
    let on: Vec<&str> = PIVOT_LOOKS.iter().filter(|(_, k)| matches!(i.attr(k), Some("1" | "true"))).map(|x| x.0).collect();
    format!(" ro:style=\"{}\" ro:show=\"{}\"", escaped(s), on.join(" "))
}
/// The element for it. In a file of another program the cells already have the look it gives them.
pub(super) fn pivot_style(n: &Node, styles: &std::collections::HashSet<String>) -> String {
    let name = n.attr("style").filter(|s| built_in_pivot(s) || styles.contains(*s));
    let on = |k: &str| match (name, n.attr("show")) {
        (Some(_), Some(v)) => v.split(' ').any(|x| x == k),
        _ => k.ends_with("headers"),
    };
    let name = name.map(|s| format!(" name=\"{}\"", escaped(s))).unwrap_or_default();
    let shown: String = PIVOT_LOOKS.iter().map(|(k, a)| format!(" {a}=\"{}\"", on(k) as u8)).collect();
    format!("<pivotTableStyleInfo{name}{shown} showLastColumn=\"1\"/>")
}

/// What is said of a table to who does not see it.
const ALT: [(&str, &str); 2] = [("ro:alt", "altText"), ("ro:alt-summary", "altTextSummary")];
/// The attributes and the elements for the range of a `table` part.
pub(super) fn odf(t: &Node, styles: &[String]) -> (String, String) {
    let info = t.child("tableStyleInfo");
    let on: Vec<&str> = LOOKS.iter().filter(|(_, k)| info.is_some_and(|i| matches!(i.attr(k), Some("1" | "true")))).map(|x| x.0).collect();
    let mut a = format!(" ro:table=\"{}\"", on.join(" "));
    if let Some(s) = info.and_then(|i| i.attr("name")).filter(|s| built_in(s) || styles.iter().any(|n| n == s)) {
        a.push_str(&format!(" ro:style=\"{}\"", escaped(s)));
    }
    if let Some(x) = t.child("extLst").and_then(|e| e.find("table")) {
        for (k, n) in ALT {
            if let Some(v) = x.attr(n).filter(|v| !v.is_empty()) {
                a.push_str(&format!(" {k}=\"{}\"", escaped(v)));
            }
        }
    }
    if let Some(s) = t.attr("comment").filter(|s| !s.is_empty()) {
        a.push_str(&format!(" ro:comment=\"{}\"", escaped(s)));
    }
    let mut o = String::new();
    for c in t.child("tableColumns").iter().flat_map(|c| c.all_items("tableColumn")) {
        o.push_str(&format!("<ro:column ro:name=\"{}\"", escaped(c.attr("name").unwrap_or(""))));
        let formula = |k: &str| c.child(k).map(|f| f.text.trim().trim_start_matches('=')).filter(|f| !f.is_empty() && named(f).is_some());
        for (k, v) in [("total", c.attr("totalsRowFunction").filter(|f| *f != "none")), ("label", c.attr("totalsRowLabel")), ("total-formula", formula("totalsRowFormula")), ("formula", formula("calculatedColumnFormula"))] {
            if let Some(v) = v {
                o.push_str(&format!(" ro:{k}=\"{}\"", escaped(v)));
            }
        }
        o.push_str("/>");
    }
    (a, o)
}

/// What `odf` wrote of a table.
#[derive(Default)]
pub(super) struct Kept<'a> {
    pub look: Option<String>,
    /// Attributes for the root of the part.
    pub root: String,
    /// What goes in its extension.
    pub alt: String,
    pub filter: crate::slides::ppt_kept::Own,
    pub columns: Vec<&'a Node>,
}
impl<'a> Kept<'a> {
    /// `styles`: those of the workbook.
    pub fn read(b: &'a Node, styles: &std::collections::HashSet<String>) -> Kept<'a> {
        let filter = super::excel_kept::filter(b);
        let Some(t) = b.attr("ro:table") else { return Kept { filter, ..Default::default() } };
        let mut look = String::from("<tableStyleInfo");
        if let Some(s) = b.attr("ro:style").filter(|s| built_in(s) || styles.contains(*s)) {
            look.push_str(&format!(" name=\"{}\"", escaped(s)));
        }
        for (k, x) in LOOKS {
            look.push_str(&format!(" {x}=\"{}\"", t.split(' ').any(|w| w == k) as u8));
        }
        look.push_str("/>");
        let alt: String = ALT.iter().filter_map(|(k, n)| b.attr(k).map(|v| format!(" {n}=\"{}\"", escaped(v)))).collect();
        let alt = if alt.is_empty() { alt } else { format!("<ext uri=\"{{504A1905-F514-4f6f-8877-14C23A59335A}}\" xmlns:x14=\"{}\"><x14:table{alt}/></ext>", super::data_bars::X14) };
        Kept { alt, filter, look: Some(look), root: b.attr("ro:comment").map(|c| format!(" comment=\"{}\"", escaped(c))).unwrap_or_default(), columns: b.children.iter().filter(|c| c.is("column")).collect() }
    }
    /// The name of a column, if the header still says the same.
    pub fn name(&self, k: usize, header: &str) -> Option<String> {
        let n = self.columns.get(k)?.attr("ro:name")?;
        let plain = |s: &str| s.replace("_x000a_", "\n").replace("_x000d_", "\r").split_whitespace().collect::<Vec<_>>().join(" ");
        (!n.is_empty() && (header.trim().is_empty() || plain(n) == plain(header))).then(|| n.to_string())
    }
    /// Its formulas.
    pub fn formulas(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.columns.iter().flat_map(|c| [c.attr("ro:formula"), c.attr("ro:total-formula")]).flatten()
    }
    /// The rest of a `tableColumn`, after its name. Without `formulas`, what needs none.
    pub fn column(&self, k: usize, formulas: bool) -> String {
        let Some(c) = self.columns.get(k) else { return "/>".into() };
        let formula = |k: &str| c.attr(k).filter(|f| formulas && !f.is_empty() && named(f).is_some());
        let (mut o, mut inside) = (String::new(), String::new());
        if let Some(f) = formula("ro:formula") {
            inside.push_str(&format!("<calculatedColumnFormula>{}</calculatedColumnFormula>", escaped(f)));
        }
        match c.attr("ro:total").filter(|f| FUNCTIONS.contains(f)) {
            Some("custom") => {
                if let Some(f) = formula("ro:total-formula") {
                    o.push_str(" totalsRowFunction=\"custom\"");
                    inside.push_str(&format!("<totalsRowFormula>{}</totalsRowFormula>", escaped(f)));
                }
            }
            Some(f) => o.push_str(&format!(" totalsRowFunction=\"{f}\"")),
            None => {
                if let Some(t) = c.attr("ro:label") {
                    o.push_str(&format!(" totalsRowLabel=\"{}\"", escaped(t)));
                }
            }
        }
        if inside.is_empty() { o.push_str("/>") } else { o.push_str(&format!(">{inside}</tableColumn>")) }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_a_formula_names() {
        assert_eq!(named("SUM(Ventas[Precio])*Otra.1[[#This Row],[a'[b]]]+\"x[\"").unwrap(), ["Ventas", "Otra.1"]);
        assert_eq!(named("A1+'Hoja [2]'!B2").unwrap(), Vec::<&str>::new());
        for f in ["[@a]", "[1]Hoja!A1", "Ventas[a", "Ventas[a'", "\"a", "'[1]Hoja", "(Ventas)[a]"] {
            assert_eq!(named(f), None, "{f}");
        }
        assert!(built_in("TableStyleDark11") && !built_in("TableStyleDark12") && !built_in("TableStyleLight0") && !built_in("Mine"));
    }
}
