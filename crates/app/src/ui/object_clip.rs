//! Copying an object of a text or of a sheet with what it has inside: it is pasted as an object in a
//! text, a slide or another sheet, and as a picture anywhere else.
use super::*;
use crate::clip::{self, Both, Ready, Render};
use crate::embedded::Look;
use ::spreadsheet::objects_many::Item;
use ooxml::embedded::{format, MAX_BYTES};

const MARK: &[u8] = b"RO-OBJECT\0";

fn write(b: &[u8], l: &Look) -> Vec<u8> {
    let mut o = MARK.to_vec();
    o.extend(l.size.0.to_le_bytes());
    o.extend(l.size.1.to_le_bytes());
    o.extend((l.png.len() as u32).to_le_bytes());
    o.extend(&l.png);
    o.extend(b);
    o
}
/// The content and how it is seen. It comes from another program: nothing is taken for granted.
fn read(b: &[u8]) -> Option<(Vec<u8>, Look)> {
    let b = b.strip_prefix(MARK)?;
    let n = |i: usize| b.get(i..i + 4)?.try_into().ok();
    let side = |i: usize| n(i).map(f32::from_le_bytes).filter(|v| v.is_finite()).map(|v| v.clamp(4., 4000.));
    let (png, data) = b.get(12..)?.split_at_checked(u32::from_le_bytes(n(8)?) as usize)?;
    if data.len() > MAX_BYTES || !png.starts_with(b"\x89PNG") {
        return None;
    }
    Some((data.to_vec(), Look { png: png.to_vec(), size: (side(0)?, side(4)?) }))
}

impl App {
    /// The object chosen in a text. `None` if it is not one with a document inside: that one stays
    /// where it is.
    pub(super) fn copy_word_object(&mut self) -> Option<Arc<dyn Render>> {
        let id = self.selected_object_id()?;
        let Some(View::Word(v)) = self.view() else { return None };
        if v.with_editor(|e| e.is_embedded(id)) != Some(true) {
            return None;
        }
        let [_, _, w, h] = self.chosen_box()?;
        let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return None };
        let (data, picture) = v.with_editor_mut(|e| Some((e.embedded_data(id)?, e.embedded_picture(id)?))).flatten()?;
        format(&data)?;
        let l = Look { png: render::metafile::any_as_png(&picture)?, size: (w, h) };
        let object = write(&data, &l);
        Some(Arc::new(Both(Arc::new(Ready(clip::SHAPES, Arc::new(object))), Arc::new(Ready(clip::PNG, Arc::new(l.png))))))
    }
    /// The object chosen in a sheet, if it is all that is chosen, as `picture` shows it.
    pub(super) fn sheet_object_out(&mut self, picture: &super::clip_io::Picture) -> Option<Vec<u8>> {
        let p = self.tabs.get_mut(self.current)?;
        let View::Sheet(v) = &mut p.view else { return None };
        let [Item::Control(k)] = v.picks()[..] else { return None };
        if !v.is_object(k) {
            return None;
        }
        let data = p.editor.as_mut()?.embedded_data(&v.workbook, v.idx, k)?;
        format(&data)?;
        // Without the edge left for what sticks out of a drawing.
        let [_, _, w, h] = ::spreadsheet::controls::place(&*v.sheet()?, v.sheet()?.controls.get(k)?);
        let (w, h) = (w as f32, h as f32);
        let png = super::clip_io::paint_png(&picture.commands, [0., 0., w, h], picture.ppi)?;
        Some(write(&data, &Look { png, size: (w * 0.75, h * 0.75) }))
    }
    /// An object copied in a text or a sheet, or alone in a slide to go to a text. False if that is not what
    /// there is.
    pub(super) fn paste_object(&mut self, b: &[u8]) -> bool {
        match self.view() {
            Some(View::Word(_) | View::Slides(_)) => {}
            // Copied in this window, it keeps there all it had.
            Some(View::Sheet(_)) if !self.copied_here(b) => {}
            _ => return false,
        }
        // From slide to slide it is one more shape.
        let of_slide = || {
            let (data, picture, size) = clip::guarded(|| presentation::edit::Editor::object_of_clip(b))?;
            Some((data, Look { png: render::metafile::any_as_png(&picture)?, size }))
        };
        let here = matches!(self.view(), Some(View::Word(_)));
        let Some((b, l)) = read(b).or_else(|| of_slide().filter(|_| here)) else { return false };
        // What it is comes from what it has.
        let Some(f) = format(&b) else { return false };
        if let Err(e) = self.put_look(b, &f, l) {
            self.notify(trf!("No se ha insertado: {}", e));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_comes_from_outside() {
        let l = Look { png: b"\x89PNG-".to_vec(), size: (f32::INFINITY, 1e9) };
        let b = write(b"dentro", &l);
        assert!(read(&b).is_none());
        let b = write(b"dentro", &Look { size: (100., 1e9), ..l });
        let r = read(&b).unwrap();
        assert_eq!((r.0.as_slice(), r.1.size), (&b"dentro"[..], (100., 4000.)));
        for n in 0..b.len() - 6 {
            assert!(read(&b[..n]).is_none(), "{n}");
        }
        let mut c = b.clone();
        c[MARK.len() + 8..][..4].fill(0xFF);
        assert!(read(&c).is_none());
    }
}
