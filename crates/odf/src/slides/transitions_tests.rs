//! Every transition LibreOffice has, through PPTX and back.
use super::{from_pptx, to_pptx};
use super::draw_tests::part;
use super::tests::relayout;
use presentation::edit::Editor;
use presentation::transition::{Direction, Kind, Transition};

const SLIDE: &str = "ppt/slides/slide1.xml";
/// The transitions of LibreOffice (type, subtype, direction and colour) with what they are in PPTX.
const TRANSITIONS: [(&str, &str); 16] = [
    ("smil:type=\"slideWipe\" smil:subtype=\"fromRight\" smil:direction=\"reverse\"", "<p:pull dir=\"l\"/>"),
    ("smil:type=\"slideWipe\" smil:subtype=\"fromTop\" smil:direction=\"reverse\"", "<p:pull dir=\"d\"/>"),
    ("smil:type=\"slideWipe\" smil:subtype=\"fromTopRight\" smil:direction=\"reverse\"", "<p:pull dir=\"ld\"/>"),
    ("smil:type=\"irisWipe\" smil:subtype=\"rectangle\"", "<p:zoom/>"),
    ("smil:type=\"irisWipe\" smil:subtype=\"rectangle\" smil:direction=\"reverse\"", "<p:zoom dir=\"in\"/>"),
    ("smil:type=\"barWipe\" smil:subtype=\"fadeOverColor\"", "<p:cut thruBlk=\"1\"/>"),
    ("smil:type=\"random\"", "<p:random/>"),
    // Without one of their own in PPTX: the nearest.
    ("smil:type=\"ellipseWipe\" smil:subtype=\"vertical\"", "<p:circle/>"),
    ("smil:type=\"clockWipe\" smil:subtype=\"clockwiseTwelve\" smil:direction=\"reverse\"", "<p:wheel spokes=\"1\"/>"),
    ("smil:type=\"spiralWipe\" smil:subtype=\"topLeftClockwise\"", "<p:fade/>"),
    ("smil:type=\"snakeWipe\" smil:subtype=\"topLeftVertical\" smil:direction=\"reverse\"", "<p:fade/>"),
    // Those that came with later versions of PowerPoint.
    ("smil:type=\"fade\" smil:subtype=\"fadeOverColor\" smil:fadeColor=\"#ffffff\"", "<p14:flash/>"),
    ("smil:type=\"miscShapeWipe\" smil:subtype=\"vertical\"", "<p14:vortex/>"),
    ("smil:type=\"miscShapeWipe\" smil:subtype=\"cornersIn\"", "<p14:prism isInverted=\"1\"/>"),
    ("smil:type=\"miscShapeWipe\" smil:subtype=\"cornersOut\"", "<p14:prism/>"),
    ("smil:type=\"miscShapeWipe\" smil:subtype=\"leftToRight\"", "<p15:prstTrans prst=\"fallOver\"/>"),
];
/// A presentation with a slide that comes in at random, half a second long.
fn random() -> Vec<u8> {
    let mut e = Editor::blank();
    e.set_transition(0, Transition { kind: Kind::Random, dir: Direction::Left, ms: 500 }).unwrap();
    e.bytes().unwrap()
}
fn changed(b: &[u8], name: &str, from: &str, to: &str) -> Vec<u8> {
    relayout(b, &|n, t| {
        assert!(n != name || t.contains(from), "{t}");
        if n == name { t.replace(from, to) } else { t }
    })
}
/// The same in ODP, coming in with that transition.
fn comes_in(smil: &str) -> Vec<u8> {
    changed(&from_pptx(&random()).unwrap().bytes, "content.xml", "smil:type=\"random\"", smil)
}

#[test]
fn a_transition_is_the_same_after_saving() {
    for (smil, pptx) in TRANSITIONS {
        let mid = to_pptx(&comes_in(smil)).unwrap().bytes;
        let slide = part(&mid, SLIDE);
        assert!(slide.contains(pptx), "{smil}: {slide}");
        let back = from_pptx(&mid).unwrap().bytes;
        let content = part(&back, "content.xml");
        // In the style of the page and in its animation.
        assert_eq!(content.matches(smil).count(), 2, "{smil}: {content}");
        assert_eq!(content.contains("reverse"), smil.contains("reverse"), "{smil}");
    }
}

#[test]
fn a_transition_chosen_afterwards_replaces_the_kept_one() {
    let mid = to_pptx(&comes_in(TRANSITIONS[8].0)).unwrap().bytes;
    let other = changed(&mid, SLIDE, "<p:wheel spokes=\"1\"/>", "<p:wheel spokes=\"4\"/>");
    let back = from_pptx(&other).unwrap().bytes;
    let content = part(&back, "content.xml");
    assert!(content.contains("fourBlade") && !content.contains("clockWipe"), "{content}");
}

