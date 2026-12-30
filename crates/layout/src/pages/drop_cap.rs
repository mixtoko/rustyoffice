//! Drop caps: Word keeps the big letter in a frame paragraph (`w:framePr w:dropCap`) before the
//! paragraph it belongs to. The frame takes no room of its own: the first lines of the next
//! paragraph are pushed right by the width of the letter, which is drawn beside them with its
//! baseline on that of the last line it spans.
use super::Engine;
use crate::{SourcePos, PageText, After};
use render::{Shape, Command};
use document::{Paragraph, RevisionKind, RunContent};
use std::sync::Arc;

/// Height of capital letters, in ems: close enough for the usual fonts.
const CAP: f32 = 0.7;

/// A drop cap waiting for the paragraph it goes with.
#[derive(Clone)]
pub(crate) struct Pending {
    shape: Arc<Shape>,
    size: f32,
    color: u32,
    /// What the first lines move to the right (letter and gap).
    indent: f32,
    lines: usize,
    margin: bool,
    distance: f32,
    /// Estimated height of a line of the paragraph.
    line: f32,
    source: SourcePos,
}

impl Engine<'_> {
    /// If `p` is the frame of a drop cap for `next`, keeps the letter for it and returns `true`:
    /// the frame itself is not laid out.
    pub(crate) fn prepare_drop_cap(&mut self, p: &Paragraph, next: &Paragraph) -> bool {
        let Some(d) = p.prop.drop_cap else { return false };
        // A deleted letter is there only while the changes are shown.
        let shown = |t: &&document::Run| self.doc.show_changes || t.prop.change.as_ref().is_none_or(|c| c.kind != RevisionKind::Deleted);
        let before: usize = p.chunks.iter().take_while(|t| !shown(t)).map(|t| t.content.len()).sum();
        let text: String = p.chunks.iter().filter(shown).filter_map(|t| if let RunContent::Text(s) = &t.content { Some(s.as_str()) } else { None }).collect();
        let text: String = text.trim().chars().filter(|c| !c.is_control()).take(12).collect();
        if text.is_empty() || next.prop.drop_cap.is_some() {
            return false;
        }
        let prop = p.chunks.iter().find(|t| matches!(&t.content, RunContent::Text(s) if !s.trim().is_empty())).map_or(&p.end, |t| &t.prop).clone();
        let face = self.face_of(&prop);
        // That of its letters: the mark of its end may have another size, and an ODT does not keep it.
        let letters = next.chunks.iter().find(|t| matches!(t.content, RunContent::Text(_))).map_or(&next.end, |t| &t.prop).clone();
        let line = self.height_of(&letters, &next.prop);
        let body = letters.size;
        let lines = d.lines.max(1) as usize;
        // The capitals span from the top of the capitals of the first line to the last baseline.
        let size = ((lines - 1) as f32 * line / CAP + body).clamp(4., 600.);
        let shape = self.f.shape_text(&face, &text);
        let w = shape.width * size;
        let indent = if d.margin { 0. } else { w + d.distance };
        let color = prop.color.unwrap_or(0);
        self.drop = Some(Pending { shape, size, color, indent, lines, margin: d.margin, distance: d.distance, line, source: SourcePos { p: p.id, begin: before as u32, fixed: false, brk: false, more: 0, lang: prop.lang } });
        true
    }

    /// Left limit (relative to the column) of line `n` of the paragraph that has a drop cap.
    pub(crate) fn drop_cap_left(&self, p: &Paragraph, n: usize) -> f32 {
        match &self.drop {
            Some(d) if n < d.lines && d.indent > 0. => p.prop.left.max(0.) + d.indent,
            _ => 0.,
        }
    }

    /// Draws the pending letter beside the lines just placed (top and baseline of each, on the
    /// page) at column position `x`, and returns how far down it reaches.
    pub(crate) fn place_drop_cap(&mut self, p: &Paragraph, x: f32, lines: &[(f32, f32)]) -> Option<f32> {
        let d = self.drop.take()?;
        let first = lines.first()?;
        let base = match lines.get(d.lines - 1) {
            Some(l) => l.1,
            None => first.1 + (d.lines - 1) as f32 * d.line,
        };
        let w = d.shape.width * d.size;
        let left = x + p.prop.left.max(0.) + p.prop.first_line.min(0.);
        let lx = if d.margin { left - w - d.distance } else { left };
        let g = self.page_list.last_mut()?;
        g.body.cmds.push(Command::Text { x: lx, y: base, size: d.size, color: d.color, shape: d.shape.clone(), rotation: 0. });
        let top = base - d.size * CAP;
        g.body.texts.push(PageText { turn: 0, angle: crate::Angle::NONE, x: lx, y: top, w, h: d.size * CAP, size: d.size, shape: d.shape, following: After::Paragraph, source: d.source });
        Some(base + d.size * 0.05)
    }
}
