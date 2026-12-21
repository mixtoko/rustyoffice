//! Columns with merged cells, widths, heights and borders.
use crate::edit::*;
use crate::index_tests::{editor_with, part};

/// One cell per item: its text, the columns it covers and its vertical merge.
fn table(rows: &[&[(&str, usize, &str)]]) -> String {
    let n: usize = rows[0].iter().map(|c| c.1).sum();
    let grid = "<w:gridCol w:w=\"1000\"/>".repeat(n);
    let mut o = format!("<w:tbl><w:tblPr><w:tblW w:w=\"{}\" w:type=\"dxa\"/></w:tblPr><w:tblGrid>{grid}</w:tblGrid>", n * 1000);
    for r in rows {
        o += "<w:tr>";
        for (t, span, m) in *r {
            let s = if *span > 1 { format!("<w:gridSpan w:val=\"{span}\"/>") } else { String::new() };
            o += &format!("<w:tc><w:tcPr><w:tcW w:w=\"{}\" w:type=\"dxa\"/>{s}{m}</w:tcPr><w:p><w:r><w:t>{t}</w:t></w:r></w:p></w:tc>", span * 1000);
        }
        o += "</w:tr>";
    }
    o + "</w:tbl><w:p/>"
}
const START: &str = "<w:vMerge w:val=\"restart\"/>";
const GOES_ON: &str = "<w:vMerge/>";
/// Rows as `text:columns` for each cell.
fn shape(e: &Editor) -> Vec<String> {
    let Some(crate::Block::Table(t)) = e.doc.sections[0].blocks.first() else { return vec![] };
    t.rows
        .iter()
        .map(|r| {
            let text = |c: &crate::Cell| c.blocks.iter().map(|b| if let crate::Block::Paragraph(p) = b { p.text() } else { String::new() }).collect::<String>();
            r.cells.iter().map(|c| format!("{}:{}", text(c), c.columns)).collect::<Vec<_>>().join(" ")
        })
        .collect()
}
fn at(e: &Editor, s: &str) -> TextPos {
    let mut p = e.start().p;
    loop {
        if e.logical(p) == s {
            return TextPos { p, i: 0 };
        }
        p = e.neighbor(p, 1).expect("ese texto no está");
    }
}
fn merged() -> Editor {
    editor_with(&table(&[&[("T", 3, "")], &[("a", 1, START), ("b", 1, ""), ("c", 1, "")], &[("a2", 1, GOES_ON), ("e", 2, "")]]))
}

