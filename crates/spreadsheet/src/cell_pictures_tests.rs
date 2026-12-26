use crate::edit::Editor;
use crate::{Range, Workbook};
use ooxml::Package;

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
