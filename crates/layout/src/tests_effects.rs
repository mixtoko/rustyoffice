//! What a shape has besides a colour and a line: patterns, gradients from a corner, shadow and the
//! other effects.
use super::*;
use document::edit::Editor;
use render::{Figure, LineCap, Paint};

/// A shape of 100 × 50 at the corner of the page, with those properties and turned that much.
fn shape(properties: &str, turn: i32) -> Vec<Figure> {
    let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    q.set("word/document.xml", format!("<w:document xmlns:w='http://schemas.openxmlformats.org/wordprocessingml/2006/main' xmlns:wp='http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing' xmlns:a='http://schemas.openxmlformats.org/drawingml/2006/main' xmlns:wps='http://schemas.microsoft.com/office/word/2010/wordprocessingShape'><w:body><w:p><w:r><w:drawing><wp:anchor><wp:positionH relativeFrom='page'><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom='page'><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx='1270000' cy='635000'/><wp:wrapNone/><wp:docPr id='1' name='a'/><a:graphic><a:graphicData uri='http://schemas.microsoft.com/office/word/2010/wordprocessingShape'><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm rot='{}'><a:off x='0' y='0'/><a:ext cx='1270000' cy='635000'/></a:xfrm><a:prstGeom prst='rect'/>{properties}</wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p></w:body></w:document>", turn * 60_000).into_bytes());
    let p = layout(&Document::from_package(&mut q).unwrap(), &mut Fonts::default()).remove(0);
    p.commands.iter().filter_map(|c| if let Command::Figure(f) = c { Some((**f).clone()) } else { None }).collect()
}
/// The middle of what a figure covers.
fn middle(f: &Figure) -> (f32, f32) {
    let p: Vec<_> = f.contours.iter().flat_map(|c| &c.0).collect();
    let of = |k: fn(&(f32, f32)) -> f32| (p.iter().map(|p| k(p)).fold(f32::MAX, f32::min) + p.iter().map(|p| k(p)).fold(f32::MIN, f32::max)) / 2.;
    (of(|p| p.0), of(|p| p.1))
}
const RED: &str = "<a:solidFill><a:srgbClr val='FF0000'/></a:solidFill>";

#[test]
fn fills_that_are_not_a_colour() {
    for p in ["horzBrick", "wdUpDiag", "smGrid"] {
        let f = shape(&format!("<a:pattFill prst='{p}'><a:fgClr><a:srgbClr val='00FF00'/></a:fgClr><a:bgClr><a:srgbClr val='0000FF'/></a:bgClr></a:pattFill>"), 0);
        assert!(f.len() == 1 && matches!(f[0].fill, Some(Paint::Tiled(_))), "{p}");
    }
    let g = |path: &str, to: &str| shape(&format!("<a:gradFill><a:gsLst><a:gs pos='0'><a:srgbClr val='FF0000'/></a:gs><a:gs pos='100000'><a:srgbClr val='0000FF'/></a:gs></a:gsLst><a:path path='{path}'><a:fillToRect {to}/></a:path></a:gradFill>"), 0).remove(0).fill;
    assert!(matches!(g("circle", "l='0' t='0' r='100000' b='100000'"), Some(Paint::Radial { center: (x, y), .. }) if x == 0. && y == 0.));
    assert!(matches!(g("rect", "l='50000' t='50000' r='50000' b='50000'"), Some(Paint::Rectangular { .. })));
    // Broken numbers are not a place.
    g("circle", "l='nan' t='-9e9' r='9e9' b='x'");
    let f = shape(&format!("<a:ln w='38100' cap='rnd'>{RED}<a:prstDash val='dash'/></a:ln>"), 0);
    assert_eq!(f[0].stroke.as_ref().map(|s| s.cap), Some(LineCap::Round));
}
/// A dash with lengths of its own is drawn as it is, and in the shadow too.
#[test]
fn dashes_of_its_own() {
    let line = |dash: &str| format!("<a:ln w='38100'>{RED}{dash}</a:ln>");
    let own = line("<a:custDash><a:ds d='600000' sp='250000'/></a:custDash>");
    let of = |f: &Figure| f.stroke.as_ref().map(|s| s.dash);
    assert_eq!(of(&shape(&own, 0)[0]), Some(render::Dash::Own(600, 250)));
    let f = shape(&format!("<a:noFill/>{own}<a:effectLst><a:outerShdw dist='127000' rotWithShape='0'><a:srgbClr val='000000'/></a:outerShdw></a:effectLst>"), 0);
    assert!(f.len() == 2 && f.iter().all(|f| of(f) == Some(render::Dash::Own(600, 250))), "{f:?}");
    // One with a name, and dots, are the nearest there is.
    assert_eq!(of(&shape(&line("<a:custDash><a:ds d='800000' sp='300000'/></a:custDash>"), 0)[0]), Some(render::Dash::preset("lgDash")));
}
/// A crop that hides the whole picture leaves something of it, on the screen and in PDF alike.
#[test]
fn a_crop_of_more_than_there_is() {
    use ooxml::xml::Node;
    for (rect, want) in [("l='90000' r='60000' t='50000' b='70000'", [0.9, 0.5, 0.09, 0.49]), ("l='20000' r='30000'", [0.2, 0., 0.3, 0.]), ("l='900000' r='900000' t='-5' b='x'", [0.95, 0., 0.04, 0.])] {
        let how = Node::read(format!("<a:blipFill xmlns:a='a'><a:srcRect {rect}/></a:blipFill>").as_bytes()).unwrap();
        let Paint::Image { clip, .. } = art::paint(&document::art::Fill::Picture(Default::default(), Some(how.into())), 100., 50.) else { panic!() };
        assert!(clip.iter().zip(want).all(|(a, b): (&f32, f32)| (a - b).abs() < 1e-4), "{rect}: {clip:?}");
    }
}

