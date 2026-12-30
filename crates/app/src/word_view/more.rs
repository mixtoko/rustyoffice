//! What RustyWriter's interface needs from the view: comments in the margin, word count,
//! headers editable in place, and access to the editor.
use super::*;
use render::Fonts;
use document::edit::{Change, Editor, Selection, TextPos};
use document::{Block, RunContent, Document, Paragraph, RevisionKind};
use std::collections::HashMap;

/// Width of the comments column to the right of the pages, in points.
pub const BALLOON_WIDTH: f32 = 190.;

/// Visible comment and where its anchor is on the screen.
pub struct BalloonView {
    pub comment: usize,
    pub data: std::sync::Arc<document::Comment>,
    /// Anchor in the text, in the window's logical pixels.
    pub y: f32,
    pub height: f32,
    /// Right edge of the page.
    pub right_side: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Count {
    pub words: u32,
    pub letters: u32,
}
impl std::ops::AddAssign for Count {
    fn add_assign(&mut self, o: Count) {
        self.words += o.words;
        self.letters += o.letters;
    }
}
impl std::ops::SubAssign for Count {
    fn sub_assign(&mut self, o: Count) {
        self.words = self.words.saturating_sub(o.words);
        self.letters = self.letters.saturating_sub(o.letters);
    }
}
/// What the word count dialog shows: words, characters and characters without spaces.
pub struct Statistics {
    pub all: [u32; 3],
    pub chosen: Option<[u32; 3]>,
    pub pages: u32,
    pub paragraphs: u32,
}
/// How many of these bytes are ASCII before the first one that is not and, among them, a bit for
/// each control character, space, and letter or digit.
#[cfg(target_arch = "x86_64")]
fn kinds(s: &[u8; 16]) -> (u32, u32, u32, u32) {
    use std::arch::x86_64::*;
    // SAFETY: SSE2 is part of x86-64, and the sixteen bytes are read without having to be aligned.
    unsafe {
        let x = _mm_loadu_si128(s.as_ptr().cast());
        let len = (_mm_movemask_epi8(x) as u32 | 1 << 16).trailing_zeros();
        let mask = |v| _mm_movemask_epi8(v) as u32 & ((1 << len) - 1);
        let is = |c: u8| _mm_cmpeq_epi8(x, _mm_set1_epi8(c as i8));
        // Compared with sign: those of ASCII are positive, and the others are out of the mask.
        let among = |v, a: u8, z: u8| _mm_and_si128(_mm_cmpgt_epi8(v, _mm_set1_epi8(a as i8 - 1)), _mm_cmpgt_epi8(_mm_set1_epi8(z as i8 + 1), v));
        let lower = _mm_or_si128(x, _mm_set1_epi8(0x20));
        let letter = _mm_or_si128(among(lower, b'a', b'z'), among(x, b'0', b'9'));
        (len, mask(_mm_or_si128(_mm_cmpgt_epi8(_mm_set1_epi8(0x20), x), is(0x7f))), mask(is(b' ')), mask(letter))
    }
}
/// Words and characters of a text. The whole document goes through it when editing starts: in one
/// pass, and nearly always byte by byte.
pub fn tally(t: &str) -> Count {
    const SPACE: u8 = 1;
    const CONTROL: u8 = 2;
    const LETTER: u8 = 4;
    const ASCII: [u8; 128] = {
        let (mut v, mut i) = ([0; 128], 0);
        while i < 128 {
            let c = i as u8;
            v[i] = if c == b' ' { SPACE } else if c.is_ascii_control() { CONTROL } else if c.is_ascii_alphanumeric() { LETTER } else { 0 };
            i += 1;
        }
        v
    };
    let mut n = Count::default();
    let (b, mut i, mut word) = (t.as_bytes(), 0, false);
    while let Some(&x) = b.get(i) {
        #[cfg(target_arch = "x86_64")]
        if let Some(s) = b[i..].first_chunk::<16>() {
            let (len, controls, spaces, letters) = kinds(s);
            if len > 0 {
                // A word goes on until a space or a control character, as what is carried when adding.
                let goes_on = ((1 << len) - 1) & !(controls | spaces);
                let sum = goes_on + letters + word as u32;
                n.letters += len - controls.count_ones();
                n.words += (letters & !(sum ^ goes_on ^ letters)).count_ones();
                word = sum >> len != 0;
                i += len as usize;
                continue;
            }
        }
        let (space, control, letter) = if let Some(k) = ASCII.get(x as usize) {
            i += 1;
            (k & SPACE != 0, k & CONTROL != 0, k & LETTER != 0)
        } else {
            let Some(c) = t.get(i..).and_then(|t| t.chars().next()) else { break };
            i += c.len_utf8();
            (c.is_whitespace(), c.is_control(), c.is_alphanumeric())
        };
        n.letters += !control as u32;
        n.words += (letter && !word) as u32;
        word = !(space || control) && (word || letter);
    }
    n
}
/// Text of a paragraph that counts between two positions: without what was deleted.
fn live_text(p: &Paragraph, from: u32, until: u32) -> String {
    let mut s = String::new();
    let mut q = 0u32;
    for t in &p.chunks {
        let end = q + t.content.len() as u32;
        let (a, b) = (from.max(q), until.min(end));
        if a < b && !t.prop.change.as_ref().is_some_and(|c| c.kind == RevisionKind::Deleted) {
            match &t.content {
                RunContent::Text(x) => s.push_str(x.get((a - q) as usize..(b - q) as usize).unwrap_or("")),
                RunContent::Note(_) | RunContent::Object(_) => {}
                _ => s.push(' '),
            }
        }
        q = end;
    }
    s
}
fn count_paragraph(p: &Paragraph) -> Count {
    let t = live_text(p, 0, u32::MAX);
    let mut n = tally(&t);
    // The word that begins in a drop cap is counted in the paragraph it belongs to.
    if p.prop.drop_cap.is_some() && t.chars().last().is_some_and(char::is_alphanumeric) {
        n.words = n.words.saturating_sub(1);
    }
    n
}

/// The cells of a table with the number of their text, if they have one.
fn cells(t: &document::Table) -> Option<impl Iterator<Item = (u64, &document::Cell)>> {
    let known = t.rows.iter().all(|r| r.texts.len() == r.cells.len());
    known.then(|| t.rows.iter().flat_map(|r| r.texts.iter().map(|t| t.number()).zip(&r.cells)))
}
/// Count of the document body: per paragraph, so only the one that changes is redone.
#[derive(Default)]
pub struct WordCounts {
    by: HashMap<u32, Count>,
    total: Option<Count>,
    /// The last table something was written in, and what each cell had.
    cells: Option<((usize, usize), Vec<(u64, Count)>)>,
    sel: Option<((TextPos, TextPos), Count)>,
}
impl WordCounts {
    /// Records what changed; whatever is unknown is counted again when asked for.
    pub fn change(&mut self, c: Change, d: &Document) {
        self.sel = None;
        if let Change::Paragraph(s, b) | Change::Block(s, b) = c {
            if self.change_cells(s, b, d) {
                return;
            }
        }
        if !matches!(c, Change::Nothing | Change::Comments | Change::Story) {
            self.cells = None;
        }
        match c.in_text() {
            Change::Nothing | Change::Comments | Change::Story => {}
            Change::Paragraph(s, b) => {
                let Some(block) = d.sections.get(s).and_then(|x| x.blocks.get(b)) else {
                    self.total = None;
                    return;
                };
                document::paragraphs(std::slice::from_ref(block), &mut |p| {
                    let fresh = count_paragraph(p);
                    if let (Some(t), Some(former)) = (&mut self.total, self.by.insert(p.id, fresh)) {
                        *t -= former;
                        *t += fresh;
                    } else {
                        self.total = None;
                    }
                });
                if let (Block::Table(t), Some(_)) = (block, self.total) {
                    self.cells = cells(t).map(|v| ((s, b), v.map(|(n, c)| (n, self.of_cell(c))).collect()));
                }
            }
            // The first half keeps the paragraph's id; the second is new.
            Change::Split(s, b) => {
                let bl = d.sections.get(s).map(|x| &x.blocks[..]).unwrap_or_default();
                let (Some(Block::Paragraph(p)), Some(Block::Paragraph(q))) = (bl.get(b), bl.get(b + 1)) else {
                    self.total = None;
                    return;
                };
                let (a, n) = (count_paragraph(p), count_paragraph(q));
                match (&mut self.total, self.by.insert(p.id, a)) {
                    (Some(t), Some(former)) if self.by.insert(q.id, n).is_none() => {
                        *t -= former;
                        *t += a;
                        *t += n;
                    }
                    _ => self.total = None,
                }
            }
            Change::Block(..) | Change::Join(..) | Change::Notes(..) | Change::End { .. } | Change::All => self.total = None,
        }
    }
    /// What was written is in the same table as the last time: only the cells with another text are
    /// counted. `false` if it is not, or it has other cells.
    fn change_cells(&mut self, s: usize, b: usize, d: &Document) -> bool {
        let Some(Block::Table(t)) = d.sections.get(s).and_then(|x| x.blocks.get(b)) else { return false };
        let Some(mut total) = self.total else { return false };
        let Some((_, mut old)) = self.cells.take_if(|c| c.0 == (s, b)) else { return false };
        let n: usize = t.rows.iter().map(|r| r.cells.len()).sum();
        let Some(now) = cells(t).filter(|_| n == old.len()) else { return false };
        for ((stamp, count), (new, c)) in old.iter_mut().zip(now).filter(|(a, b)| a.0 != b.0) {
            total -= *count;
            document::paragraphs(&c.blocks, &mut |p| {
                self.by.insert(p.id, count_paragraph(p));
            });
            (*stamp, *count) = (new, self.of_cell(c));
            total += *count;
        }
        (self.total, self.cells) = (Some(total), Some(((s, b), old)));
        true
    }
    /// What a cell has, all its paragraphs already counted.
    fn of_cell(&self, c: &document::Cell) -> Count {
        let mut n = Count::default();
        document::paragraphs(&c.blocks, &mut |p| n += self.by.get(&p.id).copied().unwrap_or_default());
        n
    }
    fn total(&mut self, d: &Document) -> Count {
        if let Some(t) = self.total {
            return t;
        }
        self.by.clear();
        let mut t = Count::default();
        for s in &d.sections {
            document::paragraphs(&s.blocks, &mut |p| {
                let c = count_paragraph(p);
                t += c;
                self.by.insert(p.id, c);
            });
        }
        self.total = Some(t);
        t
    }
}
pub fn thousands(n: u32) -> String {
    let s = n.to_string();
    let mut o = String::new();
    // As the locale groups thousands: a dot in Spanish, a comma in English, a space in French.
    let cv = ::ooxml::regional::current();
    for (i, c) in s.chars().enumerate() {
        o.push(c);
        if cv.separates(s.len() - 1 - i) {
            o.push(cv.thousands);
        }
    }
    o
}
fn words(n: u32) -> String {
    // Polish has a form of its own for 2 to 4, 22 to 24...
    let few = crate::lang::lang() == crate::lang::Lang::Pl && matches!(n % 10, 2..=4) && !matches!(n % 100, 12..=14);
    format!("{} {}", thousands(n), if few { "słowa" } else { crate::lang::tr(if n == 1 { "palabra" } else { "palabras" }) })
}

impl WordView {
    pub fn editor(&self) -> Option<&Editor> {
        self.editing.as_ref().map(|e| &e.ed)
    }
    pub fn editor_mut(&mut self) -> Option<&mut Editor> {
        self.editing.as_mut().map(|e| &mut e.ed)
    }
    pub fn current_selection(&self) -> Option<Selection> {
        self.selection().ok()
    }
    /// Lays out everything again, because of a change in what is shown.
    pub fn relayout(&mut self, f: &mut Fonts) {
        let Some(e) = &mut self.editing else { return };
        e.ed.force_full();
        let s = self.selection().ok();
        let (x, y) = (self.x, self.y);
        let s = s.unwrap_or_else(|| {
            let i = self.editing.as_ref().map(|e| e.ed.start()).unwrap_or_default();
            (i, i)
        });
        let before = self.sel;
        self.redo(f, s);
        if before.is_none() {
            self.sel = None;
        }
        self.scroll_to(false, x);
        self.scroll_to(true, y);
    }
    /// Puts the cursor at a position in the document and shows it.
    /// The same in one of the pages that show it, for what is in several: a header.
    pub fn go_to_page_pos(&mut self, page_idx: usize, at: document::edit::TextPos) {
        self.sel = None;
        if let Some(e) = &mut self.editing {
            e.near = page_idx;
        }
        self.go_to_pos((at, at));
    }
    pub fn go_to_pos(&mut self, s: Selection) {
        self.cursor_moved();
        self.set_sel(s);
        self.out_of_story(s.1.p);
    }
    /// The cursor has gone from a header to the text by itself: it is no longer being edited.
    fn out_of_story(&mut self, p: u32) {
        self.in_story &= !self.editing.as_ref().is_some_and(|e| e.ed.in_body(p));
    }
    /// The same after finding something.
    pub(super) fn found_out_of_story(&mut self) {
        if let Ok(s) = self.selection() {
            self.out_of_story(s.1.p);
        }
    }

