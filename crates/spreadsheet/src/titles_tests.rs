use crate::edit::Editor;
use crate::{Range, Restyle, Workbook};

fn r(s: &str) -> Range {
    Range::read(s).unwrap()
}
/// Rows with `|`, cells with `;`.
fn book(rows: &str) -> (Workbook, Editor, Range) {
    let mut q = crate::blank::template("Hoja1");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let v: Vec<_> = rows.split('|').enumerate().flat_map(|(f, r)| r.split(';').enumerate().filter(|x| !x.1.is_empty()).map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect();
    let r = Range { f0: 0, c0: 0, f1: v.iter().map(|x| x.0).max().unwrap(), c1: v.iter().map(|x| x.1).max().unwrap() };
    e.write(&mut l, 0, v).unwrap();
    (l, e, r)
}
fn titled(rows: &str) -> bool {
    titled_with(rows, &[])
}
fn titled_with(rows: &str, looks: &[(&str, Restyle)]) -> bool {
    let (mut l, mut e, z) = book(rows);
    for (a, x) in looks {
        e.style(&mut l, 0, r(a), &|_, _| vec![x.clone()]).unwrap();
    }
    l.has_titles(&l.sheets[0], z)
}

#[test]
fn titles_by_what_is_below() {
    assert!(titled("Name;Age|Ana;3|Eva;4"));
    // One is missing, wherever it is, or most of them.
    assert!(titled("Name;Age;|Ana;3;x|Eva;4;y"));
    assert!(titled(";Age|Ana;3|Eva;4"));
    assert!(titled("Units;;|12;x;y|13;x;y"));
    // The first figure of a column comes later.
    assert!(titled("Name;Age|Ana;|Eva;4"));
    assert!(titled("Name;Total|Ana;=A2&1|Eva;=A3&1"));
}

#[test]
fn a_list_without_titles_keeps_its_first_row() {
    assert!(!titled("Zoe;3|Ana;5|Eva;4"));
    assert!(!titled("Zoe;Lugo|Ana;Vigo|Eva;Orense"));
    // A gap under a text says nothing.
    assert!(!titled("Zoe;Lugo|Ana;|Eva;Orense"));
    assert!(!titled("Zoe;|Ana;Vigo"));
    assert!(!titled("Zoe;=A1&1|Ana;=A2&1"));
    assert!(!titled("5;7|8;9"));
    assert!(!titled("Zoe;3"));
}

#[test]
fn titles_by_how_they_look() {
    let all = "City;Country|Lugo;Spain|Oslo;Norway|Bari;Italy";
    let bold = |a| (a, Restyle::Bold(true));
    let fill = |a| (a, Restyle::Fill(Some(0xC0E0FF)));
    assert!(titled_with(all, &[bold("A1:B1")]));
    assert!(titled_with(all, &[fill("A1:B1")]));
    // Everything in bold, only a cell of the row, or bands.
    assert!(!titled_with(all, &[bold("A1:B4")]));
    assert!(!titled_with(all, &[bold("A1")]));
    assert!(!titled_with(all, &[fill("A1:B1"), fill("A3:B3")]));
    // Years are titles if they stand out; the figures of a first row marked in bold are not.
    let years = "Product;2024;2025|Pen;3;4|Ink;5;6";
    assert!(titled_with(years, &[bold("A1:C1")]));
    assert!(!titled(years));
    assert!(!titled_with("Pen;3;4|Ink;5;6|Cap;7;8", &[bold("A1:C1")]));
}

#[test]
fn the_filter_has_already_said_it() {
    let (mut l, mut e, z) = book("City;Country|Lugo;Spain|Oslo;Norway");
    assert!(!l.has_titles(&l.sheets[0], z));
    e.filter_values(&mut l, 0, Some(z)).unwrap();
    assert!(l.has_titles(&l.sheets[0], z));
}
