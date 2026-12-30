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

/// A numbered line: baseline and left edge of its column on the page, the font, its number and the
/// section it is of, which may have begun in the middle of the page.
pub(super) type Numbered = (f32, f32, Arc<PropC>, u32, usize);

impl Engine<'_> {
    /// Number of the first line of this section in the page that comes after `prev`.
    pub(super) fn first_line_number(&self, prev: Option<&super::PageState>) -> u32 {
        let Some(l) = self.s().line_numbers else { return 1 };
        let last = prev.and_then(|p| p.lines.last());
        match prev {
            Some(prev) if l.restart == LineRestart::Continuous || l.restart == LineRestart::Section && last.map_or(prev.sec, |l| l.4) == self.sec => last.map_or(prev.first_number, |l| l.3 + 1),
            _ => l.start,
        }
    }

    /// Remembers the lines of a body paragraph just placed at column position `x`. Those of the notes after
    /// the text are not counted, as in Word.
    pub(super) fn number_lines(&mut self, p: &Paragraph, x: f32, baselines: &[f32]) {
        let Some(l) = self.s().line_numbers.filter(|_| !p.prop.no_line_numbers && !self.in_cell && self.tail.is_none()) else { return };
        let sec = self.sec;
        let page = self.page_idx();
        let first = match page.lines.last() {
            Some(last) if last.4 == sec || l.restart != LineRestart::Section => last.3 + 1,
            Some(_) => l.start,
            None if page.sec == sec => page.first_number,
            None => self.first_line_number(self.page_list.len().checked_sub(2).map(|k| &self.page_list[k])),
        };
        self.page_idx().lines.extend(baselines.iter().zip(first..).map(|(b, n)| (*b, x, p.end.clone(), n, sec)));
    }

    /// The numbers of a page, to draw with its body.
    pub(super) fn line_number_marks(&mut self, lines: &[Numbered], o: &mut Vec<Command>) {
        for (base, x, prop, n, sec) in lines {
            let Some(l) = self.doc.sections.get(*sec).and_then(|s| s.line_numbers) else { continue };
            if n % l.count_by.max(1) != 0 {
                continue;
            }
            let gap = if l.distance > 0. { l.distance } else { AUTO_DISTANCE };
            let face = self.f.find(&prop.font, false, false);
            let shape = self.f.shape_text(&face, &n.to_string());
            let size = prop.size;
            o.push(Command::Text { x: x - gap - shape.width * size, y: *base, size, color: 0, shape, rotation: 0. });
        }
    }
}
