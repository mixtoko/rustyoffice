//! The text without pages, and the codes of the fields in place of what they show.
use super::*;

impl App {
    pub(in crate::ui) fn is_web(&self) -> bool {
        matches!(self.view(), Some(View::Word(v)) if v.is_web())
    }
    /// It is of the program, and not of the document: the next painting does it.
    pub(super) fn toggle_blank(&mut self) {
        let on = !self.writer_layout.no_blank();
        self.writer_layout.no_blank = Some(on);
        let _ = crate::settings::change(|a| a.set(super::BLANK_KEY, if on { "si" } else { "no" }));
        if on && matches!(self.view(), Some(View::Word(v)) if v.is_web() || v.columns() > 1) {
            self.notify("Se oculta cuando las páginas se ven una debajo de otra");
        }
    }
    /// A double click between two pages hides the blank or brings it back.
    pub(in crate::ui) fn double_click_blank(&mut self, x: f32, y: f32) -> bool {
        let on = matches!(self.view(), Some(View::Word(v)) if v.on_blank(x, y));
        if on {
            self.toggle_blank();
        }
        on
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
#[cfg(test)]
#[path = "blank_ui_tests.rs"]
mod blank_tests;
