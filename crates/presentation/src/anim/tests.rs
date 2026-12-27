use super::filter::Filter;
use super::formula::{Formula, Vars};
use super::options::{Options, Repeat, TextBy};
use super::path::Path;
use super::play::{State, Timeline};
use super::presets::{self, *};
use crate::animation::{add, effects, Effect, Start};
use crate::animation_pane as pane;
use crate::transition::Direction;
use ooxml::tree::Tree;

const SLIDE: &str = r#"<p:sld xmlns:p="p" xmlns:a="a"><p:cSld><p:spTree><p:nvGrpSpPr/><p:grpSpPr/><p:sp><p:nvSpPr><p:cNvPr id="2" name="a"/></p:nvSpPr><p:txBody><a:p><a:r><a:t>uno dos tres</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="b"/></p:nvSpPr></p:sp></p:spTree></p:cSld></p:sld>"#;

fn slide() -> (Tree, Vec<u32>) {
    let a = Tree::read(SLIDE.as_bytes()).unwrap();
    let ids = a.root.child("cSld").unwrap().child("spTree").unwrap().elems().filter(|e| e.is("sp")).map(|e| e.id).collect();
    (a, ids)
}
/// Every effect the editor can write.
fn catalogue() -> Vec<(Effect, bool)> {
    let mut v = vec![];
    for (id, _, _, subs) in IN_OUTS {
        for s in subs.iter().map(|s| s.0).chain(subs.is_empty().then_some(if *id == 53 { 16 } else { 0 })) {
            v.extend([(in_out(*id, s), false), (in_out(*id, s), true)]);
        }
    }
    for (id, _, subs) in EMPHASES {
        v.extend(subs.iter().map(|s| s.0).chain(subs.is_empty().then_some(0)).map(|s| (emphasis(*id, s), false)));
    }
    v.extend(COLOURS.iter().map(|c| (Effect::Color(c.0, 0x12AB34), false)));
    v.extend(LINES_OUT.iter().map(|l| (Effect::MotionPath(l.2 .0, l.2 .1), false)));
    v.extend(PATHS.iter().map(|p| (Effect::Path(p.0), false)));
    v
}
fn timeline(a: &Tree, k: usize) -> Timeline {
    let node = effects(&a.root).into_iter().flatten().nth(k).unwrap().node;
    let hex = |e: &ooxml::tree::Elem| u32::from_str_radix(&e.child("srgbClr")?.attr("val")?, 16).ok();
    Timeline::read(a.root.find(node).unwrap(), &hex)
}
fn at_rest() -> State {
    State::at([384., 216., 192., 108.], 960., 540.)
}
fn after(t: &Timeline, ms: f32) -> State {
    let mut s = at_rest();
    t.apply(ms, 0, 1, &mut s);
    s
}

#[test]
fn the_whole_catalogue_reads_back_and_plays() {
    for (e, out) in catalogue() {
        let (mut a, ids) = slide();
        add(&mut a, &[ids[0]], e, out).unwrap();
        // Written and read again.
        let a = Tree::read(&a.write()).unwrap();
        let p = effects(&a.root);
        assert_eq!((p[0][0].effect, p[0][0].output), (e, out));
        assert!(presets::name(e, out).is_some(), "{e:?} has no name");
        assert!(choices(e).is_empty() || choices(e).iter().any(|c| c.0 == choice(e)), "{e:?}");
        let t = timeline(&a, 0);
        let len = t.length(1).unwrap();
        assert!((1. ..=6000.).contains(&len), "{e:?} {len}");
        let (first, last) = (after(&t, 0.), after(&t, f32::INFINITY));
        // Bold only for a moment, a little later.
        let half = after(&t, len * if e == Effect::Emphasis(10, 0) { 0.55 } else { 0.45 });
        for s in [first, half, last] {
            assert!([s.x, s.y, s.w, s.h, s.rot, s.opacity].iter().all(|v| v.is_finite()), "{e:?} {s:?}");
        }
        if e.emphasis() {
            assert!(last.visible, "{e:?}");
            assert!(half != at_rest(), "{e:?} does nothing");
            continue;
        }
        assert_eq!(last.visible, !out, "{e:?}");
        assert!(out || !after(&t, -1.).visible, "{e:?}");
        if e == Effect::Appear {
            continue;
        }
        // An entrance ends at rest and an exit begins there; in the middle it is another thing.
        let rest = if out { first } else { last };
        if !matches!(e, Effect::InOut(28, _)) {
            let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
            let r = at_rest();
            assert!(near(rest.x, r.x) && near(rest.y, r.y) && near(rest.w, r.w) && near(rest.h, r.h) && near(rest.rot % 360., 0.) && near(rest.opacity, 1.), "{e:?} out={out} {rest:?}");
        }
        assert!(half != at_rest(), "{e:?} does nothing");
    }
}

