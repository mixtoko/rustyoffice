//! Scenarios: in ODS each one is a table after its sheet, in XLSX a list in the sheet.
use ooxml::light_sort::LightSort as _;
use super::col_letters;
use super::write_ods::range;
use super::formulas::{addresses, read_ref_odf};
use super::write_ods::{odf_text, sheet_address};
use ooxml::tree::escape;
use ooxml::xml::Node;
use std::fmt::Write;

/// What a scenario of LibreOffice has and those of Excel do not.
const KEPT: [&str; 6] = ["is-active", "border-color", "display-border", "copy-back", "copy-styles", "copy-formulas"];
fn may_be(k: &str, v: &str) -> bool {
    if k == "border-color" { v.len() == 7 && v.starts_with('#') && v[1..].bytes().all(|b| b.is_ascii_hexdigit()) } else { matches!(v, "true" | "false") }
}
/// The attributes of `ro:odf`, as `is-active=true;border-color=#ff0000`.
fn kept_attrs(s: &str) -> String {
    let said = |k: &str| s.split(';').take(20).filter_map(|x| x.split_once('=')).find(|x| x.0 == k && may_be(k, x.1)).map(|x| x.1);
    KEPT.iter().filter_map(|k| Some(format!(" table:{k}=\"{}\"", said(k).or((*k == "is-active").then_some("false"))?))).collect()
}

/// The tables of the scenarios of a sheet, with the style of a hidden one: LibreOffice would print them. `taken` has the names of all tables.
pub(super) fn odf(n: &Node, sheet: &str, taken: &mut crate::names::Names) -> String {
    let mut o = String::new();
    let on = |v: Option<&str>| matches!(v, Some("1" | "true"));
    for s in n.all_items("scenario").take(250) {
        let mut cells: Vec<(u32, u32, &str)> = s.all_items("inputCells").take(1000).filter_map(|c| range(c.attr("r")?).map(|r| (r.0, r.1, c.attr("val").unwrap_or("")))).collect();
        if cells.is_empty() {
            continue;
        }
        cells.light_sort_by_key(|c| (c.0, c.1));
        cells.dedup_by_key(|c| (c.0, c.1));
        let base: String = s.attr("name").unwrap_or("").chars().filter(|c| !"[]*?:/\\".contains(*c)).collect();
        let base = if base.trim().is_empty() { ooxml::word("Escenario").to_string() } else { base };
        let name = taken.free(base.clone(), |k| format!("{base}_{k}"));
        // Each run of cells of a column is a range.
        let mut ranges: Vec<(u32, u32, u32)> = vec![];
        let mut by_column = cells.clone();
        by_column.light_sort_by_key(|c| (c.1, c.0));
        for (f, c, _) in by_column {
            match ranges.last_mut() {
                Some(r) if r.0 == c && r.2 + 1 == f => r.2 = f,
                _ => ranges.push((c, f, f)),
            }
        }
        let list: Vec<String> = ranges.iter().map(|(c, a, b)| {
            let c = col_letters(*c);
            format!("{0}.${c}${1}:{0}.${c}${2}", sheet_address(sheet), a + 1, b + 1)
        }).collect();
        let _ = write!(
            o,
            "<table:table table:name=\"{}\" table:style-name=\"ta_scenario\"><table:scenario table:scenario-ranges=\"{}\"{} table:protected=\"{}\" table:comment=\"{}\"{}/><table:table-column table:number-columns-repeated=\"{}\"/>",
            escape(&name),
            escape(&list.join(" ")),
            kept_attrs(s.plain_attr("ro:odf").unwrap_or_default()),
            on(s.attr("locked")),
            escape(s.attr("comment").unwrap_or("")),
            if on(s.attr("hidden")) { " ro:hidden=\"true\"" } else { "" },
            cells.iter().map(|c| c.1 + 1).max().unwrap_or(1)
        );
        let mut next = 0;
        let mut k = 0;
        while k < cells.len() {
            let f = cells[k].0;
            if f > next {
                let _ = write!(o, "<table:table-row table:number-rows-repeated=\"{}\"><table:table-cell/></table:table-row>", f - next);
            }
            o.push_str("<table:table-row>");
            let mut col = 0;
            while k < cells.len() && cells[k].0 == f {
                let (_, c, v) = cells[k];
                if c > col {
                    let _ = write!(o, "<table:table-cell table:number-columns-repeated=\"{}\"/>", c - col);
                }
                match v.parse::<f64>() {
                    Ok(x) if x.is_finite() => {
                        let _ = write!(o, "<table:table-cell office:value-type=\"float\" office:value=\"{x}\"/>");
                    }
                    _ if v.is_empty() => o.push_str("<table:table-cell/>"),
                    _ => {
                        o.push_str("<table:table-cell office:value-type=\"string\"><text:p>");
                        odf_text(&mut o, v);
                        o.push_str("</text:p></table:table-cell>");
                    }
                }
                col = c + 1;
                k += 1;
            }
            o.push_str("</table:table-row>");
            next = f + 1;
        }
        o.push_str("</table:table>");
    }
    o
}