#[test]
fn effects_under_and_over_the_shape() {
    let effects = |list: &str, turn: i32| shape(&format!("{RED}<a:effectLst>{list}</a:effectLst>"), turn);
    // An empty list is none: a plain rectangle, as without it.
    assert_eq!((shape(RED, 0).len(), effects("", 0).len()), (0, 0));
    let shadow = "<a:outerShdw blurRad='0' dist='127000' dir='0' rotWithShape='0'><a:srgbClr val='000000'><a:alpha val='50000'/></a:srgbClr></a:outerShdw>";
    let at = |v: &[Figure], k: usize| middle(&v[k]);
    let f = effects(shadow, 0);
    assert_eq!((f.len(), at(&f, 0), at(&f, 1)), (2, (60., 25.), (50., 25.)));
    // To the right of the page too when the shape is turned; with it if it says so.
    let near = |a: (f32, f32), b: (f32, f32)| assert!((a.0 - b.0).abs() < 0.1 && (a.1 - b.1).abs() < 0.1, "{a:?} {b:?}");
    near(at(&effects(shadow, 90), 0), (60., 25.));
    near(at(&effects(&shadow.replace("rotWithShape='0'", ""), 90), 0), (50., 35.));
    let f = effects("<a:glow rad='127000'><a:srgbClr val='00FF00'/></a:glow>", 45);
    assert!(f.len() == 2 && matches!(f[0].fill, Some(Paint::Image { .. })) && matches!(f[1].fill, Some(Paint::Solid(..))));
    // A picture begins where a pixel does.
    let p = at(&f, 0);
    assert!((p.0 - 50.).abs() < 0.6 && (p.1 - 25.).abs() < 0.6, "{p:?}");
    // Soft edges are a picture instead of the shape; the reflection is under it.
    let f = effects("<a:softEdge rad='63500'/>", 0);
    assert!(f.len() == 1 && matches!(f[0].fill, Some(Paint::Image { .. })));
    let f = effects("<a:reflection stA='50000' endPos='90000' dir='5400000' sy='-100000' algn='bl' rotWithShape='0'/>", 0);
    assert!(f.len() == 2 && at(&f, 0).1 > 50. && at(&f, 1).1 == 25., "{f:?}");
}
