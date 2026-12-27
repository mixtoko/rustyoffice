//! Charts whose data is in a workbook outside the file, as Office links them: the relationship of
//! `externalData` is external, and the references say the workbook: `[Sales.xlsx]Sheet1!$B$2:$B$5`.
//! What they show is saved inside. Nothing here reads that workbook.
use super::{carry, edit, read, Chart};
use crate::theme::Theme;
use crate::xml::Node;

/// The kind of the relationship to the workbook.
pub const KIND: &str = "oleObject";
/// Longest path of a workbook that is taken.
pub const MAX_TARGET: usize = 4096;

/// Whether that can be the workbook of a chart: a whole path of a file of this computer. Who reads it still has to
/// look at where it leads.
pub fn is_target(t: &str) -> bool {
    t.len() <= MAX_TARGET && t.starts_with("file:///") && !t.starts_with("file:////") && !t.chars().any(char::is_control)
}

/// The name of the sheet of a reference and the rest, without quotes.
fn split(r: &str) -> Option<(String, &str)> {
    let (n, cells) = r.rsplit_once('!')?;
    let n = match n.strip_prefix('\'').and_then(|n| n.strip_suffix('\'')) {
        Some(n) => n.replace("''", "'"),
        None => n.to_string(),
    };
    Some((n, cells))
}
fn joined(n: &str, cells: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '[' | ']');
    // One that starts with a digit, or that could be a cell, is a number or a cell without them.
    let sheet = n.rsplit(']').next().unwrap_or(n);
    let like_cell = sheet.chars().any(|c| c.is_ascii_digit()) && sheet.len() <= 10 && !n.contains('[');
    if n.chars().all(plain) && !sheet.starts_with(|c: char| c.is_ascii_digit()) && !like_cell { format!("{n}!{cells}") } else { format!("'{}'!{cells}", n.replace('\'', "''")) }
}
/// The reference without the workbook it is in.
pub fn local(r: &str) -> String {
    match split(r) {
        Some((n, cells)) => match n.rfind(']') {
            // A sheet has no brackets in its name.
            Some(i) if n[..i].contains('[') => joined(&n[i + 1..], cells),
            _ => r.into(),
        },
        None => r.into(),
    }
}
/// The reference with the name of its workbook. `sheet` is the one of those that say none.
pub fn within(r: &str, book: &str, sheet: &str) -> String {
    // Several pieces, or something that is not a reference: it stays as it is.
    if r.starts_with('(') || r.contains('#') {
        return r.into();
    }
    let r = local(r);
    let (n, cells) = split(&r).unwrap_or_else(|| (sheet.to_string(), &r));
    joined(&format!("[{book}]{n}"), cells)
}
/// All the references of a chart.
pub fn refs_mut(g: &mut Chart) -> impl Iterator<Item = &mut String> {
    let own = g.title_ref.as_mut();
    own.into_iter().chain(g.groups.iter_mut().flat_map(|q| &mut q.series).flat_map(|s| s.refs.iter_mut().chain([&mut s.size_ref, &mut s.label_ref])).flatten())
}
pub fn make_local(g: &mut Chart) {
    refs_mut(g).for_each(|r| *r = local(r));
}
pub fn name_book(g: &mut Chart, book: &str, sheet: &str) {
    refs_mut(g).for_each(|r| *r = within(r, book, sheet));
}
/// The file name of a target, to say it in the references.
pub fn book_name(target: &str) -> String {
    let n = target.rsplit('/').next().unwrap_or_default().as_bytes();
    let hex = |i: usize| n.get(i).and_then(|c| (*c as char).to_digit(16));
    let (mut o, mut i) = (vec![], 0);
    while i < n.len() {
        match (n[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(a), Some(b)) => {
                o.push((a * 16 + b) as u8);
                i += 3;
            }
            (c, ..) => {
                o.push(c);
                i += 1;
            }
        }
    }
    // The brackets are what says where it ends.
    String::from_utf8_lossy(&o).replace('[', "(").replace(']', ")")
}

/// A linked chart that arrived from somewhere else, checked: the part to write and what it shows. `None` if it is
/// not one, or if it has more than it needs.
pub fn received(part: &[u8], theme: &Theme) -> Option<(Vec<u8>, Chart)> {
    if part.len() > carry::MAX_XML {
        return None;
    }
    let xml = carry::clean(part)?;
    let g = read(&Node::read(&xml).ok()?, theme);
    g.series().next()?;
    Some((xml, g))
}
/// The part with what the chart shows now, to link it.
pub fn part(old: Option<&[u8]>, g: &Chart, theme: &Theme) -> Vec<u8> {
    let kept = old.and_then(carry::clean).and_then(|p| edit::update(&p, g, theme).ok());
    kept.unwrap_or_else(|| if g.modern.is_some() { super::modern::write(g) } else { super::write::write(g, None) }.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_say_their_workbook() {
        for (r, book, with, without) in [
            ("Hoja!$B$2:$B$5", "Ventas.xlsx", "[Ventas.xlsx]Hoja!$B$2:$B$5", "Hoja!$B$2:$B$5"),
            ("$B$2", "Ventas.xlsx", "[Ventas.xlsx]Una!$B$2", "Una!$B$2"),
            ("'Mis datos'!A1", "a.xlsx", "'[a.xlsx]Mis datos'!A1", "'Mis datos'!A1"),
            ("Hoja!A1", "de Ana's.xlsx", "'[de Ana''s.xlsx]Hoja'!A1", "Hoja!A1"),
            ("'It''s'!A1", "a.xlsx", "'[a.xlsx]It''s'!A1", "'It''s'!A1"),
            ("'2026'!A1", "a.xlsx", "'[a.xlsx]2026'!A1", "'2026'!A1"),
            ("'[otro.xlsx]Hoja'!A1", "a.xlsx", "[a.xlsx]Hoja!A1", "Hoja!A1"),
        ] {
            let w = within(r, book, "Una");
            assert_eq!((w.as_str(), local(&w).as_str()), (with, without));
            assert_eq!(within(&w, book, "Una"), w, "again, the same");
        }
        assert_eq!(local("'C:\\x\\[a]b.xlsx]Hoja 1'!A1"), "'Hoja 1'!A1");
        for r in ["(Hoja!A1,Hoja!C1)", "#REF!", "Hoja!#REF!"] {
            assert_eq!(within(r, "a.xlsx", "x"), r);
        }
        for r in ["", "!", "''!", "]!", "[!A", "'"] {
            let _ = (local(r), within(r, "", ""));
        }
        assert_eq!((book_name("file:///a/b%20c%5B1%5D.xlsx").as_str(), book_name("%zz%").as_str()), ("b c(1).xlsx", "%zz%"));
    }
    #[test]
    fn only_files_of_here() {
        assert!(is_target("file:///home/a.xlsx") && is_target("file:///C:/a.xlsx"));
        for t in ["", "a.xlsx", "/a.xlsx", "file://server/a.xlsx", "file:////server/a.xlsx", "https://a/b.xlsx", "file:///a\nb.xlsx"] {
            assert!(!is_target(t), "{t}");
        }
        assert!(!is_target(&format!("file:///{}", "a".repeat(MAX_TARGET))));
    }
}