    /// The drawing in the line of the text that is all there is in the selection.
    pub fn lone_object(&self) -> Option<u32> {
        let (a, b) = self.selection().ok().filter(|_| !self.has_ranges())?;
        let one = a.p == b.p && a.i.abs_diff(b.i) == 1;
        self.editor().filter(|_| one)?.object_at(document::edit::TextPos { i: a.i.min(b.i), ..a })
    }
    /// The selection as blocks, to give it as HTML when another program asks for it.
    pub fn selection_excerpt(&self, cut: bool) -> Option<document::edit::Excerpt> {
        let s = self.selection().ok().filter(|s| s.0 != s.1)?;
        if self.has_ranges() {
            return Some(self.editor()?.excerpt_ranges(&[self.more_texts(), vec![s]].concat()));
        }
        let e = self.editor()?;
        Some(if cut { e.excerpt_to_cut(s) } else { e.excerpt(s) })
    }
    /// The document as text (`txt`) or as a web page (`html`), and what is lost; `None` for any other extension.
    pub fn export(&self, ext: &str, title: &str) -> Option<Result<(Vec<u8>, Vec<String>), String>> {
        if !matches!(ext, "txt" | "html" | "htm" | "md" | "epub") {
            return None;
        }
        let Some(e) = self.editor() else { return Some(Err("el documento no se puede leer para exportarlo".into())) };
        let t = title.rsplit_once('.').map_or(title, |x| x.0);
        let (s, lost) = match ext {
            "txt" => document::export::text(&e.doc),
            "md" => return Some(Ok(document::plain::from_document(&e.doc, document::plain::Format::Markdown, None, t))),
            "epub" => return Some(super::book_fonts::epub(&e.doc, &epub_options(&e.doc, t))),
            _ => document::export::page(&e.doc, t),
        };
        Some(Ok((s.into_bytes(), lost)))
    }

