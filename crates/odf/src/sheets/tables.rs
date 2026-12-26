//! Excel tables and the named database ranges of OpenDocument: the `table` part made from one.
use std::cell::OnceCell;
use std::collections::HashMap;

/// What Excel takes as the name of a table.
pub(super) fn valid_name(n: &str) -> bool {
    well_written(n) && !super::formulas::is_a_cell(n)
}
/// The same, even if it is also a cell: only files made by other programs have one like that.
pub(super) fn well_written(n: &str) -> bool {
    let mut c = n.chars();
    c.next().is_some_and(|x| x.is_alphabetic() || x == '_' || x == '\\') && n.len() <= 255 && c.all(|x| x.is_alphanumeric() || x == '_' || x == '.')
}

fn cell(f: u32, c: u32) -> String {
    let mut s = String::new();
    let mut n = c + 1;
    while n > 0 {
        s.insert(0, (b'A' + ((n - 1) % 26) as u8) as char);
        n = (n - 1) / 26;
    }
    format!("{s}{}", f + 1)
}
fn escaped(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The `table` part after its root's `id`: name, range, columns, filter and options.
/// `filter` is `None` without filter buttons, and else its columns and the extension with the rest; `names`, the header cells; `kept`, what this program
/// wrote of it, whose formulas count only if `formulas`.
#[allow(clippy::too_many_arguments)]
pub(super) fn part(name: &str, (f0, c0, f1, c1): (u32, u32, u32, u32), header: bool, footer: bool, filter: Option<(&str, &str)>, names: &[String], kept: &super::tables_kept::Kept, formulas: bool) -> String {
    let n = escaped(name);
    let mut o = format!(" name=\"{n}\" displayName=\"{n}\" ref=\"{}:{}\"{}", cell(f0, c0), cell(f1, c1), kept.root);
    if !header {
        o.push_str(" headerRowCount=\"0\"");
    }
    if footer {
        o.push_str(" totalsRowCount=\"1\"");
    }
    o.push('>');
    if let Some((x, _)) = filter {
        let end = if footer && f1 > f0 { f1 - 1 } else { f1 };
        o.push_str(&format!("<autoFilter ref=\"{}:{}\"", cell(f0, c0), cell(end, c1)));
        if x.is_empty() { o.push_str("/>") } else { o.push_str(&format!(">{x}</autoFilter>")) }
    }
    o.push_str(super::excel_kept::sort_of(&kept.filter));
    // Unique names, as Excel wants them.
    let mut taken = crate::names::Names::default();
    o.push_str(&format!("<tableColumns count=\"{}\">", c1 - c0 + 1));
    for k in 0..=(c1 - c0) {
        let own = names.get(k as usize).map_or("", |s| s.as_str());
        let base = kept.name(k as usize, own).or_else(|| Some(own.trim().replace(['\n', '\r'], " ")).filter(|s| !s.is_empty())).unwrap_or_else(|| format!("Column{}", k + 1));
        let x = taken.free(base.clone(), |i| format!("{base}{i}"));
        o.push_str(&format!("<tableColumn id=\"{}\" name=\"{}\"{}", k + 1, escaped(&x), kept.column(k as usize, formulas)));
    }
    o.push_str("</tableColumns>");
    o.push_str(kept.look.as_deref().unwrap_or("<tableStyleInfo showFirstColumn=\"0\" showLastColumn=\"0\" showRowStripes=\"1\" showColumnStripes=\"0\"/>"));
    let any = filter.map_or("", |x| x.1);
    if !any.is_empty() || !kept.alt.is_empty() {
        o.push_str(&format!("<extLst>{any}{}</extLst>", kept.alt));
    }
    o.push_str("</table>");
    o
}

/// The shared strings by their number; looked up the other way round only if some table needs it.
pub(super) fn by_number<S>(strings: &HashMap<String, u32, S>) -> impl Fn(u32) -> Option<String> + '_ {
    let list = OnceCell::new();
    move |i| {
        let v: &Vec<&str> = list.get_or_init(|| {
            let mut v = vec![""; strings.len()];
            for (s, k) in strings {
                if let Some(x) = v.get_mut(*k as usize) {
                    *x = s;
                }
            }
            v
        });
        v.get(i as usize).filter(|s| !s.starts_with('\0')).map(|s| s.to_string())
    }
}

/// Where each row of a `sheetData` already written starts, to look for many of them.
pub(super) fn row_starts(data: &str) -> HashMap<u32, usize> {
    data.match_indices("<row r=\"").filter_map(|(i, k)| Some((data[i + k.len()..].split('"').next()?.parse::<u32>().ok()?.checked_sub(1)?, i))).collect()
}
/// Where row `f` starts.
pub(super) fn row_start(data: &str, f: u32) -> Option<usize> {
    data.find(&format!("<row r=\"{}\"", f + 1))
}

/// Text of the cells from `c0` to `c1` of the row that starts at `at` in a `sheetData` already
/// written; `shared` gives the text of a shared string.
pub(super) fn row_texts(data: &str, at: Option<usize>, c0: u32, c1: u32, shared: &dyn Fn(u32) -> Option<String>) -> Vec<String> {
    let mut v = vec![String::new(); (c1 - c0 + 1) as usize];
    let Some(a) = at else { return v };
    let row = &data[a..];
    let row = &row[..row.find("</row>").unwrap_or(row.len())];
    let mut next = 0u32;
    for c in row.split("<c").skip(1).filter(|c| c.starts_with([' ', '>', '/'])) {
        // Without a reference it comes after the one before.
        let col = c.strip_prefix(" r=\"").map_or(next, |c| c.bytes().take_while(u8::is_ascii_uppercase).take(3).fold(0u32, |n, b| n * 26 + (b - b'A' + 1) as u32).wrapping_sub(1));
        next = col.wrapping_add(1);
        if col < c0 || col > c1 {
            continue;
        }
        let tag = &c[..c.find('>').unwrap_or(c.len())];
        let Some(x) = c.find("<v>").and_then(|i| Some(&c[i + 3..i + 3 + c[i + 3..].find("</v>")?])) else { continue };
        let x = x.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&");
        v[(col - c0) as usize] = if tag.contains("t=\"s\"") { x.parse().ok().and_then(shared).unwrap_or_default() } else { x };
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_parts() {
        assert!(valid_name("Tabla1") && valid_name("_x") && !valid_name("AB12") && !valid_name("1a") && !valid_name("a b"));
        let p = part("Ventas", (0, 0, 4, 1), true, true, Some(("", "")), &["Mes".into(), "mes".into()], &Default::default(), true);
        assert!(p.contains("ref=\"A1:B5\"") && p.contains("totalsRowCount=\"1\"") && p.contains("<autoFilter ref=\"A1:B4\"/>"), "{p}");
        assert!(p.contains("name=\"Mes\"") && p.contains("name=\"mes2\""), "{p}");
        let d = "<row r=\"1\"><c r=\"A1\" t=\"s\"><v>0</v></c><c r=\"B1\" t=\"str\"><v>a &amp; b</v></c></row><row r=\"2\">";
        assert_eq!(row_texts(d, row_start(d, 0), 0, 2, &|i| (i == 0).then(|| "Mes".into())), ["Mes", "a & b", ""]);
        let copy = "<row r=\"9\"><c/><c t=\"s\"><v>0</v></c><c s=\"1\"/><c><v>5</v></c></row>";
        assert_eq!(row_texts(copy, Some(0), 0, 3, &|i| (i == 0).then(|| "Mes".into())), ["", "Mes", "", "5"]);
        assert_eq!(row_starts(d).get(&1).copied(), row_start(d, 1));
    }
}
