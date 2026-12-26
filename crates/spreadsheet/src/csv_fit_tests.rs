//! A CSV with more rows than a sheet, in as many sheets as it needs.
use super::*;

#[test]
fn what_does_not_fit_goes_on_in_other_sheets() {
    let text: String = (0..25).map(|i| format!("{i},\"n\"\"{i}\",{}.5\n", i * 2)).collect();
    let o = Options { sep: b',', point: true, ..detect(text.as_bytes()).0 };
    let stop = AtomicBool::new(false);
    FEW.set(10);
    let read = |fit| import_fitting(text.clone().into_bytes(), &o, "A list with a long name of its own", fit, &stop).unwrap();
    let (l, _) = read(Fit::Seen);
    assert!(l.sheets[0].truncated && l.sheets[0].used.0 == 10);
    let (l, e) = read(Fit::Keep);
    assert_eq!((l.sheets.len(), l.sheets[0].used.0, l.sheets[0].truncated, l.sheets[0].warnings.len()), (1, 10, false, 1));
    assert!(!e.was_csv() && !e.is_csv());
    let (mut l, mut e) = read(Fit::Sheets);
    FEW.set(MAX_ROWS);
    let names: Vec<_> = l.sheets.iter().map(|h| h.name.clone()).collect();
    assert_eq!(names[1..], ["A list with a long name  (2)", "A list with a long name  (3)"]);
    assert!(l.sheets.iter().all(|h| !h.truncated && h.warnings.is_empty()) && !e.is_modified());
    let all = |l: &Workbook| -> Vec<String> { l.sheets.iter().flat_map(|h| (0..h.used.0).map(|f| (0..3).map(|c| l.visible(h, f, c)).collect::<Vec<_>>().join("|"))).collect() };
    let whole = all(&l);
    assert_eq!((whole.len(), &*whole[0], &*whole[10], &*whole[24]), (25, "0|n\"0|0,5", "10|n\"10|20,5", "24|n\"24|48,5"));
    // It can be changed, undone and saved, and all of it is there.
    e.write(&mut l, 1, vec![(0, 0, "x".into())]).unwrap();
    e.undo(&mut l, false);
    assert_eq!(all(&l), whole);
    e.write(&mut l, 2, vec![(9, 0, "end".into())]).unwrap();
    let b = e.bytes(&l).unwrap();
    let again = Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
    assert_eq!(all(&again), all(&l));
    assert_eq!(again.sheets[2].used.0, 10);
}
