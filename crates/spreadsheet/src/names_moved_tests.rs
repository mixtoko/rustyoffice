//! A name, a table or a range that is named changes with the cells that come, go or move, and nobody
//! writes the formulas that use it: whatever hangs from it has to show what it would when computed.
use crate::edit::{Axis2, Editor};
use crate::rules::{Definition, Format, NewRule, RuleSource};
use crate::validation::{Class, Validation};
use crate::{Range, Workbook};
use ooxml::Package;

fn r(s: &str) -> Range {
    Range::read(s).unwrap()
}
fn open(b: &[u8]) -> (Workbook, Editor) {
    (Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap(), Editor::new(b.to_vec(), false).unwrap())
}
const USERS: [(&str, &str); 10] = [
    ("name", "=SUMA(Todo)"),
    ("what uses it", "=A1+1"),
    ("name of a name", "=Doble+0"),
    ("name of a name of a name", "=MAX(Cuatro)"),
    ("table", "=SUMA(Tabla1[Val])"),
    ("table with its name", "=CONTAR(Tabla1)"),
    ("name of a table", "=SUMA(DeTabla)"),
    ("range", "=SUMA(Datos!B2:B4)"),
    ("name in a function", "=INDICE(Todo;2)"),
    ("one cell", "=Una*1"),
];

fn book() -> Vec<u8> {
    let (mut l, mut e) = open(&crate::blank::template("Datos").write().unwrap());
    let l = &mut l;
    // Each number is a different power: any sum says which cells it is of.
    let mut v: Vec<(u32, u32, String)> = (0..8).flat_map(|f| (0..4).map(move |c| (f, c, (1u64 << (f * 4 + c)).to_string()))).collect();
    v.extend([(0, 5, "Val".into()), (0, 6, "Otro".into())]);
    v.extend((1..4).flat_map(|f| (5..7).map(move |c| (f, c, (3 * 10u64.pow(f * 2 + c - 5)).to_string()))));
    e.write(l, 0, v).unwrap();
    e.create_table(l, 0, r("F1:G4"), true, None).unwrap();
    e.add_sheet(l, 0).unwrap();
    e.rename(l, 1, "Uso").unwrap();
    for (n, f) in [("Todo", "Datos!$B$2:$B$4"), ("Doble", "SUMA(Todo)*2"), ("Cuatro", "Doble*2"), ("Una", "Datos!$B$4"), ("DeTabla", "Tabla1[Val]")] {
        e.define_name(l, None, n, None, f).unwrap();
    }
    e.write(l, 1, USERS.iter().enumerate().map(|(k, x)| (k as u32, 0, x.1.to_string())).collect()).unwrap();
    // On the same sheet too, where nothing pushes it.
    e.write(l, 0, USERS.iter().enumerate().map(|(k, x)| (k as u32 + 30, 20, x.1.replace("A1", "U31"))).collect()).unwrap();
    let above = |f: &str| Definition { kind: "expression".into(), formulas: vec![f.into()], ..Default::default() };
    let look = Some(Format { fill: Some(0xFFC7CE), ..Default::default() });
    e.conditional(l, 1, (0..24).map(|k| NewRule { ranges: vec![Range::single(k, 3)], source: RuleSource::New(above(&format!("MOD(INT(SUM(Todo)/{}),2)=1", 1u64 << k)), look.clone()) }).collect()).unwrap();
    e.validate(l, 1, r("E1"), Some(Validation { class: Class::List, f1: "Todo".into(), dropdown: true, ..Default::default() })).unwrap();
    e.validate(l, 1, r("E2"), Some(Validation { class: Class::List, f1: "Datos!$B$2:$B$4".into(), dropdown: true, ..Default::default() })).unwrap();
    e.insert_chart(l, 0, r("B1:B4"), 0).unwrap();
    e.bytes(l).unwrap()
}
/// What each one that uses them shows.
fn shown(l: &Workbook) -> Vec<(String, String)> {
    let mut v = vec![];
    for (i, n) in [(1, "Uso"), (0, "Datos")] {
        for (f, c, _) in &l.sheets[i].formulas {
            v.push((format!("{n} {}{} {}", crate::letters(*c as u32), f + 1, l.sheets[i].formula(*f, *c as u32).unwrap_or_default()), l.visible(&l.sheets[i], *f, *c as u32)));
        }
    }
    let u = &l.sheets[1];
    v.push(("rule".into(), format!("{:?}", (0..24).map(|f| crate::conditional::effect(l, u, f, 3).is_some()).collect::<Vec<_>>())));
    for f in 0..2 {
        v.push((format!("list {f}"), format!("{:?}", u.validation(f, 4).map(|x| x.options(l, u, (f, 4))))));
    }
    for (i, h) in l.sheets.iter().enumerate() {
        for o in &h.objects {
            if let crate::Content::Chart(g) = &o.content {
                v.push(("chart".into(), format!("{:?}", l.refreshed_chart(g, i).groups.iter().flat_map(|g| g.series.iter().map(|s| (s.refs.clone(), s.values.clone()))).collect::<Vec<_>>())));
            }
        }
    }
    v.sort();
    v
}
/// What is not as when everything is computed again in what was saved.
fn stale(l: &Workbook, e: &mut Editor) -> Vec<String> {
    let (mut l2, mut e2) = open(&e.bytes(l).unwrap());
    let kept = shown(&l2);
    e2.recalculate_all(&mut l2).unwrap();
    let (is, good) = (shown(l), shown(&l2));
    let mut v: Vec<String> = is.iter().zip(&good).filter(|(a, b)| a != b).map(|(a, b)| format!("{}: {} and it is {}", a.0, a.1, b.1)).collect();
    if is.len() != good.len() {
        v.push("others".into());
    }
    if kept != is {
        v.push("(saved otherwise)".into());
    }
    v
}

