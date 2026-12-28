//! Text round the outline of an object.
use super::*;
use document::*;
use ooxml::contour::Contour;

fn para(id: u32, words: usize) -> Paragraph {
    let prop = Arc::new(PropC { font: "Carlito".into(), size: 10., ..Default::default() });
    let mut p = Paragraph { end: prop.clone(), id, ..Default::default() };
    p.chunks.push(Run { prop, content: RunContent::Text("a be see it ".repeat(words)) });
    p
}
fn shape(size: (f32, f32), side: WrapSide, contour: Option<Contour>, drawing: Drawing) -> RunContent {
    let anchor = Anchor { h: (RelativeTo::Text, Place::Offset(120.)), v: (RelativeTo::Text, Place::Offset(0.)), fitting: Wrap::Square, side, behind: false, depth: 0, distance: [0.; 4], contour: contour.map(Arc::new) };
    RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), width: size.0, height: size.1, anchor: Some(anchor), drawing }))
}
fn page(o: Vec<RunContent>, cell: bool) -> Page {
    let mut p = para(1, 160);
    for o in o {
        p.chunks.insert(0, Run { prop: p.end.clone(), content: o });
    }
    let mut b = vec![Block::Paragraph(p)];
    if cell {
        let c = Cell { columns: 1, union: UnionV::No, blocks: b, background: None, borders: Default::default(), margin: [0.; 4], vertical: Vertical::Top, width: Some(400.), turn: 0 };
        let row = Row { cells: vec![c], ..Default::default() };
        b = vec![Block::Table(Table { grid: vec![400.], rows: vec![row], align: Align::Left, indent: 0., width: TableWidth::Points(400.), fixed_layout: true, space: [0.; 2], float: None, web: None })];
    }
    let d = Document { sections: vec![Section { width: 440., height: 2000., margin: [20.; 4], blocks: b, ..Default::default() }], default_tab: 36., ..Default::default() };
    layout(&d, &mut render::Fonts::default()).remove(0)
}
/// The texts that go into a place, from the corner of the text.
fn over(p: &Page, bad: &dyn Fn(f32, f32) -> bool) -> usize {
    p.texts.iter().filter(|t| (0..=8).any(|k| bad(t.x + t.w * k as f32 / 8. - 20., t.y + t.h / 2. - 20.))).count()
}
fn stub() -> Drawing {
    Drawing::Stub("x".into())
}
/// A corner in the middle of the top, and the two of the bottom.
fn peak(through: bool) -> Option<Contour> {
    Contour::new([[0.5, 0.], [0., 1.], [1., 1.]], through, false)
}
fn in_box(x: f32, y: f32) -> bool {
    (125. ..275.).contains(&x) && (5. ..155.).contains(&y)
}

