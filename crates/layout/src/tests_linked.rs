//! Text boxes whose text goes on from one to the next.
use super::*;
use document::*;

fn para(t: &str) -> Paragraph {
    let prop = Arc::new(PropC { font: "Carlito".into(), size: 12., ..Default::default() });
    let mut p = Paragraph { end: prop.clone(), ..Default::default() };
    if !t.is_empty() {
        p.chunks.push(Run { prop, content: RunContent::Text(t.into()) });
    }
    p
}
fn words(a: usize, n: usize) -> String {
    (a..a + n).map(|i| format!("w{i} ")).collect()
}
fn rect(id: u32, seq: u32, blocks: Vec<Block>) -> Drawing {
    Drawing::Rect { blocks, background: None, border: None, margin: [0.; 4], vertical: Vertical::Top, ellipse: false, linked: Some(BoxLink { id, seq }) }
}
/// A box in a paragraph of its own.
fn boxed(d: Drawing, w: f32, h: f32) -> Block {
    let mut p = para("");
    let prop = p.end.clone();
    p.chunks.push(Run { prop, content: RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), width: w, height: h, anchor: None, drawing: d })) });
    Block::Paragraph(p)
}
fn doc(blocks: Vec<Block>) -> Document {
    Document { sections: vec![Section { width: 400., height: 300., margin: [20.; 4], blocks, ..Default::default() }], default_tab: 36., linked_boxes: true, ..Default::default() }
}
fn build(d: &Document) -> Vec<Page> {
    layout(d, &mut Fonts::default())
}
/// The words in each object, on all the pages.
fn by_box(p: &[Page]) -> Vec<Vec<String>> {
    let mut v = vec![];
    for g in p {
        for o in &g.objects {
            let [x, y, w, h] = o.bbox;
            let inside = |t: &&PageText| t.x >= x - 0.5 && t.x < x + w && t.y >= y - 0.5 && t.y + t.h / 2. < y + h;
            v.push(g.texts.iter().filter(inside).flat_map(|t| t.shape.text.split_whitespace().map(String::from).collect::<Vec<_>>()).collect());
        }
    }
    v
}

#[test]
fn the_text_goes_on_in_the_next_box() {
    let n = 60;
    // The last one is wider, and comes first in the document.
    let d = doc(vec![boxed(rect(7, 2, vec![]), 300., 90.), boxed(rect(7, 0, vec![Block::Paragraph(para(&words(0, n / 2))), Block::Paragraph(para(&words(n / 2, n / 2)))]), 100., 40.), boxed(rect(7, 1, vec![]), 150., 40.)]);
    let v = by_box(&build(&d));
    assert_eq!(v.len(), 3);
    assert!(v.iter().all(|b| b.len() > 3), "{v:?}");
    assert!(v[2].len() > v[1].len(), "the lines have the width of their box: {v:?}");
    let all: Vec<String> = v[1].iter().chain(&v[2]).chain(&v[0]).cloned().collect();
    assert_eq!(all, words(0, n).split_whitespace().collect::<Vec<_>>());
}

#[test]
fn chains_that_are_broken() {
    let text = || vec![Block::Paragraph(para(&words(0, 40)))];
    let whole = |d: Vec<Block>| build(&doc(d)).iter().map(|p| p.text().split_whitespace().count()).sum::<usize>();
    // Without the first one, the others show nothing.
    assert_eq!(whole(vec![boxed(rect(1, 1, vec![]), 100., 30.), boxed(rect(1, 5, vec![]), 100., 30.)]), 0);
    // Alone, all its text is in it.
    assert_eq!(whole(vec![boxed(rect(1, 0, text()), 100., 30.)]), 40);
    // Orders that are missing, or twice: the text is there.
    assert_eq!(whole(vec![boxed(rect(1, 0, text()), 100., 30.), boxed(rect(1, 9, vec![]), 100., 30.)]), 40);
    // Two first ones: each with its text, and what follows is of the first.
    assert!(whole(vec![boxed(rect(1, 0, text()), 100., 30.), boxed(rect(1, 0, text()), 100., 30.), boxed(rect(1, 1, vec![]), 100., 30.)]) == 80);
    // Without room, or inside its own text.
    assert_eq!(whole(vec![boxed(rect(1, 0, text()), 100., 0.), boxed(rect(1, 1, vec![]), 100., 0.)]), 40);
    let mut inside = text();
    inside.push(boxed(rect(1, 1, vec![]), 50., 10.));
    assert!(whole(vec![boxed(rect(1, 0, inside), 100., 30.)]) <= 40);
    // Two chains, each with a box inside the other.
    let ab = |id, other| vec![boxed(rect(other, 1, vec![]), 50., 10.), Block::Paragraph(para("a")), boxed(rect(id, 1, vec![]), 50., 10.)];
    whole(vec![boxed(rect(1, 0, ab(1, 2)), 100., 30.), boxed(rect(2, 0, ab(2, 1)), 100., 30.)]);
}

#[test]
fn thousands_of_boxes_take_time_by_their_number() {
    let time = |n: usize| {
        let mut b = vec![boxed(rect(1, 0, vec![Block::Paragraph(para(&words(0, 5 * n)))]), 100., 16.)];
        b.extend((1..n as u32).map(|i| boxed(rect(1, i, vec![]), 100., 16.)));
        let d = doc(b);
        let t = testdir::CpuTimer::start();
        let p = build(&d);
        assert_eq!(p.iter().map(|p| p.text().split_whitespace().count()).sum::<usize>(), 5 * n);
        t.elapsed().as_secs_f64()
    };
    time(200);
    let (a, b) = (time(1000), time(8000));
    assert!(b < 30. * a + 0.5, "{a} {b}");
}

#[test]
fn a_change_reaches_the_other_boxes() {
    let mut blocks = vec![boxed(rect(1, 0, vec![Block::Paragraph(para(&words(0, 40)))]), 100., 30.)];
    blocks.extend((0..60).map(|i| Block::Paragraph(para(&format!("body {i}")))));
    blocks.push(boxed(rect(1, 1, vec![]), 100., 200.));
    let mut d = doc(blocks);
    let mut f = Fonts::default();
    let (mut p, mut h) = layout_editable(&d, &mut f);
    // Away from the boxes, only its page.
    d.sections[0].blocks[30] = Block::Paragraph(para("other text"));
    assert!(relayout(&d, &mut f, 0, 30, &mut p, &mut h));
    assert_eq!(format!("{p:?}"), format!("{:?}", build(&d)));
    d.sections[0].blocks[0] = boxed(rect(1, 0, vec![Block::Paragraph(para(&words(100, 40)))]), 100., 30.);
    assert!(!relayout(&d, &mut f, 0, 0, &mut p, &mut h));
}

#[test]
fn a_chain_in_a_header() {
    let mut a = para("page ");
    let prop = a.end.clone();
    a.chunks.push(Run { prop, content: RunContent::PageNum });
    let mut d = doc((0..60).map(|i| Block::Paragraph(para(&format!("body {i}")))).collect());
    d.sections[0].headers[0] = Some(Arc::new(vec![boxed(rect(1, 0, vec![Block::Paragraph(para("up")), Block::Paragraph(a)]), 100., 14.), boxed(rect(1, 1, vec![]), 100., 14.)]));
    let p = build(&d);
    assert!(p.len() > 2);
    for (i, g) in p.iter().enumerate() {
        assert!(g.text().split_whitespace().collect::<Vec<_>>().join(" ").contains(&format!("page {}", i + 1)), "{}", g.text());
    }
}
