use super::*;
use crate::pivot::tests::workbook;
use crate::pivot::{compute, Data, Function};
use crate::{edit::Editor, Of, Range, Target};
use ooxml::Package;

const BANK: &[&str] = &["Fecha;Zona;Importe", "05/11/2024;Norte;10", "20/12/2024;Sur;20", "03/01/2025;Norte;30", "31/03/2025;Sur;40", "01/04/2025;Norte;50", "07/01/2024;Sur;60"];

fn def(columns: &str) -> Definition {
    let mut d = Definition::fresh(0, Range::read(columns).unwrap());
    d.rows = vec![0];
    d.values = vec![Data::new(2, Function::Sum)];
    d
}
fn units(u: &[Unit]) -> BTreeSet<Unit> {
    u.iter().copied().collect()
}
fn reread(l: &Workbook, e: &mut Editor) -> (Workbook, Editor, Package) {
    let b = e.bytes(l).unwrap();
    testdir::package::check("pivot groups", &b);
    let mut q = Package::from_bytes(b.clone()).unwrap();
    let m = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    (m, Editor::from_package(Package::from_bytes(b).unwrap()).unwrap(), q)
}
/// What pivot table `k` shows, by rows.
fn shown(l: &Workbook, k: usize) -> Vec<String> {
    let h = &l.sheets[0];
    let r = h.pivots()[k];
    (r.f0..=r.f1).map(|f| (r.c0..=r.c1).map(|c| l.visible(h, f, c).to_string()).collect::<Vec<_>>().join("|")).collect()
}
fn part(q: &mut Package, n: &str) -> String {
    String::from_utf8(q.part(n).unwrap()).unwrap()
}
const CACHE: &str = "xl/pivotCache/pivotCacheDefinition1.xml";
const TABLE: &str = "xl/pivotTables/pivotTable1.xml";

#[test]
fn by_years_and_months() {
    let (mut l, mut e) = workbook(BANK);
    let mut d = def("A1:C7");
    d.group_dates(&l, 0, &units(&[Unit::Months, Unit::Years, Unit::Quarters]), None, None, 1.).unwrap();
    assert_eq!((&d.rows, d.extra.iter().map(|x| x.name.as_str()).collect::<Vec<_>>()), (&vec![4, 3, 0], vec!["Trimestres", "Años"]));
    d.form.subtotal = false;
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 5)).unwrap();
    let all = ["Años|Trimestres|Fecha|Suma de Importe", "2024|T1|ene|60", "|T4|nov|10", "||dic|20", "2025|T1|ene|30", "||mar|40", "|T2|abr|50", "Total general|||210"];
    assert_eq!(shown(&l, 0), all);
    let (mut m, mut f, mut q) = reread(&l, &mut e);
    let cache = part(&mut q, CACHE);
    assert!(cache.contains("<cacheFields count=\"5\"><cacheField name=\"Fecha\" numFmtId=\"14\"><sharedItems containsSemiMixedTypes=\"0\" containsNonDate=\"0\" containsDate=\"1\" containsString=\"0\" minDate=\"2024-01-07T00:00:00\" maxDate=\"2025-04-02T00:00:00\" count=\"6\"><d v=\"2024-01-07T00:00:00\"/>"), "{cache}");
    assert!(cache.contains("<fieldGroup par=\"4\" base=\"0\"><rangePr groupBy=\"months\" startDate=\"2024-01-07T00:00:00\" endDate=\"2025-04-02T00:00:00\"/><groupItems count=\"14\"><s v=\"&lt;07/01/2024\"/><s v=\"ene\"/>"), "{cache}");
    assert!(cache.contains("<cacheField name=\"Años\" numFmtId=\"0\" databaseField=\"0\"><fieldGroup base=\"0\"><rangePr groupBy=\"years\" startDate=\"2024-01-07T00:00:00\" endDate=\"2025-04-02T00:00:00\"/><groupItems count=\"4\"><s v=\"&lt;07/01/2024\"/><s v=\"2024\"/><s v=\"2025\"/><s v=\"&gt;02/04/2025\"/></groupItems></fieldGroup></cacheField></cacheFields>"), "{cache}");
    let table = part(&mut q, TABLE);
    assert!(table.contains("<pivotFields count=\"5\">") && table.contains("<items count=\"14\"><item x=\"0\"/>") && table.contains("<rowFields count=\"3\"><field x=\"4\"/><field x=\"3\"/><field x=\"0\"/></rowFields>"), "{table}");
    // What was saved is the same, and follows its data: another year, and an earlier start.
    assert_eq!(f.read_pivot(&m, 0, 0).unwrap(), d);
    f.write(&mut m, 0, vec![(1, 0, "09/09/2023".into())]).unwrap();
    f.refresh_pivot(&mut m, 0, 0).unwrap();
    assert_eq!(shown(&m, 0)[1..3], ["2023|T3|sep|10", "2024|T1|ene|60"]);
    let (m, mut f, _) = reread(&m, &mut f);
    assert_eq!(f.read_pivot(&m, 0, 0).unwrap(), d);
}

