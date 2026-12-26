//! Which items each row and column of a saved PivotTable is of, as its definition says. In a
//! compact table the cells do not tell: all the row fields share a column, without their names.
use crate::eval::Value;
use crate::Range;
use ooxml::{
    xml::{Ev, Node, Reader},
    Error, Package,
};
use std::io::Read;

/// More than this is not read: opening the workbook cannot wait for it.
const MAX_CACHE: u64 = 2 << 20;
/// In place of the items of a field that is not seen, before the value.
pub(crate) const SKIPPED: u32 = 1_048_832;
const MAX_LINES: usize = 100_000;

/// A row or a column of the data.
#[derive(Clone, Debug)]
pub(crate) struct Line {
    /// Items from the outermost field; fewer than fields in a subtotal.
    pub items: Vec<u32>,
    /// Which of the values it has.
    pub value: u32,
    /// It is only over the lines of the values.
    pub head: bool,
}
#[derive(Clone, Debug, Default)]
pub(crate) struct Axis {
    /// Names of each field, that of the source and its own, and its items.
    pub fields: Vec<(Vec<String>, Vec<Value>)>,
    pub lines: Vec<Line>,
    /// It says which value each line has.
    pub values: bool,
}
#[derive(Clone, Debug)]
pub(crate) struct Layout {
    pub range: Range,
    /// First row and column of the data.
    pub data: (u32, u32),
    pub rows: Axis,
    pub cols: Axis,
    /// Names of the values: the shown one and that of its field.
    pub values: Vec<(String, String)>,
}

fn item(n: &Node) -> Value {
    match &*n.name {
        "n" => n.num::<f64>("v").map_or(Value::Empty, Value::Num),
        "s" | "d" => Value::Txt(n.attr("v").unwrap_or("").into()),
        "b" => Value::Log(matches!(n.attr("v"), Some("1" | "true"))),
        _ => Value::Empty,
    }
}

