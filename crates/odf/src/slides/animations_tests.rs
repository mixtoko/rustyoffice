use super::super::{to_pptx, from_pptx};
use presentation::animation::{Effect, Start};
use presentation::edit::Editor;
use presentation::transition::Direction;

/// Every effect we know, with starts, delays and lengths that are not the default ones.
fn animated() -> Vec<u8> {
    let mut e = Editor::blank();
    let effects = [
        (Effect::Appear, false),
        (Effect::Fade, false),
        (Effect::FlyIn(Direction::Left), false),
        (Effect::Wipe(Direction::Up), false),
        (Effect::Zoom, false),
        (Effect::Pulse, false),
        (Effect::Rotate, false),
        (Effect::MotionPath(250, -100), false),
        (Effect::Fade, true),
        (Effect::FlyIn(Direction::Right), true),
        (Effect::Wipe(Direction::Down), true),
        (Effect::Zoom, true),
        (Effect::Appear, true),
    ];
    for (k, (ef, output)) in effects.into_iter().enumerate() {
        let id = e.insert_shape(0, 0, [20. + (k % 7) as f32 * 95., 60. + (k / 7) as f32 * 120., 80., 60.]).unwrap();
        e.set_effect(0, &[id], Some((ef, output))).unwrap();
    }
    e.set_animation_start(0, 2, Start::WithPrevious).unwrap();
    e.set_animation_start(0, 3, Start::AfterPrevious).unwrap();
    e.set_animation_timing(0, 4, 500, Some(1500)).unwrap();
    e.set_animation_timing(0, 6, 250, Some(3000)).unwrap();
    e.bytes().unwrap()
}
type Row = (Option<Effect>, bool, Start, u32, u32);
fn rows(pptx: Vec<u8>) -> Vec<Row> {
    let mut e = Editor::new(pptx).unwrap();
    e.animation_list(0).into_iter().map(|x| (x.effect, x.output, x.start, x.delay_ms, x.dur_ms)).collect()
}

#[test]
fn object_animations_survive_odp_both_ways() {
    let pptx = animated();
    let before = rows(pptx.clone());
    assert_eq!(before.len(), 13);
    let odp = from_pptx(&pptx).unwrap();
    // To check by hand in LibreOffice: ODF_VOLCAR=folder cargo test.
    if let Ok(d) = std::env::var("ODF_VOLCAR") {
        let _ = std::fs::write(std::path::Path::new(&d).join("animations.odp"), &odp.bytes);
    }
    assert!(!odp.warnings.iter().any(|a| a.contains("animaciones")), "{:?}", odp.warnings);
    let content = {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(&odp.bytes)).unwrap();
        let mut s = String::new();
        std::io::Read::read_to_string(&mut z.by_name("content.xml").unwrap(), &mut s).unwrap();
        s
    };
    for x in ["presentation:node-type=\"main-sequence\"", "ooo-entrance-fly-in\" presentation:preset-sub-type=\"from-left\"", "presentation:node-type=\"with-previous\"", "presentation:node-type=\"after-previous\"", "ooo-emphasis-spin", "svg:path=\"M 0 0 L 0.25 -0.1\"", "ooo-exit-wipe\" presentation:preset-sub-type=\"from-bottom\"", "smil:targetElement=\"id1_"] {
        assert!(content.contains(x), "{x} missing in {content}");
    }
    let roundtrip = to_pptx(&odp.bytes).unwrap();
    assert!(!roundtrip.warnings.iter().any(|a| a.contains("animaciones")), "{:?}", roundtrip.warnings);
    let after = rows(roundtrip.bytes);
    assert_eq!(before, after);
}