/// The groups follow their column when another one is put before it, and when it goes.
#[test]
fn a_column_before_the_grouped_one() {
    let (mut l, mut e) = workbook(BANK);
    let mut d = def("A1:C7");
    d.group_dates(&l, 0, &units(&[Unit::Months, Unit::Years]), None, None, 1.).unwrap();
    let price = d.set_calculated(&l, None, "Doble", "=Importe*2", ooxml::regional::current()).unwrap();
    d.values.push(Data::new(price, Function::Sum));
    d.hidden.insert(3, ["2024".to_string()].into());
    e.create_pivot(&mut l, &d, Target::NewSheet).unwrap();
    let seen = |l: &Workbook| {
        let (h, r) = (&l.sheets[1], l.sheets[1].pivots[0]);
        (r.f0..=r.f1).map(|f| (r.c0..=r.c1).map(|c| l.visible(h, f, c).to_string()).collect::<Vec<_>>().join("|")).collect::<Vec<_>>()
    };
    let before = seen(&l);
    e.insert(&mut l, 0, crate::edit::Axis2::Columns, 1, 1).unwrap();
    e.write(&mut l, 0, vec![(0, 1, "Nota".into())]).unwrap();
    let now = e.read_pivot(&l, 1, 0).unwrap();
    assert_eq!((&now.rows, now.values.iter().map(|v| v.field).collect::<Vec<_>>()), (&vec![4, 0], vec![3, 5]));
    e.refresh_pivot(&mut l, 1, 0).unwrap();
    assert_eq!(seen(&l), before);
    let (mut m, mut f, _) = reread(&l, &mut e);
    assert_eq!(f.read_pivot(&m, 1, 0).unwrap(), now);
    f.write(&mut m, 0, vec![(3, 3, "1030".into())]).unwrap();
    f.refresh_pivot(&mut m, 1, 0).unwrap();
    assert_eq!(seen(&m).last().unwrap(), "Total general||1120|2240");
}

#[test]
fn change_undo_and_ungroup() {
    let (mut l, mut e) = workbook(BANK);
    let plain = def("A1:C7");
    e.create_pivot(&mut l, &plain, Target::Cell(0, 0, 5)).unwrap();
    let before = shown(&l, 0);
    let mut d = plain.clone();
    d.group_dates(&l, 0, &units(&[Unit::Months, Unit::Years]), None, None, 1.).unwrap();
    d.hidden.insert(3, ["2024".to_string()].into());
    e.change_pivot(&mut l, 0, 0, &d).unwrap();
    assert_eq!(shown(&l, 0), ["Años|Fecha|Suma de Importe", "2025|ene|30", "|mar|40", "|abr|50", "2025 Total||120", "Total general||120"]);
    e.undo(&mut l, false).unwrap();
    assert_eq!((shown(&l, 0), e.read_pivot(&l, 0, 0).unwrap()), (before.clone(), plain.clone()));
    // Again, now by quarters as well: the year keeps its place and what it hides.
    d.group_dates(&l, 0, &units(&[Unit::Quarters, Unit::Years]), None, None, 1.).unwrap();
    assert_eq!((&d.rows, d.extra.len(), d.hidden.len()), (&vec![3, 0], 1, 1));
    e.change_pivot(&mut l, 0, 0, &d).unwrap();
    let (mut m, mut f, _) = reread(&l, &mut e);
    assert_eq!((f.read_pivot(&m, 0, 0).unwrap(), shown(&m, 0)[1..3].to_vec()), (d.clone(), vec!["2025|T1|70".to_string(), "|T2|50".into()]));
    f.toggle_pivot_item(&mut m, 0, 1, 5).unwrap();
    assert_eq!(shown(&m, 0)[1..], ["2025||120", "Total general||120"]);
    let mut d = f.read_pivot(&m, 0, 0).unwrap();
    d.ungroup(&m, 3);
    assert_eq!(d, plain);
    f.change_pivot(&mut m, 0, 0, &d).unwrap();
    assert_eq!(shown(&m, 0), before);
    let (m, mut f, mut q) = reread(&m, &mut f);
    assert!(!part(&mut q, CACHE).contains("fieldGroup"));
    assert_eq!(f.read_pivot(&m, 0, 0).unwrap(), plain);
}