    // ---------- Word count ----------

    /// Words and characters of the document and of the selection, for the bottom bar.
    pub fn word_count(&mut self) -> Option<String> {
        let (total, selected) = self.counts()?;
        // What is only deleted text counts nothing.
        Some(match selected.filter(|c| c.words + c.letters > 0) {
            Some(c) if c.letters == 1 => trf!("{} y 1 carácter elegidos, de {}", words(c.words), words(total.words)),
            Some(c) => trf!("{} y {} caracteres elegidos, de {}", words(c.words), thousands(c.letters), words(total.words)),
            None if total.letters == 1 => trf!("{}, 1 carácter", words(total.words)),
            None => trf!("{}, {} caracteres", words(total.words), thousands(total.letters)),
        })
    }
    /// The same in numbers, of all of it and of what is chosen.
    fn counts(&mut self) -> Option<(Count, Option<Count>)> {
        let sel = self.selection().ok();
        let block = sel.filter(|s| s.0 != s.1).and_then(|s| self.count_cells(s));
        let e = self.editing.as_ref()?;
        let total = self.count.total(&e.ed.doc);
        let selected = match sel.filter(|s| s.0 != s.1) {
            Some(s) => {
                let s = e.ed.normalized(s);
                match self.count.sel {
                    Some((k, c)) if k == s => Some(c),
                    _ => {
                        let mut c = Count::default();
                        let mut p = Some(s.0.p).filter(|_| block.is_none());
                        block.iter().flatten().filter_map(|q| e.ed.paragraph(*q)).for_each(|q| c += count_paragraph(q));
                        let mut n = 0;
                        while let Some(q) = p {
                            if let Some(para) = e.ed.paragraph(q) {
                                // Whole, it was counted for the total. A drop cap is not counted the same there.
                                let whole = q != s.0.p && q != s.1.p && para.prop.drop_cap.is_none();
                                if let Some(known) = self.count.by.get(&q).filter(|_| whole) {
                                    c += *known;
                                    p = e.ed.neighbor(q, 1);
                                    n += 1;
                                    if n > 200_000 {
                                        break;
                                    }
                                    continue;
                                }
                                let (d, h) = (if q == s.0.p { s.0.i } else { 0 }, if q == s.1.p { s.1.i } else { u32::MAX });
                                c += tally(&live_text(para, d, h));
                            }
                            n += 1;
                            if q == s.1.p || n > 200_000 {
                                break;
                            }
                            p = e.ed.neighbor(q, 1);
                        }
                        self.count.sel = Some((s, c));
                        Some(c)
                    }
                }
            }
            None => None,
        };
        let more = self.count_ranges();
        let selected = selected.map(|mut c| {
            c += more;
            c
        });
        Some((total, selected))
    }
    /// Pages, words, characters with and without spaces, and paragraphs of the document, and the
    /// words and characters of what is chosen.
    pub fn statistics(&mut self) -> Option<Statistics> {
        let (all, chosen) = self.counts()?;
        let (mut spaces, mut paragraphs) = (0, 0);
        for s in &self.editing.as_ref()?.ed.doc.sections {
            document::paragraphs(&s.blocks, &mut |p| {
                let t = live_text(p, 0, u32::MAX);
                spaces += t.chars().filter(|c| c.is_whitespace() && !c.is_control()).count() as u32;
                paragraphs += t.chars().any(|c| !c.is_whitespace()) as u32;
            });
        }
        let chosen_spaces = self.copy().chars().filter(|c| c.is_whitespace() && !c.is_control()).count() as u32;
        let row = |c: Count, spaces: u32| [c.words, c.letters, c.letters.saturating_sub(spaces)];
        Some(Statistics { all: row(all, spaces), chosen: chosen.map(|c| row(c, chosen_spaces)), pages: self.pages.len() as u32, paragraphs })
    }