/// An ODP page with effects as LibreOffice writes them, on shapes named by `draw:id`.
#[test]
fn libreoffice_effects_are_read() {
    let pptx = animated();
    let odp = from_pptx(&pptx).unwrap();
    // The same file with LibreOffice's own ids and the click as it writes it.
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&odp.bytes)).unwrap();
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let n = f.name().unwrap().to_string();
        let mut b = vec![];
        std::io::Read::read_to_end(&mut f, &mut b).unwrap();
        if n == "content.xml" {
            let s = String::from_utf8(b).unwrap().replace("id1_", "shape").replace("smil:begin=\"next\"", "smil:begin=\"next\" smil:fill=\"hold\" smil:restart=\"never\"");
            b = s.into_bytes();
        }
        w.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut w, &b).unwrap();
    }
    let odp2 = w.finish().unwrap().into_inner();
    assert_eq!(rows(to_pptx(&odp2).unwrap().bytes), rows(pptx));
}

#[test]
fn what_cannot_be_said_is_left_out_with_a_warning() {
    let odp = from_pptx(&animated()).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&odp.bytes)).unwrap();
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let n = f.name().unwrap().to_string();
        let mut b = vec![];
        std::io::Read::read_to_end(&mut f, &mut b).unwrap();
        if n == "content.xml" {
            b = String::from_utf8(b).unwrap().replacen("<anim:animateTransform ", "<anim:animatePhysics ", 1).into_bytes();
        }
        w.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut w, &b).unwrap();
    }
    let c = to_pptx(&w.finish().unwrap().into_inner()).unwrap();
    assert!(c.warnings.iter().any(|a| a.contains("animaciones")), "{:?}", c.warnings);
    // The pulse did nothing else.
    assert_eq!(rows(c.bytes).len(), 12);
}

