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
        let an = Anchor { h: (RelativeTo::Text, Place::Offset(80.)), v: (RelativeTo::Text, Place::Offset(0.)), fitting: Wrap::Square, side, behind: false, depth: 0, distance: [0.; 4], contour: None };
        let o = Object { around: [0.; 4], map: None, alt: String::new(), width: 60., height: 60., anchor: Some(an), drawing: Drawing::Stub("x".into()) };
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
    // Both, as there is room; the largest, the right one (120 pt against 80).
    let (left_start, right_end) = sides(WrapSide::Both);
    assert!(left_start < 21. && right_end > 200.);
    let (left_start, _) = sides(WrapSide::Largest);
    assert!(left_start >= 159.);
}

/// Where every label of a sheet is printed, from the borders drawn around it: the measures of
/// the maker within a tenth of a millimetre, and always one page.
#[test]
fn labels_are_where_the_paper_has_them() {
    use document::mailings::{lines, Fill, CARDS, LABELS};
    let mut f = Fonts::default();
    for s in LABELS.iter().chain(&CARDS) {
        let mut q = s.document(document::blank::template(), &lines("uno\ndos", 7.), Fill::All, true).unwrap();
        let p = layout(&Document::from_package(&mut q).unwrap(), &mut f);
        assert_eq!(p.len(), 1, "{}", s.name);
        assert_eq!(p[0].text().matches("uno").count(), s.count(), "{}", s.name);
        let mm = |v: f32| v as f64 / 72. * 25.4;
        // Lines as [x, y, w, h] in millimetres.
        let edges: Vec<[f64; 4]> = p[0]
            .commands
            .iter()
            .filter_map(|c| match c {
                Command::Line { x0, y0, x1, y1, .. } => Some([x0.min(*x1), y0.min(*y1), (x1 - x0).abs(), (y1 - y0).abs()].map(mm)),
                _ => None,
            })
            .collect();
        let (vertical, horizontal): (Vec<_>, Vec<_>) = edges.into_iter().partition(|e| e[3] > e[2]);
        // The last row of a sheet without a margin loses the paragraph that ends the document.
        let slack = |r: usize| if r + 1 == s.rows && s.top + s.pitch.1 * r as f64 + s.height > s.paper.1 - 1. { 0.6 } else { 0.1 };
        for (r, c) in (0..s.rows).flat_map(|r| (0..s.cols).map(move |c| (r, c))) {
            let (x, y) = (s.left + s.pitch.0 * c as f64, s.top + s.pitch.1 * r as f64);
            let (cx, cy) = (x + s.width / 2., y + s.height / 2.);
            for x in [x, x + s.width] {
                assert!(vertical.iter().any(|e| (e[0] + e[2] / 2. - x).abs() < 0.1 && e[1] < cy && e[1] + e[3] > cy), "{} {r} {c}: x {x} {vertical:?}", s.name);
            }
            for (y, slack) in [(y, 0.1), (y + s.height, slack(r))] {
                assert!(horizontal.iter().any(|e| (e[1] + e[3] / 2. - y).abs() < slack && e[0] < cx && e[0] + e[2] > cx), "{} {r} {c}: y {y} {horizontal:?}", s.name);
            }
        }
    }
}

#[test]
fn envelope_text_is_at_its_position() {
    use document::mailings::{Envelope, ENVELOPES};
    for (name, w, h) in ENVELOPES {
        for (width, height) in [(w, h), (h, w)] {
            let (to_pos, from_pos) = Envelope::positions(width, height);
            let v = Envelope { width, height, to: "Destino\nCalle\nVigo".into(), from: "Origen\nCalle".into(), to_pos, from_pos };
            let mut q = v.document(document::blank::template()).unwrap();
            let p = layout(&Document::from_package(&mut q).unwrap(), &mut Fonts::default());
            assert_eq!(p.len(), 1, "{name}");
            assert!((p[0].width as f64 - width / 25.4 * 72.).abs() < 0.1 && (p[0].height as f64 - height / 25.4 * 72.).abs() < 0.1);
            for (t, pos) in [("Destino", to_pos), ("Origen", from_pos)] {
                let x = p[0].texts.iter().find(|x| x.shape.text.starts_with(t)).unwrap();
                let (a, b) = (x.x as f64 / 72. * 25.4, x.y as f64 / 72. * 25.4);
                assert!((a - pos.0).abs() < 0.2 && (b - pos.1).abs() < 0.3, "{name} {t}: {a} {b} {pos:?}");
            }
        }
    }
}

/// The numbers of a list ("ii.", "bb)") are no words to look for in a dictionary.
#[test]
fn list_markers_are_not_spell_checked() {
    let mut p = par_in("texto", document::lang::number("es-ES"));
    p.id = 7;
    p.mark = Some(Mark { picture: None, text: "ii.".into(), number: (0, 2), prop: p.end.clone(), align: Align::Left, tab: true, space: false });
    let pages = layout(&doc(vec![Block::Paragraph(p)]), &mut Fonts::default());
    let of = |own: bool| pages[0].texts.iter().filter(|t| !t.shape.text.trim().is_empty() && (t.source.p != 0) == own).map(|t| t.source.lang).collect::<Vec<_>>();
    assert_eq!((of(false), of(true)), (vec![document::lang::NO_PROOFING], vec![document::lang::number("es-ES")]));
}
