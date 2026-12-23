use super::*;
use document::typography::{DropCap, LineNumbers};
use document::*;

fn par_in(t: &str, lang: u16) -> Paragraph {
    let prop = Arc::new(PropC { font: "Carlito".into(), size: 12., lang, ..Default::default() });
    let mut p = Paragraph { end: prop.clone(), ..Default::default() };
    if !t.is_empty() {
        p.chunks.push(Run { prop, content: RunContent::Text(t.into()) });
    }
    p
}
fn doc(b: Vec<Block>) -> Document {
    Document { sections: vec![Section { width: 300., height: 400., margin: [20.; 4], blocks: b, ..Default::default() }], default_tab: 36., ..Default::default() }
}
fn lay(d: &Document) -> Vec<Page> {
    layout(d, &mut Fonts::default())
}
fn hyphens(p: &[Page]) -> usize {
    p.iter().flat_map(|p| &p.commands).filter(|o| matches!(o, render::Command::Text { shape, .. } if &*shape.text == "-")).count()
}
fn words(p: &[Page]) -> String {
    p.iter().map(|p| p.text()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn install_patterns() -> u16 {
    let h = spellcheck::hyphen::Hyphenator::parse(b"UTF-8\n1ta\n1pa\n1ma\n1ra\n1ca\n".to_vec()).unwrap();
    spellcheck::hyphen::install("qx-QX", h);
    document::lang::number("qx-QX")
}

#[test]
fn hyphenation_splits_long_words_only_when_on() {
    let lang = install_patterns();
    let text = "acaparamaratapatacara ".repeat(30);
    let mut q = par_in(&text, lang);
    q.prop.align = Align::Justified;
    let mut d = doc(vec![Block::Paragraph(q.clone())]);
    assert_eq!(hyphens(&lay(&d)), 0);
    d.hyphenation = true;
    let p = lay(&d);
    assert!(hyphens(&p) > 3, "{}", hyphens(&p));
    // The text of the page is still the document's: the hyphens are only drawn.
    assert_eq!(words(&p), text.trim());
    // Lines end close to the margin and never beyond it.
    for t in p.iter().flat_map(|p| &p.texts) {
        assert!(t.x + t.w <= 280.5, "{} {}", t.x, t.w);
    }
    // The paragraph can refuse it.
    let mut r = q.clone();
    r.prop.no_hyphenation = true;
    d.sections[0].blocks = vec![Block::Paragraph(r)];
    assert_eq!(hyphens(&lay(&d)), 0);
}

#[test]
fn drop_cap_pushes_the_first_lines() {
    let mut frame = par_in("L", 0);
    frame.id = 7;
    frame.prop.drop_cap = Some(DropCap { lines: 3, distance: 4., margin: false });
    let body = par_in(&"orem ipsum dolor sit amet consectetur ".repeat(12), 0);
    let d = doc(vec![Block::Paragraph(frame), Block::Paragraph(body)]);
    let p = lay(&d);
    let big = p[0].commands.iter().find_map(|o| match o {
        render::Command::Text { size, shape, x, .. } if &*shape.text == "L" => Some((*size, *x)),
        _ => None,
    });
    let (size, x) = big.expect("the letter is drawn");
    assert!(size > 30., "{size}");
    assert!((x - 20.).abs() < 0.5);
    let mut ys: Vec<f32> = p[0].texts.iter().filter(|t| t.source.p != 7).map(|t| t.y).collect();
    ys.dedup();
    let left = |y: f32| p[0].texts.iter().filter(|t| t.y == y && t.source.p != 7).map(|t| t.x).fold(f32::MAX, f32::min);
    for y in &ys[..3] {
        assert!(left(*y) > 40., "{}", left(*y));
    }
    assert!((left(ys[3]) - 20.).abs() < 0.5);
    // The letter can be clicked: it is the text of its own paragraph.
    assert!(p[0].texts.iter().any(|t| t.source.p == 7 && &*t.shape.text == "L"));
    assert_eq!(words(&p).chars().next(), Some('L'));
}

#[test]
fn line_numbers_in_the_margin() {
    let mut d = doc(vec![Block::Paragraph(par_in(&"palabra ".repeat(80), 0))]);
    d.sections[0].line_numbers = Some(LineNumbers { count_by: 2, ..Default::default() });
    let p = lay(&d);
    let nums: Vec<String> = p[0].commands.iter().filter_map(|o| match o {
        render::Command::Text { shape, x, .. } if *x < 20. => Some(shape.text.to_string()),
        _ => None,
    }).collect();
    assert!(nums.len() >= 3);
    assert_eq!(&nums[..3], ["2", "4", "6"]);
    // Not part of the text.
    assert!(!words(&p).contains('2'));
}

#[test]
fn unequal_columns_have_their_widths() {
    let mut d = doc(vec![Block::Paragraph(par_in(&"palabra ".repeat(400), 0))]);
    let s = &mut d.sections[0];
    s.columns = 2;
    s.column_widths = vec![(60., 20.), (180., 0.)];
    let p = lay(&d);
    let xs: Vec<f32> = p[0].texts.iter().map(|t| t.x).collect();
    let second = xs.iter().copied().filter(|x| *x > 85.).fold(f32::MAX, f32::min);
    assert!((second - 100.).abs() < 0.5, "{second}");
    assert!(p[0].texts.iter().filter(|t| t.x < 90.).all(|t| t.x + t.w <= 80.5));
}

#[test]
fn live_fields_show_the_document_data() {
    let mut q = par_in("De ", 0);
    q.chunks.push(Run { prop: q.end.clone(), content: RunContent::Field(Arc::new(fields::Field { kind: fields::LiveField::Title, cached: "viejo".into(), case: None })) });
    let mut d = doc(vec![Block::Paragraph(q)]);
    d.field_data.title = "Informe anual".into();
    assert_eq!(words(&lay(&d)), "De Informe anual");
}

/// A frame of Word: its paragraphs go together where it says, and the text goes round them.
#[test]
fn frames_have_a_place_of_their_own() {
    use document::typography::Frame;
    let frame = Frame { h: (RelativeTo::Page, Place::Aligned(1.)), v: (RelativeTo::Page, Place::Offset(50.)), width: Some(100.), height: 0., exact: false, distance: [5., 0.], fitting: Wrap::Square };
    let framed = |t: &str, id: u32, f: &Frame| {
        let mut p = par_in(t, 0);
        p.id = id;
        p.prop.frame = Some(Arc::new(f.clone()));
        Block::Paragraph(p)
    };
    let mut body = par_in(&"lorem ipsum dolor sit amet ".repeat(20), 0);
    body.id = 9;
    let blocks = |f: &Frame| vec![framed("Uno", 1, f), framed("Dos", 2, f), Block::Paragraph(body.clone())];
    let p = lay(&doc(blocks(&frame)));
    let at = |p: &[Page], id: u32| p[0].texts.iter().find(|t| t.source.p == id).map(|t| (t.x, t.y)).unwrap();
    let (a, b) = (at(&p, 1), at(&p, 2));
    assert!((a.0 - 200.).abs() < 0.5 && (a.1 - 50.).abs() < 2. && a.0 == b.0 && b.1 > a.1 + 8., "{a:?} {b:?}");
    // The text starts where it would without it, and the lines beside it are shorter.
    assert!((at(&p, 9).1 - 20.).abs() < 2.);
    let end = |y0: f32, y1: f32| p[0].texts.iter().filter(|t| t.source.p == 9 && t.y > y0 && t.y < y1).map(|t| t.x + t.w).fold(0f32, f32::max);
    assert!(end(50., 60.) <= 195.5 && end(100., 200.) > 210., "{} {}", end(50., 60.), end(100., 200.));
    // As wide as its text, and nothing beside it.
    let alone = Frame { h: (RelativeTo::Text, Place::Offset(0.)), v: (RelativeTo::Text, Place::Offset(0.)), width: None, height: 60., fitting: Wrap::TopAndBottom, ..frame.clone() };
    let p = lay(&doc(blocks(&alone)));
    assert!((at(&p, 9).1 - 80.).abs() < 2., "{:?}", at(&p, 9));
    // In a header, at the right of the margin.
    let mut d = doc(vec![Block::Paragraph(body.clone())]);
    let number = Frame { h: (RelativeTo::Margin, Place::Aligned(1.)), v: (RelativeTo::Text, Place::Offset(0.)), width: None, ..frame };
    d.sections[0].header_dist = 5.;
    d.sections[0].headers[0] = Some(vec![framed("7", 3, &number), Block::Paragraph(par_in("Cabecera", 0))].into());
    let p = lay(&d);
    let t = p[0].texts.iter().find(|t| &*t.shape.text == "7").unwrap();
    assert!((t.x + t.w - 280.).abs() < 1.5 && t.y < 10., "{} {}", t.x, t.y);
}
