//! Paragraph breaks inserted and deleted with tracking.
use super::tests::{odt, well_formed};
use super::model::{Block, Ins};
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
        // In DOCX the drop cap is a paragraph of its own.
        let (yes, no): (&[&str], &[&str]) = if name == "page" { (&["zero", "onetwo"], &["zero", "onex", "ytwo"]) } else { (&["zero", "o", "netwo"], &["zero", "o", "nex", "ytwo"]) };
        check(name, &b, yes, no);
        let twice = saved(&saved(&b));
        let c = String::from_utf8(Package::from_bytes(twice).unwrap().part("content.xml").unwrap().to_vec()).unwrap();
        assert!(c.contains(">x</text:p><text:p ") && c.contains(">y</text:p></text:deletion>") && c.matches("text:change-id").count() == 1, "{name}: {c}");
        assert!(c.matches("break-before=\"page\"").count() + c.matches("<style:drop-cap").count() == 1, "{name}: {c}");
    }
}

/// A chapter that starts a page is deleted: the next one goes on starting its own, and a page is not given
/// to what had none.
#[test]
fn a_deleted_chapter_leaves_the_page_of_the_next() {
    let style = |n: &str, page: bool| format!("<style:style style:name=\"{n}\" style:family=\"paragraph\" style:parent-style-name=\"Standard\"><style:paragraph-properties{}/></style:style>", if page { " fo:break-before=\"page\"" } else { "" });
    let auto = style("P1", true) + &style("P2", false);
    let pages = |b: &[u8], accept: bool| {
        let mut e = open(b);
        let s = (e.start(), e.start());
        e.resolve_all_changes(s, accept).unwrap();
        let mut v = vec![];
        document::paragraphs(&e.doc.sections[0].blocks, &mut |p| v.push(p.prop.page_break_before));
        v
    };
    for (first, had) in [("P1", true), ("P2", false)] {
        let region = format!("<text:p text:style-name=\"{first}\">two</text:p><text:p text:style-name=\"Standard\">end</text:p><text:p text:style-name=\"P1\"/>");
        let b = odt("", &auto, &format!("<text:tracked-changes>{}</text:tracked-changes><text:p>one</text:p><text:p text:style-name=\"P1\">{C1}three</text:p>", deleted(1, "Ana", &region)), "");
        check(first, &b, &["one", "three"], &["one", "two", "end", "three"]);
        for (k, b) in [b.clone(), saved(&b), saved(&saved(&b))].iter().enumerate() {
            assert_eq!(pages(b, true), [false, true], "{first}, saved {k} times");
            assert_eq!(pages(b, false), [false, had, false, true], "{first}, saved {k} times");
        }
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

fn styles_of(odt: &[u8]) -> Vec<(String, u8)> {
    let mut e = open(odt);
    let s = (e.start(), e.start());
    e.resolve_all_changes(s, false).unwrap();
    let d = Package::from_bytes(e.bytes().unwrap()).unwrap().part("word/document.xml").unwrap().to_vec();
    let d = String::from_utf8(d).unwrap();
    d.split("<w:p>").skip(1).map(|p| (p.split("<w:pStyle w:val=\"").nth(1).map_or(String::new(), |s| s.split('"').next().unwrap().into()), p.matches("<w:jc w:val=\"center\"/>").count() as u8)).collect()
}
/// LibreOffice reads how each paragraph of a deletion was, although it writes them all as the one they are in.
#[test]
fn deleted_breaks_between_styles() {
    let own = "<style:style style:name=\"P1\" style:family=\"paragraph\" style:parent-style-name=\"Standard\"><style:paragraph-properties fo:text-align=\"center\"/></style:style>";
    let quote = "<style:style style:name=\"Quote\" style:family=\"paragraph\" style:parent-style-name=\"Standard\"/>";
    let region = "<text:h text:style-name=\"Heading_20_1\" text:outline-level=\"1\">x</text:h><text:p text:style-name=\"Quote\">cite</text:p><text:p text:style-name=\"P1\"/>";
    let b = odt(quote, own, &format!("<text:tracked-changes>{}</text:tracked-changes><text:h text:style-name=\"Heading_20_1\" text:outline-level=\"1\">title{C1}body</text:h>", deleted(1, "Ana", region)), "");
    check("styles", &b, &["titlebody"], &["titlex", "cite", "body"]);
    let v = styles_of(&b);
    assert!(v.len() == 3 && v[0].0.contains("eading") && v[1].0 == "Quote" && !v[2].0.contains("eading") && v[2].1 == 1, "{v:?}");
    assert_eq!((styles_of(&saved(&b)), styles_of(&saved(&saved(&b)))), (v.clone(), v));

    // From Writer: a heading joined with the text after it.
    let mut e = Editor::blank();
    let s = (e.start(), e.start());
    let s = e.write(s, "title", &[]).unwrap();
    let s = e.split(s).unwrap();
    e.write(s, "body", &[]).unwrap();
    let a = e.start();
    e.paragraphs_with((a, a), &document::edit::ParaFormat::Style("+heading 1".into())).unwrap();
    e.doc.track_changes = true;
    let c = e.neighbor(a.p, 1).unwrap();
    e.delete((TextPos { p: a.p, i: 5 }, TextPos { p: c, i: 0 })).unwrap();
    let r = from_docx(&e.bytes().unwrap()).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    check("a heading and its text", &r.bytes, &["titlebody"], &["title", "body"]);
    let v = styles_of(&r.bytes);
    assert!(v[0].0.contains("eading") && !v[1].0.contains("eading"), "{v:?}");
}
/// Between a list and what is not in it, and what cannot be one paragraph, which stays in two and is said.
#[test]
fn a_deleted_break_after_a_list() {
    let item = "<w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr><w:rPr><w:del w:id=\"1\" w:author=\"Ana\" w:date=\"2026-01-02T03:04:05Z\"/></w:rPr></w:pPr><w:r><w:t>item</w:t></w:r></w:p>";
    let list = "<w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>";
    let of = |next: &str| from_docx(&super::tests_roundtrip::docx(&format!("{item}{next}"), "", "", list, "")).unwrap();
    let r = of("<w:p><w:r><w:t>text</w:t></w:r></w:p>");
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    assert_eq!((decided(&r.bytes, true), decided(&r.bytes, false)), (vec!["itemtext".to_string()], vec!["item".to_string(), "text".to_string()]));
    let r = of("<w:p><w:r><w:t>te</w:t><w:br w:type=\"page\"/><w:t>xt</w:t></w:r></w:p>");
    assert!(r.warnings.iter().any(|w| w.contains("salto de párrafo eliminado")), "{:?}", r.warnings);
    let r = of(item);
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    assert_eq!(decided(&r.bytes, true), ["itemitem"]);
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
    let t = testdir::CpuTimer::start();
    let b = saved(&file(&regions, &format!("<text:p>{body}end</text:p>")));
    let d = to_docx(&b).unwrap().bytes;
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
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

/// The text of every paragraph, also in cells and with the notes in brackets, and how many tables there are.
fn seen(odt: &[u8], accept: bool) -> (Vec<String>, usize) {
    fn walk(b: &[Block], v: &mut Vec<String>, tables: &mut usize) {
        for x in b {
            match x {
                Block::P(p) => {
                    let mut s = String::new();
                    for i in &p.ins {
                        match i {
                            Ins::Text { t, pc, .. } if pc.bold == Some(true) => s += &format!("*{t}*"),
                            Ins::Text { t, .. } => s += t,
                            Ins::Note { body, .. } => {
                                let mut n = vec![];
                                walk(body, &mut n, tables);
                                s += &format!("[{}]", n.join(" ").trim());
                            }
                            Ins::CommentStart(_) => s.push('<'),
                            Ins::BookmarkStart(_) => s.push('{'),
                            _ => {}
                        }
                    }
                    v.push(if p.list.is_some() { format!("- {s}") } else { s });
                }
                Block::T(t) => {
                    *tables += 1;
                    t.rows.iter().flat_map(|r| &r.cells).for_each(|c| walk(&c.blocks, v, tables));
                }
                Block::Index(x) => {
                    walk(&x.title, v, tables);
                    walk(&x.blocks, v, tables);
                }
                Block::Open(_) | Block::Close(_) => {}
            }
        }
    }
    let mut e = open(odt);
    let s = (e.start(), e.start());
    e.resolve_all_changes(s, accept).unwrap();
    let d = docx_read::read(&e.bytes().unwrap()).unwrap();
    let (mut v, mut n) = (vec![], 0);
    d.sections.iter().for_each(|s| walk(&s.blocks, &mut v, &mut n));
    (v, n)
}
#[track_caller]
fn check_seen(b: &[u8], accepted: (&[&str], usize), rejected: (&[&str], usize)) {
    let own = |x: (&[&str], usize)| (x.0.iter().map(|s| s.to_string()).collect::<Vec<_>>(), x.1);
    let (one, two) = (saved(b), saved(&saved(b)));
    for (k, b) in [b, &one, &two].into_iter().enumerate() {
        assert_eq!(seen(b, true), own(accepted), "accepted, saved {k} times");
        assert_eq!(seen(b, false), own(rejected), "rejected, saved {k} times");
    }
}
const TABLE: &str = "<table:table><table:table-column/><table:table-row><table:table-cell><text:p>a</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell><text:p>b</text:p></table:table-cell></table:table-row></table:table>";

/// As LibreOffice writes them: what was deleted over a table, a list or a section was lost on opening.
#[test]
fn deletions_over_tables_lists_and_sections() {
    let one = |region: &str, body: &str| file(&deleted(1, "Ana", region), body);
    let b = one(&format!("<text:p>two</text:p>{TABLE}<text:p>three</text:p><text:p/>"), &format!("<text:p>one</text:p><text:p>{C1}four</text:p>"));
    check_seen(&b, (&["one", "four"], 0), (&["one", "two", "a", "b", "three", "four"], 1));
    let b = one(&format!("{TABLE}<text:p/>"), &format!("<text:p>one</text:p><text:p>{C1}four</text:p>"));
    check_seen(&b, (&["one", "four"], 0), (&["one", "a", "b", "four"], 1));
    let list = "<text:list><text:list-item><text:p>i</text:p></text:list-item><text:list-item><text:p>j</text:p></text:list-item></text:list>";
    let b = one(&format!("<text:p>two</text:p>{list}<text:p/>"), &format!("<text:p>one</text:p><text:p>{C1}four</text:p>"));
    check_seen(&b, (&["one", "four"], 0), (&["one", "two", "- i", "- j", "four"], 0));
    let b = one(&format!("<text:p>two</text:p>{list}"), &format!("<text:p>one</text:p><text:list><text:list-item><text:p>{C1}rest</text:p></text:list-item></text:list>"));
    check_seen(&b, (&["one", "- rest"], 0), (&["one", "two", "- i", "- jrest"], 0));
    let b = one("<text:p>two</text:p><text:section text:name=\"S\"><text:p>in</text:p></text:section><text:p/>", &format!("<text:p>{C1}four</text:p>"));
    check_seen(&b, (&["four"], 0), (&["two", "in", "four"], 0));
}

/// A note, the bold, a comment and a bookmark go away with the text they were in, and come back with it.
#[test]
fn what_deleted_text_had_goes_with_it() {
    let note = "<text:note text:id=\"n\" text:note-class=\"footnote\"><text:note-citation>1</text:note-citation><text:note-body><text:p>n</text:p></text:note-body></text:note>";
    let auto = "<style:style style:name=\"B\" style:family=\"text\"><style:text-properties fo:font-weight=\"bold\"/></style:style>";
    let region = format!("<text:p>x{note}<text:span text:style-name=\"B\">y</text:span><office:annotation office:name=\"c\"><dc:creator>Ana</dc:creator><text:p>k</text:p></office:annotation>z<office:annotation-end office:name=\"c\"/><text:bookmark-start text:name=\"m\"/>w<text:bookmark-end text:name=\"m\"/></text:p>");
    let b = odt("", auto, &format!("<text:tracked-changes>{}</text:tracked-changes><text:p>one{C1}two</text:p>", deleted(1, "Ana", &region)), "");
    check_seen(&b, (&["onetwo"], 0), (&["onex[n]*y*<z{wtwo"], 0));
    let s = part(&saved(&b));
    let live = s.split("</text:tracked-changes>").nth(1).unwrap();
    assert!(!live.contains("text:note") && !live.contains("office:annotation") && !live.contains("text:bookmark"), "{live}");

    // A link that starts before the deletion and ends inside it: the file is still well formed.
    let link = |k: &str| format!("<text:a xlink:type=\"simple\" xlink:href=\"https://a.org/\">{k}</text:a>");
    let b = one_region(&format!("<text:p>x{}y</text:p>", link("l")), &format!("<text:p>{}</text:p>", link(&format!("a{C1}b"))));
    check_seen(&b, (&["ab"], 0), (&["axlyb"], 0));
}
fn one_region(region: &str, body: &str) -> Vec<u8> {
    file(&deleted(1, "Ana", region), body)
}
fn part(b: &[u8]) -> String {
    String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part("content.xml").unwrap().to_vec()).unwrap()
}

/// An index deleted whole goes away with the text around it, and a heading deleted alone is still one.
#[test]
fn a_deleted_index_and_a_deleted_heading() {
    let index = "<text:table-of-content text:name=\"T\"><text:table-of-content-source text:outline-level=\"3\"/><text:index-body><text:index-title text:name=\"H\"><text:p>Index</text:p></text:index-title><text:p>first</text:p><text:p>second</text:p></text:index-body></text:table-of-content>";
    let b = one_region(&format!("<text:p>two</text:p>{index}<text:p/>"), &format!("<text:p>one</text:p><text:p>{C1}four</text:p>"));
    // In Writer the paragraph with the end of its field stays, empty.
    check_seen(&b, (&["one", "", "four"], 0), (&["one", "two", "Index", "first", "second", "four"], 0));
    let live = part(&saved(&b));
    let live = live.split("</text:tracked-changes>").nth(1).unwrap();
    assert!(!live.contains("table-of-content") && live.matches("<text:p").count() == 2, "{live}");
    let b = one_region("<text:h text:style-name=\"Heading_20_1\" text:outline-level=\"1\">title</text:h>", &format!("<text:h text:style-name=\"Heading_20_1\" text:outline-level=\"1\">{C1}</text:h>"));
    let region = part(&saved(&b)).split("</text:deletion>").next().unwrap().to_string();
    assert!(region.contains("<text:h "), "{region}");
}

/// An insertion with notes and a table is one: with an end inside the note, or one for each cell,
/// LibreOffice left them there when it was rejected.
#[test]
fn an_insertion_with_a_note_and_a_table() {
    let note = "<text:note text:id=\"n\" text:note-class=\"footnote\"><text:note-citation>1</text:note-citation><text:note-body><text:p>n</text:p></text:note-body></text:note>";
    let b = file(&inserted(1, "Ana"), &format!("<text:p>one<text:change-start text:change-id=\"c1\"/>x{note}y</text:p>{TABLE}<text:p>z<text:change-end text:change-id=\"c1\"/>two</text:p>"));
    check_seen(&b, (&["onex[n]y", "a", "b", "ztwo"], 1), (&["onetwo"], 0));
    let s = part(&saved(&b));
    for inside in ["text:note-body", "table:table"] {
        let x = s.split(&format!("<{inside}")).nth(1).unwrap().split(&format!("</{inside}>")).next().unwrap();
        assert!(!x.contains("text:change"), "{x}");
    }
}

/// What was changed later in a table that was inserted is not lost for writing it as one insertion.
#[test]
fn a_change_of_format_in_an_inserted_table() {
    let format = format!("<text:changed-region text:id=\"c2\"><text:format-change>{}</text:format-change></text:changed-region>", info("Eva"));
    let table = TABLE.replace("<text:p>a</text:p>", "<text:p><text:change-start text:change-id=\"c2\"/>a<text:change-end text:change-id=\"c2\"/></text:p>");
    let body = |table: &str| format!("<text:p>one<text:change-start text:change-id=\"c1\"/>x</text:p>{table}<text:p>z<text:change-end text:change-id=\"c1\"/>two</text:p>");
    let b = file(&(inserted(1, "Ana") + &format), &body(&table));
    check_seen(&b, (&["onex", "a", "b", "ztwo"], 1), (&["onetwo"], 0));
    for s in [part(&saved(&b)), part(&saved(&saved(&b)))] {
        assert!(s.matches("<text:format-change").count() == 1 && s.contains("Eva"), "{s}");
    }
}

/// A row inserted, and another deleted, as LibreOffice says it: with all its text and a mark in its style.
#[test]
fn tracked_rows() {
    let auto = "<style:style style:name=\"R\" style:family=\"table-row\"><style:table-row-properties loext:text-changes-only=\"false\"/></style:style>";
    let row = |style: &str, text: &str| format!("<table:table-row{style}><table:table-cell><text:p>{text}</text:p></table:table-cell></table:table-row>");
    let style = " table:style-name=\"R\"";
    let rows = [row("", "a"), row(style, "<text:change-start text:change-id=\"c2\"/>b<text:change-end text:change-id=\"c2\"/>"), row(style, C1)].concat();
    let b = odt("", auto, &format!("<text:tracked-changes>{}{}</text:tracked-changes><table:table><table:table-column/>{rows}</table:table><text:p>x</text:p>", deleted(1, "Ana", "<text:p>c</text:p>"), inserted(2, "Ana")), "");
    check_seen(&b, (&["a", "b", "x"], 1), (&["a", "c", "x"], 1));
    let s = part(&saved(&b));
    let marked = s.split("<style:style ").filter(|s| s.contains("text-changes-only=\"false\"")).count();
    assert!(marked == 1 && s.matches("<table:table-row table:style-name").count() == 2, "{s}");
}

/// The links of an index made by LibreOffice are not painted as the others.
#[test]
fn the_links_of_an_index_keep_their_style() {
    let link = "<text:a xlink:type=\"simple\" xlink:href=\"#__RefHeading___Toc27_4\" text:style-name=\"Index_20_Link\" text:visited-style-name=\"Index_20_Link\">one</text:a>";
    let s = part(&saved(&file("", &format!("<text:p>{link}</text:p>"))));
    assert!(s.contains("xlink:href=\"#__RefHeading___Toc27_4\" text:style-name=\"Index_20_Link\""), "{s}");
    // And there is one, however many times it is saved.
    let mut b = file("", &format!("<text:p>{link}</text:p>"));
    for turn in 0..4 {
        b = saved(&b);
        let styles = String::from_utf8(Package::from_bytes(b.clone()).unwrap().part("styles.xml").unwrap().to_vec()).unwrap();
        assert_eq!(styles.matches("style:display-name=\"Index Link\"").count(), 1, "{turn}: {styles}");
    }
}

/// LibreOffice says both things of what was inserted and deleted later. It was lost.
#[test]
fn inserted_and_deleted_as_libreoffice_says_it() {
    let one = deleted(1, "Luis", "<text:p>x</text:p>").replace("</text:changed-region>", "<text:insertion><office:change-info><dc:creator>Ana</dc:creator><dc:date>2026-01-02T03:04:05</dc:date></office:change-info></text:insertion></text:changed-region>");
    let b = file(&one, &format!("<text:p>a{C1}b</text:p>"));
    let s = String::from_utf8(Package::from_bytes(to_docx(&b).unwrap().bytes).unwrap().part("word/document.xml").unwrap().to_vec()).unwrap();
    let (i, d) = (s.find("<w:ins ").unwrap(), s.find("<w:del ").unwrap());
    assert!(i < d && s[i..d].contains("Ana") && s[d..].contains("Luis") && s.contains(">x</w:delText>"), "{s}");
    check_seen(&b, (&["ab"], 0), (&["ab"], 0));
    // And the rest of an insertion of several paragraphs, after something deleted in it.
    let b = file(&(inserted(2, "Ana") + &deleted(1, "Luis", "<text:p>x</text:p>")), &format!("<text:p>a<text:change-start text:change-id=\"c2\"/>b</text:p><text:p>c{C1}d<text:change-end text:change-id=\"c2\"/>e</text:p>"));
    check_seen(&b, (&["ab", "cde"], 0), (&["ae"], 0));
}

/// The number of a page inserted or deleted with the text around it.
#[test]
fn a_tracked_field() {
    let b = file(&inserted(1, "Ana"), "<text:p>one<text:change-start text:change-id=\"c1\"/>x<text:page-number>1</text:page-number>y<text:change-end text:change-id=\"c1\"/></text:p>");
    let s = part(&saved(&b));
    let live = s.split("</text:tracked-changes>").nth(1).unwrap();
    assert_eq!(live.matches("<text:change-end").count(), live.matches("<text:change-start").count());
    let (mut open, mut inside) = (false, false);
    for x in live.split('<') {
        open = open && !x.starts_with("text:change-end") || x.starts_with("text:change-start");
        inside |= open && x.starts_with("text:page-number");
    }
    assert!(inside, "{live}");
    let b = one_region("<text:p>x<text:page-number>1</text:page-number>y</text:p>", &format!("<text:p>one{C1}</text:p>"));
    let s = part(&saved(&b));
    assert!(s.split("</text:tracked-changes>").next().unwrap().contains("text:page-number"), "{s}");
    assert_eq!(s.matches("<text:page-number").count(), 1, "{s}");
}

/// The mark of an equation inserted with tracking was lost when opening.
#[test]
fn a_tracked_equation() {
    let math = "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><semantics><mi>x</mi></semantics></math>";
    let frame = format!("<draw:frame text:anchor-type=\"as-char\"><draw:object>{math}</draw:object></draw:frame>");
    let b = file(&inserted(1, "Ana"), &format!("<text:p>one<text:change-start text:change-id=\"c1\"/>{frame}<text:change-end text:change-id=\"c1\"/>two</text:p>"));
    let mut q = Package::from_bytes(to_docx(&b).unwrap().bytes).unwrap();
    let s = String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap();
    let (i, m, z) = (s.find("<w:ins "), s.find("<m:oMath"), s.find("</w:ins>"));
    assert!(i.is_some() && i < m && m < z, "{s}");
    let s = part(&saved(&b));
    assert!(s.find("<text:change-start") < s.find("<draw:frame") && s.find("<draw:frame") < s.find("<text:change-end"), "{s}");
}

/// The columns of a section that was deleted cannot be put back: it is said.
#[test]
fn a_deleted_section_with_columns_is_told() {
    let auto = "<style:style style:name=\"S\" style:family=\"section\"><style:section-properties><style:columns fo:column-count=\"2\"/></style:section-properties></style:style>";
    let region = deleted(1, "Ana", "<text:p>two</text:p><text:section text:style-name=\"S\" text:name=\"S\"><text:p>in</text:p></text:section><text:p/>");
    let b = odt("", auto, &format!("<text:tracked-changes>{region}</text:tracked-changes><text:p>{C1}four</text:p>"), "");
    let r = to_docx(&b).unwrap();
    assert!(r.warnings.iter().any(|w| w.contains("columnas")), "{:?}", r.warnings);
    assert_eq!(seen(&b, false).0, ["two", "in", "four"]);
}

/// Deletions with lists, one inside another for a long way: they are read, and end.
#[test]
fn deletions_inside_deletions() {
    let n = 5000;
    let regions: String = (0..n).map(|i| deleted(i, "Ana", &format!("<text:list><text:list-item><text:p>x<text:change text:change-id=\"c{}\"/></text:p></text:list-item></text:list>", i + 1))).collect();
    let b = file(&regions, "<text:p><text:change text:change-id=\"c0\"/>end</text:p>");
    saved(&b);
    assert_eq!(to_docx(&b).unwrap().warnings, [UNREAD]);
}

/// A deleted end of a paragraph and a tracked change of how the paragraphs at both sides look: ODF has a
/// single paragraph there, with a single change, and none of the others is lost.
#[test]
fn a_deleted_break_and_changes_of_format() {
    let who = |id: u32| format!("w:id=\"{id}\" w:author=\"Ana\" w:date=\"2026-01-02T03:04:05Z\"");
    let list = "<w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>";
    let item = "<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>";
    let center = "<w:jc w:val=\"center\"/>";
    let p = |id: u32, text: &str, changed: &str, cut: bool, gone: bool| {
        let end = if cut { format!("<w:rPr><w:del {}/></w:rPr>", who(id)) } else { String::new() };
        let was = if changed.is_empty() { String::new() } else { format!("<w:pPrChange {}><w:pPr/></w:pPrChange>", who(id + 1)) };
        let run = if gone { format!("<w:del {}><w:r><w:delText>{text}</w:delText></w:r></w:del>", who(id + 2)) } else { format!("<w:r><w:t>{text}</w:t></w:r>") };
        format!("<w:p><w:pPr>{changed}{end}{was}</w:pPr>{run}</w:p>")
    };
    // The text of each paragraph, and if it is centred or in a list.
    let shown = |docx: &[u8], accept: bool| {
        let mut e = Editor::new(docx.to_vec()).unwrap();
        e.resolve_all_changes((e.start(), e.start()), accept).unwrap();
        let x = Package::from_bytes(e.bytes().unwrap()).unwrap().part("word/document.xml").unwrap();
        let x = String::from_utf8(x.to_vec()).unwrap();
        x.split("<w:p>").skip(1).map(|p| {
            let text: String = p.split("<w:t").skip(1).filter_map(|t| t.split_once('>')?.1.split('<').next()).collect();
            (text, p.contains("\"center\""), p.contains("<w:numPr>"))
        }).collect::<Vec<_>>()
    };
    for look in [center, item] {
        for (a, b, c) in [(look, "", ""), ("", look, ""), (look, look, ""), ("", look, look), (look, "", look), (center, item, "")] {
            for gone in [[false; 3], [true, false, false], [false, true, false]] {
                // Of two in a row after an item of a list, the second one does not say that it is out of it.
                let body = p(10, "one", a, true, gone[0]) + &p(20, "two", b, look == center && a != item && b != item, gone[1]) + &p(30, "three", c, false, gone[2]);
                let first = super::tests_roundtrip::docx(&body, "", "", list, "");
                let odt = from_docx(&first).unwrap();
                well_formed(&odt.bytes);
                let again = to_docx(&odt.bytes).unwrap().bytes;
                for accept in [true, false] {
                    assert_eq!(shown(&again, accept), shown(&first, accept), "{accept} {gone:?} {a} / {b} / {c}");
                }
            }
        }
    }
}

/// LibreOffice lets one write why something was changed.
#[test]
fn the_note_of_a_change_is_kept() {
    let note = "</dc:date><text:p>Too long &amp; dull</text:p><text:p>See &lt;page 2&gt;</text:p></office:change-info>";
    let regions = (inserted(1, "Eva") + &deleted(2, "Eva", "<text:p>old</text:p>")).replace("</dc:date></office:change-info>", note) + &inserted(3, "Eva");
    let mut b = file(&regions, r#"<text:p>A <text:change-start text:change-id="c1"/>very new<text:change-end text:change-id="c1"/><text:change text:change-id="c2"/> thing <text:change-start text:change-id="c3"/>here<text:change-end text:change-id="c3"/></text:p>"#);
    for turn in 0..3 {
        let mut e = open(&b);
        // What is typed inside of it by somebody else leaves the note on both sides.
        if turn == 1 {
            e.doc.track_changes = true;
            let at = e.start();
            let at = TextPos { i: 5, ..at };
            e.write((at, at), "X", &[]).unwrap();
        }
        // A DOCX for others does not have what nobody sees in it, saved from here or turned into one; nor an object.
        for d in [e.bytes().unwrap(), document::edit::for_word(to_docx(&b).unwrap().bytes).unwrap().0, crate::text::to_docx_for_others(&b).unwrap().bytes] {
            let mut p = Package::from_bytes(d).unwrap();
            for n in p.names().map(String::from).collect::<Vec<_>>() {
                let x = String::from_utf8_lossy(&p.part(&n).unwrap()).into_owned();
                assert!(!x.contains("dull") && !x.contains("ro:note") && !x.contains(ooxml::NOTES_ANYWHERE), "{n}: {x}");
            }
        }
        b = from_docx(&e.held_bytes().unwrap()).unwrap().bytes;
        let x = String::from_utf8(Package::from_bytes(b.clone()).unwrap().part("content.xml").unwrap()).unwrap();
        well_formed(&b);
        assert_eq!(x.matches(note).count(), if turn == 0 { 2 } else { 3 }, "{turn}: {x}");
        assert!(x.contains("</dc:date></office:change-info>"), "{x}");
    }
    // Without personal data they go, in both, and the changes stay.
    for (b, n) in [(b.clone(), "content.xml"), (to_docx(&b).unwrap().bytes, "word/document.xml")] {
        let new = ooxml::private::People::new(true).remove(&std::sync::Arc::new(b)).unwrap();
        let x = String::from_utf8(Package::from_bytes(new).unwrap().part(n).unwrap()).unwrap();
        assert!(!x.contains("dull") && !x.contains("page 2") && !x.contains("Eva") && x.contains("Author1") && x.contains("new"), "{x}");
    }
}

/// LibreOffice puts the tab of an index a hair away from that of its style: they were two of them after saving.
#[test]
fn the_tab_of_an_index_is_only_one() {
    let tab = |at: &str| format!("<style:paragraph-properties><style:tab-stops><style:tab-stop style:position=\"{at}\" style:type=\"right\" style:leader-style=\"dotted\" style:leader-text=\".\"/></style:tab-stops></style:paragraph-properties>");
    let common = format!("<style:style style:name=\"Contents_20_1\" style:display-name=\"Contents 1\" style:family=\"paragraph\">{}</style:style>", tab("17cm"));
    let own = format!("<style:style style:name=\"P1\" style:family=\"paragraph\" style:parent-style-name=\"Contents_20_1\">{}</style:style>", tab("16.999cm"));
    let mut b = odt(&common, &own, "<text:p text:style-name=\"P1\">One<text:tab/>1</text:p>", "");
    for turn in 0..3 {
        b = saved(&b);
        let x = String::from_utf8(Package::from_bytes(b.clone()).unwrap().part("content.xml").unwrap().to_vec()).unwrap();
        assert_eq!(x.matches("<style:tab-stop ").count(), 1, "{turn}: {x}");
    }
}

/// Nothing comes after it in the document, or in the section: its empty page was lost.
#[test]
fn a_break_at_the_end_stays() {
    let page = "<w:pgSz w:w=\"11906\" w:h=\"16838\"/>";
    for kind in ["page", "column"] {
        let of = |before: &str| {
            let last = format!("<w:p><w:r><w:t>a</w:t><w:br w:type=\"{kind}\"/></w:r></w:p>");
            let docx = super::tests_roundtrip::docx(&format!("{before}{last}"), "", "", "", "");
            let odt = from_docx(&docx).unwrap().bytes;
            let mut e = open(&odt);
            // Saved again it does not grow.
            assert_eq!(saved(&odt).len(), saved(&saved(&odt)).len());
            layout::layout(&mut e.doc, &mut render::Fonts::default()).len()
        };
        assert_eq!(of(""), 2, "{kind}");
        assert_eq!(of(&format!("<w:p><w:r><w:t>b</w:t><w:br w:type=\"{kind}\"/></w:r></w:p><w:p><w:pPr><w:sectPr>{page}</w:sectPr></w:pPr><w:r><w:br w:type=\"{kind}\"/></w:r></w:p>")), 5, "{kind}");
    }
}

/// After a column break that ends its paragraph there is an empty line, which was lost.
#[test]
fn a_column_break_by_itself_leaves_its_line() {
    let docx = super::tests_roundtrip::docx("<w:p><w:r><w:t>a</w:t></w:r></w:p><w:p><w:r><w:br w:type=\"column\"/></w:r></w:p><w:p><w:r><w:t>b</w:t></w:r></w:p>", "", "", "", "");
    let place = |b: Vec<u8>| {
        let mut e = Editor::new(b).unwrap();
        let v = layout::layout(&mut e.doc, &mut render::Fonts::default());
        v[1].commands.iter().find_map(|c| if let render::Command::Text { y, .. } = c { Some(*y) } else { None }).unwrap()
    };
    let odt = from_docx(&docx).unwrap().bytes;
    assert_eq!(place(to_docx(&odt).unwrap().bytes), place(docx));
}

/// A DOCX with header `rId7`, of the words and lines given, and footer `rId8`.
pub(super) fn with_header(body: &str) -> Vec<u8> {
    let part = |k: &str| format!(r#"<w:{k} xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:r><w:t>Mine</w:t><w:br/><w:t>and</w:t><w:br/><w:t>more</w:t></w:r></w:p></w:{k}>"#).into_bytes();
    let mut p = Package::from_bytes(super::tests_roundtrip::docx(body, "", "", "", "")).unwrap();
    let rels = String::from_utf8(p.part("word/_rels/document.xml.rels").unwrap()).unwrap();
    let of = |n: u8, k: &str| format!(r#"<Relationship Id="rId{n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{k}" Target="{k}{n}.xml"/>"#);
    p.set("word/_rels/document.xml.rels", rels.replace("</Relationships>", &format!("{}{}</Relationships>", of(7, "header"), of(8, "footer"))).into_bytes());
    p.set("word/header7.xml", part("hdr"));
    p.set("word/footer8.xml", part("ftr"));
    p.write().unwrap()
}

/// A header taller than its margin pushes the text by itself: the margin came back as tall as it was
/// guessed to be.
#[test]
fn the_margin_under_a_tall_header_stays() {
    let b = with_header(r#"<w:p><w:r><w:t>One</w:t></w:r></w:p><w:sectPr><w:headerReference w:type="default" r:id="rId7"/><w:footerReference w:type="default" r:id="rId8"/><w:pgSz w:w="8000" w:h="6000"/><w:pgMar w:top="700" w:right="600" w:bottom="700" w:left="600" w:header="400" w:footer="400" w:gutter="0"/></w:sectPr>"#);
    let back = to_docx(&from_docx(&b).unwrap().bytes).unwrap().bytes;
    let xml = String::from_utf8(Package::from_bytes(back).unwrap().part("word/document.xml").unwrap()).unwrap();
    assert!(xml.contains(r#"w:top="700""#) && xml.contains(r#"w:bottom="700""#), "{xml}");
}

/// A first section without header nor footer has none: an empty one took its place, and what filled
/// the page went on in the next.
#[test]
fn a_first_section_without_header_has_none() {
    let page = r#"<w:pgSz w:w="8000" w:h="6000"/><w:pgMar w:top="600" w:right="600" w:bottom="0" w:left="600" w:header="0" w:footer="0" w:gutter="0"/>"#;
    let body = format!(
        r#"<w:p><w:pPr><w:sectPr>{page}</w:sectPr></w:pPr><w:r><w:t>One</w:t></w:r></w:p><w:p><w:pPr><w:sectPr><w:headerReference w:type="default" r:id="rId7"/><w:footerReference w:type="default" r:id="rId8"/>{page}</w:sectPr></w:pPr><w:r><w:t>Two</w:t></w:r></w:p><w:p><w:r><w:t>Three</w:t></w:r></w:p><w:sectPr>{page}</w:sectPr>"#
    );
    let b = with_header(&body);
    let back = to_docx(&from_docx(&b).unwrap().bytes).unwrap().bytes;
    let xml = String::from_utf8(Package::from_bytes(back).unwrap().part("word/document.xml").unwrap()).unwrap();
    let refs = xml.split("<w:sectPr").skip(1).map(|s| s.split("</w:sectPr>").next().unwrap().matches("Reference ").count()).collect::<Vec<_>>();
    assert_eq!(refs, [0, 2, 2], "{xml}");
}

/// The pages of a DOCX, with the first letter of each word and where it is, and those of the same after ODT.
fn before_and_after(docx: Vec<u8>) -> [String; 2] {
    let back = to_docx(&from_docx(&docx).unwrap().bytes).unwrap().bytes;
    [docx, back].map(|b| {
        let mut e = Editor::new(b).unwrap();
        let v = layout::layout(&mut e.doc, &mut render::Fonts::default());
        let seen = |c: &render::Command| match c {
            render::Command::Text { y, shape, .. } => Some(format!(" {}@{y:.1}", shape.text)),
            render::Command::Rect { y, h, .. } if *y > 0. => Some(format!(" [{y:.1}+{h:.1}]")),
            _ => None,
        };
        v.iter().map(|p| p.commands.iter().filter_map(seen).collect::<String>() + "\n").collect()
    })
}
fn said(t: &str) -> String {
    format!("<w:p><w:r><w:t>{t}</w:t></w:r></w:p>")
}
const PAGE: &str = "<w:r><w:br w:type=\"page\"/></w:r>";

/// A table of a column, with a row for each of these.
fn cells(v: &[String]) -> String {
    let rows: String = v.iter().map(|c| format!("<w:tr><w:tc><w:tcPr/>{c}</w:tc></w:tr>")).collect();
    format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"3000\"/></w:tblGrid>{rows}</w:tbl>")
}

/// Page breaks one after another, or where a page begins: each one leaves its page, and one with only a mark
/// after it no line.
/// In a text of a single column, a break of column is one of page in Word and nothing in ODF.
#[test]
fn a_column_break_without_columns() {
    let auto = r#"<style:style style:name="B" style:family="paragraph"><style:paragraph-properties fo:break-before="column"/></style:style><style:style style:name="A" style:family="paragraph"><style:paragraph-properties fo:break-after="column"/></style:style><style:style style:name="S" style:family="section"><style:section-properties><style:columns fo:column-count="2" fo:column-gap="0.5cm"/></style:section-properties></style:style>"#;
    let body = r#"<text:p text:style-name="B">uno</text:p><text:p text:style-name="A">dos</text:p><text:section text:style-name="S" text:name="s"><text:p>tres</text:p><text:p text:style-name="B">cuatro</text:p></text:section><text:p text:style-name="B">cinco</text:p>"#;
    let x = String::from_utf8(Package::from_bytes(to_docx(&odt("", auto, body, "")).unwrap().bytes).unwrap().part("word/document.xml").unwrap().to_vec()).unwrap();
    let k = x.find("w:type=\"column\"").unwrap();
    assert!(x.matches("w:type=\"column\"").count() == 1 && x.find("tres").unwrap() < k && k < x.find("cuatro").unwrap(), "{x}");
    let column = "<w:p><w:r><w:t>x</w:t></w:r></w:p><w:p><w:r><w:br w:type=\"column\"/><w:t>y</w:t></w:r></w:p>";
    // With one, the page is still another, and Word has the same as before.
    let docx = super::tests_roundtrip::docx(column, "", "", "", "");
    let back = Package::from_bytes(to_docx(&from_docx(&docx).unwrap().bytes).unwrap().bytes).unwrap().part("word/document.xml").unwrap();
    let back = String::from_utf8(back.to_vec()).unwrap();
    assert!(back.contains("w:type=\"column\"") && !back.contains("pageBreakBefore"), "{back}");
    let [a, b] = before_and_after(super::tests_roundtrip::docx(column, "", "", "", ""));
    assert_eq!((a.lines().count(), &a), (2, &b));
    for (columns, own, other) in [("", "page", "column"), ("<w:cols w:num=\"2\"/>", "column", "page")] {
        let c = part(&from_docx(&super::tests_roundtrip::docx(&format!("{column}<w:p><w:pPr><w:sectPr>{columns}</w:sectPr></w:pPr></w:p>"), "", "", "", "")).unwrap().bytes);
        assert!(c.contains(&format!("fo:break-before=\"{own}\"")) && !c.contains(&format!("fo:break-before=\"{other}\"")), "{c}");
    }
}

#[test]
fn every_page_break_is_still_one() {
    let mark = "<w:bookmarkStart w:id=\"1\" w:name=\"m\"/><w:bookmarkEnd w:id=\"1\"/>";
    let entry = "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText> XE \"tree\" </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
    let (x, y) = ("<w:r><w:t>x</w:t></w:r>", "<w:r><w:t>y</w:t></w:r>");
    // With only one column, the next page.
    let column = "<w:r><w:br w:type=\"column\"/></w:r>";
    for (p, pages) in [
        (format!("<w:p>{PAGE}{PAGE}</w:p>"), 3),
        (format!("<w:p>{x}{PAGE}{PAGE}{PAGE}{y}</w:p>"), 4),
        (format!("<w:p>{x}{PAGE}</w:p><w:p>{PAGE}{y}</w:p>"), 3),
        (format!("<w:p>{x}{PAGE}</w:p><w:p>{column}{y}</w:p>"), 3),
        (format!("<w:p>{PAGE}</w:p><w:p>{column}</w:p>"), 3),
        (format!("<w:p><w:pPr><w:pageBreakBefore/></w:pPr>{column}{y}</w:p>"), 3),
        (format!("<w:p><w:pPr><w:pageBreakBefore/></w:pPr>{PAGE}{y}</w:p>"), 3),
        (format!("<w:p>{PAGE}{mark}</w:p>"), 2),
        (format!("<w:p>{x}{PAGE}{entry}</w:p>"), 2),
        (format!("<w:p><w:sdt><w:sdtPr><w:text/></w:sdtPr><w:sdtContent>{x}{PAGE}</w:sdtContent></w:sdt></w:p>"), 2),
        (format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr><w:tc><w:tcPr/><w:p>{PAGE}</w:p>{}</w:tc></w:tr></w:tbl>", said("c")), 1),
        // In the first cell of a table they were of the table; and in the last paragraph, of the next cell.
        (cells(&[format!("<w:p>{PAGE}{PAGE}</w:p>"), said("c")]), 1),
        (cells(&[format!("<w:p>{PAGE}{y}</w:p>"), said("c")]), 1),
        (cells(&[format!("<w:p>{x}{PAGE}</w:p>"), format!("<w:p>{PAGE}</w:p>")]), 1),
    ] {
        let [a, b] = before_and_after(super::tests_roundtrip::docx(&(said("a") + &p + &said("b")), "", "", "", ""));
        assert_eq!(a, b, "{p}");
        assert_eq!(a.lines().count(), pages, "{p}");
    }
    for first in [PAGE, column] {
        let [a, b] = before_and_after(super::tests_roundtrip::docx(&format!("<w:p>{first}{y}</w:p>"), "", "", "", ""));
        assert_eq!((a.lines().count(), &a), (2, &b), "{first}");
    }
    // Nor does it make a paragraph more, which would have a number in its margin.
    let before = "<w:p><w:pPr><w:pageBreakBefore/></w:pPr>";
    for (p, pages) in [
        (format!("<w:p>{PAGE}{y}</w:p>"), 2),
        (format!("<w:p>{column}{y}</w:p>"), 2),
        (format!("<w:p>{x}{PAGE}</w:p><w:p>{column}{y}</w:p>"), 3),
        (format!("<w:p>{x}{PAGE}</w:p><w:p>{PAGE}{y}</w:p>"), 3),
        (said("x") + before + column + y + "</w:p>", 3),
        (said("x") + before + PAGE + y + "</w:p>", 3),
    ] {
        let numbered = super::tests_roundtrip::docx(&(p.clone() + &said("b") + "<w:sectPr><w:lnNumType w:countBy=\"1\"/></w:sectPr>"), "", "", "", "");
        let back = to_docx(&from_docx(&numbered).unwrap().bytes).unwrap().bytes;
        let paragraphs = |b: &[u8]| Editor::new(b.to_vec()).unwrap().doc.sections[0].blocks.len();
        assert_eq!(paragraphs(&numbered), paragraphs(&back), "{p}");
        let [a, b] = before_and_after(numbered);
        assert_eq!((a.lines().count(), &a), (pages, &b), "{p}");
    }
    // With columns, the second one of the next page.
    let [a, b] = before_and_after(super::tests_roundtrip::docx(&format!("<w:p>{x}{PAGE}</w:p><w:p>{column}{y}</w:p><w:sectPr><w:cols w:num=\"2\"/></w:sectPr>"), "", "", "", ""));
    assert_eq!((a.lines().count(), &a), (2, &b));
}

/// One in the middle of a paragraph does not make two of it: neither in a list, nor in a cell, nor in columns.
#[test]
fn a_break_in_the_middle_leaves_one_paragraph() {
    let (x, y) = ("<w:r><w:t>x</w:t></w:r>", "<w:r><w:rPr><w:b/></w:rPr><w:t>y</w:t></w:r>");
    let column = PAGE.replace("page", "column");
    let numbering = "<w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>";
    let indent = "<w:pPr><w:spacing w:before=\"240\"/><w:ind w:firstLine=\"720\"/></w:pPr>";
    let list = "<w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr>";
    let two = "<w:sectPr><w:cols w:num=\"2\"/></w:sectPr>";
    for (p, end, n) in [
        (format!("<w:p>{indent}{x}{PAGE}{y}</w:p>"), "", 1),
        (format!("<w:p>{indent}{x}{PAGE}{y}{PAGE}{x}</w:p>"), "", 2),
        (format!("<w:p>{list}{x}{PAGE}{y}</w:p><w:p>{list}{x}</w:p>"), "", 1),
        (cells(&[format!("<w:p>{x}{PAGE}{y}</w:p>"), said("c")]), "", 1),
        (format!("<w:p>{indent}{x}{column}{y}</w:p>"), two, 1),
        (format!("<w:p>{indent}{x}{column}{y}</w:p>"), "", 1),
    ] {
        let docx = super::tests_roundtrip::docx(&(said("a") + &p + &said("b") + end), "", "", numbering, "");
        let odt = from_docx(&docx).unwrap().bytes;
        assert!(part(&odt).matches(" ro:goes-on=\"true\"").count() == n, "{p}");
        let xml = |b: Vec<u8>| String::from_utf8(Package::from_bytes(b).unwrap().part("word/document.xml").unwrap()).unwrap();
        let back = xml(to_docx(&odt).unwrap().bytes);
        assert_eq!(back.matches("<w:br w:type=").count(), n, "{back}");
        assert_eq!(back.matches("</w:p>").count(), xml(docx.clone()).matches("</w:p>").count(), "{back}");
        assert!(!back.contains("pageBreakBefore"), "{back}");
        let [a, b] = before_and_after(docx);
        assert_eq!(a, b, "{p}");
    }
}

/// A paragraph with only a page break, under a page that is full: as an empty line it did not fit, and
/// there was one page more.
#[test]
fn a_page_break_alone_takes_no_line() {
    let full = (0..50).map(|k| said(&format!("l{k}"))).collect::<String>();
    let mut fuller = 0;
    for last in 0..20 {
        let more = (0..last).map(|_| "<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"100\" w:lineRule=\"exact\"/></w:pPr><w:r><w:t>m</w:t></w:r></w:p>").collect::<String>();
        let alone = format!("<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"720\" w:lineRule=\"auto\"/></w:pPr>{PAGE}</w:p>");
        let docx = super::tests_roundtrip::docx(&(full.clone() + &more + &alone + &said("b")), "", "", "", "");
        // As it was, and as another program writes it.
        let mut q = Package::from_bytes(from_docx(&docx).unwrap().bytes).unwrap();
        let x = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
        q.set("content.xml", x.replace(" ro:ends=\"page\"", "").into_bytes());
        let mut e = Editor::new(to_docx(&q.write().unwrap()).unwrap().bytes).unwrap();
        let without = layout::layout(&mut e.doc, &mut render::Fonts::default()).len();
        let [a, b] = before_and_after(docx);
        assert_eq!(a, b, "{last}");
        fuller += (without > a.lines().count()) as usize;
    }
    assert!(fuller > 0);
    // If another program takes away the break of the next paragraph, it is not left in this one.
    let docx = super::tests_roundtrip::docx(&format!("{}<w:p>{PAGE}</w:p>{}", said("a"), said("b")), "", "", "", "");
    let mut q = Package::from_bytes(from_docx(&docx).unwrap().bytes).unwrap();
    let x = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
    assert!(x.contains(" ro:ends=\"page\"") && x.contains(" fo:break-before=\"page\""), "{x}");
    q.set("content.xml", x.replace(" fo:break-before=\"page\"", "").into_bytes());
    let back = to_docx(&q.write().unwrap()).unwrap().bytes;
    let xml = String::from_utf8(Package::from_bytes(back).unwrap().part("word/document.xml").unwrap()).unwrap();
    assert!(!xml.contains("w:type=\"page\"") && !xml.contains("pageBreakBefore"), "{xml}");
}

/// The page that begins with an index whose title is in a list, also with nothing in the one before it.
#[test]
fn an_index_with_its_title_in_a_list_begins_its_page() {
    let page = |w: u32, h: u32| format!("<w:sectPr><w:pgSz w:w=\"{w}\" w:h=\"{h}\"/><w:pgMar w:top=\"1417\" w:right=\"1701\" w:bottom=\"1417\" w:left=\"1701\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr>");
    let numbering = "<w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>";
    let list = "<w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr>";
    let index = format!("<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val=\"Table of Contents\"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent><w:p>{list}<w:r><w:t>Index</w:t></w:r></w:p><w:p>{list}<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> TOC \\o &quot;1-3&quot; </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>one</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p></w:sdtContent></w:sdt>");
    for first in ["", "<w:r><w:t>x</w:t></w:r>"] {
        let body = format!("<w:p><w:pPr>{}</w:pPr>{first}</w:p>{index}{}{}", page(11906, 16838), said("y"), page(16838, 11906));
        let [a, b] = before_and_after(super::tests_roundtrip::docx(&body, "", "", numbering, ""));
        assert_eq!((a.lines().count(), &a), (2, &b), "{first}");
    }
}

/// The title of an index may begin with a drop cap, which was a paragraph above it.
#[test]
fn a_drop_cap_in_the_title_of_an_index() {
    let cap = "<w:p><w:pPr><w:keepNext/><w:framePr w:dropCap=\"drop\" w:lines=\"3\" w:hSpace=\"0\" w:wrap=\"around\" w:vAnchor=\"text\" w:hAnchor=\"text\"/><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"800\" w:lineRule=\"exact\"/></w:pPr><w:r><w:rPr><w:sz w:val=\"96\"/></w:rPr><w:t>I</w:t></w:r></w:p>";
    let index = format!("<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val=\"Bibliographies\"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent>{cap}{}<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> BIBLIOGRAPHY </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>one</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p></w:sdtContent></w:sdt>", said("ndex"));
    let docx = super::tests_roundtrip::docx(&(said("x") + &index + &said("y")), "", "", "", "");
    let odt = part(&from_docx(&docx).unwrap().bytes);
    assert!(odt.contains("style:drop-cap") && odt.contains(">Index</text:index-title-template>"), "{odt}");
    let back = String::from_utf8(Package::from_bytes(to_docx(&from_docx(&docx).unwrap().bytes).unwrap().bytes).unwrap().part("word/document.xml").unwrap()).unwrap();
    assert!(back.contains("w:dropCap=\"drop\"") && back.contains(">ndex</w:t>"), "{back}");
}

/// A page break before a text that is all deleted, in several paragraphs, is still there.
#[test]
fn a_page_break_before_what_is_all_deleted() {
    let who = "w:author=\"A\" w:date=\"2026-01-02T03:04:05Z\"";
    let gone = |id: u32, t: &str, end: bool| format!("<w:p>{}<w:del w:id=\"{id}\" {who}><w:r><w:delText>{t}</w:delText></w:r></w:del></w:p>", if end { format!("<w:pPr><w:rPr><w:del w:id=\"{}\" {who}/></w:rPr></w:pPr>", id + 10) } else { String::new() });
    let inserted = format!("<w:p><w:pPr><w:rPr><w:ins w:id=\"30\" {who}/></w:rPr></w:pPr><w:ins w:id=\"31\" {who}>{PAGE}</w:ins></w:p>");
    let docx = super::tests_roundtrip::docx(&(inserted + &gone(1, "one", true) + &gone(2, "two", true) + &gone(3, "three", false)), "", "", "", "");
    let [a, b] = before_and_after(docx);
    assert_eq!((a.lines().count(), &a), (2, &b));
}

/// And so may its first entry: the letter is a paragraph before the field, but not of the title.
#[test]
fn a_drop_cap_in_the_first_entry_of_an_index() {
    let cap = "<w:p><w:pPr><w:framePr w:dropCap=\"drop\" w:lines=\"3\" w:hSpace=\"0\" w:wrap=\"around\" w:vAnchor=\"text\" w:hAnchor=\"text\"/><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"800\" w:lineRule=\"exact\"/></w:pPr><w:r><w:rPr><w:sz w:val=\"96\"/></w:rPr><w:t>O</w:t></w:r></w:p>";
    let index = format!("<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val=\"Bibliographies\"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent>{}{cap}<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> BIBLIOGRAPHY </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>ne</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p></w:sdtContent></w:sdt>", said("Index"));
    let docx = super::tests_roundtrip::docx(&(said("x") + &index + &said("y")), "", "", "", "");
    let odt = from_docx(&docx).unwrap().bytes;
    assert!(part(&odt).contains("style:drop-cap") && part(&odt).contains(">Index</text:index-title-template>"), "{}", part(&odt));
    let back = String::from_utf8(Package::from_bytes(to_docx(&odt).unwrap().bytes).unwrap().part("word/document.xml").unwrap()).unwrap();
    let at = ["w:dropCap=\"drop\"", ">O</w:t>", "\"begin\"", ">ne</w:t>"].map(|x| back.find(x).unwrap());
    assert!(at.is_sorted(), "{back}");
    let [a, b] = before_and_after(docx);
    assert_eq!(a, b);
}

/// One that says so with paper of another size cannot: Word and the program leave it in the next page.
#[test]
fn a_section_with_another_paper_begins_a_page() {
    let sect = |kind: &str, w: u32, h: u32, more: &str| format!("<w:sectPr>{kind}<w:pgSz w:w=\"{w}\" w:h=\"{h}\"/><w:pgMar w:top=\"1417\" w:right=\"1701\" w:bottom=\"1417\" w:left=\"1701\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/>{more}</w:sectPr>");
    let goes_on = "<w:type w:val=\"continuous\"/>";
    for columns in ["", "<w:cols w:num=\"3\"/>"] {
        let body = format!("<w:p><w:pPr>{}</w:pPr><w:r><w:t>x</w:t></w:r></w:p>{}<w:p><w:pPr>{}</w:pPr></w:p>{}{}", sect("", 11906, 16838, ""), said("y"), sect(goes_on, 16838, 11906, columns), said("z"), sect(goes_on, 11906, 16838, ""));
        let [a, b] = before_and_after(super::tests_roundtrip::docx(&body, "", "", "", ""));
        assert_eq!((a.lines().count(), &a), (3, &b), "{columns}");
    }
}

/// A section that goes on in the same page is nothing in ODF, but what it begins with does not join the
/// borders of what was before.
#[test]
fn a_section_in_the_same_page_is_still_one() {
    let sect = "<w:sectPr><w:type w:val=\"continuous\"/><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1417\" w:right=\"1701\" w:bottom=\"1417\" w:left=\"1701\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr>";
    let look = "<w:pBdr><w:top w:val=\"single\" w:sz=\"8\" w:space=\"14\" w:color=\"FF0000\"/><w:bottom w:val=\"single\" w:sz=\"8\" w:space=\"14\" w:color=\"FF0000\"/></w:pBdr><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"FFFF00\"/>";
    let body = format!("{}<w:p><w:pPr>{look}{sect}</w:pPr><w:r><w:t>x</w:t></w:r></w:p><w:p><w:pPr>{look}</w:pPr><w:r><w:t>y</w:t></w:r></w:p>{}{sect}", said("a"), said("b"));
    let docx = super::tests_roundtrip::docx(&body, "", "", "", "");
    let odt = from_docx(&docx).unwrap();
    assert!(odt.warnings.is_empty(), "{:?}", odt.warnings);
    let xml = String::from_utf8(Package::from_bytes(to_docx(&odt.bytes).unwrap().bytes).unwrap().part("word/document.xml").unwrap()).unwrap();
    assert_eq!(xml.matches("w:val=\"continuous\"").count(), 1, "{xml}");
    let [a, b] = before_and_after(docx);
    assert_eq!(a, b);
}

/// The empty line that a table with its own place hangs from is still one when a section ends after it, and is
/// not one when it is what ends the section.
#[test]
fn a_section_after_a_floating_table() {
    let sect = "<w:sectPr><w:type w:val=\"continuous\"/><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1417\" w:right=\"1701\" w:bottom=\"1417\" w:left=\"1701\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr>";
    let table = "<w:tbl><w:tblPr><w:tblpPr w:horzAnchor=\"margin\" w:tblpX=\"4000\" w:vertAnchor=\"text\" w:tblpY=\"100\"/><w:tblW w:w=\"2000\" w:type=\"dxa\"/></w:tblPr><w:tblGrid><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/></w:tcPr><w:p/></w:tc></w:tr></w:tbl>";
    let mut seen = vec![];
    for line in ["", "<w:p/>"] {
        let body = format!("{}{table}{line}<w:p><w:pPr>{sect}</w:pPr></w:p>{}{sect}", said("a"), said("b"));
        let docx = super::tests_roundtrip::docx(&body, "", "", "", "");
        let [a, b] = before_and_after(docx);
        assert_eq!(a, b, "{line}");
        seen.push(a);
    }
    assert_ne!(seen[0], seen[1]);
}

/// Other headers for the even pages, also with none, or with only that of those pages.
#[test]
fn even_pages_apart_stay_without_a_header() {
    let settings = "<w:settings xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:evenAndOddHeaders/></w:settings>";
    let sect = |refs: &str| format!("<w:sectPr>{refs}<w:pgSz w:w=\"8000\" w:h=\"6000\"/><w:pgMar w:top=\"600\" w:right=\"600\" w:bottom=\"600\" w:left=\"600\" w:header=\"300\" w:footer=\"300\" w:gutter=\"0\"/></w:sectPr>");
    for refs in ["", "<w:headerReference w:type=\"even\" r:id=\"rId7\"/>"] {
        let body = format!("{}<w:p>{PAGE}</w:p>{}{}", said("a"), said("b"), sect(refs));
        let mut q = Package::from_bytes(with_header(&body)).unwrap();
        let rels = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap()).unwrap();
        if !rels.contains("/settings\"") {
            q.set("word/_rels/document.xml.rels", rels.replace("</Relationships>", "<Relationship Id=\"rId99\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings\" Target=\"settings.xml\"/></Relationships>").into_bytes());
        }
        q.set("word/settings.xml", settings.into());
        let docx = q.write().unwrap();
        assert!(Editor::new(docx.clone()).unwrap().doc.even_and_odd_headers);
        let back = to_docx(&from_docx(&docx).unwrap().bytes).unwrap().bytes;
        assert!(Editor::new(back.clone()).unwrap().doc.even_and_odd_headers, "{refs}");
        // And saved again.
        let again = to_docx(&from_docx(&back).unwrap().bytes).unwrap().bytes;
        let e = Editor::new(again).unwrap();
        assert!(e.doc.even_and_odd_headers && e.doc.sections[0].headers[0].is_none(), "{refs}");
        assert_eq!(e.doc.sections[0].headers[2].is_some(), !refs.is_empty());
        let [a, b] = before_and_after(docx);
        assert_eq!(a, b, "{refs}");
    }
}

/// The first page apart, with a header and a footer that nobody has written: their line pushes the text all the same.
#[test]
fn an_empty_header_of_the_first_page_stays() {
    let page = r#"<w:pgSz w:w="8000" w:h="6000"/><w:pgMar w:top="600" w:right="600" w:bottom="0" w:left="600" w:header="100" w:footer="0" w:gutter="0"/><w:titlePg/>"#;
    let last = format!(r#"<w:sectPr><w:headerReference w:type="first" r:id="rId7"/><w:footerReference w:type="first" r:id="rId8"/>{page}</w:sectPr>"#);
    let mut q = Package::from_bytes(with_header(&(said("a").repeat(30) + &last))).unwrap();
    for (part, k) in [("word/header7.xml", "hdr"), ("word/footer8.xml", "ftr")] {
        q.set(part, format!(r#"<w:{k} xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p/></w:{k}>"#).into_bytes());
    }
    let docx = q.write().unwrap();
    let odt = from_docx(&docx).unwrap().bytes;
    let back = Editor::new(to_docx(&odt).unwrap().bytes).unwrap();
    assert!(back.doc.sections[0].title_page && back.doc.sections[0].headers[1].is_some());
    let [a, b] = before_and_after(docx);
    assert_eq!(a, b);
    // The other pages have none: the empty line that ODF needs in them does not push their text, as tall as it is.
    q.set("word/styles.xml", r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:pPrDefault><w:pPr><w:spacing w:after="600"/></w:pPr></w:pPrDefault></w:docDefaults></w:styles>"#.into());
    let [a, b] = before_and_after(q.write().unwrap());
    assert_eq!(a, b);
    // Asked for in a document that had none at all.
    let none = Package::from_bytes(with_header(&(said("a").repeat(30) + "<w:sectPr>" + &page.replace("<w:titlePg/>", "") + "</w:sectPr>"))).unwrap().write().unwrap();
    let mut e = Editor::new(to_docx(&from_docx(&none).unwrap().bytes).unwrap().bytes).unwrap();
    assert!(!e.doc.sections[0].title_page);
    let at = e.start();
    e.title_page((at, at), true).unwrap();
    let docx = e.bytes().unwrap();
    let [a, b] = before_and_after(docx);
    assert_eq!(a, b);
}

/// A paragraph with only the number of a note, whose mark has large letters: the number does not take them.
#[test]
fn a_note_by_itself_keeps_its_letters() {
    let body = r#"<w:p><w:pPr><w:rPr><w:b/><w:sz w:val="64"/></w:rPr></w:pPr><w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:footnoteReference w:id="2"/></w:r></w:p>"#;
    let notes = r#"<w:footnote w:id="2"><w:p><w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:footnoteRef/></w:r><w:r><w:t>Below</w:t></w:r></w:p></w:footnote>"#;
    let docx = super::tests_roundtrip::docx(body, "", "", "", "");
    let mut q = Package::from_bytes(docx).unwrap();
    let rels = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap()).unwrap();
    q.set("word/_rels/document.xml.rels", rels.replace("</Relationships>", r#"<Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/></Relationships>"#).into_bytes());
    q.set("word/footnotes.xml", format!(r#"<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{notes}</w:footnotes>"#).into_bytes());
    let docx = q.write().unwrap();
    let [a, b] = before_and_after(docx);
    assert!(a.contains("Below"), "{a}");
    assert_eq!(a, b);
}

/// A border of the page that does not fit in the margin does not take room from the text: it made it
/// one page more. Its place comes back.
#[test]
fn a_border_out_of_the_paper_leaves_the_text_as_it_was() {
    let borders = ["top", "left", "bottom", "right"].map(|s| format!("<w:{s} w:val=\"single\" w:sz=\"8\" w:space=\"12\" w:color=\"000000\"/>")).concat();
    let body = format!("<w:p><w:r><w:t>a</w:t></w:r></w:p><w:sectPr><w:pgSz w:w=\"6000\" w:h=\"6000\"/><w:pgMar w:top=\"1000\" w:right=\"100\" w:bottom=\"0\" w:left=\"1000\" w:header=\"0\" w:footer=\"0\" w:gutter=\"0\"/><w:pgBorders w:offsetFrom=\"text\">{borders}</w:pgBorders></w:sectPr>");
    let look = |b: &[u8]| {
        let e = Editor::new(b.to_vec()).unwrap();
        let s = &e.doc.sections[0];
        (s.margin, format!("{:?}", s.borders))
    };
    let first = super::tests_roundtrip::docx(&body, "", "", "", "");
    let odt = from_docx(&first).unwrap().bytes;
    let x = String::from_utf8(Package::from_bytes(odt.clone()).unwrap().part("styles.xml").unwrap()).unwrap();
    assert!(x.contains("fo:margin-right=\"0pt\"") && x.contains("fo:padding-right=\"4pt\"") && x.contains("fo:border-bottom=\"none\""), "{x}");
    assert_eq!(look(&to_docx(&odt).unwrap().bytes), look(&first));
}

/// Several breaks at the end of what is written, in a cell or not, do not stop it from being saved.
#[test]
fn several_breaks_at_the_end_of_a_paragraph() {
    let (x, y) = ("<w:r><w:t>x</w:t></w:r>", "<w:r><w:t>y</w:t></w:r>");
    let mut wrong = vec![];
    for (a, b, c, d) in [(x, 2, y, 0), (x, 2, "", 0), ("", 2, y, 0), (x, 3, y, 1), (x, 1, y, 2), ("", 1, "", 0), (x, 1, "", 0)] {
        for after in ["", "<w:p/>", "<w:p><w:r><w:t>z</w:t></w:r></w:p>"] {
            for first in [Some(true), Some(false), None] {
                let p = format!("<w:p>{a}{}{c}{}</w:p>{after}", PAGE.repeat(b), PAGE.repeat(d));
                let t = match first {
                    Some(true) => cells(&[p, said("c")]),
                    Some(false) => cells(&[said("c"), p]),
                    None => p,
                };
                let docx = super::tests_roundtrip::docx(&(said("a") + &t + &said("b")), "", "", "", "");
                let name = format!("{}|{b}|{}|{d}|{after}|{first:?}", !a.is_empty(), !c.is_empty());
                match from_docx(&docx) {
                    Err(e) => wrong.push(format!("{name}: {e}")),
                    Ok(_) => {
                        let [a, b] = before_and_after(docx);
                        if a != b {
                            wrong.push(format!("{name}: {a} / {b}"));
                        }
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
