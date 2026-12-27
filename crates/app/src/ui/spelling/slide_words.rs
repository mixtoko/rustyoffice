//! The language of the text of a slide or its notes, and synonyms for its words: the same orders
//! as in RustyWriter.
use super::*;
use crate::ui::impress::notes_text::word;
use crate::ui::writer_layout::dialog::Target;
use document::lang::{NO_PROOFING, UNSPECIFIED};
use ooxml::text_edit::TextFormat;
use presentation::edit::BodyPos;

impl App {
    /// The language of the text at the cursor or of the shape chosen, if there is any.
    pub(in crate::ui) fn slide_language(&mut self) -> Option<u16> {
        let v = self.slides()?;
        if let Some(c) = &v.notes_field {
            let (a, b) = c.range();
            let i = v.current;
            return Some(v.rich_notes_of(i).look_at(if a < b { a + 1 } else { a }).lang);
        }
        v.letters()?.lang
    }
    /// Puts what is chosen in a language (`zxx`, none; empty, that of the document). With nothing
    /// chosen in a text, its paragraph.
    pub(in crate::ui) fn set_slide_language(&mut self, tag: String) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let f = TextFormat::Language(tag);
        let Some(v) = self.slides() else { return };
        v.sync_notes();
        if let Some(c) = &v.notes_field {
            let (mut a, mut b) = c.range();
            if a == b {
                a = c.text[..a].rfind('\n').map_or(0, |k| k + 1);
                b += c.text[b..].find('\n').unwrap_or(c.text.len() - b);
            }
            self.with_slides(|v, _| v.format_notes_in(a, b, &f));
            return;
        }
        // The cursor stays where it is.
        let cursor = v.text.as_ref().filter(|t| t.cur == t.anchor).filter(|_| v.chosen_cells().is_none()).map(|t| (t.cur, t.body));
        if let Some((at, body)) = cursor {
            let i = v.current;
            let end = v.editor.as_mut().map_or(0, |e| e.logical(i, body, at.p).len());
            if let Some(t) = &mut v.text {
                (t.anchor, t.cur) = (BodyPos { p: at.p, i: 0 }, BodyPos { p: at.p, i: end });
            }
        }
        let last = v.editor.as_ref().and_then(|e| e.last_step());
        self.text_formats(vec![f]);
        if let (Some((at, _)), Some(v)) = (cursor, self.slides()) {
            if let Some(t) = &mut v.text {
                (t.anchor, t.cur) = (at, at);
            }
            if let Some(e) = &mut v.editor {
                e.cursor_was(last, at);
            }
        }
    }
    /// Offers synonyms for the word at the cursor.
    pub(in crate::ui) fn slide_synonyms(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let Some((place, word)) = self.slide_word() else { return self.notify("Pon el cursor en una palabra") };
        let chosen = self.chosen_lang().flatten();
        let own = self.slide_language().filter(|l| *l != UNSPECIFIED && *l != NO_PROOFING).and_then(document::lang::name).map(|l| l.to_string());
        let shown = word.clone();
        self.offer_synonyms(word, chosen.or(own), |list| Target::SlideThesaurus(place, shown, list));
    }
    fn slide_word(&mut self) -> Option<(Place, String)> {
        let v = self.slides()?;
        let i = v.current;
        if let Some(c) = &v.notes_field {
            let (a, b) = word(&c.text, c.range().0);
            return (a < b).then(|| (Place::Notes { i, a, b }, c.text[a..b].to_string()));
        }
        let t = v.text.clone()?;
        let at = t.cur.min(t.anchor);
        let s = v.editor.as_mut()?.logical(i, t.body, at.p);
        let (a, b) = word(&s, at.i.min(s.len()));
        if a == b {
            return None;
        }
        let w = s[a..b].to_string();
        // It is found by its place in the text, not in the page.
        let misspelling = Misspelling { a: (0, 0), b: (0, 0), word: w.clone(), lang: String::new(), repeated: false };
        let pos = Some((t.shape, t.body, BodyPos { p: at.p, i: a }, BodyPos { p: at.p, i: b }));
        Some((Place::Slide { i, misspelling, pos }, w))
    }
    pub(in crate::ui) fn change_slide_word(&mut self, place: &Place, w: &str, fresh: &str) -> Result<(), String> {
        self.change_other(place, w, fresh)
    }
}

#[cfg(test)]
#[path = "slide_words_tests.rs"]
mod tests;
