//! Chapters that are cut or copied with their page section, and pasted somewhere else.
use crate::edit::*;
use crate::{Document, Section};
use ooxml::Package;
use std::collections::BTreeMap;

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % n
    }
}

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// A document with these children of the body, and these texts as headers `rIdH0`, `rIdH1`…
fn document(body: &str, heads: &[&str]) -> Editor {
    let mut q = crate::blank::template();
    for (i, t) in heads.iter().enumerate() {
        let x = format!("<w:hdr xmlns:w=\"{W}\"><w:p><w:r><w:t>{t}</w:t></w:r></w:p></w:hdr>");
        let id = ooxml::parts::add_part(&mut q, "word/document.xml", &format!("word/head{i}.xml"), x.into_bytes(), "header", "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml").unwrap();
        ooxml::parts::edit(&mut q, "word/_rels/document.xml.rels", |t| {
            t.root.elems_mut().filter(|x| x.attr("Id").as_deref() == Some(&id)).for_each(|x| x.set_attr("Id", &format!("rIdH{i}")));
            Ok(())
        })
        .unwrap();
    }
    q.set("word/document.xml", format!("<w:document xmlns:w=\"{W}\" xmlns:r=\"{R}\"><w:body>{body}</w:body></w:document>").into_bytes());
    Editor::new(q.write().unwrap()).unwrap()
}
/// A section of this paper; `more` goes before it, and `after` after it.
fn sect(w: u32, h: u32, more: &str, after: &str) -> String {
    format!("<w:sectPr>{more}<w:pgSz w:w=\"{w}\" w:h=\"{h}\"/><w:pgMar w:top=\"1400\" w:right=\"1000\" w:bottom=\"1400\" w:left=\"1000\" w:header=\"700\" w:footer=\"700\" w:gutter=\"0\"/>{after}</w:sectPr>")
}
fn para(t: &str, s: &str) -> String {
    format!("<w:p><w:pPr>{s}</w:pPr><w:r><w:t xml:space=\"preserve\">{t}</w:t></w:r></w:p>")
}
fn head(i: usize) -> String {
    format!("<w:headerReference w:type=\"default\" r:id=\"rIdH{i}\"/>")
}
fn at(e: &Editor, s: &str, i: u32) -> TextPos {
    let mut p = e.start().p;
    loop {
        if e.logical(p) == s {
            return TextPos { p, i };
        }
        p = e.neighbor(p, 1).unwrap_or_else(|| panic!("no «{s}»"));
    }
}
/// How the page of a section is: paper, margins, columns, number and header.
fn page(s: &Section) -> String {
    let mut h = String::new();
    crate::paragraphs(s.headers[0].as_deref().map_or(&[], |v| &v[..]), &mut |p| h += &p.text());
    format!("{:.0}x{:.0} {:.0} {} {h}", s.width, s.height, s.margin[1], s.columns)
}
/// The text of each section, and how its page is.
fn seen(d: &Document) -> Vec<(String, String)> {
    let text = |s: &Section| {
        let mut v = vec![];
        crate::paragraphs(&s.blocks, &mut |p| v.push(p.text()));
        v.join("/")
    };
    d.sections.iter().map(|s| (page(s), text(s))).collect()
}
fn written(e: &mut Editor) -> String {
    String::from_utf8(Package::from_bytes(e.bytes().unwrap()).unwrap().part("word/document.xml").unwrap().to_vec()).unwrap()
}
const TALL: &str = "595x842 50 1 ";
const WIDE: &str = "842x595 50 1 ";

fn four() -> Editor {
    let body = [
        para("One", ""), para("one", &sect(11906, 16838, &head(0), "")),
        para("Two", ""), para("two", &sect(16838, 11906, "", "")),
        para("Three", ""), para("three", &sect(11906, 16838, &head(1), "")),
        para("Four", ""), para("four", ""), sect(11906, 16838, "", ""),
    ];
    document(&body.concat(), &["a", "b"])
}
fn told(v: &[(&str, &str, &str)]) -> Vec<(String, String)> {
    v.iter().map(|(p, h, t)| (format!("{p}{h}"), t.to_string())).collect()
}