/// The wipes that only LibreOffice has become the nearest one, not a shape that just appears.
#[test]
fn wipes_that_powerpoint_does_not_have_become_another() {
    let mut e = Editor::blank();
    let id = e.insert_shape(0, 0, [100., 100., 200., 100.]).unwrap();
    e.set_effect(0, &[id], Some((Effect::Fade, false))).unwrap();
    let odp = from_pptx(&e.bytes().unwrap()).unwrap().bytes;
    for (kind, back, warned) in [
        (r#"smil:type="clockWipe" smil:subtype="clockwiseTwelve""#, r#"smil:type="pinWheelWipe" smil:subtype="oneBlade""#, false),
        (r#"smil:type="snakeWipe" smil:subtype="topLeftVertical" smil:direction="reverse""#, r#"smil:type="barWipe" smil:subtype="leftToRight" smil:direction="reverse""#, true),
        (r#"smil:type="spiralWipe" smil:subtype="topLeftClockwise""#, r#"smil:type="irisWipe" smil:subtype="rectangle" smil:direction="reverse""#, true),
    ] {
        let theirs = with_part(&odp, "content.xml", &|s| {
            assert!(s.contains(r#"smil:type="fade" smil:subtype="crossfade""#), "{s}");
            s.replace(r#"smil:type="fade" smil:subtype="crossfade""#, kind).replace("ooo-entrance-fade-in", "ooo-entrance-a-wipe")
        });
        let c = to_pptx(&theirs).unwrap();
        assert_eq!(c.warnings.iter().any(|a| a.contains("animaciones")), warned, "{kind} {:?}", c.warnings);
        let again = content(&from_pptx(&c.bytes).unwrap().bytes);
        assert!(again.contains(back) && again.contains("presentation:preset-id=\"ooo-entrance-"), "{kind} {again}");
    }
}

/// A list built paragraph by paragraph and a shape that comes in when a button is clicked.
fn builds() -> Vec<u8> {
    let mut e = Editor::blank();
    let k = e.new_slide(Some(0), 1).unwrap();
    let o = presentation::edit::OutlineSlide { title: Some("Builds".into()), body: Some(vec![(0, "One".into()), (1, "One a".into()), (0, "Two".into())]) };
    e.set_outline(k, &o, false).unwrap();
    let body = e.outline_shapes(k).1.unwrap();
    e.set_effect(k, &[body], Some((Effect::Fade, false))).unwrap();
    e.set_text_build(k, 0, Some(1)).unwrap();
    let star = e.insert_shape(k, 0, [500., 300., 80., 60.]).unwrap();
    let button = e.insert_shape(k, 0, [500., 400., 80., 40.]).unwrap();
    e.set_effect(k, &[star], Some((Effect::Zoom, false))).unwrap();
    e.set_effect(k, &[button], Some((Effect::Pulse, false))).unwrap();
    e.set_animation_trigger(k, 3, Some(button)).unwrap();
    e.set_animation_trigger(k, 3, Some(button)).unwrap();
    e.bytes().unwrap()
}
type Built = (Option<Effect>, Start, Option<u32>, Option<String>);
fn built_rows(pptx: Vec<u8>) -> Vec<Built> {
    let mut e = Editor::new(pptx).unwrap();
    e.animation_list(1).into_iter().map(|x| (x.effect, x.start, x.para, x.trigger.map(|_| x.trigger_name))).collect()
}

#[test]
fn paragraph_builds_and_triggers_survive_odp_both_ways() {
    let pptx = builds();
    let before = built_rows(pptx.clone());
    assert_eq!(before.iter().map(|r| r.2).collect::<Vec<_>>(), [Some(0), Some(1), Some(2), None, None]);
    assert!(before[3].3.is_some() && before[3].3 == before[4].3, "{before:?}");
    let odp = from_pptx(&pptx).unwrap();
    if let Ok(d) = std::env::var("ODF_VOLCAR") {
        let _ = std::fs::write(std::path::Path::new(&d).join("builds.odp"), &odp.bytes);
    }
    assert!(!odp.warnings.iter().any(|a| a.contains("animaciones")), "{:?}", odp.warnings);
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&odp.bytes)).unwrap();
    let mut content = String::new();
    std::io::Read::read_to_string(&mut z.by_name("content.xml").unwrap(), &mut content).unwrap();
    for x in ["xml:id=\"id2_", "p2\" text:id=", "presentation:node-type=\"interactive-sequence\"", ".click\" smil:fill=\"hold\""] {
        assert!(content.contains(x), "{x} missing in {content}");
    }
    let roundtrip = to_pptx(&odp.bytes).unwrap();
    assert!(!roundtrip.warnings.iter().any(|a| a.contains("animaciones")), "{:?}", roundtrip.warnings);
    let x = {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(&roundtrip.bytes)).unwrap();
        let mut s = String::new();
        std::io::Read::read_to_string(&mut z.by_name("ppt/slides/slide2.xml").unwrap(), &mut s).unwrap();
        s
    };
    assert!(x.contains("build=\"p\"") && x.contains("nodeType=\"interactiveSeq\""), "{x}");
    let mut after = built_rows(roundtrip.bytes);
    // Shape names are not the point here.
    let name = |v: &mut Vec<Built>| v.iter_mut().for_each(|r| r.3 = r.3.as_ref().map(|_| String::new()));
    let mut b = before.clone();
    name(&mut b);
    name(&mut after);
    assert_eq!(b, after);
}

/// The paragraphs and the trigger as LibreOffice 25 writes them (paragraphs named by `xml:id`
/// and `text:id`, the trigger on each click as `idN.click+0s`).
#[test]
fn libreoffice_paragraph_builds_and_triggers_are_read() {
    let odp = from_pptx(&builds()).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&odp.bytes)).unwrap();
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let n = f.name().unwrap().to_string();
        let mut b = vec![];
        std::io::Read::read_to_end(&mut f, &mut b).unwrap();
        if n == "content.xml" {
            let s = String::from_utf8(b).unwrap();
            // LibreOffice's own numbering of the paragraphs and shapes.
            let s = s.replace("id2_3p", "para").replace("id2_", "shape").replace(".click\"", ".click+0s\"");
            b = s.into_bytes();
        }
        w.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut w, &b).unwrap();
    }
    let odp2 = w.finish().unwrap().into_inner();
    let rows = built_rows(to_pptx(&odp2).unwrap().bytes);
    assert_eq!(rows.iter().map(|r| (r.2, r.3.is_some())).collect::<Vec<_>>(), [(Some(0), false), (Some(1), false), (Some(2), false), (None, true), (None, true)]);
}