    // ---------- Comments in the margin ----------

    /// Comments column on the right, if any page has them.
    pub(super) fn measure_balloons(&mut self) {
        self.measure_balloons_here();
        self.measure_other();
    }
    pub(super) fn measure_balloons_here(&mut self) {
        self.extra = if !self.no_comments && self.reading.is_none() && self.columns() == 1 && self.pages.iter().any(|g| !g.balloons.is_empty()) { BALLOON_WIDTH } else { 0. };
    }
    /// Comments of the visible pages, with their anchor on the screen.
    pub fn balloons(&self) -> Vec<BalloonView> {
        let mut v = vec![];
        if self.extra == 0. || self.pages.is_empty() {
            return v;
        }
        let k = self.k();
        let [_, ay, _, ah] = self.area;
        let mut i = self.page_at(self.y);
        while i < self.pages.len() {
            let (x, y) = self.origin(i);
            if y > ay + ah {
                break;
            }
            let g = &self.pages[i];
            for b in &g.balloons {
                v.push(BalloonView { comment: b.comment, data: b.data.clone(), y: y + b.y * k, height: b.h * k, right_side: x + g.width * k });
            }
            i += 1;
        }
        v
    }
    pub fn zoom_real(&self) -> f32 {
        self.k()
    }

    // ---------- Headers and footers in place ----------

