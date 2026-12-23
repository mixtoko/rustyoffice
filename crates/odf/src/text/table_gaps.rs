//! Tables that follow one another. In ODF they are two; Word joins them into one, so an empty
//! paragraph goes between them, as high as the space they leave. It is not of the document: it is
//! marked, and goes away on the way back.
use super::dom::E;
use super::model::*;

/// The least that Word takes as a line.
const LEAST: f32 = 1.;

/// The table that a block is, if it stays in its place.
fn table(b: &Block) -> Option<&Table> {
    if let Block::T(t) = b { Some(t).filter(|t| t.float.is_none()) } else { None }
}
/// Whatever is between two tables that touch: the ends of named sections.
fn seen(b: &&Block) -> bool {
    !matches!(b, Block::Open(_) | Block::Close(_))
}

/// The space between the table `k` and the one just before it.
pub(super) fn before(bs: &[Block], k: usize) -> Option<f32> {
    let this = table(&bs[k])?;
    let last = bs[..k].iter().rev().find(seen).and_then(table)?;
    Some((last.space[1].max(0.) + this.space[0].max(0.)).clamp(LEAST, 1000.))
}
/// The spaces that the table `k` says itself: not those next to another one.
pub(super) fn spaces(bs: &[Block], k: usize) -> [f32; 2] {
    let Some(t) = table(&bs[k]) else {
        return if let Block::T(t) = &bs[k] { t.space } else { [0.; 2] };
    };
    let after = bs[k + 1..].iter().find(seen).and_then(table).is_some();
    [if before(bs, k).is_some() { 0. } else { t.space[0] }, if after { 0. } else { t.space[1] }]
}

pub(super) fn word(gap: f32) -> String {
    let h = (gap * 20.).round() as i32;
    format!("<w:p ro:gap=\"{h}\"><w:pPr><w:widowControl w:val=\"0\"/><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"{h}\" w:lineRule=\"exact\"/><w:ind w:left=\"0\" w:right=\"0\" w:firstLine=\"0\"/><w:rPr><w:sz w:val=\"2\"/></w:rPr></w:pPr></w:p>")
}

/// Whether a paragraph is one of those, still empty; its space goes to the table before it.
pub(super) fn take(p: &E, blocks: &mut [Block]) -> bool {
    let Some(h) = p.attr("ro:gap").and_then(|h| h.parse::<f32>().ok()).filter(|h| h.is_finite()) else { return false };
    if p.elems().any(|c| !matches!(c.n.as_str(), "w:pPr" | "w:proofErr")) || p.path(&["w:pPr", "w:sectPr"]).is_some() {
        return false;
    }
    let Some(Block::T(t)) = blocks.iter_mut().rev().find(|b| seen(&&**b)) else { return false };
    t.space[1] = if h > LEAST * 20. { (h / 20.).min(1000.) } else { 0. };
    true
}
