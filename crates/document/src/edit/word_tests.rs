//! Whole words: chosen, cut, pasted and deleted, with what floats among their letters; and the header or
//! footer of a section that has none.
use super::header_text::Pages;
use super::objects::{NewShape, ShapeKind};
use super::*;

fn with(t: &str) -> Editor {
    let mut e = Editor::blank();
    let s = e.start();
    e.write((s, s), t, &[]).unwrap();
    e
}
/// What is between bars in `t`, in the first paragraph.
fn chosen(e: &Editor, t: &str) -> Selection {
    let p = e.start().p;
    let (a, b) = (t.find('<').unwrap(), t.find('>').unwrap() - 1);
    (TextPos { p, i: a as u32 }, TextPos { p, i: b as u32 })
}
fn from(t: &str) -> (Editor, Selection) {
    let e = with(&t.replace(['<', '>'], ""));
    let s = chosen(&e, t);
    (e, s)
}
fn first(e: &Editor) -> String {
    e.logical(e.start().p)
}
fn again(e: &mut Editor) -> Editor {
    Editor::new(e.bytes().unwrap()).unwrap()
}

/// The space that is left over goes with the word, by any of the ways and in one step.
#[test]
fn a_word_that_goes_leaves_one_space() {
    for (t, now) in [
        ("Uno <dos> tres", "Uno tres"),
        ("Uno <dos >tres", "Uno tres"),
        ("Uno dos <tres>", "Uno dos"),
        ("Uno dos <tres>.", "Uno dos."),
        ("<Uno> dos", "dos"),
        ("Uno (<dos> tres)", "Uno (tres)"),
        ("<Uno>", ""),
        ("Uno <dos.> Tres", "Uno Tres"),
        ("Uno <dos.>", "Uno"),
    ] {
        for way in 0..3 {
            let (mut e, s) = from(t);
            let was = first(&e);
            assert!(e.words_of(s).is_some(), "{t}");
            let r = match way {
                0 => e.cut_words(s),
                1 => e.delete_words(s, true),
                _ => e.delete_words(s, false),
            };
            r.unwrap();
            assert_eq!(first(&e), now, "{t} {way}");
            assert_eq!(first(&again(&mut e)), now);
            e.undo(false).unwrap();
            assert_eq!(first(&e), was, "in one step: {t} {way}");
        }
    }
    // What is not whole words is not put right.
    for t in ["Uno d<os> tres", "Uno< >dos", "Uno<, >dos", "Uno <3.>5", "Uno <dos.>..", "Uno <...> dos"] {
        let (e, s) = from(t);
        assert_eq!(e.words_of(s), None, "{t}");
    }
}

#[test]
fn words_are_pasted_apart_from_those_beside() {
    for (t, now) in [("Uno<>", "Uno pan"), ("<>Uno", "pan Uno"), ("Uno <>dos", "Uno pan dos"), ("Uno<> dos", "Uno pan dos"), ("Uno<>, dos", "Uno pan, dos"), ("Un<>o", "Unpano"), ("Uno <dos> tres", "Uno pan tres")] {
        let (mut e, s) = from(t);
        let was = first(&e);
        e.put_words(s, |e| e.paste_text(s, "pan")).unwrap();
        assert_eq!(first(&e), now, "{t}");
        e.undo(false).unwrap();
        assert_eq!(first(&e), was, "in one step: {t}");
    }
}

/// With the changes tracked, the space goes in the same change as the word.
#[test]
fn a_word_cut_with_the_changes_tracked() {
    let (mut e, s) = from("Uno <dos> tres");
    e.doc.track_changes = true;
    e.cut_words(s).unwrap();
    let mut e = again(&mut e);
    let at = e.start();
    e.resolve_all_changes((at, at), true).unwrap();
    assert_eq!(first(&e), "Uno tres");
}

/// Writing over a word, or deleting it, leaves the text box that is anchored among its letters.
#[test]
fn a_box_anchored_in_a_word_stays() {
    let boxed = || {
        let mut e = with("Uno mundo dos");
        let at = TextPos { p: e.start().p, i: 6 };
        let f = NewShape { kind: ShapeKind::TextBox, fill: None, shape_outline: Some((0.75, 0)), text: "nota".into(), width: 100., height: 50., x: Some(50.), y: 0. };
        e.insert_shape((at, at), &f).unwrap();
        assert_eq!(first(&e), "Uno mu\u{1}ndo dos");
        e
    };
    let word = |e: &Editor| (TextPos { p: e.start().p, i: 4 }, TextPos { p: e.start().p, i: 10 });
    let left = |t: String| (t.matches('\u{1}').count(), t.replace('\u{1}', ""));
    let mut e = boxed();
    let was = first(&e);
    let s = word(&e);
    e.write(s, "pan", &[]).unwrap();
    assert_eq!(left(first(&e)), (1, "Uno pan dos".into()));
    assert_eq!(left(first(&again(&mut e))), (1, "Uno pan dos".into()));
    e.undo(false).unwrap();
    assert_eq!(first(&e), was);
    e.delete(s).unwrap();
    assert_eq!(left(first(&e)), (1, "Uno  dos".into()));
    e.undo(false).unwrap();
    assert_eq!(first(&e), was);
}