#[test]
fn bounds_and_blanks() {
    let (mut l, mut e) = workbook(&["Fecha;Zona;Importe", "05/11/2024;Norte;10", ";Sur;20", "03/01/2025;Norte;30", "31/03/2025;Sur;40"]);
    let mut d = def("A1:C5");
    d.group_dates(&l, 0, &units(&[Unit::Months]), None, None, 1.).unwrap();
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 5)).unwrap();
    assert_eq!(shown(&l, 0)[1..], ["(vacío)|20", "ene|30", "mar|40", "nov|10", "Total general|100"]);
    let names: Vec<String> = crate::pivot::items(&l, &d, 0).iter().map(Item::text).collect();
    assert_eq!(names, ["(vacío)", "ene", "mar", "nov"]);
    d.hidden.insert(0, [String::new()].into());
    e.change_pivot(&mut l, 0, 0, &d).unwrap();
    let (mut m, mut f, _) = reread(&l, &mut e);
    assert_eq!((f.read_pivot(&m, 0, 0).unwrap(), shown(&m, 0)[1].as_str()), (d.clone(), "ene|30"));
    // With bounds, what is out of them is in a group of its own.
    let day = |y, m, d| ooxml::format::series(y, m, d, false);
    d.group_dates(&l, 0, &units(&[Unit::Days]), day(2025, 1, 1), day(2025, 1, 31), 7.).unwrap();
    f.change_pivot(&mut m, 0, 0, &d).unwrap();
    assert_eq!(shown(&m, 0)[1..], ["<01/01/2025|30", "01/01/2025 - 07/01/2025|30", ">31/01/2025|40", "Total general|100"]);
    let (m, mut f, mut q) = reread(&m, &mut f);
    assert!(part(&mut q, CACHE).contains("<rangePr autoStart=\"0\" autoEnd=\"0\" groupBy=\"days\" startDate=\"2025-01-01T00:00:00\" endDate=\"2025-01-31T00:00:00\" groupInterval=\"7\"/>"));
    assert_eq!(f.read_pivot(&m, 0, 0).unwrap(), d);
}

#[test]
fn numbers_by_intervals() {
    let (mut l, mut e) = workbook(&["Edad;Zona;Uds", "18;N;1", "25;N;2", "30;S;3", "61;S;4", "70;N;5"]);
    let mut d = def("A1:C6");
    d.group_numbers(&l, 0, Some(20.), Some(60.), 20.).unwrap();
    d.columns = vec![1];
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 5)).unwrap();
    assert_eq!(shown(&l, 0)[1..], ["Edad|N|S|Total general", "<20|1||1", "20-39|2|3|5", ">60|5|4|9", "Total general|8|7|15"]);
    let (m, mut f, mut q) = reread(&l, &mut e);
    let cache = part(&mut q, CACHE);
    assert!(cache.contains("<fieldGroup base=\"0\"><rangePr autoStart=\"0\" autoEnd=\"0\" startNum=\"20\" endNum=\"60\" groupInterval=\"20\"/><groupItems count=\"4\"><s v=\"&lt;20\"/><s v=\"20-39\"/><s v=\"40-60\"/><s v=\"&gt;60\"/></groupItems></fieldGroup>"), "{cache}");
    assert_eq!(f.read_pivot(&m, 0, 0).unwrap(), d);
    for (a, b, step) in [(None, None, 0.), (None, None, -5.), (None, None, f64::NAN), (None, None, 1e-9), (Some(9.), Some(1.), 1.)] {
        let was = d.clone();
        assert!(d.group_numbers(&l, 0, a, b, step).is_err() && d == was, "{a:?} {b:?} {step}");
    }
    assert!(d.group_numbers(&l, 1, None, None, 1.).is_err());
    // A text that comes later is told, and nothing is lost.
    e.write(&mut l, 0, vec![(1, 0, "dieciocho".into())]).unwrap();
    assert!(e.refresh_pivot(&mut l, 0, 0).unwrap_err().contains("textos"));
    assert_eq!(shown(&l, 0)[2], "<20|1||1");
}