#[test]
fn columns_with_merged_cells() {
    let mut e = merged();
    e.table(at(&e, "b"), true, false).unwrap();
    assert_eq!(shape(&e), ["T:4", "a:1 b:1 :1 c:1", "a2:1 e:3"]);
    e.undo(false);
    e.table(at(&e, "c"), true, false).unwrap();
    assert_eq!(shape(&e), ["T:3 :1", "a:1 b:1 c:1 :1", "a2:1 e:2 :1"]);
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("<w:tblW w:w=\"4000\"") && x.matches("<w:gridCol").count() == 4, "{x}");
    e.undo(false);
    e.table_before(at(&e, "a"), true).unwrap();
    assert_eq!(shape(&e), [":1 T:3", ":1 a:1 b:1 c:1", ":1 a2:1 e:2"]);
    e.undo(false);
    // Removing: the wide ones get narrower, and a wide one takes all its columns.
    e.table(at(&e, "b"), true, true).unwrap();
    assert_eq!(shape(&e), ["T:2", "a:1 c:1", "a2:1 e:1"]);
    e.undo(false);
    e.table(at(&e, "e"), true, true).unwrap();
    assert_eq!(shape(&e), ["T:1", "a:1", "a2:1"]);
    e.undo(false);
    e.table(at(&e, "T"), true, true).unwrap();
    assert!(!matches!(e.doc.sections[0].blocks.first(), Some(crate::Block::Table(_))));
}
#[test]
fn rows_with_columns_left_out() {
    let mut x = table(&[&[("a", 1, ""), ("b", 1, ""), ("c", 1, "")], &[("d", 1, "")]]);
    let k = x.rfind("<w:tr>").unwrap() + 6;
    x.insert_str(k, "<w:trPr><w:gridBefore w:val=\"2\"/><w:wBefore w:w=\"2000\" w:type=\"dxa\"/></w:trPr>");
    let mut e = editor_with(&x);
    e.table(at(&e, "a"), true, false).unwrap();
    let before = |e: &Editor| if let Some(crate::Block::Table(t)) = e.doc.sections[0].blocks.first() { t.rows[1].before } else { 0 };
    assert_eq!((shape(&e), before(&e)), (vec!["a:1 :1 b:1 c:1".to_string(), "d:1".into()], 3));
    e.table(at(&e, "b"), true, true).unwrap();
    assert_eq!(before(&e), 2);
    // The only cell of its row: the row goes with it.
    e.table(at(&e, "d"), true, true).unwrap();
    assert_eq!(shape(&e), ["a:1 :1"]);
}
#[test]
fn widths_and_heights() {
    let mut e = merged();
    let (b, c) = (at(&e, "b"), at(&e, "c"));
    assert_eq!(e.grid_columns_of(b.p), Some((1, 1)));
    e.set_columns_width((b, b), &[], 90.).unwrap();
    let grid = |e: &Editor| if let Some(crate::Block::Table(t)) = e.doc.sections[0].blocks.first() { (t.grid.clone(), t.fixed_layout) } else { (vec![], false) };
    assert_eq!(grid(&e), (vec![50., 90., 50.], true));
    e.distribute_columns((b, c), &[]).unwrap();
    assert_eq!(grid(&e).0, [50., 70., 70.]);
    e.distribute_columns((b, b), &[]).unwrap();
    assert_eq!(grid(&e).0.iter().map(|w| w.round()).collect::<Vec<_>>(), [63., 63., 63.]);
    for _ in 0..3 {
        e.undo(false);
    }
    assert_eq!(grid(&e), (vec![50.; 3], false));
    e.set_rows_height((b, c), false, Some((30., true))).unwrap();
    assert_eq!((e.row_height(b.p), e.row_height(at(&e, "T").p)), (Some((30., true)), None));
    e.set_rows_height((b, c), true, Some((20., false))).unwrap();
    assert_eq!((e.row_height(b.p), e.row_height(at(&e, "T").p)), (Some((20., false)), Some((20., false))));
    e.set_rows_height((b, c), true, None).unwrap();
    assert_eq!(e.row_height(b.p), None);
}
#[test]
fn borders_by_side() {
    let mut e = editor_with(&table(&[&[("a", 1, ""), ("b", 1, "")], &[("c", 1, ""), ("d", 1, "")]]));
    let a = at(&e, "a");
    let red = CellLine { kind: LineKind::Dashed, width: 1.5, color: 0xFF0000 };
    e.cell_borders((a, a), Sides { bottom: true, right: true, ..Default::default() }, Some(red)).unwrap();
    let x = part(&mut e, "word/document.xml");
    let line = "w:val=\"dashed\" w:sz=\"12\" w:space=\"0\" w:color=\"FF0000\"";
    // The cell's two sides and the ones its neighbours share with it.
    assert_eq!(x.matches(line).count(), 4, "{x}");
    assert!(x.contains(&format!("<w:bottom {line}/><w:right {line}/>")) && x.contains(&format!("<w:tcBorders><w:left {line}/></w:tcBorders>")) && x.contains(&format!("<w:tcBorders><w:top {line}/></w:tcBorders>")), "{x}");
    // Only the lines inside, without touching the ones around.
    e.cell_borders((a, at(&e, "d")), Sides { rows: true, columns: true, ..Default::default() }, None).unwrap();
    let x = part(&mut e, "word/document.xml");
    assert_eq!((x.matches("w:val=\"nil\"").count(), x.matches(line).count()), (8, 0), "{x}");
    e.undo(false);
    e.undo(false);
    assert!(!part(&mut e, "word/document.xml").contains("tcBorders"));
}
