//! What is done to thousands of pieces at once: the same as one by one, and without going over
//! everything again for each.
use super::*;
use crate::edit_tests::editor_with;

struct Dice(u64);
impl Dice {
    fn n(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}
const WORDS: [&str; 9] = ["a", " b", "a a", "ab  ", "", "x a ", "  ", "ba&amp;a", " a"];

/// Runs with text, tabs, notes, links, changes, fields (some without an end or a beginning), simple
/// ones and texts with alternatives.
fn pieces(d: &mut Dice, n: usize, deep: usize) -> String {
    let mark = |k: &str| format!("<w:r><w:fldChar w:fldCharType=\"{k}\"/></w:r>");
    let mut o = String::new();
    for _ in 0..n {
        let t = WORDS[d.n(9) as usize];
        let preserve = if d.n(4) == 0 { "" } else { " xml:space=\"preserve\"" };
        let run = format!("<w:r><w:t{preserve}>{t}</w:t></w:r>");
        let inner = |d: &mut Dice| if deep == 0 { run.clone() } else { let k = d.n(3) as usize + 1; pieces(d, k, deep - 1) };
        o += &match d.n(16) {
            0 => format!("<w:r><w:rPr><w:b/></w:rPr><w:t{preserve}>{t}</w:t><w:tab/><w:t>a</w:t></w:r>"),
            1 => format!("<w:hyperlink w:anchor=\"s\">{}</w:hyperlink>", inner(d)),
            2 => format!("<w:ins w:id=\"{}\" w:author=\"Z\">{}</w:ins>", d.n(900), inner(d)),
            3 => format!("<w:fldSimple w:instr=\" DATE \">{}</w:fldSimple>", inner(d)),
            4 => format!("{}<w:r><w:instrText> PAGE </w:instrText></w:r>{}{}{}", mark("begin"), mark("separate"), inner(d), mark("end")),
            9 => format!("<w:r><w:rPr><w:rPrChange w:id=\"{}\" w:author=\"Z\"><w:rPr/></w:rPrChange></w:rPr><w:t{preserve}>{t}</w:t><w:t>b</w:t></w:r>", d.n(900)),
            5 if d.n(4) == 0 => mark(["begin", "end", "separate"][d.n(3) as usize]),
            6 => "<w:bookmarkStart w:id=\"3\" w:name=\"s\"/><w:r><w:br/></w:r><w:bookmarkEnd w:id=\"3\"/>".into(),
            7 => format!("<mc:AlternateContent><mc:Choice Requires=\"wps\">{}</mc:Choice><mc:Fallback>{run}</mc:Fallback></mc:AlternateContent>", run),
            8 => "<w:proofErr w:type=\"spellStart\"/>".into(),
            10 if deep > 0 => format!("<w:r><w:ruby><w:rubyPr/><w:rt><w:r><w:t>g</w:t></w:r></w:rt><w:rubyBase>{run}{run}</w:rubyBase></w:ruby></w:r>"),
            _ => run,
        };
    }
    o
}
fn xml(e: &Editor) -> String {
    String::from_utf8(e.tree.write()).unwrap()
}
fn of(body: &str) -> Editor {
    editor_with(body)
}
/// What is gone over while it is done, in children of paragraphs.
fn walks(f: impl FnOnce()) -> usize {
    let n = many::WALKS.get();
    f();
    many::WALKS.get() - n
}
fn whole(e: &Editor) -> Selection {
    let (a, b) = (e.ids[0], *e.ids.last().unwrap());
    (TextPos { p: a, i: 0 }, TextPos { p: b, i: e.len(b) })
}

#[test]
fn the_places_of_all_the_pieces_are_the_ones_found_one_by_one() {
    let mut d = Dice(77);
    for _ in 0..400 {
        let e = of(&format!("<w:p>{}</w:p>", pieces(&mut d, 9, 2)));
        let id = e.ids[0];
        let (p, f) = (e.root(id).find(id).unwrap(), e.fonts(id));
        let h = many::Homes::of(p);
        for x in f.iter().filter(|x| x.id != 0) {
            assert_eq!(h.runs_of(x), runs_of(p, x), "{x:?} {}", xml(&e));
            assert_eq!(h.shown_field(x.id), shown_field(p, x.id), "{x:?} {}", xml(&e));
            assert!(h.alternates || alternate(p, x.id).is_none());
        }
        let m = many::Marked::of(p, &f);
        for x in f.iter().filter(|x| x.id != 0) {
            let run = || path(p, x.id).and_then(|c| p.at_path(&c[..c.len() - 1])).filter(|r| r.child("rPr").is_some_and(|y| y.child("rPrChange").is_some()));
            let old = changes::rev_of(p, x.id).map(|r| (r.id, true)).or_else(|| run().map(|r| (r.id, false)));
            assert_eq!(m.change(x.id), old, "{x:?} {}", xml(&e));
            if let Some((id, _)) = old {
                let w = p.find(id).unwrap();
                let v: Vec<(u32, u32)> = runs(&f).filter(|(_, x)| x.id != 0 && w.find(x.id).is_some()).map(|(a, x)| (a, a + x.len)).collect();
                assert_eq!(m.extent(id), (v.iter().map(|x| x.0).min().unwrap(), v.iter().map(|x| x.1).max().unwrap()), "{}", xml(&e));
            }
        }
        // And what is removed together leaves what it does one by one.
        let ids: Vec<u32> = f.iter().filter(|x| x.id != 0 && d.n(3) > 0).map(|x| x.id).collect();
        let (mut a, mut b) = (p.clone(), p.clone());
        for i in &ids {
            remove(&mut a, *i);
        }
        many::remove_all(&mut b, &ids.iter().copied().collect());
        let w = |x: &Elem| { let mut s = String::new(); x.write(&mut s); s };
        assert_eq!(w(&a), w(&b), "{}", xml(&e));
    }
}
#[test]
fn replacing_together_leaves_the_same_file_as_one_by_one() {
    let mut d = Dice(5);
    for k in 0..600 {
        let body = format!("<w:p>{}</w:p>", pieces(&mut d, 8, 1));
        let (de, a) = [("a", "xy"), ("a", ""), ("a", " "), (" ", ""), (" ", "_"), ("a a", "z"), ("b", " c "), ("ab", "a\tb"), ("a", "  ")][k % 9];
        let make = |alone: bool| {
            many::ALONE.set(alone);
            let mut e = of(&body);
            let s = whole(&e);
            let r = e.replace(de, a, None, s).map(|x| x.0);
            many::ALONE.set(false);
            (r, xml(&e))
        };
        assert_eq!(make(false), make(true), "{de:?} {a:?} {body}");
    }
}
/// The letters of a drop cap are read with the text after them.
#[test]
fn replacing_past_a_drop_cap_is_the_same_too() {
    let mut d = Dice(11);
    let mut some = 0;
    for k in 0..200 {
        let text = pieces(&mut d, 80, 0);
        let body = format!("<w:p><w:pPr><w:keepNext/><w:framePr w:dropCap=\"drop\" w:lines=\"3\" w:wrap=\"around\" w:vAnchor=\"text\" w:hAnchor=\"text\"/></w:pPr><w:r><w:t>a</w:t></w:r></w:p><w:p>{text}</w:p><w:p><w:r><w:t>a ba</w:t></w:r></w:p>");
        let (de, a) = [("a", "xy"), ("a", ""), ("aa", "z"), ("ab", "c"), ("a ", "  ")][k % 5];
        let make = |alone: bool| {
            many::ALONE.set(alone);
            let mut e = of(&body);
            e.doc.track_changes = k % 3 == 0;
            let s = whole(&e);
            let r = e.replace(de, a, None, s).map(|x| x.0);
            many::ALONE.set(false);
            (r, undated(&e))
        };
        let new = make(false);
        assert_eq!(new, make(true), "{de:?} {a:?} {body}");
        some += usize::from(new.0.is_ok_and(|n| n > 5));
    }
    assert!(some > 60, "{some}");
}
fn undated(e: &Editor) -> String {
    let x = xml(e);
    x.split("w:date=\"").enumerate().map(|(i, s)| if i == 0 { s } else { s.split_once('"').map_or("", |x| x.1) }).collect()
}
/// By parts of the paragraph, the file is the one that comes out of all of it.
#[test]
fn many_changes_in_a_paragraph_by_parts() {
    let mut d = Dice(31);
    let mut divided = 0;
    for k in 0..240 {
        // The marks without a pair leave the paragraph in one part: few of them.
        let deep = k % 2;
        let mut body = pieces(&mut d, 150, deep);
        if k % 5 > 0 {
            for m in ["begin", "end"] {
                let alone = format!("<w:r><w:fldChar w:fldCharType=\"{m}\"/></w:r>");
                if xml(&of(&format!("<w:p>{body}</w:p>"))).matches("\"begin\"").count() != body.matches("\"end\"").count() {
                    body = body.replace(&alone, "");
                }
            }
        }
        let body = format!("<w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr>{body}</w:p>");
        let (de, a) = [("a", "xy"), ("a", ""), (" ", "_"), ("a a", "z"), ("ab", "a\tb")][k % 5];
        let make = |alone: bool| {
            many::ALONE.set(alone);
            let mut e = of(&body);
            e.doc.track_changes = k % 3 > 0;
            let s = whole(&e);
            let v: Vec<Selection> = search::Pattern::new(de, Default::default()).unwrap().replacements(&e.logical(s.0.p), "").iter().map(|x| (TextPos { i: x.0 as u32, ..s.0 }, TextPos { i: x.1 as u32, ..s.0 })).collect();
            if let [first, more @ ..] = &v[..] {
                e.lend_ranges(*first, more);
                e.format_value(*first, &[CharFormat::Bold(true)]).unwrap();
            }
            let bold = undated(&e);
            e.lend_ranges(s, &[]);
            let n = e.replace(de, a, None, s).map(|x| x.0);
            many::ALONE.set(false);
            (n, bold, undated(&e))
        };
        let (new, old) = (make(false), make(true));
        for (n, o) in [(&new.1, &old.1), (&new.2, &old.2)] {
            if let Some(i) = n.bytes().zip(o.bytes()).position(|(a, b)| a != b) {
                let around = |s: &str| String::from_utf8_lossy(&s.as_bytes()[i.saturating_sub(300)..s.len().min(i + 200)]).into_owned();
                panic!("{k} {de:?} {a:?}\n{}\n{}", around(n), around(o));
            }
        }
        assert_eq!(new.0, old.0);
        divided += usize::from(new.0.is_ok_and(|n| n > 20));
    }
    assert!(divided > 60, "{divided}");
}
#[test]
fn a_paragraph_in_many_pieces_is_not_gone_over_for_each() {
    let field = "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
    let body = format!("<w:p>{}</w:p>", format!("<w:r><w:t>uno</w:t></w:r><w:r><w:tab/></w:r>{field}").repeat(150));
    let most = |what: &str, f: &dyn Fn(&mut Editor, Selection) -> Selection| {
        let mut e = of(&body);
        let s = whole(&e);
        let n = walks(|| {
            f(&mut e, s);
        });
        assert!(n < 60 * 150 * 7, "{what}: {n}");
    };
    most("bold", &|e, s| e.format_value(s, &[CharFormat::Bold(true)]).unwrap());
    most("delete", &|e, s| e.delete(s).unwrap());
    most("tracked delete", &|e, s| {
        e.doc.track_changes = true;
        e.delete(s).unwrap()
    });
    most("replace", &|e, s| {
        let (n, s) = e.replace("un", "dos", None, s).unwrap();
        assert_eq!(n, 150);
        s
    });
    most("bold of what is found", &|e, s| {
        let v: Vec<Selection> = e.logical(s.0.p).match_indices("un").map(|x| (TextPos { i: x.0 as u32, ..s.0 }, TextPos { i: x.0 as u32 + 2, ..s.0 })).collect();
        e.lend_ranges(v[0], &v[1..]);
        e.format_value(v[0], &[CharFormat::Bold(true)]).unwrap()
    });
    most("case", &|e, s| e.letter_case(s, Some(LetterCase::Upper)).unwrap());
}
#[test]
fn the_changes_of_a_paragraph_are_listed_going_over_it_once() {
    let one = "<w:ins w:id=\"1\" w:author=\"Z\"><w:r><w:t>a</w:t></w:r></w:ins><w:r><w:t>b</w:t></w:r>";
    let e = of(&format!("<w:p>{}</w:p>", one.repeat(400)));
    let n = walks(|| {
        assert_eq!(e.list_changes().len(), 400);
        assert!(e.next_change(e.start(), 1).is_some());
    });
    assert!(n < 10 * 800, "{n}");
}
#[test]
fn the_paragraphs_of_a_table_are_found_in_turn() {
    let row = "<w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p><w:p/></w:tc><w:tc><w:tbl><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl><w:p/></w:tc></w:tr>";
    let e = of(&format!("<w:p/><w:tbl>{}</w:tbl><w:p/>", row.repeat(500)));
    let n = near::LOOKED.get();
    for p in &e.ids {
        assert_eq!(e.paragraph(*p).map(|x| x.id), Some(*p));
    }
    let n = near::LOOKED.get() - n;
    assert!(n < e.ids.len() * 12, "{n} for {}", e.ids.len());
    // And in any order.
    let mut d = Dice(9);
    for _ in 0..200 {
        let p = e.ids[d.n(e.ids.len() as u64) as usize];
        assert_eq!(e.paragraph(p).map(|x| x.id), Some(p));
    }
    assert!(e.paragraph(0).is_none() && e.paragraph(u32::MAX).is_none());
}
#[test]
fn many_notes_are_copied_going_over_the_document_once() {
    let mut e = of(&"<w:p><w:r><w:t>hola</w:t></w:r></w:p>".repeat(40));
    for p in e.ids.clone() {
        let at = TextPos { p, i: 4 };
        let s = e.insert_note((at, at), false).unwrap();
        e.write(s, &format!("nota {p}"), &[]).unwrap();
    }
    let ids: Vec<u32> = e.ids.iter().copied().filter(|p| e.in_body(*p)).collect();
    let (a, b) = (TextPos { p: ids[0], i: 0 }, TextPos { p: ids[39], i: e.len(ids[39]) });
    let clip = e.copy((a, b)).unwrap();
    let n = walks(|| {
        e.paste((b, b), &clip).unwrap();
    });
    assert!(n < 40, "{n}");
    // Each copy says what its own did, in the same order.
    let notes = |e: &Editor| -> Vec<String> { e.doc.notes.iter().map(|n| { let mut s = String::new(); paragraphs(&n.blocks, &mut |p| s += &p.logical()); s.split_once("nota").map(|x| x.1.to_string()).unwrap_or_default() }).collect() };
    let v = notes(&e);
    assert_eq!(v.len(), 80, "{v:?}");
    assert_eq!(v[..40], v[40..]);
}
#[test]
fn the_bookmarks_of_a_long_text_are_found_in_one_go() {
    let time = |n: usize| {
        let mark = |i: usize| format!("<w:p><w:bookmarkStart w:id=\"{i}\" w:name=\"m{i}\"/><w:r><w:t>a</w:t></w:r><w:bookmarkEnd w:id=\"{i}\"/></w:p>");
        let e = of(&(0..n).map(mark).collect::<String>());
        (0..3).map(|_| {
            let t = testdir::CpuTimer::start();
            assert_eq!(e.bookmarks().len(), n);
            assert_eq!(e.go_to_bookmark(&format!("m{}", n - 1)).map(|x| x.p), e.ids.last().copied());
            t.elapsed().as_secs_f64()
        }).fold(f64::MAX, f64::min)
    };
    let (a, b) = (time(1500), time(12000));
    assert!(b < a * 28., "eight times as many: {a} and {b}");
}
/// With the changes tracked, what replaces a word in several runs goes where the word was.
#[test]
fn a_word_in_several_runs_is_replaced_in_its_place() {
    let run = |s: &str| format!("<w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r>");
    let accepted = |body: &str, de: &str, a: &str| {
        let mut e = of(body);
        e.doc.track_changes = true;
        let s = whole(&e);
        e.replace(de, a, None, s).unwrap();
        let s = whole(&e);
        e.resolve_all_changes(s, true).unwrap();
        e.logical(e.ids[0])
    };
    let body = format!("<w:p>{}</w:p>", (run("una ca") + &run("s") + &run("a aquí, ")).repeat(3) + &run("fin"));
    assert_eq!(accepted(&body, "casa", "mesa"), "una mesa aquí, una mesa aquí, una mesa aquí, fin");
    // One beside the other.
    let body = format!("<w:p>{}</w:p>", (run("a") + &run("b")).repeat(3) + &run(" fin"));
    assert_eq!(accepted(&body, "ab", "x"), "xxx fin");
    // At random, the same text as without tracking them.
    let mut d = Dice(3);
    for k in 0..400 {
        let text: String = (0..12).map(|_| run(["a", "b", "ab", " a", "ba ", "aa"][d.n(6) as usize])).collect();
        let (de, a) = [("aa", "z"), ("ab", "xy"), ("a b", " "), ("baa", "a")][k % 4];
        let body = format!("<w:p>{text}</w:p>");
        let mut e = of(&body);
        let s = whole(&e);
        e.replace(de, a, None, s).unwrap();
        assert_eq!(accepted(&body, de, a), e.logical(e.ids[0]), "{de:?} {a:?} {body}");
    }
}
/// The same when typing over what is chosen, letter by letter.
#[test]
fn what_is_typed_over_several_runs_goes_in_their_place() {
    let run = |s: &str| format!("<w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r>");
    let mut d = Dice(5);
    for _ in 0..400 {
        let v: Vec<&str> = (0..8).map(|_| ["a", "b", "ab", " a", "ba ", "aa"][d.n(6) as usize]).collect();
        let whole_text = v.concat();
        let len = whole_text.len() as u64;
        let a = d.n(len);
        let b = (a + 1 + d.n(len - a)).min(len) as u32;
        let a = a as u32;
        let mut e = of(&format!("<w:p>{}</w:p>", v.iter().map(|s| run(s)).collect::<String>()));
        e.doc.track_changes = true;
        let p = e.ids[0];
        let mut s = (TextPos { p, i: a }, TextPos { p, i: b });
        for c in ["x", "y", "z"] {
            s = e.write(s, c, &[]).unwrap();
        }
        let s = whole(&e);
        e.resolve_all_changes(s, true).unwrap();
        let wanted = format!("{}xyz{}", &whole_text[..a as usize], &whole_text[b as usize..]);
        assert_eq!(e.logical(e.ids[0]), wanted, "{v:?} {a}..{b}");
    }
}
/// Everything is chosen and it is looked for something in it: the texts are read in one go, whatever
/// the order they come in.
#[test]
fn looking_within_a_long_selection_goes_over_it_once() {
    let mut e = of(&"<w:p><w:r><w:t>hola</w:t></w:r></w:p>".repeat(3000));
    let s = whole(&e);
    let n = near::LOOKED.get();
    assert!(e.look_within(&[s]));
    let n = near::LOOKED.get() - n;
    assert!(n < 3000 * 12, "{n}");
    assert_eq!(e.within().map(|w| w.len()), Some(3000));
}
/// Captions, references and a formula scattered over thousands of paragraphs, out of order in
/// their numbers: who has something to work out is seen in one walk.
#[test]
fn a_long_document_is_brought_up_to_date_at_once() {
    let field = |i: &str, t: &str| format!("<w:fldSimple w:instr=\" {i} \"><w:r><w:t>{t}</w:t></w:r></w:fldSimple>");
    let mut body = String::new();
    for i in 0..1500 {
        body += &format!("<w:p><w:bookmarkStart w:id=\"{i}\" w:name=\"_Ref{i}\"/><w:r><w:t xml:space=\"preserve\">Figura </w:t></w:r>{}<w:bookmarkEnd w:id=\"{i}\"/><w:r><w:t>: una</w:t></w:r></w:p>", field("SEQ Figura \\* ARABIC", "9"));
        body += &"<w:p><w:r><w:t>hola</w:t></w:r></w:p>".repeat(6);
        body += &format!("<w:p>{}</w:p>", field(&format!("REF _Ref{i} \\h"), "x"));
    }
    body += &format!("<w:tbl><w:tr><w:tc><w:p><w:r><w:t>2</w:t></w:r></w:p></w:tc><w:tc><w:p>{}</w:p></w:tc></w:tr></w:tbl><w:p/>", field("=A1*3", "0"));
    let mut e = of(&body);
    let n = near::LOOKED.get();
    assert!(e.caption_labels().iter().any(|x| x.0 == "Figura"));
    assert!(near::LOOKED.get() - n < 100_000, "{}", near::LOOKED.get() - n);
    let s = (e.start(), e.start());
    let t = testdir::CpuTimer::start();
    e.update_all(s, &|_| None).unwrap();
    assert!(t.elapsed().as_secs_f64() < 5., "{:?}", t.elapsed());
    let xml = String::from_utf8(e.tree.write()).unwrap();
    let n = [">1500<", ">9<", ">x<", ">0<", ">6<"].map(|t| xml.matches(t).count());
    assert_eq!(n, [1, 1, 0, 0, 2]);
}
