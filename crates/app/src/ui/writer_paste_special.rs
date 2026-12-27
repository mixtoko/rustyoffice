//! Paste special in a text: a list with what the clipboard has that can go there, and it is pasted as what is
//! chosen. The kinds are those of a slide (`impress::paste_special`).
use super::impress::paste_special::{kind_list, linked, linked_kinds, Kind, Special, CHANGED, NOTHING, OTHER_WAY};
use super::shared::Cmd;
use super::writer_clip::for_others;
use super::*;
use crate::clip::{self, Source};
use presentation::edit::ClippedChart;

impl App {
    /// Asks the window for the clipboard, to choose then or to paste as that.
    pub(super) fn paste_in_text_as(&mut self, s: Special) -> Option<WindowCommand> {
        self.values_only = false;
        self.shared.special = Some(s);
        Some(WindowCommand::Paste)
    }
    pub(super) fn paste_special_in_text(&mut self, s: Special, c: &mut dyn Source) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let kinds = kinds_there(c);
        match s {
            Special::Ask if kinds.is_empty() => self.notify(NOTHING),
            Special::Ask => self.open_dialog(Box::new(kind_list(kinds, |k| Action::Shared(Cmd::PasteSpecial(Special::As(k))))), vec![], super::impress::paste_special::LIST),
            // Another program may have copied something else meanwhile.
            Special::As(k) if !kinds.contains(&k) => self.notify(CHANGED),
            Special::As(k) => self.paste_in_text(k, c),
        }
    }
    fn paste_in_text(&mut self, k: Kind, c: &mut dyn Source) {
        let shapes = |c: &mut dyn Source| c.read(clip::SHAPES).and_then(for_others);
        let done = match k {
            Kind::Linked => match shapes(c).ok_or(NOTHING).and_then(|b| linked(&b).map(|l| (b, l))) {
                Ok((b, (target, xml))) => {
                    if let Some(h) = clip::guarded(|| ClippedChart::read(&b)) {
                        self.edit_word(|e, s| e.paste_linked_chart(s, &xml, &target, h.size, h.description.as_deref()));
                    }
                    true
                }
                Err(e) => return self.notify(e),
            },
            Kind::Chart => shapes(c).is_some_and(|b| self.paste_chart(&b)),
            Kind::Picture => c.image().map(|b| self.paste_image(b)).is_some(),
            Kind::Plain => c.text().map(|t| self.paste_with(&t, None)).is_some(),
            // As an ordinary paste.
            _ => {
                self.paste_guarded(c);
                true
            }
        };
        if !done {
            self.notify(OTHER_WAY);
        }
    }
}

/// What the clipboard has that can go in a text.
fn kinds_there(c: &mut dyn Source) -> Vec<Kind> {
    let mut v = vec![];
    let text = c.text().is_some_and(|t| !t.trim().is_empty());
    if c.has(clip::SHAPES) {
        let all = c.read(clip::SHAPES);
        let charts = all.clone().and_then(for_others).map_or(vec![], |b| linked_kinds(&b));
        // A piece of a text goes with its look, below.
        if charts.is_empty() && !text && all.is_some() {
            v.push(Kind::Shapes);
        }
        v.extend(charts);
    }
    if clip::IMAGES.iter().any(|m| c.has(m)) {
        v.push(Kind::Picture);
    }
    if text {
        if c.has(clip::HTML) || c.has(clip::RTF) || c.has(clip::SHAPES) {
            v.push(Kind::Letters);
        }
        v.push(Kind::Plain);
    }
    v
}