#[test]
fn with_a_timeline_and_slicers() {
    let (mut l, mut e) = workbook(BANK);
    e.create_pivot(&mut l, &def("A1:C7"), Target::Cell(0, 0, 5)).unwrap();
    e.insert_timelines(&mut l, 0, 0, &[0]).unwrap();
    let span = (ooxml::format::series(2025, 1, 1, false).unwrap() as i64, ooxml::format::series(2025, 3, 31, false).unwrap() as i64);
    e.choose_span(&mut l, 0, 0, Some(span), false).unwrap();
    // Grouping keeps the span.
    let mut d = e.read_pivot(&l, 0, 0).unwrap();
    d.group_dates(&l, 0, &units(&[Unit::Months, Unit::Years]), None, None, 1.).unwrap();
    d.form.subtotal = false;
    e.change_pivot(&mut l, 0, 0, &d).unwrap();
    assert_eq!(shown(&l, 0)[1..], ["2025|ene|30", "|mar|40", "Total general||70"]);
    let time = |l: &Workbook| l.slicer(0, 0).unwrap().time.clone().unwrap().span;
    assert_eq!(time(&l), Some(span));
    // A slicer of the years, and another of the months: those without data go last.
    assert_eq!(e.insert_slicers(&mut l, &Of::Pivot { sheet: 0, pivot: 0, fields: vec![3, 0] }).unwrap().1, [1, 2]);
    let buttons = |l: &Workbook, o: usize| -> Vec<String> { l.slicer_entries(l.slicer(0, o).unwrap()).0.iter().filter(|x| x.data).map(|x| format!("{}{}", if x.selected { "*" } else { "" }, x.text)).collect() };
    assert_eq!((buttons(&l, 1), buttons(&l, 2)), (vec!["*2025".to_string()], vec!["*ene".to_string(), "*mar".into()]));
    e.choose_slicer(&mut l, 0, 2, 1, false).unwrap();
    assert_eq!((shown(&l, 0)[1..].to_vec(), buttons(&l, 2)), (vec!["2025|mar|40".to_string(), "Total general||40".into()], vec!["ene".into(), "*mar".into()]));
    let (mut m, mut f, mut q) = reread(&l, &mut e);
    assert_eq!((shown(&m, 0), buttons(&m, 1), buttons(&m, 2), time(&m)), (shown(&l, 0), buttons(&l, 1), buttons(&l, 2), Some(span)));
    let (a, b) = (f.read_pivot(&m, 0, 0).unwrap(), e.read_pivot(&l, 0, 0).unwrap());
    assert_eq!(a, b);
    let cache = part(&mut q, "xl/slicerCaches/slicerCache2.xml");
    assert!(cache.contains("<i x=\"3\" s=\"1\"/>") && cache.contains("<i x=\"1\"/>") && cache.contains("count=\"14\""), "{cache}");
    // The slicers of groups are of them: they cannot go while there is one.
    let mut d = a.clone();
    d.ungroup(&m, 0);
    assert!(f.change_pivot(&mut m, 0, 0, &d).unwrap_err().contains("segmentación"));
    // Everything again, and other data.
    f.clear_slicer(&mut m, 0, 2).unwrap();
    f.write(&mut m, 0, vec![(1, 0, "02/02/2025".into())]).unwrap();
    f.refresh_pivot(&mut m, 0, 0).unwrap();
    assert_eq!(shown(&m, 0)[1..], ["2025|ene|30", "|feb|10", "|mar|40", "Total general||80"]);
    f.clear_slicer(&mut m, 0, 0).unwrap();
    assert_eq!(shown(&m, 0).last().unwrap(), "Total general||210");
    let (m2, mut f2, _) = reread(&m, &mut f);
    assert_eq!((shown(&m2, 0), f2.read_pivot(&m2, 0, 0).unwrap().between.len()), (shown(&m, 0), 0));
}

/// Two tables of the same cache: the groups of one do not change the other.
#[test]
fn a_shared_cache() {
    let (mut l, mut e) = workbook(BANK);
    e.create_pivot(&mut l, &def("A1:C7"), Target::Cell(0, 0, 5)).unwrap();
    e.create_pivot(&mut l, &def("A1:C7"), Target::Cell(0, 20, 5)).unwrap();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let rels = "xl/pivotTables/_rels/pivotTable2.xml.rels";
    let r = part(&mut q, rels).replace("pivotCacheDefinition2", "pivotCacheDefinition1");
    q.set(rels, r.into_bytes());
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.insert_slicers(&mut l, &Of::Pivot { sheet: 0, pivot: 0, fields: vec![1] }).unwrap();
    let other = shown(&l, 1);
    let mut d = e.read_pivot(&l, 0, 0).unwrap();
    d.group_dates(&l, 0, &units(&[Unit::Years]), None, None, 1.).unwrap();
    e.change_pivot(&mut l, 0, 0, &d).unwrap();
    assert_eq!(shown(&l, 0)[1..], ["2024|90", "2025|120", "Total general|210"]);
    let zone = l.slicer_entries(l.slicer(0, 0).unwrap()).0.iter().position(|x| x.text == "Sur").unwrap();
    e.choose_slicer(&mut l, 0, 0, zone, false).unwrap();
    let (mut m, mut f, _) = reread(&l, &mut e);
    assert_eq!((shown(&m, 0)[1..].to_vec(), f.read_pivot(&m, 0, 1).unwrap()), (vec!["2024|80".to_string(), "2025|40".into(), "Total general|120".into()], def("A1:C7")));
    f.refresh_pivot(&mut m, 0, 1).unwrap();
    assert_eq!(shown(&m, 1), other);
}