/// A table that is a scenario of the sheet before it.
#[derive(Default)]
pub(super) struct Scenario {
    ranges: Vec<(u32, u32, u32, u32)>,
    comment: String,
    locked: bool,
    hidden: bool,
    /// What Excel has no place for.
    kept: String,
    cells: Vec<(u32, u32, String)>,
}
impl Scenario {
    pub fn read(attr: &dyn Fn(&str) -> Option<String>) -> Scenario {
        let ranges = attr("table:scenario-ranges").unwrap_or_default();
        let ranges = addresses(&ranges).into_iter().take(1000).filter_map(|a| {
            let r = read_ref_odf(a).ok()?;
            let b = r.b.unwrap_or(r.a);
            Some((r.a.row?.0, r.a.col?.0, b.row?.0, b.col?.0))
        });
        let kept = KEPT.iter().filter_map(|k| Some((k, attr(&format!("table:{k}"))?))).filter(|(k, v)| may_be(k, v)).map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(";");
        Scenario { kept, ranges: ranges.collect(), comment: attr("table:comment").unwrap_or_default(), locked: attr("table:protected").as_deref() == Some("true"), hidden: attr("ro:hidden").as_deref() == Some("true"), cells: vec![] }
    }
    pub fn value(&mut self, f: u32, c: u32, v: &str) {
        if self.cells.len() < 1000 && self.ranges.iter().any(|r| (r.0..=r.2).contains(&f) && (r.1..=r.3).contains(&c)) {
            self.cells.push((f, c, v.into()));
        }
    }
    /// As the `scenario` of XLSX.
    pub fn xlsx(&self, name: &str) -> String {
        // The ones that are not written are empty.
        let cells: Vec<(u32, u32, &str)> = self
            .ranges
            .iter()
            .flat_map(|r| (r.0..=r.2).flat_map(move |f| (r.1..=r.3).map(move |c| (f, c))))
            .take(1000)
            .map(|(f, c)| (f, c, self.cells.iter().find(|x| (x.0, x.1) == (f, c)).map_or("", |x| x.2.as_str())))
            .collect();
        if cells.is_empty() {
            return String::new();
        }
        let mut o = format!("<scenario name=\"{}\"{}{} count=\"{}\"", escape(name), if self.locked { " locked=\"1\"" } else { "" }, if self.hidden { " hidden=\"1\"" } else { "" }, cells.len());
        if !self.comment.is_empty() {
            let _ = write!(o, " comment=\"{}\"", escape(&self.comment));
        }
        if !self.kept.is_empty() {
            let _ = write!(o, " ro:odf=\"{}\"", escape(&self.kept));
        }
        o.push('>');
        for (f, c, v) in cells {
            let _ = write!(o, "<inputCells r=\"{}{}\" val=\"{}\"/>", col_letters(c), f + 1, escape(v));
        }
        o + "</scenario>"
    }
}
