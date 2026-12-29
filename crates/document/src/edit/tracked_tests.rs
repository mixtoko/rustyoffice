//! With the changes tracked, each edit accepted leaves what it does without tracking, and rejected,
//! what there was.
use super::*;
use crate::edit_tests::editor_with;

const TABLE: &str = "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>c1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>c2</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";
const PAGE: &str = "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
const BEGIN: &str = "<w:bookmarkStart w:id=\"7\" w:name=\"sitio\"/><w:commentRangeStart w:id=\"0\"/>";
const END: &str = "<w:commentRangeEnd w:id=\"0\"/><w:r><w:commentReference w:id=\"0\"/></w:r><w:bookmarkEnd w:id=\"7\"/>";

fn r(t: &str) -> String {
    format!("<w:r><w:t xml:space=\"preserve\">{t}</w:t></w:r>")
}
fn p(t: &str) -> String {
    format!("<w:p>{t}</w:p>")
}
fn xml(e: &Editor) -> String {
    String::from_utf8(e.tree.write()).unwrap()
}
/// What a person sees, and how it is laid out: the paragraphs with their format, and the tables.
fn seen(e: &Editor) -> Vec<String> {
    fn go(e: &Editor, x: &Elem, v: &mut Vec<String>) {
        for y in x.elems() {
            match y.local() {
                "p" => {
                    let q = |n: &str| y.child("pPr").and_then(|q| q.child(n)).and_then(|k| k.attr("val")).unwrap_or_default();
                    let mut bold = 0;
                    y.walk(&mut |r| bold += (r.is("r") && r.child("rPr").and_then(|k| k.child("b")).is_some_and(|b| b.attr("val").as_deref() != Some("0"))) as u32 * r.text_len());
                    v.push(format!("{}|{}|{}|{bold}", e.logical(y.id), q("jc"), q("pStyle")));
                }
                "tbl" => {
                    v.push("[".into());
                    go(e, y, v);
                    v.push("]".into());
                }
                _ => go(e, y, v),
            }
        }
    }
    let mut v = vec![];
    go(e, &e.tree.root, &mut v);
    v
}
trait TextLen {
    fn text_len(&self) -> u32;
}
impl TextLen for Elem {
    fn text_len(&self) -> u32 {
        self.elems().filter(|t| t.is("t")).map(|t| t.text().len() as u32).sum()
    }
}
fn places(e: &Editor) -> Vec<TextPos> {
    e.ids.iter().flat_map(|p| (0..=e.len(*p)).filter(|i| e.logical(*p).is_char_boundary(*i as usize)).map(|i| TextPos { p: *p, i })).collect()
}