/// Two tables of the same cache, with a column put in, taken away or moved: refreshing one leaves the other as it
/// was, and it can be refreshed too. With a slicer it is right or it is refused, but the numbers are not others.
#[test]
fn a_shared_cache_whose_columns_move() {
    let shown = |l: &Workbook, k: usize| {
        let (h, r) = (&l.sheets[k + 1], l.sheets[k + 1].pivots[0]);
        (r.f0..=r.f1).map(|f| (r.c0..=r.c1).map(|c| l.visible(h, f, c).to_string()).collect::<Vec<_>>().join("|")).collect::<Vec<_>>()
    };
    for slicer in [None, Some(0), Some(1)] {
        for (at, n) in [(0, 1), (1, 1), (2, 1), (3, 1), (0, 2)] {
            for first in [0, 1] {
                let (mut l, mut e) = workbook(BANK);
                let mut by_zone = def("A1:C7");
                by_zone.rows = vec![1];
                e.create_pivot(&mut l, &def("A1:C7"), Target::NewSheet).unwrap();
                e.create_pivot(&mut l, &by_zone, Target::NewSheet).unwrap();
                let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
                let rels = "xl/pivotTables/_rels/pivotTable2.xml.rels";
                let r = part(&mut q, rels).replace("pivotCacheDefinition2", "pivotCacheDefinition1");
                q.set(rels, r.into_bytes());
                let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
                let mut e = Editor::from_package(q).unwrap();
                if let Some(pivot) = slicer {
                    e.insert_slicers(&mut l, &Of::Pivot { sheet: pivot + 1, pivot: 0, fields: vec![1] }).unwrap();
                }
                let was = [shown(&l, 0), shown(&l, 1)];
                e.insert(&mut l, 0, crate::edit::Axis2::Columns, at, n).unwrap();
                let titles: Vec<_> = (at..at + n as u32).map(|c| (0, c, format!("Nueva{c}"))).collect();
                e.write(&mut l, 0, titles).unwrap();
                for k in [first, 1 - first, first] {
                    let done = e.refresh_pivot(&mut l, k + 1, 0);
                    assert!(done.is_ok() || slicer.is_some(), "{slicer:?} {at} {n} {k}: {done:?}");
                    assert_eq!([shown(&l, 0), shown(&l, 1)], was, "{slicer:?} {at} {n} {k}");
                    let (mut m, mut f, _) = reread(&l, &mut e);
                    for j in [0, 1] {
                        let again = f.refresh_pivot(&mut m, j + 1, 0);
                        assert!(again.is_ok() || slicer.is_some(), "{slicer:?} {at} {n} {k}, read again {j}: {again:?}");
                    }
                    assert_eq!([shown(&m, 0), shown(&m, 1)], was, "{slicer:?} {at} {n} {k}, read again");
                }
            }
        }
    }
}

