//! Changing the data in the workbook a chart carries, without losing what else is in it.
use super::data::{self, letters, Table, Value};
use super::Chart;
use crate::tree::{Child, Elem, Tree};
use crate::{Error, Package};
use std::collections::BTreeMap;

/// The workbook with `new` instead of `was`, and the sheet where it is, from A1 on. The rest of a
/// workbook there was stays; if the data was somewhere else than at A1, a new sheet gets it.
pub fn updated(old: Option<&[u8]>, g: &Chart, was: &Table, new: &Table) -> Result<(Vec<u8>, String), Error> {
    if let Some(b) = old {
        // One that cannot be read is of no use to anybody.
        if let Ok(x) = change(b, g, was, new) {
            return Ok(x);
        }
    }
    Ok((data::book(&new.rows)?, data::SHEET.into()))
}

/// The sheet a reference names.
fn sheet_of(r: &str) -> Option<String> {
    let n = r.trim().trim_start_matches('=').rsplit_once('!')?.0;
    Some(n.strip_prefix('\'').and_then(|n| n.strip_suffix('\'')).map_or_else(|| n.to_string(), |n| n.replace("''", "'")))
}
fn bare(r: &Option<String>) -> Option<String> {
    r.as_ref().map(|r| r.trim_start_matches('=').replace(['$', '\''], "").to_lowercase())
}

fn change(b: &[u8], g: &Chart, was: &Table, new: &Table) -> Result<(Vec<u8>, String), Error> {
    // Nobody sees it: a new workbook is made then.
    let bad = || Error::Corrupt(String::new());
    let mut q = Package::from_bytes(b.to_vec())?;
    let main = q.primary()?;
    let rels = q.relationships(&main);
    let mut book = Tree::read(&q.part(&main)?)?;
    let sheets: Vec<(String, String)> = {
        let l = book.root.child("sheets").ok_or_else(bad)?;
        l.elems().filter_map(|s| Some((s.attr("name")?, rels.get(&s.attr("id")?).filter(|r| r.kind == "worksheet" && !r.external)?.target.clone()))).collect()
    };
    // Is each thing where `apply` would put it?
    let named = g.series().find_map(|s| s.refs[2].as_deref().and_then(sheet_of));
    let here = named.and_then(|n| sheets.iter().find(|s| s.0.eq_ignore_ascii_case(&n)).cloned()).filter(|(n, _)| {
        let mut again = g.clone();
        data::apply(&mut again, was, n);
        let same = again.series().zip(g.series()).all(|(a, b)| bare(&a.refs[2]) == bare(&b.refs[2]) && (b.refs[1].is_none() || bare(&a.refs[1]) == bare(&b.refs[1])));
        same
    });
    if let Some((name, part)) = here {
        let mut a = Tree::read(&q.part(&part)?)?;
        write_cells(&mut a, was, new)?;
        q.set(&part, a.write());
        tables(&mut q, &part, new)?;
        return Ok((q.write()?, name));
    }
    let name = (1..).map(|i| format!("{}{i}", "Chart")).find(|n| sheets.iter().all(|s| !s.0.eq_ignore_ascii_case(n))).unwrap_or_default();
    let dir = main.rsplit_once('/').map_or(String::new(), |d| format!("{}/", d.0));
    let part = (1..).map(|i| format!("{dir}worksheets/chart{i}.xml")).find(|p| !q.exists(p)).unwrap_or_default();
    let mut a = Tree::read(b"<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData/></worksheet>")?;
    write_cells(&mut a, &Table::default(), new)?;
    let rel = crate::parts::add_part(&mut q, &main, &part, a.write(), "worksheet", "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml")?;
    let r = book.root.namespace("http://schemas.openxmlformats.org/officeDocument/2006/relationships").unwrap_or_else(|| "r".into());
    let pre = book.root.prefix().to_string();
    let mut e = book.new(&if pre.is_empty() { "sheet".to_string() } else { format!("{pre}:sheet") });
    let l = book.root.child_mut("sheets").ok_or_else(bad)?;
    let id = l.elems().filter_map(|s| s.attr("sheetId")?.parse::<u32>().ok()).max().unwrap_or(0).saturating_add(1);
    e.set_attr("name", &name);
    e.set_attr("sheetId", &id.to_string());
    e.set_attr(&format!("{r}:id"), &rel);
    l.children.push(Child::E(e));
    q.set(&main, book.write());
    Ok((q.write()?, name))
}

/// Text for a heading cell: a table needs each one to have its own, and not empty.
fn heading(t: &Table, c: usize) -> Option<String> {
    match t.rows.first()?.get(c)? {
        Value::Blank => Some(" ".repeat(c + 1)),
        Value::Number(v) => Some(v.to_string()),
        Value::Text(s) => Some(s.clone()),
    }
}

