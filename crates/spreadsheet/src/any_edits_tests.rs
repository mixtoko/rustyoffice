//! Workbooks like those people have, edited at random like people do. After any chain of edits, undoing
//! all of it leaves what there was and redoing it what there had come to be, computing everything
//! again changes nothing, and what is saved is read as it was.
//!
//! `FROM` and `UNTIL` give other chains, and `STEPS` the steps of the longest ones; a chain that fails
//! is cut down to the steps that matter.
use crate::filter_more::Destination;
use crate::cells::Side;
use crate::edit::{Axis2, Editor};
use crate::eval::cell_value;
use crate::filter::{Comparison, Condition, Criterion};
use crate::moved_at_random_tests::{seen as inside, Dice};
use crate::paste::{Operation, Paste, Special};
use crate::rules::{Definition, Format, NewRule, RuleSource};
use crate::subtotals::Subtotals;
use crate::validation::{Class, Validation};
use crate::{Content, Range, Restyle, Workbook};
use ooxml::Package;
use std::collections::BTreeMap;

type Seen = BTreeMap<String, String>;

fn open(b: &[u8]) -> (Workbook, Editor) {
    (Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap(), Editor::new(b.to_vec(), false).unwrap())
}
fn r(s: &str) -> Range {
    Range::read(s).unwrap()
}
const ZONES: [&str; 5] = ["Norte", "Sur", "Este", "Oeste", "Centro"];
const FRUITS: [&str; 5] = ["Uva", "Pera", "Manzana", "Kiwi", "Limón"];

/// A list with its header and its totals, a summary that reads it, a sheet of notes and, some times, a
/// pivot table.
pub(crate) fn book(seed: u64) -> Vec<u8> {
    let d = &mut Dice(seed.wrapping_mul(7_919) + 11);
    let b = crate::blank::template("Ventas").write().unwrap();
    let (mut l, mut e) = open(&b);
    let l = &mut l;
    let n = 5 + d.roll(9) as u32;
    let mut v = vec![];
    for (c, t) in ["Fecha", "Zona", "Producto", "Uds", "Precio", "Importe"].iter().enumerate() {
        v.push((0, c as u32, t.to_string()));
    }
    for f in 1..=n {
        v.push((f, 0, format!("{}/{}/2026", 1 + d.roll(28), 1 + d.roll(12))));
        v.push((f, 1, d.one(&ZONES).into()));
        v.push((f, 2, d.one(&FRUITS).into()));
        v.push((f, 3, (1 + d.roll(40)).to_string()));
        v.push((f, 4, format!("{},{}5 €", d.roll(9), d.roll(10))));
        v.push((f, 5, format!("=D{0}*E{0}", f + 1)));
    }
    let shape = d.roll(4);
    if shape != 1 {
        v.push((n + 1, 0, "Total".into()));
        v.push((n + 1, 3, format!("=SUMA(D2:D{})", n + 1)));
        v.push((n + 1, 5, format!("=SUMA(F2:F{})", n + 1)));
    }
    e.write(l, 0, v).unwrap();
    let list = Range { f0: 0, c0: 0, f1: n, c1: 5 };
    e.style(l, 0, r("A1:F1"), &|_, _| vec![Restyle::Bold(true), Restyle::Fill(Some(0xDDEEFF))]).unwrap();
    e.style(l, 0, Range { c0: 4, f0: 1, f1: n + 1, c1: 5 }, &|_, _| vec![Restyle::Format("#,##0.00 \"€\"".into())]).unwrap();
    e.width(l, 0, 2, 2, 110.).unwrap();
    e.freeze(l, 0, 1, 0).unwrap();
    match shape {
        0 => e.filter_values(l, 0, Some(list)).unwrap(),
        1 => drop(e.create_table(l, 0, list, true, None).unwrap()),
        _ => {}
    }
    e.add_sheet(l, 0).unwrap();
    e.rename(l, 1, "Resumen").unwrap();
    e.define_name(l, None, "Importes", None, &format!("Ventas!$F$2:$F${}", n + 1)).unwrap();
    e.define_name(l, None, "IVA", None, "Resumen!$B$8").unwrap();
    let mut v = vec![(0, 0, "Zona".to_string()), (0, 1, "Importe".into()), (0, 2, "Parte".into()), (0, 3, "Con IVA".into())];
    for (k, z) in ZONES.iter().enumerate() {
        let f = k as u32 + 2;
        v.push((f - 1, 0, z.to_string()));
        v.push((f - 1, 1, if d.roll(2) == 0 { format!("=SUMAR.SI(Ventas!$B$2:$B${};A{f};Ventas!$F$2:$F${0})", n + 1) } else { format!("=SUMAR.SI(Ventas!B:B;A{f};Ventas!F:F)") }));
        v.push((f - 1, 2, format!("=SI.ERROR(B{f}/SUMA(Importes);0)")));
        v.push((f - 1, 3, format!("=REDONDEAR(B{f}*(1+IVA);2)")));
    }
    v.extend([(7, 0, "IVA".into()), (7, 1, "21%".into()), (8, 0, "Mayor".into()), (8, 1, "=MAX(Importes)".into()), (9, 0, "Fruta".into()), (9, 1, "=BUSCARV(B9;ELEGIR({1\\2};Ventas!F2:F9;Ventas!C2:C9);2;0)".into())]);
    v.extend([(10, 0, "Cuántas".into()), (10, 1, "=CONTAR.SI(Ventas!D2:D9;\">10\")&\" de \"&CONTARA(Ventas!C2:C9)".into())]);
    v.extend([(11, 0, "Se ven".into()), (11, 1, "=SUBTOTALES(9;Ventas!F2:F9)".into()), (11, 2, "=SUBTOTALES(109;Ventas!F2:F9)".into()), (11, 3, "=AGREGAR(9;5;Ventas!D2:D9)".into())]);
    e.write(l, 1, v).unwrap();
    e.style(l, 1, r("C2:C6"), &|_, _| vec![Restyle::Format("0.0%".into())]).unwrap();
    if d.roll(2) == 0 {
        e.write_array(l, 1, r("F2:F6"), "=B2:B6*2").unwrap();
    }
    if d.roll(2) == 0 {
        e.write(l, 1, vec![(1, 7, "=ORDENAR(UNICOS(Ventas!B2:B6))".into())]).unwrap();
    }
    if d.roll(2) == 0 {
        e.insert_chart(l, 1, r("A1:B6"), d.roll(3)).unwrap();
    }
    e.add_sheet(l, 1).unwrap();
    e.rename(l, 2, "Mis notas").unwrap();
    let mut v = vec![(0, 0, "Curso 2026".to_string()), (2, 0, "Alumno".into()), (2, 1, "Nota 1".into()), (2, 2, "Nota 2".into()), (2, 3, "Media".into()), (2, 4, "Estado".into())];
    for (k, x) in ["Ana", "Berta", "Carlos", "Diana", "Elías", "Fermín"].iter().enumerate() {
        let f = k as u32 + 3;
        v.push((f, 0, x.to_string()));
        v.push((f, 1, d.roll(11).to_string()));
        v.push((f, 2, if d.roll(6) == 0 { "NP".into() } else { format!("{},5", d.roll(10)) }));
        v.push((f, 3, format!("=PROMEDIO(B{0}:C{0})", f + 1)));
        v.push((f, 4, format!("=SI(D{}>=5;\"Apto\";\"No apto\")", f + 1)));
    }
    v.push((10, 0, "Ventas del norte".into()));
    v.push((10, 1, "=Resumen!B2+1".into()));
    e.write(l, 2, v).unwrap();
    e.merge(l, 2, r("A1:E1")).unwrap();
    let look = Some(Format { fill: Some(0xFFC7CE), color: Some(0x9C0006), bold: true, ..Default::default() });
    let def = |kind: &str, op: &str, f: &str| Definition { kind: kind.into(), operator: op.into(), formulas: vec![f.into()], ..Default::default() };
    let rule = |a: &str, x, f| NewRule { ranges: vec![r(a)], source: RuleSource::New(x, f) };
    e.conditional(l, 2, vec![rule("B4:D9", def("cellIs", "lessThan", "5"), look.clone()), rule("A4:A9", def("expression", "", "$D4>=9"), look), rule("D4:D9", Definition { colors: vec![0x638EC6], ..def("dataBar", "", "") }, None)]).unwrap();
    e.validate(l, 2, r("B4:B9"), Some(Validation { class: Class::Whole, operator: "between".into(), f1: "0".into(), f2: "10".into(), blank: true, ..Default::default() })).unwrap();
    e.validate(l, 2, r("G4:G9"), Some(Validation { class: Class::List, f1: "Resumen!$A$2:$A$6".into(), blank: true, dropdown: true, ..Default::default() })).unwrap();
    e.set_comment(l, 2, (3, 0), Some("Repite curso".into())).unwrap();
    e.set_comment(l, 2, (6, 1), Some("Pendiente".into())).unwrap();
    e.link(l, 2, (12, 0), Some("https://example.org/".into()), Some("la web".into())).unwrap();
    if d.roll(3) == 0 {
        use crate::pivot::{Data, Definition, Function};
        let x = Definition { rows: vec![1], columns: if d.roll(2) == 0 { vec![2] } else { vec![] }, values: vec![Data::new(5, Function::Sum)], ..Definition::fresh(0, list) };
        e.create_pivot(l, &x, crate::pivot_edit::Target::NewSheet).unwrap();
    }
    e.bytes(l).unwrap()
}

