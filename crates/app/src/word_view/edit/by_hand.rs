//! The lines of a page that were drawn by hand.
use super::*;
use document::Drawing;
use ooxml::xml::Node;

/// Where a line goes on its paper.
pub type Line = Vec<(f32, f32)>;

/// The lines of an outline in its box, that is turned over its centre and mirrored.
pub fn lines_of(g: &Node, [x, y, w, h]: [f32; 4], turn: f32, flip: (bool, bool)) -> Vec<Line> {
    let (s, c) = turn.to_radians().sin_cos();
    let at = |p: (f32, f32)| {
        let (a, b) = (if flip.0 { w - p.0 } else { p.0 } - w / 2., if flip.1 { h - p.1 } else { p.1 } - h / 2.);
        (x + w / 2. + a * c - b * s, y + h / 2. + a * s + b * c)
    };
    render::geometry::custom(g, w, h).into_iter().flat_map(|p| p.contours).map(|c| c.0.into_iter().map(at).collect()).collect()
}
impl WordView {
    /// Those of a page that can be changed, by the number of its object, and how thick they are.
    pub fn lines_by_hand(&self, page_idx: usize) -> Vec<(u32, Vec<Line>, f32)> {
        let (Some(e), Some(g)) = (self.editor(), self.pages.get(page_idx)) else { return vec![] };
        let one = |o: &layout::PageObject| {
            let Drawing::Art(a) = &object_in(e.paragraph(o.source.p)?, o.source.begin)?.drawing else { return None };
            let line = a.line.as_ref().filter(|_| a.fill.is_none() && a.inside.is_none() && a.warp.is_none() && a.geometry.is("custGeom"))?;
            Some((self.seen(page_idx, o)?.id, lines_of(&a.geometry, o.bbox, a.rotation, a.flip), line.thickness))
        };
        g.objects.iter().filter(|o| o.source.p != 0).filter_map(one).collect()
    }
}
