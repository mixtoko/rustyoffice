//! Filters with more conditions than anyone writes, of damaged or hostile files.
use super::*;

/// In well under what it took: from one to twenty seconds.
fn quick<T>(what: &str, f: impl FnOnce() -> T) -> T {
    let t = testdir::CpuTimer::start();
    let r = f();
    assert!(t.elapsed().as_millis() < 700, "{what}: {:?}", t.elapsed());
    r
}
/// An ODS with a filter.
fn ods(filter: &str) -> Vec<u8> {
    let c = format!("<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\"><office:body><office:spreadsheet><table:table table:name=\"H\"><table:table-row><table:table-cell office:value-type=\"string\"><text:p>a</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell office:value-type=\"float\" office:value=\"1\"/></table:table-row></table:table><table:database-ranges><table:database-range table:name=\"__Anonymous_Sheet_DB__0\" table:target-range-address=\"H.A1:H.Z9\" table:display-filter-buttons=\"true\"><table:filter>{filter}</table:filter></table:database-range></table:database-ranges></office:spreadsheet></office:body></office:document-content>");
    let mut q = ooxml::Package::from_bytes(crate::sheets::from_xlsx(&spreadsheet::blank::template("H").write().unwrap()).unwrap().bytes).unwrap();
    q.set("content.xml", c.into_bytes());
    q.write().unwrap()
}
fn condition(col: usize, v: usize) -> String {
    format!("<table:filter-condition table:field-number=\"{col}\" table:value=\"{v}\" table:operator=\">\"/>")
}

fn and(n: usize, col: &dyn Fn(usize) -> usize) -> String {
    format!("<table:filter-and>{}</table:filter-and>", (0..n).map(|k| condition(col(k), k)).collect::<String>())
}
fn or(v: &[String]) -> String {
    format!("<table:filter-or>{}</table:filter-or>", v.concat())
}
fn sheet_of(b: &[u8]) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part("xl/worksheets/sheet1.xml").unwrap()).unwrap()
}

#[test]
fn thousands_of_conditions_of_an_ods() {
    const N: usize = 4_000;
    // Twice the same ones, and another branch: compared one by one, they are millions.
    for col in [|_| 0, |k| k % 26, |k| k] as [fn(usize) -> usize; 3] {
        let a = ods(&or(&[and(N, &col), and(N, &col), and(1, &|_| 1)]));
        let o = quick("branches", || to_xlsx(&a).unwrap());
        assert!(o.warnings.is_empty() && sheet_of(&o.bytes).matches("<customFilter ").count() == 2 * N + 1, "{:?}", o.warnings);
    }
    // A few bytes that say many: branches inside others, and long ones in each combination.
    let two = or(&[condition(0, 1), condition(1, 2)]);
    let long = or(&[and(N, &|k| k), condition(1, 1)]);
    for filter in [two.repeat(7), two.repeat(5) + &long, format!("{}{two}{}", "<table:filter-and>".repeat(18), "</table:filter-and>".repeat(18)), or(&vec![condition(0, 1); 65])] {
        let o = quick("combinations", || to_xlsx(&ods(&filter)).unwrap());
        let s = sheet_of(&o.bytes);
        assert_eq!(o.warnings, [TOO_MANY_CONDITIONS]);
        assert!(s.contains("<autoFilter ref=\"A1:Z9\"/>") && !s.contains(ooxml::FILTER_ANY), "{s}");
    }
    // As many as there can be.
    let o = to_xlsx(&ods(&two.repeat(6))).unwrap();
    assert!(o.warnings.is_empty() && sheet_of(&o.bytes).matches("<autoFilter ").count() == 65);
}

#[test]
fn thousands_of_conditions_of_an_xlsx() {
    let save = |n: usize, two: bool, val: &str| {
        let one = |k: usize| format!("<filterColumn colId=\"{k}\"><customFilters>{}</customFilters></filterColumn>", format!("<customFilter operator=\"greaterThan\" val=\"{val}\"/>").repeat(1 + two as usize));
        let mut q = spreadsheet::blank::template("H");
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        q.set("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", &format!("<sheetData/><autoFilter ref=\"A1:XFD9\">{}</autoFilter>", (0..n).map(one).collect::<String>())).into_bytes());
        let b = q.write().unwrap();
        let o = quick("saved", || from_xlsx(&b).unwrap());
        let c = String::from_utf8(ooxml::Package::from_bytes(o.bytes).unwrap().part("content.xml").unwrap()).unwrap();
        (c.matches("<table:filter-condition ").count(), o.warnings)
    };
    assert_eq!(save(4_000, false, "5"), (4_000, vec![]));
    // Six columns with two alternatives are 64 branches of six; with seven they would lack some.
    assert_eq!(save(6, true, "5"), (384, vec![]));
    assert_eq!(save(7, true, "5"), (0, vec![TOO_MANY_CONDITIONS.to_string()]));
    assert_eq!(save(4_000, true, "5").0, 0);
    // Long ones, in all the branches.
    assert_eq!(save(6, true, &"x".repeat(50_000)).0, 0);
}