/// A place where there is something, or near.
fn spot(d: &mut Dice, l: &Workbook, i: usize) -> (u32, u32) {
    let (f, c) = l.sheets[i].used;
    (d.roll(f.min(40) as usize + 2) as u32, d.roll(c.min(12) as usize + 1) as u32)
}
fn block(d: &mut Dice, l: &Workbook, i: usize) -> Range {
    let (f, c) = spot(d, l, i);
    let (h, w) = [(1, 1), (1, 1), (1, 3), (4, 1), (3, 2), (6, 1), (2, 5), (8, 3)][d.roll(8)];
    Range { f0: f, c0: c, f1: f + h - 1, c1: c + w - 1 }
}
/// The rectangle of what is written around the corner of the sheet, which is where the lists are.
fn list(d: &mut Dice, l: &Workbook, i: usize) -> Range {
    let h = &l.sheets[i];
    if let Some(t) = h.tables.first() {
        return t.range;
    }
    if let Some(g) = &h.filter {
        return g.range;
    }
    let (f, c) = if i == 0 { (0, 0) } else { spot(d, l, i) };
    let full = |r: Range| h.in_range(r).any(|x| x.1.kind != crate::Kind::Blank || x.1.formula);
    let mut r = Range::single(f, c);
    loop {
        let wide = Range { f0: r.f0.saturating_sub(1), c0: r.c0.saturating_sub(1), f1: r.f1 + 1, c1: r.c1 + 1 };
        let was = r;
        for side in [Range { f1: r.f0, ..wide }, Range { f0: r.f1, ..wide }, Range { c1: r.c0, ..wide }, Range { c0: r.c1, ..wide }] {
            let edge = match (side.f1 == r.f0, side.f0 == r.f1, side.c1 == r.c0) {
                (true, ..) => Range { f1: wide.f0, ..side },
                (_, true, _) => Range { f0: wide.f1, ..side },
                (.., true) => Range { c1: wide.c0, ..side },
                _ => Range { c0: wide.c1, ..side },
            };
            if edge.f0 <= edge.f1 && edge.c0 <= edge.c1 && !was.contains(edge.f0, edge.c0) && full(edge) {
                r = Range { f0: r.f0.min(edge.f0), c0: r.c0.min(edge.c0), f1: r.f1.max(edge.f1), c1: r.c1.max(edge.c1) };
            }
        }
        // A corner widens both ways at once; what is around the sheet ends it.
        if r == was {
            return r;
        }
    }
}
const TYPED: [&str; 24] = [
    "7", "0", "-3,5", "12,40 €", "15%", "3/4/2026", "10:30", "Norte", "Sur", "Uva", "texto suelto", "'0012", "", "VERDADERO", "#N/D",
    "=A2", "=SUMA(D2:D6)", "=D2*2", "=Ventas!F2+1", "=SUMAR.SI(Ventas!B2:B9;\"Norte\";Ventas!D2:D9)", "=SI(B4>5;\"sí\";\"no\")", "=Resumen!$B$2*IVA", "=CONTARA(A1:A20)", "=BUSCARV(\"Ana\";'Mis notas'!A4:D9;4;0)",
];
/// One thing that people do. Says what, to be read.
fn step(d: &mut Dice, l: &mut Workbook, e: &mut Editor) -> String {
    let i = d.roll(l.sheets.len());
    let (f, c) = spot(d, l, i);
    let q = block(d, l, i);
    let n = 1 + d.roll(3) as i64;
    let (said, done): (String, Result<(), String>) = match d.roll(63) {
        0..=8 => {
            let t = d.one(&TYPED);
            (format!("write {t:?} in {}", Range::single(f, c).a1()), e.write(l, i, vec![(f, c, t.into())]))
        }
        9 | 10 => (format!("delete {}", q.a1()), e.delete(l, i, q)),
        11..=13 => {
            let to = match d.roll(4) {
                0 | 1 => Range { f1: q.f1 + 1 + d.roll(6) as u32, ..q },
                2 => Range { c1: q.c1 + 1 + d.roll(3) as u32, ..q },
                _ => Range { f0: q.f0.saturating_sub(2), ..q },
            };
            (format!("fill {} to {}", q.a1(), to.a1()), e.fill_in(l, i, q, to))
        }
        14..=17 => {
            let cut = d.roll(3) == 0;
            let j = if d.roll(3) == 0 { d.roll(l.sheets.len()) } else { i };
            let (tf, tc) = spot(d, l, j);
            let clip = Editor::copy(l, i, q, String::new(), cut);
            (format!("{} {} to {j}!{}", if cut { "cut" } else { "copy" }, q.a1(), Range::single(tf, tc).a1()), e.paste(l, j, Range::single(tf, tc), &clip, false).map(drop))
        }
        18 | 19 => {
            let j = if d.roll(3) == 0 { d.roll(l.sheets.len()) } else { i };
            let (tf, tc) = spot(d, l, j);
            let p = [
                Special { transpose: true, ..Default::default() },
                Special { what: Paste::Values, ..Default::default() },
                Special { what: Paste::Formats, ..Default::default() },
                Special { what: Paste::Formulas, skip_blanks: true, ..Default::default() },
                Special { operation: Operation::Add, ..Default::default() },
                Special { link: true, ..Default::default() },
                Special { shift: Some(Axis2::Rows), ..Default::default() },
                Special { what: Paste::ValuesFormats, transpose: true, ..Default::default() },
            ][d.roll(8)];
            let clip = Editor::copy(l, i, q, String::new(), false);
            (format!("copy {} to {j}!{} {p:?}", q.a1(), Range::single(tf, tc).a1()), e.paste_special(l, j, Range::single(tf, tc), &clip, p).map(drop))
        }
        20..=22 => (format!("insert {n} rows at {}", f + 1), e.insert(l, i, Axis2::Rows, f, n)),
        23..=25 => (format!("remove {n} rows at {}", f + 1), e.insert(l, i, Axis2::Rows, f, -n)),
        26 => (format!("insert a column at {}", crate::letters(c)), e.insert(l, i, Axis2::Columns, c, 1)),
        27 => (format!("remove a column at {}", crate::letters(c)), e.insert(l, i, Axis2::Columns, c, -1)),
        28 => {
            let (tf, tc) = spot(d, l, i);
            let to = Range { f0: tf, c0: tc, f1: tf + q.f1 - q.f0, c1: tc + q.c1 - q.c0 };
            let copy = d.roll(4) == 0;
            (format!("drag {} to {} copy {copy}", q.a1(), to.a1()), e.drag_cells(l, i, q, to, copy).map(drop))
        }
        29 => (format!("insert cells {}", q.a1()), e.insert_cells(l, i, q, if n > 1 { Axis2::Rows } else { Axis2::Columns })),
        30 => (format!("remove cells {}", q.a1()), e.remove_cells(l, i, q, if n > 1 { Axis2::Rows } else { Axis2::Columns })),
        31..=33 => {
            let x = list(d, l, i);
            let by = x.c0 + d.roll((x.c1 - x.c0 + 1) as usize) as u32;
            let header = d.roll(5) > 0;
            (format!("sort {} by {} header {header}", x.a1(), crate::letters(by)), e.sort_by(l, i, x, &[(by, n == 1)], header))
        }
        34 => match l.sheets[i].filter.is_some() && d.roll(2) == 0 {
            true => ("filter off".into(), e.filter_values(l, i, None)),
            false => {
                let x = list(d, l, i);
                (format!("filter on {}", x.a1()), e.filter_values(l, i, Some(x)))
            }
        },
        35..=37 => {
            let x = l.sheets[i].filter.as_ref().map(|g| g.range).or(l.sheets[i].tables.first().map(|t| t.range));
            match x {
                None => return "nothing to filter".into(),
                Some(x) => {
                    let by = x.c0 + d.roll((x.c1 - x.c0 + 1) as usize) as u32;
                    let what = match d.roll(4) {
                        0 => None,
                        1 => Some(Criterion::Conditions { y: false, list: vec![Condition { op: Comparison::Greater, value: "10".into() }] }),
                        2 => Some(Criterion::Top { top: true, percent: false, n: 3. }),
                        _ => Some(Criterion::Values(["norte", "uva", "sur", "ana"].iter().map(|x| x.to_string()).collect())),
                    };
                    let said = format!("filter {} by {what:?}", crate::letters(by));
                    (said, if l.sheets[i].filter.is_some() { e.filter_by(l, i, by, what, None) } else { e.filter_table(l, i, 0, by, what) })
                }
            }
        }
        38 => (format!("merge {}", q.a1()), e.merge(l, i, q)),
        39..=42 => {
            let v = match d.roll(9) {
                0 => vec![Restyle::Bold(true)],
                1 => vec![Restyle::Fill(Some(0xFFFF00))],
                2 => vec![Restyle::Format("0.00".into())],
                3 => vec![Restyle::Format("dd/mm/yyyy".into())],
                4 => vec![Restyle::Borders([Some(true); 4])],
                5 => vec![Restyle::Color(Some(0xFF0000)), Restyle::Italic(true)],
                6 => vec![Restyle::Clear],
                7 => vec![Restyle::Fit(true), Restyle::HAlign(crate::styles::HAlign::Center)],
                _ => vec![Restyle::Size(14.)],
            };
            let q = match d.roll(8) {
                0 => Range { f0: 0, f1: crate::MAX_ROWS - 1, ..q },
                1 => Range { c0: 0, c1: crate::MAX_COLS - 1, ..q },
                _ => q,
            };
            (format!("style {} {v:?}", q.a1()), e.style(l, i, q, &|_, _| v.clone()))
        }
        43 => (format!("width of {}", crate::letters(c)), e.width(l, i, c, c, 40. + 30. * n as f32)),
        44 => (format!("height of {}", f + 1), e.height(l, i, f, f, 15. + 9. * n as f32)),
        45 => {
            let name = d.one(&["Enero", "Resumen 2", "Año 2026", "L'hiver", "A1", "Ventas"]);
            (format!("rename {name}"), e.rename(l, i, name))
        }
        46 => {
            let to = d.roll(l.sheets.len());
            (format!("move sheet to {to}"), e.move_sheet(l, i, to))
        }
        47 if l.sheets.len() < 6 => ("copy sheet".into(), e.copy_sheet(l, i).map(drop)),
        48 if l.sheets.len() > 2 => ("remove sheet".into(), e.remove_sheet(l, i)),
        49 if l.sheets.len() < 6 => ("add sheet".into(), e.add_sheet(l, i).map(drop)),
        50 => {
            // The sum of what is above.
            let from = (0..f).rev().take_while(|x| matches!(cell_value(l, &l.sheets[i], *x, c), crate::eval::Value::Num(_))).last();
            match from {
                None => return "nothing to sum".into(),
                Some(a) => (format!("sum in {}", Range::single(f, c).a1()), e.write(l, i, vec![(f, c, format!("=SUMA({})", Range { f0: a, c0: c, f1: f - 1, c1: c }.a1()))])),
            }
        }
        51 => {
            let x = list(d, l, i);
            if x.c1 < x.c0 + 2 || x.f1 < x.f0 + 2 {
                return "no list".into();
            }
            if d.roll(3) == 0 {
                ("remove subtotals".into(), e.remove_subtotals(l, i, x).map(drop))
            } else {
                (format!("subtotals of {}", x.a1()), e.subtotals(l, i, &Subtotals { range: x, by: x.c0 + 1, function: 9, columns: vec![x.c1], sort: true, breaks: false, more: vec![] }).map(drop))
            }
        }
        52 => (format!("group rows from {}", f + 1), e.group(l, i, true, f, f + n as u32, d.roll(4) > 0)),
        53 => (format!("outline level {n}"), e.outline_level(l, i, true, n as u8)),
        54 => {
            let show = d.roll(2) == 0;
            let rows = d.roll(3) > 0;
            let a = if rows { f } else { c };
            (format!("show {show} rows {rows} from {}", a + 1), e.show_rows(l, i, rows, &[(a, a + 1)], show))
        }
        55 => {
            let p = search::Pattern::new(d.one(&["Norte", "a", "1", "Uva"]), search::Options::default()).unwrap();
            let v = l.find_pattern(&l.sheets[i], &p, &Default::default());
            let h = &l.sheets[i];
            let v: Vec<_> = v.into_iter().filter(|(f, c)| h.formula(*f, *c).is_none()).map(|(f, c)| (f, c, l.edit_text(h, f, c).replace("Norte", "Sur").replace('a', "o").replace('1', "22"))).collect();
            (format!("replace {}", v.len()), e.write(l, i, v))
        }
        56 => match d.roll(4) {
            0 => ("comment off".into(), e.set_comment(l, i, (f, c), None)),
            // A thread, or another answer in the one that is there.
            1 => {
                use crate::threads::Talk;
                let what = match l.sheets[i].threads.get(&(f, c)) {
                    Some(t) if n == 1 => Talk::Done(!t.done),
                    Some(_) => Talk::Reply(format!("Respuesta {n}")),
                    None => Talk::New(format!("Hilo {n}")),
                };
                (format!("{what:?} in {}", Range::single(f, c).a1()), e.talk(l, i, (f, c), d.one(&["Ana", "Luis"]), what))
            }
            _ => (format!("comment in {}", Range::single(f, c).a1()), e.set_comment(l, i, (f, c), Some(format!("Nota {n}\nde dos líneas")))),
        },
        57 => {
            let v = Validation { class: Class::List, f1: "\"uno,dos\"".into(), dropdown: true, blank: true, ..Default::default() };
            (format!("validate {}", q.a1()), e.validate(l, i, q, Some(v).filter(|_| n > 1)))
        }
        58 => {
            let mut v: Vec<_> = l.sheets[i].conditional.iter().map(|x| NewRule { ranges: x.ranges.clone(), source: RuleSource::Equals(x.order) }).collect();
            let x = Definition { kind: "expression".into(), formulas: vec![format!("{}>5", Range::single(q.f0, q.c0).a1())], ..Default::default() };
            v.push(NewRule { ranges: vec![q], source: RuleSource::New(x, Some(Format { fill: Some(0x00FF00), ..Default::default() })) });
            (format!("rule on {}", q.a1()), e.conditional(l, i, v))
        }
        59 => match d.roll(3) {
            0 => (format!("chart of {}", q.a1()), e.insert_chart(l, i, q, d.roll(3)).map(drop)),
            1 => (format!("duplicates of {}", q.a1()), e.remove_duplicates(l, i, q, &[q.c0], n > 1).map(drop)),
            _ => {
                let side = [Side::Down, Side::Right][d.roll(2)];
                (format!("fill side {side:?} {}", q.a1()), e.fill_side(l, i, q, side))
            }
        },
        60 | 61 => {
            let ids: Vec<u32> = l.changes.iter().flat_map(|t| t.list.iter().map(|x| x.id)).collect();
            let accept = n > 1;
            match ids.is_empty() {
                true => return "no changes".into(),
                false if d.roll(3) == 0 => (format!("all changes {accept}"), e.decide_all(l, accept).map(drop)),
                false => {
                    let id = ids[d.roll(ids.len())];
                    (format!("change {id} {accept}"), e.decide(l, &[id], accept).map(drop))
                }
            }
        }
        62 => match d.roll(3) {
            0 => ("show all rows".into(), e.show_all_rows(l, i)),
            _ => {
                let x = list(d, l, i);
                (format!("advanced filter on {}", x.a1()), e.advanced_filter(l, i, x, None, Destination::InPlace, true).map(drop))
            }
        },
        _ => return "nothing".into(),
    };
    format!("in {i}, {said}{}", done.err().map(|x| format!(": NOT, {x}")).unwrap_or_default())
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kept {
    Xlsx,
    Ods,
}
/// Everything that there is to see, said so that it does not depend on how the file says it.
fn seen(l: &Workbook, kept: Kept) -> Seen {
    let mut m = Seen::new();
    for n in l.names.iter().filter(|n| !n.name.ends_with("_FilterDatabase")) {
        m.insert(format!("name {} of {:?}", n.name, n.sheet), n.formula.clone());
    }
    let ranges = |v: &[Range]| {
        // However they are cut: runs of rows with the same columns.
        let mut out: Vec<Range> = vec![];
        for f in 0..70 {
            let mut c = 0;
            while c < 18 {
                let from = c;
                while c < 18 && v.iter().any(|x| x.contains(f, c)) {
                    c += 1;
                }
                if c > from {
                    match out.iter_mut().find(|x| x.f1 + 1 == f && (x.c0, x.c1) == (from, c - 1)) {
                        Some(x) => x.f1 = f,
                        None => out.push(Range { f0: f, f1: f, c0: from, c1: c - 1 }),
                    }
                }
                c += 1;
            }
        }
        out.iter().map(|x| x.a1()).collect::<Vec<_>>().join(" ")
    };
    for (i, h) in l.sheets.iter().enumerate() {
        let mut put = |k: String, v: String| {
            m.insert(format!("{i} {k}"), v);
        };
        put("sheet".into(), format!("{} hidden {} frozen {:?} color {:?} protected {}", h.name, h.hidden, h.frozen, h.tab_color, h.protected));
        for (f, c) in (0..70).flat_map(|f| (0..18).map(move |c| (f, c))) {
            let a = Range::single(f, c).a1();
            if !h.no_value.contains(&(f, c)) {
                // Minus nothing is nothing.
                let v = match cell_value(l, h, f, c) {
                    crate::eval::Value::Num(x) => crate::eval::Value::Num(x + 0.),
                    v => v,
                };
                if !matches!(v, crate::eval::Value::Empty) {
                    put(format!("value {a}"), format!("{v:?}"));
                    put(format!("text {a}"), l.visible(h, f, c));
                }
            }
            if let Some(x) = h.formula(f, c) {
                put(format!("formula {a}"), x);
            }
            if let Some(x) = h.arrays.at(f, c) {
                put(format!("array {a}"), format!("{} {:?}", x.range.a1(), x.fill));
            }
            let k = h.style(f, c);
            let (s, g) = (l.styles.style(k), l.styles.style(0));
            let look = |s: &crate::styles::Style, k| {
                format!("{:?} {:?} {:?} {} {:?}", l.styles.font(s), s.fill, l.styles.border(s), l.styles.format(k).code(), (s.h, s.v, s.wrap_text, s.spread, s.shrink, s.indent, s.rotation, s.unlocked, s.hidden))
            };
            let x = look(s, k);
            // OpenDocument gives those under others the look of the one that is seen.
            let under = h.merged_at(f, c).is_some_and(|m| (m.f0, m.c0) != (f, c));
            // Nor is that of a pivot table the one of its cells.
            let under = under || h.pivots.iter().any(|x| x.contains(f, c));
            if x != look(g, 0) && !(under && kept == Kept::Ods) {
                put(format!("look {a}"), x);
            }
        }
        for f in 0..70 {
            let t = h.height.size(f);
            if t == 0. {
                put(format!("height {}", f + 1), "hidden".into());
            } else if h.fixed_heights.binary_search(&f).is_ok() {
                put(format!("height {}", f + 1), format!("{t:.0}"));
            }
            if h.outline.axis(true).level(f) > 0 {
                put(format!("level {}", f + 1), h.outline.axis(true).level(f).to_string());
            }
        }
        for c in 0..18 {
            put(format!("width {}", crate::letters(c)), format!("{:.0}", h.width.size(c)));
        }
        for x in &h.merged {
            put(format!("merged {}", x.a1()), String::new());
        }
        for (n, x) in h.conditional.iter().enumerate() {
            let look = x.dxf.map(|k| format!("{:?}", l.styles.dxf[k]));
            // In OpenDocument the first one that is met is the only one, and it is said so.
            let def = crate::rules::Definition { stop: x.def.stop && kept == Kept::Xlsx, ..x.def.clone() };
            put(format!("rule {n:02}"), format!("{} {def:?} {look:?}", ranges(&x.ranges)));
        }
        for x in &h.validations {
            put(format!("validation {}", ranges(&x.ranges)), format!("{:?}", Validation { ranges: vec![], order: None, ..x.clone() }));
        }
        // OpenDocument has them in the text of the cell.
        for x in h.links.iter().filter(|x| kept == Kept::Xlsx || h.cell(x.range.f0, x.range.c0).is_some_and(|c| c.kind != crate::Kind::Blank) && !h.no_value.contains(&(x.range.f0, x.range.c0))) {
            put(format!("link {}", x.range.a1()), x.target.clone());
        }
        for (p, t) in &h.comments {
            // OpenDocument has only notes: one with all that was said.
            let t = h.threads.get(p).filter(|_| kept != Kept::Xlsx).map_or(t.clone(), |t| t.as_note());
            put(format!("comment {}", Range::single(p.0, p.1).a1()), t);
        }
        for (n, o) in h.objects.iter().enumerate() {
            let at = crate::objects::bbox(h, &o.anchor).map(|x| x.round());
            put(format!("object {n}"), match &o.content {
                Content::Chart(g) => {
                    let g = l.refreshed_chart(g, i);
                    let v: Vec<_> = g.series().map(|s| format!("{:?}", (&s.name, &s.refs))).collect();
                    format!("chart {v:?}")
                }
                _ => String::new(),
            });
            // What is hidden is as wide as nothing there and not here.
            if kept == Kept::Xlsx || (0..70).all(|f| h.height.size(f) > 0.) && (0..18).all(|c| h.width.size(c) > 0.) {
                put(format!("place {n}"), format!("{at:?}"));
            }
        }
        for t in &h.tables {
            put(format!("table {}", t.name), format!("{} {:?} {:?} {:?} {:?}", t.range.a1(), t.columns, t.totals_row, t.calculated, t.filter));
        }
        if let Some(g) = &h.filter {
            put("filter".into(), format!("{} {:?} {:?}", g.range.a1(), g.criteria, g.any));
        }
        put("pivots".into(), h.pivots.iter().map(|x| x.a1()).collect::<Vec<_>>().join(" "));
        put("print".into(), format!("{:?} {:.0?} {:?} {:?} {:?}", h.print.fit, h.print.margin, h.print.header, h.print.footer, h.print.breaks));
    }
    if kept == Kept::Ods {
        // OpenDocument says these in another way, and they are the same.
        for (k, v) in m.iter_mut() {
            if k.contains(" look ") || k.contains(" rule ") {
                *v = v.replace("color: Some(0)", "color: None").replace("filter: None, fill: ", "").replace("spread: false", "");
                if let Some(at) = v.find("Dxf { filter: Some(") {
                    let end = at + v[at..].find("fill: ").unwrap_or(0);
                    v.replace_range(at..end + 6, "Dxf { ");
                }
                if let Some(at) = v.find(", bar: ") {
                    let end = v.rfind(" } ").unwrap_or(v.len());
                    v.replace_range(at..end.max(at), "");
                }
            } else if k.contains(" object ") || k.starts_with("name ") {
                *v = v.replace('\'', "");
                // A range of one cell is that cell.
                for a in ["$A$", "$B$", "$C$", "$D$"].iter().flat_map(|c| (1..40).map(move |f| format!("{c}{f}"))) {
                    *v = v.replace(&format!("{a}:{a}\""), &format!("{a}\"")).replace(&format!("{a}:{a}\\"), &format!("{a}\\"));
                }
            }
            // Nor which sheet a reference that is lost was of.
            while let Some(at) = v.find("!#REF!") {
                let quoted = v[..at].strip_suffix('\'').and_then(|x| { let mut n = x.len(); loop { n = x[..n].rfind('\'')?; if !x[..n].ends_with('\'') { break Some(n) } n -= 1; } });
                let from = quoted.unwrap_or_else(|| v[..at].rfind(|c: char| !c.is_alphanumeric() && c != '_' && c != ' ' && c != '\'').map_or(0, |x| x + 1));
                v.replace_range(from..at + 1, "");
            }
            *v = v.replace("Some(\"#REF!\")", "None");
        }
        // A time goes with thousandths of a second.
        for (k, v) in m.iter_mut() {
            if let Some(n) = v.strip_prefix("Num(").and_then(|x| x.strip_suffix(')')?.parse::<f64>().ok()).filter(|_| k.contains(" value ")) {
                *v = format!("Num({})", (n * 1e7).round() / 1e7);
            }
            if k.contains(" object ") && (v.contains("None") || v.contains("REF!")) {
                *v = "chart without its cells".into();
            }
        }
        m.retain(|k, v| !(k.contains(" formula ") && (v == "NA()" || v.starts_with('#') && !v.contains(|c: char| "+-*,(".contains(c)))));
        m.retain(|k, _| !k.ends_with("_xlnm.Print_Titles"));
    }
    m
}
fn differ(a: &Seen, b: &Seen, what: &str) -> Result<(), String> {
    let mut v = vec![];
    for k in a.keys().chain(b.keys().filter(|k| !a.contains_key(*k))) {
        // A measure in millimetres is not that of the pixels.
        let close = |a: &String, b: &String| {
            let v = |x: &String| x.trim_matches(['[', ']']).split(", ").map(|x| x.parse().unwrap()).collect::<Vec<f64>>();
            v(a).iter().zip(v(b)).all(|(x, y)| (x - y).abs() <= 4.)
        };
        if a.get(k) != b.get(k) && !(k.contains(" place ") && a.get(k).zip(b.get(k)).is_some_and(|(a, b)| close(a, b))) {
            let (x, y) = (a.get(k).map_or("nothing", |x| x), b.get(k).map_or("nothing", |x| x));
            // Only where they part.
            let from = x.bytes().zip(y.bytes()).take_while(|(x, y)| x == y).count().saturating_sub(40);
            let cut = |t: &str| String::from_utf8_lossy(&t.as_bytes()[from.min(t.len())..t.len().min(from + 160)]).into_owned();
            v.push(format!("{k}: {} -> {}", cut(x), cut(y)));
        }
    }
    if v.is_empty() {
        return Ok(());
    }
    Err(format!("{what}: {} differences\n{}", v.len(), v.iter().take(8).cloned().collect::<Vec<_>>().join("\n")))
}
fn near(a: &(String, String), b: &(String, String), what: &str) -> Result<(), String> {
    for (a, b) in [(&a.0, &b.0), (&a.1, &b.1)] {
        for (x, y) in a.lines().zip(b.lines()) {
            if x != y {
                let k = x.bytes().zip(y.bytes()).take_while(|(x, y)| x == y).count().saturating_sub(80);
                let cut = |t: &str| String::from_utf8_lossy(&t.as_bytes()[k..t.len().min(k + 220)]).into_owned();
                return Err(format!("{what}\n{}\n{}", cut(x), cut(y)));
            }
        }
        if a.lines().count() != b.lines().count() {
            let odd = a.lines().chain(b.lines()).find(|x| !a.lines().any(|y| y == *x) || !b.lines().any(|y| y == *x));
            return Err(format!("{what}: another number of lines\n{odd:?}"));
        }
    }
    Ok(())
}

pub(crate) struct Chain {
    pub book: u64,
    pub steps: Vec<u64>,
    pub record: bool,
}
impl Chain {
    pub(crate) fn new(seed: u64, most: usize) -> Chain {
        let mut d = Dice(seed.wrapping_mul(104_729) + 7);
        let n = 5 + d.roll(most.max(6) - 5);
        Chain { book: seed % 40, steps: (0..n).map(|_| d.roll(1 << 30) as u64).collect(), record: d.roll(4) == 0 }
    }
    /// The workbook after its steps, and what each of them was.
    pub(crate) fn play(&self, said: &mut Vec<String>) -> (Workbook, Editor) {
        let (mut l, mut e) = open(&book(self.book));
        if self.record {
            e.record_changes(&mut l, true).unwrap();
        }
        for s in &self.steps {
            said.push("a step that did not end".into());
            let x = step(&mut Dice(*s), &mut l, &mut e);
            *said.last_mut().unwrap() = x;
        }
        (l, e)
    }
    fn judge(&self, said: &mut Vec<String>) -> Result<(), String> {
        let first = inside(&open(&book(self.book)).0);
        let (mut l, mut e) = self.play(said);
        let last = inside(&l);
        let tag = |t: &str| t.to_string();
        while e.undo(&mut l, false).is_some() {}
        // Recording is not a step.
        near(&first, &inside(&l), "undo")?;
        while e.undo(&mut l, true).is_some() {}
        near(&last, &inside(&l), "redo")?;
        // What is saved.
        let b = e.bytes(&l).map_err(|x| format!("not saved: {x}"))?;
        let now = seen(&l, Kept::Xlsx);
        let (mut back, mut again) = open(&b);
        differ(&now, &seen(&back, Kept::Xlsx), "xlsx")?;
        again.recalculate_all(&mut back).map_err(|x| format!("not computed: {x}"))?;
        differ(&now, &seen(&back, Kept::Xlsx), "computed again")?;
        let (x, _) = crate::for_ods_and(&b).map_err(|x| format!("not for ods: {x}"))?;
        let ods = odf::sheets::from_xlsx(x.as_ref().unwrap_or(&b)).map_err(|x| format!("no ods: {x}"))?;
        let x = odf::sheets::to_xlsx(&ods.bytes).map_err(|x| format!("ods not read: {x}"))?;
        let (back, _) = open(&x.bytes);
        let mut said = ods.warnings.join("; ");
        if !said.is_empty() {
            said.insert_str(0, ", which said: ");
        }
        let (mut was, mut is) = (seen(&l, Kept::Ods), seen(&back, Kept::Ods));
        if said.contains("dinámica") {
            was.retain(|k, _| !k.ends_with(" pivots"));
            is.retain(|k, _| !k.ends_with(" pivots") && !k.contains(" look "));
            was.retain(|k, _| !k.contains(" look "));
        }
        differ(&was, &is, &tag("ods")).map_err(|x| x + &said)
    }
    fn fails(&self) -> Option<(String, Vec<String>)> {
        let mut said = vec![];
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.judge(&mut said)));
        let x = match r {
            Ok(Ok(())) => return None,
            Ok(Err(x)) => x,
            Err(p) => format!("panic: {}", p.downcast_ref::<String>().cloned().or(p.downcast_ref::<&str>().map(|x| x.to_string())).unwrap_or_default()),
        };
        Some((x, said))
    }
    /// The same failure with as few steps as possible.
    fn cut_down(mut self) -> String {
        let (mut why, mut said) = self.fails().unwrap();
        let kind = |x: &str| x.split([':', '\n']).next().unwrap_or_default().to_string();
        let mut size = self.steps.len() / 2;
        while size > 0 {
            let mut at = 0;
            while at < self.steps.len() {
                let mut less = Chain { book: self.book, steps: self.steps.clone(), record: self.record };
                less.steps.drain(at..(at + size).min(less.steps.len()));
                match less.fails().filter(|x| kind(&x.0) == kind(&why)) {
                    Some(x) => ((why, said), self) = (x, less),
                    None => at += size,
                }
            }
            size /= 2;
        }
        if self.record {
            let plain = Chain { book: self.book, steps: self.steps.clone(), record: false };
            if let Some(x) = plain.fails().filter(|x| kind(&x.0) == kind(&why)) {
                ((why, said), self) = (x, plain);
            }
        }
        format!("book {}, steps {:?}, recording {}\n{}\n=> {why}", self.book, self.steps, self.record, said.join("\n"))
    }
}
fn of(n: &str, usual: u64) -> u64 {
    std::env::var(n).map_or(usual, |n| n.parse().unwrap())
}
#[test]
fn any_chain_of_edits() {
    let (from, until, most) = (of("FROM", 0), of("UNTIL", 40), of("STEPS", 40) as usize);
    let next = std::sync::atomic::AtomicU64::new(from);
    let bad = std::sync::Mutex::new(vec![]);
    // Many of them, to look for more, do not need the words of each one.
    let quiet = std::env::var_os("UNTIL").is_some();
    if quiet {
        std::panic::set_hook(Box::new(|_| {}));
    }
    std::thread::scope(|s| {
        for _ in 0..of("HANDS", 4) {
            s.spawn(|| loop {
                let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if seed >= until {
                    break;
                }
                let x = Chain::new(seed, most);
                if x.fails().is_some() {
                    bad.lock().unwrap().push((seed, x.cut_down()));
                }
            });
        }
    });
    if quiet {
        let _ = std::panic::take_hook();
    }
    let mut bad = bad.into_inner().unwrap();
    bad.sort();
    for (n, x) in &bad {
        println!("--- seed {n}: {x}\n");
    }
    assert!(bad.is_empty(), "{} of {} chains", bad.len(), until - from);
}
/// `CHAIN` as it is printed: `book;step,step;recording`. Says everything about it, and leaves in `BOOK`
/// the workbook it starts from and in `LAST` the one it ends in.
#[test]
#[ignore]
fn one_chain() {
    let x = std::env::var("CHAIN").unwrap();
    let v: Vec<&str> = x.split(';').collect();
    let c = Chain { book: v[0].parse().unwrap(), steps: v[1].split(',').filter_map(|x| x.trim().parse().ok()).collect(), record: v.get(2).is_some_and(|x| *x == "true") };
    let show = |l: &Workbook, what: &str| {
        println!("== {what}: {:?}", l.names);
        for h in &l.sheets {
            println!("-- {} {:?} {:?} tables {:?}", h.name, h.filter.as_ref().map(|g| g.range.a1()), h.merged.iter().map(|m| m.a1()).collect::<Vec<_>>(), h.tables.iter().map(|t| t.range.a1()).collect::<Vec<_>>());
            for f in 0..h.used.0.min(30) {
                let v: Vec<String> = (0..h.used.1.min(10)).map(|c| format!("{}{}", l.visible(h, f, c), h.formula(f, c).map_or(String::new(), |x| format!(" [={x}]")))).collect();
                println!("{:3}{} {}", f + 1, if h.height.size(f) == 0. { "h" } else { " " }, v.join(" | "));
            }
        }
    };
    show(&open(&book(c.book)).0, "before");
    if let Some(p) = std::env::var_os("BOOK") {
        std::fs::write(p, book(c.book)).unwrap();
    }
    let mut said = vec![];
    let (l, mut e) = c.play(&mut said);
    if let Some(p) = std::env::var_os("LAST") {
        std::fs::write(p, e.bytes(&l).unwrap()).unwrap();
    }
    show(&l, &said.join("\n"));
    println!("{:?}", c.fails().map(|x| x.0));
}

