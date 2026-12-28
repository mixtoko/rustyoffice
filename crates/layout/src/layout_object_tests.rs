//! Tests for selectable objects and preset shapes.
use super::*;
use document::*;

fn para(t: &str, id: u32) -> Paragraph {
    let prop = Arc::new(PropC { font: "Carlito".into(), size: 12., ..Default::default() });
    let mut p = Paragraph { end: prop.clone(), id, ..Default::default() };
    p.chunks.push(Run { prop, content: RunContent::Text(t.into()) });
    p
}
fn object(p: &mut Paragraph, anchor: Option<Anchor>, drawing: Drawing) {
    let prop = p.end.clone();
    p.chunks.push(Run { prop, content: RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), width: 40., height: 30., anchor, drawing })) });
}

#[test]
fn objects_with_their_position() {
    let mut a = para("antes ", 7);
    object(&mut a, None, Drawing::Stub("x".into()));
    let mut b = para("flotante", 9);
    let an = Anchor { h: (RelativeTo::Page, Place::Offset(100.)), v: (RelativeTo::Text, Place::Offset(5.)), fitting: Wrap::Square, side: WrapSide::Both, behind: false, depth: 0, distance: [0.; 4], contour: None };
    let fig = Drawing::Figure { geometry: "rightArrow".into(), dash: None, background: Some(0xFF0000), border: Some((1., 0)), inside: None };
    object(&mut b, Some(an), fig);
    let d = Document { sections: vec![Section { width: 300., height: 300., margin: [20.; 4], blocks: vec![Block::Paragraph(a), Block::Paragraph(b)], ..Default::default() }], default_tab: 36., ..Default::default() };
    let p = layout(&d, &mut render::Fonts::default());
    let o = &p[0].objects;
    assert_eq!(o.len(), 2);
    let inline = o.iter().find(|x| !x.floating).unwrap();
    assert_eq!((inline.source.p, inline.source.begin, inline.bbox[2], inline.bbox[3]), (7, 6, 40., 30.));
    let f = o.iter().find(|x| x.floating).unwrap();
    assert_eq!((f.source.p, f.source.begin, f.bbox[0]), (9, 8, 100.));
    // The arrow is a filled polygon with its outline.
    assert!(p[0].commands.iter().any(|x| matches!(x, render::Command::Figure(f) if matches!(f.fill, Some(render::Paint::Solid(0xFF0000, _))))));
}

/// The line keeps the room an object asks for around it.
#[test]
fn room_around_what_goes_in_the_line() {
    let place = |around: [f32; 4]| {
        let mut a = para("a", 1);
        object(&mut a, None, Drawing::Stub("x".into()));
        if let RunContent::Object(o) = &mut a.chunks[1].content {
            Arc::make_mut(o).around = around;
        }
        a.chunks.push(para("b", 1).chunks.remove(0));
        let d = Document { sections: vec![Section { width: 300., height: 300., margin: [20.; 4], blocks: vec![Block::Paragraph(a), Block::Paragraph(para("c", 2))], ..Default::default() }], default_tab: 36., ..Default::default() };
        let p = layout(&d, &mut render::Fonts::default()).remove(0);
        let words: Vec<_> = p.commands.iter().filter_map(|c| if let render::Command::Text { x, y, .. } = c { Some((*x, *y)) } else { None }).collect();
        // The second one is the object.
        (p.objects[0].bbox, words[2], words[3])
    };
    let ((o, b, c), (o2, b2, c2)) = (place([0.; 4]), place([1., 2., 4., 8.]));
    let near = |x: f32, y: f32| assert!((x - y).abs() < 0.01, "{x} {y}");
    [(o2[0], o[0] + 8.), (o2[1], o[1] + 1.), (o2[2], 40.), (o2[3], 30.), (b2.0, b.0 + 10.), (b2.1, b.1 + 5.), (c2.1, c.1 + 5.)].iter().for_each(|v| near(v.0, v.1));
}

