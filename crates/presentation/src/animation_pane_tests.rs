use super::*;
use crate::animation::{add, effects};
use crate::transition::Direction;

const SLIDE: &str = r#"<p:sld xmlns:p="p" xmlns:a="a"><p:cSld><p:spTree><p:nvGrpSpPr/><p:grpSpPr/><p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/></p:nvSpPr><p:txBody><a:p/></p:txBody></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="Box"/></p:nvSpPr></p:sp><p:sp><p:nvSpPr><p:cNvPr id="4" name="Star"/></p:nvSpPr></p:sp></p:spTree></p:cSld></p:sld>"#;

fn slide() -> (Tree, Vec<u32>) {
    let a = Tree::read(SLIDE.as_bytes()).unwrap();
    let t = a.root.child("cSld").unwrap().child("spTree").unwrap();
    let ids = t.elems().filter(|e| e.is("sp")).map(|e| e.id).collect();
    (a, ids)
}
fn three() -> (Tree, Vec<u32>) {
    let (mut a, ids) = slide();
    add(&mut a, &[ids[0]], Effect::Fade, false).unwrap();
    add(&mut a, &[ids[1]], Effect::FlyIn(Direction::Left), false).unwrap();
    add(&mut a, &[ids[2]], Effect::Rotate, false).unwrap();
    (a, ids)
}
fn unique_ctn_ids(a: &Tree) {
    let x = String::from_utf8(a.write()).unwrap();
    let mut seen = BTreeSet::new();
    for t in x.split("<p:cTn id=\"").skip(1) {
        assert!(seen.insert(t.split('"').next().unwrap().to_string()), "repeated cTn id in {x}");
    }
}

#[test]
fn lists_effects_with_names_and_timing() {
    let (a, ids) = three();
    let l = list(&a.root);
    assert_eq!(l.len(), 3);
    assert_eq!((l[0].shape, l[0].name.as_str(), l[0].effect, l[0].start, l[0].delay_ms, l[0].dur_ms), (Some(ids[0]), "Title", Some(Effect::Fade), Start::Click, 0, 500));
    assert_eq!((l[1].name.as_str(), l[1].effect), ("Box", Some(Effect::FlyIn(Direction::Left))));
    assert_eq!((l[2].effect, l[2].dur_ms), (Some(Effect::Rotate), 2000));
    assert!(editable(&a.root));
}

#[test]
fn reorders_and_deletes() {
    let (mut a, ids) = three();
    move_effect(&mut a, 2, 0).unwrap();
    let l = list(&a.root);
    assert_eq!(l.iter().map(|e| e.shape.unwrap()).collect::<Vec<_>>(), [ids[2], ids[0], ids[1]]);
    assert_eq!(effects(&a.root).len(), 3);
    unique_ctn_ids(&a);
    delete(&mut a, 1).unwrap();
    let l = list(&a.root);
    assert_eq!(l.iter().map(|e| e.shape.unwrap()).collect::<Vec<_>>(), [ids[2], ids[1]]);
    // The title had a build entry; with its effect gone, so is the entry.
    let x = String::from_utf8(a.write()).unwrap();
    assert!(!x.contains("bldP spid=\"2\""), "{x}");
    delete(&mut a, 0).unwrap();
    delete(&mut a, 0).unwrap();
    assert!(!String::from_utf8(a.write()).unwrap().contains("timing"));
    assert!(delete(&mut a, 0).is_err());
}

#[test]
fn start_with_and_after_previous_regroups() {
    let (mut a, _) = three();
    set_start(&mut a, 1, Start::WithPrevious).unwrap();
    set_start(&mut a, 2, Start::AfterPrevious).unwrap();
    let p = effects(&a.root);
    assert_eq!(p.len(), 1, "{p:?}");
    // The turn waits for the fade and the fly-in (both 500 ms).
    assert_eq!(p[0].iter().map(|x| (x.start, x.ini_ms)).collect::<Vec<_>>(), [(Start::Click, 0), (Start::WithPrevious, 0), (Start::AfterPrevious, 500)]);
    let l = list(&a.root);
    assert_eq!(l.iter().map(|e| e.start).collect::<Vec<_>>(), [Start::Click, Start::WithPrevious, Start::AfterPrevious]);
    unique_ctn_ids(&a);
    // The first one can also start by itself.
    set_start(&mut a, 0, Start::AfterPrevious).unwrap();
    let x = String::from_utf8(a.write()).unwrap();
    assert!(x.contains("evt=\"onBegin\""), "{x}");
    assert_eq!(list(&a.root)[0].start, Start::AfterPrevious);
    set_start(&mut a, 0, Start::Click).unwrap();
    assert!(!String::from_utf8(a.write()).unwrap().contains("onBegin"));
}

