use super::super::tracked_wide_tests::{open, bytes_of, p};
use super::*;

fn r(t: &str) -> String {
    format!("<w:r><w:t xml:space=\"preserve\">{t}</w:t></w:r>")
}
fn styled(style: &str, t: &str) -> String {
    format!("<w:p><w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr>{}</w:p>", r(t))
}
fn lines(v: &[&str]) -> String {
    v.iter().map(|t| if t.is_empty() { p("") } else { p(&r(t)) }).collect()
}
fn texts(e: &Editor) -> Vec<String> {
    e.ids.iter().map(|p| e.logical(*p)).collect()
}
fn all(e: &mut Editor, what: &str, by: &str, regex: bool) -> usize {
    e.search = Search { regex, ..Default::default() };
    let s = (e.start(), e.start());
    e.replace(what, by, None, s).unwrap().0
}
fn done(body: &str, what: &str, by: &str, regex: bool) -> (usize, Vec<String>) {
    let mut e = open(&bytes_of(body));
    let before = texts(&e);
    let n = all(&mut e, what, by, regex);
    let r = texts(&e);
    if n > 0 {
        assert!(e.undo(false).is_some() && texts(&e) == before, "one step");
        assert!(e.undo(true).is_some() && texts(&e) == r, "and again");
    }
    eprintln!("{:?}", (n, &r));
    // It is read again to check it.
    e.bytes().unwrap();
    (n, r)
}
fn v(t: &[&str]) -> Vec<String> {
    t.iter().map(|s| s.to_string()).collect()
}

