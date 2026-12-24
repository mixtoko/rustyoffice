//! The page a screen reader reads: its text in visual lines, with the cursor and the selection,
//! so that moving the cursor reads lines, words and letters (`ui::access`).
use super::{Pos, WordView};
use crate::Rect;
use layout::After;
use std::collections::HashMap;

/// A visual line of the page, in window coordinates.
pub struct Line {
    pub text: String,
    pub rect: Rect,
    /// It ends a paragraph or a forced line: the reader gets a line break after it.
    pub newline: bool,
    /// Paragraph it belongs to (0 if not editable), for headings.
    pub para: u32,
}
pub struct PageText {
    /// Page shown and how many there are.
    pub page: usize,
    pub pages: usize,
    pub lines: Vec<Line>,
    /// Anchor and cursor as (line, byte in the line), if they are on this page.
    pub sel: Option<((usize, usize), (usize, usize))>,
    pub editable: bool,
    /// Where the cursor is drawn, for a context menu from the keyboard.
    pub caret: Option<(f32, f32)>,
}

impl WordView {
    /// The text of the page with the cursor (or of the page in view). Only what one page holds.
    pub fn access_text(&self) -> Option<PageText> {
        let page = self.sel.map_or_else(|| self.current_page(), |s| s.1.page_idx).min(self.pages.len().checked_sub(1)?);
        let g = &self.pages[page];
        let k = self.k();
        let (ox, oy) = self.origin(page);
        let mut lines: Vec<Line> = vec![];
        // Line and byte where each piece of the page starts.
        let mut starts = Vec::with_capacity(g.texts.len());
        let mut open = false;
        for (q, t) in g.texts.iter().enumerate() {
            let [x, y, w, h] = t.around();
            let r = [ox + x * k, oy + y * k, w * k, h * k];
            if !open {
                lines.push(Line { text: String::new(), rect: r, newline: false, para: t.source.p });
                open = true;
            }
            let last = lines.len() - 1;
            let l = &mut lines[last];
            starts.push((last, l.text.len()));
            // The controls of Latin-1 (U+0080 to U+009F) start with this byte, like some signs.
            if t.shape.text.bytes().any(|b| b < b' ' || b == 0x7f || b == 0xc2) {
                l.text.extend(t.shape.text.chars().map(|c| if c.is_control() { ' ' } else { c }));
            } else {
                l.text += &t.shape.text;
            }
            let (x0, y0) = (l.rect[0].min(r[0]), l.rect[1].min(r[1]));
            l.rect = [x0, y0, (l.rect[0] + l.rect[2]).max(r[0] + r[2]) - x0, (l.rect[1] + l.rect[3]).max(r[1] + r[3]) - y0];
            if l.para == 0 {
                l.para = t.source.p;
            }
            match t.following {
                After::Tab => l.text.push('\t'),
                After::Line | After::Paragraph => {
                    l.newline = true;
                    open = false;
                }
                // The next piece further down is a line the paragraph wrapped onto.
                After::Nothing => open = g.texts.get(q + 1).is_some_and(|n| t.corner_of(n).1 < t.y + t.h * 0.5),
            }
        }
        let place = |p: Pos| -> (usize, usize) {
            if p.page_idx < page {
                return (0, 0);
            }
            if p.page_idx > page {
                return lines.last().map_or((0, 0), |l| (lines.len() - 1, l.text.len()));
            }
            let Some(&(l, b)) = starts.get(p.txt) else { return lines.last().map_or((0, 0), |l| (lines.len() - 1, l.text.len())) };
            let t = &g.texts[p.txt];
            let n = t.shape.text.len();
            let mut i = b + p.byte.min(n);
            while i > 0 && !lines[l].text.is_char_boundary(i.min(lines[l].text.len())) {
                i -= 1;
            }
            (l, i.min(lines[l].text.len()))
        };
        let sel = self.sel.filter(|_| !lines.is_empty()).map(|(a, b)| (place(a), place(b)));
        let caret = self.sel.and_then(|(_, b)| {
            let t = self.pages.get(b.page_idx)?.texts.get(b.txt)?;
            let (ox, oy) = self.origin(b.page_idx);
            let (x, y) = t.at(super::edit::x_of(t, b.byte));
            Some((ox + x * k, oy + y * k))
        });
        let caret = caret.or_else(|| self.waiting_cursor().map(|(i, c)| (self.origin(i).0 + c[0] * k, self.origin(i).1 + (c[1] + c[3] * 0.5) * k)));
        Some(PageText { page, pages: self.pages.len(), lines, sel, editable: self.editing.is_some(), caret })
    }
    /// Outline level (0 is Heading 1) of every heading paragraph. It walks the document once,
    /// so the caller keeps it while `version` does not change.
    pub fn heading_levels(&self) -> HashMap<u32, u8> {
        let mut m = HashMap::new();
        self.with_editor(|e| {
            document::all_paragraphs(&e.doc, &mut |p| {
                if let Some(n) = p.prop.outline.filter(|_| p.id != 0) {
                    m.insert(p.id, n);
                }
            })
        });
        m
    }
}
