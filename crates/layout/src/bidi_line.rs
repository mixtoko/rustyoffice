//! Right-to-left text in paragraphs: levels of Unicode's bidirectional algorithm for the
//! atoms, and their order once the line is cut.
use crate::pages::Engine;
use crate::paragraph::{Atom, Kind};
use crate::SourcePos;
use document::{Paragraph, PropC, RunContent};
use render::bidi;
use std::sync::Arc;

/// A list marker comes from no paragraph and is not spell checked.
pub(crate) const MARKER: SourcePos = SourcePos { p: 0, begin: 0, fixed: false, brk: false, more: 0, lang: document::lang::NO_PROOFING };

/// Levels of a paragraph, one per byte of `Paragraph::logical`.
#[derive(Clone, Debug)]
pub(crate) struct ParaBidi {
    pub base: u8,
    levels: Vec<u8>,
}
impl ParaBidi {
    /// That of a place alone, for what is resolved on its own inside it.
    pub fn only(level: u8) -> Self {
        Self { base: level, levels: vec![] }
    }
    pub fn level(&self, i: usize) -> u8 {
        self.levels.get(i).copied().unwrap_or(self.base)
    }
}

/// Whether it is right to left or has text that is.
pub(crate) fn has_levels(p: &Paragraph) -> bool {
    p.prop.rtl || p.chunks.iter().any(|t| matches!(&t.content, RunContent::Text(s) if bidi::has_rtl(s)))
}
/// The levels of `p`, if it is right to left or has right-to-left text; `None` (and nothing
/// else done) for the rest.
pub(crate) fn paragraph_levels(p: &Paragraph) -> Option<ParaBidi> {
    if !has_levels(p) {
        return None;
    }
    // What is not text takes one byte, as in `logical`, with the class it has for the
    // algorithm: a tab separates, a break is a space and the rest are neutral like U+FFFC.
    let mut s = String::new();
    for t in &p.chunks {
        match &t.content {
            RunContent::Text(x) => s.push_str(x),
            RunContent::Tab => s.push('\t'),
            RunContent::Gone(_) => {}
            RunContent::LineBreak | RunContent::PageBreak | RunContent::ColumnBreak => s.push(' '),
            _ => s.push('!'),
        }
    }
    let (base, levels) = bidi::levels(&s, Some(p.prop.rtl));
    Some(ParaBidi { base, levels })
}

impl Engine<'_> {
    /// Text of the paragraph being made into atoms, cut where its level changes; each piece
    /// shaped in its direction, and with the complex-script formatting when it is right to
    /// left or of a complex script.
    pub(crate) fn text_bidi(&mut self, s: &str, prop: &Arc<PropC>, source: SourcePos, v: &mut Vec<Atom>) {
        let Some(b) = self.bidi.take() else { return self.text_level(s, prop, source, 0, v) };
        let at = source.begin as usize;
        // A field or a note mark (one place in the paragraph) is resolved on its own, inside
        // the direction of its place.
        let own;
        let levels: &[u8] = if source.fixed || at + s.len() > b.levels.len() {
            own = bidi::levels(s, Some(b.level(at) % 2 == 1)).1;
            &own
        } else {
            &b.levels[at..at + s.len()]
        };
        let complex = prop.complex().map(Arc::new);
        let mut from = 0;
        while from < s.len() {
            let l = levels[from];
            let mut to = from;
            while to < s.len() && levels[to] == l {
                to += 1;
            }
            while !s.is_char_boundary(to) {
                to += 1;
            }
            let piece = &s[from..to];
            let pos = SourcePos { begin: source.begin + if source.fixed { 0 } else { from as u32 }, ..source };
            let cs = complex.as_ref().filter(|_| l % 2 == 1 || prop.rtl || bidi::has_rtl(piece));
            self.text_level(piece, cs.unwrap_or(prop), pos, l, v);
            from = to;
        }
        self.bidi = Some(b);
    }

    /// The text of a list marker, in the direction of its paragraph.
    pub(crate) fn mark_text(&mut self, p: &Paragraph, s: &str, prop: &Arc<PropC>, v: &mut Vec<Atom>) {
        if self.bidi.is_none() {
            return self.text(s, prop, MARKER, v);
        }
        let (_, levels) = bidi::levels(s, Some(p.prop.rtl));
        let mut from = 0;
        while from < s.len() {
            let l = levels[from];
            let mut to = from;
            while to < s.len() && (levels[to] == l || !s.is_char_boundary(to)) {
                to += 1;
            }
            self.text_level(&s[from..to], prop, MARKER, l, v);
            from = to;
        }
    }
}

/// Whether the atoms of a line need reordering or mirroring.
pub(crate) fn needed(rtl: bool, at: &[Atom]) -> bool {
    rtl || at.iter().any(|a| a.level != 0)
}

/// Rules L1 and L2 on the atoms of a line already placed in logical order: `xs` are their
/// places measured from the start of the line (the right edge in a right-to-left paragraph)
/// and `ws` their widths. Atoms that change places are put one after another in visual order
/// where their stretch of the line began.
pub(crate) fn reorder(at: &[Atom], xs: &mut [f32], ws: &[f32], useful: usize, base: u8) {
    let n = at.len();
    let mut rel: Vec<u8> = at.iter().map(|a| a.level.saturating_sub(base)).collect();
    // L1: trailing spaces, tabs and breaks, and the spaces before a tab, at the paragraph level.
    for k in 0..n {
        let resets = k >= useful || matches!(at[k].kind, Kind::Tab | Kind::LineBreak | Kind::PageBreak | Kind::ColumnBreak);
        if resets {
            rel[k] = 0;
            let mut j = k;
            while j > 0 && matches!(at[j - 1].kind, Kind::Space(_)) {
                j -= 1;
                rel[j] = 0;
            }
        }
    }
    let mut k = 0;
    while k < n {
        if rel[k] == 0 {
            k += 1;
            continue;
        }
        let a = k;
        while k < n && rel[k] > 0 {
            k += 1;
        }
        let order = bidi::visual(&rel[a..k]);
        let mut x = xs[a];
        for i in order {
            xs[a + i] = x;
            x += ws[a + i];
        }
    }
}

/// The most bytes of the start of a right-to-left shape that fit in `room` ems.
pub(crate) fn fitting(f: &render::Shape, room: f32) -> usize {
    let mut glyphs: Vec<&render::fonts::Glyph> = f.glyphs.iter().collect();
    glyphs.sort_by_key(|g| g.byte);
    let mut x = 0.;
    for g in glyphs {
        if x + g.advance / 2. > room {
            return g.byte as usize;
        }
        x += g.advance;
    }
    f.text.len()
}