/// Only the cells that say something else are written.
fn write_cells(a: &mut Tree, was: &Table, new: &Table) -> Result<(), Error> {
    let wide = |t: &Table| t.rows.iter().map(Vec::len).max().unwrap_or(0);
    let columns = wide(was).max(wide(new));
    let mut changes: BTreeMap<u32, Vec<(u32, Value)>> = BTreeMap::new();
    for r in 0..was.rows.len().max(new.rows.len()) {
        for c in 0..columns {
            let of = |t: &Table| t.rows.get(r).and_then(|v| v.get(c)).cloned();
            let (x, y) = (of(was), of(new));
            if x != y {
                changes.entry(r as u32 + 1).or_default().push((c as u32, y.unwrap_or_default()));
            }
        }
    }
    a.root.remove("dimension");
    let pre = a.root.prefix().to_string();
    let tag = |n: &str| if pre.is_empty() { n.to_string() } else { format!("{pre}:{n}") };
    let mut first = a.next_id();
    let mut fresh = |name: &str| {
        first += 1;
        Elem::new(first, &tag(name))
    };
    let Some(d) = a.root.child_mut("sheetData") else { return Err(Error::Corrupt(String::new())) };
    // Rows and cells may not say where they are: one after the last.
    let mut rows: BTreeMap<u32, Elem> = BTreeMap::new();
    let mut last = 0u32;
    for h in std::mem::take(&mut d.children) {
        if let Child::E(e) = h {
            last = e.attr("r").and_then(|r| r.parse().ok()).unwrap_or(last.saturating_add(1));
            rows.insert(last, e);
        }
    }
    for (r, cells) in changes {
        let row = rows.entry(r).or_insert_with(|| fresh("row"));
        row.set_attr("r", &r.to_string());
        row.remove_attr("spans");
        let mut had: BTreeMap<u32, Elem> = BTreeMap::new();
        let mut last = 0u32;
        for h in std::mem::take(&mut row.children) {
            if let Child::E(e) = h {
                let n = e.attr("r").map(|r| r.bytes().take_while(u8::is_ascii_alphabetic).take(4).fold(0u32, |n, b| n * 26 + (b.to_ascii_uppercase() - b'A') as u32 + 1));
                last = n.unwrap_or(last.saturating_add(1));
                had.insert(last, e);
            }
        }
        for (c, v) in cells {
            let v = if r == 1 && matches!(v, Value::Blank) && (c as usize) < wide(new) { Value::Text(" ".repeat(c as usize + 1)) } else { v };
            let e = had.entry(c + 1).or_insert_with(|| fresh("c"));
            e.set_attr("r", &format!("{}{r}", letters(c as usize)));
            e.remove_attr("t");
            e.children.clear();
            match v {
                Value::Blank => {}
                Value::Number(n) => {
                    let mut x = fresh("v");
                    x.set_text(&n.to_string());
                    e.children.push(Child::E(x));
                }
                Value::Text(s) => {
                    e.set_attr("t", "inlineStr");
                    let (mut i, mut t) = (fresh("is"), fresh("t"));
                    t.set_attr("xml:space", "preserve");
                    t.set_text(&s);
                    i.children.push(Child::E(t));
                    e.children.push(Child::E(i));
                }
            }
        }
        row.children = had.into_values().map(Child::E).collect();
    }
    d.children = rows.into_values().map(Child::E).collect();
    Ok(())
}