/// A count of cells that were removed says so. Without a result it showed its own formula, which in a
/// cell of several lines made the row nine times as tall once opened again, and the chart ended elsewhere.
#[test]
fn a_count_of_what_was_removed_under_a_chart() {
    let b = crate::blank::template("Uno").write().unwrap();
    let (mut l, mut e) = open(&b);
    e.add_sheet(&mut l, 0).unwrap();
    let other = l.sheets[1].name.clone();
    let formula = format!("=CONTAR.SI({other}!C2:C9;\">1\")&\" de \"&CONTARA({other}!C2:C9;{other}!D2:D9;{other}!E2:E9)");
    e.write(&mut l, 0, vec![(0, 0, "a".into()), (1, 0, "b".into()), (0, 1, "1".into()), (1, 1, "2".into()), (4, 0, formula)]).unwrap();
    e.insert_chart(&mut l, 0, r("A1:B2"), 0).unwrap();
    let (mut l, mut e) = open(&e.bytes(&l).unwrap());
    e.style(&mut l, 0, r("A5:A5"), &|_, _| vec![Restyle::Fit(true)]).unwrap();
    e.insert(&mut l, 1, Axis2::Columns, 2, -1).unwrap();
    assert_eq!(l.visible(&l.sheets[0], 4, 0), "#¡REF!");
    let back = open(&e.bytes(&l).unwrap()).0;
    crate::in_place::check(&l, &back, true);
    assert!(l.sheets[0].used.0 > 5);
    assert_eq!(l.sheets[0].used, back.sheets[0].used);
}
/// What SUMIF adds beyond the cells that it is told is also read.
#[test]
fn a_sum_with_fewer_cells_than_its_criteria_follows_them() {
    let mut l = Workbook::from_package(&mut crate::blank::template("H"), &mut |_| {}).unwrap();
    let mut e = Editor::from_package(crate::blank::template("H")).unwrap();
    let v = [(0, 0, "a"), (1, 0, "b"), (2, 0, "a"), (0, 1, "1"), (1, 1, "2"), (2, 1, "3"), (0, 3, "=SUMAR.SI(A1:A3;\"a\";B1)"), (1, 3, "=PROMEDIO.SI(H!A1:A3;SI(1;\"a\";0);H!$B$1:B2)*2"), (2, 3, "=SUMAR.SI(A:A;\"a\";B2)")];
    e.write(&mut l, 0, v.map(|x| (x.0, x.1, x.2.to_string())).to_vec()).unwrap();
    let shown = |l: &Workbook| [0, 1, 2].map(|f| l.visible(&l.sheets[0], f, 3));
    assert_eq!(shown(&l), ["4", "4", "2"]);
    e.write(&mut l, 0, vec![(2, 1, "9".into()), (3, 1, "5".into())]).unwrap();
    assert_eq!(shown(&l), ["10", "10", "7"]);
}

