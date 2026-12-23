//! Columns put only on what is selected.
use crate::edit::*;
use crate::index_tests::{editor_with, p, part};
use crate::Start;

const TABLE: &str = "<w:tbl><w:tblGrid><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>x</w:t></w:r></w:p><w:p><w:r><w:t>y</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";

fn at(e: &Editor, s: &str, i: u32) -> TextPos {
    let mut p = e.start().p;
    while e.logical(p) != s {
        p = e.neighbor(p, 1).expect("that text is not there");
    }
    TextPos { p, i }
}
/// The columns of each section, whether it goes on in the same page, and its text.
fn parts(e: &Editor) -> Vec<(usize, bool, String)> {
    let text = |s: &crate::Section| {
        let mut v = vec![];
        crate::paragraphs(&s.blocks, &mut |p| v.push(p.text()));
        v.join("|")
    };
    e.doc.sections.iter().map(|s| (s.columns, s.start == Start::Continuous, text(s))).collect()
}
fn part_of(n: usize, goes_on: bool, s: &str) -> (usize, bool, String) {
    (n, goes_on, s.into())
}
fn abcd() -> Editor {
    editor_with(&["aa", "bb", "cc", "dd"].map(p).concat())
}
/// Undo leaves it as it was, redo as it was made, and so does opening it again.
fn there_and_back(e: &mut Editor, before: &[(usize, bool, String)]) {
    let now = parts(e);
    e.undo(false).unwrap();
    assert_eq!(parts(e), before);
    e.undo(true).unwrap();
    assert_eq!(parts(e), now);
    let again = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!(parts(&again), now);
}

