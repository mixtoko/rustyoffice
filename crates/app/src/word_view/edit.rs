//! Cursor, movements and changes on the open document.
use super::*;
use crate::ui::{Appearance, Key};
use layout::Relaid;
use render::Fonts;
use document::edit::{Change, Editor, CharFormat, Clip, Selection, StyleName, TextPos};
use ooxml::theme::picked::plain;
use document::{Align, RunContent, PropC};
mod writer_layout;
pub use float_table::TableBox;
pub use writer_layout::{ColumnBorder, NavChanges, ObjectView};

/// A style in the language of the interface.
fn shown(s: &StyleName) -> String {
    crate::lang::style_name(&s.name, s.own)
}
/// What the bar says of letters like these in this paragraph, with the identifier of its style.
pub(super) fn look_of(p: &document::Paragraph, c: &PropC) -> Appearance {
    Appearance {
        font: c.font.to_string(),
        size: c.size,
        bold: c.bold,
        italic: c.italic,
        underline: c.underline.is_some(),
        strike: c.strike || c.double_strike,
        position: c.position,
        color: c.color,
        fill: c.background,
        // As it is seen: the start of a right-to-left paragraph is on the right.
        align: match (p.prop.align, p.prop.rtl) {
            (Align::Left, false) | (Align::Right, true) => 0,
            (Align::Center, _) => 1,
            (Align::Right, false) | (Align::Left, true) => 2,
            (_, _) => 3,
        },
        rtl: (p.prop.rtl || p.chunks.iter().any(|t| matches!(&t.content, document::RunContent::Text(s) if render::bidi::has_rtl(s)))).then_some(p.prop.rtl),
        // The headings of LibreOffice are in a list whose marker is nothing.
        list: list_of(p),
        paragraph: Some(p.prop.style.clone()),
        ..Default::default()
    }
}
/// 1 if it is in a list of bullets, and 2 in a numbered one.
fn list_of(p: &document::Paragraph) -> u8 {
    p.mark.as_ref().filter(|m| p.prop.num.is_some() && !m.text.trim().is_empty()).map_or(0, |m| if m.text.chars().any(char::is_alphanumeric) { 2 } else { 1 })
}
/// Whether all the selection is bold, italic, underlined and struck out, and in a list like that.
#[derive(Clone, Copy)]
struct Every {
    looks: [bool; 4],
    list: bool,
}
impl EditState {
    /// Of letters that are like `looks` where the selection begins, and in that list.
    fn every(&self, s: Selection, looks: [bool; 4], list: u8) -> Every {
        if let Some((v, of, e)) = self.every.get().filter(|_| !self.ed.has_ranges()) {
            if v == self.ed.version() && of == s {
                return e;
            }
        }
        let fs: [fn(&PropC) -> bool; 4] = [|c| c.bold, |c| c.italic, |c| c.underline.is_some(), |c| c.strike || c.double_strike];
        let mut e = Every { looks, list: list == 0 || self.ed.every_paragraph(s, |p| list_of(p) == list) };
        for (on, f) in e.looks.iter_mut().zip(fs) {
            *on = *on && self.ed.every_letter(s, f) != Some(false);
        }
        self.every.set(Some((self.ed.version(), s, e)));
        e
    }
}
/// Whether the keys go to a paragraph from this one. Of many pieces in a row of the same one, it is
/// looked up once.
fn same_story_as(ed: Option<&Editor>, p: u32) -> impl Fn(u32) -> bool + '_ {
    let last = std::cell::Cell::new((p, true));
    move |q| {
        if q != last.get().0 {
            last.set((q, q != 0 && ed.is_none_or(|e| e.same_story(q, p))));
        }
        last.get().1
    }
}
/// A change of the document: it is given the selection and says the new one.
pub type Operation<'a> = Box<dyn FnOnce(&mut Editor, Selection) -> Result<Selection, String> + 'a>;
pub(super) mod merge;

mod equation;
mod float_table;
mod table_side;
pub use table_side::Gap;
mod inside;
mod linked;
mod by_hand;
pub use by_hand::{lines_of, Line};

/// Of how many steps it is kept what was seen.
const MOST_SEEN: usize = 500;
/// Places of the last changes to go back to: one a paragraph.
const MOST_PLACES: usize = 4;
/// What is needed to edit. It exists once the cursor is placed.
pub(super) struct EditState {
    pub(super) ed: Editor,
    styles: Vec<StyleName>,
    /// Formatting chosen for the next thing typed.
    pending: Vec<CharFormat>,
    /// Column kept when moving up and down.
    column: Option<f32>,
    /// What was seen when each undo step was begun, by its number, and where the cursor took the view then.
    seen_from: std::collections::BTreeMap<u64, (f64, f64)>,
    checkpoints: layout::Checkpoints,
    /// Layout in another thread and changes for the navigator.
    background: writer_layout::Background,
    /// What all the selection is, of this version of the document.
    every: std::cell::Cell<Option<(u64, Selection, Every)>>,
    /// Page of the cursor, to start looking there for the text that has it now.
    pub(super) near: usize,
    /// For which paragraph, object chosen and version it was last looked at whether a shape is seen straight.
    looked: (u32, u32, u64),
    /// The shape has turned under the mouse since it was pressed.
    slipped: bool,
    /// The shape without text that is written in.
    hollow: Option<inside::Hollow>,
    /// Where the last changes were, the newest last.
    places: Vec<TextPos>,
}

/// Distance from the start of the text to a byte.
pub(super) fn x_of(t: &PageText, b: usize) -> f32 {
    if t.shape.rtl {
        // Right to left: from the right edge, what is before `b` takes its width.
        return if b >= t.shape.text.len() { 0. } else { (t.length() - t.shape.advance_to(b) * t.size).max(0.) };
    }
    if b == 0 {
        0.
    } else if b >= t.shape.text.len() {
        t.length().max(t.shape.width * t.size)
    } else {
        t.shape.x_of(b) * t.size
    }
}

/// The byte of a right-to-left text closest to distance `d` from its left edge.
pub(super) fn rtl_byte_at(t: &PageText, d: f32) -> usize {
    let end = t.shape.text.len().max(t.source.fixed as usize);
    if t.source.fixed {
        return (d < t.length() / 2.) as usize * end;
    }
    if d >= t.length() {
        0
    } else if d <= 0. {
        end
    } else {
        t.shape.byte_at(d / t.size.max(0.1))
    }
}

/// Without a name, that of the system stays.
fn sign(e: &mut Editor, name: &str) {
    if !name.trim().is_empty() {
        e.author = name.trim().into();
    }
}

impl EditState {
    /// After a change that was begun with that step to come, and with the view at `y`.
    fn note_seen(&mut self, mark: u64, y: f64) {
        // Several steps made one have the number of any of them.
        let Some(k) = self.ed.last_step().filter(|k| *k >= mark) else { return };
        self.seen_from.insert(k, (y, y));
        if self.seen_from.len() > MOST_SEEN {
            self.seen_from.pop_first();
        }
    }
    /// The same for where the cursor was left.
    fn note_place(&mut self, mark: u64, at: TextPos) {
        if self.ed.last_step().is_none_or(|k| k < mark) {
            return;
        }
        self.places.retain(|p| p.p != at.p);
        if self.places.len() >= MOST_PLACES {
            self.places.remove(0);
        }
        self.places.push(at);
    }
}