/// Prints the effects of slide 2 of `$ODP_IN` (a file saved by LibreOffice), for checks by hand.
#[test]
#[ignore]
fn effects_of_a_file() {
    let Ok(f) = std::env::var("ODP_IN") else { return };
    let c = to_pptx(&std::fs::read(f).unwrap()).unwrap();
    println!("{:?} {:?}", built_rows(c.bytes), c.warnings);
}

fn wav() -> Vec<u8> {
    let mut w = b"RIFF\x64\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x40\0\0\0".to_vec();
    w.extend([128; 64]);
    w
}
fn dump(name: &str, b: &[u8]) {
    if let Ok(d) = std::env::var("ODF_VOLCAR") {
        let _ = std::fs::write(std::path::Path::new(&d).join(name), b);
    }
}

#[test]
fn the_whole_catalogue_survives_odp_both_ways() {
    use presentation::anim::presets as p;
    let mut all: Vec<(Effect, bool)> = vec![];
    for x in p::IN_OUTS {
        let first = p::first_choice(p::in_out(x.0, 0));
        for output in [false, true] {
            all.push((first, output));
            all.extend(p::choices(first).iter().map(|c| (p::with_choice(first, c.0), output)));
        }
    }
    for x in p::EMPHASES {
        let first = p::first_choice(p::emphasis(x.0, 0));
        all.push((first, false));
        all.extend(p::choices(first).iter().map(|c| (p::with_choice(first, c.0), false)));
    }
    all.extend(p::COLOURS.iter().map(|c| (Effect::Color(c.0, 0x12AB34), false)));
    all.extend(p::LINES_OUT.iter().map(|l| (Effect::MotionPath(l.2 .0, l.2 .1), false)));
    all.extend(p::PATHS.iter().map(|x| (Effect::Path(x.0), false)));
    let mut e = Editor::blank();
    for (x, output) in &all {
        let id = e.insert_shape(0, 0, [100., 100., 80., 60.]).unwrap();
        e.set_effect(0, &[id], Some((*x, *output))).unwrap();
    }
    let pptx = e.bytes().unwrap();
    let before = rows(pptx.clone());
    assert_eq!(before.iter().map(|r| (r.0.unwrap(), r.1)).collect::<Vec<_>>(), all);
    let odp = from_pptx(&pptx).unwrap();
    dump("catalogue.pptx", &pptx);
    dump("catalogue.odp", &odp.bytes);
    assert!(odp.warnings.is_empty(), "{:?}", odp.warnings);
    let back = to_pptx(&odp.bytes).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    for (a, b) in before.iter().zip(rows(back.bytes)) {
        assert_eq!(*a, b);
    }
}

#[test]
fn options_drawn_paths_and_sounds_survive_odp_both_ways() {
    use presentation::anim::options::{Options, Repeat, TextBy};
    let same = Options { gap: 10, ..Default::default() };
    let options = [
        Options { repeat: Repeat::Times(3000), auto_reverse: true, ..same },
        Options { repeat: Repeat::UntilClick, smooth_start: true, ..same },
        Options { repeat: Repeat::UntilSlideEnd, smooth_end: true, rewind: true, ..same },
        Options { text: TextBy::Letter, gap: 20, ..Default::default() },
        Options { text: TextBy::Word, gap: 50, ..Default::default() },
    ];
    let mut e = Editor::blank();
    for o in &options {
        let id = e.insert_shape(0, 0, [100., 100., 80., 60.]).unwrap();
        let z = e.text_end(0, 0);
        e.write(0, id, 0, z, z, "uno dos", &[]).unwrap();
        e.set_effect(0, &[id], Some((Effect::Fade, false))).unwrap();
        let k = e.animation_list(0).len() - 1;
        e.set_animation_options(0, k, o).unwrap();
    }
    let id = e.insert_shape(0, 0, [100., 100., 80., 60.]).unwrap();
    e.add_drawn_path(0, id, &[(0., 0.), (0.1, 0.05), (0.2, 0.), (0.3, 0.2)]).unwrap();
    e.set_animation_sound(0, 1, Some((wav(), "un golpe & más.wav".into()))).unwrap();
    e.set_animation_start(0, 1, Start::AfterPrevious).unwrap();
    let pptx = e.bytes().unwrap();
    let path = |b: &[u8]| {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).unwrap();
        let mut s = String::new();
        std::io::Read::read_to_string(&mut z.by_name("ppt/slides/slide1.xml").unwrap(), &mut s).unwrap();
        s.split("path=\"").nth(1).unwrap().split('"').next().unwrap().to_string()
    };
    let odp = from_pptx(&pptx).unwrap();
    dump("options.pptx", &pptx);
    dump("options.odp", &odp.bytes);
    assert!(odp.warnings.is_empty(), "{:?}", odp.warnings);
    let back = to_pptx(&odp.bytes).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    assert_eq!(path(&pptx), path(&back.bytes));
    let mut f = Editor::new(back.bytes).unwrap();
    let l = f.animation_list(0);
    for (x, o) in l.iter().zip(&options) {
        assert_eq!(x.options, *o);
    }
    assert_eq!((l[5].effect, l[1].start), (Some(Effect::Path(0)), Start::AfterPrevious));
    let (rel, name) = l[1].sound.clone().unwrap();
    assert_eq!(name, "un_golpe___mas.wav");
    assert_eq!(f.sound(0, &rel).unwrap(), wav());
}

