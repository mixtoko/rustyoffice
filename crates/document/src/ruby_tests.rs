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

use crate::edit::{RubySettings, TextPos};

fn put(text: &str, each: bool) -> Option<RubySettings> {
    Some(RubySettings { text: text.into(), each, align: RubyAlign::Center, size: 6. })
}
fn at(e: &Editor, a: u32, b: u32) -> (TextPos, TextPos) {
    let p = e.start().p;
    (TextPos { p, i: a }, TextPos { p, i: b })
}

#[test]
fn it_is_put_changed_and_taken_away() {
    let mut e = editor_with(&format!("<w:p><w:r><w:rPr><w:b/><w:u w:val=\"single\"/><w:sz w:val=\"24\"/></w:rPr><w:t>one two</w:t></w:r>{}</w:p>", t(" three")));
    // With nothing selected, over the word.
    let s = at(&e, 5, 5);
    let was = e.ruby_at(s).unwrap();
    assert_eq!((was.base.as_str(), was.now, was.usual_size), ("two", None, 6.));
    e.set_ruby(s, put(" gu  ide ", false)).unwrap();
    assert_eq!(guides(&e.doc), pairs(&[("gu ide", "two")]));
    let r = e.ruby_at(s).unwrap().now.unwrap();
    assert_eq!(r, put("gu ide", false).unwrap());
    let mut looks = vec![];
    crate::all_paragraphs(&e.doc, &mut |p| looks.extend(p.chunks.iter().filter_map(|c| c.prop.ruby.clone())));
    assert!(looks[0].prop.bold && looks[0].prop.underline.is_none() && looks[0].prop.size == 6.);
    assert_eq!(guides(&open(e.bytes().unwrap())), guides(&e.doc));
    // What is written at its ends is outside, and in the middle, under it.
    e.write(at(&e, 7, 7), "X", &[]).unwrap();
    e.write(at(&e, 4, 4), "Y", &[]).unwrap();
    e.write(at(&e, 6, 6), "Z", &[]).unwrap();
    assert_eq!((guides(&e.doc), e.logical(e.start().p)), (pairs(&[("gu ide", "tZwo")]), "one YtZwoX three".to_string()));
    // Another one over it and what is around, and none.
    e.set_ruby(at(&e, 0, 6), put("all", false)).unwrap();
    assert_eq!(guides(&e.doc), pairs(&[("all", "one YtZwo")]));
    e.set_ruby(at(&e, 2, 2), None).unwrap();
    assert!(guides(&e.doc).is_empty() && !e.bytes().is_err());
    assert_eq!(e.logical(e.start().p), "one YtZwoX three");
    assert!(e.set_ruby(at(&e, 2, 2), None).is_err());
    e.undo(false).unwrap();
    e.undo(false).unwrap();
    assert_eq!(guides(&e.doc), pairs(&[("gu ide", "tZwo")]));
    // Without its text it goes away.
    e.delete(at(&e, 5, 9)).unwrap();
    assert!(!crate::index_tests::part(&mut e, "word/document.xml").contains("w:ruby"));
}

#[test]
fn one_for_each_letter() {
    let mut e = editor_with(&format!("<w:p>{}</w:p>", t("a 東京 z")));
    let s = at(&e, 2, 8);
    assert!(e.set_ruby(s, put("とう", true)).unwrap_err().contains("1 para 2"));
    e.set_ruby(s, put("とう きょう", true)).unwrap();
    assert_eq!(guides(&e.doc), pairs(&[("とう", "東"), ("きょう", "京")]));
    let r = e.ruby_at(s).unwrap();
    assert_eq!((r.base.as_str(), r.now.clone()), ("東京", put("とう きょう", true)));
    // Those of a word come together with the cursor in one of them.
    assert_eq!(e.ruby_at(at(&e, 8, 8)), Some(r));
    // All in one.
    e.set_ruby(s, put("とうきょう", false)).unwrap();
    assert_eq!(guides(&e.doc), pairs(&[("とうきょう", "東京")]));
    for (bad, a, b) in [("", 2, 8), ("x", 1, 2)] {
        assert_eq!(e.set_ruby(at(&e, a, b), put(bad, false)).is_err(), bad.is_empty());
    }
}

#[test]
fn where_it_cannot_go() {
    let link = "<w:hyperlink w:anchor=\"x\"><w:r><w:t>link</w:t></w:r></w:hyperlink>";
    let mut e = editor_with(&format!("<w:p>{}{link}{}<w:r><w:br/></w:r></w:p>", t("ab"), t("cd")));
    assert!(e.set_ruby(at(&e, 1, 4), put("x", false)).is_err());
    assert!(e.set_ruby(at(&e, 7, 9), put("x", false)).is_err());
    assert!(guides(&e.doc).is_empty());
    e.set_ruby(at(&e, 3, 5), put("x", false)).unwrap();
    assert_eq!(guides(&e.doc), pairs(&[("x", "in")]));
    // Another guide does not go under one: it is parted, and both halves keep it.
    let c = e.copy(at(&e, 3, 5)).unwrap();
    e.set_ruby(at(&e, 6, 8), put("y", false)).unwrap();
    e.paste(at(&e, 7, 7), &c).unwrap();
    assert_eq!(guides(&e.doc), pairs(&[("x", "in"), ("y", "c"), ("x", "in"), ("y", "d")]));
}

#[test]
fn with_the_changes_tracked() {
    let mut e = editor_with(&format!("<w:p>{}{}{}</w:p>", t("a "), guide("center", "gu", &t("base")), t(" z")));
    e.doc.track_changes = true;
    e.delete(at(&e, 2, 6)).unwrap();
    let mut b = Editor::new(e.bytes().unwrap()).unwrap();
    b.resolve_all_changes((b.start(), b.start()), true).unwrap();
    assert!(!crate::index_tests::part(&mut b, "word/document.xml").contains("w:ruby"));
    assert_eq!(b.logical(b.start().p), "a  z");
    let mut b = Editor::new(e.bytes().unwrap()).unwrap();
    b.resolve_all_changes((b.start(), b.start()), false).unwrap();
    assert_eq!(guides(&b.doc), pairs(&[("gu", "base")]));
}