#[test]
fn the_text_goes_close_to_the_outline() {
    for cell in [false, true] {
        let square = page(vec![shape((160., 160.), WrapSide::Both, None, stub())], cell);
        assert_eq!(over(&square, &in_box), 0);
        let tight = page(vec![shape((160., 160.), WrapSide::Both, peak(false), stub())], cell);
        let inside = |x: f32, y: f32| (4. ..156.).contains(&y) && (x - 200.).abs() < y / 2. - 3.;
        assert!(over(&tight, &in_box) > 10, "it goes into its box ({cell})");
        assert_eq!(over(&tight, &inside), 0, "but not into its outline ({cell})");
        // The box says the same as no outline.
        let whole = page(vec![shape((160., 160.), WrapSide::Both, Some(Contour::whole()), stub())], cell);
        let places = |p: &Page| p.texts.iter().map(|t| ((t.x * 10.) as i32, (t.y * 10.) as i32)).collect::<Vec<_>>();
        assert_eq!(places(&whole), places(&square));
        // On one side only, there is nothing on the other one.
        for (side, bad) in [(WrapSide::Left, (|x, y| x > 205. && y < 150.) as fn(f32, f32) -> bool), (WrapSide::Right, |x, y| x < 195. && y < 150.)] {
            let p = page(vec![shape((160., 160.), side, peak(false), stub())], cell);
            assert_eq!(over(&p, &bad), 0, "{side:?} {cell}");
        }
    }
}
#[test]
fn it_turns_with_the_object() {
    let turned = page(vec![shape((160., 160.), WrapSide::Both, peak(false), Drawing::Placed(Box::new(stub()), 180., (false, false)))], false);
    let inside = |x: f32, y: f32| (4. ..156.).contains(&y) && (x - 200.).abs() < (160. - y) / 2. - 3.;
    assert_eq!(over(&turned, &inside), 0);
    assert!(over(&turned, &in_box) > 10);
}
#[test]
fn through_has_text_in_its_gaps_and_tight_does_not() {
    // Two posts with a beam above.
    let gate = |through| Contour::new([[0., 0.], [1., 0.], [1., 1.], [0.8, 1.], [0.8, 0.2], [0.2, 0.2], [0.2, 1.], [0., 1.]], through, false);
    let gap = |x: f32, y: f32| (170. ..310.).contains(&x) && (45. ..155.).contains(&y);
    let p = |through| page(vec![shape((240., 160.), WrapSide::Both, gate(through), stub())], false);
    assert_eq!(over(&p(false), &gap), 0);
    assert!(over(&p(true), &gap) > 10);
    let posts = |x: f32, y: f32| (4. ..156.).contains(&y) && ((124. ..164.).contains(&x) || (316. ..356.).contains(&x));
    assert_eq!(over(&p(true), &posts), 0);
}
/// Whatever its corners, each line has a cost that does not grow with them, and no text is lost.
#[test]
fn a_tangled_outline_takes_little() {
    let tangle = |n: usize, through| Contour::new((0..n).map(|i| [(i * 7919 % 1000) as f32 / 400. - 0.7, (i * 104_729 % 1000) as f32 / 400. - 0.7]), through, false);
    let texts = page(vec![], false).text().split_whitespace().count();
    for through in [false, true] {
        let t = testdir::CpuTimer::start();
        let many = (0..40).map(|_| shape((240., 700.), WrapSide::Both, tangle(5_000, through), stub())).collect();
        let p = page(many, false);
        assert!(p.text().split_whitespace().count() >= texts);
        assert!(t.elapsed().as_secs_f64() < 8., "{:?}", t.elapsed());
    }
    let flat = Contour { points: vec![[0., 0.5], [1., 0.5], [0.5, 0.5]], through: true, edited: false };
    page(vec![shape((240., 100.), WrapSide::Both, Some(flat), stub())], false);
    let bad = Contour { points: vec![[f32::NAN, 0.], [1., f32::INFINITY], [0.5, 0.5]], through: true, edited: false };
    page(vec![shape((240., 100.), WrapSide::Both, Some(bad), stub())], false);
    page(vec![shape((0., 0.), WrapSide::Both, peak(true), stub())], true);
}