#[test]
fn a_chapter_takes_its_sideways_page() {
    let mut e = four();
    let was = written(&mut e);
    let s = (at(&e, "Two", 0), at(&e, "Three", 0));
    let clip = e.copy(s).unwrap();
    e.delete(s).unwrap();
    assert_eq!(seen(&e.doc), told(&[(TALL, "a", "One/one"), (TALL, "b", "Three/three"), (TALL, "b", "Four/four")]));
    // At the end, in the middle of a paragraph, at the start of a section and at the very start.
    let places: [(&str, u32, Vec<(String, String)>); 4] = [
        ("four", 4, told(&[(TALL, "a", "One/one"), (TALL, "b", "Three/three"), (TALL, "b", "Four/four"), (WIDE, "a", "Two/two"), (TALL, "b", "")])),
        ("three", 2, told(&[(TALL, "a", "One/one"), (TALL, "b", "Three/th"), (WIDE, "a", "Two/two"), (TALL, "b", "ree"), (TALL, "b", "Four/four")])),
        ("Four", 0, told(&[(TALL, "a", "One/one"), (TALL, "b", "Three/three"), (WIDE, "a", "Two/two"), (TALL, "b", "Four/four")])),
        ("One", 0, told(&[(WIDE, "a", "Two/two"), (TALL, "a", "One/one"), (TALL, "b", "Three/three"), (TALL, "b", "Four/four")])),
    ];
    for (t, i, now) in places {
        let p = at(&e, t, i);
        let s = e.paste((p, p), &clip).unwrap();
        assert_eq!(seen(&e.doc), now, "{t}");
        assert_eq!(s.1.i, 0, "{t}");
        let d = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(seen(&d.doc), now, "{t}, read again");
        e.undo(false);
        e.undo(true);
        assert_eq!(seen(&e.doc), now, "{t}, done again");
        e.undo(false);
    }
    e.undo(false);
    assert_eq!(written(&mut e), was);
}
/// Cut and pasted where it was, nothing has changed.
#[test]
fn back_to_its_place() {
    let mut e = four();
    let was = seen(&e.doc);
    let s = (at(&e, "Two", 0), at(&e, "Three", 0));
    let clip = e.copy(s).unwrap();
    let c = e.delete(s).unwrap();
    e.paste(c, &clip).unwrap();
    assert_eq!(seen(&e.doc), was);
    // Over itself, and all of the document.
    let s = (at(&e, "Two", 0), at(&e, "Three", 0));
    e.paste(s, &clip).unwrap();
    assert_eq!(seen(&e.doc), was);
    let now = written(&mut e);
    let all = (at(&e, "One", 0), at(&e, "four", 4));
    let clip = e.copy(all).unwrap();
    e.paste(all, &clip).unwrap();
    assert_eq!(seen(&e.doc), was);
    e.undo(false);
    assert_eq!(written(&mut e), now);
}
/// A section without a header does not show that of where it goes, nor gives its own to what follows.
#[test]
fn headers_of_nobody_else() {
    let body = [para("One", &sect(11906, 16838, "", "")), para("Two", &sect(16838, 11906, &head(0), "")), para("Three", ""), sect(11906, 16838, &head(1), "")];
    let mut e = document(&body.concat(), &["a", "b"]);
    let clip = e.copy((at(&e, "One", 0), at(&e, "Two", 0))).unwrap();
    let p = at(&e, "Three", 2);
    e.paste((p, p), &clip).unwrap();
    assert_eq!(seen(&e.doc), told(&[(TALL, "", "One"), (WIDE, "a", "Two"), (TALL, "b", "Th"), (TALL, "", "One"), (TALL, "b", "ree")]));
    e.undo(false);
    let clip = e.copy((at(&e, "Two", 0), at(&e, "Three", 0))).unwrap();
    let p = at(&e, "One", 1);
    e.paste((p, p), &clip).unwrap();
    assert_eq!(seen(&e.doc), told(&[(TALL, "", "O"), (WIDE, "a", "Two"), (TALL, "", "ne"), (WIDE, "a", "Two"), (TALL, "b", "Three")]));
}
/// The first page, the numbers and how the next one starts are of each section.
#[test]
fn what_is_only_of_one_section() {
    let ty = |t: &str| format!("<w:type w:val=\"{t}\"/>");
    let body = [
        para("One", &sect(11906, 16838, &ty("continuous"), "<w:pgNumType w:start=\"7\"/><w:cols w:num=\"2\"/><w:titlePg/>")),
        para("Two", ""), sect(11906, 16838, &ty("oddPage"), "<w:pgNumType w:start=\"3\"/>"),
    ];
    let mut e = document(&body.concat(), &[]);
    let of = |e: &Editor| e.doc.sections.iter().map(|s| (s.start, s.columns, s.page_num_start, s.title_page)).collect::<Vec<_>>();
    let [one, two] = of(&e)[..] else { panic!() };
    let s = (at(&e, "One", 0), at(&e, "Two", 0));
    let clip = e.copy(s).unwrap();
    e.delete(s).unwrap();
    assert_eq!(of(&e), [two]);
    let p = at(&e, "Two", 1);
    e.paste((p, p), &clip).unwrap();
    assert_eq!(of(&e), [two, one, (crate::Start::Continuous, 1, None, false)]);
}
/// Where there can be no sections, or it is not known what becomes of them, only the text goes.
#[test]
fn only_the_text() {
    let cell = "<w:tbl><w:tblGrid><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";
    let body = [para("One", &sect(16838, 11906, "", "")), para("Two", ""), cell.to_string(), para("Three", ""), sect(11906, 16838, "", "")].concat();
    let mut e = document(&body, &[]);
    let clip = e.copy((at(&e, "One", 0), at(&e, "Two", 0))).unwrap();
    let p = at(&e, "cell", 2);
    e.paste((p, p), &clip).unwrap();
    assert_eq!(seen(&e.doc), told(&[(WIDE, "", "One"), (TALL, "", "Two/ceOne/ll/Three")]));
    e.undo(false);
    // Another document.
    let mut o = document(&(para("other", "") + &sect(11906, 16838, "", "")), &[]);
    let q = e.carry(&std::sync::Arc::new(clip.clone()), &[]).unwrap().parts.unwrap().whole().unwrap();
    let p = at(&o, "other", 5);
    o.paste_carried((p, p), q, true, false).unwrap();
    assert_eq!(seen(&o.doc), told(&[(TALL, "", "otherOne/")]));
    // Part of a section.
    let clip = e.copy((at(&e, "One", 1), at(&e, "Two", 0))).unwrap();
    let p = at(&e, "Three", 5);
    e.paste((p, p), &clip).unwrap();
    assert_eq!(e.doc.sections.len(), 2);
    e.undo(false);
    // With the changes tracked, all accepted is what there was before sections went with the text.
    let clip = e.copy((at(&e, "One", 0), at(&e, "Two", 0))).unwrap();
    e.doc.track_changes = true;
    let was = seen(&e.doc);
    e.paste((p, p), &clip).unwrap();
    assert_eq!(e.doc.sections.len(), 2);
    e.resolve_all_changes((e.start(), e.start()), false).unwrap();
    assert_eq!(seen(&e.doc), was);
}
/// A table at the start of the section, and one before where it is pasted.
#[test]
fn beside_tables() {
    let t = |s: &str| format!("<w:tbl><w:tblGrid><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>{s}</w:t></w:r></w:p></w:tc></w:tr></w:tbl>");
    let body = [para("One", &sect(11906, 16838, "", "")), t("cell"), para("Two", &sect(16838, 11906, "", "")), para("Three", ""), t("other"), para("Four", ""), sect(11906, 16838, "", "")].concat();
    let mut e = document(&body, &[]);
    let clip = e.copy((at(&e, "cell", 0), at(&e, "Three", 0))).unwrap();
    let p = at(&e, "Four", 0);
    e.paste((p, p), &clip).unwrap();
    assert_eq!(seen(&e.doc), told(&[(TALL, "", "One"), (WIDE, "", "cell/Two"), (TALL, "", "Three/other/"), (WIDE, "", "cell/Two"), (TALL, "", "Four")]));
}

