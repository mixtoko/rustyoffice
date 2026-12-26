//! The selected text taken elsewhere with the mouse; with Ctrl it is copied.
use super::*;

/// Less than this is a click.
const STILL: f32 = 4.;

impl App {
    /// A click in the left margin, that chooses the text beside it.
    pub(in crate::ui) fn press_text_margin(&mut self, x: f32, y: f32, m: Mods, times: u32) -> bool {
        if !self.vw_layout().is_some_and(|v| v.press_margin(x, y, m.shift, times)) {
            return false;
        }
        self.leave_form();
        self.writer.ctrl = false;
        self.dnd = Drag::Selection;
        true
    }
    pub(in crate::ui) fn hold_text(&self, x: f32, y: f32) -> bool {
        // The brush paints over whatever is pressed.
        self.brush.is_none() && matches!(self.view(), Some(View::Word(v)) if v.holds_selection(x, y))
    }
    fn moved(&self, x: f32, y: f32) -> bool {
        (x - self.pressed.0).abs() >= STILL || (y - self.pressed.1).abs() >= STILL
    }
    pub(in crate::ui) fn drag_text(&mut self, x: f32, y: f32) {
        if !self.moved(x, y) {
            return;
        }
        if let Some(v) = self.vw_layout() {
            v.drag_text(x, y);
        }
    }
    /// Whether it was taken somewhere. If not, it was a click, which leaves the cursor there.
    pub(in crate::ui) fn let_go_text(&mut self, x: f32, y: f32) -> bool {
        let moved = self.moved(x, y);
        let copies = self.ctrl_pressed;
        let Some(v) = self.vw_layout() else { return true };
        let to = v.drop_text(x, y);
        if !moved {
            v.press(x, y, false, 1);
            return false;
        }
        if let Some(to) = to {
            let words = self.auto_rules(true).is_some_and(|r| r.word_spaces);
            self.edit_word(|e, s| if words && e.whole_words(s) { e.move_words(s, to, copies) } else { e.move_text(s, to, copies) });
        }
        true
    }
}