#[test]
fn whole_paragraphs_in_the_middle() {
    let mut e = abcd();
    let before = parts(&e);
    let s = (at(&e, "bb", 0), at(&e, "cc", 2));
    assert_eq!(e.section_columns(s, 2).unwrap(), s);
    assert_eq!(parts(&e), [part_of(1, false, "aa"), part_of(2, true, "bb|cc"), part_of(1, true, "dd")]);
    there_and_back(&mut e, &before);
    // Again the same is nothing, and back to one column takes no more cuts.
    let n = e.undo_step_count();
    e.section_columns(s, 2).unwrap();
    assert_eq!(e.undo_step_count(), n);
    e.section_columns(s, 1).unwrap();
    assert_eq!(parts(&e).iter().map(|x| x.0).collect::<Vec<_>>(), [1, 1, 1]);
    // Without a selection, the section of the cursor.
    e.section_columns((s.0, s.0), 3).unwrap();
    assert_eq!(parts(&e).iter().map(|x| x.0).collect::<Vec<_>>(), [1, 3, 1]);
}
#[test]
fn at_the_start_the_end_and_everywhere() {
    let mut e = abcd();
    let before = parts(&e);
    e.columns((at(&e, "bb", 2), at(&e, "aa", 0)), 2).unwrap();
    assert_eq!(parts(&e), [part_of(2, false, "aa|bb"), part_of(1, true, "cc|dd")]);
    there_and_back(&mut e, &before);
    e.undo(false);
    // There is somewhere to go on writing, and the columns are balanced.
    e.columns((at(&e, "cc", 0), at(&e, "dd", 2)), 2).unwrap();
    assert_eq!(parts(&e), [part_of(1, false, "aa|bb"), part_of(2, true, "cc|dd"), part_of(1, true, "")]);
    there_and_back(&mut e, &before);
    e.undo(false);
    e.columns((at(&e, "aa", 0), at(&e, "dd", 2)), 2).unwrap();
    assert_eq!(parts(&e), [part_of(2, false, "aa|bb|cc|dd")]);
}
#[test]
fn only_the_selected_part_of_a_paragraph() {
    let mut e = editor_with(&["one two three", "four five"].map(p).concat());
    let before = parts(&e);
    let q = at(&e, "one two three", 0).p;
    let s = e.columns((TextPos { p: q, i: 4 }, TextPos { p: q, i: 7 }), 2).unwrap();
    assert_eq!(parts(&e), [part_of(1, false, "one "), part_of(2, true, "two"), part_of(1, true, " three|four five")]);
    assert_eq!((e.logical(s.0.p), s.0.i, s.1.i, s.0.p == s.1.p), ("two".into(), 0, 3, true));
    there_and_back(&mut e, &before);
    e.undo(false);
    e.columns((TextPos { p: q, i: 8 }, at(&e, "four five", 4)), 2).unwrap();
    assert_eq!(parts(&e), [part_of(1, false, "one two "), part_of(2, true, "three|four"), part_of(1, true, " five")]);
    // Only touched: the end of the one before and the beginning of the one after stay out.
    let mut e = abcd();
    e.columns((at(&e, "aa", 2), at(&e, "cc", 0)), 2).unwrap();
    assert_eq!(parts(&e), [part_of(1, false, "aa"), part_of(2, true, "bb"), part_of(1, true, "cc|dd")]);
    // If that is all there is, it counts as no selection.
    let mut e = abcd();
    e.columns((at(&e, "aa", 2), at(&e, "bb", 0)), 2).unwrap();
    assert_eq!(parts(&e).len(), 1);
}
#[test]
fn spaces_at_the_ends_stay_with_the_paragraph() {
    let spaced = |s: &str| format!("<w:p><w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r></w:p>");
    let mut e = editor_with(&format!("{}{}{}", p("aa"), spaced("  bb  "), p("cc")));
    let q = e.neighbor(e.start().p, 1).unwrap();
    e.columns((TextPos { p: q, i: 2 }, TextPos { p: q, i: 4 }), 2).unwrap();
    assert_eq!(e.doc.sections.iter().map(|s| (s.columns, s.blocks.len())).collect::<Vec<_>>(), [(1, 1), (2, 1), (1, 1)]);
}
#[test]
fn tables_go_whole_or_not_at_all() {
    let mut e = editor_with(&format!("{}{TABLE}{}", p("aa"), p("dd")));
    let before = parts(&e);
    assert!(e.columns((at(&e, "x", 0), at(&e, "y", 1)), 2).is_err());
    assert_eq!(parts(&e), before);
    let s = (at(&e, "aa", 0), at(&e, "x", 1));
    e.columns(s, 2).unwrap();
    // Word ends a section in a paragraph: after a table there has to be one.
    assert_eq!(parts(&e), [part_of(2, false, "aa|x|y|"), part_of(1, true, "dd")]);
    there_and_back(&mut e, &before);
    e.columns(s, 3).unwrap();
    assert_eq!(parts(&e), [part_of(3, false, "aa|x|y|"), part_of(1, true, "dd")]);
}
#[test]
fn across_sections_with_their_headers() {
    let ends = |more: &str, s: &str| format!("<w:p><w:pPr><w:sectPr>{more}</w:sectPr></w:pPr><w:r><w:t>{s}</w:t></w:r></w:p>");
    let mut e = editor_with(&format!("{}{}{}{}{}", p("a1"), ends("<w:type w:val=\"nextPage\"/><w:pgNumType w:fmt=\"lowerRoman\" w:start=\"5\"/><w:titlePg/>", "a2"), ends("", "b1"), p("c1"), p("c2")));
    let before = parts(&e);
    e.columns((at(&e, "a2", 0), at(&e, "c1", 2)), 2).unwrap();
    assert_eq!(parts(&e), [part_of(1, false, "a1"), part_of(2, true, "a2"), part_of(2, false, "b1"), part_of(2, false, "c1"), part_of(1, true, "c2")]);
    // The numbering starts again only once, in the same format, and there is only one first page.
    let v: Vec<_> = e.doc.sections.iter().take(2).map(|s| (s.page_num_start, s.page_num_format.clone(), s.title_page)).collect();
    assert_eq!(v, [(Some(5), "lowerRoman".to_string(), true), (None, "lowerRoman".to_string(), false)]);
    there_and_back(&mut e, &before);
}
#[test]
fn the_parts_inherit_the_header() {
    let mut e = abcd();
    let s = (at(&e, "bb", 0), at(&e, "cc", 2));
    e.watermark(s, Some(&Watermark { text: "W".into(), font: "Carlito".into(), color: 0, opacity: 1., diagonal: false })).unwrap();
    for whole in [s, (at(&e, "aa", 0), at(&e, "bb", 2))] {
        e.columns(whole, 2).unwrap();
        assert!(e.doc.sections.len() > 1 && e.doc.sections.iter().all(|s| s.headers[0].is_some()));
        assert_eq!(part(&mut e, "word/document.xml").matches("headerReference").count(), 1);
        e.undo(false);
    }
}
#[test]
fn named_sections_go_whole() {
    let sdt = format!("<w:sdt><w:sdtPr><w:alias w:val=\"One\"/><w:tag w:val=\"rustyoffice.section\"/></w:sdtPr><w:sdtContent>{}{}</w:sdtContent></w:sdt>", p("n1"), p("n2"));
    let mut e = editor_with(&format!("{}{sdt}{}", p("aa"), p("dd")));
    assert!(e.columns((at(&e, "aa", 0), at(&e, "n1", 2)), 2).is_err());
    e.columns((at(&e, "n1", 0), at(&e, "n2", 2)), 2).unwrap();
    assert_eq!(parts(&e).iter().map(|x| x.0).collect::<Vec<_>>(), [1, 2, 1]);
    assert_eq!(e.named_sections().len(), 1);
}
#[test]
fn tracked_and_with_an_empty_document() {
    let mut e = abcd();
    e.doc.track_changes = true;
    e.columns((at(&e, "bb", 1), at(&e, "cc", 1)), 2).unwrap();
    assert_eq!(parts(&e), [part_of(1, false, "aa|b"), part_of(2, true, "b|c"), part_of(1, true, "c|dd")]);
    let mut e = editor_with("<w:p/>");
    e.columns((e.start(), e.start()), 2).unwrap();
    assert_eq!(parts(&e), [part_of(2, false, "")]);
}