#[test]
fn delay_and_duration() {
    let (mut a, _) = three();
    set_timing(&mut a, 1, 1500, Some(2000)).unwrap();
    let l = list(&a.root);
    assert_eq!((l[1].delay_ms, l[1].dur_ms), (1500, 2000));
    let p = effects(&a.root);
    assert_eq!((p[1][0].ini_ms, p[1][0].dur_ms), (1500, 2000));
    // An exit fade keeps its hiding at the end when it is stretched.
    let (mut b, ids) = slide();
    add(&mut b, &[ids[1]], Effect::Fade, true).unwrap();
    set_timing(&mut b, 0, 0, Some(1000)).unwrap();
    let x = String::from_utf8(b.write()).unwrap();
    assert!(x.contains("<p:cond delay=\"998\"/>") && x.contains("dur=\"1000\""), "{x}");
    assert_eq!(list(&b.root)[0].dur_ms, 1000);
}

#[test]
fn change_effect_and_direction_keeps_timing() {
    let (mut a, ids) = three();
    set_start(&mut a, 1, Start::AfterPrevious).unwrap();
    set_timing(&mut a, 1, 250, Some(1200)).unwrap();
    set_effect(&mut a, 1, Effect::Wipe(Direction::Up), false).unwrap();
    let l = list(&a.root);
    assert_eq!((l[1].shape, l[1].effect, l[1].start, l[1].delay_ms, l[1].dur_ms), (Some(ids[1]), Some(Effect::Wipe(Direction::Up)), Start::AfterPrevious, 250, 1200));
    set_effect(&mut a, 1, Effect::FlyIn(Direction::Right), true).unwrap();
    let l = list(&a.root);
    assert_eq!((l[1].effect, l[1].output), (Some(Effect::FlyIn(Direction::Right)), true));
    // A text shape changed to an exit gets its build entry for the exit group.
    set_effect(&mut a, 0, Effect::Zoom, true).unwrap();
    let x = String::from_utf8(a.write()).unwrap();
    assert!(x.contains("<p:bldP spid=\"2\" grpId=\"1\"") && !x.contains("<p:bldP spid=\"2\" grpId=\"0\""), "{x}");
    unique_ctn_ids(&a);
}

#[test]
fn unknown_structure_is_left_alone() {
    let x = r#"<p:sld xmlns:p="p"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id="2" name="a"/></p:nvSpPr></p:sp></p:spTree></p:cSld><p:timing><p:tnLst><p:par><p:cTn id="1" nodeType="tmRoot"><p:childTnLst><p:seq><p:cTn id="2" nodeType="mainSeq"><p:childTnLst><p:excl><p:cTn id="3"/></p:excl></p:childTnLst></p:cTn></p:seq></p:childTnLst></p:cTn></p:par></p:tnLst></p:timing></p:sld>"#;
    let mut a = Tree::read(x.as_bytes()).unwrap();
    assert!(!editable(&a.root));
    assert!(list(&a.root).is_empty());
    let before = a.write();
    assert!(move_effect(&mut a, 0, 1).is_err());
    assert_eq!(a.write(), before);
}

const TEXT: &str = r#"<p:sld xmlns:p="p" xmlns:a="a"><p:cSld><p:spTree><p:nvGrpSpPr/><p:grpSpPr/><p:sp><p:nvSpPr><p:cNvPr id="2" name="List"/></p:nvSpPr><p:txBody><a:p><a:r><a:t>One</a:t></a:r></a:p><a:p><a:pPr lvl="1"/><a:r><a:t>one a</a:t></a:r></a:p><a:p/><a:p><a:r><a:t>Two</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="Button"/></p:nvSpPr></p:sp></p:spTree></p:cSld></p:sld>"#;