type Edit = Box<dyn Fn(&mut Workbook, &mut Editor) -> Result<(), String>>;
fn edits() -> Vec<(String, Edit)> {
    let mut v: Vec<(String, Edit)> = vec![];
    let mut add = |n: String, f: Edit| v.push((n, f));
    for a in ["B1", "B2", "B3", "B4", "B5", "B2:B4", "B1:B2", "B4:B5", "A4:B4", "A2:A4", "B4:D4", "B3:E4", "F2:G2", "F4:G4", "F2:G4", "D1:D4"] {
        for (axis, to) in [(0, "down"), (1, "right")] {
            let ax = move || if axis == 0 { Axis2::Rows } else { Axis2::Columns };
            add(format!("insert {a} {to}"), Box::new(move |l, e| e.insert_cells(l, 0, r(a), ax())));
            add(format!("remove {a} from {to}"), Box::new(move |l, e| e.remove_cells(l, 0, r(a), ax())));
        }
        let x = r(a);
        for to in ["K12", "B3", "B4", "A3", "F3"] {
            let t = r(to);
            let dest = Range { f0: t.f0, c0: t.c0, f1: t.f0 + x.f1 - x.f0, c1: t.c0 + x.c1 - x.c0 };
            add(format!("drag {a} to {to}"), Box::new(move |l, e| e.drag_cells(l, 0, x, dest, false).map(drop)));
            add(format!("cut {a} to {to}"), Box::new(move |l, e| {
                let c = Editor::copy(l, 0, x, String::new(), true);
                e.paste(l, 0, t, &c, false).map(drop)
            }));
        }
        add(format!("cut {a} to the other sheet"), Box::new(move |l, e| {
            let c = Editor::copy(l, 0, x, String::new(), true);
            e.paste(l, 1, r("H20"), &c, false).map(drop)
        }));
        add(format!("empty {a}"), Box::new(move |l, e| e.delete(l, 0, x)));
    }
    for (a, to) in [("K1:K3", "B2"), ("K1", "B4"), ("K1:L1", "F4"), ("K1", "F2")] {
        let (x, t) = (r(a), r(to));
        let dest = Range { f0: t.f0, c0: t.c0, f1: t.f0 + x.f1 - x.f0, c1: t.c0 + x.c1 - x.c0 };
        add(format!("drag {a} over {to}"), Box::new(move |l, e| e.drag_cells(l, 0, x, dest, false).map(drop)));
    }
    for (axis, name) in [(0, "row"), (1, "column")] {
        for at in 0..7 {
            for n in [-2, -1, 1] {
                add(format!("{n} {name} at {}", at + 1), Box::new(move |l, e| e.insert(l, 0, if axis == 0 { Axis2::Rows } else { Axis2::Columns }, at, n)));
            }
        }
    }
    v
}

#[test]
fn whoever_uses_what_moves_shows_it() {
    let b = book();
    let mut bad = vec![];
    let mut refused = vec![];
    let all = edits();
    let (l, mut e) = open(&b);
    assert_eq!(stale(&l, &mut e), Vec::<String>::new());
    let ways: &[bool] = &[false, true];
    for (name, edit) in &all {
        for &record in ways {
            let (mut l, mut e) = open(&b);
            if record {
                e.record_changes(&mut l, true).unwrap();
            }
            let before = shown(&l);
            if let Err(x) = edit(&mut l, &mut e) {
                refused.push(format!("{name} {record}: {x}"));
                continue;
            }
            let after = shown(&l);
            let mut say = |when: &str, v: Vec<String>| {
                if !v.is_empty() {
                    bad.push(format!("{name}, {when}, recording {record}\n    {}", v.join("\n    ")));
                }
            };
            say("done", stale(&l, &mut e));
            e.undo(&mut l, false);
            say("undone", if shown(&l) == before { vec![] } else { vec!["not what there was".into()] });
            e.undo(&mut l, true);
            say("redone", if shown(&l) == after { vec![] } else { vec!["not what it was".into()] });
        }
    }
    if std::env::var_os("SHOW").is_some() {
        println!("{}", refused.join("\n"));
    }
    // Many names and rules look at those cells, and they could not come back if they were recorded.
    assert!(refused.len() < all.len() * 2 / 5, "{} refused of {}", refused.len(), all.len());
    assert!(bad.is_empty(), "{} of {}\n{}", bad.len(), all.len() * ways.len(), bad.join("\n"));
}
