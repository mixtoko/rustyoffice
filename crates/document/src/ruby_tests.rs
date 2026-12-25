//! Phonetic guides: read, shown to other programs and copied.
use crate::edit::Editor;
use crate::edit_tests::editor_with;
use crate::plain::{from_document, to_docx, Format};
use crate::ruby::RubyAlign;
use crate::{Document, RunContent};

fn guide(align: &str, over: &str, base: &str) -> String {
    format!("<w:r><w:ruby><w:rubyPr><w:rubyAlign w:val=\"{align}\"/><w:hps w:val=\"10\"/><w:hpsRaise w:val=\"18\"/><w:hpsBaseText w:val=\"21\"/><w:lid w:val=\"ja-JP\"/></w:rubyPr><w:rt><w:r><w:t>{over}</w:t></w:r></w:rt><w:rubyBase>{base}</w:rubyBase></w:ruby></w:r>")
}
fn t(s: &str) -> String {
    format!("<w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r>")
}
/// The text of each guide, with what is under it.
fn guides(d: &Document) -> Vec<(String, String)> {
    let mut v: Vec<(u32, String, String)> = vec![];
    crate::all_paragraphs(d, &mut |p| {
        for c in &p.chunks {
            let (RunContent::Text(x), Some(r)) = (&c.content, &c.prop.ruby) else { continue };
            match v.last_mut() {
                Some(l) if l.0 == r.id => l.2.push_str(x),
                _ => v.push((r.id, r.text.clone(), x.clone())),
            }
        }
    });
    v.into_iter().map(|x| (x.1, x.2)).collect()
}
fn open(b: Vec<u8>) -> Document {
    Document::from_package(&mut ooxml::Package::from_bytes(b).unwrap()).unwrap()
}
fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter().map(|x| (x.0.into(), x.1.into())).collect()
}

#[test]
fn it_is_read_with_its_letters() {
    let base = "<w:r><w:rPr><w:b/></w:rPr><w:t>東</w:t></w:r><w:r><w:t>京</w:t></w:r>";
    let e = editor_with(&format!("<w:p>{}{}{}{}</w:p>", t("a "), guide("distributeSpace", "とう", base), guide("left", "とう", &t("都")), guide("odd", " ", &t("x"))));
    assert_eq!(guides(&e.doc), pairs(&[("とう", "東京"), ("とう", "都")]));
    let mut all = String::new();
    let mut looks = vec![];
    crate::all_paragraphs(&e.doc, &mut |p| {
        all += &p.text();
        looks.extend(p.chunks.iter().map(|c| (c.prop.bold, c.prop.ruby.clone())));
    });
    assert_eq!(all, "a 東京都x");
    let r = looks[1].1.as_ref().unwrap();
    assert!(looks[1].0 && !looks[2].0 && std::sync::Arc::ptr_eq(r, looks[2].1.as_ref().unwrap()));
    assert_eq!((r.align, r.raise, r.prop.size, r.prop.bold), (RubyAlign::Spaces, Some(9.), 5., false));
}

#[test]
fn a_web_page_has_it() {
    let e = editor_with(&format!("<w:p>{}{}{}</w:p>", t("a "), guide("left", "to&lt;u", &t("東京")), guide("center", "to", &t("都"))));
    let (page, _) = crate::export::page(&e.doc, "t");
    assert!(page.contains("a <ruby style=\"ruby-align:start\">東京<rp>(</rp><rt style=\"font-size:5pt\">to&lt;u</rt><rp>)</rp></ruby><ruby style=\"ruby-align:center\">都<rp>("), "{page}");
    let mut b = Editor::blank();
    b.paste_html((b.start(), b.start()), &page).unwrap();
    assert_eq!(guides(&b.doc), pairs(&[("to<u", "東京"), ("to", "都")]));
    assert_eq!(guides(&open(b.bytes().unwrap())), guides(&b.doc));
    // As a file that is opened and saved.
    let (page, _) = from_document(&e.doc, Format::Html, None, "t");
    let again = open(to_docx(&page, Format::Html).unwrap().0);
    assert_eq!(guides(&again), guides(&e.doc));
    let (same, w) = from_document(&again, Format::Html, Some(&page), "t");
    assert!(w.is_empty(), "{w:?}");
    assert_eq!(String::from_utf8(same), String::from_utf8(page));
    // Those that cannot have it say so.
    for f in [Format::Text, Format::Markdown] {
        let (x, w) = from_document(&e.doc, f, None, "t");
        assert!(!w.is_empty() && String::from_utf8(x).unwrap().contains("a 東京都"));
    }
    let rtf = crate::rtf::rtf(&e.doc);
    assert!(rtf.contains("EQ \\\\* jc3") && rtf.contains("\\\\o\\\\al(\\\\s\\\\up 9(to<u),\\u26481?"), "{rtf}");
}

#[test]
fn the_ways_a_page_may_write_it() {
    for (html, want) in [
        ("<p>x<ruby>漢<rt>かん</rt>字<rt>じ</rt></ruby>y</p>", vec![("かん", "漢"), ("じ", "字")]),
        ("<p><ruby><rb>漢</rb><rp>(</rp><rt>か<b>ん</b></rt><rp>)</rp></ruby> y</p>", vec![("かん", "漢")]),
        ("<p>x <a href=\"https://a.org/\"><ruby><b>a</b>b<rt>r</rt></ruby></a> z</p>", vec![("r", "ab")]),
        ("<table><tr><td><ruby>a<rt>r</ruby>b</td></tr></table><p>z</p>", vec![("r", "a")]),
        // Broken: nothing of the text is lost.
        ("<p><ruby>a<p>b</p>", vec![]),
        ("<p>a<rt>b</rt></ruby>c</p>", vec![]),
        ("<p>z<ruby><rt>r</rt></ruby>a</p>", vec![]),
        ("<p><ruby>a<rt>r</p><p>b</p>", vec![]),
    ] {
        let d = open(to_docx(html.as_bytes(), Format::Html).unwrap().0);
        let mut b = Editor::blank();
        b.paste_html((b.start(), b.start()), html).unwrap();
        for (d, way) in [(&d, "file"), (&b.doc, "paste")] {
            assert_eq!(guides(d), pairs(&want), "{way} {html}");
        }
        let mut links = 0;
        crate::all_paragraphs(&d, &mut |p| links += p.chunks.iter().filter(|c| c.prop.link.is_some()).count());
        assert_eq!(links > 0, html.contains("href"), "{html}");
    }
}

#[test]
fn a_change_in_the_guide_is_a_change() {
    let doc = |over: &str| editor_with(&format!("<w:p>{}{}</w:p>", t("a "), guide("center", over, &t("東京")))).bytes().unwrap();
    let n = |a: &str, b: &str| {
        let s = Editor::new(doc(a)).unwrap().snapshot();
        let r = crate::compare::run(s, ooxml::Package::from_bytes(doc(b)).unwrap(), crate::compare::Task::Compare).unwrap().report;
        r.insertions + r.deletions
    };
    assert_eq!(n("a", "a"), 0);
    assert!(n("a", "b") > 0);
}