/// What the schema says when an attribute is missing.
#[test]
fn transitions_without_attributes_have_the_defaults() {
    for (pptx, smil) in [
        ("<p:push/>", "pushWipe\" smil:subtype=\"fromRight\""),
        ("<p:wipe/>", "barWipe\" smil:subtype=\"leftToRight\" smil:direction=\"reverse\""),
        ("<p:blinds/>", "blindsWipe\" smil:subtype=\"horizontal\""),
        ("<p:randomBar/>", "randomBarWipe\" smil:subtype=\"horizontal\""),
        ("<p:strips/>", "waterfallWipe\" smil:subtype=\"horizontalLeft\" smil:direction=\"reverse\""),
        ("<p:wheel/>", "pinWheelWipe\" smil:subtype=\"fourBlade\""),
    ] {
        let bare = changed(&changed(&random(), SLIDE, "<p:random/>", pptx), SLIDE, " spd=\"fast\"", "");
        let back = from_pptx(&bare).unwrap().bytes;
        let content = part(&back, "content.xml");
        assert!(content.contains(smil) && content.contains("smil:dur=\"0.5s\""), "{pptx}: {content}");
    }
}

#[test]
fn the_ones_of_later_powerpoints_are_those_of_libreoffice() {
    let head = "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\" Requires=\"p14\"><p:transition spd=\"slow\" p14:dur=\"1400\">";
    let tail = "</p:transition></mc:Choice><mc:Fallback><p:transition spd=\"slow\"><p:fade/></p:transition></mc:Fallback></mc:AlternateContent>";
    for (pptx, smil) in [("<p14:ripple/>", "miscShapeWipe\" smil:subtype=\"horizontal\""), ("<p14:prism dir=\"u\"/>", "miscShapeWipe\" smil:subtype=\"cornersOut\""), ("<p14:flash/>", "fade\" smil:subtype=\"fadeOverColor\" smil:fadeColor=\"#ffffff\"")] {
        let b = changed(&random(), SLIDE, "<p:transition spd=\"fast\"><p:random/></p:transition>", &format!("{head}{pptx}{tail}"));
        let o = from_pptx(&b).unwrap();
        assert!(o.warnings.is_empty(), "{pptx}: {:?}", o.warnings);
        let content = part(&o.bytes, "content.xml");
        assert!(content.contains(smil) && content.contains("smil:dur=\"1.4s\""), "{pptx}: {content}");
    }
}

/// A shape that fades in has a wipe as those of the slides.
#[test]
fn the_effect_of_a_shape_is_not_the_transition_of_its_slide() {
    let mut e = Editor::blank();
    let x = e.insert_shape(0, 0, [100., 100., 80., 40.]).unwrap();
    e.set_effect(0, &[x], Some((presentation::animation::Effect::Fade, false))).unwrap();
    let odp = from_pptx(&e.bytes().unwrap()).unwrap().bytes;
    assert!(part(&odp, "content.xml").contains("<anim:transitionFilter"));
    let mut back = Editor::new(to_pptx(&odp).unwrap().bytes).unwrap();
    assert_eq!(back.transition(0).kind, Kind::Nothing);
    // With one of its own too.
    e.set_transition(0, Transition { kind: Kind::Push, dir: Direction::Up, ms: 500 }).unwrap();
    let odp = from_pptx(&e.bytes().unwrap()).unwrap().bytes;
    assert_eq!(Editor::new(to_pptx(&odp).unwrap().bytes).unwrap().transition(0).kind, Kind::Push);
}

/// LibreOffice sees a fade, and it is still the one it was when it comes back.
#[test]
fn morph_is_a_fade_that_says_so() {
    for (by, name, _) in presentation::transition::By::ALL {
        let t = Transition { kind: Kind::Morph(by), dir: Direction::Left, ms: 2000 };
        let mut e = Editor::blank();
        e.set_transition(0, t).unwrap();
        let odp = from_pptx(&e.bytes().unwrap()).unwrap().bytes;
        let content = part(&odp, "content.xml");
        assert_eq!(content.matches("smil:type=\"fade\" smil:subtype=\"crossfade\"").count(), 2, "{content}");
        assert!(content.contains(&format!("ro:morph=\"{name}\"")), "{content}");
        let back = to_pptx(&odp).unwrap().bytes;
        let slide = part(&back, SLIDE);
        assert!(slide.contains(&format!("<p159:morph option=\"{name}\"/>")) && slide.contains("<mc:Fallback><p:transition spd=\"slow\"><p:fade/>"), "{slide}");
        assert_eq!(Editor::new(back).unwrap().transition(0), t);
        // Another one was chosen in LibreOffice: it is that one.
        let other = changed(&odp, "content.xml", "smil:type=\"fade\" smil:subtype=\"crossfade\"", "smil:type=\"random\"");
        assert_eq!(Editor::new(to_pptx(&other).unwrap().bytes).unwrap().transition(0).kind, Kind::Random);
    }
}