#[test]
fn masks_go_from_nothing_to_everything() {
    let all = ["wipe(left)", "wipe(right)", "wipe(up)", "wipe(down)", "blinds(horizontal)", "blinds(vertical)", "checkerboard(across)", "checkerboard(down)", "box(in)", "box(out)", "circle(in)", "circle(out)", "diamond(in)", "diamond(out)", "plus(in)", "plus(out)", "randombar(horizontal)", "randombar(vertical)", "barn(inHorizontal)", "barn(outHorizontal)", "barn(inVertical)", "barn(outVertical)", "strips(downRight)", "strips(downLeft)", "strips(upRight)", "strips(upLeft)", "wedge", "wheel(1)", "wheel(3)", "wheel(8)", "dissolve"];
    let mut v = vec![];
    let filters: Vec<Filter> = all.iter().map(|f| Filter::parse(f)).chain([Filter::Comb(true), Filter::Comb(false)]).collect();
    for f in filters {
        assert_ne!(f, Filter::Fade);
        let (w, h) = (640, 360);
        let mut area = |k: f32, out: bool| {
            let mut n = 0;
            for y in 0..h {
                f.runs(w, h, y, k, out, &mut v);
                assert!(v.iter().all(|r| r.0 < r.1 && r.1 <= w) && v.windows(2).all(|p| p[0].1 <= p[1].0), "{f:?} {v:?}");
                n += v.iter().map(|r| r.1 - r.0).sum::<usize>();
            }
            n as f32 / (w * h) as f32
        };
        assert_eq!((area(0., false), area(1., false), area(0., true), area(1., true)), (0., 1., 1., 0.), "{f:?}");
        let mut last = 0.;
        for k in 1..20 {
            let k = k as f32 / 20.;
            let n = area(k, false);
            assert!(n >= last - 0.02, "{f:?} goes back at {k}: {last} {n}");
            assert!((area(k, true) + n - 1.).abs() < 1e-4, "{f:?}: the two halves are not the whole");
            last = n;
        }
        assert!(area(0.5, false) > 0.1 && area(0.5, false) < 0.9, "{f:?} {}", area(0.5, false));
        // Any size, also silly ones.
        for (w, h) in [(0, 0), (1, 1), (3, 900), (900, 2)] {
            (0..h).for_each(|y| f.runs(w, h, y, 0.4, false, &mut v));
        }
    }
}

#[test]
fn wheel_starts_at_the_top_and_goes_clockwise() {
    let mut v = vec![];
    // A quarter: only the top right corner.
    Filter::Wheel(1).runs(100, 100, 10, 0.25, false, &mut v);
    assert_eq!(v, [(50, 100)]);
    Filter::Wheel(1).runs(100, 100, 90, 0.25, false, &mut v);
    assert!(v.is_empty());
    Filter::Wheel(1).runs(100, 100, 90, 0.5, false, &mut v);
    assert_eq!(v, [(50, 100)]);
    // The wedge opens to both sides.
    Filter::Wedge.runs(100, 100, 10, 0.5, false, &mut v);
    assert_eq!(v, [(0, 100)]);
    Filter::Wedge.runs(100, 100, 90, 0.5, false, &mut v);
    assert!(v.is_empty());
}

#[test]
fn formulas() {
    let v = Vars { x: 0.5, y: 0.25, w: 0.2, h: 0.1, t: 0.5 };
    for (s, r) in [("0-#ppt_w/2", -0.1), ("1+#ppt_h/2", 1.05), ("#ppt_x+(cos(-2*pi*(1-$)))", -0.5), ("(-#ppt_w*0.10)", -0.02), ("2^3^1", 8.), ("max(1,min(4,2))", 2.), ("#ppt_w+.3", 0.5), ("1e-1*2", 0.2), ("-2^2", -4.)] {
        assert!((Formula::parse(s).unwrap_or_else(|| panic!("{s}")).eval(&v) - r).abs() < 1e-5, "{s}");
    }
    let deep = "(".repeat(3000) + "1";
    let signs = "-".repeat(3000) + "1";
    for s in ["", "1+", "foo(1)", "#ppt_z", "(1", "1)", "min(1)", "1 2", "'", "1..2", &deep, &signs] {
        assert!(Formula::parse(s).is_none(), "{s}");
    }
    assert_eq!(Formula::parse("1/0").unwrap().eval(&v), 0.);
}

