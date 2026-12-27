use super::*;

/// Three shapes over the text, one behind it and one in the line, as they are drawn.
fn five() -> (Editor, Vec<u32>) {
    let mut e = Editor::blank();
    let s = e.start();
    e.write((s, s), "texto", &[]).unwrap();
    let mut v = vec![];
    for t in ["A", "B", "C", "D", "E"] {
        let s = (e.start(), e.start());
        e.insert_shape(s, &NewShape { kind: ShapeKind::TextBox, fill: Some(0xFFCC00), shape_outline: None, text: t.into(), width: 50., height: 50., x: Some(100.), y: 0. }).unwrap();
        let mut all = vec![];
        e.tree.root.walk(&mut |x| if x.is("drawing") && !v.contains(&x.id) { all.push(x.id) });
        v.push(all[0]);
    }
    let s = (e.start(), e.start());
    e.wrap(s, v[3], Wrapper::Behind).unwrap();
    e.wrap(s, v[4], Wrapper::Inline).unwrap();
    (e, v)
}
fn texts(e: &Editor, ids: &[u32]) -> String {
    e.objects_listed(ids).iter().map(|o| format!("{}{}{}", o.what.text, if o.what.hidden { "-" } else { "" }, if o.floats { "" } else { "." })).collect::<Vec<_>>().join(" ")
}
fn reread(e: &mut Editor) -> (Editor, Vec<u32>) {
    let b = e.bytes().unwrap();
    testdir::package::check("hidden objects", &b);
    let e = Editor::new(b).unwrap();
    let mut v = vec![];
    e.tree.root.walk(&mut |x| if x.is("drawing") { v.push(x.id) });
    (e, v)
}
fn drawn(e: &Editor) -> usize {
    let mut n = 0;
    all_paragraphs(&e.doc, &mut |p| n += p.chunks.iter().filter(|t| matches!(&t.content, RunContent::Object(o) if !matches!(o.drawing, Drawing::Hidden))).count());
    n
}

#[test]
fn hidden_in_one_step_and_in_the_file() {
    let (mut e, v) = five();
    let s = (e.start(), e.start());
    assert_eq!(texts(&e, &v), "C B A E. D");
    let all = drawn(&e);
    // The one in the line stays as it is.
    e.hide_objects(s, &v, true).unwrap();
    assert_eq!(texts(&e, &v), "C- B- A- E. D-");
    // Neither those nor their text is in what is laid out and exported.
    assert_eq!(drawn(&e), 1);
    assert_eq!(e.hidden_in(s.0.p).len(), 4);
    assert!(!crate::export::plain_text(&e.doc).contains('A'));
    let was = e.version();
    e.hide_objects(s, &v, true).unwrap();
    assert_eq!(e.version(), was);
    let (f, w) = reread(&mut e);
    assert_eq!((drawn(&f), texts(&f, &w).matches('-').count()), (1, 4));
    e.undo(false).unwrap();
    assert_eq!((texts(&e, &v).as_str(), drawn(&e)), ("C B A E. D", all));
    e.undo(true).unwrap();
    e.hide_objects(s, &v[..1], false).unwrap();
    assert_eq!(texts(&e, &v), "C- B- A E. D-");
}
#[test]
fn past_another_one_and_with_a_name() {
    let (mut e, v) = five();
    let s = (e.start(), e.start());
    e.object_depth(s, v[0], Depth::Past(v[1])).unwrap();
    assert_eq!(texts(&e, &v), "C A B E. D");
    e.object_depth(s, v[2], Depth::Past(v[1])).unwrap();
    assert_eq!(texts(&e, &v), "A B C E. D");
    e.undo(false).unwrap();
    assert_eq!(texts(&e, &v), "C A B E. D");
    // One behind the text is in another heap.
    assert!(e.object_depth(s, v[2], Depth::Past(v[3])).is_err());
    e.describe_object(s, v[1], None, "lo que dice").unwrap();
    e.rename_object(s, v[1], "Nota").unwrap();
    let i = e.object_info(v[1]).unwrap();
    assert_eq!((i.name.as_str(), i.alt_text.as_str()), ("Nota", "lo que dice"));
}