impl WordView {
    /// It can be edited. The pages are the same, and now each text knows where it comes from.
    pub fn set_editor(&mut self, ed: Editor, f: &mut Fonts) {
        let (p, checkpoints) = layout::layout_editable(&ed.doc, f);
        self.put_editor(ed, p, checkpoints);
    }
    /// The same after a click on the text: in a long document only the pages up to those that can
    /// be seen are laid out now, if they are among the first, and the rest in another thread.
    pub fn set_editor_here<F: Fn() + Send + Sync + 'static>(&mut self, ed: Editor, f: &mut Fonts, wake: F) {
        /// Going through more would take as long as all of it seems to.
        const NEAR: usize = 24;
        let n = self.page_at(self.y) + self.pages_seen() + 1;
        let mut p = std::mem::take(&mut self.pages);
        let first = if n <= NEAR && p.len() >= writer_layout::BACKGROUND_LAYOUT_FROM { layout::layout_first(&ed.doc, f, n, &mut p) } else { None };
        self.pages = p;
        match first {
            Some(checkpoints) => {
                let (p, sel) = (std::mem::take(&mut self.pages), self.sel);
                self.put_editor(ed, p, checkpoints);
                // With nowhere to put it, where `put_editor` has.
                if sel.is_some() {
                    self.sel = sel.filter(|s| [s.0, s.1].iter().all(|q| q.page_idx < n && self.pages.get(q.page_idx).is_some_and(|g| q.txt < g.texts.len())));
                }
                self.wake_with(|| wake);
                self.rest_in_background();
            }
            None => self.set_editor(ed, f),
        }
    }
    fn put_editor(&mut self, mut ed: Editor, p: Vec<Page>, checkpoints: layout::Checkpoints) {
        let at_start = self.opening.take().is_some();
        ed.take_change();
        sign(&mut ed, &crate::settings::user_name());
        ed.form_hint = crate::lang::tr("Escribe aquí").into();
        ed.pick_hints = [crate::lang::tr("Elige una opción").into(), crate::lang::tr("Elige una fecha").into()];
        let equal = p.len() == self.pages.len() && p.iter().zip(&self.pages).all(|(a, b)| a.texts.len() == b.texts.len());
        let sel = self.sel.filter(|_| equal);
        let matches = std::mem::take(&mut self.matches);
        self.set_pages(p);
        if equal {
            self.matches = matches;
        }
        let styles = ed.style_names();
        self.sel = sel;
        self.editing = Some(Box::new(EditState { ed, places: vec![], styles, pending: vec![], column: None, seen_from: Default::default(), checkpoints, background: Default::default(), every: Default::default(), near: 0, looked: Default::default(), slipped: false, hollow: None }));
        if self.sel.is_none() && at_start {
            // Without showing it: who has scrolled away and clicks goes on seeing the same.
            let s = self.editing.as_ref().map(|e| e.ed.start());
            self.sel = s.and_then(|s| self.pos_of(s)).map(|p| (p, p));
        }
        if self.sel.is_none() {
            self.start_here();
        }
    }
    /// With the cursor nowhere yet, it goes to the first line that is seen whole: menus and keys
    /// need a place in the document, as if it had been clicked.
    pub(super) fn start_here(&mut self) {
        let here = self.page_at(self.y);
        let Some(e) = self.editing.as_ref().map(|e| &e.ed) else { return };
        let own = |i: usize| {
            self.pages.get(i).into_iter().flat_map(move |g| g.texts.iter().enumerate().filter(|(_, t)| t.source.p != 0 && !e.in_story(t.source.p)).map(move |(j, t)| (i, j, t.y)))
        };
        // The end of this page may have nothing more, and the next one be in sight.
        let seen = own(here).chain(own(here + 1)).find(|(i, _, y)| self.origin(*i).1 + y * self.k() >= self.area[1]);
        let Some((page_idx, txt, _)) = seen.or_else(|| own(here).next()) else { return };
        let p = Pos { page_idx, txt, byte: 0 };
        if let Some(e) = &mut self.editing {
            e.near = page_idx;
        }
        self.sel = Some((p, p));
    }
    /// Whose the changes and comments are from now on.
    pub fn sign_as(&mut self, name: &str) {
        if let Some(e) = &mut self.editing {
            sign(&mut e.ed, name);
        }
    }
    pub fn is_editing(&self) -> bool {
        self.editing.is_some()
    }
    /// The document being edited, whose paragraphs carry ids.
    pub fn document(&self) -> Option<&document::Document> {
        self.editing.as_ref().map(|e| &e.ed.doc)
    }
    pub fn is_modified(&self) -> bool {
        self.editing.as_ref().is_some_and(|e| e.ed.is_modified())
    }
    pub fn mark_saved(&mut self) {
        if let Some(e) = &mut self.editing {
            e.ed.mark_saved()
        }
    }
    /// See `document::edit::Editor::mark_saved_at`.
    pub fn mark_saved_at(&mut self, version: u64) {
        if let Some(e) = &mut self.editing {
            e.ed.mark_saved_at(version)
        }
    }
    pub fn close_group(&mut self) {
        if let Some(e) = &mut self.editing {
            e.ed.close_group()
        }
    }
    /// State of the document, to know whether it has changed since the last copy.
    pub fn version(&self) -> Option<u64> {
        self.editing.as_ref().map(|e| e.ed.version())
    }
    pub fn unsaved(&mut self) {
        if let Some(e) = &mut self.editing {
            e.ed.unsaved()
        }
    }
    /// Whether the document had to be mended to be valid, and so has to be written.
    pub fn mend(&mut self) -> bool {
        self.editing.as_mut().is_some_and(|e| e.ed.mend())
    }
    /// The boxes that grow with their text, written as they are seen now (`Editor::settle_boxes`).
    fn settle_boxes(&mut self) {
        let Some(e) = self.editing.as_ref().map(|e| &e.ed) else { return };
        let mut v = vec![];
        for o in self.pages.iter().flat_map(|p| &p.objects) {
            let Some(c) = e.paragraph(o.source.p).and_then(|p| object_in(p, o.source.begin)).filter(|c| matches!(c.drawing, document::Drawing::Grows(_))) else { continue };
            if let Some(id) = e.object_at(TextPos { p: o.source.p, i: o.source.begin }) {
                v.push((id, o.bbox[3] > c.height + 0.2));
            }
        }
        if let Some(e) = self.editing.as_mut().filter(|_| !v.is_empty()) {
            e.ed.settle_boxes(&v);
        }
    }
    /// How many pages each section has. Nothing if they are not seen as they are printed.
    pub fn section_pages(&self) -> Vec<u32> {
        self.editing.as_ref().map(|e| &e.ed.doc).filter(|d| d.screen.is_none() && d.straight == 0).map_or(vec![], |d| layout::section_pages(d, &self.pages))
    }
    /// What only the pages say, for what is saved.
    fn before_saving(&mut self) {
        self.settle_boxes();
        let v = self.section_pages();
        if let Some(e) = &mut self.editing {
            e.ed.lend_section_pages(v);
        }
    }
    pub fn bytes(&mut self) -> Result<Vec<u8>, String> {
        self.before_saving();
        self.editing.as_mut().ok_or("sin cambios")?.ed.bytes()
    }
    /// See `Editor::held`.
    pub fn held(&mut self) -> Option<document::edit::Held> {
        self.before_saving();
        self.editing.as_mut()?.ed.held()
    }
    /// See `Editor::held_bytes`.
    pub fn held_bytes(&mut self) -> Result<Vec<u8>, String> {
        self.before_saving();
        self.editing.as_mut().ok_or("sin cambios")?.ed.held_bytes()
    }
    /// See `Editor::copy_bytes`.
    pub fn copy_bytes(&mut self, others: bool) -> Result<Vec<u8>, String> {
        self.before_saving();
        self.editing.as_mut().ok_or("sin cambios")?.ed.copy_bytes(others)
    }
    /// The first paragraph styles to choose, without making a list of all.
    pub fn first_styles(&self, n: usize) -> Vec<String> {
        self.listed().take(n).map(shown).collect()
    }
    /// The paragraph styles to choose, as they are shown.
    pub fn styles(&self) -> Vec<String> {
        self.listed().map(shown).collect()
    }
    /// The letters of the first `n` of those styles.
    pub fn style_letters(&mut self, n: usize) -> Vec<Option<document::PropC>> {
        let ids: Vec<String> = self.listed().take(n).map(|s| s.id.clone()).collect();
        self.editing.as_mut().map_or(vec![], |e| e.ed.style_letters(&ids))
    }
    pub fn style(&self, i: usize) -> Option<String> {
        Some(self.listed().nth(i)?.id.clone())
    }
    fn listed(&self) -> impl Iterator<Item = &StyleName> {
        self.editing.iter().flat_map(|e| &e.styles).filter(|s| s.listed)
    }
    /// The place in the list of a heading (0, the normal text).
    pub fn heading_style(&self, level: usize) -> Option<usize> {
        let name = if level == 0 { "Normal".to_string() } else { format!("Título {level}") };
        self.listed().position(|s| s.name == name)
    }
    pub fn to_start(&mut self) {
        if let Some(s) = self.editing.as_ref().map(|e| e.ed.start()) {
            self.set_sel((s, s));
        }
    }

    // ---------- Between what is shown and the document ----------

    /// Document position of a point on the page. There is none in what is not edited.
    pub(super) fn position(&self, p: Pos) -> Option<TextPos> {
        let v = &self.pages.get(p.page_idx)?.texts;
        let t = v.get(p.txt)?;
        if t.source.p != 0 {
            return Some(TextPos { p: t.source.p, i: t.position(p.byte) });
        }
        let x = &v[self.past_marker(p)?.txt];
        Some(TextPos { p: x.source.p, i: x.source.begin })
    }
    /// The start of the text of the line, from a list's marker: it counts as that.
    pub(super) fn past_marker(&self, p: Pos) -> Option<Pos> {
        let v = &self.pages.get(p.page_idx)?.texts;
        let t = v.get(p.txt)?;
        let n = v[p.txt..].iter().take_while(|x| (t.corner_of(x).1 - t.y).abs() < 1.).position(|x| x.source.p != 0)?;
        Some(Pos { txt: p.txt + n, byte: 0, ..p })
    }
    /// The nearest editable text forwards or backwards.
    pub(super) fn pos_near(&self, p: Pos, back: bool) -> Option<TextPos> {
        if let Some(s) = self.position(p) {
            return Some(s);
        }
        let mut v = self.pages.iter().enumerate().flat_map(|(i, g)| g.texts.iter().enumerate().map(move |(q, t)| ((i, q), t))).filter(|x| x.1.source.p != 0);
        if back {
            v.take_while(|x| x.0 <= (p.page_idx, p.txt)).last().map(|x| TextPos { p: x.1.source.p, i: x.1.until() })
        } else {
            v.find(|x| x.0 >= (p.page_idx, p.txt)).map(|x| TextPos { p: x.1.source.p, i: x.1.source.begin })
        }
    }
    /// Pages where a paragraph of the body or of a note may have text. Its lines go through pages
    /// in a row: with one of them known the rest are next to it, and a long document does not have
    /// to be gone through with every key.
    fn pages_of(&self, p: u32) -> std::ops::Range<usize> {
        /// Pages without text that a paragraph may have between two that do.
        const GAP: usize = 8;
        let n = self.pages.len();
        // Linked text boxes may be on any page.
        if self.in_linked_box(p) {
            return 0..n;
        }
        let near = self.editing.as_ref().map_or(0, |e| e.near).min(n.saturating_sub(1));
        let has = |i: &usize| self.pages[*i].texts.iter().any(|t| t.source.p == p);
        let Some(one) = (0..n).flat_map(|d| [near.checked_sub(d), Some(near + d).filter(|i| d > 0 && *i < n)]).flatten().find(has) else { return 0..0 };
        let (mut a, mut b) = (one, one);
        while let Some(i) = (a.saturating_sub(GAP)..a).find(has) {
            a = i;
        }
        while let Some(i) = (b + 1..(b + 1 + GAP).min(n)).rev().find(has) {
            b = i;
        }
        a..b + 1
    }
    /// The same, also for one of a header.
    pub(super) fn pages_with(&self, p: u32) -> std::ops::Range<usize> {
        if !self.editing.as_ref().is_some_and(|e| e.ed.in_story(p)) {
            return self.pages_of(p);
        }
        self.pages_of_story().find(|i| self.pages[*i].texts.iter().any(|t| t.source.p == p)).map_or(0..0, |i| i..i + 1)
    }
    /// A header is whole on many pages: that of the cursor or, if it is not there, the next one.
    fn pages_of_story(&self) -> impl Iterator<Item = usize> {
        let n = self.pages.len();
        let from = self.sel.map(|x| x.1.page_idx).or(self.editing.as_ref().map(|e| e.near)).map_or(0, |i| i.min(n.saturating_sub(1)));
        (from..n).chain(0..from)
    }
    pub(super) fn pos_of(&self, s: TextPos) -> Option<Pos> {
        if !self.editing.as_ref().is_some_and(|e| e.ed.in_story(s.p)) {
            return self.pos_in(s, self.pages_of(s.p));
        }
        self.pages_of_story().find_map(|i| self.pos_in(s, std::iter::once(i)))
    }
    fn pos_in(&self, s: TextPos, pages: impl Iterator<Item = usize>) -> Option<Pos> {
        let mut best: Option<(u32, Pos)> = None;
        for page_idx in pages {
            let g = &self.pages[page_idx];
            for (txt, t) in g.texts.iter().enumerate().filter(|x| x.1.source.p == s.p) {
                let (a, b) = (t.source.begin, t.until());
                if a <= s.i && (s.i < b || a == b && a == s.i) {
                    // A place that is remembered may be in the middle of a letter written since then.
                    let byte = t.byte_of(s.i);
                    let byte = if t.source.fixed { byte } else { t.shape.text.floor_char_boundary(byte) };
                    return Some(Pos { page_idx, txt, byte });
                }
                // Otherwise, the end of the last thing before it.
                if b <= s.i && best.is_none_or(|m| m.0 <= b) {
                    best = Some((b, Pos { page_idx, txt, byte: t.byte_of(b) }));
                }
                if best.is_none() {
                    best = Some((0, Pos { page_idx, txt, byte: 0 }));
                }
            }
        }
        best.map(|m| m.1)
    }
    /// What is selected. From the text to inside a table, or the other way round, all the table.
    pub(crate) fn selection(&self) -> Result<Selection, String> {
        let s = self.ends()?;
        Ok(self.editing.as_ref().map_or(s, |e| e.ed.spread(s)))
    }
    /// Where the selection was begun and where the cursor is.
    pub(super) fn ends(&self) -> Result<Selection, String> {
        const M: &str = "Pon el cursor en el texto del documento";
        let (a, b) = self.sel.ok_or(M)?;
        if a == b {
            let s = self.position(a).ok_or(M)?;
            return Ok((s, s));
        }
        let (x, y) = (self.pos_near(a, a > b).ok_or(M)?, self.pos_near(b, b > a).ok_or(M)?);
        Ok((x, y))
    }
    pub(super) fn set_sel(&mut self, s: Selection) {
        let a = self.pos_of(s.0);
        self.sel = a.zip(if s.0 == s.1 { a } else { self.pos_of(s.1) });
        if let (Some(e), Some(s)) = (&mut self.editing, self.sel) {
            e.near = s.1.page_idx;
        }
        self.reveal_cursor();
    }
    /// Box of the cursor on the page.
    pub(crate) fn cursor(&self) -> Option<(usize, Rect)> {
        if let Some(c) = self.hollow_cursor() {
            return Some(c);
        }
        let (a, b) = self.sel?;
        let t = self.pages.get(b.page_idx)?.texts.get(b.txt)?;
        (a == b && self.editing.is_some() && self.position(b).is_some()).then(|| self.place_of(b, t))
    }
    /// Page and box of a position. After the page or column break a paragraph ends with, that is
    /// where what is typed next will be.
    fn place_of(&self, b: Pos, t: &PageText) -> (usize, Rect) {
        let here = (b.page_idx, t.part(x_of(t, b.byte), x_of(t, b.byte)));
        if !t.source.brk || b.byte == 0 {
            return here;
        }
        let body = |t: &&PageText| t.source.p != 0 && self.editing.as_ref().is_some_and(|e| e.ed.in_body(t.source.p));
        let at = |n: &PageText| [n.x, n.y, here.1[2], here.1[3]];
        // The next column of the same page.
        if let Some(n) = self.pages[b.page_idx].texts.iter().skip(b.txt + 1).find(body) {
            return (b.page_idx, at(n));
        }
        // Nothing there yet: where it begins.
        if let Some(x) = self.next_column(b.page_idx, t) {
            return (b.page_idx, [x, self.pages[b.page_idx].margin[0], here.1[2], here.1[3]]);
        }
        match self.pages.get(b.page_idx + 1) {
            Some(g) => (b.page_idx + 1, g.texts.iter().find(body).map_or([g.margin[3], g.margin[0], here.1[2], here.1[3]], at)),
            None => here,
        }
    }
    /// Where the column after a column break begins, if the page has one more.
    fn next_column(&self, page_idx: usize, t: &PageText) -> Option<f32> {
        let e = self.editing.as_ref()?;
        if e.ed.logical(t.source.p).as_bytes().get(t.source.begin as usize) != Some(&0xB) {
            return None;
        }
        let s = e.ed.doc.sections.get(e.ed.section_of(t.source.p))?;
        let (n, left) = (s.columns.max(1) as usize, self.pages.get(page_idx)?.margin[3]);
        let equal = ((s.width - s.margin[1] - s.margin[3] - s.column_gap * (n as f32 - 1.)) / n as f32, s.column_gap);
        let mut x = left;
        let mut starts = (0..n).map(|i| {
            let (w, gap) = s.column_widths.get(i).copied().unwrap_or(equal);
            let at = x;
            x += w + gap;
            at
        });
        starts.find(|x| *x > t.x + 1.).filter(|_| !s.rtl)
    }
    /// Scrolls just enough for the cursor to be visible.
    pub(super) fn reveal_cursor(&mut self) {
        let Some((_, b)) = self.sel.filter(|_| self.area[3] > 0.) else { return };
        let Some(t) = self.pages.get(b.page_idx).and_then(|g| g.texts.get(b.txt)) else { return };
        let k = self.k();
        let (page_idx, at) = self.place_of(b, t);
        let (y, h) = (self.top(page_idx) + (at[1] * k) as f64, (at[3] * k) as f64);
        let x = self.origin(page_idx).0 + at[0] * k;
        let height = self.area[3] as f64;
        if y < self.y + 8. {
            // From the first lines, all the top of the document: its header is there.
            self.scroll_to(true, if y + h > height - 8. { y - 30. } else { 0. });
        } else if y + h > self.y + height - 8. {
            self.scroll_to(true, y + h - height + 30.);
        }
        let [ax, _, aw, _] = self.area;
        if x < ax + 8. {
            self.shift((x - ax - 40.) as f64, 0.);
        } else if x > ax + aw - 8. {
            self.shift((x - ax - aw + 40.) as f64, 0.);
        }
        let y = self.y;
        if let Some(e) = &mut self.editing {
            if let Some(f) = e.ed.last_step().and_then(|k| e.seen_from.get_mut(&k)) {
                f.1 = y;
            }
        }
    }

    /// The page of the cursor has just begun: it is seen with the end of the one before, and not only its edge.
    pub(crate) fn reveal_page(&mut self) {
        let Some((_, b)) = self.sel.filter(|_| self.area[3] > 0.) else { return };
        let top = self.top(b.page_idx) - self.area[3] as f64 / 3.;
        if self.y < top {
            self.scroll_to(true, top);
        }
        self.reveal_cursor();
    }

    // ---------- Changes ----------

    /// Makes a change and lays out the pages again.
    pub fn edit(&mut self, f: &mut Fonts, op: impl FnOnce(&mut Editor, Selection) -> Result<Selection, String>) -> Result<(), String> {
        self.edit_boxed(f, Box::new(op))
    }
    /// One copy of the code for the many operations there are.
    pub fn edit_boxed(&mut self, f: &mut Fonts, op: Operation) -> Result<(), String> {
        let s = self.selection()?;
        let more = self.more_texts();
        let op = self.in_hollow(op);
        let e = self.editing.as_mut().ok_or("sin editor")?;
        (e.column, e.pending) = (None, vec![]);
        let mark = e.ed.step_mark();
        e.ed.lend_ranges(s, &more);
        let r = op(&mut e.ed, s);
        e.ed.drop_ranges(r.as_ref().ok().copied());
        e.note_seen(mark, self.y);
        let r = r?;
        e.note_place(mark, r.1);
        if std::mem::take(&mut e.ed.new_styles) {
            e.styles = e.ed.style_names();
        }
        self.redo(f, r);
        if r == s {
            self.keep_ranges(more);
        }
        Ok(())
    }
    /// Shows the pictures of other files that have been read: the document is the same.
    pub fn show_linked(&mut self, f: &mut Fonts, l: ooxml::outside::Linked) -> Result<(), String> {
        let s = self.selection();
        let e = self.editing.as_mut().ok_or("sin editor")?;
        e.ed.show_linked(l)?;
        let s = s.unwrap_or_else(|_| (e.ed.start(), e.ed.start()));
        self.redo(f, s);
        Ok(())
    }
    pub(super) fn redo(&mut self, f: &mut Fonts, s: Selection) {
        let Some(e) = &mut self.editing else { return };
        if let Some(s) = self.sel {
            e.near = s.1.page_idx;
        }
        // In a long document, what can be seen is laid out here and the rest in another thread.
        let more = self.may_wait().then(|| self.pages_seen() + 1);
        let Some(e) = &mut self.editing else { return };
        let mut p = std::mem::take(&mut self.pages);
        let mut c = e.ed.take_change();
        e.background.change(c.in_text());
        self.count.change(c.in_text(), &e.ed.doc);
        if c == Change::Story && !layout::heads_stay(&e.ed.doc, f, &mut e.checkpoints) {
            c = Change::All;
        }
        e.checkpoints.keep_cells();
        if let Change::Notes(i, b) = c {
            e.checkpoints.renumbered((i, b));
        }
        let mut change = |at, blocks| layout::relayout_upto(&e.ed.doc, f, at, blocks, more, &mut p, &mut e.checkpoints);
        let done = match c {
            Change::Paragraph(i, b) | Change::Block(i, b) | Change::Notes(i, b) => change((i, b), 0),
            Change::End { block, more, .. } => change((e.ed.doc.sections.len(), block), more),
            Change::Split(i, b) => change((i, b), 1),
            Change::Join(i, b) => change((i, b), -1),
            Change::Nothing | Change::Comments | Change::Story => {
                if c == Change::Comments {
                    layout::refresh_balloons(&e.ed.doc, &mut p);
                }
                // The pages that were on their way still are.
                if e.checkpoints.stale().is_some() { Relaid::Cut } else { Relaid::Whole }
            }
            Change::All => Relaid::No,
        };
        if done == Relaid::No && more.is_none() {
            (p, e.checkpoints) = layout::layout_editable(&e.ed.doc, f);
        }
        if done == Relaid::No {
            // All the pages are made again.
            e.background.heads = None;
        }
        self.set_pages(p);
        if c == Change::Story {
            self.heads_changed(f);
        }
        if done == Relaid::No && more.is_some() {
            // Around the cursor, wherever it is now on the screen.
            let near = self.editing.as_ref().map_or(0, |e| e.near);
            let (from, n) = (near.saturating_sub(self.pages_seen()), 2 * self.pages_seen() + 1);
            self.look(f, from, n);
            let mut right = vec![from..from + n];
            if let Some(from) = self.other_page() {
                self.look(f, from, n);
                right.push(from..from + n);
            }
            // What is on the screen, and the ends of what is chosen: they may be far (everything is chosen,
            // or something far away is undone).
            for end in [None, Some(s.0), Some(s.1)] {
                let at = end.map_or(Some(self.page_at(self.y)), |s| self.pos_of(s).map(|p| p.page_idx));
                if let Some(i) = at.filter(|i| !right.iter().any(|r| r.contains(i))) {
                    let from = i.saturating_sub(self.pages_seen());
                    self.look(f, from, n);
                    right.push(from..from + n);
                }
                // The document may be longer now, and end in pages that were not there.
                if end.is_some_and(|s| self.pos_of(s).and_then(|p| self.position(p)) != Some(s)) {
                    let from = self.pages.len().saturating_sub(n);
                    self.look_beyond(f, from, 3 * n);
                    right.push(from..self.pages.len());
                }
            }
            if [s.0, s.1].iter().any(|s| self.pos_of(*s).is_none_or(|p| !right.iter().any(|r| r.contains(&p.page_idx)))) {
                let Some(e) = &mut self.editing else { return };
                let (p, h) = layout::layout_editable(&e.ed.doc, f);
                e.checkpoints = h;
                self.set_pages(p);
            }
        }
        self.after_change(c);
        self.set_sel(s);
        // In a note that has just come, on a page far from the one where its number is.
        if self.sel.is_none() && self.look_beside(f, s.1) {
            self.set_sel(s);
        }
        // Not on the pages laid out until now.
        if self.sel.is_none() && self.finish_layout() {
            self.set_sel(s);
        }
    }
    /// The turned shape with the cursor is seen straight while it is written in, and goes back to its
    /// turn when the cursor leaves, or if it is the one that is `chosen`, to move or turn it.
    pub fn straighten(&mut self, f: &mut Fonts, chosen: Option<u32>) {
        let p = self.sel.and_then(|s| self.pages.get(s.1.page_idx)?.texts.get(s.1.txt)).map_or(0, |t| t.source.p);
        let Some(e) = &mut self.editing else { return };
        let look = (p, chosen.unwrap_or(0), e.ed.version());
        if e.looked == look {
            return;
        }
        e.looked = look;
        let old = e.ed.doc.straight;
        let has = p != 0 && e.ed.is_turned(p) && !chosen.is_some_and(|o| e.ed.is_in(p, o));
        if old == 0 && !has || has && old != 0 && e.ed.box_of(old) == e.ed.box_of(p) {
            return;
        }
        // One at a time: only what has them is laid out again.
        if old != 0 {
            self.see_straight(f, 0);
        }
        if has {
            self.see_straight(f, p);
        }
    }
    /// As it is printed and exported, without a shape seen straight. The next time it is painted
    /// it is so again.
    pub fn as_printed(&mut self, f: &mut Fonts) {
        self.on_paper(f);
        if self.editing.as_ref().is_some_and(|e| e.ed.doc.straight != 0) {
            self.see_straight(f, 0);
            if let Some(e) = &mut self.editing {
                e.looked = Default::default();
            }
        }
    }
    fn see_straight(&mut self, f: &mut Fonts, p: u32) {
        let s = self.ends();
        let more = self.more_texts();
        let texts = |v: &[layout::Page]| v.iter().map(|g| g.texts.len()).collect::<Vec<_>>();
        let (before, matches) = (texts(&self.pages), std::mem::take(&mut self.matches));
        let Some(e) = &mut self.editing else { return };
        e.ed.straighten(p);
        e.slipped = true;
        match s {
            Ok(s) => self.redo(f, s),
            Err(_) => {
                let at = e.ed.start();
                self.redo(f, (at, at));
                self.sel = None;
            }
        }
        // The same texts, in the same order.
        if texts(&self.pages) == before {
            self.matches = matches;
        }
        self.keep_ranges(more);
    }
    /// A second click is on what the first one was, though the shape has turned under the mouse.
    pub(super) fn slipped(&mut self, times: u32) -> Option<Pos> {
        let e = self.editing.as_mut()?;
        if times < 2 {
            e.slipped = false;
        }
        self.sel.filter(|_| e.slipped).map(|s| s.1)
    }
    pub fn write(&mut self, f: &mut Fonts, s: &str) -> Result<(), String> {
        let v = self.editing.as_mut().map(|e| std::mem::take(&mut e.pending)).unwrap_or_default();
        self.edit(f, |e, sel| e.write(sel, s, &v))
    }
    /// The same, and the space after some words that was chosen with them stays.
    pub fn write_on_words(&mut self, f: &mut Fonts, s: &str) -> Result<(), String> {
        let v = self.editing.as_mut().map(|e| std::mem::take(&mut e.pending)).unwrap_or_default();
        self.edit(f, |e, sel| e.write_on_words(sel, s, &v))
    }
    /// The same over what comes next.
    pub fn write_over(&mut self, f: &mut Fonts, s: &str) -> Result<(), String> {
        let v = self.editing.as_mut().map(|e| std::mem::take(&mut e.pending)).unwrap_or_default();
        self.edit(f, |e, sel| e.write_over(sel, s, &v))
    }
    /// To where the last change was, or from there to the one before. `false` if there is none.
    pub fn to_last_change(&mut self) -> bool {
        let Some(at) = self.cursor_pos() else { return false };
        let Some(e) = &mut self.editing else { return false };
        let ed = &e.ed;
        e.places.retain(|p| ed.paragraph(p.p).is_some());
        let v: Vec<TextPos> = e.places.iter().map(|p| TextPos { i: p.i.min(ed.len(p.p)), ..*p }).collect();
        let Some(last) = v.len().checked_sub(1) else { return false };
        let to = v[v.iter().position(|p| *p == at).map_or(last, |i| i.checked_sub(1).unwrap_or(last))];
        let story = ed.in_story(to.p);
        if story && !self.editing_story() {
            self.enter_story();
        } else if !story && self.editing_story() {
            self.leave_story();
        }
        self.go_to_pos((to, to));
        true
    }
    /// What was asked for the letters that are typed next.
    pub fn next_letters(&self) -> Vec<CharFormat> {
        self.editing.as_ref().map(|e| e.pending.clone()).unwrap_or_default()
    }
    /// Formats the selection, or whatever is typed next.
    pub fn format_value(&mut self, f: &mut Fonts, v: CharFormat) -> Result<(), String> {
        self.format_values(f, &[v])
    }
    pub fn format_values(&mut self, f: &mut Fonts, v: &[CharFormat]) -> Result<(), String> {
        let s = self.selection()?;
        if s.0 != s.1 {
            return self.edit(f, |e, s| e.format_value(s, v));
        }
        let (hollow, size) = (self.hollow().is_some(), self.appearance().size);
        let Some(e) = &mut self.editing else { return Ok(()) };
        // In the middle of a word it is for the whole of it.
        if let Some(w) = e.ed.word_around(s.1).filter(|_| !hollow) {
            // Without taking the view there, as it does not go with the letters to come.
            let y = self.y;
            let r = self.edit(f, |e, s| e.format_value(w, v).map(|_| s));
            self.scroll_to(true, y);
            return r;
        }
        if e.ed.len(s.0.p) == 0 && !hollow {
            return self.edit(f, |e, s| e.format_value(s, v));
        }
        // Those to come start from what is seen now.
        let v: Vec<CharFormat> = v.iter().map(|f| if let CharFormat::Grow(d) = f { CharFormat::Size(ooxml::letter_sizes::step(size, *d)) } else { f.clone() }).collect();
        for v in &v {
            e.pending.retain(|x| std::mem::discriminant(x) != std::mem::discriminant(v));
            e.pending.push(v.clone());
        }
        Ok(())
    }
    pub fn undo(&mut self, f: &mut Fonts, redo: bool) -> bool {
        // Before the text is shorter and the view comes up with it.
        let y = self.y;
        let Some(e) = &mut self.editing else { return false };
        let from = e.ed.last_step().filter(|_| !redo).and_then(|k| e.seen_from.get(&k).copied());
        let Some(s) = e.ed.undo(redo) else { return false };
        // A format for the letters to come was for where the cursor was.
        (e.column, e.pending) = (None, vec![]);
        self.redo(f, s);
        // To what was seen then, unless who scrolled since sees the cursor where it is.
        self.reveal_cursor();
        if let Some((from, _)) = from.filter(|f| self.y != y || f.1 == y) {
            self.scroll_to(true, from);
            self.reveal_cursor();
        }
        // It may have brought or taken away some.
        self.refresh_styles();
        true
    }
    pub fn refresh_styles(&mut self) {
        if let Some(e) = &mut self.editing {
            e.styles = e.ed.style_names();
        }
    }
    pub fn crop(&self, cut: bool) -> Option<Clip> {
        let (e, s) = (self.editing.as_ref()?, self.selection().ok()?);
        if self.has_ranges() {
            return e.ed.copy_ranges(&[self.more_texts(), vec![s]].concat());
        }
        if cut { e.ed.copy_to_cut(s) } else { e.ed.copy(s) }
    }
    /// Replaces the current match or all of them. Returns how many.
    pub fn replace(&mut self, f: &mut Fonts, de: &str, a: &str, look: &search::Format, all: bool) -> Result<usize, String> {
        let art = if all { None } else { self.match_in_art() };
        if let Some((id, k, n)) = art {
            let e = self.editing.as_mut().ok_or("sin editor")?;
            e.ed.search = self.search;
            e.ed.new_format = look.clone();
            let s = e.ed.start();
            let s = e.ed.replace_one_in_art((s, s), id, de, a, (k, n))?;
            self.redo(f, s);
            return Ok(1);
        }
        let only = if all {
            None
        } else {
            let Some((i, v)) = self.matches.get(self.which) else { return Ok(0) };
            let q = v.first().ok_or("sin resultados")?;
            Some(self.position(Pos { page_idx: *i, txt: q.0, byte: q.1 }).ok_or("los encabezados, pies y notas no se editan aquí")?)
        };
        let cursor = self.selection().map(|s| s.1).ok();
        let e = self.editing.as_mut().ok_or("sin editor")?;
        let s = only.or(cursor).unwrap_or(e.ed.start());
        e.ed.search = self.search;
        e.ed.format = self.format.clone();
        e.ed.new_format = look.clone();
        let r = e.ed.replace(de, a, only, (s, s));
        let (n, s) = r?;
        let (x, y) = (self.x, self.y);
        self.redo(f, s);
        self.scroll_to(false, x);
        self.scroll_to(true, y);
        Ok(n)
    }
    /// The SmartArt that the current match is in, which match of those in it is, and how many there are. What it says is
    /// drawn from its own parts, and is not in the text of the document.
    pub fn match_in_art(&self) -> Option<(u32, usize, usize)> {
        let (page, v) = self.matches.get(self.which)?;
        let g = self.pages.get(*page)?;
        let center = |m: &(usize, Vec<(usize, usize, usize)>)| {
            let t = g.texts.get(m.1.first()?.0).filter(|t| m.0 == *page && t.source.p == 0)?;
            Some((t.x + t.w / 2., t.y + t.h / 2.))
        };
        let at = center(&(*page, v.clone()))?;
        let e = &self.editing.as_ref()?.ed;
        let (o, id) = g.objects.iter().filter(|o| o.holds(at.0, at.1)).find_map(|o| Some((o, self.seen(*page, o)?.id)).filter(|x| e.is_art(x.1)))?;
        let inside = |m: &(usize, Vec<(usize, usize, usize)>)| center(m).is_some_and(|c| o.holds(c.0, c.1));
        let before = self.matches[..self.which].iter().filter(|m| inside(m)).count();
        Some((id, before, self.matches.iter().filter(|m| inside(m)).count()))
    }
    /// Results that start at the cursor or after it, to keep replacing.
    pub fn next_after_cursor(&mut self) {
        let Some((_, p)) = self.sel else { return };
        self.which = self.matches.iter().position(|h| h.1.first().is_some_and(|q| (h.0, q.0, q.1) >= (p.page_idx, p.txt, p.byte))).unwrap_or(0);
        self.next(0);
    }
    pub fn in_table(&self) -> bool {
        let Ok(s) = self.selection() else { return false };
        self.editing.as_ref().is_some_and(|e| e.ed.in_table(s.1.p))
    }
    pub fn in_list(&self) -> bool {
        // The headings of LibreOffice are in one whose marker is nothing.
        self.prop(|p, _| p.prop.num.is_some() && p.mark.as_ref().is_some_and(|m| !m.text.trim().is_empty())).unwrap_or(false)
    }
    /// Several items are selected, and nothing else.
    pub fn over_items(&self) -> bool {
        let Some((e, s)) = self.editing.as_ref().zip(self.selection().ok()) else { return false };
        s.0.p != s.1.p && e.ed.every_paragraph(s, |p| list_of(p) != 0)
    }
    /// At the start of a paragraph, with nothing selected.
    pub fn at_line_start(&self) -> bool {
        self.selection().is_ok_and(|s| s.0 == s.1 && s.0.i == 0)
    }

    // ---------- Formatting of the selection ----------

    /// Section the cursor is in.
    pub(crate) fn section(&self) -> Option<&document::Section> {
        let e = self.editing.as_ref()?;
        let p = self.selection().ok()?.1.p;
        e.ed.doc.sections.get(e.ed.section_of(p))
    }
    fn prop<T>(&self, f: impl FnOnce(&document::Paragraph, &PropC) -> T) -> Option<T> {
        let e = self.editing.as_ref()?;
        let (a, b) = e.ed.normalized(self.selection().ok()?);
        let p = e.ed.paragraph(a.p)?;
        if self.hollow().is_some() {
            let p = self.hollow_look(p);
            return Some(f(&p, &p.end));
        }
        // With something selected, its start decides; otherwise, the character to the left.
        let i = if a != b { a.i + 1 } else { a.i.max(1) };
        let mut q = 0;
        let mut c = None;
        for t in &p.chunks {
            q += t.content.len() as u32;
            if matches!(t.content, RunContent::Text(_)) {
                c = Some(&t.prop);
            }
            if q >= i {
                break;
            }
        }
        Some(f(p, c.unwrap_or(&p.end)))
    }
    /// How the letters of the selection are, or those about to be typed.
    pub(crate) fn letters(&self) -> Option<PropC> {
        let mut c = self.prop(|_, c| c.clone())?;
        for f in self.editing.iter().flat_map(|e| &e.pending) {
            match f {
                CharFormat::Bold(b) => c.bold = *b,
                CharFormat::Italic(b) => c.italic = *b,
                CharFormat::Underline(b) => c.underline = b.then_some(document::Underline::Simple),
                CharFormat::UnderlineKind(u, k) => (c.underline, c.underline_color) = (*u, *k),
                CharFormat::Overline(l) => c.overline = *l,
                CharFormat::Strike(b) => (c.strike, c.double_strike) = (*b, false),
                CharFormat::DoubleStrike(b) => (c.strike, c.double_strike) = (false, *b),
                CharFormat::Caps(b) => (c.caps, c.small_caps) = (*b, false),
                CharFormat::SmallCaps(b) => (c.caps, c.small_caps) = (false, *b),
                CharFormat::Hidden(b) => c.hidden = *b,
                CharFormat::Position(p) => c.position = *p,
                CharFormat::Raise(p) => c.raise = *p,
                CharFormat::Spacing(p) => c.char_spacing = *p,
                CharFormat::Stretch(p) => c.fx.stretch = *p,
                CharFormat::Outline(b) => c.fx.outline = *b,
                CharFormat::Shadow(b) => c.fx.shadow = *b,
                CharFormat::Relief(n) => c.fx.relief = *n,
                CharFormat::Border(l) => c.fx.border = *l,
                CharFormat::Emphasis(k) => c.fx.emphasis = *k,
                CharFormat::Size(t) => c.size = *t,
                CharFormat::Grow(d) => c.size = ooxml::letter_sizes::step(c.size, *d),
                CharFormat::Font(s) => c.name_font(s),
                CharFormat::Features(g, f) => c.ask(*g, f),
                CharFormat::Opacity(v, _) => c.fx.opacity = *v,
                CharFormat::Turn(d, fit) => (c.fx.turn, c.fx.fit) = (*d, *fit),
                CharFormat::Color(k) => c.color = k.map(plain),
                CharFormat::Background(k) => c.background = k.map(plain),
                CharFormat::Language(l) => c.lang = if l.is_empty() { document::lang::UNSPECIFIED } else { document::lang::number(l) },
                CharFormat::Clear => {}
            }
        }
        Some(c)
    }
    pub(crate) fn appearance(&self) -> Appearance {
        if let Some(a) = self.waiting_look().or_else(|| self.preview_look()) {
            return a;
        }
        let c = self.letters().unwrap_or_default();
        let mut a = self
            .prop(|p, _| look_of(p, &c))
            .unwrap_or_default();
        a.paragraph.get_or_insert_default();
        // With only a part of the selection like that, it is not: the button puts it on all of it.
        if let Some((e, s)) = self.editing.as_ref().zip(self.selection().ok()).filter(|x| x.1.0 != x.1.1) {
            let every = e.every(s, [a.bold, a.italic, a.underline, a.strike], a.list);
            [a.bold, a.italic, a.underline, a.strike] = every.looks;
            a.list = if every.list { a.list } else { 0 };
        }
        if let Some(e) = &self.editing {
            a.can = e.ed.can();
            let k = a.paragraph.take().unwrap_or_default();
            // A style just created by a caption or a paste is still in the list under its key.
            let name = e.styles.iter().find(|x| x.id == k || document::edit::made_from(&x.id, &k)).map(shown);
            a.paragraph = Some(name.unwrap_or(if k.is_empty() { crate::lang::style_name("Normal", false) } else { k }));
        }
        a
    }

    // ---------- Movements ----------

    /// Editable texts on the same line as a position.
    pub(super) fn line(&self, p: Pos) -> Vec<usize> {
        let v = &self.pages[p.page_idx].texts;
        let t = &v[p.txt];
        let m = t.y + t.h / 2.;
        (0..v.len()).filter(|i| v[*i].source.p == t.source.p && t.source.p != 0 && (t.corner_of(&v[*i]).1 + v[*i].h / 2. - m).abs() < t.h.min(v[*i].h) / 2.).collect()
    }
    /// Position closest to a column, on the line above or below.
    fn vertical(&self, p: Pos, x: f32, d: i32) -> Option<Pos> {
        let t = self.pages.get(p.page_idx)?.texts.get(p.txt)?;
        let m = t.y + t.h / 2.;
        // From the body it never falls into a note, a header or a footer, nor out of them.
        let ed = self.editing.as_ref().map(|e| &e.ed);
        let here = same_story_as(ed, t.source.p);
        let best = |page_idx: usize, from: Option<f32>, same: Option<u32>| {
            let v = &self.pages[page_idx].texts;
            let c = || v.iter().enumerate().filter(|(_, o)| here(o.source.p) && same.is_none_or(|q| q == o.source.p)).map(|(i, o)| (i, o, (o.y + o.h / 2.) * d as f32)).filter(|o| from.is_none_or(|m| o.2 > m * d as f32 + t.h.min(o.1.h) / 2.));
            let near = c().map(|o| o.2).min_by(f32::total_cmp)?;
            let far = |o: &PageText| if x < o.x { o.x - x } else { (x - o.x - o.w).max(0.) };
            c().filter(|o| o.2 < near + 2.).min_by(|a, b| far(a.1).total_cmp(&far(b.1))).map(|o| o.0)
        };
        let (page_idx, txt) = best(p.page_idx, Some(m), Some(t.source.p))
            .or_else(|| best(p.page_idx, Some(m), None))
            .map(|i| (p.page_idx, i))
            .or_else(|| {
                // The same header is on every page.
                if ed.is_some_and(|e| e.in_story(t.source.p)) {
                    return None;
                }
                let mut g = p.page_idx as i32 + d;
                while let Some(q) = usize::try_from(g).ok().filter(|q| *q < self.pages.len()) {
                    if let Some(i) = best(q, None, None) {
                        return Some((q, i));
                    }
                    g += d;
                }
                None
            })?;
        Some(Pos { page_idx, txt, byte: self.byte_at(&self.pages[page_idx].texts[txt], x, m) })
    }
    /// The line that comes next in the text when it is in the other column: its top, or its bottom
    /// going up. With the place across that there corresponds to `x`.
    fn other_column(&self, p: Pos, x: f32, d: i32) -> Option<(Pos, f32)> {
        let g = &self.pages[p.page_idx];
        let line = self.line(p);
        let t = &g.texts[p.txt];
        if self.beside_table(p.page_idx, t) {
            return None;
        }
        let here = same_story_as(self.editing.as_ref().map(|e| &e.ed), t.source.p);
        let is = |i: &usize| here(g.texts[*i].source.p) && !line.contains(i);
        let next = if d > 0 { (*line.last()? + 1..g.texts.len()).find(is)? } else { (0..*line.first()?).rev().find(is)? };
        let n = &g.texts[next];
        // The usual one is the line below, or the one above. At the same height it is in the other column.
        let on = ((n.y + n.h / 2.) - (t.y + t.h / 2.)) * d as f32;
        if on > 1. || self.beside_table(p.page_idx, n) {
            return None;
        }
        let to = self.line(Pos { txt: next, ..p });
        let left = |v: &[usize]| v.iter().map(|i| g.texts[*i].x).fold(f32::MAX, f32::min);
        let x = x - left(&line) + left(&to);
        let far = |t: &PageText| if x < t.x { t.x - x } else { (x - t.x - t.w).max(0.) };
        let txt = to.iter().copied().min_by(|a, b| far(&g.texts[*a]).total_cmp(&far(&g.texts[*b])))?;
        let t = &g.texts[txt];
        Some((Pos { page_idx: p.page_idx, txt, byte: self.byte_at(t, x, t.y + t.h / 2.) }, x))
    }
    /// Moves the cursor. Returns whether the key was a movement key.
    /// Where Ctrl+Home and Ctrl+End go: from the edge of a note or a box, to that of the text it is in.
    pub(super) fn edge(&self, first: bool, extend: bool) -> Option<TextPos> {
        let (sel, e) = (self.ends().ok()?, self.editing.as_ref()?);
        let edge = |p: u32| e.ed.whole_text(p).map(|t| if first { t.0 } else { t.1 });
        edge(sel.1.p).and_then(|s| if s == sel.1 && sel.0 == s && !extend { edge(e.ed.start().p) } else { Some(s) })
    }
    pub fn move_cursor(&mut self, k: Key, extend: bool, ctrl: bool) -> bool {
        if self.hollow().is_some() {
            // There is nowhere to go in a text without letters.
            return true;
        }
        let Ok(sel) = self.ends() else { return false };
        let Some((a, b)) = self.sel else { return false };
        let Some(e) = &self.editing else { return false };
        let col = e.column;
        let falls = |s: TextPos, d: i32| -> TextPos {
            let s = e.ed.past_floats(s, d);
            let t = e.ed.logical(s.p);
            if d < 0 && s.i == 0 {
                return e.ed.story_neighbor(s.p, -1).map_or(s, |p| TextPos { p, i: e.ed.len(p) });
            }
            if d > 0 && s.i as usize >= t.len() {
                return e.ed.story_neighbor(s.p, 1).map_or(s, |p| TextPos { p, i: 0 });
            }
            TextPos { p: s.p, i: document::edit::skip(&t, s.i as usize, d, ctrl) as u32 }
        };
        // Over the code of a field, and past the paragraphs that one stands for.
        let falls = |s: TextPos, d: i32| -> TextPos {
            let mut s = falls(s, d);
            if e.ed.doc.screen.is_none() {
                return s;
            }
            while e.ed.doc.is_hidden(s.p) {
                let Some(p) = e.ed.story_neighbor(s.p, d) else { break };
                s = TextPos { p, i: if d < 0 { e.ed.len(p) } else { 0 } };
            }
            TextPos { i: e.ed.doc.past_code(s.p, s.i, d > 0), ..s }
        };
        let mut new_col = None;
        let pos = match k {
            Key::Left | Key::Right => {
                // The arrows go the way they point: back in the text where it runs right to left.
                let rtl = self.pages.get(b.page_idx).and_then(|g| g.texts.get(b.txt)).is_some_and(|t| t.shape.rtl);
                let d = if (k == Key::Left) != rtl { -1 } else { 1 };
                // With something selected, it goes to its edge.
                let s = if sel.0 != sel.1 && !extend {
                    let o = e.ed.normalized(e.ed.spread(sel));
                    if d < 0 { o.0 } else { o.1 }
                } else {
                    falls(sel.1, d)
                };
                self.pos_of(s)
            }
            Key::Up | Key::Down if ctrl => {
                let d = if k == Key::Up { -1 } else { 1 };
                let s = if d < 0 && sel.1.i > 0 { TextPos { i: 0, ..sel.1 } } else { e.ed.story_neighbor(sel.1.p, d).map_or(sel.1, |p| TextPos { p, i: 0 }) };
                self.pos_of(s)
            }
            Key::Up | Key::Down | Key::PageUp | Key::PageDown => {
                let t = &self.pages[b.page_idx].texts[b.txt];
                let x = col.unwrap_or(t.x + x_of(t, b.byte));
                new_col = Some(x);
                let d = if matches!(k, Key::Up | Key::PageUp) { -1 } else { 1 };
                if matches!(k, Key::PageUp | Key::PageDown) {
                    let (_, oy) = self.origin(b.page_idx);
                    let (ox, _) = self.origin(b.page_idx);
                    let y = oy + (t.y + t.h / 2.) * self.k() + d as f32 * self.area[3] * 0.9;
                    // The rest of the page may have no text: then it goes on line by line, to the next page.
                    let same = |p: Pos| self.pages[p.page_idx].texts.get(p.txt).is_some_and(|o| e.ed.same_story(o.source.p, t.source.p));
                    let height = |p: Pos| self.pages[p.page_idx].texts.get(p.txt).map_or(0., |t| t.y + t.h / 2.) * d as f32;
                    self.editable_pos(ox + x * self.k(), y).filter(|p| same(*p) && (p.page_idx != b.page_idx || height(*p) > height(b) + 1.)).or_else(|| {
                        let mut last = None;
                        while let Some(p) = self.vertical(last.unwrap_or(b), x, d) {
                            last = Some(p);
                            if p.page_idx != b.page_idx {
                                break;
                            }
                        }
                        last
                    })
                } else if let Some((p, x)) = self.linked_line(b, x, d).or_else(|| self.other_column(b, x, d)) {
                    new_col = Some(x);
                    Some(p)
                } else {
                    self.vertical(b, x, d)
                }
                .or(Some(b))
            }
            Key::Home | Key::End if ctrl => {
                self.edge(k == Key::Home, extend).and_then(|s| self.pos_of(s))
            }
            Key::Home => self.line(b).first().map(|i| Pos { txt: *i, byte: 0, ..b }),
            Key::End => {
                let v = &self.pages[b.page_idx].texts;
                let l = self.line(b);
                // Without the space or the break the line ends with.
                // A picture or an equation has no text, but it takes room.
                let inline = |i: usize| v[i].source.fixed && !v[i].source.brk && v[i].shape.text.is_empty() && v[i].w > 0.;
                let useful = l.iter().rev().find(|i| inline(**i) || !(v[**i].shape.text.chars().all(char::is_whitespace) && v[**i].following != After::Tab));
                let last = l.last().copied();
                let para_end = last.is_some_and(|i| v[i].following == After::Paragraph && (inline(i) || !(v[i].source.fixed && v[i].shape.text.is_empty())));
                (if para_end { last } else { useful.copied().or(last.filter(|i| !v[*i].source.fixed)).or(Some(b.txt)) }).map(|i| Pos { txt: i, byte: v[i].byte_of(v[i].until()), ..b })
            }
            _ => return false,
        };
        let Some(p) = pos else { return true };
        // Selecting past the first line or the last one takes what is left of it.
        if extend && !ctrl && p == b && matches!(k, Key::Up | Key::Down | Key::PageUp | Key::PageDown) {
            return self.move_cursor(if matches!(k, Key::Up | Key::PageUp) { Key::Home } else { Key::End }, true, false);
        }
        // A table that is gone into while selecting is taken whole, and the next key goes past it.
        let past = self.position(p).filter(|_| extend).and_then(|s| {
            let t = e.ed.table_away(s.p, sel.0.p)?;
            let forwards = e.ed.normalized((sel.1, s)) == (sel.1, s);
            // Coming back to where it was begun, it is left behind.
            let away = e.ed.normalized((sel.0, s)) == (sel.0, s);
            let d = if forwards { 1 } else { -1 };
            let edge = if forwards { t.1 } else { t.0 };
            if away == forwards {
                return self.pos_of(edge);
            }
            match new_col {
                Some(x) => self.vertical(self.pos_of(edge)?, x, d),
                None => e.ed.neighbor(edge.p, d).and_then(|p| self.pos_of(TextPos { p, i: if d < 0 { e.ed.len(p) } else { 0 } })),
            }
        });
        let p = past.unwrap_or(p);
        self.sel = Some((if extend { a } else { p }, p));
        if let Some(e) = &mut self.editing {
            (e.column, e.pending) = (new_col, vec![]);
            e.ed.cursor_left();
        }
        self.reveal_cursor();
        true
    }
    /// Forgets what depended on where the cursor was.
    pub(super) fn cursor_moved(&mut self) {
        if let Some(e) = &mut self.editing {
            (e.column, e.pending, e.hollow) = (None, vec![], None);
            e.ed.cursor_left();
        }
    }
}