#[test]
fn every_transition_survives_odp_with_its_length_and_sound() {
    use presentation::transition::{Kind, Transition, KINDS};
    let mut all = vec![];
    for (kind, _) in KINDS {
        let ways = kind.directions();
        all.extend(ways.iter().map(|w| Transition { kind, dir: w.0, ms: 1300 }));
        if let Kind::Wheel(_) = kind {
            all.extend([1, 2, 3, 4, 8].map(|n| Transition { kind: Kind::Wheel(n), dir: Direction::Left, ms: 750 }));
        } else if ways.is_empty() && kind != Kind::Nothing {
            all.push(Transition { kind, dir: Direction::Left, ms: 500 });
        }
    }
    let mut e = Editor::blank();
    for (k, t) in all.iter().enumerate() {
        if k > 0 {
            assert_eq!(e.new_slide(Some(k - 1), 1).unwrap(), k);
        }
        e.set_transition(k, *t).unwrap();
    }
    e.set_transition_sound(&[2], Some((wav(), "in.wav".into()))).unwrap();
    let pptx = e.bytes().unwrap();
    dump("transitions.pptx", &pptx);
    let odp = from_pptx(&pptx).unwrap();
    dump("transitions.odp", &odp.bytes);
    let mut f = Editor::new(to_pptx(&odp.bytes).unwrap().bytes).unwrap();
    for (k, t) in all.iter().enumerate() {
        assert_eq!(f.transition(k), *t, "{k}");
    }
    let (rel, name) = f.transition_sound(2).unwrap();
    assert_eq!((name.as_str(), f.sound(2, &rel)), ("in.wav", Some(wav())));
}

#[test]
fn effects_of_a_shape_of_a_group_survive_odp() {
    let mut e = Editor::blank();
    let (a, b) = ([100., 100., 80., 40.], [260., 180., 60., 90.]);
    let (x, y) = (e.insert_shape(0, 0, a).unwrap(), e.insert_shape(0, 2, b).unwrap());
    let g = e.group_shapes(0, &[(x, a), (y, b)]).unwrap();
    e.enter_group(0, g).unwrap();
    e.set_effect(0, &[y], Some((Effect::Fade, false))).unwrap();
    e.leave_groups();
    let odp = from_pptx(&e.bytes().unwrap()).unwrap();
    let mut e = Editor::new(to_pptx(&odp.bytes).unwrap().bytes).unwrap();
    let v = e.draw_every(0, &mut render::Fonts::default()).unwrap().1;
    let l = e.animation_list(0);
    assert!(l.len() == 1 && l[0].effect == Some(Effect::Fade));
    let f = v.iter().find(|f| Some(f.id) == l[0].shape).unwrap();
    assert!(f.within.is_some() && (f.bbox[0] - 260.).abs() < 0.2, "{:?}", f.bbox);
}

