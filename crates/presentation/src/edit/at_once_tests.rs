//! Changes to many shapes or slides together: one copy of how it was, and one step to undo.
use super::*;
use crate::ClickAction;

thread_local! {
    /// Copies of how everything was before a change, and readings of what the presentation has.
    pub(super) static COPIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
fn boxes(n: usize) -> (Editor, Vec<(u32, u32)>) {
    let mut e = Editor::blank();
    let ids: Vec<u32> = (0..n).map(|k| e.insert_shape(0, 0, [10. + k as f32, 10., 100., 50.]).unwrap()).collect();
    let v = ids.iter().map(|id| (*id, e.write(0, *id, 0, BodyPos::default(), BodyPos::default(), "una casa", &[]).unwrap().0)).collect();
    e.close_group();
    (e, v)
}
fn slide(e: &mut Editor) -> String {
    let mut s = String::new();
    e.xml(0).unwrap().0.root.write(&mut s);
    s
}

#[test]
fn many_texts_are_changed_with_one_copy() {
    let (mut e, v) = boxes(60);
    let (before, steps) = (slide(&mut e), e.undo_steps());
    let bold = |e: &mut Editor| {
        v.iter().try_for_each(|(id, b)| {
            let end = e.text_end(0, *b);
            e.format_value(0, *id, *b, BodyPos::default(), end, &TextFormat::Bold(true)).map(|_| ())
        })
    };
    let n = COPIES.get();
    e.at_once(bold).unwrap();
    assert_eq!((COPIES.get() - n, e.undo_steps() - steps), (1, 1));
    let after = slide(&mut e);
    assert_ne!(before, after);
    e.undo(false);
    assert_eq!(slide(&mut e), before);
    // One by one in a group: the same, and only what there was before the first is kept.
    e.group(bold).unwrap();
    assert_eq!((slide(&mut e), e.undo_steps() - steps), (after, 1));
    e.undo(false);
    assert_eq!(slide(&mut e), before);
    let n = COPIES.get();
    let found = e.find_pattern(&search::Pattern::new("casa", Default::default()).unwrap());
    assert_eq!(e.replace(&found, "mesa").unwrap(), 60);
    assert!(COPIES.get() - n <= 2 && e.undo_steps() == steps + 1);
    e.undo(false);
    assert_eq!(slide(&mut e), before);
}
#[test]
fn a_group_keeps_only_its_first_step() {
    let (mut e, v) = boxes(5);
    let steps = e.undo_steps();
    e.group(|e| {
        for (id, b) in &v {
            let end = e.text_end(0, *b);
            e.format_value(0, *id, *b, BodyPos::default(), end, &TextFormat::Bold(true))?;
            assert_eq!(e.undo_steps(), steps + 1);
        }
        // One that fails inside leaves what was done before it.
        let half = slide(e);
        let (id, b) = v[0];
        assert!(e.all_or_nothing(|e| {
            e.format_value(0, id, b, BodyPos::default(), BodyPos { p: 0, i: 3 }, &TextFormat::Italic(true))?;
            Err("no".into())
        }).is_err());
        assert_eq!(slide(e), half);
        Ok(())
    }).unwrap();
    assert_eq!(e.undo_steps(), steps + 1);
}
#[test]
fn what_fails_or_breaks_leaves_nothing() {
    let (mut e, v) = boxes(3);
    let (before, steps) = (slide(&mut e), e.undo_steps());
    let (id, b) = v[0];
    let one = |e: &mut Editor| e.format_value(0, id, b, BodyPos::default(), BodyPos { p: 0, i: 3 }, &TextFormat::Italic(true));
    assert!(e.at_once(|e| { one(e)?; Err::<(), _>("no".into()) }).is_err());
    assert_eq!((slide(&mut e), e.undo_steps()), (before, steps));
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| e.at_once(|e| -> R<()> { one(e)?; panic!("on purpose") })));
    assert!(r.is_err());
    // The next ones are steps of their own again.
    let n = e.undo_steps();
    for _ in 0..2 {
        e.insert_shape(0, 0, [10., 10., 100., 50.]).unwrap();
    }
    assert_eq!(e.undo_steps(), n + 2);
}
#[test]
fn slides_are_duplicated_with_the_same_names() {
    let mut e = Editor::blank();
    for k in 0..40 {
        e.new_slide(Some(k), 0).unwrap();
    }
    let n = COPIES.get();
    e.duplicate_slides(&(0..41).collect::<Vec<_>>()).unwrap();
    // And one reading.
    assert!(COPIES.get() - n <= 2);
    let mut parts: Vec<String> = e.state.slides.iter().map(|s| s.part.clone()).collect();
    parts.sort();
    parts.dedup();
    assert_eq!(parts.len(), 82);
    assert!(Editor::new(e.bytes().unwrap()).is_ok_and(|e| e.num() == 82));
}
#[test]
fn what_is_pasted_shares_the_relationships_there_are() {
    let links = |e: &mut Editor| {
        let v = list_rels(&e.xml(0).unwrap().1, "ppt/slides");
        v.into_iter().map(|(id, r)| (id, r.target)).collect::<Vec<_>>()
    };
    let mut e = Editor::blank();
    let ids: Vec<u32> = (0..30).map(|k| {
        let id = e.insert_shape(0, 0, [10. + k as f32, 10., 100., 50.]).unwrap();
        let (b, end) = e.write(0, id, 0, BodyPos::default(), BodyPos::default(), "aquí", &[]).unwrap();
        e.link(0, id, b, BodyPos::default(), end, Some(&ClickAction::Web(format!("https://example.org/?a=1&b={}", k % 20)))).unwrap();
        id
    }).collect();
    let before = links(&mut e);
    let boxes: Vec<_> = ids.iter().map(|id| (*id, [10., 10., 100., 50.])).collect();
    let clip = e.copy(0, &boxes).unwrap();
    let n = COPIES.get();
    assert_eq!(e.paste(0, &clip).unwrap().len(), 30);
    assert!(COPIES.get() - n <= 2, "{}", COPIES.get() - n);
    assert_eq!(links(&mut e), before);
    // In another slide they get their own, one for each different one.
    e.new_slide(Some(0), 0).unwrap();
    e.paste(1, &clip).unwrap();
    let there = list_rels(&e.xml(1).unwrap().1, "ppt/slides");
    assert_eq!(there.values().filter(|r| r.kind == "hyperlink").count(), before.iter().filter(|x| x.1.contains("example")).count());
}
#[test]
fn many_texts_inside_a_group_are_changed_with_one_copy() {
    let (mut e, v) = boxes(30);
    let ids: Vec<u32> = v.iter().map(|x| x.0).collect();
    let shapes: Vec<_> = ids.iter().map(|id| (*id, [10., 10., 100., 50.])).collect();
    let g = e.group_shapes(0, &shapes).unwrap();
    e.enter_group(0, g).unwrap();
    let (before, steps) = (slide(&mut e), e.undo_steps());
    let n = COPIES.get();
    let found = e.find_pattern(&search::Pattern::new("casa", Default::default()).unwrap());
    assert_eq!(e.replace(&found, "mesa").unwrap(), 30);
    assert!(COPIES.get() - n <= 2 && e.undo_steps() == steps + 1, "{}", COPIES.get() - n);
    assert_eq!(slide(&mut e), before.replace("casa", "mesa"));
    e.undo(false);
    assert_eq!(slide(&mut e), before);
}
/// The quotes of a text do not go in pairs, and what comes after them is asked for all the same.
#[test]
fn a_chart_after_a_text_with_a_quote_is_copied() {
    let v = values("<a x=\"1\"><t>ancho=\"</t><c r:id=\"rId5\"/><t>=\"=\"</t><c r:id=\"rId6\" y=\"\"/>");
    assert!(["1", "rId5", "rId6", ""].iter().all(|x| v.contains(x)), "{v:?}");
    let mut e = Editor::blank();
    let id = e.insert_shape(0, 0, [10., 10., 100., 50.]).unwrap();
    e.write(0, id, 0, BodyPos::default(), BodyPos::default(), "escribe ancho=\"", &[]).unwrap();
    let chart = e.insert_chart(0, &ooxml::chart::Chart::default(), vec![], &mut Fonts::default()).unwrap();
    let clip = e.copy(0, &[(id, [10., 10., 100., 50.]), (chart, [10., 80., 100., 50.])]).unwrap();
    e.paste(0, &clip).unwrap();
    let rels = list_rels(&e.xml(0).unwrap().1, "ppt/slides");
    let charts: HashSet<&str> = rels.values().filter(|r| r.kind == "chart").map(|r| r.target.as_str()).collect();
    assert_eq!(charts.len(), 2, "{rels:?}");
}
#[test]
fn some_that_fail_among_many_leave_nothing_of_theirs() {
    let (mut e, v) = boxes(3);
    let format = |e: &mut Editor, k: usize, f: TextFormat| e.format_value(0, v[k].0, v[k].1, BodyPos::default(), BodyPos { p: 0, i: 3 }, &f).map(|_| ());
    let steps = e.undo_steps();
    e.at_once(|e| {
        format(e, 0, TextFormat::Bold(true))?;
        let half = slide(e);
        assert!(e.all_or_nothing(|e| format(e, 1, TextFormat::Italic(true)).and(Err("no".into()))).is_err());
        assert_eq!(slide(e), half);
        e.all_or_nothing(|e| format(e, 2, TextFormat::Bold(true)))
    }).unwrap();
    let s = slide(&mut e);
    assert_eq!((s.matches("b=\"1\"").count(), s.contains("i=\"1\""), e.undo_steps()), (2, false, steps + 1));
}
/// With nothing glued, moving shapes does not look for what might be.
#[test]
fn groups_without_connectors_are_undone_without_looking_for_them() {
    let (mut e, v) = boxes(40);
    let shapes: Vec<_> = v.iter().map(|x| (x.0, [10., 10., 100., 50.])).collect();
    let groups: Vec<u32> = shapes.chunks(2).map(|g| e.group_shapes(0, g).unwrap()).collect();
    let n = COPIES.get();
    e.at_once(|e| groups.iter().try_for_each(|g| e.ungroup(0, *g).map(|_| ()))).unwrap();
    assert!(COPIES.get() - n <= 2, "{}", COPIES.get() - n);
    assert!(v.iter().all(|x| !e.is_group(0, x.0)) && groups.iter().all(|g| !e.is_group(0, *g)));
}
/// A connector that is not glued is written on without looking at the rest of the slide.
#[test]
fn a_loose_connector_is_written_on_alone() {
    let (mut e, v) = boxes(3);
    let on = |shape, position| Some(Union { shape, position });
    let mut write = |joins: [Option<Union>; 2]| {
        let c = e.insertar_conector(0, (10., 10.), (200., 90.), ["none", "none"], joins, ConnectorKind::Straight).unwrap();
        let before = e.joins(0, c);
        let n = COPIES.get();
        e.write(0, c, 0, BodyPos::default(), BodyPos::default(), "Yes", &[]).unwrap();
        let n = COPIES.get() - n;
        assert_eq!(e.joins(0, c), before);
        (n, before)
    };
    // Only the copy to undo it.
    assert_eq!(write([None, None]), (1, [None, None]));
    let (n, joins) = write([on(v[0].0, 1), on(v[1].0, 3)]);
    assert!(n > 1);
    assert_eq!(joins.map(|u| u.map(|u| u.shape)), [Some(v[0].0), Some(v[1].0)]);
}
/// Many shapes with nothing written: each is found by its place, and not going over the slide.
#[test]
fn thousands_of_empty_shapes_are_changed_together() {
    let mut e = Editor::blank();
    let id = e.insert_shape(0, 0, [10., 10., 100., 50.]).unwrap();
    let mut ids = vec![id];
    while ids.len() < 4096 {
        let v: Vec<_> = ids.iter().map(|id| (*id, [10., 10., 100., 50.])).collect();
        let clip = e.copy(0, &v).unwrap();
        ids.extend(e.paste(0, &clip).unwrap());
    }
    let t = testdir::CpuTimer::start();
    e.at_once(|e| {
        ids.iter().try_for_each(|id| {
            let end = e.text_end(0, 0);
            e.format_values(0, *id, 0, BodyPos::default(), end, &[TextFormat::Bold(true)]).map(|_| ())
        })
    }).unwrap();
    let marks: Vec<[f32; 4]> = (0..4096).map(|k| [10. + k as f32, 10., 30. + k as f32, 40.]).collect();
    let made = e.insert_marks(&[(0, marks)], "x").unwrap();
    let v: Vec<_> = made.iter().map(|id| (*id, [10., 10., 100., 50.])).collect();
    let clip = e.copy(0, &v).unwrap();
    assert_eq!(e.paste(0, &clip).unwrap().len(), 4096);
    let t = t.elapsed();
    assert_eq!((made.len(), slide(&mut e).matches(r#" b="1""#).count()), (4096, 4096));
    // It was 40 s going over all of them for each one, and is 0.2.
    assert!(t.as_secs_f64() < 12., "{t:?}");
    let mut numbers: Vec<_> = e.xml(0).unwrap().0.root.find(1).map(|r| { let mut v = vec![]; r.walk(&mut |x| if x.is("cNvPr") { v.push(x.attr("id")) }); v }).unwrap();
    let n = numbers.len();
    numbers.sort();
    numbers.dedup();
    assert_eq!(numbers.len(), n);
}
/// The slide is copied as many times for one chart as for twenty.
#[test]
fn many_charts() {
    use ooxml::chart::{data, parts::Data, preset};
    let g = preset::sample(0, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
    let book = data::book(&data::table(&g).rows).unwrap();
    let mut f = Fonts::default();
    let mut e = Editor::blank();
    let ids: Vec<u32> = (0..20).map(|_| e.insert_chart(0, &g, book.clone(), &mut f).unwrap()).collect();
    let mut new = g.clone();
    new.title = Some("T".into());
    let all = |n: usize| ids[..n].iter().map(|i| (0, *i, new.clone(), Data::Same)).collect::<Vec<_>>();
    let titles = |e: &mut Editor, f: &mut Fonts| ids.iter().filter(|i| e.chart(0, **i, f).unwrap().0.title.is_some()).count();
    let steps = e.undo_steps();
    let mut bad = all(20);
    bad.push((0, u32::MAX, new.clone(), Data::Same));
    assert!(e.set_charts(bad, &mut f).is_err());
    assert_eq!((titles(&mut e, &mut f), e.undo_steps()), (0, steps));
    let mut cost = vec![];
    for n in [1, 20] {
        let c = COPIES.get();
        e.set_charts(all(n), &mut f).unwrap();
        cost.push(COPIES.get() - c);
        assert_eq!((titles(&mut e, &mut f), e.undo_steps()), (n, steps + 1));
        testdir::package::check("many charts", &e.bytes().unwrap());
        assert!(e.undo(false));
        assert_eq!(titles(&mut e, &mut f), 0);
    }
    assert_eq!(cost[0], cost[1]);
}
