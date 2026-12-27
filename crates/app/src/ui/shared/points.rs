//! The chosen picture of a document, a slide or a sheet, for what changes its pixels.
use super::*;
use ::image::RgbaImage;

/// Pixels of a side of what is seen in a dialog.
const SEEN: u32 = 1_040;
pub(super) const ONLY_PIXELS: &str = "Solo se cambian los colores de las imágenes de puntos, como las PNG o las JPEG";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Word(u32),
    Slide(usize, u32),
    Sheet(usize, usize),
}
pub(super) struct Points {
    place: Place,
    pub data: Vec<u8>,
    /// How it is cropped, and the size of its box.
    pub clip: [f32; 4],
    pub size: (f32, f32),
    /// With no more pixels than those that are seen.
    pub small: RgbaImage,
}

impl Points {
    /// The size of its box in points.
    pub fn on_paper(&self) -> (f32, f32) {
        let k = if matches!(self.place, Place::Sheet(..)) { 0.75 } else { 1. };
        (self.size.0 * k, self.size.1 * k)
    }
}
impl App {
    /// `None` says why, if there is none.
    pub(super) fn picture_points(&mut self) -> Option<Points> {
        let mut p = self.picture_file()?;
        let Some(im) = render::image_read::decode(&p.data) else {
            self.notify(ONLY_PIXELS);
            return None;
        };
        let k = (SEEN as f32 / im.width().max(im.height()).max(1) as f32).min(1.);
        let [w, h] = [im.width(), im.height()].map(|n| ((n as f32 * k) as u32).max(1));
        p.small = if k < 1. { render::image_write::resized(im, w, h) } else { im }.into_rgba8();
        Some(p)
    }
    /// The same without looking at its pixels.
    pub(super) fn picture_file(&mut self) -> Option<Points> {
        let ready = match self.view() {
            Some(View::Slides(_)) => self.prepare_slides(),
            Some(View::Word(_)) => self.prepare_word(),
            _ => Ok(()),
        };
        if let Err(e) = ready {
            self.notify(e);
            return None;
        }
        if matches!(self.view(), Some(View::Sheet(_))) && !self.can_edit() {
            return None;
        }
        let Some((place, data, clip, size)) = self.pixels_of_choice() else {
            self.notify("Elige antes una imagen");
            return None;
        };
        Some(Points { place, data, clip, size, small: RgbaImage::default() })
    }
    #[allow(clippy::type_complexity)]
    fn pixels_of_choice(&mut self) -> Option<(Place, Vec<u8>, [f32; 4], (f32, f32))> {
        let id = self.selected_object_id();
        match self.tabs.get_mut(self.current).map(|p| &mut p.view)? {
            View::Word(v) if v.slides.is_none() => {
                let id = id?;
                let i = v.with_editor(|e| e.object_info(id))??;
                let (data, _) = v.with_editor_mut(|e| e.image_data(id))??;
                Some((Place::Word(id), data, i.clip, (i.width, i.height)))
            }
            View::Slides(v) => {
                let ([id], i) = (&v.sel[..], v.current) else { return None };
                let id = *id;
                let f = v.shape(id)?;
                let (size, clip) = ((f.bbox[2], f.bbox[3]), f.look.crop?);
                Some((Place::Slide(i, id), v.editor.as_mut()?.image_data(i, id)?.0, clip, size))
            }
            View::Sheet(v) => {
                let (i, k) = (v.idx, v.selected?);
                let h = v.sheet()?;
                let o = h.objects.get(k)?;
                let ::spreadsheet::Content::Image(p) = &o.content else { return None };
                let [_, _, w, high] = ::spreadsheet::objects::bbox(&h, &o.anchor);
                Some((Place::Sheet(i, k), p.data.to_vec(), p.crop, (w as f32, high as f32)))
            }
            _ => None,
        }
    }
    /// The same picture with other pixels, where it was.
    pub(super) fn put_points(&mut self, p: &Points, b: Vec<u8>, ext: &'static str) {
        match p.place {
            Place::Word(id) => self.edit_word(|e, s| super::super::writer_layout::outline_wrap::repainted(e, s, id, |e, s| e.change_image(s, id, b, ext, false))),
            Place::Slide(i, id) => {
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.recolor_image(i, id, b, ext));
            }
            Place::Sheet(i, k) => {
                self.edit(|e, v| e.repaint_picture(&mut v.workbook, i, k, b, ext));
                self.choose_picture(k);
            }
        }
    }
}