type Afters = Vec<Option<presentation::anim::options::After>>;
fn afters(pptx: Vec<u8>) -> Afters {
    Editor::new(pptx).unwrap().animation_list(0).into_iter().map(|x| x.options.after).collect()
}
fn content(odp: &[u8]) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(odp)).unwrap();
    let mut s = String::new();
    std::io::Read::read_to_string(&mut z.by_name("content.xml").unwrap(), &mut s).unwrap();
    s
}

#[test]
fn what_comes_after_an_effect_survives_odp() {
    use presentation::anim::options::{After, Options};
    let mut e = Editor::new(animated()).unwrap();
    let list = e.animation_list(0);
    let dim = Some(After { dim: Some(0xFF8000), next: true });
    let (hide, later) = (Some(After { dim: None, next: false }), Some(After { dim: None, next: true }));
    for (k, after) in [(0, dim), (1, hide), (2, later), (3, dim), (12, later)] {
        e.set_animation_options(0, k, &Options { after, ..list[k].options }).unwrap();
    }
    let pptx = e.bytes().unwrap();
    let (before, was) = (afters(pptx.clone()), rows(pptx.clone()));
    assert_eq!(before.iter().flatten().count(), 5);
    let odp = from_pptx(&pptx).unwrap();
    if let Ok(d) = std::env::var("ODF_VOLCAR") {
        let _ = std::fs::write(std::path::Path::new(&d).join("after.odp"), &odp.bytes);
    }
    assert!(!odp.warnings.iter().any(|a| a.contains("animaciones")), "{:?}", odp.warnings);
    // As LibreOffice says it: next to the effect they name, those of the next click at its start,
    // and one more click for the last one.
    let s = content(&odp.bytes);
    assert_eq!(s.matches("presentation:master-element=").count(), 5);
    assert_eq!(s.matches("smil:attributeName=\"dim\"").count(), 2);
    let last = s.rfind("<anim:par smil:begin=\"next\"").unwrap();
    assert!(s[last..].starts_with("<anim:par smil:begin=\"next\" smil:fill=\"hold\"><anim:par smil:begin=\"0s\" smil:fill=\"hold\"><anim:set "), "{}", &s[last..]);
    let back = to_pptx(&odp.bytes).unwrap();
    assert!(!back.warnings.iter().any(|a| a.contains("animaciones")), "{:?}", back.warnings);
    assert_eq!((afters(back.bytes.clone()), rows(back.bytes)), (before, was));
}

/// A file with one of its parts changed.
fn with_part(b: &[u8], part: &str, change: &dyn Fn(String) -> String) -> Vec<u8> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).unwrap();
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let n = f.name().unwrap().to_string();
        let mut b = vec![];
        std::io::Read::read_to_end(&mut f, &mut b).unwrap();
        if n == part {
            b = change(String::from_utf8(b).unwrap()).into_bytes();
        }
        w.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut w, &b).unwrap();
    }
    w.finish().unwrap().into_inner()
}

/// An exit that does not say it is one is not taken for what comes after an effect.
#[test]
fn an_exit_without_a_class_is_kept() {
    let mut e = Editor::blank();
    for x in [Effect::Appear, Effect::Fade] {
        let id = e.insert_shape(0, 0, [20., 60., 80., 60.]).unwrap();
        e.set_effect(0, &[id], Some((x, true))).unwrap();
    }
    let odp = from_pptx(&e.bytes().unwrap()).unwrap();
    let odp = with_part(&odp.bytes, "content.xml", &|s| {
        let mut s = s.replace(" presentation:preset-class=\"exit\"", "");
        // The hidden ones do not say when.
        for k in s.match_indices("smil:to=\"hidden\"").map(|x| x.0).collect::<Vec<_>>().into_iter().rev() {
            let i = s[..k].rfind("<anim:set").unwrap();
            let tag = without_begin(&s[i..k]);
            s.replace_range(i..k, &tag);
        }
        s
    });
    let back = to_pptx(&odp).unwrap();
    assert_eq!(rows(back.bytes.clone()).iter().map(|r| r.1).collect::<Vec<_>>(), [true, true]);
    assert_eq!(afters(back.bytes), [None, None]);
}
/// A tag without its `smil:begin`.
fn without_begin(t: &str) -> String {
    let Some(i) = t.find(" smil:begin=\"") else { return t.into() };
    let end = i + 13 + t[i + 13..].find('"').unwrap() + 1;
    format!("{}{}", &t[..i], &t[end..])
}

