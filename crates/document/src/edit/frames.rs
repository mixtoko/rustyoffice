//! Position of a floating frame (text box, shape or image): what it is placed against, how far,
//! and the side the text goes on.
use super::objects::{emu, frame, frame_mut, from_emu, ANCHOR_ORDER};
use super::*;
use crate::Place;

/// Where a floating object is: each axis against the page, the margin or the text (column across,
/// paragraph down), at a distance in points or to one side; and the side of it the text takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FramePosition {
    pub h: (RelativeTo, Place),
    pub v: (RelativeTo, Place),
    pub side: WrapSide,
    /// Between it and the text: top, right, bottom and left.
    pub distance: [f32; 4],
}

const DISTANCES: [&str; 4] = ["distT", "distR", "distB", "distL"];

fn relative(v: Option<&str>) -> RelativeTo {
    match v {
        Some("page") => RelativeTo::Page,
        Some("margin") => RelativeTo::Margin,
        Some(x) if x.ends_with("Margin") => RelativeTo::Page,
        _ => RelativeTo::Text,
    }
}

impl Editor {
    /// The position of a floating object; `None` if it is in line with the text.
    pub fn frame_position(&self, id: u32) -> Option<FramePosition> {
        let d = self.root(id).find(id).filter(|e| e.is("drawing"))?;
        let m = frame(d).filter(|m| m.is("anchor"))?;
        let axis = |k: &str| {
            let p = m.child(k);
            let off = p.and_then(|p| p.child("posOffset")).and_then(|o| o.text().trim().parse::<f32>().ok()).filter(|v| v.is_finite()).map_or(0., |v| v / 12700.);
            let place = match p.and_then(|p| p.child("align")).map(|a| a.text()).as_deref().map(str::trim) {
                Some("center") => Place::Aligned(0.5),
                Some("right" | "bottom" | "outside") => Place::Aligned(1.),
                Some(_) => Place::Aligned(0.),
                None => Place::Offset(off),
            };
            (relative(p.and_then(|p| p.attr("relativeFrom")).as_deref()), place)
        };
        let side = ["wrapSquare", "wrapTight", "wrapThrough"].iter().find_map(|k| m.child(k)).map_or(WrapSide::Both, |w| crate::wrap_side(w.attr("wrapText").as_deref()));
        Some(FramePosition { h: axis("positionH"), v: axis("positionV"), side, distance: DISTANCES.map(|k| from_emu(m, k).max(0.)) })
    }

    /// Places a floating object against the page, the margin or the text, and chooses the side
    /// the text goes on when it is wrapped around.
    pub fn set_frame_position(&mut self, sel: Selection, id: u32, f: &FramePosition) -> R<Selection> {
        let f = *f;
        let before = self.frame_position(id);
        if before == Some(f) {
            return Ok(sel);
        }
        self.with_drawing(sel, id, |e, d| {
            let m = frame_mut(d).ok_or("dibujo no válido")?;
            if !m.is("anchor") {
                return Err("el objeto está en línea con el texto: elige antes otro ajuste".into());
            }
            let pre = m.prefix().to_string();
            for (k, (rel, v), vertical) in [("positionH", f.h, false), ("positionV", f.v, true)] {
                // What it is measured from may be something not known here (a margin of odd pages): it stays.
                if before.is_some_and(|b| (rel, v) == if vertical { b.v } else { b.h }) {
                    continue;
                }
                let name = match rel {
                    RelativeTo::Page => "page",
                    RelativeTo::Margin => "margin",
                    RelativeTo::Text if vertical => "paragraph",
                    RelativeTo::Text => "column",
                };
                let mut n = match m.child(k) {
                    Some(n) => n.clone(),
                    None => e.tree.from_text(&format!("<{pre}:{k}/>")),
                };
                n.set_attr("relativeFrom", name);
                n.children.retain(|h| !matches!(h, Child::E(e) if e.is("align") || e.is("posOffset")));
                let o = e.tree.from_text(&match v {
                    Place::Offset(v) => format!("<{pre}:posOffset>{}</{pre}:posOffset>", emu(v.clamp(-2000., 4000.))),
                    Place::Aligned(a) => {
                        let names = if vertical { ["top", "center", "bottom"] } else { ["left", "center", "right"] };
                        format!("<{pre}:align>{}</{pre}:align>", names[(a.clamp(0., 1.) * 2.).round() as usize])
                    }
                });
                n.children.push(Child::E(o));
                m.remove(k);
                insert(m, n, ANCHOR_ORDER);
            }
            let side = match f.side {
                WrapSide::Both => "bothSides",
                WrapSide::Left => "left",
                WrapSide::Right => "right",
                WrapSide::Largest => "largest",
            };
            for w in m.elems_mut().filter(|w| w.is("wrapSquare") || w.is("wrapTight") || w.is("wrapThrough")) {
                w.set_attr("wrapText", side);
                // It may say them too, and Word reads the ones of the anchor.
                DISTANCES.iter().for_each(|k| w.remove_attr(k));
            }
            for (k, v) in DISTANCES.iter().zip(f.distance) {
                m.set_attr(k, &emu(v.clamp(0., 500.)));
            }
            Ok(())
        })
    }
}