/// What is written where some words were has the space that went with them, and undoing goes back by the
/// same steps.
#[test]
fn what_is_written_where_a_word_was_has_its_space() {
    for (t, by, now) in [
        ("Uno <dos> tres", "X", "Uno X tres"),
        ("Uno dos <tres>", "X", "Uno dos X"),
        ("Uno <dos>, tres", "X", "Uno X, tres"),
        ("<Uno> dos", "X", "X dos"),
        ("Uno (<dos> tres)", "X", "Uno (X tres)"),
        ("Uno <dos >tres", "", "Uno tres"),
        ("Uno <dos> tres", "(", "Uno ( tres"),
        // A sign goes next to what is before it, and a space is the one there was.
        ("Uno dos <tres>", ".", "Uno dos."),
        ("Uno dos <tres>", " ", "Uno dos "),
        ("Uno dos <tres>", " X", "Uno dos X"),
    ] {
        for (way, tracks) in [(0, false), (1, false), (2, false), (0, true), (1, true), (2, true)] {
            let (mut e, s) = from(t);
            e.doc.track_changes = tracks;
            let was = first(&e);
            let del = |e: &mut Editor| match way {
                0 => e.cut_words(s),
                1 => e.delete_words(s, true),
                _ => e.delete_words(s, false),
            }
            .unwrap();
            let read = |e: &mut Editor| {
                let mut e = again(e);
                let at = e.start();
                if tracks {
                    e.resolve_all_changes((at, at), true).unwrap();
                }
                first(&e)
            };
            let mut at = del(&mut e);
            let gone = first(&e);
            for c in by.chars() {
                at = e.write(at, c.encode_utf8(&mut [0; 4]), &[]).unwrap();
            }
            let place = at.1;
            assert_eq!(read(&mut e), now, "{t} {by} {way} {tracks}");
            // The letters that follow go with the first one.
            if by == "X" {
                at = e.write(at, "Y", &[]).unwrap();
                assert_eq!(read(&mut e), now.replace('X', "XY"));
                assert_eq!(at.1.i, place.i + 1);
                let back = e.undo(false).unwrap();
                assert_eq!(first(&e), gone, "{t} {way} {tracks}");
                // And once more.
                e.write(back, "Z", &[]).unwrap();
                assert_eq!(read(&mut e), now.replace('X', "Z"));
                e.undo(false).unwrap();
            }
            while first(&e) != gone {
                e.undo(false).unwrap();
            }
            e.undo(false).unwrap();
            assert_eq!(first(&e), was, "{t} {by} {way} {tracks}");
        }
    }
    // With the space chosen, as Ctrl+Shift+Right does.
    for (by, now) in [("X", "Uno X tres"), ("X ", "Uno X tres"), (".", "Uno . tres")] {
        let (mut e, s) = from("Uno <dos >tres");
        let mut at = e.delete_words(s, false).unwrap();
        assert_eq!(first(&e), "Uno tres");
        for c in by.chars() {
            at = e.write(at, c.encode_utf8(&mut [0; 4]), &[]).unwrap();
        }
        assert_eq!(first(&e), now);
    }
    // Not once the cursor has been elsewhere.
    let (mut e, s) = from("Uno dos <tres>");
    let at = e.delete_words(s, true).unwrap();
    e.cursor_left();
    e.write(at, "X", &[]).unwrap();
    assert_eq!(first(&e), "Uno dosX");
    // Spaces first, and then the word.
    let (mut e, s) = from("Uno <dos> tres");
    let at = e.delete_words(s, true).unwrap();
    let at = e.write(at, " ", &[]).unwrap();
    e.write(at, "X", &[]).unwrap();
    assert_eq!(first(&e), "Uno  X tres");
}
/// The space has the letters it had: neither those of the word before it nor those of the one after.
#[test]
fn the_space_that_comes_back_has_its_look() {
    for t in ["<Uno> dos tres", "Uno dos <tres>"] {
        let (mut e, s) = from("Uno <dos> tres");
        e.format_value(s, &[CharFormat::Bold(true)]).unwrap();
        let s = chosen(&e, t);
        let at = e.delete_words(s, true).unwrap();
        e.write(at, "pan", &[]).unwrap();
        let bold: Vec<String> = e.paragraph(e.start().p).unwrap().chunks.iter().filter(|c| c.prop.bold).map(|c| if let RunContent::Text(t) = &c.content { t.clone() } else { String::new() }).collect();
        assert_eq!(bold, ["dos"], "{t}");
    }
}
#[test]
fn what_is_pasted_where_a_word_was_has_its_space() {
    for (t, by, now) in [
        ("Uno <dos> tres", "pan", "Uno pan tres"),
        ("Uno dos <tres>", "pan", "Uno dos pan"),
        ("Uno dos <tres>", " pan", "Uno dos pan"),
        ("Uno <dos> tres", "pan ", "Uno pan tres"),
        ("Uno <dos> tres", "(pan)", "Uno (pan) tres"),
        ("Uno dos <tres>", "; pan", "Uno dos; pan"),
    ] {
        for words in [false, by.starts_with(' ') || by.starts_with('p')] {
            let (mut e, s) = from(t);
            let clip = with(by);
            let p = clip.start().p;
            let clip = clip.copy((TextPos { p, i: 0 }, TextPos { p, i: by.len() as u32 })).unwrap();
            for text in [false, true] {
                let at = e.cut_words(s).unwrap();
                let gone = first(&e);
                let paste = |e: &mut Editor| if text { e.paste_text(at, by) } else { e.paste(at, &clip) };
                let end = if words { e.put_words(at, paste) } else { e.paste_in_gap(at, paste) }.unwrap();
                assert_eq!(first(&e), now, "{t} {by} {words} {text}");
                assert!(first(&e)[..end.1.i as usize].trim_end().ends_with(by.trim()));
                e.undo(false).unwrap();
                assert_eq!(first(&e), gone);
                e.undo(false).unwrap();
            }
        }
    }
    // Two paragraphs.
    let (mut e, s) = from("Uno <dos> tres");
    let at = e.cut_words(s).unwrap();
    e.paste_in_gap(at, |e| e.paste_text(at, "a\nb")).unwrap();
    let v: Vec<String> = e.ids.iter().map(|p| e.logical(*p)).collect();
    assert_eq!(v, ["Uno a", "b tres"]);
}
/// A word is found and replaced everywhere, also where a box is anchored among its letters.
#[test]
fn a_word_with_a_box_in_it_is_replaced() {
    for (tracks, only) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut e = with("mundo y mundo, mundos mundo");
        let at = TextPos { p: e.start().p, i: 11 };
        let f = NewShape { kind: ShapeKind::TextBox, fill: None, shape_outline: Some((0.75, 0)), text: "nota".into(), width: 100., height: 50., x: Some(50.), y: 0. };
        e.insert_shape((at, at), &f).unwrap();
        assert_eq!(first(&e), "mundo y mun\u{1}do, mundos mundo");
        e.doc.track_changes = tracks;
        e.search = search::Options { word: true, ..Default::default() };
        let start = TextPos { i: 8, ..at };
        let end = TextPos { i: 28, ..at };
        let (n, s) = e.replace("mundo", "mundo bello", only.then_some(start), (end, end)).unwrap();
        let mut a = again(&mut e);
        let s0 = a.start();
        a.resolve_all_changes((s0, s0), true).unwrap();
        let t = first(&a);
        let now = if only { "mundo y mundo bello, mundos mundo" } else { "mundo bello y mundo bello, mundos mundo bello" };
        assert_eq!((t.matches('\u{1}').count(), t.replace('\u{1}', "").as_str(), n), (1, now, if only { 1 } else { 3 }), "{tracks}");
        if !only {
            assert_eq!(s.1.i, e.len(s.1.p), "the cursor stays at the end");
        }
        e.undo(false).unwrap();
        assert_eq!(first(&e), "mundo y mun\u{1}do, mundos mundo", "in one step");
    }
}
/// Cut and pasted, a word does not take a copy of the box that stays where it was.
#[test]
fn a_box_is_not_copied_with_the_word_it_is_in() {
    for tracks in [false, true] {
        let mut e = with("Uno mundo dos");
        let at = TextPos { p: e.start().p, i: 6 };
        let f = NewShape { kind: ShapeKind::TextBox, fill: None, shape_outline: Some((0.75, 0)), text: "nota".into(), width: 100., height: 50., x: Some(50.), y: 0. };
        e.insert_shape((at, at), &f).unwrap();
        let boxes = |e: &mut Editor| {
            let mut e = again(e);
            let at = e.start();
            if tracks {
                e.resolve_all_changes((at, at), true).unwrap();
            }
            let t = first(&e);
            (t.matches('\u{1}').count(), t.replace('\u{1}', ""))
        };
        e.doc.track_changes = tracks;
        let was = first(&e);
        let s = (TextPos { p: e.start().p, i: 4 }, TextPos { p: e.start().p, i: 10 });
        let clip = e.copy_to_cut(s).unwrap();
        assert!(!format!("{:?}", e.excerpt_to_cut(s).html()).contains("nota"));
        let at = e.cut_words(s).unwrap();
        assert_eq!(boxes(&mut e), (1, "Uno dos".into()), "{tracks}");
        e.paste_words(at, &clip).unwrap();
        assert_eq!(boxes(&mut e), (1, "Uno mundo dos".into()), "{tracks}");
        e.undo(false).unwrap();
        let end = TextPos { i: e.len(at.0.p), ..at.0 };
        e.paste_words((end, end), &clip).unwrap();
        assert_eq!(boxes(&mut e), (1, "Uno dos mundo".into()), "{tracks}");
        e.undo(false).unwrap();
        e.undo(false).unwrap();
        assert_eq!(first(&e), was, "in one step: {tracks}");
        // At the end, and dragged.
        e.move_words(s, TextPos { i: e.len(at.0.p), ..at.0 }, false).unwrap();
        assert_eq!(boxes(&mut e).0, 1, "{tracks}");
    }
}
/// Going back over the space after a note, the note is left.
#[test]
fn deleting_back_a_word_leaves_the_note_before_it() {
    let mut e = with("uno dos fin");
    let at = TextPos { p: e.start().p, i: 7 };
    e.insert_note((at, at), false).unwrap();
    let p = e.start().p;
    let mut at = TextPos { p, i: e.len(p) };
    for now in ["uno dos\u{1} ", "uno dos\u{1}", "uno dos", "uno "] {
        at = e.delete_forward(at, -1, true).unwrap().1;
        assert_eq!(first(&e), now);
    }
}