/// cargo test -p spreadsheet libreoffice_computes_the_same -- --ignored
/// What comes out of some chains, saved as ODS and computed again by LibreOffice.
#[test]
#[ignore]
fn libreoffice_computes_the_same() {
    use std::process::{Command, Stdio};
    let d = testdir::TempDir::new("any-edits-lo");
    std::fs::create_dir_all(d.join("profile/user")).unwrap();
    let always = ["OOXMLRecalcMode", "ODFRecalcMode"].map(|n| format!("<item oor:path=\"/org.openoffice.Office.Calc/Formula/Load\"><prop oor:name=\"{n}\" oor:op=\"fuse\"><value>0</value></prop></item>")).concat();
    std::fs::write(d.join("profile/user/registrymodifications.xcu"), format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<oor:items xmlns:oor=\"http://openoffice.org/2001/registry\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">{always}</oor:items>")).unwrap();
    let (from, until) = (of("FROM", 0), of("UNTIL", 40));
    let mut ours = vec![];
    let mut files = vec![];
    for seed in from..until {
        let (l, mut e) = Chain::new(seed, of("STEPS", 12) as usize).play(&mut vec![]);
        let b = e.bytes(&l).unwrap();
        let (x, _) = crate::for_ods_and(&b).unwrap();
        let f = d.join(format!("{seed}.ods"));
        std::fs::write(&f, odf::sheets::from_xlsx(x.as_ref().unwrap_or(&b)).unwrap().bytes).unwrap();
        ours.push((seed, l));
        files.push(f);
    }
    let done = Command::new("timeout")
        .args(["-k", "5", "240", "soffice", &format!("-env:UserInstallation=file://{}", d.join("profile").display()), "--headless", "--norestore", "--convert-to", "xlsx", "--outdir"])
        .arg(d.join("out"))
        .args(&files)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(done.success());
    let mut bad = vec![];
    let mut looked = 0;
    for (seed, l) in &ours {
        let (its, _) = open(&std::fs::read(d.join(format!("out/{seed}.xlsx"))).unwrap());
        for (h, g) in l.sheets.iter().zip(&its.sheets) {
            for (f, c) in (0..70).flat_map(|f| (0..18).map(move |c| (f, c))) {
                let Some(t) = h.formula(f, c).filter(|_| !h.no_value.contains(&(f, c))) else { continue };
                let (x, y) = (cell_value(l, h, f, c), cell_value(&its, g, f, c));
                use crate::eval::Value::*;
                let same = match (&x, &y) {
                    (Num(x), Num(y)) => (x - y).abs() <= 1e-9 * x.abs().max(1.),
                    (Error(_), Error(_)) => true,
                    (Empty, Txt(t)) | (Txt(t), Empty) => t.is_empty(),
                    // An empty cell inside an array is a zero to be found, as in Excel. There, it is not.
                    (_, Error(6)) | (Num(_), Txt(_)) if t.contains("CHOOSE({1,2}") => true,
                    // There, an array without room takes the place of what is in its way.
                    (Error(crate::eval::SPILL), _) => true,
                    _ => x == y,
                };
                looked += 1;
                if !same {
                    bad.push(format!("{seed} {}!{} ={t}: {x:?}, and there {y:?}", h.name, Range::single(f, c).a1()));
                }
            }
        }
    }
    assert!(bad.is_empty() && looked > 100, "{} of {looked}\n{}", bad.len(), bad.join("\n"));
}
