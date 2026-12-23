//! Linking text boxes, so that the text that does not fit in one goes on in the next.
use super::*;

/// The box whose text will go on in the one that is clicked.
pub(super) struct Linking {
    tab: u64,
    from: u32,
}

impl App {
    /// What the menu of a box offers about the text of others.
    pub(super) fn link_options(&mut self, id: u32) -> Vec<bar::Choice> {
        let l = self.vw_layout().and_then(|v| v.with_editor(|e| e.box_links(id))).unwrap_or_default();
        let mut v = vec![];
        if l.free {
            v.push(op("Enlazar con…", "", Action::WriterLayout(Am::LinkBox)));
        }
        if l.goes_on {
            v.push(op("Quitar enlace", "", Action::WriterLayout(Am::UnlinkBox)));
        }
        v
    }
    pub(super) fn link_cmd(&mut self, link: bool) {
        let Some(from) = self.selected_object_id() else { return };
        if !link {
            self.edit_word(|e, s| e.unlink_box(s, from));
            return;
        }
        self.writer_layout.linking = Some(Linking { tab: self.layout_tab(), from });
        self.notify("Haz clic en el cuadro de texto vacío donde seguirá el texto. Esc lo deja.");
    }
    /// Whether a click chooses the box to link.
    pub(in crate::ui) fn links_box(&self) -> bool {
        self.writer_layout.linking.as_ref().is_some_and(|l| l.tab == self.layout_tab())
    }
    /// A click while linking. Outside any object it goes on waiting.
    pub(super) fn click_to_link(&mut self, x: f32, y: f32) {
        let Some(to) = self.vw_layout().and_then(|v| v.object_at_point(x, y)) else {
            return self.notify("Ahí no hay ningún cuadro. Haz clic en uno vacío, o pulsa Esc para dejarlo.");
        };
        let Some(l) = self.writer_layout.linking.take() else { return };
        self.edit_word(|e, s| e.link_boxes(s, l.from, to.id));
    }
}