/// Each word of the text with how its page is; words are not repeated.
fn words(d: &Document) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    for s in &d.sections {
        crate::paragraphs(&s.blocks, &mut |p| p.text().split_whitespace().for_each(|w| {
            m.insert(w.to_string(), page(s));
        }));
    }
    m
}
fn all_text(d: &Document) -> String {
    let mut t = String::new();
    d.sections.iter().for_each(|s| crate::paragraphs(&s.blocks, &mut |p| t += &p.text()));
    t
}
/// Documents, pieces and places at random: each word is on the page that it was, or on that of where
/// it went if it did not take all of its section.
#[test]
fn chapters_at_random() {
    let rounds: u64 = std::env::var("SECTIONS").ok().and_then(|v| v.parse().ok()).unwrap_or(300);
    let mut moved = 0;
    for seed in 0..rounds {
        let mut g = Rng(seed + 1);
        let n = 2 + g.below(4);
        // The section of each paragraph.
        let (mut body, mut of) = (String::new(), vec![]);
        for k in 0..n {
            let (w, h) = [(11906, 16838), (16838, 11906), (8391, 11906)][g.below(3)];
            let more = if g.below(3) == 0 { head(k) } else { String::new() };
            let more = more + ["", "<w:type w:val=\"continuous\"/>", "<w:type w:val=\"nextPage\"/>"][g.below(3)];
            let s = sect(w, h, &more, ["", "<w:cols w:num=\"2\" w:space=\"500\"/>", "<w:titlePg/>"][g.below(3)]);
            let m = 1 + g.below(4);
            for i in 0..m {
                let t = format!(" w{0} x{0} y{0} ", of.len());
                of.push(k);
                body += &para(&t, if i + 1 == m && k + 1 < n { &s } else { "" });
            }
            if k + 1 == n {
                body += &s;
            }
        }
        let names: Vec<String> = (0..n).map(|k| format!("head{k}")).collect();
        let mut e = document(&body, &names.iter().map(|s| s.as_str()).collect::<Vec<_>>());
        let (doc, before, text) = (written(&mut e), words(&e.doc), all_text(&e.doc));
        let len = |i: usize| format!(" w{i} x{i} y{i} ").len() as u32;
        let place = |e: &Editor, i: usize, at_word: u32| at(e, &format!(" w{i} x{i} y{i} "), [0, 0, 4 + (i > 9) as u32, len(i)][at_word as usize]);
        // A piece that starts at a paragraph, or in the middle of it.
        let a = g.below(of.len());
        let b = a + g.below(of.len() - a);
        let (wa, wb) = (if g.below(4) == 0 { 2 } else { 0 }, [0, 0, 2, 3][g.below(4)]);
        let (pa, pb) = (place(&e, a, wa), place(&e, b, wb));
        if a == b && pa.i >= pb.i {
            continue;
        }
        let clip = e.copy((pa, pb)).unwrap();
        // The sections that go whole: from their first paragraph, and with the end of the last.
        let starts = |i: usize| i == 0 || of[i - 1] != of[i];
        let whole = |k: usize| k < of[b] && of.iter().position(|x| *x == k).is_some_and(|f| if f == a { wa == 0 } else { f > a }) && wa == 0 && starts(a);
        let gone = |i: usize, w: usize| {
            let at = |i: usize, w: usize| (i, [1, 4 + (i > 9) as u32, 7 + 2 * (i > 9) as u32][w]);
            at(i, w) >= (a, pa.i) && at(i, w) < (b, pb.i)
        };
        // Out of the piece, between two words.
        let spots: Vec<(usize, u32)> = (0..of.len()).flat_map(|i| [(i, 0u32), (i, 2), (i, 3)]).filter(|(i, w)| *i < a || *i > b || (*i == b && *w == 3 && wb != 3)).collect();
        let Some(&(d, wd)) = spots.get(g.below(spots.len().max(1))) else { continue };
        let cut = g.below(3) > 0;
        if d == b && cut {
            continue;
        }
        let what = format!("{seed}: {a}.{wa}-{b}.{wb} to {d}.{wd}, cut {cut}, {of:?}");
        let steps = if cut { 2 } else { 1 };
        if cut {
            e.delete((pa, pb)).unwrap();
        }
        // The start or the end of a paragraph that has just been joined to another is inside of it now.
        let to = place(&e, d, wd);
        let target = before[&format!("w{d}")].clone();
        e.paste((to, to), &clip).unwrap();
        let now = words(&e.doc);
        // Half a section whose end is taken is of the next one, as always.
        let torn = cut && of[a] != of[b] && !(wa == 0 && starts(a));
        for i in 0..of.len() {
            for (w, l) in ["w", "x", "y"].iter().enumerate() {
                let word = format!("{l}{i}");
                if torn && of[i] == of[a] || !cut && gone(i, w) {
                    continue;
                }
                let as_was = !gone(i, w) || whole(of[i]);
                let must = if as_was { &before[&word] } else { &target };
                if torn && !as_was && of[d] == of[a] {
                    continue;
                }
                assert_eq!(now.get(&word), Some(must), "{what}: {word}");
            }
        }
        if (0..of.len()).any(|i| whole(of[i]) && gone(i, 0)) {
            moved += 1;
        }
        if cut {
            let sorted = |s: &str| {
                let mut v: Vec<char> = s.chars().collect();
                v.sort_unstable();
                v
            };
            assert_eq!(sorted(&all_text(&e.doc)), sorted(&text), "{what}");
        }
        let saved = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(seen(&saved.doc), seen(&e.doc), "{what}, saved");
        for _ in 0..steps {
            e.undo(false);
        }
        assert_eq!(written(&mut e), doc, "{what}, undone");
        for _ in 0..steps {
            e.undo(true);
        }
        assert_eq!(words(&e.doc), now, "{what}, done again");
    }
    assert!(moved * 10 > rounds, "{moved}");
}
