//! Paragraph breaks inserted and deleted with tracking.
use super::tests::{odt, well_formed};
use super::*;
use document::edit::{Editor, TextPos};
use ooxml::Package;

fn info(who: &str) -> String {
    format!("<office:change-info><dc:creator>{who}</dc:creator><dc:date>2026-01-02T03:04:05</dc:date></office:change-info>")
}
fn deleted(id: u32, who: &str, body: &str) -> String {
    format!("<text:changed-region text:id=\"c{id}\"><text:deletion>{}{body}</text:deletion></text:changed-region>", info(who))
}
fn inserted(id: u32, who: &str) -> String {
    format!("<text:changed-region text:id=\"c{id}\"><text:insertion>{}</text:insertion></text:changed-region>", info(who))
}
fn file(regions: &str, body: &str) -> Vec<u8> {
    odt("", "", &format!("<text:tracked-changes>{regions}</text:tracked-changes>{body}"), "")
}
fn open(odt: &[u8]) -> Editor {
    Editor::new(to_docx(odt).unwrap().bytes).unwrap()
}
/// The paragraphs with all the changes accepted, or rejected.
fn decided(odt: &[u8], accept: bool) -> Vec<String> {
    resolved(open(odt), accept)
}
fn resolved(mut e: Editor, accept: bool) -> Vec<String> {
    let s = (e.start(), e.start());
    e.resolve_all_changes(s, accept).unwrap();
    assert!(!e.doc.has_changes);
    let text = |c: &document::Run| if let document::RunContent::Text(t) = &c.content { t.to_string() } else { String::new() };
    let mut v = vec![];
    document::paragraphs(&e.doc.sections[0].blocks, &mut |p| v.push(p.chunks.iter().map(text).collect::<String>()));
    v
}
fn saved(odt: &[u8]) -> Vec<u8> {
    let b = from_docx(&open(odt).bytes().unwrap()).unwrap().bytes;
    well_formed(&b);
    b
}
/// What LibreOffice shows of each file, also after opening and saving it twice.
fn check(name: &str, odt: &[u8], accepted: &[&str], rejected: &[&str]) {
    let (one, two) = (saved(odt), saved(&saved(odt)));
    for (k, b) in [odt, &one, &two].into_iter().enumerate() {
        assert_eq!(decided(b, true), accepted, "{name}, accepted, saved {k} times");
        assert_eq!(decided(b, false), rejected, "{name}, rejected, saved {k} times");
    }
}
const C1: &str = "<text:change text:change-id=\"c1\"/>";

#[test]
fn deleted_breaks_come_back() {
    let one = |region: &str, body: &str| file(&deleted(1, "Ana", region), body);
    let b = one("<text:p>two</text:p><text:p/>", &format!("<text:p>one</text:p><text:p>{C1}three</text:p>"));
    check("a whole paragraph", &b, &["one", "three"], &["one", "two", "three"]);
    let b = one("<text:p>two</text:p><text:p/><text:p>three</text:p><text:p/>", &format!("<text:p>one</text:p><text:p>{C1}four</text:p>"));
    check("several, one of them empty", &b, &["one", "four"], &["one", "two", "", "three", "four"]);
    let b = one("<text:p> end</text:p><text:p>start </text:p>", &format!("<text:p>one{C1}two</text:p>"));
    check("from the middle of one to that of another", &b, &["onetwo"], &["oneend", "start two"]);
    let b = one("<text:p/><text:p/>", &format!("<text:p>one{C1}two</text:p>"));
    check("only the break", &b, &["onetwo"], &["one", "two"]);
    let b = one("<text:p>b</text:p><text:p/>", &format!("<text:list><text:list-item><text:p>a</text:p></text:list-item><text:list-item><text:p>{C1}c</text:p></text:list-item></text:list><text:p>x</text:p>"));
    check("in a list", &b, &["a", "c", "x"], &["a", "b", "c", "x"]);
    let b = one(
        "<text:p>b</text:p><text:p/>",
        &format!("<text:p>x</text:p><table:table><table:table-column/><table:table-row><table:table-cell><text:p>a</text:p><text:p>{C1}c</text:p></table:table-cell></table:table-row></table:table><text:p>y</text:p>"),
    );
    check("in a cell", &b, &["x", "a", "c", "y"], &["x", "a", "b", "c", "y"]);
}