fn text_slide() -> (Tree, Vec<u32>) {
    let a = Tree::read(TEXT.as_bytes()).unwrap();
    let t = a.root.child("cSld").unwrap().child("spTree").unwrap();
    let ids = t.elems().filter(|e| e.is("sp")).map(|e| e.id).collect();
    (a, ids)
}

#[test]
fn text_paragraph_by_paragraph() {
    let (mut a, ids) = text_slide();
    add(&mut a, &[ids[0]], Effect::Fade, false).unwrap();
    assert!(list(&a.root)[0].has_text && list(&a.root)[0].build_level.is_none());
    set_timing(&mut a, 0, 300, Some(800)).unwrap();
    set_text_build(&mut a, 0, Some(1)).unwrap();
    let l = list(&a.root);
    // The empty paragraph is left out; the second-level one comes with its parent.
    assert_eq!(l.iter().map(|e| (e.para, e.start)).collect::<Vec<_>>(), [(Some(0), Start::Click), (Some(1), Start::WithPrevious), (Some(3), Start::Click)]);
    assert!(l.iter().all(|e| e.build_level == Some(1) && e.effect == Some(Effect::Fade) && e.dur_ms == 800));
    assert_eq!(l[0].delay_ms, 300);
    let p = effects(&a.root);
    assert_eq!(p.len(), 2);
    assert_eq!(p[0].iter().map(|x| x.para).collect::<Vec<_>>(), [Some(0), Some(1)]);
    // Before the first click the paragraphs are hidden but the shape is there.
    use crate::animation::{visible, visible_part};
    assert!(visible(&p, ids[0], 0) && !visible_part(&p, ids[0], Some(0), 0) && visible_part(&p, ids[0], Some(0), 1) && !visible_part(&p, ids[0], Some(3), 1) && visible_part(&p, ids[0], Some(3), 2));
    let x = String::from_utf8(a.write()).unwrap();
    assert!(x.contains("<p:txEl><p:pRg st=\"3\" end=\"3\"/></p:txEl>") && x.contains("<p:bldP spid=\"2\" grpId=\"0\" build=\"p\"/>"), "{x}");
    unique_ctn_ids(&a);
    // Changing the effect changes every paragraph.
    set_effect(&mut a, 2, Effect::Wipe(Direction::Up), false).unwrap();
    assert!(list(&a.root).iter().all(|e| e.effect == Some(Effect::Wipe(Direction::Up)) && e.para.is_some()));
    // Down to the second level: one click each.
    set_text_build(&mut a, 1, Some(2)).unwrap();
    let l = list(&a.root);
    assert_eq!(l.iter().map(|e| e.start).collect::<Vec<_>>(), [Start::Click, Start::Click, Start::Click]);
    assert_eq!(l[0].build_level, Some(2));
    // Back to one piece.
    set_text_build(&mut a, 2, None).unwrap();
    let l = list(&a.root);
    assert_eq!((l.len(), l[0].para, l[0].delay_ms), (1, None, 300));
    let x = String::from_utf8(a.write()).unwrap();
    assert!(!x.contains("txEl") && x.contains("animBg=\"1\"") && !x.contains("build=\"p\""), "{x}");
    unique_ctn_ids(&a);
    // A shape without text cannot be built by paragraphs.
    add(&mut a, &[ids[1]], Effect::Appear, false).unwrap();
    assert!(set_text_build(&mut a, 1, Some(1)).is_err());
}

