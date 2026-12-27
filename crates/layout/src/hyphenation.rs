//! Automatic hyphenation in the line breaker: the word that does not fit at the end of a line
//! is split at the last hyphenation point that leaves room for the hyphen.
//!
//! Only the word that overflows each line is looked at, and only in the paragraphs being laid
//! out again; the points of each word are cached by `spellcheck::hyphen`.
use crate::pages::Engine;
use crate::paragraph::{look_of, spaced, Atom, Kind};
use crate::SourcePos;
use document::{Paragraph, PropC};
use std::sync::Arc;

/// Language code of a text (`es-ES`): its own, or the default one.
pub(crate) fn language(lang: u16) -> Arc<str> {
    document::lang::name(lang).unwrap_or_else(spellcheck::hyphen::default_language)
}

/// The same in a document: a text that says none is in the one it seems to be in, as for its spelling.
fn language_in(d: &document::Document, lang: u16) -> Arc<str> {
    if lang != document::lang::UNSPECIFIED {
        return language(lang);
    }
    let usual = spellcheck::hyphen::default_language();
    // Of those of the same one, that of the preferences.
    let base = |s: &str| s.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
    let guess = d.supposed.get_or_init(|| spellcheck::guess::guess(document::lang::undeclared(d).into_iter()).map(Arc::from));
    guess.clone().filter(|g| base(g) != base(&usual)).unwrap_or(usual)
}

impl Engine<'_> {
    /// Splits a text atom into the part that fits in `room` points with its hyphen, the hyphen
    /// and the rest. `None` if the word has no hyphenation point that fits.
    pub(crate) fn hyphenate_atom(&mut self, a: &Atom, room: f32) -> Option<[Atom; 3]> {
        let Kind::Text(f) = &a.kind else { return None };
        if a.source.fixed || a.level % 2 == 1 || a.prop.lang == document::lang::NO_PROOFING || room <= 0. {
            return None;
        }
        let text = f.text.to_string();
        let o = self.doc.hyphen_options;
        if o.no_caps && (a.prop.caps || !text.chars().any(char::is_lowercase)) {
            return None;
        }
        let points = spellcheck::hyphen::hyphenate(&language_in(self.doc, a.prop.lang), &text);
        if points.is_empty() {
            return None;
        }
        let hyphen = self.f.shape_text(&a.face, "-");
        let hyphen = if a.prop.fx == Default::default() { hyphen } else { Arc::new(hyphen.dressed(look_of(a.prop.fx), 0.)) };
        let hw = hyphen.width * a.size;
        let b = points.iter().rev().map(|p| *p as usize).find(|&b| b < text.len() && text.is_char_boundary(b) && f.x_of(b) * a.size + hw <= room)?;
        let part = |m: &mut Self, s: &str, from: usize| {
            let f = crate::letters::shaped(m.f, &a.face, &a.prop, s, false);
            let f = spaced(f, &a.prop, a.size);
            Atom { width: f.width * a.size, kind: Kind::Text(f), source: SourcePos { begin: a.source.begin + from as u32, ..a.source }, ..a.clone() }
        };
        let mut first = part(self, &text[..b], 0);
        first.cut = false;
        let mut rest = part(self, &text[b..], b);
        rest.note = None;
        let mark = Atom { width: hw, kind: Kind::Hyphen(hyphen, false), cut: true, note: None, source: SourcePos { begin: a.source.begin + b as u32, ..a.source }, ..a.clone() };
        Some([first, mark, rest])
    }
}

impl Engine<'_> {
    /// Whether the line that starts at atom `i` may end with a split word: the gap it would leave
    /// is at least the hyphenation zone, and the lines before have not reached the limit.
    pub(crate) fn may_hyphenate(&self, p: &Paragraph, i: usize, room: f32) -> bool {
        let o = self.doc.hyphen_options;
        let (key, next, run) = self.hyphen_run;
        let run = if key == p as *const Paragraph as usize && next == i { run } else { 0 };
        room >= o.zone.min(72.) && (o.limit == 0 || run < o.limit)
    }
    /// Notes whether the line from `atoms` ended with a hyphen, for the limit of the next one.
    pub(crate) fn count_hyphen(&mut self, p: &Paragraph, atoms: &[Atom], next: usize) {
        let key = p as *const Paragraph as usize;
        let (k, n, run) = self.hyphen_run;
        let before = if k == key && n + atoms.len() == next { run } else { 0 };
        let ends = matches!(atoms.last().map(|a| &a.kind), Some(Kind::Hyphen(..)));
        self.hyphen_run = (key, next, if ends { before.saturating_add(1) } else { 0 });
    }

    /// Text with soft hyphens (U+00AD): each one is a place where the word may be split, with a
    /// hyphen that is only drawn if the line ends there.
    pub(crate) fn soft_hyphens(&mut self, s: &str, prop: &Arc<PropC>, source: SourcePos, v: &mut Vec<Atom>) {
        let mut from = 0;
        for (k, piece) in s.split('\u{AD}').enumerate() {
            if k > 0 {
                let face = self.face_of(prop);
                let hyphen = self.f.shape_text(&face, "-");
                let at = SourcePos { begin: source.begin + if source.fixed { 0 } else { (from - 2) as u32 }, ..source };
                v.push(Atom { width: hyphen.width * prop.size, kind: Kind::Hyphen(hyphen, true), cut: true, prop: prop.clone(), face, size: prop.size, rise: prop.raise, note: None, offset: 0., source: at, level: 0 });
            }
            if !piece.is_empty() {
                let at = SourcePos { begin: source.begin + if source.fixed { 0 } else { from as u32 }, ..source };
                self.text(piece, prop, at, v);
            }
            from += piece.len() + 2;
        }
    }
}
