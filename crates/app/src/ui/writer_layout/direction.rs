//! Direction of paragraphs: left to right or right to left, as LibreOffice's buttons.
use super::*;
use document::edit::{ParaChange, ParaFormat};

impl App {
    pub(in super::super) fn paragraph_direction(&mut self, rtl: bool) {
        if self.is_presentation() {
            // The side goes with the direction: what was at the start stays at the start.
            let now = self.slides().map(|v| v.appearance()).unwrap_or_default();
            let side = if now.rtl.unwrap_or(false) != rtl && now.align % 2 == 0 && now.align < 3 { 2 - now.align } else { now.align };
            return self.paragraph_format(|_| presentation::edit::ParaFormat::Direction(rtl, side));
        }
        let change = ParaFormat::Change(Box::new(ParaChange { rtl: Some(rtl), ..Default::default() }));
        self.in_word(|v, f| v.edit(f, |e, s| e.paragraphs_with(s, &change)));
    }
    /// A paragraph that begins with an Arabic or a Hebrew letter runs from right to left, without
    /// having to ask for it: its full stop goes to the left. The next ones go on like it.
    pub(in super::super) fn direction_of_typed(&mut self, s: &str) {
        if !render::bidi::starts_rtl(s) {
            return;
        }
        let begins = matches!(self.view(), Some(View::Word(v)) if v.current_selection().is_some_and(|(a, b)| a == b
            && v.with_editor(|e| e.len(b.p) == 0 && e.paragraph(b.p).is_some_and(|p| !p.prop.rtl)).unwrap_or(false)));
        if begins {
            self.paragraph_direction(true);
        }
    }
}

/// The two buttons of the bar, when the paragraph is about right-to-left text.
pub(in super::super) fn buttons(rtl: Option<bool>) -> impl Iterator<Item = (&'static str, bool, Action)> {
    rtl.into_iter().flat_map(|r| [("¶→", !r, Action::WriterLayout(Am::Direction(false))), ("←¶", r, Action::WriterLayout(Am::Direction(true)))])
}