/// Only for the tables that are not in plain tabular form, which are understood by their cells. `fields_out`, if given,
/// gets the names of the fields of its cache, whatever the table.
pub(crate) fn read(p: &mut Package, part: &str, t: &Node, range: Range, mut fields_out: Option<&mut Vec<String>>) -> Option<Layout> {
    let no = |n: &Node, a: &str| matches!(n.attr(a), Some("0" | "false"));
    let fields: Vec<&Node> = t.child("pivotFields").map(|x| x.all_items("pivotField").collect()).unwrap_or_default();
    let plain = |f: &Node| no(f, "outline") && f.child("extLst").is_none() && !matches!(f.attr("insertBlankRow"), Some("1" | "true"));
    let rows_of_values = t.child("rowFields").is_some_and(|x| x.all_items("field").any(|f| f.attr("x") == Some("-2")));
    let compact = rows_of_values || !(no(t, "compact") && no(t, "compactData")) || t.child("rowFields").iter().flat_map(|x| x.all_items("field")).filter_map(|f| fields.get(f.num::<usize>("x")?)).any(|f| !plain(f));
    if !compact && fields_out.is_none() {
        return None;
    }
    let target = p.relationships(part).values().find(|r| r.kind == "pivotCacheDefinition")?.target.clone();
    // A cut one is not complete XML.
    let cache = p
        .with_part(&target, |r| {
            let mut l = Reader::new(r.take(MAX_CACHE))?;
            loop {
                match l.next()? {
                    Ev::Open => return l.node(),
                    Ev::End => return Err(Error::Large),
                    _ => {}
                }
            }
        })
        .ok()?;
    let fields: Vec<&Node> = cache.child("cacheFields")?.all_items("cacheField").collect();
    let names: Vec<String> = fields.iter().map(|f| f.attr("name").unwrap_or("").to_string()).collect();
    if let Some(f) = fields_out.as_deref_mut() {
        f.clone_from(&names);
    }
    if !compact {
        return None;
    }
    let table: Vec<&Node> = t.child("pivotFields")?.all_items("pivotField").collect();
    let axis = |which: &str, lines: &str| -> Option<Axis> {
        let mut a = Axis::default();
        // Position of the values among the fields (`x="-2"`).
        let mut position = None;
        for (i, x) in t.child(which).iter().flat_map(|x| x.all_items("field")).filter_map(|f| f.num::<i64>("x")).enumerate().take(64) {
            if x < 0 {
                position = Some(i);
                continue;
            }
            let x = x as usize;
            let c = fields.get(x)?;
            let group = c.child("fieldGroup").and_then(|g| g.child("groupItems"));
            let all: Vec<&Node> = group.or_else(|| c.child("sharedItems")).map(|s| s.children.iter().collect()).unwrap_or_default();
            // One with a name of its own is asked for by that name.
            let of = |i: &Node| match i.attr("n") {
                Some(n) => Value::Txt(n.into()),
                None => i.num::<usize>("x").and_then(|k| all.get(k)).map_or(Value::Empty, |n| item(n)),
            };
            let items = table.get(x)?.child("items").map(|l| l.all_items("item").map(of).collect()).unwrap_or_default();
            a.fields.push((std::iter::once(names.get(x)?.as_str()).chain(table.get(x)?.attr("name")).map(str::to_lowercase).collect(), items));
        }
        a.values = position.is_some();
        let mut path: Vec<u32> = vec![];
        for l in t.child(lines)?.all_items("i") {
            if a.lines.len() >= MAX_LINES {
                return None;
            }
            path.truncate(l.num::<usize>("r").unwrap_or(0));
            path.extend(l.all_items("x").take(65).map(|x| x.num::<u32>("v").unwrap_or(0)));
            let total = l.attr("t") == Some("grand");
            let items = if total { vec![] } else { path.iter().enumerate().filter(|(k, x)| Some(*k) != position && **x != SKIPPED).map(|x| *x.1).collect() };
            let head = !total && l.attr("t").is_none_or(|t| t == "data") && position.is_some_and(|p| path.len() <= p);
            a.lines.push(Line { items, head, value: l.num("i").unwrap_or(0) });
        }
        Some(a)
    };
    let place = t.child("location")?;
    let first = |a: &str| place.num::<u32>(a).unwrap_or(1);
    let (rows, cols) = (axis("rowFields", "rowItems")?, axis("colFields", "colItems")?);
    let values = t.child("dataFields")?.all_items("dataField").map(|d| {
        let field = d.num::<usize>("fld").and_then(|f| names.get(f).cloned()).unwrap_or_default();
        (d.attr("name").unwrap_or(&field).to_string(), field)
    });
    let l = Layout { range, data: (range.f0.checked_add(first("firstDataRow"))?, range.c0.checked_add(first("firstDataCol"))?), rows, cols, values: values.collect() };
    // What does not fit in its place is not trusted.
    let fits = l.data.0 as u64 + l.rows.lines.len() as u64 == range.f1 as u64 + 1 && l.data.1 as u64 + l.cols.lines.len() as u64 == range.c1 as u64 + 1;
    fits.then_some(l)
}

