//! Selecting everything is selecting the text the cursor is in.
use super::*;
use document::edit::header_text::HeaderText;

/// Three pages and more, with the header, the footer and a note among them.
fn long(f: &mut Fonts) -> WordView {
    let head = |t: &str| HeaderText { zones: [t.into(), String::new(), String::new()], more: false };
    let mut v = WordView::fresh(vec![]);
    v.area = [0., 0., 600., 400.];
    v.set_editor(Editor::blank(), f);
    v.edit(f, |e, s| e.paste_text(s, &format!("primero{}", "\nen medio".repeat(150)))).unwrap();
    v.to_start();
    v.edit(f, |e, s| e.insert_note(s, false)).unwrap();
    v.edit(f, |e, s| e.write(s, "lanota", &[])).unwrap();
    v.to_start();
    v.edit(f, |e, s| e.set_header_text(s, false, &head("cabecera"))).unwrap();
    v.edit(f, |e, s| e.set_header_text(s, true, &head("elpie"))).unwrap();
    v.to_start();
    assert!(v.pages.len() >= 3);
    v
}
fn ed(v: &WordView) -> &Editor {
    v.editor().unwrap()
}
/// The text of the body, and of the rest.
fn texts(v: &WordView) -> [Vec<(u32, String)>; 2] {
    let mut o = [vec![], vec![]];
    let mut ids: Vec<u32> = v.pages.iter().flat_map(|g| g.texts.iter().map(|t| t.source.p)).filter(|p| *p != 0).collect();
    ids.sort_unstable();
    ids.dedup();
    ids.into_iter().for_each(|p| o[!ed(v).in_body(p) as usize].push((p, ed(v).logical(p))));
    o
}
#[test]
fn everything_of_the_body_is_deleted_and_replaced() {
    let mut f = Fonts::default();
    let mut v = long(&mut f);
    let before = texts(&v);
    assert!(["cabecera", "elpie", "lanota"].iter().all(|x| before[1].iter().any(|t| t.1.contains(x))), "{:?}", before[1]);
    v.all();
    let t = v.copy();
    assert_eq!(t.matches("en medio").count(), 150);
    assert!(t.contains("primero") && t.ends_with("en medio") && !["cabecera", "elpie", "lanota"].iter().any(|x| t.contains(x)), "{t}");
    v.edit(&mut f, |e, s| e.delete(s)).unwrap();
    let now = texts(&v);
    assert!(now[0].len() == 1 && now[0][0].1.is_empty(), "{:?}", now[0]);
    assert!(["cabecera", "elpie"].iter().all(|x| now[1].iter().any(|t| t.1 == *x)));
    v.undo(&mut f, false);
    assert_eq!(texts(&v), before);
    v.all();
    v.write(&mut f, "z").unwrap();
    assert_eq!(texts(&v)[0].iter().map(|t| &t.1).collect::<Vec<_>>(), ["z"]);
    v.undo(&mut f, false);
    // With the changes tracked everything is struck, and nothing else.
    v.editing.as_mut().unwrap().ed.doc.track_changes = true;
    v.all();
    v.edit(&mut f, |e, s| e.delete(s)).unwrap();
    assert!(ed(&v).doc.has_changes);
    v.edit(&mut f, |e, s| e.resolve_all_changes(s, true)).unwrap();
    let now = texts(&v);
    assert!(now[0].iter().all(|t| t.1.is_empty()), "{:?}", now[0]);
    assert!(["cabecera", "elpie"].iter().all(|x| now[1].iter().any(|t| t.1 == *x)));
}
#[test]
fn in_a_note_and_in_a_header_only_them() {
    let mut f = Fonts::default();
    let mut v = long(&mut f);
    let before = texts(&v);
    for (word, header) in [("lanota", false), ("cabecera", true), ("elpie", true)] {
        let (p, _) = before[1].iter().find(|t| t.1.contains(word)).unwrap();
        v.in_story = header;
        let at = TextPos { p: *p, i: 1 };
        v.set_sel((at, at));
        v.all();
        let t = v.copy();
        assert!(t.contains(word) && !["primero", "medio", "cabecera", "elpie", "lanota"].iter().any(|x| *x != word && t.contains(x)), "{t}");
        v.edit(&mut f, |e, s| e.delete(s)).unwrap();
        assert_eq!(texts(&v)[0], before[0], "{word}");
        assert!(!texts(&v)[1].iter().any(|t| t.1.contains(word)));
        v.undo(&mut f, false);
        assert_eq!(texts(&v), before);
    }
}

#[test]
fn in_a_table_the_cell_then_the_table_then_the_text() {
    let mut f = Fonts::default();
    let mut v = WordView::fresh(vec![]);
    v.area = [0., 0., 600., 400.];
    v.set_editor(Editor::blank(), &mut f);
    v.edit(&mut f, |e, s| e.write(s, "fuera", &[])).unwrap();
    v.edit(&mut f, |e, s| e.insert_table(s, 2, 2)).unwrap();
    v.edit(&mut f, |e, s| e.write(s, "uno", &[])).unwrap();
    v.edit(&mut f, |e, s| e.adjacent_cell(s.1, 1)).unwrap();
    v.edit(&mut f, |e, s| e.write(s, "dos", &[])).unwrap();
    let here = v.current_selection().unwrap();
    v.all();
    assert_eq!(v.copy().trim(), "dos");
    v.all();
    let t = v.copy();
    assert!(t.contains("uno") && t.contains("dos") && !t.contains("fuera") && v.in_table(), "{t}");
    v.all();
    assert!(v.copy().contains("fuera") && v.copy().contains("dos"));
    // An empty cell has nothing to choose: the table at once.
    v.set_sel(here);
    v.edit(&mut f, |e, s| e.adjacent_cell(s.1, 1)).unwrap();
    v.all();
    assert!(v.copy().contains("uno") && v.in_table());
}