/// Groups made by hand, that a file brings.
#[test]
fn groups_by_hand() {
    let (l, _) = workbook(&["Ciudad;N", "Roma;1", "Oslo;2", "Turín;25"]);
    let mut d = Definition::fresh(0, Range::read("A1:B4").unwrap());
    let of: BTreeMap<String, String> = [("roma", "Italia"), ("turín", "Italia")].map(|x| (x.0.into(), x.1.into())).into();
    d.extra.push(Extra { name: "Ciudad2".into(), base: 0, by: By::Names(of) });
    d.rows = vec![2, 0];
    d.values = vec![Data::new(1, Function::Sum)];
    let mut e = Editor::new(crate::blank::template("Datos").write().unwrap(), false).unwrap();
    let mut l2 = l.clone();
    let mut e2 = workbook(&["Ciudad;N", "Roma;1", "Oslo;2", "Turín;25"]).1;
    let _ = &mut e;
    e2.create_pivot(&mut l2, &d, Target::Cell(0, 0, 5)).unwrap();
    let all = ["Ciudad2|Ciudad|Suma de N", "Italia|Roma|1", "|Turín|25", "Italia Total||26", "Oslo|Oslo|2", "Oslo Total||2", "Total general||28"];
    assert_eq!(shown(&l2, 0), all);
    let (mut m, mut f, mut q) = reread(&l2, &mut e2);
    let cache = part(&mut q, CACHE);
    assert!(cache.contains("<fieldGroup par=\"2\"/>") && cache.contains("<fieldGroup base=\"0\"><discretePr count=\"3\"><x v=\"1\"/><x v=\"0\"/><x v=\"0\"/></discretePr><groupItems count=\"2\"><s v=\"Italia\"/><s v=\"Oslo\"/></groupItems></fieldGroup>"), "{cache}");
    assert_eq!(f.read_pivot(&m, 0, 0).unwrap(), d);
    f.refresh_pivot(&mut m, 0, 0).unwrap();
    assert_eq!(shown(&m, 0), all);
    d.ungroup(&m, 2);
    assert_eq!((d.rows, d.extra.len()), (vec![0], 0));
}

/// Whatever a file says of its groups, they are understood or left alone.
#[test]
fn broken_groups() {
    let (mut l, mut e) = workbook(BANK);
    let mut d = def("A1:C7");
    d.group_dates(&l, 0, &units(&[Unit::Days, Unit::Years]), None, None, 1.).unwrap();
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 5)).unwrap();
    let b = e.bytes(&l).unwrap();
    for (a, z) in [
        ("base=\"0\"", "base=\"3\""),
        ("base=\"0\"", "base=\"4000000000\""),
        ("groupBy=\"years\"", "groupBy=\"eons\""),
        ("groupBy=\"years\"", "groupInterval=\"0\""),
        ("groupBy=\"years\"", "groupInterval=\"1e-300\" startNum=\"0\" endNum=\"1e300\" autoStart=\"0\" autoEnd=\"0\""),
        ("startDate=\"2024-01-07T00:00:00\"", "autoStart=\"0\" startDate=\"9999-99-99T00:00:00\""),
        ("startDate=\"2024-01-07T00:00:00\"", "autoStart=\"0\" startDate=\"9999-12-31T00:00:00\""),
        ("<s v=\"2024\"/>", ""),
        ("databaseField=\"0\"", ""),
        ("<rangePr", "<discretePr"),
    ] {
        let mut q = Package::from_bytes(b.clone()).unwrap();
        let t = part(&mut q, CACHE).replace(a, z);
        q.set(CACHE, t.into_bytes());
        let mut m = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut f = Editor::from_package(q).unwrap();
        if let Ok(d) = f.read_pivot(&m, 0, 0) {
            let _ = compute(&m, &d);
            let _ = f.refresh_pivot(&mut m, 0, 0);
            let _ = f.change_pivot(&mut m, 0, 0, &d);
            let _ = f.insert_slicers(&mut m, &Of::Pivot { sheet: 0, pivot: 0, fields: vec![0, 1] });
        }
        let _ = f.bytes(&m).unwrap();
    }
}

/// `GRUPOS=dir cargo test -p spreadsheet groups_for_other_apps -- --ignored`: tables in groups of
/// several kinds, one in each file, to open them with other programs. LibreOffice shares the
/// groups between all the tables of the same data.
#[test]
#[ignore]
fn groups_for_other_apps() {
    let mut rows = vec!["Fecha;Zona;Importe;Edad".to_string()];
    for i in 0..200u32 {
        let x = i.wrapping_mul(2_654_435_761) % 1009;
        rows.push(format!("{};{};{};{}", 45_000 + x, ["Norte", "Sur", "Este"][(x % 3) as usize], x % 97 + 1, x % 73 + 18));
    }
    let make = |name: &str, change: &dyn Fn(&Workbook, &mut Definition), span: bool| {
        let (mut l, mut e) = workbook(&rows.iter().map(|s| s.as_str()).collect::<Vec<_>>());
        e.style(&mut l, 0, Range::read("A2:A201").unwrap(), &|_, _| vec![crate::Restyle::Format("dd/mm/yyyy".into())]).unwrap();
        let mut d = def("A1:D201");
        change(&l, &mut d);
        e.create_pivot(&mut l, &d, Target::Cell(0, 0, 6)).unwrap();
        if span {
            e.insert_timelines(&mut l, 0, 0, &[0]).unwrap();
            e.choose_span(&mut l, 0, 0, Some((45_292, 45_382)), false).unwrap();
        }
        std::fs::write(std::path::Path::new(&std::env::var("GRUPOS").unwrap()).join(format!("{name}.xlsx")), e.bytes(&l).unwrap()).unwrap();
    };
    let all = [Unit::Years, Unit::Quarters, Unit::Months];
    make("units", &|l, d| d.group_dates(l, 0, &units(&all), None, None, 1.).unwrap(), false);
    make("hidden", &|l, d| {
        d.group_dates(l, 0, &units(&all), None, None, 1.).unwrap();
        d.hidden.insert(d.width() + 1, ["2024".to_string()].into());
        d.hidden.insert(0, ["ene".to_string()].into());
    }, false);
    make("days", &|l, d| {
        d.group_dates(l, 0, &units(&[Unit::Days]), Some(45_100.), Some(45_500.), 30.).unwrap();
        d.columns = vec![1];
    }, false);
    make("ages", &|l, d| {
        d.group_numbers(l, 3, Some(20.), Some(80.), 10.).unwrap();
        d.rows = vec![3];
        d.hidden.insert(3, [">80".to_string()].into());
    }, false);
    make("auto", &|l, d| {
        d.group_numbers(l, 3, None, None, 25.).unwrap();
        d.rows = vec![3];
    }, false);
    make("span", &|_, d| d.rows = vec![1], true);
    make("span_page", &|_, d| (d.rows, d.filters) = (vec![1], vec![0]), true);
    make("span_groups", &|l, d| d.group_dates(l, 0, &units(&all), None, None, 1.).unwrap(), true);
}

