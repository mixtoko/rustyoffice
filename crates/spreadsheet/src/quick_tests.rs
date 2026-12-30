use super::*;
use crate::pivot::tests::workbook;
use crate::styles::HAlign;
use crate::Kind;

fn range(t: &str) -> Range {
    Range::read(t).unwrap()
}
fn see(l: &Workbook, a: &str) -> String {
    crate::cell_ref(a).map(|p| l.visible(&l.sheets[0], p.0, p.1)).unwrap()
}
fn merged(l: &Workbook) -> Vec<String> {
    let mut v: Vec<String> = l.sheets[0].merged.iter().map(|m| m.a1()).collect();
    v.sort();
    v
}

#[test]
fn merging_row_by_row_and_without_centring() {
    let (mut l, mut e) = workbook(&["uno;;", ";dos;", "3;4;"]);
    let r = range("A1:C3");
    assert!(would_lose(&l, &l.sheets[0], r, true));
    assert!(!would_lose(&l, &l.sheets[0], range("A1:C2"), true));
    assert!(would_lose(&l, &l.sheets[0], range("A1:C2"), false));
    e.merge_plain(&mut l, 0, r, true, Keep::First).unwrap();
    assert_eq!(merged(&l), ["A1:C1", "A2:C2", "A3:C3"]);
    assert_eq!((see(&l, "A1"), see(&l, "A2"), see(&l, "A3"), see(&l, "B3")), ("uno".into(), "dos".into(), "3".into(), "".into()));
    assert_eq!(l.styles.style(l.sheets[0].style(0, 0)).h, HAlign::General);
    // All in one step.
    e.undo(&mut l, false).unwrap();
    assert_eq!((merged(&l).len(), see(&l, "B3")), (0, "4".into()));

    e.merge_plain(&mut l, 0, r, false, Keep::Joined).unwrap();
    assert_eq!((merged(&l), see(&l, "A1")), (vec!["A1:C3".to_string()], "uno dos 3 4".into()));
    // Over what is merged, again by rows.
    e.merge_plain(&mut l, 0, r, true, Keep::First).unwrap();
    assert_eq!(merged(&l), ["A1:C1", "A2:C2", "A3:C3"]);
    assert_eq!(e.unmerge(&mut l, 0, &[range("A1:C1"), range("A3:C3")]).unwrap(), 2);
    assert_eq!(merged(&l), ["A2:C2"]);
    assert_eq!(e.unmerge(&mut l, 0, &[range("A1:C1")]).unwrap(), 0);
    assert!(e.merge_plain(&mut l, 0, range("A1:A4"), true, Keep::First).is_err());
    assert!(e.merge_plain(&mut l, 0, range("A1:B1048576"), true, Keep::First).is_err());
}

#[test]
fn each_cell_keeps_its_own_indent() {
    let (mut l, mut e) = workbook(&["a;b", "c;d"]);
    let of = |l: &Workbook, f, c| l.styles.style(l.sheets[0].style(f, c)).indent;
    e.indent_by(&mut l, 0, &[range("A1")], 1).unwrap();
    e.indent_by(&mut l, 0, &[range("A1:B1")], 1).unwrap();
    assert_eq!((of(&l, 0, 0), of(&l, 0, 1), of(&l, 1, 0)), (2, 1, 0));
    e.indent_by(&mut l, 0, &[range("A1:B1")], -1).unwrap();
    e.indent_by(&mut l, 0, &[range("A1:B1")], -1).unwrap();
    assert_eq!((of(&l, 0, 0), of(&l, 0, 1)), (0, 0));
}

