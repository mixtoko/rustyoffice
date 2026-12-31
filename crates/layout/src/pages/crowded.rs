//! Headers and footers so tall that together they leave no room for the text of the page. As in
//! LibreOffice, the text keeps a line of its own and what does not fit of them is not drawn.
use super::*;

/// The least that a header and a footer leave for the text.
const LEAST: f32 = 30.;

/// How tall the text of a header or footer is, without what floats, and its tallest piece.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(super) struct Tall {
    pub all: f32,
    one: f32,
}
impl Tall {
    pub fn of(v: &[Piece]) -> Tall {
        Tall { all: v.iter().map(|p| p.height).sum(), one: v.iter().map(|p| p.height).fold(0., f32::max) }
    }
}
/// How far from the edge of the paper the text is with a header or a footer so tall.
pub(super) fn edge(s: &Section, footer: bool, h: f32) -> f32 {
    let (margin, dist) = if footer { (s.margin[2], s.footer_dist) } else { (s.margin[0], s.header_dist) };
    if h > 0. && !s.exact[footer as usize] { margin.max(dist + h) } else { margin }
}
/// Where the text of a page begins and ends with a header and a footer of these heights.
fn edges(s: &Section, [header, footer]: [f32; 2]) -> (f32, f32) {
    (edge(s, false, header), s.height - edge(s, true, footer))
}
/// Where it begins and ends when they have to be cut. Not if what fills them is a picture or a row
/// that cannot be parted: then the text goes over it.
fn shared(s: &Section, v: [Tall; 2]) -> Option<(f32, f32)> {
    let (from, to) = edges(s, v.map(|t| t.all));
    let margins = [0, 2].map(|i| s.margin[i].min(s.height * 0.4));
    let end = s.height - margins[1];
    if to - from >= LEAST || v.iter().all(|t| t.all <= 0.) || v.iter().any(|t| t.one > s.height * 0.25) || end - margins[0] < LEAST {
        return None;
    }
    let from = from.min(end - LEAST).max(margins[0]);
    Some((from, to.clamp(from + LEAST, end)))
}
/// The height the header and the footer keep, if they have to be cut.
pub(super) fn rooms(s: &Section, v: [Tall; 2]) -> Option<[f32; 2]> {
    let (from, to) = shared(s, v)?;
    let room = [from - s.header_dist, s.height - s.footer_dist - to].map(|h| h.max(0.));
    // One with an exact margin goes over the text, and is whole.
    Some([0, 1].map(|k| if s.exact[k] { f32::INFINITY } else { room[k] }))
}
/// Where the text of a page begins and ends: `whole` are the heights with what floats and pushes
/// the text, `flow` those of the text alone.
pub(super) fn place(s: &Section, whole: [f32; 2], flow: [Tall; 2]) -> (f32, f32) {
    let (from, to) = edges(s, whole);
    if to - from >= LEAST {
        return (from, to);
    }
    // What floats and takes the whole page is under the text, or there would be no text at all.
    shared(s, flow).unwrap_or((s.margin[0].min(s.height * 0.4), s.height - s.margin[2].min(s.height * 0.4)))
}

#[cfg(test)]
mod tests {
    use crate::{layout, Page};
    use document::{Block, Document, Paragraph, Run, RunContent};
    use std::sync::Arc;

    fn lines(n: usize, what: &str) -> Vec<Block> {
        (0..n).map(|i| Block::Paragraph(Paragraph { chunks: vec![Run { prop: Default::default(), content: RunContent::Text(format!("{what}{i}").into()) }], ..Default::default() })).collect()
    }
    fn document(header: Vec<Block>, footer: Vec<Block>, body: usize) -> Document {
        let mut d = document::edit::Editor::blank().doc.clone();
        let s = &mut d.sections[0];
        (s.width, s.height, s.margin, s.header_dist, s.footer_dist) = (400., 500., [40.; 4], 20., 20.);
        s.headers[0] = (!header.is_empty()).then(|| Arc::new(header));
        s.footers[0] = (!footer.is_empty()).then(|| Arc::new(footer));
        s.blocks = lines(body, "body");
        d
    }
    fn pages(header: usize, footer: usize, body: usize) -> Vec<Page> {
        layout(&document(lines(header, "head"), lines(footer, "foot"), body), &mut Default::default())
    }
    /// From where to where the texts that begin so go, and how many there are.
    fn band(p: &Page, what: &str) -> (f32, f32, usize) {
        let v: Vec<_> = p.texts.iter().filter(|t| t.shape.text.starts_with(what)).collect();
        (v.iter().map(|t| t.y).fold(f32::MAX, f32::min), v.iter().map(|t| t.y + t.h).fold(0., f32::max), v.len())
    }

