//! What the text goes round of an object: the outline of a shape, or of what is seen of a picture,
//! in place of its box. Who knows how they are drawn finds it (`Editor::figured`).
use super::objects::{figure, frame, frame_mut, insert_wrap};
use super::*;
use ooxml::contour::Contour;

/// What an object has an outline of.
pub enum Figured {
    /// Its `prstGeom` or `custGeom` and its size.
    Shape(ooxml::xml::Node, (f32, f32)),
    /// Its bytes and the part hidden on each side: left, top, right and bottom.
    Picture(Vec<u8>, [f32; 4]),
}
impl Editor {
    pub fn figured(&mut self, id: u32) -> Option<Figured> {
        let i = self.object_info(id)?;
        let shape = {
            let d = self.drawing(id)?;
            let sp = figure(frame(&d)?)?.child("spPr")?;
            let g = sp.child("custGeom").or_else(|| sp.child("prstGeom"))?;
            (!g.is("prstGeom") || g.attr("prst").is_some_and(|p| p != "rect")).then(|| g.to_node())
        };
        match shape {
            Some(g) => Some(Figured::Shape(g, (i.width, i.height))),
            None if i.image => Some(Figured::Picture(self.image_data(id)?.0, i.clip)),
            None => None,
        }
    }
    /// What the text goes round of an object, if it is not its box.
    pub fn contour(&self, id: u32) -> Option<Contour> {
        Contour::of_anchor(&frame(&*self.drawing(id)?)?.to_node())
    }
    /// The text goes round those corners, in parts of the box of the object, or round the box. An
    /// outline that somebody made by hand stays as it is.
    pub fn wrap_round(&mut self, sel: Selection, id: u32, corners: Option<Vec<[f32; 2]>>) -> R<Selection> {
        let had = self.contour(id);
        if had.as_ref().is_some_and(|c| c.edited) {
            return Ok(sel);
        }
        let new = corners.and_then(|c| Contour::new(c, had.as_ref().is_some_and(|c| c.through), false)).unwrap_or_else(Contour::whole);
        // As they are written, they are rounded.
        let same = |h: &Contour| h.points.len() == new.points.len() && h.points.iter().flatten().zip(new.points.iter().flatten()).all(|(a, b)| (a - b).abs() < 1e-4);
        if had.as_ref().is_some_and(same) {
            return Ok(sel);
        }
        let side = self.frame_position(id).map(|f| f.side).unwrap_or_default();
        self.as_one(|e| {
            let sel = if had.is_none() { e.wrap(sel, id, Wrapper::Narrow)? } else { sel };
            e.with_drawing(sel, id, |e, d| {
                let m = frame_mut(d).filter(|m| m.child("wrapTight").is_some() || m.child("wrapThrough").is_some()).ok_or("ese objeto no se puede cambiar aquí")?;
                let side = match side {
                    WrapSide::Both => "bothSides",
                    WrapSide::Left => "left",
                    WrapSide::Right => "right",
                    WrapSide::Largest => "largest",
                };
                let x = e.tree.from_text(&new.word(&m.prefix().to_string(), side));
                m.remove("wrapTight");
                m.remove("wrapThrough");
                insert_wrap(m, x);
                Ok(())
            })
        })
    }
}