impl Layout {
    /// Rows and columns of a value and these pairs of field and item; `None` if they name a
    /// field that is not there.
    pub(crate) fn find(&self, value: &str, pairs: &[(String, Value)], same: &dyn Fn(&Value, &Value) -> bool) -> Option<(Vec<u32>, Vec<u32>)> {
        let w = value.trim().to_lowercase();
        let value = self.values.iter().position(|v| v.0.trim().to_lowercase() == w).or_else(|| self.values.iter().position(|v| v.1.trim().to_lowercase() == w))? as u32;
        if !pairs.iter().all(|p| self.rows.fields.iter().chain(&self.cols.fields).any(|f| f.0.contains(&p.0))) {
            return None;
        }
        let lines = |a: &Axis, first: u32| -> Vec<u32> {
            let wanted = pairs.iter().filter(|p| a.fields.iter().any(|f| f.0.contains(&p.0))).count();
            let fits = |l: &Line| {
                !l.head && (!a.values || l.value == value)
                    && l.items.len() == wanted
                    && l.items.iter().zip(&a.fields).all(|(i, f)| pairs.iter().any(|p| f.0.contains(&p.0) && f.1.get(*i as usize).is_some_and(|v| same(v, &p.1))))
            };
            a.lines.iter().enumerate().filter(|x| fits(x.1)).map(|x| first + x.0 as u32).collect()
        };
        Some((lines(&self.rows, self.data.0), lines(&self.cols, self.data.1)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{edit::Editor, eval::Ctx, Workbook};
    use Value::*;

    /// Region and product in one column, year in columns, and two values.
    fn book() -> Package {
        let m = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let grid: &[(&str, &[&str])] = &[
            ("A3", &["", "Column Labels"]),
            ("B4", &["2024", "", "2025", "", "Total Sales", "Total Units"]),
            ("A5", &["Row Labels", "Sales", "Units", "Sales", "Units"]),
            ("A6", &["North", "10", "1", "20", "2", "30", "3"]),
            ("A7", &["Pears", "4", "1", "8", "1", "12", "2"]),
            ("A8", &["Grapes", "6", "", "12", "1", "18", "1"]),
            ("A9", &["South", "5", "3", "7", "4", "12", "7"]),
            ("A10", &["Pears", "5", "3", "7", "4", "12", "7"]),
            ("A11", &["Grand Total", "15", "4", "27", "6", "42", "10"]),
        ];
        let mut rows = String::new();
        for (at, v) in grid {
            let (f, c) = crate::cell_ref(at).unwrap();
            rows.push_str(&format!("<row r=\"{}\">", f + 1));
            for (i, t) in v.iter().enumerate().filter(|x| !x.1.is_empty()) {
                let a = format!("{}{}", (b'A' + c as u8 + i as u8) as char, f + 1);
                rows.push_str(&if t.parse::<f64>().is_ok() { format!("<c r=\"{a}\"><v>{t}</v></c>") } else { format!("<c r=\"{a}\" t=\"str\"><v>{t}</v></c>") });
            }
            rows.push_str("</row>");
        }
        let mut p = crate::blank::template("S");
        p.set("xl/worksheets/sheet1.xml", format!("<worksheet xmlns=\"{m}\"><sheetData>{rows}</sheetData></worksheet>").into_bytes());
        let rel = |k: &str, t: &str| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{r}/{k}\" Target=\"{t}\"/></Relationships>").into_bytes();
        p.set("xl/worksheets/_rels/sheet1.xml.rels", rel("pivotTable", "../pivotTables/pivotTable1.xml"));
        p.set("xl/pivotTables/_rels/pivotTable1.xml.rels", rel("pivotCacheDefinition", "../pivotCache/pivotCacheDefinition1.xml"));
        let field = |n: &str, i: &str| format!("<cacheField name=\"{n}\"><sharedItems>{i}</sharedItems></cacheField>");
        p.set("xl/pivotCache/pivotCacheDefinition1.xml", format!("<pivotCacheDefinition xmlns=\"{m}\"><cacheFields>{}{}{}{}{}</cacheFields></pivotCacheDefinition>",
            field("Region", "<s v=\"South\"/><s v=\"North\"/>"), field("Product", "<s v=\"Pears\"/><s v=\"Grapes\"/>"), field("Year", "<n v=\"2024\"/><n v=\"2025\"/>"), field("Amount", ""), field("Units", "")).into_bytes());
        let items = |v: &[u32]| format!("<items>{}<item t=\"default\"/></items>", v.iter().map(|x| format!("<item x=\"{x}\"/>")).collect::<String>());
        p.set("xl/pivotTables/pivotTable1.xml", format!("<pivotTableDefinition xmlns=\"{m}\" name=\"T\" cacheId=\"1\"><location ref=\"A3:G11\" firstHeaderRow=\"1\" firstDataRow=\"3\" firstDataCol=\"1\"/>\
<pivotFields><pivotField axis=\"axisRow\">{}</pivotField><pivotField axis=\"axisRow\">{}</pivotField><pivotField axis=\"axisCol\">{}</pivotField><pivotField dataField=\"1\"/><pivotField dataField=\"1\"/></pivotFields>\
<rowFields><field x=\"0\"/><field x=\"1\"/></rowFields><rowItems><i><x/></i><i r=\"1\"><x/></i><i r=\"1\"><x v=\"1\"/></i><i><x v=\"1\"/></i><i r=\"1\"><x/></i><i t=\"grand\"><x/></i></rowItems>\
<colFields><field x=\"2\"/><field x=\"-2\"/></colFields><colItems><i><x/><x/></i><i r=\"1\" i=\"1\"><x v=\"1\"/></i><i><x v=\"1\"/><x/></i><i r=\"1\" i=\"1\"><x v=\"1\"/></i><i t=\"grand\"><x/></i><i t=\"grand\" i=\"1\"><x/></i></colItems>\
<dataFields><dataField name=\"Sales\" fld=\"3\"/><dataField name=\"Units \" fld=\"4\"/></dataFields></pivotTableDefinition>", items(&[1, 0]), items(&[0, 1]), items(&[0, 1])).into_bytes());
        p
    }
    #[test]
    fn compact_tables() {
        let mut p = book();
        let l = Workbook::from_package(&mut p, &mut |_| {}).unwrap();
        assert_eq!(l.sheets[0].pivot_layouts.len(), 1);
        let q = |f: &str| Ctx::new(&l, &l.sheets[0], (0, 20), (0, 20)).compute(&crate::parse::compile(&format!("GETPIVOTDATA({f})")).unwrap()).unwrap();
        assert_eq!(q("\"Sales\",$A$3"), Num(42.));
        assert_eq!(q("\"Amount\",A3,\"Region\",\"North\""), Num(30.));
        assert_eq!(q("\"units\",A3,\"Region\",\"South\",\"Year\",2025"), Num(4.));
        assert_eq!(q("\"Sales\",A3,\"Year\",2024,\"Product\",\"Grapes\",\"Region\",\"north\""), Num(6.));
        assert_eq!(q("\"Sales\",A3,\"Year\",2024"), Num(15.));
        for bad in ["\"Sales\",A3,\"Product\",\"Pears\"", "\"Sales\",A3,\"Region\",\"East\"", "\"Sales\",A3,\"Colour\",\"Red\"", "\"Units\",A3,\"Region\",\"North\",\"Product\",\"Grapes\",\"Year\",2024"] {
            assert_eq!(q(bad), Error(crate::eval::REF), "{bad}");
        }
        assert!(Editor::from_package(p).is_ok());
    }
    #[test]
    fn broken_definitions_are_left_alone() {
        for (a, b) in [("firstDataRow=\"3\"", "firstDataRow=\"4294967295\""), ("<x v=\"1\"/>", "<x v=\"4000000000\"/>"), ("r=\"1\"", "r=\"99999999\""), ("x=\"2\"", "x=\"77\"")] {
            let mut p = book();
            let part = "xl/pivotTables/pivotTable1.xml";
            let t = String::from_utf8(p.part(part).unwrap()).unwrap();
            p.set(part, t.replace(a, b).into_bytes());
            let l = Workbook::from_package(&mut p, &mut |_| {}).unwrap();
            let _ = Ctx::new(&l, &l.sheets[0], (0, 20), (0, 20)).compute(&crate::parse::compile("GETPIVOTDATA(\"Sales\",A3,\"Region\",\"North\")").unwrap());
        }
    }
}