#[test]
fn triggers_move_effects_to_a_shape_click() {
    let (mut a, ids) = three();
    set_trigger(&mut a, 1, Some(ids[2])).unwrap();
    let l = list(&a.root);
    assert_eq!(l.iter().map(|e| (e.shape.unwrap(), e.trigger)).collect::<Vec<_>>(), [(ids[0], None), (ids[2], None), (ids[1], Some(ids[2]))]);
    assert_eq!((l[2].trigger_name.as_str(), l[2].start), ("Star", Start::Click));
    assert_eq!(effects(&a.root).len(), 2);
    let t = crate::animation::triggers(&a.root);
    assert_eq!(t.len(), 1);
    assert_eq!((t[0].0, t[0].1.len(), t[0].1[0][0].id), (ids[2], 1, ids[1]));
    let x = String::from_utf8(a.write()).unwrap();
    assert!(x.contains("nodeType=\"interactiveSeq\"><p:stCondLst><p:cond evt=\"onClick\" delay=\"0\"><p:tgtEl><p:spTgt spid=\"4\"/>"), "{x}");
    unique_ctn_ids(&a);
    // Pane changes keep the trigger sequence.
    set_timing(&mut a, 2, 100, None).unwrap();
    assert_eq!(list(&a.root)[2].trigger, Some(ids[2]));
    // Everything on triggers: no empty main sequence is left.
    set_trigger(&mut a, 0, Some(ids[2])).unwrap();
    set_trigger(&mut a, 0, Some(ids[0])).unwrap();
    let x = String::from_utf8(a.write()).unwrap();
    assert!(!x.contains("mainSeq") && !x.contains("<p:childTnLst/>"), "{x}");
    assert!(effects(&a.root).is_empty());
    assert_eq!(crate::animation::triggers(&a.root).len(), 2);
    // Deleting a trigger shape takes its sequence with it.
    let mut c = a.clone();
    crate::animation::remove(&mut c, &[ids[0]]);
    let x = String::from_utf8(c.write()).unwrap();
    assert!(!x.contains("spid=\"2\"") && crate::animation::triggers(&c.root).len() == 1, "{x}");
    // A new effect from the menu makes the main sequence again.
    let mut b = a.clone();
    add(&mut b, &[ids[0]], Effect::Pulse, false).unwrap();
    assert_eq!((effects(&b.root).len(), crate::animation::triggers(&b.root).len()), (1, 2));
    unique_ctn_ids(&b);
    // And back to the slide's clicks.
    let k = list(&a.root).iter().position(|e| e.shape == Some(ids[1])).unwrap();
    set_trigger(&mut a, k, None).unwrap();
    let l = list(&a.root);
    assert_eq!((l[0].shape, l[0].trigger), (Some(ids[1]), None));
    assert_eq!(effects(&a.root).len(), 1);
    unique_ctn_ids(&a);
    while !list(&a.root).is_empty() {
        delete(&mut a, 0).unwrap();
    }
    assert!(!String::from_utf8(a.write()).unwrap().contains("timing"));
}

/// Writes a presentation with one shape per effect to `$SAMPLE_PPTX`, for checks by hand
/// (LibreOffice interchange, captures). `cargo test -p presentation sample -- --ignored`.
#[test]
#[ignore]
fn sample() {
    let Ok(out) = std::env::var("SAMPLE_PPTX") else { return };
    let mut e = crate::edit::Editor::blank();
    let effects = [(Effect::Appear, false), (Effect::Fade, false), (Effect::FlyIn(Direction::Left), false), (Effect::Wipe(Direction::Up), false), (Effect::Zoom, false), (Effect::Pulse, false), (Effect::Rotate, false), (Effect::MotionPath(250, 0), false), (Effect::Fade, true), (Effect::FlyIn(Direction::Right), true), (Effect::Wipe(Direction::Left), false), (Effect::Wipe(Direction::Right), false), (Effect::Wipe(Direction::Down), false), (Effect::FlyIn(Direction::Up), false), (Effect::FlyIn(Direction::Down), false), (Effect::Wipe(Direction::Up), true), (Effect::Zoom, true), (Effect::Appear, true), (Effect::MotionPath(0, -250), false)];
    for (k, (ef, output)) in effects.into_iter().enumerate() {
        let id = e.insert_shape(0, 0, [20. + (k % 7) as f32 * 95., 60. + (k / 7) as f32 * 120., 80., 60.]).unwrap();
        e.set_effect(0, &[id], Some((ef, output))).unwrap();
    }
    e.set_animation_start(0, 2, Start::WithPrevious).unwrap();
    e.set_animation_start(0, 3, Start::AfterPrevious).unwrap();
    e.set_animation_timing(0, 4, 500, Some(1500)).unwrap();
    std::fs::write(out, e.bytes().unwrap()).unwrap();
}

