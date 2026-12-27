use super::*;
use crate::pivot::tests::workbook;
use crate::Restyle;

fn column(l: &Workbook, c: u32) -> Vec<String> {
    (0..l.sheets[0].used.0).map(|f| l.visible(&l.sheets[0], f, c)).collect()
}
const ALL: Range = Range { f0: 0, c0: 0, f1: crate::MAX_ROWS - 1, c1: crate::MAX_COLS - 1 };

#[test]
fn spaces_that_are_too_many() {
    for (t, o) in [("  uno   dos ", "uno dos"), ("uno\u{a0}\u{a0}dos\u{a0}", "uno dos"), ("a\u{200b}b", "ab"), ("uno \n  dos\t x", "uno\ndos x"), ("   ", ""), ("1\u{a0}234", "1 234")] {
        assert_eq!(without_spaces(t).as_deref(), Some(o), "{t:?}");
    }
    for t in ["uno dos", "", "a\n\nb", "ñ"] {
        assert_eq!(without_spaces(t), None);
    }
    let (mut l, mut e) = workbook(&["' Ana  Ruiz ;=\"  a\";5", "'\u{a0};Eva;' 7 "]);
    assert_eq!(e.trim_texts(&mut l, 0, &[ALL]).unwrap(), 3);
    assert_eq!((column(&l, 0), column(&l, 1), column(&l, 2)), (vec!["Ana Ruiz".into(), "".into()], vec!["  a".into(), "Eva".into()], vec!["5".into(), "7".into()]));
    // What was a text goes on being one.
    assert!(matches!(l.sheets[0].cell(1, 2).unwrap().kind, Kind::SharedStr | Kind::Inline));
    assert_eq!(e.trim_texts(&mut l, 0, &[ALL]).unwrap(), 0);
    e.undo(&mut l, false).unwrap();
    assert_eq!(column(&l, 0)[0], " Ana  Ruiz ");
}
#[test]
fn letters_of_several_formats_go_with_their_words() {
    let (mut l, mut e) = workbook(&["x"]);
    let mut r = crate::rich::Rich::new("  uno   dos  ", e.cell_letters(&l, 0, 0, 0).unwrap());
    r.format(0, 5, &[Restyle::Italic(true)]);
    r.format(6, 11, &[Restyle::Bold(true)]);
    e.write_rich(&mut l, 0, vec![(0, 0, crate::rich::Typed::Rich(r))]).unwrap();
    assert_eq!(e.trim_texts(&mut l, 0, &[ALL]).unwrap(), 1);
    let look = |l: &Workbook| {
        let x = l.sheets[0].cell(0, 0).unwrap();
        let t = l.raw(&l.sheets[0], x).to_string();
        (t, l.rich_runs(x).unwrap().iter().map(|r| (r.begin, r.font.bold, r.font.italic)).collect::<Vec<_>>())
    };
    let now = ("uno dos".to_string(), vec![(0, false, true), (3, false, false), (4, true, false)]);
    assert_eq!(look(&l), now);
    let b = e.bytes(&l).unwrap();
    assert_eq!(look(&Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap()), now);
}
#[test]
fn rows_with_nothing() {
    let (mut l, mut e) = workbook(&[";", "a;1", ";", ";", "b;2", ";3", ";", "=SUM(B1:B6);", ";"]);
    // Only in the span that is asked, and looking at the whole row.
    let two = Range { f0: 2, c0: 0, f1: 5, c1: 0 };
    let n = e.remove_empty_rows(&mut l, 0, &[two]).unwrap();
    assert_eq!((n, column(&l, 0)), (EmptyRows { gone: 2, kept: 0 }, ["", "a", "b", "", "", "6"].map(String::from).into()));
    assert_eq!(e.remove_empty_rows(&mut l, 0, &[ALL, two]).unwrap().gone, 2);
    assert_eq!(column(&l, 0), ["a", "b", "", "6"]);
    assert_eq!(l.sheets[0].formula(3, 0).as_deref(), Some("SUM(B1:B3)"));
    assert_eq!(e.remove_empty_rows(&mut l, 0, &[ALL]).unwrap(), EmptyRows::default());
    e.undo(&mut l, false).unwrap();
    e.undo(&mut l, false).unwrap();
    assert_eq!(column(&l, 0)[1..], ["a", "", "", "b", "", "", "6"].map(String::from));
}
#[test]
fn rows_with_something_over_them_stay() {
    let (mut l, mut e) = workbook(&["a", "", "b", "", "", "c", "", "", "d", "", "e"]);
    e.set_comment(&mut l, 0, (1, 3), Some("nota".into())).unwrap();
    e.merge(&mut l, 0, Range { f0: 2, c0: 0, f1: 3, c1: 0 }).unwrap();
    e.insert_image(&mut l, 0, (6, 1), vec![137, 80, 78, 71], "png", (20, 30)).unwrap();
    let n = e.remove_empty_rows(&mut l, 0, &[ALL]).unwrap();
    assert_eq!(n, EmptyRows { gone: 2, kept: 4 });
    assert_eq!(column(&l, 0), ["a", "", "b", "", "c", "", "", "d", "e"]);
}
#[test]
fn rows_of_a_table_and_of_a_filter() {
    let (mut l, mut e) = workbook(&["t;u", ";", "a;1", ";"]);
    e.create_table(&mut l, 0, Range { f0: 0, c0: 0, f1: 3, c1: 1 }, true, None).unwrap();
    assert_eq!(e.remove_empty_rows(&mut l, 0, &[ALL]).unwrap().gone, 2);
    assert_eq!(l.sheets[0].tables[0].range, Range { f0: 0, c0: 0, f1: 1, c1: 1 });
}
#[test]
fn a_csv_too() {
    let b = b"a;b\n\n1;2\n;\n3; 4 \n";
    let mut l = crate::csv::read(crate::csv::decode(b.to_vec()), "a".into());
    let mut e = Editor::new(b.to_vec(), true).unwrap();
    assert_eq!(e.remove_empty_rows(&mut l, 0, &[ALL]).unwrap().gone, 2);
    e.trim_texts(&mut l, 0, &[ALL]).unwrap();
    assert_eq!(column(&l, 0), ["a", "1", "3"]);
}
/// In proportion to the rows.
#[test]
fn many_rows() {
    let time = |n: u32| {
        let (mut l, mut e) = workbook(&["x"]);
        e.write(&mut l, 0, (0..n).map(|f| (2 * f, 0, format!("'dato  {f}"))).collect()).unwrap();
        let t = testdir::CpuTimer::start();
        assert_eq!(e.remove_empty_rows(&mut l, 0, &[ALL]).unwrap().gone, n as usize - 1);
        assert_eq!(e.trim_texts(&mut l, 0, &[ALL]).unwrap(), n as usize);
        t.elapsed().as_secs_f32()
    };
    let (a, b) = (time(2_000), time(16_000));
    assert!(b < a.max(0.02) * 40., "{a} {b}");
}