#[test]
fn paths() {
    let p = Path::parse("M 0 0 L 0.3 0 L 0.3 0.1 E").unwrap();
    assert_eq!(p.at(0.), (0., 0.));
    assert_eq!(p.at(1.), (0.3, 0.1));
    assert!((p.at(0.75).0 - 0.3).abs() < 1e-5 && p.at(0.75).1.abs() < 1e-5, "by length, not by piece");
    let c = Path::parse("m0,0c0.1,0,0.1,0.1,0,0.1z").unwrap();
    assert_eq!(c.at(1.), (0., 0.));
    for s in ["", "E", "M 0 0 E", "M 0", "hola", "M nan 1 L inf 2", "C 1 2 3"] {
        if let Some(p) = Path::parse(s) {
            assert!(p.at(0.5).0.is_finite());
        }
    }
    let long = format!("M 0 0 {}", "C 1 1 2 2 3 3 ".repeat(100_000));
    assert!(Path::parse(&long).unwrap().points.len() < 21_000);
    // Drawn by hand: it starts where the shape is.
    let d = super::path::drawn(&[(0.5, 0.5), (0.6, 0.5), (0.6, 0.75)]).unwrap();
    assert_eq!(d, "M 0 0 L 0.1 0 L 0.1 0.25 E");
    assert!(super::path::drawn(&[(0.5, 0.5)]).is_none());
}

#[test]
fn options_are_written_and_taken_back() {
    let (mut a, ids) = slide();
    add(&mut a, &[ids[0]], Effect::Fade, false).unwrap();
    add(&mut a, &[ids[1]], Effect::Pulse, false).unwrap();
    pane::set_start(&mut a, 1, Start::AfterPrevious).unwrap();
    let none = pane::list(&a.root)[0].options;
    let o = Options { repeat: Repeat::Times(2000), auto_reverse: true, smooth_start: true, text: TextBy::Word, gap: 20, ..none };
    pane::set_options(&mut a, 0, &o).unwrap();
    assert_eq!(pane::list(&a.root)[0].options, o);
    let x = String::from_utf8(a.write()).unwrap();
    assert!(x.contains("<p:iterate type=\"wd\"><p:tmPct val=\"20000\"/></p:iterate><p:childTnLst>") && x.contains("autoRev=\"1\""), "{x}");
    // Three words, a fifth of the time apart, there and back, twice.
    assert_eq!(effects(&a.root)[0][1].ini_ms, (500 + 2 * 100) * 2 * 2);
    let t = timeline(&a, 0);
    assert_eq!(t.length(3), Some(2800.));
    let see = |item: usize, ms: f32| {
        let mut s = at_rest();
        t.apply(ms, item, 3, &mut s);
        (s.visible, s.opacity)
    };
    assert!(see(0, 100.).0 && !see(2, 100.).0);
    assert!(see(0, 300.).1 > see(1, 300.).1 && see(1, 300.).1 > see(2, 300.).1);
    // And as it was.
    pane::set_options(&mut a, 0, &none).unwrap();
    assert_eq!(pane::list(&a.root)[0].options, none);
    assert_eq!(effects(&a.root)[0][1].ini_ms, 500);
    assert!(!String::from_utf8(a.write()).unwrap().contains("iterate"));
    // Until the next click, and until the end.
    for r in [Repeat::UntilClick, Repeat::UntilSlideEnd, Repeat::Times(3000), Repeat::Once] {
        pane::set_options(&mut a, 1, &Options { repeat: r, rewind: true, ..none }).unwrap();
        let l = &pane::list(&a.root)[1];
        assert!(l.options.repeat == r && l.options.rewind);
        assert_eq!(timeline(&a, 1).length(1).is_none(), matches!(r, Repeat::UntilClick | Repeat::UntilSlideEnd));
    }
    // Another effect keeps them.
    pane::set_effect(&mut a, 1, Effect::Rotate, false).unwrap();
    assert!(pane::list(&a.root)[1].options.rewind);
}