    #[test]
    fn a_header_and_a_footer_as_tall_as_the_page_are_never_on_the_text() {
        for (header, footer) in [(20, 0), (60, 0), (0, 20), (0, 60), (22, 22), (60, 60), (60, 1), (1, 60)] {
            let p = pages(header, footer, 6);
            let mut seen = 0;
            for g in &p {
                let (h, b, f) = (band(g, "head"), band(g, "body"), band(g, "foot"));
                assert!(b.2 > 0 && b.0 >= h.1 - 0.5 && b.1 <= f.0 + 0.5, "{header} {footer}: {h:?} {b:?} {f:?}");
                assert!(header == 0 || h.2 > 0 && h.0 >= 20.);
                assert!(footer == 0 || footer > 40 && header > 40 || f.2 > 0 && f.1 <= 480.5, "{f:?}");
                seen += b.2;
            }
            assert_eq!(seen, 6, "{header} {footer}");
            // What is there of them is its beginning.
            for (n, what) in [(header, "head0"), (footer, "foot0")] {
                assert!(n == 0 || n > 40 && header + footer > 100 || p[0].texts.iter().any(|t| t.shape.text.trim() == what), "{header} {footer} {what}");
            }
        }
        // One that fits is all there.
        assert_eq!(band(&pages(10, 0, 3)[0], "head").2, 10);
    }

    /// With an exact margin the header goes over the text, whole, and the other one still pushes it.
    #[test]
    fn an_exact_margin_is_what_it_says() {
        for (header, footer) in [(10, 10), (20, 5), (60, 60)] {
            let mut d = document(lines(header, "head"), lines(footer, "foot"), 60);
            d.sections[0].exact = [true, false];
            let p = layout(&d, &mut Default::default());
            let b = band(&p[0], "body");
            assert!((b.0 - 40.).abs() < 1. && b.0 < band(&p[0], "head").1, "{b:?}");
            assert!(b.1 <= band(&p[0], "foot").0 + 0.5);
            d.sections[0].exact = [true; 2];
            let p = layout(&d, &mut Default::default());
            assert!(band(&p[0], "body").1 > band(&p[0], "foot").0 && band(&p[0], "body").1 <= 460.5);
        }
    }

    /// A picture that takes the page does not leave it without text, and what is typed in a header that is
    /// cut is drawn as when all is laid out.
    #[test]
    fn what_cannot_be_parted_is_under_the_text_and_a_cut_header_is_drawn_again_alone() {
        let mut head = lines(1, "head");
        let Block::Paragraph(p) = &mut head[0] else { unreachable!() };
        let object = document::Object { around: [0.; 4], map: None, alt: String::new(), width: 100., height: 480., anchor: None, drawing: document::Drawing::Stub("x".into()) };
        p.chunks.push(Run { prop: Default::default(), content: RunContent::Object(Arc::new(object)) });
        let p = layout(&document(head, vec![], 6), &mut Default::default());
        assert!(p.len() == 1 && band(&p[0], "body").2 == 6);

        let mut f = Default::default();
        let mut d = document(lines(60, "head"), lines(3, "foot"), 8);
        let (mut p, mut h) = crate::layout_editable(&d, &mut f);
        let mut more = lines(60, "head");
        more[1] = lines(1, "changed").remove(0);
        d.sections[0].headers[0] = Some(Arc::new(more));
        assert!(crate::heads_stay(&d, &mut f, &mut h), "it is as tall as before");
        crate::redo_heads(&d, &mut f, &mut p, &mut h);
        let seen = |p: &[Page]| p.iter().map(|p| p.texts.iter().map(|t| (t.shape.text.to_string(), t.y.to_bits())).collect::<Vec<_>>()).collect::<Vec<_>>();
        assert!(p.len() > 1 && band(&p[0], "changed").2 == 1);
        assert_eq!(seen(&p), seen(&layout(&d, &mut f)));
    }
}