fn foots(e: &Editor) -> Vec<String> {
    (0..e.doc.sections.len()).map(|k| e.story_start(k, true, Pages::Usual).map_or("-".into(), |p| e.logical(p.p))).collect()
}
/// The first footer of a document is made where the chain of sections begins, so the later ones are linked to it.
#[test]
fn a_footer_is_born_linked_to_the_one_before() {
    let mut e = with("Portada");
    let end = TextPos { p: e.start().p, i: 7 };
    let s = e.section_break((end, end)).unwrap();
    e.write(s, "Cuerpo", &[]).unwrap();
    assert_eq!(foots(&e), ["-", "-"]);
    e.begin_edge(1, true, Pages::Usual).unwrap();
    assert_eq!(foots(&e), ["", ""]);
    let linked = |e: &Editor| e.follows_previous(1, true, Pages::Usual);
    assert_eq!((linked(&e), linked(&again(&mut e))), (Some(true), Some(true)));
    e.undo(false).unwrap();
    assert_eq!(foots(&e), ["-", "-"]);
    // Where LibreOffice said that there was none, it is not at the edge of the paper.
    let at = e.start();
    let far = |e: &mut Editor| {
        let mut v = vec![];
        for k in 0..2 {
            let at = e.at_section(k).unwrap();
            e.in_section((at, at), |_, s| {
                v.push(s.child("pgMar").and_then(|m| m.attr("footer")).map(|x| x.to_string()));
                Ok(())
            })
            .unwrap();
        }
        v
    };
    for k in 0..2 {
        let at = if k == 0 { at } else { e.at_section(1).unwrap() };
        e.in_section((at, at), |e, s| {
            s.child_mut("pgMar").unwrap().set_attr(&format!("{}:footer", e.pre), "0");
            Ok(())
        })
        .unwrap();
    }
    assert_eq!(far(&mut e), [Some("0".to_string()), Some("0".into())]);
    e.begin_edge(1, true, Pages::Usual).unwrap();
    assert!(far(&mut e).iter().all(|d| d.as_deref().is_some_and(|d| d != "0")));
}

