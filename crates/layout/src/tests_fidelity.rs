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

#[test]
fn borders_push_the_next_paragraph() {
    let mut a = para("uno");
    let d = |a: &Paragraph| build(&doc(vec![Block::Paragraph(a.clone()), Block::Paragraph(para("dos"))]));
    let before = word(&d(&a)[0], "dos").y;
    a.prop.borders[2] = Some(Side { thickness: 3., color: 0, style: BorderStyle::Simple, space: 4. });
    assert!((word(&d(&a)[0], "dos").y - before - 7.).abs() < 0.1);
}

/// Sections: one column, two that go on to the next page and one column again.
fn columns() -> Document {
    let mut d = doc(vec![Block::Paragraph(para("antes"))]);
    let base = d.sections[0].clone();
    let lines = |n: usize| (0..n).map(|i| Block::Paragraph(para(&format!("l{i}")))).collect::<Vec<_>>();
    let mut s = Section { columns: 2, column_gap: 20., column_line: true, start: Start::Continuous, blocks: lines(62), ..base.clone() };
    let mut mark = para("");
    mark.chunks.clear();
    s.blocks.push(Block::Paragraph(mark));
    d.sections.push(s);
    d.sections.push(Section { start: Start::Continuous, blocks: vec![Block::Paragraph(para("final"))], ..base });
    d
}

#[test]
fn columns_are_balanced_on_the_last_page() {
    let p = build(&columns());
    assert_eq!(p.len(), 2);
    let rest: Vec<_> = p[1].texts.iter().filter(|t| t.shape.text.starts_with('l')).collect();
    let (left, right) = (rest.iter().filter(|t| t.x < 200.).count(), rest.iter().filter(|t| t.x > 200.).count());
    assert!(right > 0 && left >= right && left - right <= 1, "{left} {right}");
    // The end of the section does not leave an empty line.
    let last = rest.iter().map(|t| t.y + t.h).fold(0., f32::max);
    assert!((word(&p[1], "final").y - last).abs() < 0.6);
}

#[test]
fn the_line_between_columns_is_only_in_its_section() {
    let p = build(&columns());
    for (page, others) in p.iter().zip(["antes", "final"]) {
        let v: Vec<_> = page.commands.iter().filter_map(|c| match c {
            Command::Line { x0, y0, x1, y1, .. } if x0 == x1 => Some((*y0, *y1)),
            _ => None,
        }).collect();
        assert_eq!(v.len(), 1);
        let t = word(page, others);
        assert!(v[0].1 <= t.y + 0.6 || v[0].0 >= t.y + t.h - 0.1, "{v:?}");
    }
}

#[test]
fn a_heading_does_not_count_the_height_of_floating_objects() {
    // The heading and a line fit; the object beside the text goes up with them.
    let mut v: Vec<Block> = (0..20).map(|i| Block::Paragraph(para(&format!("l{i}")))).collect();
    let mut h = para("título");
    h.prop.keep_next = true;
    v.push(Block::Paragraph(h));
    let anchor = Anchor { h: (RelativeTo::Margin, Place::Aligned(1.)), v: (RelativeTo::Text, Place::Offset(0.)), fitting: Wrap::Square, side: WrapSide::Both, behind: false, distance: [0.; 4] };
    let mut a = para("texto");
    a.chunks.insert(0, Run { prop: a.end.clone(), content: RunContent::Object(Arc::new(Object { drawing: Drawing::Stub("x".into()), width: 100., height: 100., anchor: Some(anchor) })) });
    v.push(Block::Paragraph(a));
    assert_eq!(build(&doc(v)).len(), 1);
}
