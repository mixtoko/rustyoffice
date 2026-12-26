use crate::cell_pictures::CellPicture;
use crate::clip_table::{read_html_page, Pasted, PastedCell, Table};
use crate::edit::Editor;
use crate::{Range, Workbook};
use ooxml::Package;
use std::sync::Arc;

#[path = "cell_pictures_example.rs"]
mod example;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot much of one";

fn book(rich: &str) -> (Workbook, Editor) {
    let mut q = Package::from_bytes(example::put(crate::blank::template("H"), PNG, rich)).unwrap();
    (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), Editor::from_package(q).unwrap())
}
const RICH: &str = "<rv s=\"0\"><v>0</v><v>5</v><v>un gato</v></rv>";
fn seen(l: &Workbook) -> Vec<String> {
    let h = &l.sheets[0];
    h.in_range(Range::read("A1:J20").unwrap()).filter(|(_, c)| l.cell_picture(c).is_some_and(|p| *p.data == PNG && p.description == "un gato")).map(|(f, c)| Range::single(f, c.col as u32).a1()).collect()
}
fn again(e: &mut Editor, l: &Workbook) -> Workbook {
    Workbook::from_package(&mut Package::from_bytes(e.bytes(l).unwrap()).unwrap(), &mut |_| {}).unwrap()
}

