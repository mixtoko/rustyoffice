//! Line numbers in the margin (`w:lnNumType`, `text:linenumbering-configuration`): each body
//! line placed on a page is remembered with its baseline; when the page is closed the numbers
//! that are multiples of the interval are drawn to the left of the column.
use super::Engine;
use render::Command;
use document::typography::LineRestart;
use document::{Paragraph, PropC};
use std::sync::Arc;

/// Distance from the text when the file says "automatic": Word's quarter of an inch.
const AUTO_DISTANCE: f32 = 18.;

/// A numbered line: baseline and left edge of its column on the page, and the font.
pub(super) type Numbered = (f32, f32, Arc<PropC>);

impl Engine<'_> {
    /// Number of the first line of the page being opened.
    pub(super) fn first_line_number(&self) -> u32 {
        let Some(l) = self.s().line_numbers else { return 1 };
        match self.page_list.last() {
            Some(prev) if l.restart == LineRestart::Continuous || l.restart == LineRestart::Section && prev.sec == self.sec => prev.first_number + prev.lines.len() as u32,
            _ => l.start,
        }
    }

    /// Remembers the lines of a body paragraph just placed at column position `x`.
    pub(super) fn number_lines(&mut self, p: &Paragraph, x: f32, baselines: &[f32]) {
        if self.s().line_numbers.is_none() || p.prop.no_line_numbers || self.in_cell {
            return;
        }
        let g = self.page_idx();
        g.lines.extend(baselines.iter().map(|b| (*b, x, p.end.clone())));
    }

    /// The numbers of a page, to draw with its body.
    pub(super) fn line_number_marks(&mut self, sec: usize, first: u32, lines: &[Numbered], o: &mut Vec<Command>) {
        let Some(l) = self.doc.sections.get(sec).and_then(|s| s.line_numbers) else { return };
        let gap = if l.distance > 0. { l.distance } else { AUTO_DISTANCE };
        for (k, (base, x, prop)) in lines.iter().enumerate() {
            let n = first + k as u32;
            if n % l.count_by.max(1) != 0 {
                continue;
            }
            let face = self.f.find(&prop.font, false, false);
            let shape = self.f.shape_text(&face, &n.to_string());
            let size = prop.size;
            o.push(Command::Text { x: x - gap - shape.width * size, y: *base, size, color: 0, shape, rotation: 0. });
        }
    }
}