#[test]
fn glimpse_matches_full() {
    let b: Vec<Block> = (0..400).map(|i| Block::Paragraph(para(&format!("párrafo {i} con algo de texto para llenar la línea entera y un poco más"), i + 1))).collect();
    let d = Document { sections: vec![Section { width: 300., height: 300., margin: [20.; 4], blocks: b, ..Default::default() }], default_tab: 36., ..Default::default() };
    let mut f = render::Fonts::default();
    let (p, h) = layout_editable(&d, &mut f);
    assert!(p.len() > 20);
    let (from, v) = preview(&d, &mut f, 12, 3, &h).unwrap();
    assert_eq!((from, v.len()), (12, 3));
    for (a, b) in v.iter().zip(&p[12..15]) {
        assert_eq!(a.text(), b.text());
    }
    // Near the end there are fewer.
    let (_, v) = preview(&d, &mut f, p.len() - 1, 3, &h).unwrap();
    assert_eq!(v.len(), 1);
}

/// The section of the last milestones is taken away, and what is on the screen is looked at before
/// all is laid out again.
#[test]
fn glimpse_without_a_section_that_was_there() {
    let text = |n: u32| (0..200).map(|i| Block::Paragraph(para(&format!("párrafo {i} con algo de texto para llenar la línea entera y un poco más"), n + i))).collect();
    let section = |n| Section { width: 300., height: 300., margin: [20.; 4], blocks: text(n), ..Default::default() };
    let mut d = Document { sections: vec![section(1), section(1000), section(2000)], default_tab: 36., ..Default::default() };
    let mut f = render::Fonts::default();
    while d.sections.len() > 1 {
        let (p, h) = layout_editable(&d, &mut f);
        d.sections.pop();
        let (now, _) = layout_editable(&d, &mut f);
        for from in [now.len() - 1, now.len(), p.len() - 1] {
            let (at, v) = preview(&d, &mut f, from, 3, &h).unwrap();
            assert!(at == from && v.len() == now.len().saturating_sub(from).min(3), "{from} of {}: {}", now.len(), v.len());
            assert!(v.iter().zip(&now[from.min(now.len())..]).all(|(a, b)| a.text() == b.text()));
        }
    }
}

#[test]
fn page_borders_watermark_and_column_line() {
    use render::Command;
    let mut f = Fonts::default();
    let side = Side { thickness: 2., color: 0xFF0000, style: BorderStyle::Simple, space: 10. };
    let r = Label { text: "BORRADOR".into(), font: "Carlito".into(), color: 0, opacity: 0.5, rotation: 45., watermark: true };
    let anchor = Anchor { h: (RelativeTo::Margin, Place::Aligned(0.5)), v: (RelativeTo::Margin, Place::Aligned(0.5)), fitting: Wrap::Nothing, side: WrapSide::Both, behind: true, depth: 0, distance: [0.; 4], contour: None };
    let mut c = Paragraph::default();
    c.chunks.push(Run { prop: Default::default(), content: RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), width: 200., height: 50., anchor: Some(anchor), drawing: Drawing::Label(Arc::new(r)) })) });
    let text: Vec<Block> = (0..40).map(|i| Block::Paragraph(Paragraph { chunks: vec![Run { prop: Default::default(), content: RunContent::Text(format!("línea {i}")) }], ..Default::default() })).collect();
    let s = Section { width: 300., height: 300., margin: [20.; 4], borders: [Some(side); 4], text_borders: true, columns: 2, column_line: true, headers: [Some(Arc::new(vec![Block::Paragraph(c)])), None, None], blocks: text, ..Default::default() };
    let d = Document { sections: vec![s], default_tab: 36., ..Default::default() };
    let p = &layout(&d, &mut f)[0];
    let red = p.commands.iter().filter(|o| matches!(o, Command::Line { color: 0xFF0000, .. })).count();
    assert_eq!(red, 4);
    // Measured from the text: 10 pt outside the margins plus half the line.
    assert!(p.commands.iter().any(|o| matches!(o, Command::Line { x0, color: 0xFF0000, .. } if (*x0 - 9.).abs() < 0.01)));
    // The watermark goes turned, lightened and before the text.
    let mark = p.commands.iter().position(|o| matches!(o, Command::Text { rotation, color, .. } if *rotation == 45. && *color == 0x808080)).expect("marca de agua");
    let first_text = p.commands.iter().position(|o| matches!(o, Command::Text { rotation, .. } if *rotation == 0.)).unwrap();
    assert!(mark < first_text);
    // One line in the middle of the two columns.
    assert!(p.commands.iter().any(|o| matches!(o, Command::Line { x0, x1, color: 0, .. } if (*x0 - 150.).abs() < 0.01 && x0 == x1)));
}