/// The gallery of a document just opened shows the same as once it can be changed.
#[test]
fn the_first_styles_are_known_when_it_is_read() {
    let mut e = with("uno");
    let first = |e: &mut Editor| {
        let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
        crate::Document::from_package(&mut q).unwrap().opening.styles
    };
    let same = |e: &mut Editor| {
        let known = first(e);
        let names = e.style_names();
        assert_eq!(known.len(), 8);
        let letters = e.style_letters(&names.iter().take(8).map(|s| s.id.clone()).collect::<Vec<_>>());
        for ((name, c), (s, l)) in known.iter().zip(names.iter().zip(letters)) {
            let l = l.unwrap();
            assert_eq!((*name, &c.font, c.size, c.bold, c.italic, c.color), (s.name.as_str(), &l.font, l.size, l.bold, l.italic, l.color));
        }
        known
    };
    let was = same(&mut e);
    assert!(was.iter().any(|(n, c)| n.starts_with("Título") && c.size > was[0].1.size));
    // And in one with no part for its styles, before and after there is one.
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let rels = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap()).unwrap();
    let own = rels.split_inclusive('>').filter(|r| !r.contains("/styles\"")).collect::<String>();
    assert_ne!(rels, own);
    q.set("word/_rels/document.xml.rels", own.into_bytes());
    let mut e = Editor::from_package(q).unwrap();
    let was = same(&mut e);
    assert!(was.iter().any(|(n, c)| n.starts_with("Título") && c.size > was[0].1.size));
    assert!(e.list_styles().iter().any(|s| s.id == "+heading 1"));
}
/// A merged letter has a section for each person: going through all of them is done once.
#[test]
fn a_footer_of_many_sections() {
    let mut e = with("letter");
    let last = |e: &Editor| {
        let p = *e.ids.last().unwrap();
        TextPos { p, i: e.len(p) }
    };
    let s = last(&e);
    e.in_section((s, s), |e, s| {
        s.child_mut("pgMar").unwrap().set_attr(&format!("{}:footer", e.pre), "0");
        Ok(())
    })
    .unwrap();
    for _ in 0..400 {
        let s = last(&e);
        e.section_break((s, s)).unwrap();
    }
    e.begin_edge(3, true, Pages::Usual).unwrap();
    let mut x = String::new();
    e.tree.root.write(&mut x);
    assert!(x.matches("w:footer=").count() >= 400 && !x.contains("w:footer=\"0\""));
    assert!(foots(&e).iter().all(|f| f.is_empty()));
    e.undo(false).unwrap();
    assert!(foots(&e).iter().all(|f| f == "-"));
}
/// The space that has come back is not left beside another one, typed or not, nor when what was typed is deleted.
#[test]
fn the_space_that_comes_back_is_only_one() {
    for (t, typed, now) in [
        ("Uno <dos> tres", "X ", "Uno X tres"),
        ("Uno <dos> tres", "nuevo ", "Uno nuevo tres"),
        ("Uno <dos> tres", "a b c ", "Uno a b c tres"),
        ("Uno <dos> tres", "X  ", "Uno X  tres"),
        ("Uno <dos> tres", "X <", "Uno X tres"),
        ("Uno <dos> tres", "nuevo<<<<<", "Uno tres"),
        ("Uno <dos> tres", "nuevo<<<<<pan", "Uno pan tres"),
        ("Uno <dos> tres", "nuevo<<<<<pan ", "Uno pan tres"),
        ("Uno <dos> tres", "nuevo<<", "Uno nue tres"),
        ("Uno <dos> tres", "nue<<vo ", "Uno nvo tres"),
        ("Uno <dos> tres", "nuevo-", "Uno tres"),
        ("Uno <dos> tres", "nuevo-pan", "Uno pan tres"),
        ("Uno <dos> tres", "a b", "Uno a b tres"),
        ("Uno <dos> tres", "a b<", "Uno a tres"),
        ("Uno <dos> tres", "a b<<", "Uno a tres"),
        ("Uno <dos> tres", "a b<<c d", "Uno ac d tres"),
        ("Uno <dos> tres", " <pan", "Uno pan tres"),
        ("Uno <dos> tres", "a b-", "Uno a tres"),
        ("Uno <dos> tres", "a b-c", "Uno a c tres"),
        ("Uno <dos> tres", "a b--", "Uno tres"),
        ("<Uno> dos", "pan ", "pan dos"),
        ("<Uno> dos", "pan<<<", "dos"),
        ("Uno dos <tres>", "X ", "Uno dos X "),
        ("Uno dos <tres>", "pan<<<", "Uno dos"),
        ("Uno dos <tres>", "pan<<<.", "Uno dos."),
        ("Uno dos <tres>", "pan-sal", "Uno dos sal"),
        ("Uno <dos>, tres", "pan<<<", "Uno, tres"),
        ("Uno <dos> tres", "X/", "Uno X/ tres"),
    ] {
        for tracks in [false, true] {
            let (mut e, s) = from(t);
            e.doc.track_changes = tracks;
            let was = first(&e);
            let mut at = e.delete_words(s, true).unwrap();
            let gone = first(&e);
            let mut steps = vec![];
            for c in typed.chars() {
                at = match c {
                    '<' => e.delete_forward(at.1, -1, false).unwrap(),
                    '-' => e.delete_forward(at.1, -1, true).unwrap(),
                    '/' => e.split(at).unwrap(),
                    c => e.write(at, c.encode_utf8(&mut [0; 4]), &[]).unwrap(),
                };
                steps.push(first(&e));
            }
            let text = steps.last().unwrap().clone();
            let mut r = again(&mut e);
            let s = r.start();
            if tracks {
                r.resolve_all_changes((s, s), true).unwrap();
            }
            let mut all = first(&r);
            if typed.contains('/') {
                all = format!("{all}/{}", r.text_before(TextPos { p: r.neighbor(s.p, 1).unwrap(), i: 5 }));
            }
            assert_eq!(all, now, "{t} {typed} {tracks}");
            // Going back through it, and forward again.
            let mut n = 0;
            while first(&e) != gone {
                e.undo(false).unwrap();
                n += 1;
                assert!(steps.contains(&first(&e)) || first(&e) == gone, "{t} {typed}: {}", first(&e));
            }
            while n > 0 {
                e.undo(true).unwrap();
                n -= 1;
            }
            assert_eq!(first(&e), text, "{t} {typed} {tracks}");
            while first(&e) != was {
                e.undo(false).unwrap();
            }
        }
    }
    // The cursor has been elsewhere: what was typed there is as any other.
    let (mut e, s) = from("Uno <dos> tres");
    let at = e.delete_words(s, true).unwrap();
    let at = e.write(at, "X", &[]).unwrap();
    e.cursor_left();
    e.write(at, " ", &[]).unwrap();
    assert_eq!(first(&e), "Uno X  tres");
}
/// With nothing chosen, a comment goes on the word before it if there is none at the cursor.
#[test]
fn a_comment_goes_on_the_word_before() {
    for (t, on) in [
        ("Hola mundo.|", Some("mundo")),
        ("Hola mundo. |", Some("mundo")),
        ("Hola mundo |", Some("mundo")),
        ("Hola mundo  |  y más", Some("mundo")),
        ("Hola mun|do.", Some("mundo")),
        ("Hola |mundo", Some("mundo")),
        ("(Hola) — |", Some("Hola")),
        ("Hola «|", Some("Hola")),
        ("| Hola", None),
        ("... |", None),
        ("|", None),
    ] {
        let i = t.find('|').unwrap();
        let (mut e, _) = from(&format!("{}<>", t.replace('|', "")));
        let at = TextPos { i: i as u32, ..e.start() };
        let was = first(&e);
        let r = e.set_comment((at, at), "nota");
        match on {
            Some(w) => {
                // The cursor stays, and the word with it.
                assert_eq!(r.unwrap(), (at, at));
                let (_, _, x) = e.place(at.p).unwrap();
                let (mut on, mut said) = (false, String::new());
                x.walk(&mut |h| match h.local() {
                    "commentRangeStart" => on = true,
                    "commentRangeEnd" => on = false,
                    "t" if on => said += &h.text(),
                    _ => {}
                });
                assert_eq!(said, w, "{t}");
                e.write((at, at), "z", &[]).unwrap();
                assert_eq!(first(&e).replacen('z', "", 1), was, "{t}");
            }
            None => assert!(r.is_err() || !first(&e).contains(char::is_alphanumeric) || i == 0, "{t}"),
        }
    }
}
/// What is not typed where a word was is apart from what follows too.
#[test]
fn what_is_inserted_where_a_word_was_has_its_space() {
    type Insert = fn(&mut Editor, Selection) -> R<Selection>;
    let all: [(&str, Insert); 4] = [
        ("note", |e, s| e.insert_note(s, false)),
        ("endnote", |e, s| e.insert_note(s, true)),
        ("field", |e, s| e.insert_field(s, NewField::Date, 1, 1)),
        ("equation", |e, s| e.insert_equation(s, &vec![crate::equations::Elem::Text("a+b".into(), Default::default())])),
    ];
    for (name, f) in all {
        for (t, tail) in [("Uno <dos> tres", " tres"), ("Uno <dos>, tres", ", tres"), ("Uno dos <tres>", "")] {
            for tracks in [false, true] {
                let (mut e, s) = from(t);
                e.doc.track_changes = tracks;
                let at = e.delete_words(s, true).unwrap();
                let gone = first(&e);
                let r = e.paste_in_gap(at, |e| f(e, at)).unwrap();
                assert!(e.exists(r.1), "{name}");
                let x = first(&e);
                let k = at.1.i as usize;
                let rest = x[k..].trim_start().trim_start_matches(|c| c != ' ' && c != ',');
                if !tracks {
                    assert_eq!(rest, tail, "{name} {t}: {x:?}");
                }
                assert!(x.ends_with(tail) && !x.contains("  "), "{name} {t}: {x:?}");
                assert_eq!(first(&again(&mut e)), x);
                e.undo(false).unwrap();
                assert_eq!(first(&e), gone);
            }
        }
    }
}
/// A word that is chosen with the space after it is written over, and the space stays.
#[test]
fn what_is_written_over_a_word_and_its_space_leaves_the_space() {
    for (t, by, now) in [("Uno <dos >tres", "X", "Uno X tres"), ("Uno <dos >tres", "X ", "Uno X tres"), ("Uno <dos >tres", ",", "Uno ,tres"), ("Un<o >dos", "X", "UnXdos"), ("Uno <dos>tres", "X", "Uno Xtres"), ("Uno <dos> tres", "X", "Uno X tres")] {
        let (mut e, s) = from(t);
        e.write(e.words_under(s, by), by, &[]).unwrap();
        assert_eq!(first(&e), now);
    }
}
/// The look of the paragraph changes between deleting a word and typing another one.
#[test]
fn a_paragraph_changes_where_a_word_was() {
    let (mut e, s) = from("Uno <dos> tres");
    let at = e.delete_words(s, true).unwrap();
    let at = e.paragraphs_with(at, &ParaFormat::Align(crate::Align::Center)).unwrap();
    let at = e.paragraphs_with(at, &ParaFormat::Style("Heading1".into())).unwrap();
    let at = e.write(at, "pan", &[]).unwrap();
    let at = e.paragraphs_with(at, &ParaFormat::Align(crate::Align::Right)).unwrap();
    e.write(at, " ", &[]).unwrap();
    assert_eq!(first(&e), "Uno pan tres");
    for _ in 0..5 {
        e.undo(false).unwrap();
    }
    assert_eq!(first(&e), "Uno tres");
}
/// What goes on being typed after that, letter by letter: a space takes the place of the one that stayed, a line
/// break does not, and what is taken back or undone leaves one.
#[test]
fn writing_goes_on_after_a_word_and_its_space() {
    let keys = |e: &mut Editor, mut at: Selection, keys: &str| {
        for c in keys.chars() {
            at = match c {
                '<' => e.delete_forward(at.1, -1, false).unwrap(),
                '^' => e.undo(false).unwrap(),
                c => e.write_on_words(at, &c.to_string(), &[]).unwrap(),
            };
        }
        first(e)
    };
    for (typed, now) in [("nuevo ", "Uno nuevo tres"), ("nuevo y ", "Uno nuevo y tres"), ("ab<<", "Uno tres"), ("ab<<c", "Uno c tres"), ("a\nb", "Uno a\nb tres"), ("a <", "Uno a tres"), ("a, b", "Uno a, b tres")] {
        for whole in [true, false] {
            let (mut e, s) = from(if whole { "Uno <dos >tres" } else { "Uno <dos> tres" });
            let at = if whole { s } else { e.delete_words(s, true).unwrap() };
            assert_eq!(keys(&mut e, at, typed), now, "{typed:?} {whole}");
        }
    }
}
/// What goes on being typed after adding a comment is not in it.
#[test]
fn what_is_typed_after_a_comment_is_out_of_it() {
    let (mut e, _) = from("<uno dos>");
    let end = TextPos { i: 7, ..e.start() };
    let mut at = e.set_comment((end, end), "nota").unwrap();
    for c in [".", " ", "Y"] {
        at = e.write(at, c, &[]).unwrap();
    }
    assert_eq!(first(&e), "uno dos. Y");
    let (mut on, mut said) = (false, String::new());
    e.place(at.1.p).unwrap().2.walk(&mut |h| match h.local() {
        "commentRangeStart" => on = true,
        "commentRangeEnd" => on = false,
        "t" if on => said += &h.text(),
        _ => {}
    });
    assert_eq!(said, "dos");
}
/// Nor with the changes tracked, wherever the word came from, one letter after another.
#[test]
fn what_is_typed_after_a_comment_is_out_of_it_when_tracked() {
    let commented = |e: &Editor| {
        let (mut on, mut said) = (false, String::new());
        e.tree.root.walk(&mut |h| match h.local() {
            "commentRangeStart" => on = true,
            "commentRangeEnd" => on = false,
            "t" if on => said += &h.text(),
            _ => {}
        });
        said
    };
    for (own, link) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut e = with(if own { "" } else { "uno dos" });
        e.doc.track_changes = true;
        if own {
            let s = e.start();
            e.write((s, s), "uno dos", &[]).unwrap();
        }
        let (a, end) = (TextPos { i: 4, ..e.start() }, TextPos { i: 7, ..e.start() });
        if link {
            e.doc.track_changes = false;
            e.set_link((a, end), "http://a.es", "dos").unwrap();
            e.doc.track_changes = true;
        }
        let mut at = e.set_comment((a, end), "nota").unwrap();
        at.0 = at.1;
        for c in [".", " ", "Y", " ", "z"] {
            at = e.write(at, c, &[]).unwrap();
        }
        assert_eq!((first(&e).as_str(), commented(&e).as_str()), ("uno dos. Y z", "dos"), "{own} {link}");
        let e = again(&mut e);
        assert_eq!((first(&e).as_str(), commented(&e).as_str()), ("uno dos. Y z", "dos"), "{own} {link}");
        // In the middle of the word it is still in it.
        let mut e = e;
        let at = TextPos { i: 5, ..e.start() };
        e.write((at, at), "x", &[]).unwrap();
        assert_eq!(commented(&e), "dxos");
    }
}
/// A word that is dragged with the changes tracked leaves one space, once they are accepted or rejected.
#[test]
fn a_dragged_word_leaves_one_space_when_tracked() {
    for own in [false, true] {
        for (t, to, now) in [
            ("uno <dos> tres cuatro", 13, "uno tres dos cuatro"),
            ("uno <dos> tres cuatro", 19, "uno tres cuatro dos"),
            ("uno dos <tres> cuatro", 0, "tres uno dos cuatro"),
            ("uno dos <tres>", 4, "uno tres dos"),
            ("uno <dos>, tres cuatro", 14, "uno, tres dos cuatro"),
        ] {
            let (mut e, s) = if own {
                let mut e = with("");
                e.doc.track_changes = true;
                let at = e.start();
                e.write((at, at), &t.replace(['<', '>'], ""), &[]).unwrap();
                let s = chosen(&e, t);
                (e, s)
            } else {
                from(t)
            };
            e.doc.track_changes = true;
            let was = first(&e);
            let r = e.move_words(s, TextPos { i: to, ..s.0 }, false).unwrap();
            let there = e.logical(r.0.p).get(r.0.i as usize..r.1.i as usize).unwrap().trim().to_string();
            assert!(t.contains(&format!("<{there}>")), "{there} {t}");
            let mut no = again(&mut e);
            let at = e.start();
            e.resolve_all_changes((at, at), true).unwrap();
            assert_eq!(first(&e), now, "{own} {t}");
            if !own {
                let at = no.start();
                no.resolve_all_changes((at, at), false).unwrap();
                assert_eq!(first(&no), was);
            }
        }
    }
}
/// Going back over a space that was typed is undone alone.
#[test]
fn a_space_taken_back_is_undone_alone() {
    let (mut e, s) = from("Uno <dos >tres");
    let mut at = s;
    for c in ["a", "b", " "] {
        at = e.write_on_words(at, c, &[]).unwrap();
    }
    assert_eq!(first(&e), "Uno ab tres");
    let at = e.delete_forward(at.1, -1, false).unwrap();
    assert_eq!((first(&e).as_str(), at.1.i), ("Uno ab tres", 6));
    assert_eq!(e.undo(false).unwrap().1.i, 7);
    assert_eq!(first(&e), "Uno ab tres");
    e.undo(false).unwrap();
    assert_eq!(first(&e), "Uno dos tres");
}
/// The words written over a link with its space are all in it.
#[test]
fn a_link_and_its_space_written_over() {
    for (back, t) in [(false, "Uno <web> fin"), (true, "Uno <web> fin"), (false, "Uno <web >fin"), (true, "Uno <web >fin")] {
        let (mut e, s) = from(t);
        let s = e.set_link(s, "http://a.es", if t.contains("b >") { "web " } else { "web" }).unwrap();
        let p = s.1.p;
        let mut at = (TextPos { p, i: 4 }, TextPos { p, i: 8 });
        for c in "tienda ".chars() {
            at = e.write_on_words(at, &c.to_string(), &[]).unwrap();
        }
        if back {
            at = e.delete_forward(at.1, -1, false).unwrap();
        }
        for c in if back { " mas".chars() } else { "mas".chars() } {
            at = e.write_on_words(at, &c.to_string(), &[]).unwrap();
        }
        let mut linked = String::new();
        e.place(p).unwrap().2.walk(&mut |h| if h.is("hyperlink") { h.walk(&mut |t| if t.is("t") { linked += &t.text() }) });
        assert_eq!((first(&e).as_str(), linked.trim_end()), ("Uno tienda mas fin", "tienda mas"), "{back} {t}");
    }
}
/// Letters typed over a part of what somebody deleted go together and in their order.
#[test]
fn typing_over_a_struck_part_keeps_the_order() {
    for (from, to) in [(5, 8), (6, 8), (4, 8), (4, 6), (5, 7), (5, 9), (4, 9)] {
        for whole in [false, true] {
            let mut e = with("two gone three");
            e.doc.track_changes = true;
            let at = |e: &Editor, i| TextPos { i, ..e.start() };
            let s = (at(&e, 4), at(&e, 9));
            e.delete(s).unwrap();
            e.author = "Ana".into();
            let mut s = (at(&e, from), at(&e, to));
            for c in ["u", "v", "w"] {
                s = if whole { e.write_on_words(s, c, &[]) } else { e.write(s, c, &[]) }.unwrap();
            }
            let t = first(&e);
            assert!(t.contains("uvw"), "{from}-{to} {whole}: {t}");
            let s = e.delete_forward(s.1, -1, false).unwrap();
            assert!(first(&e).contains("uv") && !first(&e).contains("uvw"), "{from}-{to} {whole}: {} {s:?}", first(&e));
        }
    }
}