#[cfg(test)]
mod pending_tests;
#[cfg(test)]
mod whole_text_tests;
#[cfg(test)]
mod tests {
    use super::*;

    /// Looking only on the pages around the cursor gives the same as going through all of them.
    #[test]
    fn the_cursor_is_found_from_any_page() {
        let mut t = String::from("# Title\n\n");
        for i in 0..60 {
            t += &format!("Paragraph {i} {}\n\n", "some words that fill lines ".repeat(if i % 20 == 7 { 700 } else { i % 9 }));
            if i % 15 == 3 {
                t += "| a | b |\n|---|---|\n";
                (0..70).for_each(|k| t += &format!("| cell {k} | text |\n"));
                t += "\n";
            }
        }
        let (b, _) = document::plain::to_docx(t.as_bytes(), document::plain::Format::Markdown).unwrap();
        let mut f = Fonts::default();
        let mut v = WordView::fresh(vec![]);
        v.area = [0., 0., 600., 400.];
        v.set_editor(Editor::new(b).unwrap(), &mut f);
        let n = v.pages.len();
        assert!(n > 15, "{n}");
        let mut all: Vec<u32> = v.pages.iter().flat_map(|g| g.texts.iter().map(|t| t.source.p)).filter(|p| *p != 0).collect();
        all.sort_unstable();
        all.dedup();
        assert!(all.len() > 60);
        for near in [0, n / 2, n - 1, n + 9] {
            v.editing.as_mut().unwrap().near = near;
            for p in &all {
                let len = v.editing.as_ref().unwrap().ed.len(*p);
                for i in (0..=len).step_by(1 + len as usize / 40).chain([len, len + 1]) {
                    let s = TextPos { p: *p, i };
                    assert!(v.pos_of(s) == v.pos_in(s, 0..n), "{s:?} from {near}");
                }
            }
            assert!(v.pos_of(TextPos { p: u32::MAX, i: 0 }).is_none());
        }
        // Typing at the end and back at the start.
        let end = v.editing.as_ref().unwrap().ed.final_();
        v.set_sel((end, end));
        v.write(&mut f, "x").unwrap();
        assert_eq!(v.sel.unwrap().1.page_idx, v.pages.len() - 1);
        v.to_start();
        v.write(&mut f, "y").unwrap();
        assert_eq!(v.sel.unwrap().1.page_idx, 0);
    }
}

/// The object at a place of a paragraph.
pub(super) fn object_in(p: &document::Paragraph, at: u32) -> Option<&document::Object> {
    let mut i = 0;
    for c in &p.chunks {
        match &c.content {
            RunContent::Object(o) if i == at => return Some(o),
            _ if i > at => return None,
            x => i += x.len() as u32,
        }
    }
    None
}