/// The cache of a table by years, with those fields after its own.
fn with_fields(b: &[u8], more: &str) -> Package {
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    let t = part(&mut q, CACHE).replace("</cacheFields>", &format!("{more}</cacheFields>"));
    q.set(CACHE, t.into_bytes());
    q
}
fn chain(from: usize, n: usize) -> String {
    let one = |f: usize| format!("<cacheField name=\"g{f}\" numFmtId=\"0\" databaseField=\"0\"><fieldGroup base=\"{}\"><discretePr count=\"1\"><x v=\"0\"/></discretePr><groupItems count=\"1\"><s v=\"a\"/></groupItems></fieldGroup></cacheField>", f - 1);
    (from..from + n).map(one).collect()
}

/// Groups over groups over groups, as deep as a file likes.
#[test]
fn long_chains_of_groups() {
    let (mut l, mut e) = workbook(&["Zona;N;C", "a;1;a"]);
    let mut d = def("A1:C2");
    d.values[0].field = 1;
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 5)).unwrap();
    // With a slicer the table is read on opening the file.
    e.insert_slicers(&mut l, &Of::Pivot { sheet: 0, pivot: 0, fields: vec![0] }).unwrap();
    let b = e.bytes(&l).unwrap();
    for (n, fine) in [(15usize, true), (17, false), (2_000, false), (50_000, false)] {
        // The first one is over the zones.
        let first = chain(1, 1).replace("g1", "g3");
        let t = testdir::CpuTimer::start();
        let mut q = with_fields(&b, &(first + &chain(4, n - 1)));
        let mut m = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut f = Editor::from_package(q).unwrap();
        let r = f.read_pivot(&m, 0, 0);
        assert_eq!(r.is_ok(), fine, "{n}: {:?}", r.err());
        assert_eq!(f.refresh_pivot(&mut m, 0, 0).is_ok(), fine);
        assert!(t.elapsed().as_secs() < 10, "{n}: {:?}", t.elapsed());
    }
    // The same without a file.
    for k in 0..50_000 {
        d.extra.push(Extra { name: format!("g{k}"), base: if k == 0 { 0 } else { d.width() + k - 1 }, by: By::Names(BTreeMap::new()) });
    }
    d.rows = vec![d.width() + 49_999];
    let t = testdir::CpuTimer::start();
    assert!(compute(&l, &d).is_err() && e.change_pivot(&mut l, 0, 0, &d).is_err());
    assert!(!d.in_groups(1) && d.units(0).is_empty() && d.column(d.width() + 49_999) == usize::MAX);
    assert!(t.elapsed().as_secs() < 10, "{:?}", t.elapsed());
}

