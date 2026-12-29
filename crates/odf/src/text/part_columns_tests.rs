//! Columns on only a part of the text, through ODT and back.
use super::tests::well_formed;
use super::*;
use document::edit::{Editor, HeaderText, Selection, TextPos};
use document::{Document, Start};

const FILL: &str = "Text long enough to take several lines in a narrow column, so that both of them have something. ";

fn open(b: &[u8]) -> Document {
    Document::from_package(&mut ooxml::Package::from_bytes(b.to_vec()).unwrap()).unwrap()
}
/// The columns of each section, whether it goes on in the same page, and the words that start its paragraphs.
fn parts(d: &Document) -> Vec<(usize, bool, String)> {
    let first = |s: &document::Section| {
        let mut v = vec![];
        document::paragraphs(&s.blocks, &mut |p| v.extend(p.text().split_whitespace().next().map(String::from)));
        v.join(" ")
    };
    d.sections.iter().map(|s| (s.columns, s.start == Start::Continuous, first(s))).collect()
}
/// Six paragraphs, the fourth on a new page of its own section, with a note in the second and a header.
fn six() -> (Editor, Vec<u32>) {
    let mut e = Editor::blank();
    let mut s = (e.start(), e.start());
    for i in 1..=6 {
        if i > 1 {
            s = if i == 4 { e.section_break(s).unwrap() } else { e.split(s).unwrap() };
        }
        s = e.write(s, &format!("P{i} {}", FILL.repeat(4)), &[]).unwrap();
    }
    let mut v = vec![];
    let mut q = Some(e.start().p);
    while let Some(p) = q {
        v.push(p);
        q = e.neighbor(p, 1);
    }
    let at = TextPos { p: v[1], i: 2 };
    let n = e.insert_note((at, at), false).unwrap();
    e.write(n, "The note", &[]).unwrap();
    e.set_header_text((e.start(), e.start()), false, &HeaderText { zones: ["The header".into(), String::new(), String::new()], more: false }).unwrap();
    (e, v)
}
fn whole(e: &Editor, a: u32, b: u32) -> Selection {
    (TextPos { p: a, i: 0 }, TextPos { p: b, i: e.len(b) })
}

/// Which paragraphs are chosen, and what there is afterwards.
fn cases() -> Vec<(&'static str, (usize, usize), Vec<(usize, bool, &'static str)>)> {
    vec![
        ("middle", (1, 1), vec![(1, false, "P1"), (2, true, "P2"), (1, true, "P3"), (1, false, "P4 P5 P6")]),
        ("start", (0, 0), vec![(2, false, "P1"), (1, true, "P2 P3"), (1, false, "P4 P5 P6")]),
        ("page", (3, 4), vec![(1, false, "P1 P2 P3"), (2, false, "P4 P5"), (1, true, "P6")]),
        ("end", (4, 5), vec![(1, false, "P1 P2 P3"), (1, false, "P4"), (2, true, "P5 P6"), (1, true, "")]),
        ("across", (2, 3), vec![(1, false, "P1 P2"), (2, true, "P3"), (2, false, "P4"), (1, true, "P5 P6")]),
    ]
}

#[test]
fn part_of_the_text_in_columns_and_back() {
    for (name, (a, b), wanted) in cases() {
        let (mut e, v) = six();
        e.columns(whole(&e, v[a], v[b]), 2).unwrap();
        let wanted: Vec<_> = wanted.into_iter().map(|x| (x.0, x.1, x.2.to_string())).collect();
        assert_eq!(parts(&e.doc), wanted, "{name}");
        assert!(e.doc.sections.iter().all(|s| s.headers[0].is_some()), "{name}");
        let o = from_docx(&e.bytes().unwrap()).unwrap();
        well_formed(&o.bytes);
        let content = String::from_utf8(ooxml::Package::from_bytes(o.bytes.clone()).unwrap().part("content.xml").unwrap().to_vec()).unwrap();
        assert_eq!(content.matches("<text:section ").count(), wanted.iter().filter(|x| x.0 == 2).count(), "{name}");
        let again = open(&to_docx(&o.bytes).unwrap().bytes);
        assert_eq!(parts(&again), wanted, "{name}");
        assert!(again.sections.iter().all(|s| s.headers[0].is_some()) && again.notes.len() == e.doc.notes.len(), "{name}");
        // A page of its own only where it had it.
        assert_eq!(content.matches("style:master-page-name=").count(), 1, "{name}");
    }
}