#[test]
fn timing_of_each_kind() {
    let (mut a, ids) = slide();
    add(&mut a, &[ids[0]], Effect::MotionPath(250, 0), false).unwrap();
    let t = timeline(&a, 0);
    // Smooth ends: slower at the start than in the middle, and halfway at half time.
    let x = |ms: f32| after(&t, ms).x - 0.5;
    assert!(x(200.) < 0.02 && (x(1000.) - 0.125).abs() < 1e-3 && (x(9000.) - 0.25).abs() < 1e-5, "{} {}", x(200.), x(1000.));
    add(&mut a, &[ids[1]], Effect::Color(1, 0xFF0000), false).unwrap();
    let t = timeline(&a, 1);
    assert_eq!(t.tints, [(super::play::Part::Fill, super::play::Recolor::To(0xFF0000))]);
    assert!((after(&t, 1000.).tint - 0.5).abs() < 0.01);
    add(&mut a, &[ids[0]], Effect::FlyIn(Direction::Left), false).unwrap();
    let t = timeline(&a, 2);
    assert!((after(&t, 0.).x + 0.1).abs() < 1e-5 && (after(&t, 250.).x - 0.2).abs() < 1e-3);
    // Hidden before its turn.
    assert!(!after(&t, -5.).visible);
    // The path drawn by hand takes the place of the preset one.
    pane::set_path(&mut a, 0, "M 0 0 L 0.1 0 L 0.1 0.25 E").unwrap();
    assert_eq!(pane::list(&a.root)[0].effect, Some(Effect::Path(0)));
    assert!(pane::set_path(&mut a, 1, "M 0 0 L 1 1").is_err());
}

#[test]
fn colours_by_hue() {
    use super::play::Recolor;
    assert_eq!(Recolor::Hsl(1. / 3., 0., 0.).apply(0xFF0000), 0x00FF00);
    assert_eq!(Recolor::Hsl(0., -1., 0.).apply(0x8040C0), 0x808080);
    assert_eq!(Recolor::Hsl(0., 0., 1.).apply(0x123456), 0xFFFFFF);
}

#[test]
fn what_becomes_of_a_shape_after_its_effect() {
    use super::options::After;
    use crate::animation::{visible, THEME};
    let (mut a, ids) = slide();
    add(&mut a, &[ids[0]], Effect::Fade, false).unwrap();
    add(&mut a, &[ids[1]], Effect::Pulse, false).unwrap();
    let none = pane::list(&a.root)[0].options;
    let set = |a: &mut Tree, k: usize, after: Option<After>| {
        pane::set_options(a, k, &Options { after, ..none }).unwrap();
        assert_eq!(pane::list(&a.root)[k].options.after, after);
    };
    // Hidden when it ends: the click after it no longer sees it.
    set(&mut a, 0, Some(After { dim: None, next: false }));
    let x = String::from_utf8(a.write()).unwrap();
    assert!(x.contains("masterRel=\"sameClick\" afterEffect=\"1\"><p:stCondLst><p:cond evt=\"end\"") && x.contains("<p:strVal val=\"hidden\"/>"), "{x}");
    let steps = effects(&a.root);
    assert!(!visible(&steps, ids[0], 1));
    let t = timeline(&a, 0);
    assert!(after(&t, 499.).visible && !after(&t, 501.).visible && !after(&t, f32::INFINITY).visible);
    // With the next click.
    set(&mut a, 0, Some(After { dim: None, next: true }));
    let steps = effects(&a.root);
    assert_eq!([0, 1, 2].map(|k| visible(&steps, ids[0], k)), [false, true, false]);
    assert!(after(&timeline(&a, 0), f32::INFINITY).visible);
    // An emphasis hides what was there from the start.
    set(&mut a, 1, Some(After { dim: None, next: false }));
    let steps = effects(&a.root);
    assert_eq!([0, 1, 2].map(|k| visible(&steps, ids[1], k)), [true, true, false]);
    // In a colour, which stays with another effect; the length of the effect does not change.
    set(&mut a, 0, Some(After { dim: Some(0x336699), next: true }));
    pane::set_effect(&mut a, 0, Effect::Zoom, false).unwrap();
    let l = pane::list(&a.root);
    assert_eq!((l[0].options.after, l[0].dur_ms), (Some(After { dim: Some(0x336699), next: true }), 500));
    assert_eq!(timeline(&a, 0).after, Some((true, Some(0x336699))));
    // One of the theme is not lost by changing something else.
    let x = String::from_utf8(a.write()).unwrap().replace("<a:srgbClr xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" val=\"336699\"/>", "<a:schemeClr val=\"accent2\"/>");
    let mut a = Tree::read(x.as_bytes()).unwrap();
    assert_eq!(pane::list(&a.root)[0].options.after, Some(After { dim: Some(THEME), next: true }));
    pane::set_effect(&mut a, 0, Effect::Fade, false).unwrap();
    let now = pane::list(&a.root)[0].options;
    pane::set_options(&mut a, 0, &Options { rewind: true, ..now }).unwrap();
    let x = String::from_utf8(a.write()).unwrap();
    assert_eq!((x.matches("accent2").count(), x.matches("ppt_c").count()), (1, 1), "{x}");
    // And away with it.
    set(&mut a, 0, None);
    set(&mut a, 1, None);
    assert!(!String::from_utf8(a.write()).unwrap().contains("subTnLst"));
}
