//! The text without pages, and the codes of the fields in place of what they show.
use super::*;

impl App {
    pub(in crate::ui) fn is_web(&self) -> bool {
        matches!(self.view(), Some(View::Word(v)) if v.is_web())
    }
    pub(super) fn screen_entries(&self) -> [bar::Choice; 2] {
        let mark = |on: bool, s: &str| format!("{}{}", if on { "✓ " } else { "     " }, crate::lang::tr(s));
        let codes = matches!(self.view(), Some(View::Word(v)) if v.sees_codes());
        [op(mark(self.is_web(), "Vista web"), "", Action::WriterLayout(Am::WebView)), op(mark(codes, "Códigos de los campos"), "Alt+F9", Action::WriterLayout(Am::AllCodes))]
    }
    pub(super) fn screen_cmd(&mut self, web: bool) {
        // The pages are made here only for what is edited.
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        self.writer_layout.deselect();
        let width = self.content[2];
        let Some(v) = self.vw_layout() else { return };
        // A note goes from the foot of its page to the end of the text.
        let seen = v.cursor_in_sight();
        if web { v.set_web(!v.is_web()) } else { v.toggle_codes() }
        if let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            v.as_on_screen(&mut self.fonts, width);
            if seen {
                v.show_cursor();
            }
        }
    }
}

#[cfg(test)]
#[path = "screen_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "screen_outputs_tests.rs"]
mod outputs_tests;
