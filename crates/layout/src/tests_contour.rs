//! Text round the outline of an object.
use super::*;
use document::*;
use ooxml::contour::Contour;

fn para(id: u32, words: usize) -> Paragraph {
    let prop = Arc::new(PropC { font: "Carlito".into(), size: 10., ..Default::default() });
    let mut p = Paragraph { end: prop.clone(), id, ..Default::default() };
    p.chunks.push(Run { prop, content: RunContent::Text("a un la es ".repeat(words)) });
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
        b = vec![Block::Table(Table { grid: vec![400.], rows: vec![row], align: Align::Left, indent: 0., width: TableWidth::Points(400.), fixed_layout: true, space: [0.; 2], float: None })];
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
