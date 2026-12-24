//! What is done with the changes tracked and cannot be rejected is always said.
use super::tracked_wide_tests::{at, bytes_of, cell, field, open, p, r, table, only_box};
use super::*;
use crate::edit::forms::FormValue;
use crate::typography::LineNumbers;
use crate::{BorderStyle, NoteLine};

/// All that is saved, without what does not matter. The format of the end of an empty paragraph
/// is not here: with no letters there is nothing to reject.
fn all(e: &mut Editor) -> String {
    let mut o = String::new();
    e.tree.root.write(&mut o);
    for x in &e.others {
        // The styles, lists and options that nobody uses do no harm.
        if ["header", "footer", "footnotes", "endnotes"].iter().any(|n| x.name.contains(n)) {
            x.tree.root.write(&mut o);
        }
    }
    let mut last = 0;
    while last != o.len() {
        last = o.len();
        for t in ["<w:pPr/>", "<w:rPr/>", "<w:pPr></w:pPr>", "<w:tcPr/>", "<w:trPr/>"] {
            o = o.replace(t, "");
        }
    }
    o.replace(" w:rsidR=\"00A1\"", "").replace("</w:t></w:r><w:r><w:t xml:space=\"preserve\">", "")
}
type Make = fn(&mut Editor, Selection) -> R<Selection>;