    /// Whether a text on the page can be touched now: headers and footers only while editing them.
    pub(super) fn accepts(&self, p: u32) -> bool {
        match &self.editing {
            Some(e) if p != 0 => e.ed.in_story(p) == self.in_story,
            _ => true,
        }
    }
    /// Double click on a header or footer edits it; a click on the text goes back to the body.
    pub(super) fn touch_story(&mut self, x: f32, y: f32, times: u32) {
        let Some(e) = &self.editing else { return };
        let Some((page_idx, px, py)) = self.in_page(x, y) else { return };
        let far = |p: f32, a: f32, t: f32| if p < a { a - p } else { (p - a - t).max(0.) };
        let near = self.pages[page_idx].texts.iter().filter(|t| t.source.p != 0).min_by(|a, b| {
            let d = |t: &PageText| {
                let (px, py) = t.flat(px, py);
                far(py, t.y, t.h) * 100. + far(px, t.x, t.w)
            };
            d(a).total_cmp(&d(b))
        });
        let Some(t) = near else { return };
        let area = e.ed.in_story(t.source.p);
        let inside = far(t.flat(px, py).1, t.y, t.h) < 4.;
        if area && times >= 2 && inside {
            self.enter_story();
        } else if self.in_story && !area && inside || self.in_story && !self.beside_story(page_idx, py) {
            self.in_story = false;
        }
    }
    /// Whether a height of the page is that of its header or its footer, or beyond them.
    fn beside_story(&self, page_idx: usize, py: f32) -> bool {
        let Some(e) = &self.editing else { return false };
        let g = &self.pages[page_idx];
        let middle = g.height / 2.;
        g.texts.iter().filter(|t| t.source.p != 0 && e.ed.in_story(t.source.p)).any(|t| if t.y > middle { py > t.y - 4. } else { py < t.y + t.h + 4. })
    }
    /// Double click in the gap above or below a page: header (`false`) or footer (`true`).
    pub fn story_gap(&self, x: f32, y: f32) -> Option<(usize, bool)> {
        let e = self.editing.as_ref()?;
        let (page_idx, px, py) = self.in_page(x, y)?;
        let g = &self.pages[page_idx];
        if px < 0. || px > g.width || py < 0. || py > g.height {
            return None;
        }
        // The page's section: that of the first body text it has.
        let p = g.texts.iter().find(|t| t.source.p != 0 && e.ed.in_body(t.source.p))?.source.p;
        let s = e.ed.doc.sections.get(e.ed.section_of(p))?;
        if py < s.margin[0] {
            Some((page_idx, false))
        } else if py > s.height - s.margin[2] {
            Some((page_idx, true))
        } else {
            None
        }
    }
    pub fn editing_story(&self) -> bool {
        self.in_story
    }
    /// Back to the body, with the cursor where it was before or in the first text of the page.
    pub fn leave_story(&mut self) {
        if !std::mem::take(&mut self.in_story) {
            return;
        }
        let page_idx = self.sel.map_or(self.current_page(), |s| s.1.page_idx);
        let Some(e) = &self.editing else { return };
        let first = || self.pages.get(page_idx)?.texts.iter().find(|t| t.source.p != 0 && e.ed.in_body(t.source.p)).map(|t| document::edit::TextPos { p: t.source.p, i: t.source.begin });
        // The body may have changed since: undone, or replaced.
        let s = self.before_story.map(|s| e.ed.whole_letters(s)).filter(|s| e.ed.in_body(s.p) && self.pos_of(*s).is_some()).or_else(first).unwrap_or_else(|| e.ed.start());
        self.go_to_pos((s, s));
    }
    pub fn enter_story(&mut self) {
        if !self.in_story {
            self.before_story = self.selection().ok().map(|s| s.1).filter(|s| self.editing.as_ref().is_some_and(|e| e.ed.in_body(s.p)));
        }
        self.in_story = true;
    }
    /// On-screen box of the headers and footers of the visible pages, to outline them.
    pub fn story_boxes(&self) -> Vec<(Rect, bool, usize)> {
        let mut v = vec![];
        let Some(e) = self.editing.as_ref().filter(|_| self.in_story) else { return v };
        let k = self.k();
        let [_, ay, _, ah] = self.area;
        let mut i = self.page_at(self.y);
        while i < self.pages.len() {
            let (x, y) = self.origin(i);
            if y > ay + ah {
                break;
            }
            let g = &self.pages[i];
            let middle = g.height / 2.;
            for footer in [false, true] {
                let ts: Vec<&PageText> = g.texts.iter().filter(|t| t.source.p != 0 && e.ed.in_story(t.source.p) && (t.y > middle) == footer).collect();
                if ts.is_empty() {
                    continue;
                }
                let y0 = ts.iter().map(|t| t.y).fold(f32::MAX, f32::min);
                let y1 = ts.iter().map(|t| t.y + t.h).fold(0., f32::max);
                v.push(([x, y + y0 * k - 3., g.width * k, (y1 - y0) * k + 6.], footer, i));
            }
            i += 1;
        }
        v
    }
    /// How each page writes its number.
    pub fn page_labels(&self) -> Vec<String> {
        self.pages.iter().map(|g| g.label.clone()).collect()
    }
    /// Page of each paragraph (the first one it appears on), from 1.
    pub fn paragraph_pages(&self) -> HashMap<u32, usize> {
        first_pages(&self.pages)
    }
    /// Page for the status bar: that of the cursor while it is in sight, otherwise the one on top.
    pub fn shown_page(&self) -> usize {
        let Some((page_idx, at)) = self.cursor() else { return self.current_page() };
        let k = self.k();
        let y = self.origin(page_idx).1 + at[1] * k;
        if y + at[3] * k > self.area[1] && y < self.area[1] + self.area[3] { page_idx } else { self.current_page() }
    }
    /// Page of the cursor, counting from 1.
    pub fn cursor_page(&self) -> usize {
        self.sel.map_or(self.current_page(), |s| s.1.page_idx) + 1
    }
}

/// Page of each paragraph, from 1: the first one with some of its words, that one after a page break at
/// its beginning. One with none, where it is.
fn first_pages(pages: &[layout::Page]) -> HashMap<u32, usize> {
    let mut m: HashMap<u32, (usize, bool)> = HashMap::new();
    for (i, g) in pages.iter().enumerate() {
        for t in g.texts.iter().filter(|t| t.source.p != 0) {
            let words = t.following == After::Tab || !t.shape.text.is_empty();
            let at = m.entry(t.source.p).or_insert((i + 1, words));
            if words && !at.1 {
                *at = (i + 1, true);
            }
        }
    }
    m.into_iter().map(|(p, at)| (p, at.0)).collect()
}
/// The dashed line under each commented text, up to the right side of the page. Replies share it.
pub(super) fn balloon_lines(g: &layout::Page, k: f32) -> Vec<Command> {
    let shared = |b: &layout::Balloon| b.data.parent.is_some_and(|p| g.balloons.iter().any(|x| x.comment == p));
    g.balloons
        .iter()
        .filter(|b| !shared(b))
        .map(|b| Command::Line { x0: b.x, y0: b.y + b.h, x1: g.width, y1: b.y + b.h, thickness: 1. / k, color: layout::author_color(&b.data.author), dash: render::Dash::Dashed })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_words_and_chars() {
        assert_eq!(tally("Hola, mundo  bonito"), Count { words: 3, letters: 19 });
        assert_eq!(tally(" — ¿y? "), Count { words: 1, letters: 7 });
        assert_eq!(tally(""), Count::default());
        // Like the plain way of saying it.
        let plain = |t: &str| Count { words: t.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| w.chars().any(char::is_alphanumeric)).count() as u32, letters: t.chars().filter(|c| !c.is_control()).count() as u32 };
        let some = ['a', ' ', '-', '\t', '\n', '\u{7f}', '\u{85}', '\u{a0}', '\u{ad}', 'ñ', '—', '٣', '漢', '\u{2003}', '\u{1c}', '😀', '9', '\u{301}'];
        let mut k = 5usize;
        for len in 0..3000 {
            let t: String = (0..len % 12).map(|_| {
                k = k * 48271 % 2147483647;
                some[k % some.len()]
            }).collect();
            assert_eq!(tally(&t), plain(&t), "{t:?}");
        }
        // Long ones, nearly all of ASCII.
        for len in 0..3000 {
            let t: String = (0..len % 90).map(|_| {
                k = k * 48271 % 2147483647;
                if k % 13 == 0 { some[k / 13 % some.len()] } else { (k / 13 % 128) as u8 as char }
            }).collect();
            assert_eq!(tally(&t), plain(&t), "{t:?}");
        }
        assert_eq!(thousands(1234567), "1.234.567");
    }
    #[test]
    fn a_word_that_begins_in_a_drop_cap_is_one() {
        let mut e = document::edit::Editor::blank();
        let s = (e.start(), e.start());
        let s = e.write(s, "Había una vez", &[]).unwrap();
        let words = |e: &document::edit::Editor| WordCounts::default().total(&e.doc);
        let before = words(&e);
        assert_eq!(before, Count { words: 3, letters: 13 });
        e.set_drop_cap(s, Some(document::edit::DropCapSettings { lines: 3, letters: 1, distance: 6. })).unwrap();
        assert_eq!(words(&e), before);
    }
    /// Whatever is written in a table, the count is that of counting everything.
    #[test]
    fn a_table_is_counted_by_its_cells() {
        let mut e = document::edit::Editor::blank();
        let at = e.start();
        let mut s = e.insert_table((at, at), 6, 3).unwrap();
        e.take_change();
        let mut n = WordCounts::default();
        n.total(&e.doc);
        let mut kept = 0;
        for i in 0..40 {
            s = match i % 10 {
                3 => e.split(s).unwrap(),
                5 => e.undo(false).unwrap(),
                7 => {
                    let mut p = s.1.p;
                    (0..4).for_each(|_| p = e.neighbor(p, 1).unwrap_or(p));
                    let at = document::edit::TextPos { p, i: 0 };
                    (at, at)
                }
                8 if i == 18 => e.insert_table(s, 2, 2).unwrap(),
                _ => e.write(s, ["uno ", "dos", " y tres"][i % 3], &[]).unwrap(),
            };
            n.change(e.take_change(), &e.doc);
            kept += (n.total.is_some() && n.cells.is_some()) as usize;
            assert_eq!(n.total(&e.doc), WordCounts::default().total(&e.doc), "{i}");
        }
        assert!(kept > 15, "{kept}");
    }
    #[test]
    fn thousands_in_english() {
        use ::ooxml::regional::{with_regional, Regional};
        with_regional(Regional::EnUs, || {
            assert_eq!(thousands(1695), "1,695");
            assert_eq!(thousands(999), "999");
        });
        assert_eq!(with_regional(Regional::FrFr, || thousands(1695)), "1\u{a0}695");
        assert_eq!(with_regional(Regional::EnIn, || (thousands(100), thousands(1234567))), ("100".into(), "12,34,567".into()));
        assert_eq!(thousands(1695), "1.695");
    }
}

/// The book's data: the document's own title and author, else the file name; the language of
/// the interface when the text does not say one; the first image as the cover.
fn epub_options(d: &document::Document, file: &str) -> document::epub::EpubOptions {
    let title = if d.field_data.title.trim().is_empty() { file.to_string() } else { d.field_data.title.clone() };
    let modified = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs());
    document::epub::EpubOptions { title, author: d.field_data.author.clone(), nobody: crate::settings::private(), lang: crate::lang::lang().code().into(), cover: true, modified }
}