type Edit = (&'static str, fn(&mut Editor, Selection) -> R<Selection>);
const EDITS: [Edit; 12] = [
    ("delete", |e, s| e.delete(s)),
    ("type", |e, s| e.write(s, "x", &[])),
    ("type twice", |e, s| {
        let s = e.write(s, "x", &[])?;
        e.write(s, "y", &[])
    }),
    ("paste text", |e, s| e.paste_text(s, "m\nn")),
    ("paste a paragraph", |e, s| {
        let n = e.ids[0];
        let c = Clip(vec![e.root(n).find(n).unwrap().clone()], e.part_at(n), false, vec![]);
        e.paste(s, &c)
    }),
    ("paste it all", |e, s| {
        let all = places(e);
        let mut c = e.copy(e.spread((all[0], all[all.len() - 1]))).ok_or("nothing")?;
        // Without tracking, its page sections go too.
        c.3.clear();
        e.paste(s, &c)
    }),
    ("enter", |e, s| e.split(s)),
    ("bold", |e, s| e.format_value(s, &[CharFormat::Bold(true)])),
    ("clear", |e, s| e.format_value(s, &[CharFormat::Clear])),
    ("bold and clear", |e, s| {
        let s = e.format_value(s, &[CharFormat::Bold(true)])?;
        e.format_value(s, &[CharFormat::Clear])
    }),
    ("style", |e, s| e.paragraphs_with(s, &ParaFormat::Style("Heading1".into()))),
    ("centre", |e, s| e.paragraphs_with(s, &ParaFormat::Align(Align::Center))),
];

fn bodies() -> [String; 9] {
    let heading = "<w:p><w:pPr><w:pStyle w:val=\"Heading1\"/><w:jc w:val=\"center\"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>ab</w:t></w:r></w:p>";
    [
        format!("{heading}<w:p/>{}", p(&r("cd"))),
        format!("{}{}", p(&format!("{}{PAGE}", r("a"))), p(&format!("{PAGE}{}", r("b")))),
        format!("{}{}", p(&format!("{}{BEGIN}{}{END}{}", r("a"), r("bc"), r("d"))), p(&r("ef"))),
        format!("{}{TABLE}{}", p(&r("ab")), p(&r("cd"))),
        format!("{}{}{TABLE}{}", p(&r("ab")), p(&r("m")), p(&r("cd"))),
        format!("{TABLE}<w:p/>{TABLE}{}", p(&r("cd"))),
        // An index, a section that ends and a list.
        format!("{}<w:sdt><w:sdtPr/><w:sdtContent>{}{}</w:sdtContent></w:sdt>{}", p(&r("ab")), p(&r("s")), p(&r("t")), p(&r("cd"))),
        format!("{}<w:p><w:pPr><w:sectPr><w:cols w:num=\"2\"/></w:sectPr></w:pPr>{}</w:p>{}", p(&r("a")), r("bc"), p(&r("de"))),
        format!("{}{}{}", p(&r("a")), format!("<w:p><w:pPr><w:numPr><w:ilvl w:val=\"1\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr>{}</w:p>", r("bc")).repeat(2), p(&r("d"))),
    ]
}
#[test]
fn accepted_is_as_untracked_and_rejected_as_before() {
    let all: Vec<String> = bodies().iter().enumerate().flat_map(|(n, body)| wrong_in(n, body)).collect();
    assert!(all.is_empty(), "{} wrong\n{}", all.len(), all.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
}
fn wrong_in(n: usize, body: &str) -> Vec<String> {
    let mut wrong = vec![];
    let base = editor_with(body);
    let (was, all) = (seen(&base), places(&base));
    let at = |e: &Editor, q: TextPos| TextPos { p: e.ids[base.order[&q.p]], i: q.i };
    for (i, a) in all.iter().enumerate() {
        for b in &all[i..] {
            for (name, edit) in EDITS {
                let one = |tracks: bool| {
                    let mut e = editor_with(body);
                    e.doc.track_changes = tracks;
                    let s = e.spread((at(&e, *a), at(&e, *b)));
                    edit(&mut e, s).map(|s| (e, s))
                };
                println!("@ {n} {name} {}:{}-{}:{}", base.order[&a.p], a.i, base.order[&b.p], b.i);
                let (Ok((plain, _)), Ok((mut e, s))) = (one(false), one(true)) else { continue };
                let place = format!("{n} {name} {}:{}-{}:{}", base.order[&a.p], a.i, base.order[&b.p], b.i);
                let marked = xml(&e);
                assert!(!marked.contains("Change><w:rPr><w:rPrChange"), "{place} {marked}");
                if !e.exists(s.0) || !e.exists(s.1) {
                    wrong.push(format!("{place}: the cursor is nowhere"));
                    continue;
                }
                for accept in [true, false] {
                    if !accept {
                        // Accepting is a step of its own, but not if there was nothing to accept.
                        (e, _) = one(true).unwrap();
                    }
                    e.resolve_all_changes(s, accept).unwrap_or(s);
                    let (mut is, mut should) = (seen(&e), if accept { seen(&plain) } else { was.clone() });
                    // Of two paragraphs that are joined, the format of which one stays is a
                    // matter of the change of the mark.
                    if accept && !["bold", "clear", "bold and clear", "style", "centre"].contains(&name) {
                        [&mut is, &mut should].into_iter().flatten().for_each(|t| t.truncate(t.find('|').unwrap_or(t.len())));
                    }
                    // A table pasted over a text that is only struck out stays under its line.
                    if accept && name == "paste it all" {
                        [&mut is, &mut should].into_iter().for_each(|v| v.retain(|t| !t.is_empty()));
                    }
                    if is != should {
                        wrong.push(format!("{place} accept={accept}\n   {is:?}\n   {should:?}"));
                    }
                }
            }
        }
    }
    wrong
}
#[test]
fn some_edits_after_others_and_all_rejected() {
    let mut n = 7u32;
    let mut some = |k: usize| {
        n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (n >> 16) as usize % k
    };
    let mut wrong = vec![];
    for round in 0..1200 {
        let bodies = bodies();
        let mut e = editor_with(&bodies[round % bodies.len()]);
        let was = seen(&e);
        e.doc.track_changes = true;
        let mut said = format!("{}", round % bodies.len());
        for _ in 0..3 {
            let v = places(&e);
            let (a, b) = (some(v.len()), some(v.len()));
            let s = e.spread((v[a.min(b)], v[a.max(b)]));
            let (name, edit) = EDITS[some(EDITS.len())];
            said += &format!(", {name} {}:{}-{}:{}", e.order[&s.0.p], s.0.i, e.order[&s.1.p], s.1.i);
            if let Ok(s) = edit(&mut e, s) {
                assert!(e.exists(s.0) && e.exists(s.1), "{said}");
            }
        }
        let k = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(seen(&k), seen(&e), "{said}");
        let s = (e.start(), e.start());
        e.resolve_all_changes(s, false).unwrap_or(s);
        if seen(&e) != was {
            wrong.push(format!("{said}\n   {:?}\n   {was:?}", seen(&e)));
        }
    }
    assert!(wrong.is_empty(), "{} wrong\n{}", wrong.len(), wrong.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
}

fn count(e: &Editor, what: &str) -> usize {
    xml(e).matches(what).count()
}
fn at(e: &Editor, p: usize, i: u32) -> TextPos {
    TextPos { p: e.ids[p], i }
}
#[test]
fn before_a_field_that_starts_the_paragraph() {
    for tracks in [false, true] {
        let mut e = editor_with(&p(PAGE));
        e.doc.track_changes = tracks;
        let mut s = (at(&e, 0, 0), at(&e, 0, 0));
        for c in ["H", "O", "LA"] {
            s = e.write(s, c, &[]).unwrap();
        }
        let x = xml(&e);
        assert!(x.find("HOLA").unwrap() < x.find("\"begin\"").unwrap(), "{x}");
        assert!(e.logical(e.ids[0]).starts_with("HOLA") && e.len(e.ids[0]) > 4);
        let k = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(k.logical(k.ids[0]), e.logical(e.ids[0]));
        // A comment, a format, and Enter there leave the field whole too.
        let mut e = editor_with(&p(&format!("{PAGE}{}", r("ab"))));
        e.doc.track_changes = tracks;
        let n = e.len(e.ids[0]) - 2;
        e.format_value((at(&e, 0, 0), at(&e, 0, n)), &[CharFormat::Bold(true)]).unwrap();
        e.set_comment((at(&e, 0, 0), at(&e, 0, n)), "nota").unwrap();
        let x = xml(&e);
        let of = |t: &str| x.find(t).unwrap_or_else(|| panic!("{t}: {x}"));
        assert!(of("commentRangeStart") < of("\"begin\"") && of("\"end\"") < of("commentRangeEnd"), "{x}");
        e.split((at(&e, 0, 0), at(&e, 0, 0))).unwrap();
        assert_eq!((e.len(e.ids[0]), e.len(e.ids[1])), (0, n + 2));
    }
}
#[test]
fn what_is_only_struck_out_keeps_its_comment() {
    let body = p(&format!("{}{BEGIN}{}{END}{}", r("a "), r("bc"), r(" d")));
    let mut e = editor_with(&body);
    e.doc.track_changes = true;
    e.write((at(&e, 0, 2), at(&e, 0, 4)), "x", &[]).unwrap();
    assert_eq!((count(&e, "commentReference"), count(&e, "bookmarkStart")), (1, 1));
    // Untracked they go with the text.
    let mut e = editor_with(&body);
    e.write((at(&e, 0, 2), at(&e, 0, 4)), "x", &[]).unwrap();
    assert_eq!((count(&e, "commentReference"), count(&e, "bookmarkStart")), (0, 0));
}
#[test]
fn the_sign_of_a_comment_whose_start_stays() {
    let first = p(&format!("{}{BEGIN}{}", r("aa "), r("bb")));
    let cell = TABLE.replace("c2</w:t></w:r>", &format!("c2</w:t></w:r>{END}"));
    for (body, to) in [(format!("{first}{}{}", p(&format!("{}{END}", r("cc"))), p(&r("dd"))), (2, 0)), (format!("{first}{cell}{}", p(&r("dd"))), (2, 2))] {
        let mut e = editor_with(&body);
        e.delete((at(&e, 0, 4), at(&e, to.0, to.1))).unwrap();
        let v = ["commentRangeStart", "commentRangeEnd", "commentReference", "bookmarkStart", "bookmarkEnd"].map(|w| count(&e, w));
        assert_eq!(v, [1; 5], "{}", xml(&e));
    }
    // And the other way round: what is left is its end.
    let start = TABLE.replacen("<w:r><w:t>c1", &format!("{BEGIN}<w:r><w:t>c1"), 1);
    let mut e = editor_with(&format!("{start}{}", p(&format!("{}{END}", r("dd")))));
    e.delete((at(&e, 0, 0), at(&e, 2, 1))).unwrap();
    assert_eq!(["commentRangeStart", "commentRangeEnd", "commentReference"].map(|w| count(&e, w)), [1; 3], "{}", xml(&e));
}
#[test]
fn a_table_pasted_under_another_one_is_apart() {
    let mut e = editor_with(&format!("{}{TABLE}<w:p/>{}", p(&r("a")), p(&r("z"))));
    let c = e.copy((at(&e, 0, 1), at(&e, 2, 2))).unwrap();
    let s = at(&e, 3, 0);
    e.paste((s, s), &c).unwrap();
    assert!(!xml(&e).contains("</w:tbl><w:tbl>"), "{}", xml(&e));
    assert_eq!(count(&e, "<w:tbl>"), 2);
}
#[test]
fn what_the_author_inserted_with_a_table_goes() {
    let mut e = editor_with(&format!("{}{}", p(&r("ab")), p(&r("cd"))));
    let was = seen(&e);
    e.doc.track_changes = true;
    let from = editor_with(&format!("{}{TABLE}{}", p(&r("m")), p(&r("n"))));
    let c = from.copy((at(&from, 0, 0), at(&from, 3, 1))).unwrap();
    let s = e.paste((at(&e, 0, 1), at(&e, 0, 1)), &c).unwrap();
    assert_eq!(count(&e, "<w:tbl>"), 1);
    e.delete((at(&e, 0, 1), s.1)).unwrap();
    assert_eq!((seen(&e), count(&e, "<w:del "), count(&e, "<w:ins ")), (was, 0, 0), "{}", xml(&e));
}
#[test]
fn a_struck_note_has_no_number() {
    let mut e = editor_with(&format!("{}{}", p(&r("ab")), p(&r("cd"))));
    for k in 0..2 {
        let s = at(&e, k, 1);
        let s = e.insert_note((s, s), false).unwrap();
        e.write(s, "nota", &[]).unwrap();
    }
    e.doc.track_changes = true;
    e.delete((at(&e, 0, 0), at(&e, 0, e.len(e.ids[0])))).unwrap();
    assert_eq!(e.doc.notes.iter().map(|n| n.mark.clone()).collect::<Vec<_>>(), ["1"]);
}