#[test]
fn it_goes_with_its_cell() {
    let (mut l, mut e) = book(RICH);
    assert_eq!(seen(&l), ["B2"]);
    // For the rest it is an error, the same as the one next to it, that is not a picture.
    assert_eq!([1, 2].map(|f| l.visible(&l.sheets[0], f, 1)), ["#¡VALOR!", "#¡VALOR!"]);
    e.write(&mut l, 0, vec![(4, 0, "=SI.ERROR(B2;7)".into())]).unwrap();
    assert_eq!(l.visible(&l.sheets[0], 4, 0), "7");
    e.insert(&mut l, 0, crate::edit::Axis2::Rows, 0, 2).unwrap();
    e.style(&mut l, 0, Range::read("B4").unwrap(), &|_, _| vec![crate::Restyle::Bold(true)]).unwrap();
    assert_eq!((seen(&l), seen(&again(&mut e, &l))), (vec!["B4".to_string()], vec!["B4".to_string()]));
    let same = l.edit_text(&l.sheets[0], 3, 1);
    e.write(&mut l, 0, vec![(3, 1, same)]).unwrap();
    assert_eq!(seen(&l), ["B4"]);
    // Copied, sorted and dragged somewhere else.
    let r = Range::read("B4").unwrap();
    let c = Editor::copy(&l, 0, r, String::new(), false);
    e.paste(&mut l, 0, Range::single(8, 3), &c, false).unwrap();
    e.sort(&mut l, 0, Range::read("A4:B5").unwrap(), 0, false).unwrap();
    assert_eq!((seen(&l), seen(&again(&mut e, &l))), (vec!["B5".to_string(), "D9".into()], vec!["B5".to_string(), "D9".into()]));
    e.drag_cells(&mut l, 0, Range::read("D9").unwrap(), Range::read("F1").unwrap(), false).unwrap();
    e.write(&mut l, 0, vec![(4, 1, "otra cosa".into())]).unwrap();
    assert_eq!((seen(&l), seen(&again(&mut e, &l))), (vec!["F1".to_string()], vec!["F1".to_string()]));
    while e.undo(&mut l, false).is_some() {}
    assert_eq!(seen(&l), ["B2"]);
}
fn blank() -> (Workbook, Editor) {
    let mut q = crate::blank::template("O");
    (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), Editor::from_package(q).unwrap())
}
fn picture_at(l: &Workbook, i: usize, r: &str) -> Option<(Vec<u8>, String)> {
    let r = Range::read(r).unwrap();
    l.cell_picture(l.sheets[i].cell(r.f0, r.c0)?).map(|p| (p.data.to_vec(), p.description.clone()))
}
fn cat() -> Option<(Vec<u8>, String)> {
    Some((PNG.to_vec(), "un gato".into()))
}
/// A copy of the sheet has them too, and so has one that is moved, also to another workbook.
#[test]
fn it_goes_with_its_sheet() {
    let (mut l, mut e) = book(RICH);
    let (k, lost) = e.copy_sheet(&mut l, 0).unwrap();
    assert!(!lost);
    e.move_sheet(&mut l, k, 0).unwrap();
    let in_both = |l: &Workbook| [0, 1].map(|i| picture_at(l, i, "B2") == cat());
    assert_eq!((in_both(&l), in_both(&again(&mut e, &l))), ([true; 2], [true; 2]));
    // An error with its formula is still one.
    e.write(&mut l, 0, vec![(5, 0, "=1/0".into())]).unwrap();
    let (mut other, mut eo) = blank();
    let (i, lost) = eo.import_sheets(&mut other, 0, &l, &mut e, &[0]).unwrap();
    assert!(!lost);
    assert_eq!((picture_at(&other, i, "B2"), picture_at(&other, i, "B3")), (cat(), None));
    assert_eq!(other.sheets[i].formula(5, 0).as_deref(), Some("1/0"));
    let b = eo.bytes(&other).unwrap();
    testdir::package::check("a sheet with a picture in a cell", &b);
    assert_eq!(picture_at(&Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap(), i, "B2"), cat());
    // Another one, and back.
    eo.import_sheets(&mut other, 0, &l, &mut e, &[1]).unwrap();
    assert_eq!(other.pictures.iter().flatten().count(), 1, "it is the same one");
    while eo.undo(&mut other, false).is_some() {}
    assert!(other.pictures.is_empty());
    assert!(!Package::from_bytes(eo.bytes(&other).unwrap()).unwrap().names().any(|n| n.contains("richData") || n.contains("media")));
}
/// In what is copied for other workbooks, that is a page.
#[test]
fn it_goes_in_a_page() {
    let (l, _) = book(RICH);
    let copied = |r: &str| Table::copy(&l, &l.sheets[0], Range::read(r).unwrap()).html();
    let page = |r: &str| read_html_page(&copied(r)).unwrap();
    // The error that has nothing behind stays so.
    let t = page("A1:C3");
    assert!(!t.pictures);
    let (mut other, mut eo) = blank();
    eo.write(&mut other, 0, vec![(4, 3, "antes".into())]).unwrap();
    eo.paste_table(&mut other, 0, (3, 2), &t, true).unwrap();
    assert_eq!((picture_at(&other, 0, "D5"), picture_at(&other, 0, "D6")), (cat(), None));
    assert_eq!(other.visible(&other.sheets[0], 4, 3), "#¡VALOR!");
    let b = eo.bytes(&other).unwrap();
    testdir::package::check("a pasted picture in a cell", &b);
    let (m, mut em) = (Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap(), Editor::from_package(Package::from_bytes(b).unwrap()).unwrap());
    assert_eq!(picture_at(&m, 0, "D5"), cat());
    // A second one in a workbook that already has the parts.
    let mut m = m;
    let two = copied("B2").replace("un gato", " dos &amp; ");
    em.paste_table(&mut m, 0, (0, 0), &read_html_page(&two).unwrap(), true).unwrap();
    let m = again(&mut em, &m);
    assert_eq!((picture_at(&m, 0, "D5"), picture_at(&m, 0, "A1")), (cat(), Some((PNG.to_vec(), " dos & ".into()))));
    // One step to undo.
    eo.undo(&mut other, false);
    assert_eq!((picture_at(&other, 0, "D5"), other.visible(&other.sheets[0], 4, 3).as_str()), (None, "antes"));
    eo.undo(&mut other, true);
    assert_eq!(picture_at(&other, 0, "D5"), cat());
}
/// Only what we write, of the kinds that a workbook has.
#[test]
fn pictures_of_other_pages_are_not_content() {
    let gif = ooxml::key::base64(b"GIF89a...");
    let page = |img: &str| read_html_page(&format!("<table><tr><td>{img}</td><td>x</td></tr></table>")).unwrap().rows[0][0].as_ref().is_some_and(|c| c.picture.is_some());
    assert!(page(&format!("<img data-in-cell=\"1\" src=\"data:image/gif;base64,{gif}\">")));
    for no in [
        format!("<img src=\"data:image/gif;base64,{gif}\">"),
        "<img data-in-cell=\"1\" src=\"https://example.com/a.png\">".into(),
        "<img data-in-cell=\"1\" src=\"file:///etc/passwd\">".into(),
        format!("<img data-in-cell=\"1\" src=\"data:image/png;base64,{}\">", ooxml::key::base64(b"<svg/>")),
        "<img data-in-cell=\"1\" src=\"data:image/png;base64,*\">".into(),
        "<img data-in-cell=\"1\">".into(),
    ] {
        assert!(!page(&no), "{no}");
    }
}
/// Thousands of them do not take forever: they are added at once.
#[test]
fn many_at_once() {
    let rows: String = (0..3000).map(|k| format!("<tr><td><img data-in-cell=\"1\" src=\"data:image/gif;base64,{}\" alt=\"{k}\"></td></tr>", ooxml::key::base64(format!("GIF89a{k}").as_bytes()))).collect();
    let (mut l, mut e) = blank();
    let t = testdir::CpuTimer::start();
    e.paste_table(&mut l, 0, (0, 0), &read_html_page(&format!("<table>{rows}</table>")).unwrap(), true).unwrap();
    let took = t.elapsed();
    let l = again(&mut e, &l);
    for k in [0, 1, 2999] {
        assert_eq!(picture_at(&l, 0, &format!("A{}", k + 1)), Some((format!("GIF89a{k}").into_bytes(), k.to_string())));
    }
    assert!(took.as_secs() < 20, "{took:?}");
}
#[test]
fn a_file_that_says_nonsense() {
    for x in ["", "<rv/>", "<rv s=\"7\"><v>0</v></rv>", "<rv s=\"0\"><v>9</v></rv>", "<rv s=\"0\"><v>-1</v></rv>", "<rv s=\"0\"/>"] {
        let (l, mut e) = book(x);
        assert!(seen(&l).is_empty(), "{x}");
        let b = e.bytes(&l).unwrap();
        // What is not understood is saved as it was.
        assert!(String::from_utf8(Package::from_bytes(b).unwrap().part("xl/worksheets/sheet1.xml").unwrap()).unwrap().contains("vm=\"2\""), "{x}");
    }
}
/// More of them than a page lets in, as a file may bring: the time goes with how many there are.
#[test]
fn as_many_as_a_file_has() {
    const N: usize = 100_000;
    let one = |k: usize| CellPicture { data: Arc::new(format!("BM{k}").into_bytes()), description: String::new() };
    // Each one twice, and not the same in memory.
    let cell = |k: usize| Some(PastedCell { picture: Some(Arc::new(one(k))), ..Default::default() });
    let t = Pasted { rows: (0..N).map(|k| vec![cell(k), cell(N - 1 - k)]).collect(), cut: false, pictures: false, widths: vec![] };
    let (mut l, mut e) = blank();
    let clock = testdir::CpuTimer::start();
    e.paste_table(&mut l, 0, (0, 0), &t, true).unwrap();
    // Those that are already there are not brought again.
    e.paste_table(&mut l, 0, (0, 3), &t, true).unwrap();
    let took = clock.elapsed();
    assert_eq!(l.pictures.len(), N);
    for (r, k) in [("A1", 0), ("B1", N - 1), ("A777", 776), ("D777", 776), ("E100000", 0)] {
        assert_eq!(picture_at(&l, 0, r), Some((format!("BM{k}").into_bytes(), String::new())), "{r}");
    }
    assert!(took.as_secs() < 30, "{took:?}");
}
#[test]
fn a_page_with_too_many() {
    let page = |n: usize| {
        let one = |k: usize| format!("<tr><td><img data-in-cell src=\"data:image/;base64,{}\"><td><img data-in-cell src=\"data:image/;base64,Qk0=\"></tr>", ooxml::key::base64(format!("BM{k}").as_bytes()));
        read_html_page(&format!("<table>{}</table>", (0..n).map(one).collect::<String>())).unwrap()
    };
    // The one that is in all the rows counts once.
    let t = page(9_999);
    assert!(!t.pictures && t.rows.iter().flatten().flatten().all(|c| c.picture.is_some()));
    let t = page(10_010);
    assert!(t.pictures && !t.cut);
    assert_eq!(t.rows.iter().filter(|r| r[0].as_ref().is_some_and(|c| c.picture.is_none())).count(), 11);
    assert!(t.rows.iter().all(|r| r[1].as_ref().is_some_and(|c| c.picture.is_some())));
}
#[test]
fn on_several_sheets_at_once() {
    let (l, _) = book(RICH);
    let t = read_html_page(&Table::copy(&l, &l.sheets[0], Range::read("B2").unwrap()).html()).unwrap();
    let (mut o, mut e) = blank();
    e.add_sheet(&mut o, 0).unwrap();
    e.on_sheets(&mut o, &[0, 1], &|e, l, i| e.paste_table(l, i, (0, 0), &t, true)).unwrap();
    let both = |l: &Workbook| [picture_at(l, 0, "A1"), picture_at(l, 1, "A1")];
    assert_eq!((both(&o), o.pictures.len()), ([cat(), cat()], 1));
    assert_eq!(both(&again(&mut e, &o)), [cat(), cat()]);
    // One step, there and back.
    e.undo(&mut o, false).unwrap();
    assert!(o.sheets.len() == 2 && o.sheets.iter().all(|h| h.cell(0, 0).is_none()) && o.pictures.is_empty());
    e.undo(&mut o, true).unwrap();
    assert_eq!(both(&again(&mut e, &o)), [cat(), cat()]);
}
