//! Word's picture watermark: an image behind the text of every page, washed out.
use crate::Drawing;
use ooxml::xml::Node;

/// How much of the page shows through a washed-out picture (the white veil over it).
pub const WASHOUT: f32 = 0.7;

/// A VML image (`v:imagedata`) with Word's washout (`gain` and `blacklevel`).
pub fn washed_vml(_shape: &Node, data: &Node, d: Drawing) -> Drawing {
    let washed = data.attr("gain").is_some() && data.attr("blacklevel").is_some();
    if washed && matches!(d, Drawing::Image { .. }) {
        Drawing::Washout(Box::new(d))
    } else {
        d
    }
}
/// A DrawingML picture made lighter and with less contrast (`a:lum bright` up, `contrast` down).
pub fn washed_dml(blip: &Node) -> bool {
    blip.child("lum").is_some_and(|l| l.num::<i64>("bright").unwrap_or(0) > 0 && l.num::<i64>("contrast").unwrap_or(0) < 0)
}
