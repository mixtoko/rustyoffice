//! A document just opened has its cursor at the start, as in any word processor, although the
//! editor is not made until the first key that needs it: reading does not wait for it.
use super::*;
use crate::ui::Appearance;
use document::Document;

/// Where the cursor is before there is an editor, and what the bar says of it.
#[derive(Clone, Debug)]
pub struct Opening {
    page_idx: usize,
    txt: usize,
    look: Appearance,
    /// Its changes are recorded.
    pub tracks: bool,
}
/// Stands for the first paragraph while the pages are made: only an editor gives identifiers.
const FIRST: u32 = 1;

/// Marks where the text begins, for `find`. Nothing in a document that cannot be changed.
pub fn mark(d: &mut Document) -> Option<Appearance> {
    if !d.opening.editable {
        return None;
    }
    let style = crate::lang::style_name(&d.opening.style.0, d.opening.style.1);
    let p = document::first_paragraph(&mut d.sections.iter_mut().find(|s| !s.blocks.is_empty())?.blocks)?;
    p.id = FIRST;
    let c = p.chunks.iter().find(|t| matches!(t.content, document::RunContent::Text(_))).map_or(&p.end, |t| &t.prop);
    Some(Appearance { paragraph: Some(style), ..edit::look_of(p, c) })
}
/// Where it went, taking the mark off.
pub fn find(pages: &mut [Page], look: &Option<Appearance>) -> Option<Box<Opening>> {
    let look = look.as_ref()?;
    let mut at = None;
    for (i, g) in pages.iter_mut().enumerate() {
        let mut here = false;
        for (j, t) in g.texts.iter_mut().enumerate().filter(|t| t.1.source.p == FIRST) {
            at.get_or_insert((i, j));
            t.source.p = 0;
            here = true;
        }
        for o in g.objects.iter_mut().filter(|o| o.source.p == FIRST) {
            o.source.p = 0;
            here = true;
        }
        // It may go on in the next page, and no further once it ends.
        if at.is_some() && !here {
            break;
        }
    }
    at.map(|(page_idx, txt)| Box::new(Opening { page_idx, txt, look: look.clone(), tracks: false }))
}

impl WordView {
    /// What was read with the pages. `locked`: it is not going to be edited, at least for now.
    pub fn opened(&mut self, o: Option<Box<Opening>>) {
        self.tracks = o.as_ref().is_some_and(|o| o.tracks);
        self.opening = o;
    }
    /// Whether what is done in it is recorded, also before there is an editor.
    pub fn tracks(&self) -> bool {
        self.editor().map_or(self.tracks, |e| e.doc.track_changes)
    }
    fn waiting(&self) -> Option<&Opening> {
        self.opening.as_deref().filter(|_| self.unread() && self.sel.is_none())
    }
    /// It can be changed, and its editor is still to be made.
    fn unread(&self) -> bool {
        !(self.locked || self.editing.is_some() || self.read_only.is_some() || self.preview.is_some())
    }
    /// Something is selected (what a search found) and the editor is still to be made.
    pub fn found_unread(&self) -> bool {
        self.sel.is_some() && self.unread()
    }
    /// The cursor is at the start, and the editor still to be made.
    pub fn waits(&self) -> bool {
        self.waiting().is_some()
    }
    /// Page and box of that cursor.
    pub(super) fn waiting_cursor(&self) -> Option<(usize, Rect)> {
        let o = self.waiting()?;
        let t = self.pages.get(o.page_idx)?.texts.get(o.txt)?;
        Some((o.page_idx, t.part(edit::x_of(t, 0), edit::x_of(t, 0))))
    }
    pub(super) fn waiting_look(&self) -> Option<Appearance> {
        self.waiting().map(|o| o.look.clone())
    }
    /// Before moving that cursor: if it is not in sight, it goes on from the first line that is.
    pub fn read_from_here(&mut self) {
        let Some(o) = &self.opening else { return };
        let seen = self.pages.get(o.page_idx).and_then(|g| g.texts.get(o.txt)).is_some_and(|t| {
            let y = self.origin(o.page_idx).1 + t.y * self.k();
            y + t.h * self.k() > self.area[1] && y < self.area[1] + self.area[3]
        });
        if !seen {
            self.opening = None;
        }
    }
}
