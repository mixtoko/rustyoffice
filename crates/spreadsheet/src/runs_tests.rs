//! Running sums, whose first formula is unlike the others, and cells dropped where long columns read them.
use super::{DONE, OFF};
use crate::edit::Editor;
use crate::eval::cell_value;
use crate::{Range, Workbook};

fn open(b: &[u8]) -> (Workbook, Editor) {
    let mut q = ooxml::Package::from_bytes(b.to_vec()).unwrap();
    let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    (l, Editor::from_package(q).unwrap())
}
fn seen(l: &Workbook) -> Vec<String> {
    let of = |i: usize| {
        let h = &l.sheets[i];
        (0..40).flat_map(move |f| (0..10).map(move |c| format!("{i} {f} {c} {:?} {:?} {}", h.formula(f, c), cell_value(l, h, f, c), h.no_value.contains(&(f, c)))))
    };
    (0..l.sheets.len()).flat_map(of).collect()
}
/// Units, a price that is looked up, the amount, its running sum, what there is of it, and a summary.
fn workbook(odd: &str) -> Vec<u8> {
    let (mut l, mut e) = open(&crate::blank::template("Uno").write().unwrap());
    e.add_sheet(&mut l, 1).unwrap();
    let mut v = vec![];
    for f in 1..=30u32 {
        let n = f + 1;
        let sum = if f == 1 { odd.to_string() } else { format!("=D{}+C{n}", n - 1) };
        v.extend([(f - 1, 0, (f * 7 % 11).to_string()), (f - 1, 1, format!("=A{f}*2")), (f - 1, 2, format!("=A{f}*B{f}")), (f, 3, sum), (f, 4, format!("=SI(D{n}>100;\"mucho\";\"poco\")"))]);
    }
    v.extend([(0, 3, "=G1".into()), (0, 6, "=SUMA(A1:A2)".into()), (1, 6, "=SUMA(D1:D31)".into()), (2, 6, "=G2+G1".into()), (3, 6, "=CONTAR.SI(E1:E31;\"mucho\")".into()), (4, 6, "=G5".into())]);
    e.write(&mut l, 0, v).unwrap();
    let name = l.sheets[0].name.clone();
    e.write(&mut l, 1, vec![(0, 0, format!("=SUMA({name}!C1:C30)")), (1, 0, format!("={name}!A1+A1"))]).unwrap();
    e.bytes(&l).unwrap()
}

#[test]
fn a_running_sum_is_computed_at_once() {
    let b = workbook("=C1+C2");
    let (mut l, mut e) = open(&b);
    e.write(&mut l, 0, vec![(20, 9, "1".into())]).unwrap();
    DONE.set(0);
    e.write(&mut l, 0, vec![(0, 0, "50".into())]).unwrap();
    // Its first formula has changed, and it needs none of the column.
    assert!(DONE.get() >= 1, "the running sum goes one by one");
}

#[test]
fn the_first_ones_apart_give_the_same() {
    let r = |s: &str| Range::read(s).unwrap();
    // The first formula may also read the end of its own column, or nothing that can be computed.
    for odd in ["=C1+C2", "=D1", "=D31", "=G2", "=NADA(C1)", "=C1/0", "=INDIRECTO(\"A1\")", "=ALEATORIO()*0+A1"] {
        let b = workbook(odd);
        type Act = fn(&mut Editor, &mut Workbook, Range, Range) -> Result<(), String>;
        let write: Act = |e, l, a, _| e.write(l, 0, vec![(a.f0, a.c0, "50".into())]);
        let drag: Act = |e, l, a, z| e.drag_cells(l, 0, a, z, false).map(drop);
        let copy: Act = |e, l, a, z| e.drag_cells(l, 0, a, z, true).map(drop);
        let fill: Act = |e, l, a, z| e.fill_in(l, 0, a, z);
        let delete: Act = |e, l, a, _| e.remove_cells(l, 0, a, crate::edit::Axis2::Rows);
        let acts = [
            (write, r("A1"), r("A1")),
            (write, r("C2"), r("C2")),
            (write, r("D2"), r("D2")),
            (drag, r("A1:A3"), r("I11:I13")),
            (drag, r("A1"), r("A3")),
            (drag, r("I1"), r("A1")),
            (drag, r("D2:D4"), r("I11:I13")),
            (drag, r("C1:C30"), r("H1:H30")),
            (copy, r("A4"), r("A1")),
            (fill, r("A1:A2"), r("A1:A30")),
            (fill, r("D3"), r("D3:D31")),
            (delete, r("A1"), r("A1")),
        ];
        for (k, (act, from, to)) in acts.into_iter().enumerate() {
            let at = format!("{odd} {k}");
            let ((mut l, mut e), (mut l2, mut e2)) = (open(&b), open(&b));
            // The first edit reads who depends on whom.
            for (l, e) in [(&mut l, &mut e), (&mut l2, &mut e2)] {
                e.write(l, 0, vec![(35, 9, "1".into())]).unwrap();
            }
            let was = seen(&l);
            act(&mut e, &mut l, from, to).unwrap();
            OFF.set(true);
            act(&mut e2, &mut l2, from, to).unwrap();
            OFF.set(false);
            let now = seen(&l);
            assert_eq!(now, seen(&l2), "{at}");
            assert_eq!(seen(&open(&e.bytes(&l).unwrap()).0), now, "saved, {at}");
            e.undo(&mut l, false);
            assert_eq!(seen(&l), was, "undone, {at}");
            e.undo(&mut l, true);
            assert_eq!(seen(&l), now, "done again, {at}");
        }
    }
}

/// Each drop read the sheets again, and after some of them in a big one no more could be done: "the file is too big".
#[test]
fn cells_are_dropped_as_many_times_as_wanted() {
    let mut q = ooxml::Package::from_bytes(workbook("=C1+C2")).unwrap();
    let mut n = 1u32;
    let noise: Vec<u8> = (0..1 << 20).map(|_| { n = n.wrapping_mul(1664525).wrapping_add(1013904223); (n >> 24) as u8 }).collect();
    q.set("xl/noise.bin", noise);
    let (mut l, mut e) = open(&q.write().unwrap());
    while e.package.part("xl/noise.bin").is_ok() {}
    let r = |s: &str| Range::read(s).unwrap();
    e.drag_cells(&mut l, 0, r("A1:A3"), r("I11:I13"), false).unwrap();
    // What there is around the rows is known from then on.
    let part = e.parts[0].clone();
    assert_eq!(e.package.noted(&part), Some(0));
    // With something that follows the cells it is looked at again.
    e.merge(&mut l, 0, r("H1:I1")).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    q.changes.clear();
    let (mut l, mut e) = open(&q.write().unwrap());
    e.drag_cells(&mut l, 0, r("H1:I1"), r("H3:I3"), false).unwrap();
    assert_eq!(l.sheets[0].merged, [r("H3:I3")]);
}
