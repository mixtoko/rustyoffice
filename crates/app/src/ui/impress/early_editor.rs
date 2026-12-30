//! With the properties at the side in view, what they show comes from the file read to be edited:
//! it is read in another thread as soon as the slides are seen, without waiting for the first change.
use super::*;
use crate::kept::Stamp;

/// A bigger file waits for the first change. Read to be edited it is held in memory: with this much, a quarter more
/// than what is needed to see a presentation of a few slides (39 MB).
const MOST: u64 = 8 << 20;

/// What was asked for: the tab, and how its file was.
pub(in crate::ui) type Asked = (u64, Option<Stamp>);

impl App {
    /// Asks for it once, if it can be changed.
    pub(super) fn read_to_edit(&mut self) {
        let Some(p) = self.tabs.get(self.current) else { return };
        let asked = (p.id, p.stamp);
        let View::Slides(v) = &p.view else { return };
        let waits = v.editor.is_some() || v.read_only.is_some() || p.is_loading || p.modify.locked || p.warnings.iter().any(|a| a == odf::CUT);
        if waits || self.side.asked == Some(asked) || self.is_reading() {
            return;
        }
        let path = p.path.clone();
        self.side.asked = Some(asked);
        if std::fs::metadata(&path).map_or(true, |m| m.len() > MOST) {
            return;
        }
        let send = self.sender.clone();
        std::thread::spawn(move || {
            let read = || Editor::new(crate::formats::read_unchanged(&path, asked.1)?.ok()?).ok();
            // What goes wrong is said when something is going to be changed.
            if let Ok(Some(e)) = catch_unwind(AssertUnwindSafe(read)) {
                send(Event::Shared(shared::Message::Slides(asked, Box::new(e))));
            }
        });
    }
    /// It is read. Meanwhile something may have been changed, or the file read again.
    pub(in crate::ui) fn read_to_edit_done(&mut self, (id, stamp): Asked, e: Editor) {
        let Some(p) = self.tabs.iter_mut().find(|p| p.id == id && p.stamp == stamp && !p.is_loading && !p.modify.locked) else { return };
        if matches!(&p.view, View::Slides(v) if v.editor.is_none() && v.read_only.is_none()) {
            edit_with(p, e);
            self.side.stale = true;
        }
    }
}

/// From now on the slides of the tab are those of the editor.
pub(super) fn edit_with(p: &mut Tab, mut e: Editor) {
    let View::Slides(v) = &mut p.view else { return };
    // If what was read does not match the editor, everything is drawn from the editor.
    if e.num() != v.read_cells.len() {
        v.read_cells.clear();
        v.thumbnails.clear();
    }
    e.set_says(v.read_says);
    v.editor = Some(e);
    v.sheet = None;
    names::tell(p);
}