/// Writes the cases into `$COLUMNS_DIR`, to look at them in LibreOffice.
#[test]
#[ignore]
fn write_for_libreoffice() {
    let Ok(dir) = std::env::var("COLUMNS_DIR") else { return };
    for (name, (a, b), _) in cases() {
        let (mut e, v) = six();
        e.columns(whole(&e, v[a], v[b]), 2).unwrap();
        let docx = e.bytes().unwrap();
        std::fs::write(format!("{dir}/{name}.odt"), from_docx(&docx).unwrap().bytes).unwrap();
        std::fs::write(format!("{dir}/{name}.docx"), docx).unwrap();
    }
}

/// With endnotes, a page in columns closes LibreOffice: they go in sections. Without them, in the page.
#[test]
fn a_page_in_columns_with_endnotes_uses_sections() {
    for end in [false, true] {
        let mut e = Editor::blank();
        let s = e.write((e.start(), e.start()), "One two", &[]).unwrap();
        e.columns(s, 2).unwrap();
        let s = (e.start(), e.start());
        e.insert_note(s, end).unwrap();
        let before = parts(&e.doc);
        let o = from_docx(&e.bytes().unwrap()).unwrap();
        let mut q = ooxml::Package::from_bytes(o.bytes.clone()).unwrap();
        let mut has = |part: &str, t: &str| String::from_utf8(q.part(part).unwrap().to_vec()).unwrap().contains(t);
        assert_eq!((has("content.xml", "<text:section "), has("styles.xml", "<style:columns ")), (end, !end));
        assert_eq!(parts(&open(&to_docx(&o.bytes).unwrap().bytes)), before);
    }
}

/// The empty paragraph that ends a section before columns took no height here and was one more line in LibreOffice.
#[test]
fn what_ends_a_section_is_not_an_empty_line() {
    let lines = |b: &[u8]| {
        let x = String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part("content.xml").unwrap().to_vec()).unwrap();
        x.matches("<text:p ").count() + x.matches("<text:p>").count()
    };
    let mut e = Editor::blank();
    let s = e.write((e.start(), e.start()), "Title", &[]).unwrap();
    let s = e.split(s).unwrap();
    let s = e.section_break(s).unwrap();
    e.write(s, "Below", &[]).unwrap();
    let last = e.doc.sections.len() - 1;
    let at = e.doc.sections.iter().map(|s| s.blocks.len()).collect::<Vec<_>>();
    assert_eq!((last, at), (1, vec![2, 1]));
    let odt = from_docx(&e.bytes().unwrap()).unwrap().bytes;
    assert_eq!(lines(&odt), 2);
    // An empty line of an ODT there is still one, here and once saved again.
    let mut p = ooxml::Package::from_bytes(odt).unwrap();
    let x = String::from_utf8(p.part("content.xml").unwrap().to_vec()).unwrap();
    let k = x.find("</text:p>").unwrap() + "</text:p>".len();
    p.set("content.xml", format!("{}<text:p/>{}", &x[..k], &x[k..]).into_bytes());
    let docx = to_docx(&p.write().unwrap()).unwrap().bytes;
    let d = open(&docx);
    assert_eq!(d.sections[0].blocks.len(), 3);
    assert_eq!(lines(&from_docx(&docx).unwrap().bytes), 3);
}

/// After a page break it is the one that makes the empty page: without it, that page was lost.
#[test]
fn what_ends_a_section_after_a_page_break_stays() {
    let mut e = Editor::blank();
    let s = e.write((e.start(), e.start()), "Title", &[]).unwrap();
    let s = e.page_break(s).unwrap();
    let s = e.section_break(s).unwrap();
    e.write(s, "Below", &[]).unwrap();
    let count = |d: &Document| d.sections.iter().map(|s| s.blocks.len()).collect::<Vec<_>>();
    let before = count(&e.doc);
    let odt = from_docx(&e.bytes().unwrap()).unwrap().bytes;
    assert_eq!(count(&open(&to_docx(&odt).unwrap().bytes)), before);
}
