use super::*;
use crate::edit_tests::editor_with;
use crate::layout_tests::{p, reread};

fn table(rows: usize, cols: usize, extra: &str) -> String {
    let row = format!("<w:tr>{}</w:tr>", format!("<w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/></w:tcPr>{}</w:tc>", p("x")).repeat(cols));
    format!("<w:tbl><w:tblPr>{extra}<w:tblW w:w=\"0\" w:type=\"auto\"/></w:tblPr><w:tblGrid>{}</w:tblGrid>{}</w:tbl>{}", "<w:gridCol w:w=\"2000\"/>".repeat(cols), row.repeat(rows), p("end"))
}
fn first(e: &Editor) -> Table {
    e.doc.sections[0].blocks.iter().find_map(|b| if let Block::Table(t) = b { Some(t.clone()) } else { None }).unwrap()
}
fn fills(t: &Table) -> Vec<Option<u32>> {
    t.rows.iter().map(|r| r.cells[0].background).collect()
}
fn letters(t: &Table, r: usize, c: usize) -> (bool, Option<u32>) {
    let Block::Paragraph(p) = &t.rows[r].cells[c].blocks[0] else { panic!() };
    let c = &p.chunks[0].prop;
    (c.bold, c.color)
}
fn start(e: &Editor) -> Selection {
    (e.start(), e.start())
}
fn look(name: &str, parts: [bool; 6]) -> TableLook {
    TableLook { style: name.into(), parts }
}
const USUAL: [bool; 6] = [true, false, true, false, true, false];