/// The paragraph they are in starts a page, or has a drop cap: only the first one does.
#[test]
fn deleted_breaks_after_a_page_break_or_a_drop_cap() {
    let page = "<style:paragraph-properties fo:break-before=\"page\"/>";
    let cap = "<style:paragraph-properties><style:drop-cap style:lines=\"2\" style:length=\"1\"/></style:paragraph-properties>";
    for (p, name) in [(page, "page"), (cap, "drop cap")] {
        let style = format!("<style:style style:name=\"P1\" style:family=\"paragraph\" style:parent-style-name=\"Standard\">{p}</style:style>");
        let b = odt("", &style, &format!("<text:tracked-changes>{}</text:tracked-changes><text:p>zero</text:p><text:p text:style-name=\"P1\">one{C1}two</text:p>", deleted(1, "Ana", "<text:p>x</text:p><text:p>y</text:p>")), "");
        let twice = saved(&saved(&b));
        let c = String::from_utf8(Package::from_bytes(twice).unwrap().part("content.xml").unwrap().to_vec()).unwrap();
        assert!(c.contains("<text:p>x</text:p><text:p>y</text:p></text:deletion>") && c.matches("text:change-id").count() == 1, "{name}: {c}");
        assert!(c.matches("break-before=\"page\"").count() + c.matches("<style:drop-cap").count() == 1, "{name}: {c}");
    }
}

#[test]
fn inserted_breaks_go_away() {
    let b = file(&inserted(1, "Ana"), "<text:p>one<text:change-start text:change-id=\"c1\"/> new</text:p><text:p>whole</text:p><text:p>start <text:change-end text:change-id=\"c1\"/>two</text:p>");
    check("inserted", &b, &["one new", "whole", "start two"], &["onetwo"]);
}

#[test]
fn breaks_of_several_authors() {
    let regions = deleted(1, "Ana", "<text:p>b</text:p><text:p/>") + &deleted(2, "Luis", "<text:p>c</text:p><text:p/>") + &inserted(3, "Eva");
    let b = file(&regions, &format!("<text:p>a</text:p><text:p>{C1}<text:change text:change-id=\"c2\"/><text:change-start text:change-id=\"c3\"/>new<text:change-end text:change-id=\"c3\"/>d</text:p>"));
    check("authors", &b, &["a", "newd"], &["a", "b", "c", "d"]);
    let d = Package::from_bytes(to_docx(&saved(&b)).unwrap().bytes).unwrap().part("word/document.xml").unwrap();
    let d = String::from_utf8(d.to_vec()).unwrap();
    for who in ["Ana", "Luis"] {
        assert!(d.contains(&format!("w:author=\"{who}\" w:date=\"2026-01-02T03:04:05Z\"/></w:rPr>")), "the end of a paragraph is of {who}: {d}");
    }
}

/// What is deleted in Writer, from the middle of a paragraph to that of another, and a paragraph that is written.
#[test]
fn breaks_changed_in_the_editor() {
    let mut e = Editor::blank();
    let mut s = (e.start(), e.start());
    for t in ["one", "two", "three"] {
        s = e.write(s, t, &[]).unwrap();
        s = e.split(s).unwrap();
    }
    e.doc.track_changes = true;
    let a = e.start();
    let c = e.neighbor(e.neighbor(a.p, 1).unwrap(), 1).unwrap();
    e.delete((TextPos { p: a.p, i: 1 }, TextPos { p: c, i: 2 })).unwrap();
    let end = TextPos { p: c, i: e.len(c) };
    let s = e.split((end, end)).unwrap();
    e.write(s, "new", &[]).unwrap();
    let docx = e.bytes().unwrap();
    let (yes, no) = (["oree", "new", ""], ["one", "two", "three", ""]);
    let of = |b: &[u8], accept| resolved(Editor::new(b.to_vec()).unwrap(), accept);
    assert_eq!((of(&docx, true), of(&docx, false)), (yes.map(String::from).to_vec(), no.map(String::from).to_vec()), "before saving");
    check("written in Writer", &from_docx(&docx).unwrap().bytes, &yes, &no);
}

/// A region belongs to one place: a small file cannot ask for a long one again and again, not even inside itself.
#[test]
fn many_regions_and_repeated_ones() {
    let n = 20_000;
    let regions: String = (0..n).map(|i| deleted(i, "Ana", "<text:p>x</text:p><text:p/>")).collect();
    let body: String = (0..n).map(|i| format!("<text:change text:change-id=\"c{i}\"/>")).collect();
    let t = std::time::Instant::now();
    let b = saved(&file(&regions, &format!("<text:p>{body}end</text:p>")));
    let d = to_docx(&b).unwrap().bytes;
    assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
    let e = Editor::new(d).unwrap();
    let mut k = 0;
    document::paragraphs(&e.doc.sections[0].blocks, &mut |_| k += 1);
    assert_eq!(k, n as usize + 1);

    let long = "<text:p>x</text:p>".repeat(1000);
    let b = file(&deleted(1, "Ana", &format!("{long}<text:p>{C1}{C1}</text:p>")), &format!("<text:p>{}</text:p>", C1.repeat(1000)));
    let mut k = 0;
    document::paragraphs(&open(&b).doc.sections[0].blocks, &mut |_| k += 1);
    assert!(k < 20_000, "{k}");
}
