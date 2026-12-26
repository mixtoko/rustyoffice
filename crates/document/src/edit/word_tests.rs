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
    for t in ["Uno d<os> tres", "Uno< >dos", "Uno<, >dos"] {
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
