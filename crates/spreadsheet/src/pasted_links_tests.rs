//! Links that go with the cells that are copied, and what a protected sheet lets do.
use crate::edit::{Axis2, Editor};
use crate::paste::{Operation, Paste, Special};
use crate::protection::{Permission, Permissions};
use crate::sort_options::{By, SortKey, SortOptions};
use crate::{Range, Restyle, Workbook};
use ooxml::Package;

const WEB: &str = "https://example.org/a?b=1&c=2";
fn r(s: &str) -> Range {
    Range::read(s).unwrap()
}
/// A2 goes to the web, B3 to a place of its own sheet that does not say which, and C2:C3 are a single link.
fn new() -> (Workbook, Editor) {
    let b = crate::blank::template("Hoja 1").write().unwrap();
    let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = Editor::new(b, false).unwrap();
    let rows = [["k", "v", "w"], ["b", "1", "x"], ["a", "2", "y"]];
    e.write(&mut l, 0, rows.iter().enumerate().flat_map(|(f, x)| x.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
    e.add_sheet(&mut l, 0).unwrap();
    for (p, t) in [((1, 0), WEB), ((2, 1), "#A1")] {
        e.link(&mut l, 0, p, Some(t.into()), None).unwrap();
    }
    e.put_links(&mut l, 0, &[], vec![(crate::Link { range: r("C2:C3"), target: "https://example.org/c".into() }, String::new())]).unwrap();
    (l, e)
}
fn links(l: &Workbook, i: usize) -> Vec<String> {
    let mut v: Vec<_> = l.sheets[i].links.iter().map(|x| format!("{} {}", x.range.a1(), x.target.replace("https://example.org/", "/"))).collect();
    v.sort();
    v
}
/// The links of a sheet, the same after saving; and then one undo leaves things as they were.
fn step(l: &mut Workbook, e: &mut Editor, i: usize, f: impl FnOnce(&mut Workbook, &mut Editor)) -> Vec<String> {
    let all = |l: &Workbook| (links(l, 0), links(l, 1));
    let (before, steps) = (all(l), e.done.len());
    f(l, e);
    let after = all(l);
    let saved = Workbook::from_package(&mut Package::from_bytes(e.bytes(l).unwrap()).unwrap(), &mut |_| {}).unwrap();
    assert_eq!(all(&saved), after, "saved");
    assert_eq!(e.done.len(), steps + 1, "one step");
    e.undo(l, false).unwrap();
    assert_eq!(all(l), before, "undone");
    e.undo(l, true).unwrap();
    assert_eq!(all(l), after, "done again");
    e.undo(l, false).unwrap();
    if i == 0 { after.0 } else { after.1 }
}
const OWN: [&str; 3] = ["A2 /a?b=1&c=2", "B3 #A1", "C2:C3 /c"];
fn with_own(v: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = OWN.iter().chain(v).map(|x| x.to_string()).collect();
    v.sort();
    v
}

#[test]
fn links_go_with_what_is_pasted() {
    let (mut l, mut e) = new();
    let c = Editor::copy(&l, 0, r("A1:C3"), String::new(), false);
    let paste = |to: &'static str, i: usize, values: bool| move |l: &mut Workbook, e: &mut Editor| drop(e.paste(l, i, r(to), &Editor::copy(l, 0, r("A1:C3"), String::new(), false), values).unwrap());
    assert_eq!(step(&mut l, &mut e, 0, paste("E1", 0, false)), with_own(&["E2 /a?b=1&c=2", "F3 #A1", "G2:G3 /c"]));
    // To another sheet they go on pointing where they did.
    assert_eq!(step(&mut l, &mut e, 1, paste("A1", 1, false)), ["A2 /a?b=1&c=2", "B3 #'Hoja 1'!A1", "C2:C3 /c"]);
    // As many times as it is pasted.
    let one = Editor::copy(&l, 0, r("A2"), String::new(), false);
    assert_eq!(step(&mut l, &mut e, 0, |l, e| drop(e.paste(l, 0, r("E1:E2"), &one, false).unwrap())), with_own(&["E1 /a?b=1&c=2", "E2 /a?b=1&c=2"]));
    assert_eq!(step(&mut l, &mut e, 0, paste("E1", 0, true)), OWN, "only values");
    // One without a link over another that has it; and a part of one of several cells.
    let plain = Editor::copy(&l, 0, r("A1"), String::new(), false);
    assert_eq!(step(&mut l, &mut e, 0, |l, e| drop(e.paste(l, 0, r("A2"), &plain, false).unwrap())), OWN[1..]);
    assert_eq!(step(&mut l, &mut e, 0, |l, e| drop(e.paste(l, 0, r("C2"), &plain, false).unwrap())), ["A2 /a?b=1&c=2", "B3 #A1", "C3 /c"]);
    // Two that go to the same place share it in the file, and it stays for the one that is left.
    e.paste(&mut l, 0, r("E1"), &one, false).unwrap();
    e.paste(&mut l, 0, r("A2"), &plain, false).unwrap();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let saved = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    assert_eq!(saved.sheets[0].link(0, 4), Some(WEB));
    // Special.
    let (mut l, mut e) = new();
    let special = |p: Special| move |l: &mut Workbook, e: &mut Editor| drop(e.paste_special(l, 0, r("E1"), &Editor::copy(l, 0, r("A1:C3"), String::new(), false), p).unwrap());
    let all = Special::default();
    assert_eq!(step(&mut l, &mut e, 0, special(all)), with_own(&["E2 /a?b=1&c=2", "F3 #A1", "G2:G3 /c"]));
    assert_eq!(step(&mut l, &mut e, 0, special(Special { transpose: true, ..all })), with_own(&["F1 /a?b=1&c=2", "G2 #A1", "F3:G3 /c"]));
    for what in [Paste::Values, Paste::Formats, Paste::Formulas, Paste::ValuesFormats] {
        assert_eq!(step(&mut l, &mut e, 0, special(Special { what, ..all })), OWN, "{what:?}");
    }
    assert_eq!(step(&mut l, &mut e, 0, special(Special { link: true, ..all })), OWN);
    assert_eq!(step(&mut l, &mut e, 0, special(Special { operation: Operation::Add, ..all })), OWN);
    let shifted = step(&mut l, &mut e, 0, |l, e| drop(e.paste_special(l, 0, r("A1"), &c, Special { shift: Some(Axis2::Rows), ..all }).unwrap()));
    assert_eq!(shifted, ["A2 /a?b=1&c=2", "A5 /a?b=1&c=2", "B3 #A1", "B6 #A1", "C2:C3 /c", "C5:C6 /c"]);
}

#[test]
fn what_is_cut_takes_its_links_away() {
    let (mut l, mut e) = new();
    let c = Editor::copy(&l, 0, r("A1:C3"), String::new(), true);
    assert_eq!(step(&mut l, &mut e, 0, |l, e| drop(e.paste(l, 0, r("E1"), &c, false).unwrap())), ["E2 /a?b=1&c=2", "F3 #A1", "G2:G3 /c"]);
    let away = |l: &mut Workbook, e: &mut Editor| drop(e.paste(l, 1, r("A1"), &Editor::copy(l, 0, r("A1:C3"), String::new(), true), false).unwrap());
    assert_eq!(step(&mut l, &mut e, 1, away), ["A2 /a?b=1&c=2", "B3 #'Hoja 1'!A1", "C2:C3 /c"]);
    assert!(step(&mut l, &mut e, 0, away).is_empty());
}

#[test]
fn copies_that_lists_make_take_the_links() {
    let (mut l, mut e) = new();
    let key = [SortKey { at: 0, by: By::Value, descending: false }];
    let sorted = step(&mut l, &mut e, 1, |l, e| drop(e.sort_to(l, 0, r("A1:C3"), &key, true, SortOptions::default(), (1, 0, 0)).unwrap()));
    assert_eq!(sorted, ["A3 /a?b=1&c=2", "B2 #'Hoja 1'!A1", "C2:C3 /c"]);
    let filtered = step(&mut l, &mut e, 1, |l, e| e.copy_rows(l, 0, r("A1:C3"), &[2], (1, 0, 0)).unwrap());
    assert_eq!(filtered, ["B2 #'Hoja 1'!A1", "C2 /c"]);
    // Of a filtered sheet, those of the rows that are seen.
    let k = crate::filter::Condition { op: crate::filter::Comparison::Equals, value: "a".into() };
    e.filter_by(&mut l, 0, 0, Some(crate::filter::Criterion::Conditions { list: vec![k], y: false }), Some(r("A1:C3"))).unwrap();
    let c = Editor::copy(&l, 0, r("A1:C3"), String::new(), false);
    assert_eq!(step(&mut l, &mut e, 1, |l, e| drop(e.paste(l, 1, r("A1"), &c, false).unwrap())), ["B2 #'Hoja 1'!A1", "C2 /c"]);
}

#[test]
fn a_long_list_of_links_is_pasted_at_once() {
    const N: u32 = 20_000;
    let (mut l, mut e) = new();
    e.write(&mut l, 0, (0..N).map(|f| (f, 5, "x".into())).collect()).unwrap();
    let v = (0..N).map(|f| (crate::Link { range: Range::single(f, 5), target: format!("https://example.org/{f}") }, String::new())).collect();
    e.put_links(&mut l, 0, &[], v).unwrap();
    let c = Editor::copy(&l, 0, Range { f0: 0, c0: 5, f1: N - 1, c1: 5 }, String::new(), false);
    let t = testdir::CpuTimer::start();
    e.paste(&mut l, 0, r("H1"), &c, false).unwrap();
    e.paste(&mut l, 0, r("H1"), &c, false).unwrap();
    assert!(t.elapsed().as_secs_f32() < 20., "{:?}", t.elapsed());
    assert_eq!(l.sheets[0].links.len(), 2 * N as usize + 3);
    assert_eq!(l.sheets[0].link(N - 1, 7), Some("https://example.org/19999"));
}

#[test]
fn a_protected_sheet_asks_for_the_permission_and_the_cell() {
    let with = |p: &[Permission], open: bool| {
        let (mut l, mut e) = new();
        if open {
            e.style(&mut l, 0, r("A1:H30"), &|_, _| vec![Restyle::Locked(false)]).unwrap();
        }
        let mut v = Permissions::default();
        p.iter().for_each(|p| v.set(*p, true));
        e.protect_sheet(&mut l, 0, "", v).unwrap();
        (l, e)
    };
    type Do = fn(&mut Workbook, &mut Editor) -> Result<(), String>;
    const KEY: [SortKey; 1] = [SortKey { at: 0, by: By::Value, descending: false }];
    const COLOR: [SortKey; 1] = [SortKey { at: 1, by: By::Letters(Some(0x0563C1)), descending: false }];
    let each: [(Permission, Do); 6] = [
        (Permission::Sort, |l, e| e.sort_keys(l, 0, r("A1:C3"), &KEY, true, SortOptions::default())),
        (Permission::Sort, |l, e| e.sort_keys(l, 0, r("A1:C3"), &COLOR, false, SortOptions::default())),
        (Permission::Sort, |l, e| e.sort_keys(l, 0, r("A1:C3"), &[SortKey { descending: true, ..KEY[0] }], false, SortOptions { columns: true, ..Default::default() })),
        (Permission::Sort, |l, e| e.sort_to(l, 0, r("A1:C3"), &KEY, true, SortOptions::default(), (0, 10, 0)).map(drop)),
        (Permission::InsertHyperlinks, |l, e| e.link(l, 0, (4, 4), Some(WEB.into()), None)),
        (Permission::Scenarios, |l, e| e.save_scenario(l, 0, "x", "", &[r("B2")])),
    ];
    for (k, (p, f)) in each.iter().enumerate() {
        // A scenario only keeps what the cells say.
        let locked = *p == Permission::Scenarios;
        for (given, open, good) in [(false, true, false), (true, false, locked), (true, true, true)] {
            let (mut l, mut e) = with(if given { std::slice::from_ref(p) } else { &[] }, open);
            let steps = e.done.len();
            let done = f(&mut l, &mut e);
            assert_eq!(done.is_ok(), good, "{k} {p:?} given {given} open {open}: {done:?}");
            assert_eq!(e.done.len(), steps + good as usize, "{k} {p:?}");
        }
    }
    // Notes are objects of the sheet.
    for given in [false, true] {
        let (mut l, mut e) = with(if given { &[Permission::Objects] } else { &[] }, false);
        assert_eq!(e.set_comment(&mut l, 0, (0, 0), Some("n".into())).is_ok(), given);
    }
}
