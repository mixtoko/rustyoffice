//! The fill, the line and the effects of the shapes of a text, with the dialogs of the slides: each
//! shape goes alone to a drawing, is changed there, and what changed comes back.
use super::*;
use presentation::edit::{Alone, NewLook};
use presentation::ShapeView;

/// Where the shapes that a dialog changes are.
#[derive(Clone, Copy, PartialEq)]
pub(in crate::ui) enum Home {
    Slides,
    Text,
}
/// What a dialog does to some shapes: with their editor, their slide, and how they are.
pub(in crate::ui) type Restyle<'a> = &'a dyn Fn(&mut presentation::edit::Editor, usize, &[ShapeView]) -> Result<(), String>;

impl App {
    /// One of the shapes of the text alone in a drawing. None if it is not one that can go there.
    fn alone(&mut self, id: u32) -> Option<(Alone, ShapeView)> {
        let s = self.vw_layout()?.with_editor_mut(|e| {
            let i = e.object_info(id).filter(|i| i.shape)?;
            e.look_for_slides(id, (i.width, i.height))
        })??;
        let mut a = Alone::new(&s.xml, &s.pictures, s.theme.as_deref())?;
        let v = a.view(&mut self.fonts)?;
        Some((a, v))
    }
    /// The chosen shapes of the text with how they are, and the first of them alone.
    pub(in crate::ui) fn text_shapes(&mut self) -> Option<(Vec<ShapeView>, Alone)> {
        self.prepare_word().ok()?;
        let ids: Vec<u32> = self.all_chosen().iter().map(|o| o.id).collect();
        let (mut v, mut first) = (vec![], None);
        for id in ids {
            // The rest of them may be pictures.
            let Some((a, mut s)) = self.alone(id) else {
                if v.is_empty() {
                    return None;
                }
                continue;
            };
            s.id = id;
            v.push(s);
            first.get_or_insert(a);
        }
        Some((v, first?))
    }
    /// Does that to those shapes, in one step.
    pub(in crate::ui) fn restyle(&mut self, home: Home, ids: &[u32], f: Restyle) -> Result<(), String> {
        if home == Home::Slides {
            self.with_slides(|v, _| {
                let i = v.current;
                let shapes: Vec<ShapeView> = ids.iter().filter_map(|id| v.shape(*id)).cloned().collect();
                v.editor.as_mut().ok_or("no se puede editar")?.group(|e| f(e, i, &shapes))
            });
            return Ok(());
        }
        let mut all: Vec<(u32, NewLook)> = vec![];
        for id in ids {
            let (mut a, v) = self.alone(*id).ok_or("forma no válida")?;
            f(&mut a.editor, 0, &[v])?;
            all.push((*id, a.changes().ok_or("forma no válida")?));
        }
        all.retain(|c| !c.1.parts.is_empty());
        if all.is_empty() {
            return Ok(());
        }
        self.edit_word(|e, s| {
            e.as_one(|e| {
                all.into_iter().try_fold(s, |s, (id, c)| {
                    let parts: Vec<(&[&str], &str)> = c.parts.iter().map(|p| (p.instead_of, p.xml.as_str())).collect();
                    let pictures = c.pictures.into_iter().map(|(n, ext, b)| (n, ext, presentation::edit::content(ext), b)).collect();
                    e.set_shape_look(s, id, &parts, pictures)
                })
            })
        });
        self.relocate_selected();
        Ok(())
    }
    /// The dialog of the area asks for the picture that fills a shape of the text.
    pub(in crate::ui) fn ask_area_picture(&mut self) {
        self.writer_layout.area_picture = Some((self.layout_tab(), false));
    }
    /// It is asked for once.
    pub(in crate::ui) fn area_picture_asked(&mut self) -> Option<WindowCommand> {
        let (tab, asked) = self.writer_layout.area_picture.as_mut()?;
        (!std::mem::replace(asked, true)).then_some(WindowCommand::Image(*tab))
    }
    /// Whether the picture just chosen was for that dialog, that still waits for it.
    pub(in crate::ui) fn area_picture_for(&mut self, tab: u64) -> bool {
        self.writer_layout.area_picture.take().is_some_and(|p| p == (tab, true)) && self.dialog.is_some()
    }
}
