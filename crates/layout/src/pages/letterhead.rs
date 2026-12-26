//! The objects of the header and the footer that reach the text of the page.
use super::{Engine, Excluded};
use document::WrapSide;
use std::sync::Arc;

/// Less than this part of a column beside an object is no place for text.
const NARROW: f32 = 1. / 3.;

/// How much height of the text, from `from` to `to`, the objects leave with room enough beside them
/// in a column that starts at `x` and is `w` wide.
fn left_by(v: &[Excluded], (from, to): (f32, f32), (x, w): (f32, f32)) -> f32 {
    let mut cuts: Vec<f32> = v.iter().flat_map(|e| [e.bbox[1], e.bbox[1] + e.bbox[3]]).chain([from, to]).map(|y| y.clamp(from, to)).collect();
    cuts.sort_by(f32::total_cmp);
    let open = |y0: f32, y1: f32| {
        let (mut a, mut b) = (x, x + w);
        for e in v.iter().filter(|e| e.bbox[1] < y1 && e.bbox[1] + e.bbox[3] > y0) {
            let (e0, e1) = (e.bbox[0], e.bbox[0] + e.bbox[2]);
            if e0 >= b || e1 <= a {
                continue;
            }
            // The side the text takes, as when it is placed.
            match e.side {
                WrapSide::Left => b = e0,
                WrapSide::Right => a = e1,
                _ if e0 - a >= b - e1 => b = e0,
                _ => a = e1,
            }
        }
        b - a >= (w * NARROW).max(40.)
    };
    cuts.windows(2).filter(|c| c[1] - c[0] > 0.01 && open(c[0], c[1])).map(|c| c[1] - c[0]).sum()
}

impl Engine<'_> {
    /// Those of the page that starts. One that takes the room of half the text, or all of them
    /// if together they do, is ignored: every page would be almost empty.
    pub(super) fn beside_story(&self) -> Vec<Excluded> {
        let Some(p) = self.page_list.last().filter(|_| !self.story_boxes.is_empty()) else { return vec![] };
        let s = self.doc.shape(p.sec);
        let half = (self.floor - self.ceiling) / 2.;
        let columns: Vec<(f32, f32)> = (0..s.columns.max(1)).map(|c| s.column(c)).map(|(x, w)| (self.margins()[3] + x, w)).collect();
        let fits = |v: &[Excluded]| columns.iter().map(|c| left_by(v, (self.ceiling, self.floor), *c)).sum::<f32>() >= half * columns.len() as f32;
        let mut v = vec![];
        for footer in [false, true] {
            let Some(z) = self.area(footer, p) else { continue };
            let all = self.story_boxes.get(&(Arc::as_ptr(&z) as usize, p.sec, footer)).into_iter().flatten();
            v.extend(all.filter(|e| e.bbox[1] + e.bbox[3] > self.ceiling && e.bbox[1] < self.floor && fits(std::slice::from_ref(*e))).cloned());
        }
        if fits(&v) { v } else { vec![] }
    }
}