/// The table over the data covers it all, with the names of the columns: Excel asks to repair the
/// workbook if they do not match.
fn tables(q: &mut Package, sheet: &str, new: &Table) -> Result<(), Error> {
    let wide = new.rows.iter().map(Vec::len).max().unwrap_or(0);
    let parts: Vec<String> = q.relationships(sheet).into_values().filter(|r| r.kind == "table" && !r.external).map(|r| r.target).collect();
    for p in parts {
        let mut a = Tree::read(&q.part(&p)?)?;
        if !a.root.attr("ref").is_some_and(|r| r.to_uppercase().starts_with("A1:")) || wide == 0 {
            continue;
        }
        let range = format!("A1:{}{}", letters(wide - 1), new.rows.len().max(2));
        a.root.set_attr("ref", &range);
        if let Some(f) = a.root.child_mut("autoFilter") {
            f.set_attr("ref", &range);
        }
        let pre = a.root.prefix().to_string();
        let mut spare: Vec<Elem> = (0..wide).map(|_| a.new(&if pre.is_empty() { "tableColumn".to_string() } else { format!("{pre}:tableColumn") })).collect();
        let Some(l) = a.root.child_mut("tableColumns") else { continue };
        l.set_attr("count", &wide.to_string());
        let mut next = l.elems().filter_map(|e| e.attr("id")?.parse::<u32>().ok()).max().unwrap_or(0);
        l.children.retain(|h| matches!(h, Child::E(_)));
        l.children.truncate(wide);
        while l.children.len() < wide {
            let Some(mut e) = spare.pop() else { break };
            next = next.saturating_add(1);
            e.set_attr("id", &next.to_string());
            l.children.push(Child::E(e));
        }
        for (c, e) in l.elems_mut().enumerate() {
            let blank = matches!(new.rows.first().and_then(|r| r.get(c)), None | Some(Value::Blank));
            if let Some(n) = heading(new, c).filter(|_| !blank || e.attr("name").is_none()) {
                e.set_attr("name", &n);
            }
        }
        q.set(&p, a.write());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::preset;

    fn start() -> (Chart, Table, Vec<u8>) {
        let g = preset::sample(preset::COLUMNS, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
        let t = data::table(&g);
        let b = data::book(&t.rows).unwrap();
        (g, t, b)
    }
    fn cells(b: &[u8], part: &str) -> String {
        let x = String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(part).unwrap()).unwrap();
        x[x.find("<sheetData>").unwrap()..].to_string()
    }

    #[test]
    fn only_what_changes() {
        let (g, t, b) = start();
        // Something of the user's, further down, and a format.
        let mut q = Package::from_bytes(b).unwrap();
        let x = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        let x = x.replace("<c r=\"B2\">", "<c r=\"B2\" s=\"0\">").replace("</sheetData>", "<row r=\"30\"><c r=\"A30\"><f>1+1</f><v>2</v></c></row></sheetData>");
        q.set("xl/worksheets/sheet1.xml", x.into_bytes());
        let b = q.write().unwrap();
        let mut n = t.clone();
        n.rows[1][1] = Value::Number(77.5);
        n.rows.push(vec![Value::Text("e & f".into()), Value::Number(1.)]);
        let (o, sheet) = updated(Some(&b), &g, &t, &n).unwrap();
        assert_eq!(sheet, "Sheet1");
        let x = cells(&o, "xl/worksheets/sheet1.xml");
        assert!(x.contains("<c r=\"B2\" s=\"0\"><v>77.5</v></c>") && x.contains("<f>1+1</f>") && x.contains("e &amp; f"), "{x}");
        assert!(x.find("r=\"A6\"").unwrap() < x.find("A30").unwrap());
        // Fewer: the ones left over are empty.
        let mut n = t.clone();
        n.rows.truncate(3);
        let x = cells(&updated(Some(&b), &g, &t, &n).unwrap().0, "xl/worksheets/sheet1.xml");
        assert!(x.contains("<c r=\"B5\"/>") && x.contains("<f>1+1</f>"), "{x}");
    }
    #[test]
    fn data_elsewhere_is_not_touched() {
        let (mut g, t, b) = start();
        for s in g.series_mut() {
            s.refs = s.refs.clone().map(|r| r.map(|r| r.replace("$2", "$12").replace("$5", "$15")));
        }
        let (o, sheet) = updated(Some(&b), &g, &t, &t).unwrap();
        assert_eq!(sheet, "Chart1");
        assert_eq!(cells(&o, "xl/worksheets/sheet1.xml"), cells(&b, "xl/worksheets/sheet1.xml"));
        assert!(cells(&o, "xl/worksheets/chart1.xml").contains("A5"));
        // And one that is not a workbook is replaced.
        assert_eq!(updated(Some(b"xx"), &g, &t, &t).unwrap().1, "Sheet1");
    }
    #[test]
    fn the_table_follows() {
        let (g, t, b) = start();
        let mut q = Package::from_bytes(b).unwrap();
        let x = "<table xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" id=\"1\" name=\"T\" displayName=\"T\" ref=\"A1:D5\"><tableColumns count=\"4\"><tableColumn id=\"1\" name=\" \"/><tableColumn id=\"2\" name=\"A\"/><tableColumn id=\"3\" name=\"B\"/><tableColumn id=\"4\" name=\"C\"/></tableColumns></table>";
        crate::parts::add_part(&mut q, "xl/worksheets/sheet1.xml", "xl/tables/table1.xml", x.into(), "table", "x").unwrap();
        let b = q.write().unwrap();
        let mut n = t.clone();
        n.rows.iter_mut().for_each(|r| r.push(Value::Number(1.)));
        n.rows[0][4] = Value::Text("Z<".into());
        n.rows.push(vec![]);
        let o = updated(Some(&b), &g, &t, &n).unwrap().0;
        let x = String::from_utf8(Package::from_bytes(o).unwrap().part("xl/tables/table1.xml").unwrap()).unwrap();
        assert!(x.contains("ref=\"A1:E6\"") && x.contains("count=\"5\"") && x.contains("id=\"5\" name=\"Z&lt;\"") && x.contains("name=\" \""), "{x}");
    }
    #[test]
    fn letters_and_names() {
        assert_eq!(sheet_of("'It''s'!$A$1").as_deref(), Some("It's"));
    }
}