/// Writes a presentation with a text built paragraph by paragraph and an effect started by a
/// click on a button to `$SAMPLE_PPTX`, for checks with LibreOffice.
#[test]
#[ignore]
fn sample_builds() {
    let Ok(out) = std::env::var("SAMPLE_PPTX") else { return };
    let mut e = crate::edit::Editor::blank();
    let k = e.new_slide(Some(0), 1).unwrap();
    let o = crate::edit::OutlineSlide { title: Some("Builds".into()), body: Some(vec![(0, "One".into()), (1, "One a".into()), (0, "Two".into())]) };
    e.set_outline(k, &o, false).unwrap();
    let body = e.outline_shapes(k).1.unwrap();
    e.set_effect(k, &[body], Some((Effect::Fade, false))).unwrap();
    e.set_text_build(k, 0, Some(1)).unwrap();
    let star = e.insert_shape(k, 0, [500., 300., 80., 60.]).unwrap();
    let button = e.insert_shape(k, 0, [500., 400., 80., 40.]).unwrap();
    e.set_effect(k, &[star], Some((Effect::Zoom, false))).unwrap();
    let n = e.animation_list(k).len();
    e.set_animation_trigger(k, n - 1, Some(button)).unwrap();
    std::fs::write(out, e.bytes().unwrap()).unwrap();
}

#[test]
fn drawn_shapes_know_their_paragraphs() {
    let mut e = crate::edit::Editor::blank();
    let k = e.new_slide(Some(0), 1).unwrap();
    let o = crate::edit::OutlineSlide { title: Some("T".into()), body: Some(vec![(0, "One".into()), (1, "One a".into()), (0, "Two".into())]) };
    e.set_outline(k, &o, false).unwrap();
    let body = e.outline_shapes(k).1.unwrap();
    let (_, shapes) = e.draw(k, &mut render::Fonts::default()).unwrap();
    let f = shapes.iter().find(|f| f.id == body).unwrap();
    assert_eq!(f.paragraphs.iter().map(|p| p.0).collect::<Vec<_>>(), [0, 1, 2]);
    let mut last = f.commands.0;
    for (_, (a, b), bbox) in &f.paragraphs {
        // In order, inside the shape's orders, one under the other.
        assert!(*a >= last && a < b && *b <= f.commands.1, "{:?} in {:?}", f.paragraphs, f.commands);
        assert!(bbox[3] > 0.);
        last = *b;
    }
    assert!(f.paragraphs[1].2[1] > f.paragraphs[0].2[1]);
}

/// Found by the fuzzer: a `cTn` id near 2^32 made the next id overflow when the pane rebuilt
/// the clicks around the effects.
#[test]
fn huge_ctn_ids_are_refused_not_overflowed() {
    for id in ["4294967295", "4294967294", "4294000000"] {
        let (a, ids) = three();
        let x = String::from_utf8(a.write()).unwrap().replacen("<p:cTn id=\"1\"", &format!("<p:cTn id=\"{id}\""), 1);
        let mut a = Tree::read(x.as_bytes()).unwrap();
        assert_eq!(list(&a.root).len(), 3);
        assert!(set_timing(&mut a, 0, 10, Some(20)).is_err());
        assert!(move_effect(&mut a, 2, 0).is_err());
        assert!(set_effect(&mut a, 0, Effect::Zoom, false).is_err());
        assert!(add(&mut a, &[ids[1]], Effect::Fade, true).is_err());
        assert!(crate::animation::set_start(&mut a, ids[1], Start::WithPrevious).is_err());
        // Ids that leave room still work.
        let x = String::from_utf8(three().0.write()).unwrap().replacen("<p:cTn id=\"1\"", "<p:cTn id=\"4000000000\"", 1);
        let mut a = Tree::read(x.as_bytes()).unwrap();
        set_timing(&mut a, 0, 10, Some(20)).unwrap();
        unique_ctn_ids(&a);
    }
}