#[test]
fn ours_are_known_to_word_and_can_all_be_seen() {
    let mut e = editor_with(&table(2, 2, ""));
    let v = e.table_looks("");
    assert!(v.iter().filter(|x| x.own.is_some()).count() >= 20, "{}", v.len());
    let mut seen = vec![];
    for x in &v {
        let t = e.sample_table(&look(&x.style, [true, true, true, true, true, false]), 5, 4).unwrap_or_else(|| panic!("{}", x.name));
        assert_eq!((t.rows.len(), t.rows[0].cells.len()), (5, 4));
        let s = format!("{:?}{:?}", fills(&t), t.rows.iter().map(|r| r.cells.iter().map(|c| c.borders).collect::<Vec<_>>()).collect::<Vec<_>>());
        assert!(!seen.contains(&s), "{} looks like another", x.name);
        seen.push(s);
    }
    // Looking changes nothing.
    assert!(!e.table_looks("").iter().any(|x| x.own.is_some() && x.in_document) && e.table_look(e.start().p).unwrap().style.is_empty());
}
#[test]
fn a_look_goes_by_the_place_of_each_row() {
    let mut e = editor_with(&table(4, 3, ""));
    let s = start(&e);
    e.set_table_look(s, &look("+Grid Table 4 Accent 1", USUAL), true).unwrap();
    let t = first(&e);
    let (head, band) = (t.rows[0].cells[0].background, t.rows[1].cells[1].background);
    assert!(head.is_some() && band.is_some() && head != band);
    assert_eq!(fills(&t), [head, band, None, band]);
    assert_eq!((letters(&t, 0, 1), letters(&t, 1, 0).0, letters(&t, 1, 1).0), ((true, Some(0xFFFFFF)), true, false));
    // A row in the middle, and another one at the end: the bands follow.
    let second = e.neighbor(e.start().p, 3).unwrap();
    e.table(TextPos { p: second, i: 0 }, false, false).unwrap();
    assert_eq!(fills(&first(&e)), [head, band, None, band, None]);
    // And what is saved says the same.
    let (mut f, x) = reread(&mut e, "word/document.xml");
    assert!(x.contains("<w:tblStyle w:val=\"GridTable4-Accent1\"/>") && x.contains("w:firstRow=\"1\""), "{x}");
    assert_eq!(fills(&first(&f)), [head, band, None, band, None]);
    assert_eq!(f.table_look(f.start().p), Some(look("GridTable4-Accent1", USUAL)));
    let v = f.table_looks("");
    assert_eq!(v.iter().filter(|x| x.own == Some((LookKind::Grid, 1))).map(|x| x.in_document).collect::<Vec<_>>(), [true]);
    // The total row, and without the header.
    let s = start(&f);
    f.set_table_look(s, &look("GridTable4-Accent1", [false, true, false, false, true, false]), true).unwrap();
    let t = first(&f);
    assert_eq!(fills(&t), [band, None, band, None, band]);
    assert!(letters(&t, 4, 1).0 && !letters(&t, 0, 1).0);
    // Everything back, one step at a time.
    f.undo(false);
    assert_eq!(fills(&first(&f)), [head, band, None, band, None]);
}
#[test]
fn a_style_is_written_once_and_undone_with_the_look() {
    let mut e = editor_with(&(table(2, 2, "") + &table(2, 2, "")));
    let s = start(&e);
    e.set_table_look(s, &look("+Table Grid", USUAL), true).unwrap();
    e.undo(false);
    let (_, x) = reread(&mut e, "word/styles.xml");
    assert!(!x.contains("Table Grid"));
    e.set_table_look(s, &look("+Table Grid", USUAL), true).unwrap();
    let id = e.table_look(e.start().p).unwrap().style;
    let after = e.neighbor(e.start().p, 5).unwrap();
    e.set_table_look((TextPos { p: after, i: 0 }, TextPos { p: after, i: 0 }), &look(&id, USUAL), true).unwrap();
    let (_, x) = reread(&mut e, "word/styles.xml");
    assert_eq!(x.matches("Table Grid").count(), 1);
}
#[test]
fn cells_lose_what_hid_the_style_only_if_asked() {
    let own = table(3, 2, "").replace("</w:tcPr>", "<w:tcBorders><w:top w:val=\"nil\"/></w:tcBorders><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"203864\"/></w:tcPr>").replace("<w:r><w:t>x", "<w:r><w:rPr><w:b/><w:color w:val=\"FFFFFF\"/></w:rPr><w:t>x");
    let mut e = editor_with(&own);
    let s = start(&e);
    e.set_table_look(s, &look("+List Table 1 Light", USUAL), false).unwrap();
    assert_eq!(fills(&first(&e)), [Some(0x203864); 3]);
    e.set_table_look(s, &look("ListTable1Light", USUAL), true).unwrap();
    let t = first(&e);
    assert_eq!((t.rows[0].cells[0].background, t.rows[2].cells[0].background), (None, None));
    // White letters over nothing would not be seen.
    assert_eq!(letters(&t, 2, 1).1, None);
}
#[test]
fn the_places_that_word_noted_are_forgotten() {
    let marked = table(3, 2, "").replacen("<w:tcPr>", "<w:tcPr><w:cnfStyle w:val=\"100000000000\"/>", 2).replacen("<w:tr>", "<w:tr><w:trPr><w:cnfStyle w:val=\"100000000000\"/></w:trPr>", 1);
    let mut e = editor_with(&marked);
    e.table(e.start(), false, false).unwrap();
    assert!(!reread(&mut e, "word/document.xml").1.contains("cnfStyle"));
}
#[test]
fn odd_looks_do_no_harm() {
    let mut e = editor_with(&table(2, 2, "<w:tblStyle w:val=\"gone\"/>"));
    let s = start(&e);
    assert_eq!(e.table_look(s.0.p), Some(look("gone", [true, false, true, false, true, false])));
    assert!(e.sample_table(&look("gone", USUAL), 3, 3).is_some());
    assert!(e.sample_table(&look("<&\"", USUAL), 0, 900).is_some());
    assert!(e.set_table_look(s, &look("+Nothing like it", USUAL), true).is_err());
    assert!(e.sample_table(&look("+Nothing like it", USUAL), 3, 3).is_none());
    e.set_table_look(s, &look("", USUAL), true).unwrap();
    assert!(!reread(&mut e, "word/document.xml").1.contains("tblStyle"));
}
#[test]
fn a_document_without_styles_shows_them_too() {
    let mut q = ooxml::Package::from_bytes(editor_with(&table(3, 2, "")).bytes().unwrap()).unwrap();
    let rels = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap().to_vec()).unwrap();
    q.set("word/_rels/document.xml.rels", rels.replace("/styles\"", "/nothing\"").into_bytes());
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    let l = look("+Grid Table 4 Accent 1", USUAL);
    assert!(e.sample_table(&l, 3, 3).unwrap().rows[0].cells[0].background.is_some());
    let s = start(&e);
    e.set_table_look(s, &l, true).unwrap();
    assert!(first(&e).rows[0].cells[0].background.is_some());
}