/// ODF dims with the next click and not before: it is said.
#[test]
fn dimming_at_the_end_becomes_the_next_click_with_a_warning() {
    use presentation::anim::options::{After, Options};
    let mut e = Editor::blank();
    let id = e.insert_shape(0, 0, [20., 60., 80., 60.]).unwrap();
    e.set_effect(0, &[id], Some((Effect::Fade, false))).unwrap();
    for next in [true, false] {
        let o = Options { after: Some(After { dim: Some(0x808080), next }), ..Options::default() };
        e.set_animation_options(0, 0, &o).unwrap();
        assert_eq!(from_pptx(&e.bytes().unwrap()).unwrap().warnings.len(), !next as usize);
    }
}

#[test]
fn what_comes_after_an_effect_inside_it_is_read() {
    // LibreOffice puts them inside the effect in what it converts from PowerPoint.
    let odp = from_pptx(&animated()).unwrap();
    let odp = with_part(&odp.bytes, "content.xml", &|s| {
        let inside = ["<anim:animateColor smil:dur=\"0.001s\" smil:attributeName=\"dim\" smil:to=\"#112233\"/>", "<anim:set smil:begin=\"id3.end+0s\" smil:attributeName=\"visibility\" smil:to=\"hidden\"/>", "<anim:set smil:dur=\"0.001s\" smil:attributeName=\"visibility\" smil:to=\"hidden\"/>"];
        let mut parts = s.splitn(4, "smil:to=\"visible\"/>").map(String::from).collect::<Vec<_>>();
        for (p, x) in parts[1..].iter_mut().zip(inside) {
            p.insert_str(0, x);
        }
        parts.join("smil:to=\"visible\"/>")
    });
    let v = afters(to_pptx(&odp).unwrap().bytes);
    let v: Vec<_> = v.into_iter().take(4).map(|a| a.map(|a| (a.dim, a.next))).collect();
    assert_eq!(v, [Some((Some(0x112233), true)), Some((None, false)), Some((None, true)), None]);
}

/// PowerPoint says how big a shape gets and LibreOffice how much bigger: 150 % is 0.5 more.
#[test]
fn a_shape_grows_as_much_in_libreoffice() {
    use super::super::draw_tests::{part, saved_by};
    let mut e = Editor::blank();
    let x = e.insert_shape(0, 0, [100., 100., 80., 40.]).unwrap();
    e.set_effect(0, &[x], Some((Effect::Emphasis(6, 150), false))).unwrap();
    let odp = from_pptx(&e.bytes().unwrap()).unwrap().bytes;
    let now = "smil:by=\"0.5,0.5\" ro:by=\"more\"";
    assert!(part(&odp, "content.xml").contains(now), "{}", part(&odp, "content.xml"));
    let lo = "LibreOffice/26.8.3.1$Linux_X86_64 LibreOffice_project/680$Build-1";
    for (by, who, big) in [(now, "RustyOffice/9", 150_000), ("smil:by=\"0.5,0.5\"", lo, 150_000), ("smil:by=\"1.5,1.5\"", lo, 250_000), ("smil:by=\"1.5,1.5\"", "RustyOffice/0.6.2", 150_000)] {
        let slide = part(&to_pptx(&saved_by(&odp, who, now, by)).unwrap().bytes, "ppt/slides/slide1.xml");
        assert!(slide.contains(&format!("<p:by x=\"{big}\" y=\"{big}\"/>")), "{by} {who}: {slide}");
    }
}

#[test]
fn letters_grow_in_times_and_in_per_cent() {
    use super::{pptx_value, value};
    for (pptx, odp) in [("1.5", "150%"), ("0.25", "25%"), ("28", "28pt")] {
        assert_eq!((value("font-size", pptx).as_str(), pptx_value("font-size", odp).as_str()), (odp, pptx));
    }
}