fn done(name: &str, body: &str, i: u32, to: u32, make: Make) -> Option<String> {
    let mut e = open(&bytes_of(body));
    let s = (at(&e, 0, i), at(&e, 0, to));
    let before = all(&mut e);
    let was = e.doc.sections.len();
    e.doc.track_changes = true;
    if let Err(x) = make(&mut e, s) {
        return Some(format!("{name}: cannot be done: {x}"));
    }
    let said = std::mem::take(&mut e.unrecorded);
    let s = (e.start(), e.start());
    e.resolve_all_changes(s, false).unwrap();
    let after = all(&mut e);
    let same = before == after && was == e.doc.sections.len();
    let k = before.bytes().zip(after.bytes()).position(|x| x.0 != x.1).unwrap_or(0).saturating_sub(40);
    let cut = |x: &str| x.chars().skip(k).take(260).collect::<String>();
    match (same, said) {
        (false, false) => Some(format!("{name}: NOT SAID\n     {}\n     {}", cut(&before), cut(&after))),
        (true, true) => Some(format!("{name}: said, and it is recorded")),
        _ => None,
    }
}
#[test]
fn what_cannot_be_rejected_is_said() {
    let words = p(&r("abc def")) + &p(&r("ghi"));
    let two = table(2, &[[cell("", &p(&r("a"))), cell("", &p(&r("b")))].concat(), [cell("", &p(&r("c"))), cell("", &p(&r("d")))].concat()]) + &p(&r("z"));
    let shape = p(&(r("a") + &only_box(&p(&r("b"))))) + &p(&r("z"));
    fn obj(e: &Editor, s: Selection) -> u32 {
        (0..4).find_map(|i| e.object_at(TextPos { p: s.0.p, i })).unwrap()
    }
    let cases: Vec<(&str, &str, u32, u32, Make)> = vec![
        ("section break", &words, 3, 3, |e, s| e.section_break(s)),
        ("columns", &words, 3, 3, |e, s| e.columns(s, 2)),
        ("columns of a selection", &words, 0, 7, |e, s| e.section_columns(s, 2)),
        ("line between columns", &words, 0, 0, |e, s| e.columns(s, 2).and_then(|s| e.column_line(s, true))),
        ("column layout", &words, 0, 0, |e, s| e.set_column_layout(s, &ColumnLayout { count: 3, gap: 10., line: false, widths: vec![] })),
        ("landscape", &words, 0, 0, |e, s| e.page(s, ooxml::paper::Page::Rotated(true))),
        ("a turned page", &words, 0, 0, |e, s| e.turned_page(s)),
        ("page format", &words, 0, 0, |e, s| {
            let mut d = PageSetup::from_section(&e.doc.sections[0]);
            d.margin = [99.; 4];
            e.page_format(s, &d)
        }),
        ("page borders", &words, 0, 0, |e, s| e.page_borders(s, Some(Side { thickness: 1., color: 0, style: BorderStyle::Simple, space: 0. }))),
        ("page color", &words, 0, 0, |e, s| e.page_color(s, Some(0xff0000))),
        ("other first page", &words, 0, 0, |e, s| e.title_page(s, true)),
        ("text of the header", &words, 0, 0, |e, s| e.set_header_text(s, false, &HeaderText { zones: ["x".into(), String::new(), String::new()], more: false })),
        ("watermark", &words, 0, 0, |e, s| e.watermark(s, Some(&Watermark { text: "x".into(), font: "Arial".into(), color: 0, opacity: 0.5, diagonal: true }))),
        ("line numbers", &words, 0, 0, |e, s| e.set_line_numbers(s, Some(LineNumbers::default()))),
        ("paragraph without line numbers", &words, 0, 0, |e, s| e.set_paragraph_line_numbers(s, false)),
        ("paragraph without hyphens", &words, 0, 0, |e, s| e.set_paragraph_hyphenation(s, false)),
        ("numbers of the notes", &words, 0, 0, |e, s| e.set_note_numbering(s, false, &NoteNumbering { start: 5, ..Default::default() })),
        ("line of the notes", &words, 0, 0, |e, s| e.set_note_line(s, Some(NoteLine::NONE))),
        ("tab stops", &words, 0, 0, |e, s| e.tab_stops(s, &[TabStop { pos: 50., kind: Align::Left, decimal: false, leader: None }])),
        ("restart a list", "<w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr><w:r><w:t>a</w:t></w:r></w:p>", 0, 0, |e, s| e.restart_list(s, Some(4))),
        ("a named section", &words, 0, 7, |e, s| e.insert_named_section(s, &NamedSection { name: "x".into(), ..Default::default() })),
        ("widths of columns", &two, 0, 0, |e, s| e.column_widths(s.0, &[50., 90.])),
        ("widths shared out", &two, 0, 0, |e, s| e.distribute_columns(s, &[50., 90.])),
        ("formula of a table", &two, 0, 0, |e, s| e.insert_table_formula(s, "SUM(LEFT)", None)),
        ("a condition", &words, 3, 3, |e, s| e.insert_merge_field(s, "x")),
        ("text of a shape", &shape, 0, 0, |e, s| { let k = obj(e, s); e.set_shape_text(s, k, "new") }),
        ("fill of a shape", &shape, 0, 0, |e, s| { let k = obj(e, s); e.object_fill(s, k, Some(0xff)) }),
        ("border of a shape", &shape, 0, 0, |e, s| { let k = obj(e, s); e.object_border(s, k, None) }),
        ("size of a shape", &shape, 0, 0, |e, s| { let k = obj(e, s); e.object_size(s, k, 30., 30.) }),
        ("text for who cannot see it", &shape, 0, 0, |e, s| { let k = obj(e, s); e.set_alt_text(s, k, "x") }),
        ("link of a shape", &shape, 0, 0, |e, s| { let k = obj(e, s); e.set_object_link(s, k, Some("https://example.org")) }),
        ("wrapping", &shape, 0, 0, |e, s| { let k = obj(e, s); e.wrap(s, k, Wrapper::TopAndBottom) }),
    ];
    let old = field("FORMTEXT", &r("abc")).replacen("<w:fldChar w:fldCharType=\"begin\"/>", "<w:fldChar w:fldCharType=\"begin\"><w:ffData><w:name w:val=\"t\"/><w:enabled/><w:textInput/></w:ffData></w:fldChar>", 1);
    let check = field("FORMCHECKBOX", "").replacen("<w:fldChar w:fldCharType=\"begin\"/>", "<w:fldChar w:fldCharType=\"begin\"><w:ffData><w:name w:val=\"c\"/><w:enabled/><w:checkBox><w:sizeAuto/><w:default w:val=\"0\"/></w:checkBox></w:ffData></w:fldChar>", 1);
    let (old, check) = (p(&(r("a") + &old)), p(&(r("a") + &check)));
    let forms: Vec<(&str, &str, u32, u32, Make)> = vec![
        ("an old text field", &old, 0, 0, |e, _| { let f = e.next_form((e.start(), e.start()), false).unwrap(); e.set_form(&f, FormValue::Text("new".into())) }),
        ("an old box", &check, 0, 0, |e, _| { let f = e.next_form((e.start(), e.start()), false).unwrap(); e.set_form(&f, FormValue::Check(true)) }),
    ];
    let v: Vec<String> = cases.into_iter().chain(forms).filter_map(|(n, b, i, j, f)| done(n, b, i, j, f)).collect();
    assert!(v.is_empty(), "{}", v.join("\n"));
}