#[test]
fn everything_goes_at_once() {
    let (mut l, mut e) = workbook(&["web;5", "x;=B1*2"]);
    e.link(&mut l, 0, (0, 0), Some("https://example.org/".into()), None).unwrap();
    e.set_comment(&mut l, 0, (0, 1), Some("note".into())).unwrap();
    e.style(&mut l, 0, range("A1:B2"), &|_, _| vec![Restyle::Bold(true)]).unwrap();
    e.merge(&mut l, 0, range("C1:D1")).unwrap();
    let r = [range("A1:D1")];
    e.clear_all(&mut l, 0, &r).unwrap();
    let h = &l.sheets[0];
    assert!(h.links.is_empty() && h.comments.is_empty() && h.merged.is_empty());
    assert!(h.in_range(r[0]).all(|c| c.1.kind == Kind::Blank));
    let bold = |l: &Workbook, f, c| l.styles.font(l.styles.style(l.sheets[0].style(f, c))).bold;
    assert_eq!((bold(&l, 0, 0), bold(&l, 1, 0), see(&l, "B2")), (false, true, "0".into()));
    e.undo(&mut l, false).unwrap();
    let h = &l.sheets[0];
    assert_eq!((h.links.len(), h.comments.len(), h.merged.len(), see(&l, "B2")), (1, 1, 1, "10".into()));
}

#[test]
fn links_go_and_the_text_stays() {
    let (mut l, mut e) = workbook(&["web;5"]);
    e.link(&mut l, 0, (0, 0), Some("https://example.org/".into()), None).unwrap();
    let under = |l: &Workbook| l.styles.font(l.styles.style(l.sheets[0].style(0, 0))).underline;
    assert!(under(&l));
    assert_eq!(e.clear_links(&mut l, 0, &[range("A1:B9")]).unwrap(), 1);
    assert_eq!((l.sheets[0].links.len(), see(&l, "A1"), under(&l)), (0, "web".into(), false));
    assert_eq!(e.clear_links(&mut l, 0, &[range("A1:B9")]).unwrap(), 0);
    e.undo(&mut l, false).unwrap();
    assert!(under(&l) && l.sheets[0].links.len() == 1);
}

#[test]
fn several_lines_typed_are_seen_as_such() {
    let (mut l, mut e) = workbook(&["a"]);
    let fit = |l: &Workbook| l.styles.style(l.sheets[0].style(0, 0)).wrap_text;
    e.write_typed(&mut l, 0, (0, 0), "one".into()).unwrap();
    assert!(!fit(&l));
    e.write_typed(&mut l, 0, (0, 0), "one\ntwo".into()).unwrap();
    assert!(fit(&l));
    e.undo(&mut l, false).unwrap();
    assert_eq!((fit(&l), see(&l, "A1")), (false, "one".into()));
    e.write_typed(&mut l, 0, (0, 0), "=1+\n2".into()).unwrap();
    assert_eq!((fit(&l), see(&l, "A1")), (false, "3".into()));
}

#[test]
fn what_is_an_address() {
    for (t, to) in [
        ("www.example.com", "https://www.example.com"),
        ("https://example.com/a?b=c", "https://example.com/a?b=c"),
        (" ana@example.com ", "mailto:ana@example.com"),
        ("mailto:ana@example.com", "mailto:ana@example.com"),
    ] {
        assert_eq!(address(t).as_deref(), Some(to), "{t}");
    }
    for t in ["", "www.", "www", "example.com", "a@b", "@example.com", "ana@example", "a b@example.com", "see www.example.com", "http://", "=A1@b.c", "javascript:alert(1)", "ñ", "12@3", "a@.com", "www.a..b"] {
        assert_eq!(address(t), None, "{t}");
    }
}

#[test]
fn many_rows_are_merged_quickly() {
    let lines: Vec<String> = (0..100_000).map(|i| format!("{};b{i};{i}", if i % 2 == 0 { "a" } else { "" })).collect();
    let v: Vec<&str> = lines.iter().map(String::as_str).collect();
    let (mut l, mut e) = workbook(&v);
    let r = range("A1:C10000");
    for keep in [Keep::First, Keep::Joined] {
        let t = testdir::CpuTimer::start();
        e.merge_plain(&mut l, 0, r, true, keep).unwrap();
        let did = t.elapsed().as_secs_f64();
        assert_eq!(merged(&l).len(), 10_000);
        assert_eq!(see(&l, "A2"), if keep == Keep::First { "b1" } else { "b1 1" });
        let t = testdir::CpuTimer::start();
        e.undo(&mut l, false).unwrap();
        let undid = t.elapsed().as_secs_f64();
        eprintln!("{keep:?}: {did:.3} s, undone in {undid:.3} s");
        assert_eq!((merged(&l).len(), see(&l, "A2"), see(&l, "B2")), (0, "".into(), "b1".into()));
        assert!(did < 5. && undid < 5., "{did} {undid}");
    }
}

