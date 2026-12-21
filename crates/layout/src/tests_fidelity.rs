//! Details of the layout that Word and LibreOffice share.
use super::*;
use document::*;

fn para(t: &str) -> Paragraph {
    let prop = Arc::new(PropC { font: "Carlito".into(), size: 12., ..Default::default() });
    let mut p = Paragraph { end: prop.clone(), ..Default::default() };
    p.chunks.push(Run { prop, content: RunContent::Text(t.into()) });
    p
}
fn push_run(p: &mut Paragraph, c: RunContent) {
    let prop = p.end.clone();
    p.chunks.push(Run { prop, content: c });
}
fn doc(b: Vec<Block>) -> Document {
    Document { sections: vec![Section { width: 400., height: 400., margin: [20.; 4], blocks: b, ..Default::default() }], default_tab: 36., ..Default::default() }
}
fn build(d: &Document) -> Vec<Page> {
    layout(d, &mut Fonts::default())
}
fn word<'a>(p: &'a Page, t: &str) -> &'a PageText {
    p.texts.iter().find(|x| &*x.shape.text == t).unwrap()
}

#[test]
fn only_the_larger_space_between_paragraphs_counts() {
    let (mut a, mut b) = (para("uno"), para("dos"));
    a.prop.after = 20.;
    b.prop.before = 12.;
    let mut d = doc(vec![Block::Paragraph(a), Block::Paragraph(b)]);
    let gap = |d: &Document| {
        let p = build(d);
        word(&p[0], "dos").y - word(&p[0], "uno").y - word(&p[0], "uno").h
    };
    assert!((gap(&d) - 20.).abs() < 0.1);
    d.add_spacing = true;
    assert!((gap(&d) - 32.).abs() < 0.1);
}

#[test]
fn justified_line_with_a_line_break_reaches_the_margin() {
    let mut a = para("una línea");
    push_run(&mut a, RunContent::LineBreak);
    push_run(&mut a, RunContent::Text("fin".into()));
    a.prop.align = Align::Justified;
    let mut d = doc(vec![Block::Paragraph(a)]);
    let end = |d: &Document| {
        let p = build(d);
        let t = word(&p[0], "línea");
        t.x + t.w
    };
    assert!((end(&d) - 380.).abs() < 0.2);
    d.no_expand_break = true;
    assert!(end(&d) < 200.);
}

#[test]
fn text_goes_round_both_sides_of_a_centred_object() {
    let text = "palabra ".repeat(120);
    let mut a = para(&text);
    let anchor = Anchor { h: (RelativeTo::Margin, Place::Aligned(0.5)), v: (RelativeTo::Text, Place::Offset(0.)), fitting: Wrap::Square, side: WrapSide::Both, behind: false, distance: [0.; 4] };
    a.chunks.insert(0, Run { prop: a.end.clone(), content: RunContent::Object(Arc::new(Object { drawing: Drawing::Stub("x".into()), width: 100., height: 60., anchor: Some(anchor) })) });
    let p = build(&doc(vec![Block::Paragraph(a)]));
    let first: Vec<_> = p[0].texts.iter().filter(|t| &*t.shape.text == "palabra" && (t.y - 20.).abs() < 0.1).collect();
    assert!(first.iter().any(|t| t.x + t.w <= 150.) && first.iter().any(|t| t.x >= 250.), "both sides");
    assert!(first.iter().all(|t| t.x + t.w <= 150.1 || t.x >= 249.9));
    assert_eq!(p[0].texts.iter().filter(|t| &*t.shape.text == "palabra").count(), 120);
}