/// A thousand columns, each of them in a hundred thousand groups.
#[test]
fn too_many_groups_in_all() {
    let wide = |f: usize| (0..1000).map(|c| if f == 0 { format!("c{c}") } else { (f * 40_000).to_string() }).collect::<Vec<_>>().join(";");
    let rows: Vec<String> = (0..3).map(wide).collect();
    let (mut l, mut e) = workbook(&rows.iter().map(|s| s.as_str()).collect::<Vec<_>>());
    let d = def("A1:ALL3");
    e.create_pivot(&mut l, &d, Target::NewSheet).unwrap();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let shared = "<sharedItems containsSemiMixedTypes=\"0\" containsString=\"0\" containsNumber=\"1\" containsInteger=\"1\" minValue=\"40000\" maxValue=\"80000\" count=\"2\"><n v=\"40000\"/><n v=\"80000\"/></sharedItems>";
    let mut k = 0;
    let mut t = String::new();
    for x in part(&mut q, CACHE).split_inclusive("<sharedItems/>") {
        t += &x.replace("<sharedItems/>", &format!("{shared}<fieldGroup base=\"{}\"><rangePr autoStart=\"0\" autoEnd=\"0\" startNum=\"1\" endNum=\"99999\" groupInterval=\"1\"/><groupItems count=\"1\"><s v=\"x\"/></groupItems></fieldGroup>", k + 1));
        k += 1;
    }
    assert!(k > 990, "{k}");
    q.set(CACHE, t.into_bytes());
    let mut m = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut f = Editor::from_package(q).unwrap();
    let t = testdir::CpuTimer::start();
    let d = f.read_pivot(&m, 1, 0).unwrap();
    assert!(d.grouped.len() > 990);
    assert!(compute(&m, &d).unwrap_err().contains("demasiados grupos"));
    assert!(f.refresh_pivot(&mut m, 1, 0).unwrap_err().contains("demasiados grupos"));
    // By hand, over a column of many items.
    let rows: Vec<String> = std::iter::once("a;b".to_string()).chain((0..20_000).map(|k| format!("t{k};1"))).collect();
    let (l, _) = workbook(&rows.iter().map(|s| s.as_str()).collect::<Vec<_>>());
    let mut d = def("A1:B20001");
    d.values[0].field = 1;
    d.extra = (0..900).map(|k| Extra { name: format!("g{k}"), base: 0, by: By::Names(BTreeMap::new()) }).collect();
    assert!(compute(&l, &d).unwrap_err().contains("demasiados grupos"));
    // Without a limit it is minutes; a busy machine takes ten seconds.
    assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
}

/// A slicer that names its table hundreds of times works on it once.
#[test]
fn the_same_table_many_times() {
    let (mut l, mut e) = workbook(&["Zona;N", "a;1", "b;2"]);
    let mut d = def("A1:B3");
    d.values[0].field = 1;
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 5)).unwrap();
    e.insert_slicers(&mut l, &Of::Pivot { sheet: 0, pivot: 0, fields: vec![0] }).unwrap();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let path = "xl/slicerCaches/slicerCache1.xml";
    let t = part(&mut q, path);
    let (a, z) = (t.find("<pivotTable ").unwrap(), t.find("</pivotTables>").unwrap());
    q.set(path, format!("{}{}{}", &t[..a], t[a..z].repeat(500), &t[z..]).into_bytes());
    let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let o = (0..l.sheets[0].objects.len()).find(|o| l.slicer(0, *o).is_some()).unwrap();
    assert!(matches!(&l.slicer(0, o).unwrap().source, crate::slicers::Source::Pivot { parts, .. } if parts.len() == 1));
}

/// Without groups, the subtotal of a day says the day, not its serial number.
#[test]
fn the_subtotal_of_a_date() {
    let (mut l, mut e) = workbook(BANK);
    let mut d = def("A1:C7");
    d.rows = vec![0, 1];
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 5)).unwrap();
    assert_eq!(shown(&l, 0)[1..4], ["07/01/2024|Sur|60", "07/01/2024 Total||60", "05/11/2024|Norte|10"]);
    let dated = d.dated(&l, 0);
    assert_eq!((d.item_shown(dated.as_ref(), 0, &super::super::Item::Num(45298.)), d.dated(&l, 1).is_none()), ("07/01/2024".into(), true));
}

/// The years of a pivot table are texts that nobody has to turn into numbers.
#[test]
fn the_years_are_not_numbers_kept_as_texts() {
    let (mut l, mut e) = workbook(BANK);
    let mut d = def("A1:C7");
    d.group_dates(&l, 0, &units(&[Unit::Months, Unit::Years]), None, None, 1.).unwrap();
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 5)).unwrap();
    e.write(&mut l, 0, vec![(20, 5, "'2024".into())]).unwrap();
    let says = |f: u32| l.sheets[0].cell(f, 5).is_some_and(|x| l.number_as_text(&l.sheets[0], f, x));
    assert_eq!((l.visible(&l.sheets[0], 1, 5), says(1), says(20)), ("2024".into(), false, true));
}
