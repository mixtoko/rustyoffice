//! Tracked changes with thousands of the same thing in a paragraph, a row or a table: what it takes
//! grows with how many there are, and not with their square.
use super::tracked_wide_tests::{at, by, bytes_of, cell, field, open, p, r, table, text_box};
use super::*;

const N: usize = 3_000;

fn control(k: usize, inside: &str, more: &str) -> String {
    format!("<w:sdt><w:sdtPr><w:id w:val=\"{k}\"/>{more}<w:text/></w:sdtPr><w:sdtContent>{inside}</w:sdtContent></w:sdt>")
}
fn rows_of(n: usize, cols: usize) -> Vec<String> {
    (0..n).map(|_| (0..cols).map(|_| cell("", &p(&r("a")))).collect()).collect()
}
/// What each thing takes, in milliseconds, with so many.
fn times(n: usize) -> Vec<(&'static str, u128)> {
    let mut out = vec![];
    let mut go = |name: &'static str, body: String, tracks: bool, f: &mut dyn FnMut(&mut Editor)| {
        let mut e = open(&bytes_of(&(body + &p(&r("z")))));
        e.doc.track_changes = tracks;
        let t = testdir::CpuTimer::start();
        f(&mut e);
        out.push((name, t.elapsed().as_millis()));
    };
    let one = |e: &mut Editor, accept: bool| {
        let v = e.list_changes();
        let s = (e.start(), e.start());
        e.resolve_changes(s, &v[..1], accept).unwrap();
    };
    let every = |e: &mut Editor, accept: bool| {
        let v = e.list_changes();
        let s = (e.start(), e.start());
        e.resolve_changes(s, &v, accept).unwrap();
        assert!(e.list_changes().is_empty());
    };
    let ins = |t: &str| by("ins", "Ana", &r(t));
    let controls: String = (0..n).map(|k| control(k, &(r("a") + &ins("b")), "")).collect();
    let linked: String = (0..n).map(|k| control(k, &r("a"), "<w:dataBinding w:xpath=\"/a\" w:storeItemID=\"{1}\"/>")).collect();
    let changes: String = (0..n).map(|_| r("a") + &ins("b")).collect();
    let empty: String = (0..n).map(|_| by("ins", "Ana", "<w:bookmarkEnd w:id=\"7\"/>")).collect();
    go("one change of many controls", p(&controls), true, &mut |e| one(e, true));
    go("every change of many controls", p(&controls), true, &mut |e| every(e, false));
    go("a letter beside linked controls", p(&(r("x") + &linked)), true, &mut |e| {
        let s = at(e, 0, 1);
        e.write((s, s), "y", &[]).unwrap();
    });
    go("one of many changes", p(&changes), true, &mut |e| one(e, true));
    go("every one of many changes", p(&changes), true, &mut |e| every(e, true));
    go("one beside many empty ones", p(&(ins("a") + &empty)), true, &mut |e| one(e, true));
    let struck: Vec<String> = rows_of(n, 1).iter().map(|x| format!("<w:tr><w:trPr><w:ins w:id=\"9\" w:author=\"Ana\"/></w:trPr>{x}</w:tr>")).collect();
    let mixed: Vec<String> = struck.iter().enumerate().map(|(k, x)| if k % 2 == 0 { x.clone() } else { x.replace("Ana", "Luis") }).collect();
    go("every inserted row", table(1, &mixed), true, &mut |e| every(e, false));
    go("every inserted row accepted", table(1, &mixed), true, &mut |e| every(e, true));
    go("a table in two", table(2, &rows_of(n, 2)), true, &mut |e| {
        let s = at(e, 4, 0);
        e.split_table((s, s)).unwrap();
    });
    go("all of a column merged", table(2, &rows_of(n, 2)), true, &mut |e| {
        let s = (at(e, 0, 0), at(e, 2 * n - 2, 1));
        e.merge_cells(s).unwrap();
    });
    let cells: String = (0..n).map(|_| cell("", &p(&r("a")))).collect();
    go("a row of many cells merged", table(n, &[cells]), true, &mut |e| {
        let s = (at(e, 0, 0), at(e, n - 1, 1));
        e.merge_cells(s).unwrap();
    });
    let two = table(2, &rows_of(n / 2, 2)) + &p("") + &table(2, &rows_of(n / 2, 2));
    go("two tables in one", two, true, &mut |e| {
        let s = at(e, 0, 0);
        e.join_tables((s, s)).unwrap();
    });
    let all = |e: &Editor| (e.start(), e.final_());
    let equation = "<m:oMath xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"><m:r><m:t>x</m:t></m:r></m:oMath>";
    for (name, body) in [
        ("controls deleted", p(&controls)),
        ("equations deleted", p(&equation.repeat(n))),
        ("fields deleted", p(&field("PAGE", &r("1")).repeat(n))),
        ("links deleted", p(&format!("<w:hyperlink w:anchor=\"a\">{}</w:hyperlink>", r("a")).repeat(n))),
        ("boxes deleted", p(&text_box(&p(&r("a"))).repeat(n))),
        ("rows deleted", table(2, &rows_of(n, 2))),
        ("changes of others deleted", p(&changes)),
    ] {
        go(name, body, true, &mut |e| {
            e.delete(all(e)).unwrap();
        });
    }
    let boxes = p(&text_box(&p(&r("a"))).repeat(n));
    go("boxes deleted and rejected", boxes, true, &mut |e| {
        e.delete(all(e)).unwrap();
        every(e, false);
    });
    go("rows sorted", table(2, &rows_of(n, 2)), true, &mut |e| {
        let s = at(e, 0, 0);
        e.sort_table(s, &SortBy { keys: vec![(Some(0), false)], ..Default::default() }).unwrap();
    });
    out
}
#[test]
fn many_of_each_thing() {
    let n = std::env::var("MANY").ok().and_then(|x| x.parse().ok()).unwrap_or(N);
    for (name, t) in times(n) {
        if std::env::var("MANY").is_ok() {
            println!("{t:6} {name}");
        } else {
            assert!(t < 3_000, "{name}: {t} ms");
        }
    }
}
