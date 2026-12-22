//! A CSV or TSV whose first change was undone takes the next one like any other sheet, and is
//! saved with everything it had: in its own format, XLSX and ODS.
use ooxml::Package;
use spreadsheet::edit::{Axis2, Editor};
use spreadsheet::{csv, Workbook};

const FILE: &str = "zone;n;note\nSouth;2;a\nEast;7;b\nWest;5;c\n";

type Change = fn(&mut Editor, &mut Workbook);
/// What is done, and the file it leaves.
struct Case {
    name: &'static str,
    first: Change,
    /// Between undoing the first change and making the second.
    between: Change,
    second: Change,
    file: &'static str,
}
const INSERT_ROW: Change = |e, l| e.insert(l, 0, Axis2::Rows, 2, 1).unwrap();
const REMOVE_ROW: Change = |e, l| e.remove_rows(l, 0, 1, 1).unwrap();
const INSERT_COLUMN: Change = |e, l| e.insert(l, 0, Axis2::Columns, 1, 1).unwrap();
const REMOVE_COLUMN: Change = |e, l| e.insert(l, 0, Axis2::Columns, 2, -1).unwrap();
const NOTHING: Change = |_, _| ();
const TYPE: Change = |e, l| e.write(l, 0, vec![(3, 2, "typed".into())]).unwrap();
const CASES: [Case; 6] = [
    Case { name: "insert rows", first: INSERT_ROW, between: NOTHING, second: INSERT_ROW, file: "zone;n;note\nSouth;2;a\n;;\nEast;7;b\nWest;5;c\n" },
    Case { name: "remove rows", first: REMOVE_ROW, between: NOTHING, second: REMOVE_ROW, file: "zone;n;note\nEast;7;b\nWest;5;c\n" },
    Case { name: "insert a column and remove one", first: INSERT_COLUMN, between: NOTHING, second: REMOVE_COLUMN, file: "zone;n\nSouth;2\nEast;7\nWest;5\n" },
    Case { name: "type and insert a row", first: INSERT_ROW, between: TYPE, second: INSERT_ROW, file: "zone;n;note\nSouth;2;a\n;;\nEast;7;b\nWest;5;typed\n" },
    Case { name: "type and remove a row", first: REMOVE_ROW, between: TYPE, second: REMOVE_ROW, file: "zone;n;note\nEast;7;b\nWest;5;typed\n" },
    Case { name: "only undo", first: INSERT_ROW, between: NOTHING, second: NOTHING, file: FILE },
];

fn read(b: &[u8]) -> Workbook {
    Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap()
}
/// The cells as a file with `;`, to compare them with one.
fn cells(l: &Workbook, like: &str) -> String {
    let (h, columns) = (&l.sheets[0], like.lines().next().unwrap().split(';').count() as u32);
    // One more row and column than there should be: nothing may be left there.
    let rows = like.lines().count() as u32;
    assert!((0..=rows).all(|f| l.visible(h, f, columns).is_empty()) && (0..=columns).all(|c| l.visible(h, rows, c).is_empty()));
    (0..rows).map(|f| (0..columns).map(|c| l.visible(h, f, c)).collect::<Vec<_>>().join(";") + "\n").collect()
}
/// The sheet, its own file, the XLSX and the ODS all have what `file` says.
fn check(what: &str, e: &mut Editor, l: &Workbook, file: &str, sep: &str) {
    assert_eq!(cells(l, file), file, "{what}: on screen");
    assert_eq!(String::from_utf8(e.csv_bytes(l).unwrap()).unwrap(), file.replace(';', sep), "{what}: its own file");
    let xlsx = e.bytes(l).unwrap_or_else(|x| panic!("{what}: the XLSX is not saved: {x}"));
    assert_eq!(cells(&read(&xlsx), file), file, "{what}: XLSX");
    let ods = odf::sheets::from_xlsx(&xlsx).unwrap().bytes;
    assert_eq!(cells(&read(&odf::sheets::to_xlsx(&ods).unwrap().bytes), file), file, "{what}: ODS");
}

#[test]
fn a_change_after_undoing_the_first_one() {
    for (sep, tabs) in [(";", false), ("\t", true)] {
        for case in &CASES {
            let b = FILE.replace(';', sep);
            let mut l = csv::read_with(b.clone(), "a".into(), tabs);
            let mut e = Editor::from_csv(b.into_bytes(), tabs);
            e.to_excel(&mut l).unwrap();
            (case.first)(&mut e, &mut l);
            e.undo(&mut l, false).unwrap();
            (case.between)(&mut e, &mut l);
            (case.second)(&mut e, &mut l);
            let what = format!("{} ({})", case.name, if tabs { "TSV" } else { "CSV" });
            check(&what, &mut e, &l, case.file, sep);
            // Saving a workbook in between does not matter either.
            let mut steps = 0;
            while e.undo(&mut l, false).is_some() {
                steps += 1;
            }
            check(&format!("{what}, all undone"), &mut e, &l, FILE, sep);
            for _ in 0..steps {
                e.undo(&mut l, true).unwrap();
            }
            check(&format!("{what}, done again"), &mut e, &l, case.file, sep);
        }
    }
}
