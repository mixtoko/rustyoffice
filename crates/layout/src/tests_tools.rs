//! Hyphenation options and soft hyphens in the line breaker; the side text takes around a frame.
use super::*;
use document::typography::HyphenOptions;
use document::*;

fn par_in(t: &str, lang: u16) -> Paragraph {
    let prop = Arc::new(PropC { font: "Carlito".into(), size: 12., lang, ..Default::default() });
    Paragraph { end: prop.clone(), chunks: vec![Run { prop, content: RunContent::Text(t.into()) }], ..Default::default() }
}
fn doc(b: Vec<Block>) -> Document {
    Document { sections: vec![Section { width: 300., height: 4000., margin: [20.; 4], blocks: b, ..Default::default() }], default_tab: 36., hyphenation: true, ..Default::default() }
}
fn hyphens(d: &Document) -> usize {
    layout(d, &mut Fonts::default()).iter().flat_map(|p| &p.commands).filter(|o| matches!(o, render::Command::Text { shape, .. } if &*shape.text == "-")).count()
}
fn install_patterns() -> u16 {
    let h = spellcheck::hyphen::Hyphenator::parse(b"UTF-8\n1ta\n1pa\n1ma\n1ra\n1ca\n".to_vec()).unwrap();
    spellcheck::hyphen::install("qy-QY", h);
    document::lang::number("qy-QY")
}

#[test]
fn options_limit_zone_and_capitals() {
    let lang = install_patterns();
    let text = "acaparamaratapatacara ".repeat(40);
    let mut d = doc(vec![Block::Paragraph(par_in(&text, lang))]);
    d.hyphen_options = HyphenOptions { zone: 0., limit: 0, no_caps: false };
    let free = hyphens(&d);
    assert!(free > 6, "{free}");
    d.hyphen_options.limit = 1;
    let limited = hyphens(&d);
    assert!(limited > 0 && limited < free, "{limited} {free}");
    // A wide zone leaves more lines unsplit.
    d.hyphen_options = HyphenOptions { zone: 60., limit: 0, no_caps: false };
    assert!(hyphens(&d) < free);
    // Words in capitals are not split when asked.
    let caps = "ACAPARAMARATAPATACARA ".repeat(40);
    let mut d = doc(vec![Block::Paragraph(par_in(&caps, lang))]);
    d.hyphen_options = HyphenOptions { zone: 0., limit: 0, no_caps: false };
    assert!(hyphens(&d) > 0);
    d.hyphen_options.no_caps = true;
    assert_eq!(hyphens(&d), 0);
}

#[test]
fn soft_hyphens_split_only_at_line_ends() {
    let text = "Supercalifragi\u{AD}listicoespiali\u{AD}doso ".repeat(12);
    let mut d = doc(vec![Block::Paragraph(par_in(&text, 0))]);
    d.hyphenation = false;
    let pages = layout(&d, &mut Fonts::default());
    let n = pages.iter().flat_map(|p| &p.commands).filter(|o| matches!(o, render::Command::Text { shape, .. } if &*shape.text == "-")).count();
    assert!(n > 0 && n < 24, "{n}");
    // The text of the page has no hyphens of its own, and the soft ones are not drawn: they
    // are only there, without width, for the cursor.
    let t: String = pages.iter().map(|p| p.text()).collect();
    assert!(!t.contains('-'), "{t}");
    assert!(pages.iter().flat_map(|p| &p.texts).filter(|x| x.shape.text.contains('\u{AD}')).all(|x| x.w == 0.));
    assert!(!pages.iter().flat_map(|p| &p.commands).any(|o| matches!(o, render::Command::Text { shape, .. } if shape.text.contains('\u{AD}'))));
    for x in pages.iter().flat_map(|p| &p.texts) {
        assert!(x.x + x.w <= 281., "{} {}", x.x, x.w);
    }
}

#[test]
fn text_on_one_side_of_a_frame() {
    // A box in a 260 pt column: the text goes on the side asked for.
    let sides = |side| {
        let an = Anchor { h: (RelativeTo::Text, Place::Offset(80.)), v: (RelativeTo::Text, Place::Offset(0.)), fitting: Wrap::Square, side, behind: false, distance: [0.; 4] };
        let o = Object { width: 60., height: 60., anchor: Some(an), drawing: Drawing::Stub("x".into()) };
        let mut p = par_in(&"palabra ".repeat(20), 0);
        p.chunks.insert(0, Run { prop: p.end.clone(), content: RunContent::Object(Arc::new(o)) });
        let pages = layout(&doc(vec![Block::Paragraph(p)]), &mut Fonts::default());
        // Where the lines beside the box start and end.
        let beside: Vec<(f32, f32)> = pages[0].texts.iter().filter(|t| t.y < 70. && !t.shape.text.trim().is_empty()).map(|t| (t.x, t.x + t.w)).collect();
        assert!(!beside.is_empty());
        (beside.iter().map(|b| b.0).fold(f32::MAX, f32::min), beside.iter().map(|b| b.1).fold(0., f32::max))
    };
    // The column starts at 20 and ends at 280; the box takes 100 to 160.
    let (_, right_end) = sides(WrapSide::Left);
    assert!(right_end <= 101., "solo a la izquierda: {right_end}");
    let (left_start, _) = sides(WrapSide::Right);
    assert!(left_start >= 159., "solo a la derecha: {left_start}");
    // Both: the wider side, the right one (120 pt against 80).
    let (left_start, _) = sides(WrapSide::Both);
    assert!(left_start >= 159.);
}