#[test]
fn removes_the_empty_ones() {
    let b = lines(&["", "one", "", "", "two", "  ", "three", ""]);
    assert_eq!(done(&b, "^$", "", true), (4, v(&["one", "two", "  ", "three"])));
    assert_eq!(done(&b, "^\\s*$", "", true), (5, v(&["one", "two", "three"])));
    assert_eq!(done(&b, "^p^p", "^p", false).1, v(&["", "one", "", "two", "  ", "three", ""]));
    assert_eq!(done(&b, "\\n\\n+", "\\n", true).1, v(&["", "one", "two", "  ", "three", ""]));
    assert_eq!(done(&b, "^$", "x", true).1, v(&["x", "one", "x", "x", "two", "  ", "three", "x"]));
    // One has to stay.
    assert_eq!(done(&lines(&["", ""]), "^$", "", true), (1, v(&[""])));
}
#[test]
fn joins_the_lines() {
    let b = lines(&["The text of a", "file, cut in", "lines.", "Another."]);
    assert_eq!(done(&b, "([^.])\\n", "$1 ", true), (2, v(&["The text of a file, cut in lines.", "Another."])));
    for (what, regex) in [("\\n", true), ("$", true), ("^p", false)] {
        assert_eq!(done(&b, what, " ", regex), (3, v(&["The text of a file, cut in lines. Another."])));
    }
    assert_eq!(done(&b, "a^pfile", "a file", false), (1, v(&["The text of a file, cut in", "lines.", "Another."])));
    assert_eq!(done(&b, "a^pfile, cut in^plines", "-", false), (1, v(&["The text of -.", "Another."])));
}
#[test]
fn makes_several_and_other_signs() {
    assert_eq!(done(&lines(&["a; b; c"]), "; ", "^p", false).1, v(&["a", "b", "c"]));
    assert_eq!(done(&lines(&["a; b; c"]), "; (b)", "\\n\\n$1\\n", true).1, v(&["a", "", "b", "; c"]));
    assert_eq!(done(&lines(&["a b"]), " ", "^l", false).1, v(&["a\nb"]));
    let t = p("<w:r><w:t>a</w:t><w:tab/><w:t>b</w:t><w:br/><w:t>c^</w:t></w:r>") + &p(&r("d"));
    assert_eq!(done(&t, "^t", "-", false).1, v(&["a-b\nc^", "d"]));
    assert_eq!(done(&t, "^l", "-", false).1, v(&["a\tb-c^", "d"]));
    assert_eq!(done(&t, "^^", "-", false).1, v(&["a\tb\nc-", "d"]));
    assert_eq!(done(&t, "\\n", "-", true).1, v(&["a\tb-c^-d"]));
    assert_eq!(done(&t, "$", "-", true).1, v(&["a\tb\nc^-d"]));
}
#[test]
fn stays_in_its_text() {
    let cell = |t: &str| format!("<w:tc><w:tcPr/>{t}</w:tc>");
    let table = format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol/><w:gridCol/></w:tblGrid><w:tr>{}{}</w:tr></w:tbl>", cell(&lines(&["a", "b"])), cell(&lines(&[""])));
    let section = "<w:p><w:pPr><w:sectPr/></w:pPr><w:r><w:t>end</w:t></w:r></w:p>";
    let b = [lines(&["x"]), table, lines(&["", "y"]), section.into(), lines(&["z", "w"])].concat();
    assert_eq!(done(&b, "\\n", "+", true).1, v(&["x", "a+b", "", "+y+end", "z+w"]));
    assert_eq!(done(&b, "^$", "", true), (1, v(&["x", "a", "b", "", "y", "end", "z", "w"])));
}
#[test]
fn keeps_the_format() {
    let b = [styled("H1", "Title"), styled("H2", "a"), p(&r("b")), p(""), styled("H2", "c")].concat();
    let styles = |e: &Editor| e.ids.iter().map(|p| e.paragraph(*p).unwrap().prop.style.clone()).collect::<Vec<_>>();
    let mut e = open(&bytes_of(&b));
    let was = styles(&e);
    all(&mut e, "a\\nb", "a b", true);
    assert_eq!(styles(&e), [&was[0], &was[1], &was[3], &was[4]].map(String::clone));
    all(&mut e, "^$", "", true);
    assert_eq!((texts(&e), styles(&e)), (v(&["Title", "a b", "c"]), [&was[0], &was[1], &was[4]].map(String::clone).to_vec()));
    // What is left at the sides of an end keeps its letters.
    let b = p("<w:r><w:rPr><w:b/></w:rPr><w:t>a</w:t></w:r>") + &p("<w:r><w:rPr><w:i/></w:rPr><w:t>b</w:t></w:r>");
    let mut e = open(&bytes_of(&b));
    all(&mut e, "(\\w)\\n(\\w)", "$1 $2", true);
    let k: Vec<_> = e.paragraph(e.ids[0]).unwrap().chunks.iter().map(|c| (c.prop.bold, c.prop.italic)).collect();
    assert_eq!((k.first(), k.last()), (Some(&(true, false)), Some(&(false, true))));
}
#[test]
fn one_by_one_and_where_the_cursor_goes() {
    for tracks in [false, true] {
        let mut e = open(&bytes_of(&lines(&["a", "", "b", "c"])));
        e.doc.track_changes = tracks;
        e.search = Search { regex: true, ..Default::default() };
        let q = TextPos { p: e.ids[1], i: 0 };
        let (n, s) = e.replace("^$", "", Some(q), (q, q)).unwrap();
        assert_eq!((n, e.logical(s.1.p).as_str(), s.1.i), if tracks { (1, "", 0) } else { (1, "b", 0) });
        let b = *e.ids.iter().find(|p| e.logical(**p) == "b").unwrap();
        let q = TextPos { p: b, i: 0 };
        let (n, s) = e.replace("b\\nc", "b, c", Some(q), (q, q)).unwrap();
        assert_eq!(n, 1);
        assert!(e.exists(s.1));
        if !tracks {
            assert_eq!((texts(&e), e.logical(s.1.p).as_str(), s.1.i), (v(&["a", "b, c"]), "b, c", 4));
        }
    }
}
#[test]
fn only_in_what_is_selected() {
    let mut e = open(&bytes_of(&lines(&["a", "b", "", "c d", "e"])));
    let at = |e: &Editor, k: usize, i: u32| TextPos { p: e.ids[k], i };
    let s = (at(&e, 1, 0), at(&e, 3, 1));
    assert!(e.look_within(&[s]));
    let p = Pattern::lines("\\n", Search { regex: true, ..Default::default() }).unwrap();
    assert_eq!(e.find_across(&p).len(), 2);
    assert_eq!(all(&mut e, "\\n", "-", true), 2);
    assert_eq!(texts(&e), ["a", "b--c d", "e"]);
    // It goes on being the same: not the rest of the line it has been joined to.
    assert_eq!(all(&mut e, "[a-e]", "x", true), 2);
    assert_eq!(texts(&e), ["a", "x--x d", "e"]);
    e.undo(false);
    e.undo(false);
    assert_eq!(e.find_across(&p).len(), 2);
}
#[test]
fn a_long_document_at_once() {
    let some: Vec<String> = (0..12_000).map(|k| if k % 3 == 2 { String::new() } else { format!("Line {k} of a long text") }).collect();
    let b = bytes_of(&lines(&some.iter().map(|s| &**s).collect::<Vec<_>>()));
    for (what, by, left) in [("^$", "", 8_000), ("\\n", " ", 1), ("([a-z])\\n([A-Z])", "$1 $2", 8_000), (" long ", "\\n", 20_000)] {
        for tracks in [false, true] {
            let mut e = open(&b);
            e.doc.track_changes = tracks;
            let t = testdir::CpuTimer::start();
            assert!(all(&mut e, what, by, true) > 0);
            let took = t.elapsed();
            eprintln!("{what:?} {tracks} {took:?}");
            assert!(took.as_secs() < 20, "{what:?} {tracks}: {took:?}");
            if !tracks {
                assert_eq!(e.ids.len(), left);
            }
        }
    }
}