/// A picture cut to a shape is what fills it, and its shadow is that of the shape.
#[test]
fn a_picture_with_the_form_of_a_shape() {
    use document::art::{Art, Effects};
    let node = |x: &str| ooxml::xml::Node::read(x.as_bytes()).unwrap();
    let picture = Drawing::Image { data: Arc::new(vec![1, 2, 3]), clip: [0.25, 0., 0., 0.], look: Default::default() };
    let list = node("<e><outerShdw dist=\"76200\" dir=\"0\"><srgbClr val=\"112233\"/></outerShdw></e>");
    let art = |rotation| Drawing::Art(Box::new(Art {
        geometry: Arc::new(node("<prstGeom prst=\"ellipse\"/>")),
        rotation,
        flip: (false, false),
        fill: None,
        line: None,
        inside: Some(Box::new(picture.clone())),
        warp: None,
        letters: Default::default(),
        effects: Some(Arc::new(Effects { list: list.clone(), theme: Default::default() })),
    }));
    for turn in [0., 90.] {
        let p = page(vec![shape((160., 80.), WrapSide::Both, None, art(turn))], false);
        let fills: Vec<_> = p.commands.iter().filter_map(|c| if let render::Command::Figure(f) = c { Some((f.contours[0].0.len(), f.fill.clone()?)) } else { None }).collect();
        let [(a, render::Paint::Solid(0x112233, _)), (b, render::Paint::Image { clip, m, .. })] = &fills[..] else { panic!("{} figures", fills.len()) };
        assert!(*a > 8 && *b > 8, "round");
        assert_eq!(clip[0], 0.25);
        let wide = if turn == 0. { m[0] } else { m[1] };
        assert!((wide - 160.).abs() < 0.1, "{m:?}");
        assert!(!p.commands.iter().any(|c| matches!(c, render::Command::Image { .. })), "only once");
    }
}
/// Hundreds of outlines with many corners in one page, and text that has to find its way.
#[test]
fn many_outlines_do_not_take_long() {
    // Its edges go from side to side, or from the top to the bottom.
    let zigzag = |tall: bool, turn: usize| {
        Contour::new((0..500).map(|i| ((i + turn) % 2) as f32).enumerate().map(|(i, x)| if tall { [i as f32 / 499., x] } else { [x, i as f32 / 499.] }), true, false)
    };
    let limit = std::time::Duration::from_millis(1500);
    let run = |n: usize, tall: bool, size: (f32, f32), at: &dyn Fn(usize) -> (f32, f32), per_page: usize, width: f32| {
        let mut blocks = vec![];
        for k in 0..n.div_ceil(per_page) {
            let mut p = para(k as u32 + 1, 1000);
            for i in 0..per_page.min(n - k * per_page) {
                let (x, y) = at(i);
                let RunContent::Object(mut o) = shape(size, WrapSide::Both, zigzag(tall, i), stub()) else { unreachable!() };
                let a = Arc::make_mut(&mut o).anchor.as_mut().unwrap();
                (a.h, a.v) = ((RelativeTo::Page, Place::Offset(x)), (RelativeTo::Page, Place::Offset(y)));
                p.chunks.insert(0, Run { prop: p.end.clone(), content: RunContent::Object(o) });
            }
            p.prop.page_break_before = true;
            blocks.push(Block::Paragraph(p));
        }
        let d = Document { sections: vec![Section { width: width + 40., height: 800., margin: [20.; 4], blocks, ..Default::default() }], default_tab: 36., ..Default::default() };
        let t = testdir::CpuTimer::start();
        let pages = layout(&d, &mut render::Fonts::default()).len();
        assert!(t.elapsed() < limit, "{n} of {size:?}, tall {tall}, {width} wide: {pages} pages in {:?}", t.elapsed());
    };
    for tall in [false, true] {
        run(1, tall, (100., 100.), &|_| (100., 100.), 1, 440.);
        run(400, tall, (420., 760.), &|_| (20., 20.), 400, 440.);
        run(400, tall, (60., 760.), &|i| (20. + (i * 37 % 380) as f32, 20.), 400, 440.);
        run(400, tall, (30., 60.), &|i| (20. + (i * 37 % 380) as f32, 20. + (i * 13 % 700) as f32), 400, 440.);
        run(400, tall, (1400., 760.), &|i| (20. + (i % 7) as f32, 20.), 400, 1500.);
        run(400, tall, (9000., 760.), &|i| (20. + (i % 7) as f32, 20.), 400, 9000.);
        run(3000, tall, (1400., 760.), &|_| (20., 20.), 100, 1500.);
    }
    // Wedges that leave room only close to their ends: each line has to go down all of them.
    let wedge = |k: usize| Contour::new([[0., 0.], [1., 0.], [0.5, 1. - k as f32 / 1000.]], true, false);
    for short in [false, true] {
        let mut p = para(1, if short { 1 } else { 3000 });
        for k in 0..400 {
            let RunContent::Object(mut o) = shape((440., 760.), WrapSide::Both, wedge(k), stub()) else { unreachable!() };
            let a = Arc::make_mut(&mut o).anchor.as_mut().unwrap();
            (a.h, a.v) = ((RelativeTo::Page, Place::Offset(20.)), (RelativeTo::Page, Place::Offset(20.)));
            p.chunks.insert(0, Run { prop: p.end.clone(), content: RunContent::Object(o) });
        }
        let mut blocks = vec![Block::Paragraph(p)];
        for i in 0..if short { 1000 } else { 0 } {
            let mut q = para(i + 2, 1);
            q.prop.keep_next = true;
            blocks.push(Block::Paragraph(q));
        }
        let d = Document { sections: vec![Section { width: 480., height: 800., margin: [20.; 4], blocks, ..Default::default() }], default_tab: 36., ..Default::default() };
        let t = testdir::CpuTimer::start();
        layout(&d, &mut render::Fonts::default());
        assert!(t.elapsed() < limit, "wedges, {short}: {:?}", t.elapsed());
    }
}
/// A picture in the line, after some words.
fn with_picture(float: (f32, f32), at: (f32, f32), size: (f32, f32), cell: bool) -> ([f32; 4], [f32; 4], Page) {
    let anchor = Anchor { h: (RelativeTo::Text, Place::Offset(at.0)), v: (RelativeTo::Text, Place::Offset(at.1)), fitting: Wrap::Square, side: WrapSide::Both, behind: false, depth: 0, distance: [0.; 4], contour: None };
    let object = |s: (f32, f32), anchor| RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), width: s.0, height: s.1, anchor, drawing: stub() }));
    let mut p = para(1, 2);
    let prop = p.end.clone();
    p.chunks.insert(0, Run { prop: prop.clone(), content: object(float, Some(anchor)) });
    p.chunks.push(Run { prop: prop.clone(), content: object(size, None) });
    p.chunks.push(Run { prop, content: RunContent::Text(" goes on after it".repeat(40)) });
    let mut b = vec![Block::Paragraph(p)];
    if cell {
        let c = Cell { columns: 1, union: UnionV::No, blocks: b, background: None, borders: Default::default(), margin: [0.; 4], vertical: Vertical::Top, width: Some(400.), turn: 0 };
        b = vec![Block::Table(Table { grid: vec![400.], rows: vec![Row { cells: vec![c], ..Default::default() }], align: Align::Left, indent: 0., width: TableWidth::Points(400.), fixed_layout: true, space: [0.; 2], float: None, web: None })];
    }
    let d = Document { sections: vec![Section { width: 440., height: 2000., margin: [20.; 4], blocks: b, ..Default::default() }], default_tab: 36., ..Default::default() };
    let g = layout(&d, &mut render::Fonts::default()).remove(0);
    let of = |floating: bool| g.objects.iter().find(|o| o.floating == floating).unwrap().bbox;
    (of(true), of(false), g)
}
#[test]
fn a_picture_in_the_line_does_not_go_over_what_floats() {
    let apart = |a: [f32; 4], b: [f32; 4]| a[0] + a[2] <= b[0] + 0.1 || b[0] + b[2] <= a[0] + 0.1 || a[1] + a[3] <= b[1] + 0.1 || b[1] + b[3] <= a[1] + 0.1;
    for cell in [false, true] {
        // It does not fit beside it: under it, from the margin.
        let (f, i, g) = with_picture((160., 100.), (0., 0.), (300., 50.), cell);
        assert!((i[0] - 20.).abs() < 0.5 && i[1] >= f[1] + f[3] - 0.1 && i[1] < f[1] + f[3] + 20., "{cell} {f:?} {i:?}");
        // The words before it stay beside.
        assert!(g.texts[0].x > 170. && g.texts[0].y < 60.);
        // It fits, and stays.
        let (f, i, _) = with_picture((160., 100.), (0., 0.), (200., 50.), cell);
        assert!(apart(f, i) && i[1] < f[1] + f[3], "{cell} {f:?} {i:?}");
        // It is taller than a line of text, and what floats begins under that.
        let (f, i, g) = with_picture((160., 100.), (0., 30.), (100., 90.), cell);
        assert!(apart(f, i), "{cell} {f:?} {i:?}");
        assert!(g.texts.iter().all(|t| apart(f, [t.x, t.y + 3., t.w, t.h - 6.])), "{cell}");
        // Nowhere there is room for it: under it, and it does not loop.
        let (f, i, _) = with_picture((160., 100.), (0., 0.), (600., 50.), cell);
        assert!(i[1] >= f[1] + f[3] - 0.1);
    }
}
