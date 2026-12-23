//! Areas of a picture with a link (`ooxml::image_map`), in the properties of its drawing.
use super::objects::{figure_mut, frame, frame_mut};
use super::*;
use ooxml::image_map::ImageMap;

impl Editor {
    /// Those of a picture: none if it has no map, and nothing if it is no picture.
    pub fn image_map(&self, id: u32) -> Option<ImageMap> {
        self.object_info(id).filter(|i| i.image)?;
        let d = self.drawing(id)?;
        Some(frame(&d)?.child("docPr").and_then(ImageMap::of_elem).unwrap_or_default())
    }
    /// Leaves it with these areas.
    pub fn set_image_map(&mut self, sel: Selection, id: u32, map: &ImageMap) -> R<Selection> {
        self.with_drawing(sel, id, |e, d| {
            let m = frame_mut(d).ok_or("eso no es una imagen")?;
            figure_mut(m).filter(|f| f.is("pic")).ok_or("eso no es una imagen")?;
            map.put(&mut e.tree, m.child_mut("docPr").ok_or("eso no es una imagen")?);
            Ok(())
        })
    }
}
