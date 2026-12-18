//! Automatic hyphenation in the line breaker: the word that does not fit at the end of a line
//! is split at the last hyphenation point that leaves room for the hyphen.
//!
//! Only the word that overflows each line is looked at, and only in the paragraphs being laid
//! out again; the points of each word are cached by `spellcheck::hyphen`.
use crate::pages::Engine;
use crate::paragraph::{letter_space, Atom, Kind};
use crate::SourcePos;
use std::sync::Arc;

/// Language code of a text (`es-ES`): its own, or the default one.
pub(crate) fn language(lang: u16) -> Arc<str> {
    document::lang::name(lang).unwrap_or_else(spellcheck::hyphen::default_language)
}

impl Engine<'_> {
    /// Splits a text atom into the part that fits in `room` points with its hyphen, the hyphen
    /// and the rest. `None` if the word has no hyphenation point that fits.
    pub(crate) fn hyphenate_atom(&mut self, a: &Atom, room: f32) -> Option<[Atom; 3]> {
        let Kind::Text(f) = &a.kind else { return None };
        if a.source.fixed || a.prop.lang == document::lang::NO_PROOFING || room <= 0. {
            return None;
        }
        let text = f.text.to_string();
        let points = spellcheck::hyphen::hyphenate(&language(a.prop.lang), &text);
        if points.is_empty() {
            return None;
        }
        let hyphen = self.f.shape_text(&a.face, "-");
        let hw = hyphen.width * a.size;
        let b = points.iter().rev().map(|p| *p as usize).find(|&b| b < text.len() && text.is_char_boundary(b) && f.x_of(b) * a.size + hw <= room)?;
        let part = |m: &mut Self, s: &str, from: usize| {
            let f = m.f.shape_text(&a.face, s);
            let f = letter_space(&f, a.prop.char_spacing / a.size);
            Atom { width: f.width * a.size, kind: Kind::Text(f), source: SourcePos { begin: a.source.begin + from as u32, ..a.source }, ..a.clone() }
        };
        let mut first = part(self, &text[..b], 0);
        first.cut = false;
        let mut rest = part(self, &text[b..], b);
        rest.note = None;
        let mark = Atom { width: hw, kind: Kind::Hyphen(hyphen), cut: true, note: None, source: SourcePos { begin: a.source.begin + b as u32, ..a.source }, ..a.clone() };
        Some([first, mark, rest])
    }
}
