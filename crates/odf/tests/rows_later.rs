//! Rows and columns that come and go are written in the workbook when it is saved: the ODS that comes
//! out has to be the one of writing them after each change.
use spreadsheet::edit::{Axis2, Editor};
use spreadsheet::{Range, Restyle, Workbook};

fn open(b: Vec<u8>) -> (Workbook, Editor) {
    (Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap(), Editor::new(b, false).unwrap())
}
fn book() -> Vec<u8> {
    let (mut l, mut e) = open(spreadsheet::blank::template("Uno").write().unwrap());
    e.add_sheet(&mut l, 0).unwrap();
    e.rename(&mut l, 1, "Dos").unwrap();
    for i in 0..2 {
        let v = (0..14).flat_map(|f| (0..5).map(move |c| (f, c, match c {
            3 => format!("=A{}*2+SUM(Uno!B1:B{})", f + 1, f + 2),
            4 if f % 3 == 0 => format!("=Dos!A{}&\"x\"", f + 3),
            4 => "texto & más".into(),
            _ => (f * 7 + c).to_string(),
        })));
        e.write(&mut l, i, v.collect()).unwrap();
        e.style(&mut l, i, Range { f0: 3, c0: 1, f1: 6, c1: 3 }, &|_, _| vec![Restyle::Bold(true)]).unwrap();
        e.merge(&mut l, i, Range { f0: 15, c0: 0, f1: 16, c1: 1 }).unwrap();
    }
    e.bytes(&l).unwrap()
}
fn parts(b: &[u8]) -> std::collections::BTreeMap<String, String> {
    let b = spreadsheet::for_ods(b).unwrap().unwrap_or(b.to_vec());
    let mut q = ooxml::Package::from_bytes(odf::sheets::from_xlsx(&b).unwrap().bytes.to_vec()).unwrap();
    let names: Vec<String> = q.names().map(String::from).collect();
    names.into_iter().map(|n| (String::from_utf8_lossy(&q.part(&n).unwrap()).replace("><", ">\n<"), n)).map(|(x, n)| (n, x)).collect()
}

#[test]
fn the_ods_is_the_one_of_writing_each_change() {
    let b = book();
    for seed in 0..40u64 {
        let mut x = seed.wrapping_mul(7919) + 5;
        let mut roll = |n: u64| {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (x >> 33) % n
        };
        let (mut l, mut e) = open(b.clone());
        let mut each = b.clone();
        let mut said = vec![];
        for _ in 0..6 {
            let (k, i, at) = (roll(5), roll(2) as usize, roll(12) as u32);
            let n = [1, 2, -1, -2][roll(4) as usize];
            said.push((k, i, at, n));
            let change = |l: &mut Workbook, e: &mut Editor| match k {
                0 | 1 => e.insert(l, i, Axis2::Rows, at, n),
                2 => e.insert(l, i, Axis2::Columns, at % 5, n),
                3 => e.rename(l, i, ["Tres", "Con espacio", "L'altra"][at as usize % 3]),
                _ => e.write(l, i, vec![(at, at % 6, "=A2+1".into())]),
            };
            let (mut l2, mut e2) = open(each);
            assert_eq!(change(&mut l, &mut e), change(&mut l2, &mut e2), "seed {seed}, {said:?}");
            each = e2.bytes(&l2).unwrap();
        }
        let (each, once) = (parts(&each), parts(&e.bytes(&l).unwrap()));
        assert_eq!(each.len(), once.len());
        for (a, b) in each.iter().zip(&once) {
            assert_eq!(a.0, b.0);
            if let Some((x, y)) = a.1.lines().zip(b.1.lines()).find(|(x, y)| x != y) {
                panic!("seed {seed}, {}, {said:?}\n{x}\n{y}", a.0);
            }
            assert_eq!(a.1, b.1, "seed {seed}, {}", a.0);
        }
    }
}
