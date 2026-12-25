//! Whatever can be opened can be saved in every format and opened again: long sheets, that go through
//! the threads and the pieces, and the most equal rows that are kept only once.
use ooxml::Package;
use spreadsheet::edit::Editor;
use spreadsheet::{csv, Workbook};

fn read(b: &[u8]) -> Workbook {
    let l = Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap();
    assert!(l.warnings.is_empty() && l.sheets.iter().all(|h| h.warnings.is_empty()), "{:?} {:?}", l.warnings, l.sheets[0].warnings);
    l
}
/// The workbook as a CSV, to compare it with one.
fn text(l: &Workbook) -> String {
    let h = &l.sheets[0];
    let mut o = String::new();
    for f in 0..h.used.0 {
        let line: Vec<_> = (0..h.used.1).map(|c| l.visible(h, f, c)).collect();
        o += &(line.join(";") + "\n");
    }
    o
}
/// The same in XLSX and in ODS, one made from the other and back.
fn goes_round(e: &mut Editor, l: &Workbook, file: &str) {
    let same = |l: &Workbook, what: &str| {
        let is = text(l);
        // Not all of it on the screen of whoever sees the failure.
        let at = is.lines().zip(file.lines()).position(|(a, b)| a != b);
        assert!(is == file, "{what}: {:?} {at:?} {:?}", l.sheets[0].used, at.map(|i| (is.lines().nth(i), file.lines().nth(i))));
    };
    assert!(e.csv_bytes(l).unwrap() == file.as_bytes(), "its own file");
    let xlsx = e.bytes(l).unwrap();
    same(&read(&xlsx), "XLSX");
    let ods = odf::sheets::from_xlsx(&xlsx).unwrap();
    assert!(ods.warnings.is_empty(), "{:?}", ods.warnings);
    let back = odf::sheets::to_xlsx(&ods.bytes).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    same(&read(&back.bytes), "ODS");
}
fn opened(file: &str) -> (Workbook, Editor) {
    let mut l = csv::read_with(file.to_string(), "a".into(), false);
    let mut e = Editor::from_csv(file.as_bytes().to_vec(), false);
    e.to_excel(&mut l).unwrap();
    (l, e)
}

#[test]
fn a_long_sheet() {
    let mut lines: Vec<String> = (0..60_000).map(|k| format!("name {};{};{},5;ñ & <{}>;{}", k % 7000, k * 37 % 100_003, k % 911, k % 13, k)).collect();
    let file = |v: &[String]| v.join("\n") + "\n";
    let (mut l, mut e) = opened(&file(&lines));
    goes_round(&mut e, &l, &file(&lines));
    // Changed, saved again and undone.
    e.write(&mut l, 0, vec![(30_000, 1, "typed".into()), (59_999, 4, "7".into())]).unwrap();
    let before = lines.clone();
    lines[30_000] = lines[30_000].replacen(&format!(";{};", 30_000 * 37 % 100_003), ";typed;", 1);
    lines[59_999] = lines[59_999].replace(";59999", ";7");
    goes_round(&mut e, &l, &file(&lines));
    e.undo(&mut l, false).unwrap();
    goes_round(&mut e, &l, &file(&before));
}

/// More copies than are read of rows written once.
#[test]
fn equal_rows() {
    let file = "1;2;3;4;5;6;7;8;9\n".repeat(200_000);
    let (l, mut e) = opened(&file);
    goes_round(&mut e, &l, &file);
}
