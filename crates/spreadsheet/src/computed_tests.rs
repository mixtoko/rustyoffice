//! After any edit, what is seen is what computing the whole workbook gives, and what the saved file has.
use crate::edit::{Axis2, Editor};
use crate::filter::Criterion;
use crate::rules::{Definition, NewRule, RuleSource};
use crate::tables_edit::Settings;
use crate::validation::{Class, Validation};
use crate::{Range, Workbook};
use ooxml::regional::{with_regional, Regional};
use ooxml::Package;

type Edit = (&'static str, fn(&mut Editor, &mut Workbook) -> Result<(), String>);
/// They leave more than one step.
const EDITS_OF_SEVERAL: &[&str] = &["a filter", "a filter and a row", "a filter taken off", "a group closed", "Tab in the last cell"];
fn last_row(e: &mut Editor, l: &mut Workbook) -> Result<(u32, u32), String> {
    let c = l.sheets[0].tables.last().ok_or("no table")?.range.c1;
    e.next_table_row(l, 0, (8, c))?.ok_or("no table".into())
}
fn r(t: &str) -> Range {
    Range::read(t).unwrap()
}
/// `Data` has the list in A1:D9. `$` stands for the sheet, so that each formula goes there and in another one.
const FORMULAS: &[&str] = &[
    "=MATCH(3,$A:A,0)", "=MATCH(\"x\",$C:C,0)", "=XMATCH(3,$A:A)", "=INDEX($A:A,3)", "=INDEX($A:B,3,2)", "=INDEX($3:3,2)", "=MATCH(\"kind\",$1:1,0)", "=INDEX($B:B,MATCH(3,$A:A,0))", "=VLOOKUP(3,$A:B,2,0)",
    "=VLOOKUP(3,$A:C,3,FALSE)", "=HLOOKUP(\"kind\",$1:9,3,0)", "=XLOOKUP(3,$A:A,$B:B)", "=LOOKUP(3,$A:A,$B:B)", "=SUM(INDEX($A:A,2):INDEX($A:A,4))", "=SUM($A:A)", "=SUM($2:4)", "=COUNTA($A:A)", "=COUNTBLANK($A1:A12)",
    "=COUNTIF($C:C,\"x\")", "=COUNTIF($A:A,\"\")", "=SUMIF($C:C,\"x\",$B:B)", "=SUMIF($C:C,\"x\",$B1)", "=SUMIFS($B:B,$C:C,\"x\",$A:A,\">1\")", "=AVERAGEIF($C:C,\"x\",$B:B)", "=SUMPRODUCT(($C1:C9=\"x\")*ROW($C1:C9))",
    "=OFFSET($A1,2,1)", "=SUM(OFFSET($A1,1,0,3,1))", "=OFFSET($A:A,2,0,1,1)", "=INDIRECT(\"$A3\")", "=SUM(INDIRECT(\"$A2:A4\"))", "=ROW($A3)", "=ROW()", "=COLUMN($B1)", "=ROWS($A2:A6)", "=COLUMNS($A1:C1)", "=CELL(\"row\",$A3)",
    "=CELL(\"address\",$A3)", "=ADDRESS(ROW($A3),1)", "=SUBTOTAL(9,$B2:B9)", "=SUBTOTAL(109,$B2:B9)", "=SUBTOTAL(103,$C2:C9)", "=AGGREGATE(9,5,$B2:B9)", "=AGGREGATE(9,5,$B:B)", "=SUBTOTAL(109,$B:B)", "=SUM(Total)", "=Total",
    "=INDEX(Whole,3)", "=MATCH(3,Whole,0)", "=ROWS(Total)", "=SUM(Sales[amount])", "=ROWS(Sales)", "=ROWS(Sales[amount])", "=COUNTBLANK(Sales[amount])", "=ROWS(Sales[kind])", "=INDEX(Sales[amount],2)", "=INDEX(Sales,2,1)", "=COUNTA(Sales[#All])", "=INDEX($A2:B9,2,1)", "=MATCH(3,$A2:A9,0)", "=LARGE($A:A,2)",
    "=MEDIAN($A:A)", "=$A3", "=SUM($A2,$A4)", "=COUNT($A:A)+COUNTA($C:C)", "=SUM($3:3 $A:A)", "=MAX(IF($C1:C9=\"x\",$B1:B9))", "=FORMULATEXT($D3)", "=ISFORMULA($D3)", "=SHEETS()", "=SHEET()", "=SHEET(Data!A1)",
    "=TEXTJOIN(\"-\",TRUE,$A:A)", "=CHOOSE(2,$A2,$A3)", "=SUM($A2:INDEX($A:A,4))", "=AREAS(($A1:A2,$B1))", "=COUNT(OFFSET($A1,0,0,COUNTA($A:A),1))", "=ISBLANK($A5)", "=IFERROR(MATCH(99,$A:A,0),MATCH(5,$A:A,0))", "=LET(k,$A:A,INDEX(k,3))",
    "=NPV(0.1,$B2:B9)", "=RANK(3,$A2:A9)", "=SUMSQ($A:A)", "=FREQUENCY($A:A,3)", "=INDEX(FREQUENCY($A:A,{2,4}),2)", "=DSUM($A1:C9,\"amount\",$F1:F2)", "=TRIMMEAN($A:A,0.2)", "=GETPIVOTDATA(\"x\",$A1)",
    "=SUM(TAKE($A:A,4))", "=SUM(DROP($A:A,3))", "=INDEX(CHOOSEROWS($A:B,3),2)", "=SUM(FILTER($A:A,$C:C=\"x\"))", "=INDEX(SORT($A2:A9),2)", "=ROWS(UNIQUE($C2:C9))", "=SUMPRODUCT(--($A:A=3),ROW($A:A))",
];
/// These fill several cells: apart, with place to the right and below.
const ARRAYS: &[&str] = &["=$A:A*2", "=TAKE($A:A,4)", "=$A2:A5*2", "=ROW($A2:A4)", "=TRANSPOSE($A1:A4)", "=UNIQUE($C:C)", "=FILTER($A2:B9,$C2:C9=\"x\")", "=SORT($A2:A9)", "=INDEX($A:A,{2;3})"];
const EDITS: &[Edit] = &[
    ("nothing", |_, _| Ok(())),
    ("a row on top", |e, l| e.insert(l, 0, Axis2::Rows, 0, 1)),
    ("a row", |e, l| e.insert(l, 0, Axis2::Rows, 2, 1)),
    ("three rows", |e, l| e.insert(l, 0, Axis2::Rows, 3, 3)),
    ("a row at the end", |e, l| e.insert(l, 0, Axis2::Rows, 9, 1)),
    ("the first row out", |e, l| e.insert(l, 0, Axis2::Rows, 0, -1)),
    ("a row out", |e, l| e.insert(l, 0, Axis2::Rows, 2, -1)),
    ("rows apart", |e, l| e.whole(l, (0, r("A2:A5")), |e, l| e.insert_rows_at(l, 0, vec![1, 4]))),
    ("rows out apart", |e, l| e.remove_rows_at(l, 0, vec![1, 4])),
    ("a column first", |e, l| e.insert(l, 0, Axis2::Columns, 0, 1)),
    ("a column", |e, l| e.insert(l, 0, Axis2::Columns, 1, 1)),
    ("the first column out", |e, l| e.insert(l, 0, Axis2::Columns, 0, -1)),
    ("a column out", |e, l| e.insert(l, 0, Axis2::Columns, 1, -1)),
    ("cells down", |e, l| e.insert_cells(l, 0, r("A3:A4"), Axis2::Rows)),
    ("cells right", |e, l| e.insert_cells(l, 0, r("A3:B3"), Axis2::Columns)),
    ("cells up", |e, l| e.remove_cells(l, 0, r("A3:A4"), Axis2::Rows)),
    ("cells left", |e, l| e.remove_cells(l, 0, r("A3:A4"), Axis2::Columns)),
    ("sort", |e, l| e.sort(l, 0, r("A2:D9"), 1, true)),
    ("move", |e, l| e.drag_cells(l, 0, r("A3:A4"), r("A20:A21"), false).map(drop)),
    ("move over", |e, l| e.drag_cells(l, 0, r("A3:B3"), r("A5:B5"), false).map(drop)),
    ("copy", |e, l| e.drag_cells(l, 0, r("A3:B3"), r("A5:B5"), true).map(drop)),
    ("cut and paste", |e, l| {
        let c = Editor::copy(l, 0, r("A3:C3"), String::new(), true);
        e.paste(l, 0, r("A15"), &c, false).map(drop)
    }),
    ("cut to another sheet", |e, l| {
        let c = Editor::copy(l, 0, r("A3:C3"), String::new(), true);
        e.paste(l, 1, r("T15"), &c, false).map(drop)
    }),
    ("hide rows", |e, l| e.show_rows(l, 0, true, &[(2, 4)], false)),
    ("hide a column", |e, l| e.show_rows(l, 0, false, &[(1, 2)], false)),
    ("a filter", |e, l| {
        e.filter_values(l, 0, Some(r("A1:D9")))?;
        e.filter_by(l, 0, 2, Some(Criterion::Values(["x".to_string()].into())), None)
    }),
    ("a filter and a row", |e, l| {
        e.filter_values(l, 0, Some(r("A1:D9")))?;
        e.filter_by(l, 0, 2, Some(Criterion::Values(["x".to_string()].into())), None)?;
        e.insert(l, 0, Axis2::Rows, 0, 1)
    }),
    ("repeated out", |e, l| e.remove_duplicates(l, 0, r("A1:D9"), &[2], true).map(drop)),
    ("merge", |e, l| e.merge(l, 0, r("A20:B21"))),
    ("a sheet before", |e, l| e.add_sheet(l, 0).map(drop)),
    ("a copy of the sheet", |e, l| e.copy_sheet(l, 0).map(drop)),
    ("the sheet last", |e, l| e.move_sheet(l, 0, 2)),
    ("rename", |e, l| e.rename(l, 0, "Other name")),
    ("another sheet out", |e, l| e.remove_sheet(l, 2)),
    ("the sheet out", |e, l| e.remove_sheet(l, 0)),
    ("a value", |e, l| e.write(l, 0, vec![(3, 0, "7".into())])),
    ("empty it", |e, l| e.write(l, 0, vec![(3, 0, String::new())])),
    ("another name", |e, l| e.define_name(l, Some(("Total", None)), "Total", None, "Data!$B$3:$B$5")),
    ("a table wider", |e, l| {
        let k = l.sheets[0].tables.len().checked_sub(1).ok_or("no table")?;
        e.resize_table(l, 0, k, r("A1:C7"))
    }),
    ("a table narrower", |e, l| {
        let k = l.sheets[0].tables.len().checked_sub(1).ok_or("no table")?;
        e.resize_table(l, 0, k, r("A1:C9"))
    }),
    ("a table with totals", |e, l| {
        let k = l.sheets[0].tables.len().checked_sub(1).ok_or("no table")?;
        let s = Settings { totals: true, ..Settings::of(&l.sheets[0].tables[k]) };
        e.set_table(l, 0, k, &s)
    }),
    ("a table without titles", |e, l| {
        let k = l.sheets[0].tables.len().checked_sub(1).ok_or("no table")?;
        let s = Settings { header: false, ..Settings::of(&l.sheets[0].tables[k]) };
        e.set_table(l, 0, k, &s)
    }),
    ("another title", |e, l| e.write(l, 0, vec![(0, 1, "money".into())])),
    ("a row below", |e, l| e.write(l, 0, vec![(9, 0, "9".into()), (9, 1, "90".into()), (9, 2, "x".into())])),
    ("a number below", |e, l| e.write(l, 0, vec![(9, 0, "9".into())])),
    ("a row pasted below", |e, l| {
        let c = Editor::copy(l, 0, r("A3:D4"), String::new(), false);
        e.paste(l, 0, r("A10"), &c, false).map(drop)
    }),
    ("Tab in the last cell", |e, l| last_row(e, l).and_then(|p| e.write(l, 0, vec![(p.0, 1, "90".into())]))),
    ("only Tab in the last cell", |e, l| last_row(e, l).map(drop)),
    ("undone", |e, l| {
        e.insert(l, 0, Axis2::Rows, 2, 1)?;
        e.undo(l, false).map(drop).ok_or("nothing".into())
    }),
    ("an amount", |e, l| e.write(l, 0, vec![(4, 1, "77".into())])),
    ("a group closed", |e, l| {
        e.group(l, 0, true, 2, 4, true)?;
        e.group_button(l, 0, true, 5)
    }),
    ("a filter taken off", |e, l| {
        e.filter_values(l, 0, Some(r("A1:D9")))?;
        e.filter_by(l, 0, 2, Some(Criterion::Values(["x".to_string()].into())), None)?;
        e.recalculate_all(l)?;
        e.filter_values(l, 0, None)
    }),
    ("a table no more", |e, l| {
        let k = l.sheets[0].tables.len().checked_sub(1).ok_or("no table")?;
        e.table_to_range(l, 0, k)
    }),
];
fn book(table: bool, plain: bool) -> (Workbook, Editor) {
    let b = crate::blank::template("Data").write().unwrap();
    let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = Editor::new(b, false).unwrap();
    e.add_sheet(&mut l, 0).unwrap();
    e.rename(&mut l, 1, "Far").unwrap();
    e.add_sheet(&mut l, 1).unwrap();
    let mut v = vec![];
    for (f, x) in ["number|amount|kind|twice", "1|10|x|=A2*2", "2|40|y|=A3*2", "3|20|x|=A4*2", "5|50|z|=A5*2", "4|30|x|=A6*2", "8|70|y|=A7*2", "7|60|x|=A8*2", "6|80|z|=A9*2"].iter().enumerate() {
        v.extend(x.split('|').enumerate().map(|(c, t)| (f as u32, c as u32, t.to_string())));
    }
    v.extend([(0, 5, "kind".into()), (1, 5, "x".into())]);
    e.write(&mut l, 0, v).unwrap();
    if table {
        e.create_table(&mut l, 0, r("A1:D9"), true, None).unwrap();
        let k = l.sheets[0].tables.len() - 1;
        let s = Settings { name: "Sales".into(), ..Settings::of(&l.sheets[0].tables[k]) };
        e.set_table(&mut l, 0, k, &s).unwrap();
        if plain {
            // Without a column that is computed, nothing is written in a new row.
            e.resize_table(&mut l, 0, k, r("A1:C9")).unwrap();
        }
    }
    e.define_name(&mut l, None, "Total", None, "Data!$B$2:$B$9").unwrap();
    e.define_name(&mut l, None, "Whole", None, "Data!$A:$A").unwrap();
    (l, e)
}
fn seen(l: &Workbook) -> Vec<String> {
    let mut v = vec![];
    for h in &l.sheets {
        for f in 0..l.sheets.iter().map(|h| h.used.0).max().unwrap_or(0).max(30) {
            for c in 0..h.used.1.max(30) {
                let t = l.visible(h, f, c);
                let x = crate::conditional::effect(l, h, f, c);
                if !t.is_empty() || x.is_some() {
                    v.push(format!("{}!{} [{}] = {t} {x:?}", h.name, Range::single(f, c).a1(), h.formula(f, c).unwrap_or_default()));
                }
                if let Some(x) = h.validation(f, c) {
                    v.push(format!("{}!{} accepts {:?}", h.name, Range::single(f, c).a1(), x.at((f, c)).options(l, h, (f, c))));
                }
            }
        }
        for (_, g) in h.charts() {
            v.push(format!("{}: {:?}", h.name, g.groups.iter().flat_map(|g| &g.series).map(|s| s.refs.clone()).collect::<Vec<_>>()));
        }
    }
    v
}
/// What differs once everything is computed, and once it is saved and opened.
fn wrong(l: &mut Workbook, e: &mut Editor, what: &str, bad: &mut Vec<String>) {
    let mut tell = |a: &[String], b: &[String], how: &str| {
        for t in a.iter().filter(|t| !b.contains(t)) {
            let same = |x: &&String| x.split(" = ").next() == t.split(" = ").next();
            bad.push(format!("{what}, {how}: {t} -> {}", b.iter().find(same).map_or("nothing", |x| x.split_once(" = ").map_or(&**x, |x| x.1))));
        }
        for t in b.iter().filter(|t| !a.iter().any(|x| x.split(" = ").next() == t.split(" = ").next())) {
            bad.push(format!("{what}, {how}: nothing -> {t}"));
        }
    };
    let now = seen(l);
    match e.bytes(l) {
        Ok(b) => {
            let l = Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
            tell(&now, &seen(&l), "saved");
            // What a chart in the file says of its cells.
            for s in l.sheets.iter().flat_map(|h| h.charts()).flat_map(|(_, g)| &g.groups).flat_map(|g| &g.series) {
                let Some((sheet, r)) = s.refs[2].as_deref().and_then(|t| t.rsplit_once('!')) else { continue };
                let (Some(h), Some(r)) = (l.sheets.iter().find(|h| h.name == sheet.trim_matches('\'')), Range::read(&r.replace('$', ""))) else { continue };
                let cells: Vec<String> = (r.f0..=r.f1).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c))).map(|(f, c)| l.visible(h, f, c)).map(|t| t.parse::<f64>().map_or(String::new(), |x| x.to_string())).collect();
                let kept: Vec<String> = s.values.iter().map(|x| x.map_or(String::new(), |x| x.to_string())).collect();
                if cells != kept && !what.contains("hide") && !what.contains("filter") && !what.contains("group") {
                    tell(&[format!("chart {:?} = {kept:?}", s.refs[2])], &[format!("chart {:?} = {cells:?}", s.refs[2])], "saved");
                }
            }
        }
        Err(x) => tell(&[], &[x], "not saved"),
    }
    e.recalculate_all(l).unwrap();
    tell(&now, &seen(l), "computed");
}
fn filled(table: bool, plain: bool, arrays: Option<&'static str>, bad: &mut Vec<String>) -> (Workbook, Editor) {
    let (mut l, mut e) = book(table, plain);
    let put = |t: &str, own: bool| t.replace('$', if own { "" } else { "Data!" });
    for (i, col) in [(0usize, 8u32), (1, 2)] {
        let list: Vec<&str> = arrays.map_or(FORMULAS.to_vec(), |a| vec![a]);
        let list = list.iter().filter(|t| table || !t.contains("Sales"));
        // Below what is edited, but for the arrays of whole columns.
        let top = if arrays.is_some() { 0 } else { 30 };
        for (k, t) in list.enumerate() {
            if let Err(x) = e.write(&mut l, i, vec![(top + k as u32, col, put(t, i == 0))]) {
                bad.push(format!("{i} {t}: {x}"));
            }
        }
    }
    if arrays.is_none() {
        let def = |f: &str| Definition { kind: "expression".into(), formulas: vec![f.into()], ..Default::default() };
        let look = Some(crate::rules::Format { fill: Some(0xFFC7CE), ..Default::default() });
        let rule = |a: &str, f: &str| NewRule { ranges: vec![r(a)], source: RuleSource::New(def(f), look.clone()) };
        e.conditional(&mut l, 0, vec![rule("A2:A9", "ROW(A2)=MATCH(3,A:A,0)"), rule("B2:B9", "B2>AVERAGE(B:B)"), rule("C2:C9", "C2=INDEX(C:C,3)")]).unwrap();
        e.conditional(&mut l, 1, vec![rule("A1:A9", "INDEX(Data!A:A,ROW(A1))=3")]).unwrap();
        e.validate(&mut l, 1, r("A12"), Some(Validation { class: Class::List, f1: "Data!$C$2:$C$5".into(), dropdown: true, ..Default::default() })).unwrap();
        e.insert_chart(&mut l, 1, r("A1:B1"), 0).ok();
        e.insert_chart(&mut l, 0, r("A1:B9"), 0).unwrap();
    }
    (l, e)
}
#[test]
fn any_edit_leaves_what_computing_everything_gives() {
    with_regional(Regional::EnUs, || {
        let mut bad = vec![];
        for (table, plain) in [(false, false), (true, false), (true, true)] {
            for (name, edit) in EDITS {
                // Each formula with a step of its own is slow: all of them go in the same workbook, and the arrays apart.
                for arrays in [None].into_iter().chain(ARRAYS.iter().map(Some)) {
                    let (mut l, mut e) = filled(table, plain, arrays.copied(), &mut bad);
                    let what = format!("{name}{}{}", if plain { ", plain table" } else if table { ", table" } else { "" }, arrays.map_or(String::new(), |a| format!(", {a}")));
                    let done = edit(&mut e, &mut l);
                    if let Err(x) = done {
                        println!("{what}: {x}");
                        assert!(!x.contains("dañado"), "{what}: {x}");
                        continue;
                    }
                    wrong(&mut l, &mut e, &what, &mut bad);
                    // And undone, what there was.
                    if arrays.is_none() {
                        let (mut l, mut e) = filled(table, plain, None, &mut bad);
                        let was = seen(&l);
                        let version = e.version();
                        edit(&mut e, &mut l).unwrap();
                        if e.version() != version {
                            e.undo(&mut l, false);
                        }
                        let now = seen(&l);
                        if *name != "undone" && now != was && !EDITS_OF_SEVERAL.contains(name) {
                            bad.push(format!("{what}, undone: {:?}", now.iter().filter(|x| !was.contains(x)).take(4).collect::<Vec<_>>()));
                        }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{}\n{}", bad.len(), bad.join("\n"));
    });
}
/// The usual formulas of a whole column are not computed again for a row more: there may be thousands of them.
#[test]
fn a_blank_row_does_not_compute_sums_again() {
    with_regional(Regional::EnUs, || {
        let (mut l, mut e) = book(false, false);
        let same = ["=SUM($A:A)", "=SUMIFS($B:B,$C:C,\"x\")", "=SUMIF($C:C,\"x\",$B:B)", "=MAX(COUNT($A:A),2)", "=AVERAGE($A:A,$B3)"];
        let other = ["=INDEX($A:A,3)", "=SUM($A:A*1)", "=SUMIFS($B:B,Far!C:C,\"x\")", "=SUMIF($C:C,\"x\",$B1)", "=SUM(INDEX($A:A,2):INDEX($A:A,4))", "=NEWONE($A:A)", "=SUMPRODUCT(($A:A=3)*Far!B:B)"];
        for (c, list) in [(5, &same[..]), (6, &other[..])] {
            e.write(&mut l, 1, list.iter().enumerate().map(|(k, t)| (k as u32, c, t.replace('$', "Data!"))).collect()).unwrap();
        }
        let v = crate::structure::looks_at_places(&l, 0, &crate::structure::Op::Shift { axis: Axis2::Rows, en: 2, n: 1 });
        let at = |c: u32| (0..10).filter(|f| v.contains(&(1, *f, c))).collect::<Vec<_>>();
        assert_eq!((at(5), at(6)), (vec![], (0..other.len() as u32).collect()));
        // Below what there is, nothing changes place.
        assert!(crate::structure::looks_at_places(&l, 0, &crate::structure::Op::Shift { axis: Axis2::Rows, en: 500, n: 1 }).iter().all(|p| p.1 == 3));
    });
}
/// If the file does not say the same as the workbook, only results are put right: another number, another text or
/// another formula stops it from being saved, whoever makes the file.
#[test]
fn only_results_are_written_again() {
    with_regional(Regional::EnUs, || {
        type Spoil = fn(&mut Workbook);
        let cases: [(&str, bool, Spoil); 6] = [
            ("nothing", true, |_| {}),
            ("a result", true, |l| Editor::spoil(l, 0, (2, 3), (1, 3))),
            ("a number", false, |l| Editor::spoil(l, 0, (2, 0), (1, 0))),
            ("a text", false, |l| Editor::spoil(l, 0, (2, 2), (1, 2))),
            ("a text for a number", false, |l| Editor::spoil(l, 0, (2, 2), (1, 0))),
            ("a formula and its result", false, |l| Editor::spoil_formula(l, 0, (1, 3), "A2*7", 7.)),
        ];
        for (what, good, spoil) in cases {
            let (l, mut e) = book(false, false);
            // Only what changes from here on is known to have changed.
            let b = e.bytes(&l).unwrap();
            let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
            let mut e = Editor::new(b, false).unwrap();
            e.write(&mut l, 0, vec![(20, 0, "1".into())]).unwrap();
            spoil(&mut l);
            let made = [e.fork().unwrap().into_bytes(&l), e.fork().unwrap().into_bytes_or_without(&mut l.clone()).map(|x| x.0), e.bytes_and(&l, |_| ()).map(|x| x.0), e.bytes_and(&l, |_| ()).map(|x| x.0)];
            for b in made {
                assert_eq!(b.is_ok(), good, "{what}: {:?}", b.err());
                if let Ok(b) = b {
                    let r = Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
                    assert_eq!(r.visible(&r.sheets[0], 1, 3), l.visible(&l.sheets[0], 1, 3), "{what}");
                }
            }
            // The copy to be recovered is made, with what is seen.
            let b = e.into_copy(&mut l.clone()).unwrap().0;
            let r = Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
            let row = |l: &Workbook| (0..4).map(|c| (l.visible(&l.sheets[0], 1, c), l.sheets[0].formula(1, c))).collect::<Vec<_>>();
            assert_eq!(row(&r), row(&l), "{what}");
        }
    });
}