#[test]
fn texts_that_say_a_number() {
    let (mut l, mut e) = workbook(&["1;'12,5;hola;'1.234,50", "'25%;'001;'=1+1;'5/3/2026"]);
    e.style(&mut l, 0, range("B1:B2"), &|_, _| vec![Restyle::Format("@".into())]).unwrap();
    assert_eq!(e.texts_to_numbers(&mut l, 0, &[range("A1:D2"), range("B1")]).unwrap(), 5);
    let of = |l: &Workbook, a: &str| crate::cell_ref(a).map(|p| l.sheets[0].cell(p.0, p.1).unwrap().kind).unwrap();
    for a in ["B1", "D1", "A2", "B2", "D2"] {
        assert_eq!(of(&l, a), crate::Kind::Num, "{a}");
    }
    assert_eq!((see(&l, "B1"), see(&l, "D1"), see(&l, "A2"), see(&l, "B2"), see(&l, "C2"), see(&l, "D2")), ("12,5".into(), "1.234,50".into(), "25%".into(), "1".into(), "=1+1".into(), "05/03/2026".into()));
    e.undo(&mut l, false).unwrap();
    assert_eq!(see(&l, "B2"), "001");
    assert_eq!(e.texts_to_numbers(&mut l, 0, &[range("C1")]).unwrap(), 0);
}

/// A text that wraps, in a column that is hidden, made its row as tall as if each letter had a line, when the workbook was
/// opened again.
#[test]
fn hidden_columns_do_not_make_rows_taller() {
    let (mut l, mut e) = workbook(&["uno;dos;tres"]);
    e.style(&mut l, 0, range("A1:C1"), &|_, _| vec![Restyle::Fit(true)]).unwrap();
    let tall = |l: &Workbook| l.sheets[0].height.size(0).round();
    let one = tall(&l);
    e.widths_of(&mut l, 0, &[(1, 1, 0.)]).unwrap();
    // The file, as the ones that say no height.
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
    let row = &s[s.find("<row ").unwrap()..];
    let row = &row[..=row.find('>').unwrap()];
    q.set("xl/worksheets/sheet1.xml", s.replace(row, "<row r=\"1\">").into_bytes());
    assert_eq!((tall(&l), tall(&Workbook::from_package(&mut q, &mut |_| {}).unwrap())), (one, one));
}
/// What was merged over several rows takes, once apart, as many lines as it needs: as it was when opened again.
#[test]
fn rows_grow_when_cells_come_apart() {
    let (mut l, mut e) = workbook(&["un texto largo que no cabe en una sola columna;;", ";;"]);
    e.style(&mut l, 0, range("A1"), &|_, _| vec![Restyle::Fit(true)]).unwrap();
    let tall = |l: &Workbook| l.sheets[0].height.size(0).round();
    let one = tall(&l);
    let again = |l: &Workbook, e: &mut Editor| tall(&Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap(), &mut |_| {}).unwrap());
    let (mut l, mut e) = workbook(&["un texto largo que no cabe en una sola columna;;", ";;"]);
    e.merge_plain(&mut l, 0, range("A1:B2"), false, Keep::First).unwrap();
    e.style(&mut l, 0, range("A1"), &|_, _| vec![Restyle::Fit(true)]).unwrap();
    let merged = tall(&l);
    assert!(merged < one);
    e.unmerge(&mut l, 0, &[range("A1:B2")]).unwrap();
    assert_eq!((tall(&l), again(&l, &mut e)), (one, one));
    e.undo(&mut l, false).unwrap();
    assert_eq!((tall(&l), again(&l, &mut e)), (merged, merged));
    // Each row by itself: over two columns it still needs more than a line.
    e.merge_plain(&mut l, 0, range("A1:B2"), true, Keep::First).unwrap();
    assert!(tall(&l) > merged && tall(&l) < one);
    assert_eq!(again(&l, &mut e), tall(&l));
}