#[test]
fn a_point_is_on_a_turned_object_where_it_is_seen() {
    let o = |turn: f32| crate::PageObject { bbox: [100., 100., 40., 20.], source: Default::default(), floating: false, turn, of_story: false, spills: false };
    // The corner of its box, and over its centre.
    for (turn, corner, above) in [(0., true, false), (180., true, false), (90., false, true), (-90., false, true), (45., true, false), (-45., false, false)] {
        assert_eq!((o(turn).holds(101., 101.), o(turn).holds(120., 92.), o(turn).holds(120., 110.)), (corner, above, true), "{turn}");
    }
    assert!(o(45.).holds(132., 122.) && !o(45.).holds(108., 122.) && !o(f32::NAN).holds(120., 110.));
    // A line is taken from nearby, and beside something larger is not on it.
    let line = crate::PageObject { bbox: [100., 100., 40., 0.], ..o(0.) };
    assert!(line.near(120., 102., 3.) && !line.near(120., 104., 3.) && !line.near(142., 100., 3.) && !line.holds(120., 102.));
    assert!(o(0.).near(120., 119., 3.) && !o(0.).near(120., 122., 3.) && !o(f32::NAN).near(120., 110., 3.));
}
/// Two lines around an object of 40 × 30, in the line or floating: where they are, and the object.
fn between_lines(turn: f32, anchor: Option<Anchor>) -> (f32, f32, [f32; 4], f32) {
    let picture = Drawing::Image { data: Arc::new(vec![1, 2, 3]), clip: [0.; 4], look: Default::default() };
    let mut a = para("", 2);
    object(&mut a, anchor, Drawing::Placed(Box::new(picture), turn, (false, false)));
    push(&mut a, "after");
    let blocks = [para("up", 1), a, para("down", 3)].map(Block::Paragraph).to_vec();
    let d = Document { sections: vec![Section { width: 300., height: 300., margin: [20.; 4], blocks, ..Default::default() }], default_tab: 36., ..Default::default() };
    let p = layout(&d, &mut render::Fonts::default()).remove(0);
    let at = |t: &str| p.texts.iter().find(|x| &*x.shape.text == t).unwrap();
    (at("up").y + at("up").h, at("down").y, p.objects[0].bbox, at("after").x)
}
fn push(p: &mut Paragraph, t: &str) {
    p.chunks.push(Run { prop: p.end.clone(), content: RunContent::Text(t.into()) });
}
#[test]
fn a_turned_picture_keeps_its_place_in_the_line() {
    let near = |a: f32, b: f32| assert!((a - b).abs() < 0.02, "{a} {b}");
    let (up, down, still, after) = between_lines(0., None);
    assert_eq!(still[..2], [20., up]);
    near(after, 60.);
    for (turn, w, h) in [(45f32, 49.497, 49.497), (-45., 49.497, 49.497), (90., 30., 40.), (30., 49.641, 45.981), (180., 40., 30.), (1e30, 0., 0.)] {
        let (u, d, b, x) = between_lines(turn, None);
        assert_eq!(b[2..], [40., 30.], "the box is the one before turning");
        if w == 0. {
            assert!(d.is_finite() && d - down < 30.);
            continue;
        }
        near(u, up);
        near(d - down, h - 30.);
        near(x, 20. + w);
        // Over the same centre, that of the place it takes.
        near(b[0] + 20., 20. + w / 2.);
        near(b[1] + 15., up + h / 2.);
    }
    // One that floats stays, and the text leaves its turned box free.
    let an = Anchor { h: (RelativeTo::Text, Place::Offset(10.)), v: (RelativeTo::Text, Place::Offset(0.)), fitting: Wrap::Square, side: WrapSide::Both, behind: false, depth: 0, distance: [0.; 4], contour: None };
    let (.., b, x) = between_lines(0., Some(an.clone()));
    let (.., c, y) = between_lines(45., Some(an));
    assert_eq!(b, c);
    near(x, 70.);
    near(y - x, 4.749);
}
#[test]
fn a_picture_is_mirrored_and_turned_with_its_frame() {
    use render::{Command, Paint};
    let picture = || Drawing::Image { data: Arc::new(vec![1, 2, 3]), clip: [0.1, 0., 0., 0.], look: Default::default() };
    let draw = |d: Drawing| {
        let mut a = para("", 1);
        object(&mut a, None, d);
        let d = Document { sections: vec![Section { width: 300., height: 300., margin: [20.; 4], blocks: vec![Block::Paragraph(a)], ..Default::default() }], default_tab: 36., ..Default::default() };
        layout(&d, &mut render::Fonts::default()).remove(0).commands
    };
    let matrix = |v: &[Command]| {
        v.iter().find_map(|c| if let Command::Figure(f) = c { if let Some(Paint::Image { m, clip, .. }) = &f.fill { Some((*m, *clip)) } else { None } } else { None }).unwrap()
    };
    let near = |a: [f32; 6], b: [f32; 6]| assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01), "{a:?} {b:?}");
    // As it is, it is still the simplest command.
    let v = draw(picture());
    let (x, y) = v.iter().find_map(|c| if let Command::Image { x, y, .. } = c { Some((*x, *y)) } else { None }).unwrap();
    let (m, clip) = matrix(&draw(Drawing::Placed(Box::new(picture()), 0., (true, false))));
    near(m, [-40., 0., 0., 30., x + 40., y]);
    assert_eq!(clip, [0.1, 0., 0., 0.]);
    near(matrix(&draw(Drawing::Placed(Box::new(picture()), 0., (false, true)))).0, [40., 0., 0., -30., x, y + 30.]);
    // A quarter: its left side is above, and it starts where the line does.
    near(matrix(&draw(Drawing::Placed(Box::new(picture()), 90., (false, false)))).0, [0., 40., -30., 0., x + 30., y]);
    // Its frame goes with it.
    let frame = Drawing::Figure { geometry: "rect".into(), dash: None, background: None, border: Some((1., 0xFF0000)), inside: Some(Box::new(picture())) };
    let v = draw(Drawing::Placed(Box::new(frame), 90., (false, false)));
    let line = v.iter().find_map(|c| if let Command::Figure(f) = c { f.stroke.map(|_| f.contours[0].0.clone()) } else { None }).unwrap();
    let (a, b) = line.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
    assert!((b - a - 40.).abs() < 0.01, "{a} {b}");
    // Its line has the dashes that it says.
    for (dash, want) in [(None, render::Dash::Solid), (Some("dash".into()), render::Dash::Dashed), (Some("sysDot".into()), render::Dash::Points)] {
        let frame = Drawing::Figure { geometry: "rect".into(), dash, background: None, border: Some((1., 0xFF0000)), inside: Some(Box::new(picture())) };
        assert!(draw(frame).iter().any(|c| matches!(c, Command::Figure(f) if f.stroke.is_some_and(|s| s.dash == want))), "{want:?}");
    }
}
