//! The left margin of the page chooses text: a click the line beside it, two the paragraph and three
//! everything. Dragged along it, one line or paragraph after another. Beside a table, its rows.
use super::*;
use document::edit::TablePart;

/// What was chosen when the mouse was pressed, and whether it goes by paragraphs.
#[derive(Clone, Copy)]
pub(super) struct Chosen {
    ends: (Pos, Pos),
    paragraphs: bool,
}

impl WordView {
    /// The text beside a point of the left margin.
    fn beside(&self, x: f32, y: f32) -> Option<Pos> {
        if self.slides.is_some() || self.is_reading() || self.editing_story() || self.over_text(x, y) || self.story_gap(x, y).is_some() {
            return None;
        }
        let (i, px, _) = self.in_page(x, y)?;
        let p = self.editable_pos(x, y).filter(|_| (0. ..self.pages[i].margin[3]).contains(&px))?;
        // A text that goes into the margin has none beside it.
        (px < self.pages[i].texts[p.txt].x).then_some(p)
    }
    /// The line, the row of a table or the paragraph with a place.
    fn stretch(&self, p: Pos, paragraph: bool) -> (Pos, Pos) {
        let v = &self.pages[p.page_idx].texts;
        let id = v[p.txt].source.p;
        let row = self.editor().filter(|e| e.in_table(id)).and_then(|e| e.select_cells(id, if paragraph { TablePart::Table } else { TablePart::Row }).ok());
        if let Some(s) = row.and_then(|s| self.pos_of(s.0).zip(self.pos_of(s.1))) {
            return s;
        }
        if paragraph {
            return self.whole_paragraph(p);
        }
        let line = self.line(p);
        let (a, b) = (line.first().copied().unwrap_or(p.txt), line.last().copied().unwrap_or(p.txt));
        (Pos { txt: a, byte: 0, ..p }, Pos { txt: b, byte: v[b].shape.text.len(), ..p })
    }
    /// A click in the left margin; `false` if it was not there.
    pub fn press_margin(&mut self, x: f32, y: f32, extend: bool, times: u32) -> bool {
        self.margin = None;
        let Some(p) = self.beside(x, y) else { return false };
        self.cursor_moved();
        if times >= 3 {
            self.all_text();
            return true;
        }
        let ends = self.stretch(p, times == 2);
        self.margin = Some(Chosen { ends, paragraphs: times == 2 });
        self.sel = Some(match self.sel.filter(|_| extend) {
            Some((a, _)) => (a, if ends.0 < a { ends.0 } else { ends.1 }),
            None => ends,
        });
        true
    }
    /// What was begun in the margin goes on to another line. `false` if it was not begun there.
    pub(super) fn drag_margin(&mut self, to: Option<Pos>) -> bool {
        let Some(m) = self.margin else { return false };
        if let Some(p) = to.filter(|p| self.pages[p.page_idx].texts.get(p.txt).is_some_and(|t| t.source.p != 0)) {
            let s = self.stretch(p, m.paragraphs);
            self.sel = Some(if s.0 < m.ends.0 { (m.ends.1, s.0) } else { (m.ends.0, s.1) });
        }
        true
    }
}
