//! The text of a shape that is being written over the cells. It is apart from the workbook until it
//! is left, as the cell being typed is: a key only lays out that text, however many shapes there are.
use super::shapes::{loose, PT};
use super::shape_links;
use super::spelling::SheetMisspellings;
use super::*;
use crate::ui::text_moves::{self, Around};
use crate::word_view::spelling::wavy;
use ooxml::text_edit::{self as text, BodyPos, ParaFormat, TextFormat};
use ooxml::tree::{Elem, Tree};
use presentation::loose::Laid;
use presentation::{GlyphInfo, ParaInfo};
use render::{Figure, Paint};
use spreadsheet::shape_text::set_paragraphs;
use spreadsheet::shape_write::renumber_links;
use spreadsheet::shapes::{Shape, Written};

/// What going back keeps at most, in bytes, and in steps.
const MOST_KEPT: usize = 16 << 20;
const MOST_STEPS: usize = 200;
/// Room at the edges of a shape, in the window, that takes the shape and not its text.
const EDGE: f32 = 5.;
const CHOSEN: u32 = 0x1A6FD4;

pub struct Writing {
    pub sheet: usize,
    pub object: usize,
    /// Which one of a group.
    pub member: usize,
    /// The keys are for something else, such as the box of the search: it has the only cursor.
    pub elsewhere: bool,
    /// How it is, without its text.
    shape: Shape,
    outline: Option<std::sync::Arc<ooxml::xml::Node>>,
    /// Where the links of the text lead, by the number they have in it.
    pub links: Vec<(String, std::sync::Arc<str>)>,
    /// It begins at the `txBody`.
    tree: Tree,
    /// What the file said.
    first: String,
    pub cur: BodyPos,
    pub anchor: BodyPos,
    /// Format for whatever is typed next.
    pub pending: Vec<TextFormat>,
    /// Where a link that was chosen and is being written over ends: what comes next goes on being in it.
    over_link: Option<BodyPos>,
    column: Option<f32>,
    before: Vec<(Elem, BodyPos)>,
    after: Vec<(Elem, BodyPos)>,
    /// The last step goes on with the next letter.
    typing: bool,
    /// For this size, in points; nothing if the text has changed.
    laid: Option<((f32, f32), Laid)>,
    /// The words that are not in the dictionary, with the version of the checker that said so; nothing if
    /// the text has changed.
    wrong: Option<(u64, Vec<(BodyPos, BodyPos)>)>,
}

fn said(e: &Elem) -> String {
    let mut o = String::new();
    e.write(&mut o);
    o
}
/// The words that are wrong and that somebody wrote: not in what a program works out.
pub fn own_words<'a>(m: &'a [(u32, u32)], said: &'a text::Said) -> impl Iterator<Item = (usize, usize)> + 'a {
    m.iter().map(|w| (w.0 as usize, w.1 as usize)).filter(|(a, b)| !said.worked_out.iter().any(|f| *a < f.1 && f.0 < *b))
}
/// A shape that has or can have text, and is not bent.
fn takes_text(c: &Content) -> Option<&Shape> {
    let Content::Shape(s) = c else { return None };
    (!s.line && !s.warp.as_ref().is_some_and(|w| render::fontwork::is_warp(&w.preset))).then_some(s)
}

impl Writing {
    pub fn new(at: (usize, usize, usize), shape: &Shape, tree: Tree) -> Writing {
        let first = said(&tree.root);
        let shape = Shape { text: String::new(), ..shape.clone() };
        let mut w = Writing { sheet: at.0, object: at.1, member: at.2, elsewhere: false, links: shape.written.as_ref().map_or(vec![], |w| w.links.clone()), outline: shape.outline_node(), shape, tree, first, cur: BodyPos::default(), anchor: BodyPos::default(), pending: vec![], over_link: None, column: None, before: vec![], after: vec![], typing: false, laid: None, wrong: None };
        w.cur = w.end();
        w.anchor = w.cur;
        w
    }
    pub fn body(&self) -> &Elem {
        &self.tree.root
    }
    /// All of it as the file will have it.
    pub fn said(&self) -> String {
        said(&self.tree.root)
    }
    pub fn changed(&self) -> bool {
        self.said() != self.first
    }
    pub fn range(&self) -> (BodyPos, BodyPos) {
        (self.cur.min(self.anchor), self.cur.max(self.anchor))
    }
    fn long(&self) -> Vec<usize> {
        text::lengths(&self.tree.root).collect()
    }
    fn end(&self) -> BodyPos {
        let v = self.long();
        BodyPos { p: v.len().saturating_sub(1), i: v.last().copied().unwrap_or(0) }
    }
    pub fn says(&self, p: usize) -> String {
        self.tree.root.elems().filter(|e| e.is("p")).nth(p).map(text::logical).unwrap_or_default()
    }
    /// All of it, without its look.
    pub fn plain(&self) -> String {
        self.tree.root.elems().filter(|e| e.is("p")).count().checked_sub(1).map_or(String::new(), |p| {
            presentation::equation::told(&self.tree.root, BodyPos::default(), BodyPos { p, i: usize::MAX })
        })
    }
    pub fn chosen_text(&self) -> String {
        let (a, b) = self.range();
        presentation::equation::told(&self.tree.root, a, b)
    }
    /// The same for the other programs, with its look.
    pub fn chosen_page(&self) -> Option<String> {
        let (a, b) = self.range();
        let lines: Vec<String> = self.tree.root.elems().filter(|e| e.is("p")).map(text::logical).collect();
        let maths: Vec<(BodyPos, String)> = presentation::equation::all_of(&self.tree.root).into_iter().map(|(at, e)| (at, document::html::maths::write(&e))).collect();
        Some(crate::ui::prose::page(&self.laid.as_ref()?.1.view, &lines, &text::own_looks(&self.tree.root), &maths, a, b))
    }
    pub fn chosen(&self) -> (Vec<Elem>, String) {
        let (a, b) = self.range();
        text::chosen(&self.tree.root, a, b)
    }
    /// Its text as it is laid out in a box of `size` points.
    fn lay(&mut self, size: (f32, f32), theme: &ooxml::theme::Theme, f: &mut Fonts) -> &Laid {
        if self.laid.as_ref().is_none_or(|l| l.0 != size) {
            let written = self.shape.written.as_ref();
            let w = Written { body: self.tree.root.to_node(), links: self.links.clone(), color: written.and_then(|w| w.color), major: written.is_some_and(|w| w.major) };
            let laid = loose(&self.shape, &w, self.outline.as_deref(), theme).laid(size, f);
            self.laid = Some((size, laid));
        }
        &self.laid.as_ref().expect("laid out").1
    }

    // ---------- Changes ----------

    /// Changes the text; the cursor ends where `f` says. Letters typed in a row are a single step.
    pub(super) fn act(&mut self, typed: bool, f: impl FnOnce(&mut Tree, &mut Elem, &str) -> BodyPos) {
        let old = (self.tree.root.clone(), self.cur);
        let mut root = std::mem::replace(&mut self.tree.root, Elem::new(0, ""));
        let pre = text::pre(&root);
        let to = f(&mut self.tree, &mut root, &pre);
        self.tree.root = root;
        if said(&old.0) != said(&self.tree.root) {
            if !(typed && self.typing) {
                self.before.push(old);
                self.typing = typed;
                let mut left = MOST_KEPT;
                let keep = self.before.iter().rev().take(MOST_STEPS).take_while(|b| {
                    let n = b.0.weight();
                    let fits = n <= left;
                    left = left.saturating_sub(n);
                    fits
                });
                let n = keep.count().max(1);
                self.before.drain(..self.before.len() - n);
            }
            self.after.clear();
        }
        (self.cur, self.anchor, self.column, self.laid, self.wrong, self.over_link) = (to, to, None, None, None, None);
    }
    pub fn write(&mut self, s: &str) {
        let (a, b) = self.range();
        let format = std::mem::take(&mut self.pending);
        let letter = s.chars().count() == 1;
        let over = a == b && letter && format.is_empty() && self.over_link == Some(a);
        self.act(a == b && letter, |t, x, p| if over { text::write_in_link(t, x, a, s, p) } else if a == b { text::write(t, x, a, s, &format, p) } else { text::replace(t, x, a, b, s, &format, p) });
        self.over_link = Some(self.cur).filter(|at| (over || letter && a != b) && text::ends_link(&self.tree.root, *at));
        // The one that takes the place of what was chosen is undone with those after it.
        self.typing |= letter && a != b;
    }
    /// Writes over some place, and leaves the cursor behind.
    pub fn write_over(&mut self, a: BodyPos, b: BodyPos, s: &str) {
        self.act(false, |t, x, p| text::replace(t, x, a, b, s, &[], p));
    }
    /// Writes over a part of the paragraph of the cursor, which stays at the same letter.
    pub fn correct(&mut self, from: usize, until: usize, s: &str, format: &[TextFormat]) {
        let cur = self.cur;
        let over = self.over_link == Some(cur);
        let at = |i: usize| BodyPos { p: cur.p, i };
        self.act(false, |t, x, p| {
            text::replace(t, x, at(from), at(until), s, format, p);
            at((cur.i + s.len()).saturating_sub(until - from))
        });
        self.over_link = over.then_some(self.cur);
    }
    /// `links`: where those of what is pasted lead.
    pub fn paste(&mut self, mut v: Vec<Elem>, links: &[(String, std::sync::Arc<str>)]) {
        let (a, b) = self.range();
        let own = &mut self.links;
        // Of another sheet, only those that can be put.
        let mut new = |id: &str| links.iter().find(|l| l.0 == id && (own.iter().any(|o| o.1 == l.1) || ooxml::link::kept_target(&l.1).is_some())).map(|l| Writing::number_of(own, &l.1));
        v.iter_mut().for_each(|e| renumber_links(e, &mut new));
        self.act(false, |t, x, p| {
            let v = v.iter().map(|e| t.copy(e)).collect();
            text::paste(t, x, a, b, v, p)
        });
    }
    /// Writes text of another program, with its look and its links.
    pub fn write_paragraphs(&mut self, v: &[text::NewParagraph], equations: &[super::equations::Pasted]) {
        let (a, b) = self.range();
        let format = std::mem::take(&mut self.pending);
        let mut links = std::mem::take(&mut self.links);
        let mut link = |to: &str| Some(TextFormat::Link(Some(("r:id".into(), Writing::number_of(&mut links, to), String::new(), None))));
        self.act(false, |t, x, p| {
            let end = text::write_paragraphs(t, x, a, b, v, &mut link, &format, p);
            super::equations::put_pasted(t, x, equations, end, p)
        });
        self.links = links;
    }
    /// Another paragraph, or only another line.
    pub fn split(&mut self, line: bool) {
        let (a, b) = self.range();
        self.act(false, |t, x, p| {
            let at = text::delete(t, x, a, b, p);
            if line { text::line_break(t, x, at, p) } else { text::split(t, x, at, p) }
        });
    }
    pub fn erase(&mut self, back: bool, word: bool) {
        let Some((_, laid)) = &self.laid else { return };
        let (long, root) = (self.long(), &self.tree.root);
        let mut says = |p: usize| root.elems().filter(|e| e.is("p")).nth(p).map(text::logical).unwrap_or_default();
        let Some((a, b)) = (Around { tv: &laid.view, long: &long, says: &mut says }).erased(back, word, self.cur, self.anchor) else { return };
        self.pending.clear();
        let over = back && !word && self.over_link == Some(b);
        self.act(false, |t, x, p| text::delete(t, x, a, b, p));
        self.over_link = Some(self.cur).filter(|at| over && text::ends_link(&self.tree.root, *at));
    }
    /// For what is chosen or, with nothing, for what is typed next.
    pub fn format(&mut self, v: &[TextFormat]) {
        let (a, b) = self.range();
        let (cur, anchor) = (self.cur, self.anchor);
        let empty = self.long().get(a.p) == Some(&0);
        if a == b {
            for f in v {
                self.pending.retain(|p| std::mem::discriminant(p) != std::mem::discriminant(f));
                self.pending.push(f.clone());
            }
        }
        // In an empty paragraph, also for its end mark.
        if a != b || empty {
            self.act(false, |t, x, p| {
                v.iter().for_each(|f| text::format_value(t, x, a, b, f, p));
                cur
            });
            self.anchor = anchor;
        }
    }
    /// Makes what is chosen larger or smaller, each letter from its own size. False if nothing is.
    pub fn grow(&mut self, d: i32) -> bool {
        let ((a, b), cur, anchor) = (self.range(), self.cur, self.anchor);
        let Some(v) = self.laid.as_ref().filter(|_| a != b).map(|l| text_moves::steps(&l.1.view, a, b, d)) else { return false };
        self.act(false, |t, x, p| {
            text::format_pieces(t, x, &v, p);
            cur
        });
        self.anchor = anchor;
        true
    }
    /// The level and the list of the paragraphs that are chosen.
    pub fn lists(&self) -> Vec<(usize, u8)> {
        let (a, b) = self.range();
        let all = self.laid.iter().flat_map(|l| &l.1.view.paragraphs);
        all.skip(a.p).take(b.p + 1 - a.p).map(|p| (p.level, p.bullet)).collect()
    }
    /// Gives a look to those, which are now like that.
    pub fn paragraphs(&mut self, looks: &[ParaFormat], now: &[(usize, u8)]) {
        let (a, b) = self.range();
        let (cur, anchor) = (self.cur, self.anchor);
        self.act(false, |t, x, p| {
            set_paragraphs(t, x, a.p, b.p, looks, now, p);
            cur
        });
        self.anchor = anchor;
    }
    /// Its height in the shape: top, middle or bottom.
    pub fn stand(&mut self, down: usize) {
        let (cur, anchor) = (self.cur, self.anchor);
        self.act(false, |_, x, _| {
            if let Some(b) = x.child_mut("bodyPr") {
                b.set_attr("anchor", ["t", "ctr", "b"][down % 3]);
            }
            cur
        });
        self.anchor = anchor;
    }
    /// The one it has now.
    pub fn stands(&self) -> u8 {
        match self.tree.root.child("bodyPr").and_then(|b| b.attr("anchor")).as_deref() {
            Some("ctr") => 1,
            Some("b") => 2,
            _ => 0,
        }
    }
    pub fn undo(&mut self, again: bool) {
        let (from, to) = if again { (&mut self.after, &mut self.before) } else { (&mut self.before, &mut self.after) };
        let Some((e, at)) = from.pop() else { return };
        to.push((std::mem::replace(&mut self.tree.root, e), self.cur));
        (self.cur, self.anchor, self.column, self.laid, self.typing) = (at, at, None, None, false);
        (self.wrong, self.over_link) = (None, None);
        self.pending.clear();
    }

    /// Whether there is something to undo and to do again.
    pub fn can_go_back(&self) -> (bool, bool) {
        (!self.before.is_empty(), !self.after.is_empty())
    }

    // ---------- Spelling ----------

    /// Looks for the words that are not in the dictionary, if the text has changed.
    fn check(&mut self, spell: &SheetMisspellings) {
        let version = spell.version();
        if self.wrong.as_ref().is_some_and(|w| w.0 == version) {
            return;
        }
        let mut v = vec![];
        for (p, said) in text::said(&self.tree.root.to_node()).enumerate() {
            let Some(m) = spell.marks(&said.text) else { continue };
            v.extend(own_words(&m, &said).map(|(a, b)| (BodyPos { p, i: a }, BodyPos { p, i: b })));
        }
        // What had no time, or no dictionary yet, is looked at again.
        self.wrong = Some((if spell.unfinished() { u64::MAX } else { version }, v));
    }
    /// Those that are underlined: the one that ends at the cursor is still being typed.
    fn marked(&self) -> impl Iterator<Item = &(BodyPos, BodyPos)> {
        self.wrong.iter().flat_map(|v| &v.1).filter(|x| self.cur != self.anchor || x.1 != self.cur)
    }
    /// The one of those at a point of the text, before turning it.
    fn wrong_at(&self, (x, y): (f32, f32)) -> Option<(BodyPos, BodyPos)> {
        let tv = &self.laid.as_ref()?.1.view;
        let hit = |w: &&(BodyPos, BodyPos)| text_moves::marks(tv, w.0, w.1).iter().any(|c| inside(*c, x, y));
        self.wrong.as_ref()?.1.iter().find(hit).copied()
    }

    // ---------- Going around ----------

    /// Puts the cursor in a place; with `extend`, what there is up to there is chosen.
    pub fn go(&mut self, to: BodyPos, extend: bool) {
        self.cur = to;
        if !extend {
            self.anchor = to;
        }
        (self.column, self.typing, self.over_link) = (None, false, None);
        self.pending.clear();
    }
    pub fn all(&mut self) {
        self.go(BodyPos::default(), false);
        self.go(self.end(), true);
    }
    /// The word at the cursor, or its whole paragraph.
    pub fn take(&mut self, paragraph: bool) {
        let s = self.says(self.cur.p);
        let (a, b) = if paragraph { (0, s.len()) } else { text_moves::word_at(&s, self.cur.i) };
        self.go(BodyPos { p: self.cur.p, i: a }, false);
        self.go(BodyPos { p: self.cur.p, i: b }, true);
    }
    /// A key that moves the cursor. `false` if it is another.
    pub fn moves(&mut self, k: crate::ui::Key, m: crate::ui::Mods) -> bool {
        let Some((_, laid)) = &self.laid else { return false };
        let (long, root) = (self.long(), &self.tree.root);
        let mut says = |p: usize| root.elems().filter(|e| e.is("p")).nth(p).map(text::logical).unwrap_or_default();
        let Some((to, column)) = (Around { tv: &laid.view, long: &long, says: &mut says }).moved(k, m, self.cur, self.anchor, self.column) else { return false };
        self.go(to, m.shift);
        self.column = column;
        true
    }
    /// The letters at the cursor or at the start of what is chosen.
    pub fn letter(&self) -> Option<GlyphInfo> {
        text_moves::letter_at(&self.laid.as_ref()?.1.view, self.cur, self.anchor)
    }
    /// The paragraph at the cursor, or the first of those that are chosen.
    pub fn paragraph(&self) -> Option<&ParaInfo> {
        self.laid.as_ref()?.1.view.paragraphs.get(self.range().0.p)
    }
}

impl SheetView {
    /// The member of an object at a point, or the first one with text: the one to write in, as it is
    /// turned with its group.
    pub fn member_to_write(&self, k: usize, at: Option<(f32, f32)>) -> Option<(usize, Shape)> {
        let h = self.workbook.sheets.get(self.idx)?;
        // The text of a SmartArt cannot be changed.
        let o = h.objects.get(k).filter(|o| o.with_text().is_some())?;
        let Content::Group(v) = &o.content else { return takes_text(&o.content).map(|s| (0, s.clone())) };
        let all = |b| v.placed(b).enumerate().filter_map(|(i, (b, c))| takes_text(&c).map(|s| (i, b, s.clone())));
        match at {
            Some(at) => {
                let (b, _) = self.object_boxes(k).find(|b| inside(b.1, at.0, at.1))?;
                let at = (if h.rtl { 2. * b[0] + b[2] - at.0 } else { at.0 }, at.1);
                let under = all(b).filter(|(_, c, s)| {
                    let q = turned(at, (c[0] + c[2] / 2., c[1] + c[3] / 2.), -s.rotation);
                    inside(*c, q.0, q.1)
                });
                under.last()
            }
            None => all([0., 0., 1., 1.]).find(|x| !x.2.text.is_empty()).or_else(|| all([0., 0., 1., 1.]).next()),
        }
        .map(|(i, _, s)| (i, s))
    }
    /// That one of an object, if it can be written in.
    pub fn this_member(&self, k: usize, member: usize) -> Option<(usize, Shape)> {
        let o = self.workbook.sheets.get(self.idx)?.objects.get(k).filter(|o| o.with_text().is_some())?;
        // Turned with its group.
        let c = match &o.content {
            Content::Group(v) => v.placed([0., 0., 1., 1.]).nth(member)?.1,
            c => std::borrow::Cow::Borrowed(c),
        };
        takes_text(&c).map(|s| (member, s.clone()))
    }
    /// The first paragraph that a change is for: in the text that is being written, or of the shapes chosen.
    pub fn paragraph_to_change(&self, f: &mut Fonts) -> Option<ParaInfo> {
        if let Some(w) = &self.writing {
            return w.paragraph().cloned();
        }
        let h = self.workbook.sheets.get(self.idx)?;
        let s = self.picks().iter().filter_map(|x| h.objects.get(x.object()?)).find_map(|o| o.with_text())?;
        let laid = loose(s, &*s.text_written()?, None, &self.workbook.styles.theme).laid((300., 300.), f);
        laid.view.paragraphs.into_iter().next()
    }
    pub fn is_writing(&self) -> bool {
        self.writing.is_some()
    }
    /// The start of what is chosen in the text that is being written.
    pub fn writing_from(&self) -> Option<InShape> {
        let w = self.writing.as_ref()?;
        let (a, b) = w.range();
        Some(InShape { sheet: w.sheet, object: w.object, member: w.member, a, b })
    }
    /// Whether that is what is chosen: in its text or, if it cannot be written in, the object.
    pub fn shows_in_shape(&self, x: &InShape) -> bool {
        match self.writing_from() {
            Some(w) => w == *x,
            None => self.idx == x.sheet && self.selected == Some(x.object),
        }
    }
    /// Lays out what is being written, if it has changed: what moves the cursor needs it.
    pub fn lay_writing(&mut self, f: &mut Fonts) {
        let Some(w) = &mut self.writing else { return };
        let Some(h) = self.workbook.sheets.get(w.sheet) else { return };
        let Some(o) = h.objects.get(w.object) else { return };
        let [_, _, bw, bh] = spreadsheet::objects::bbox(h, &o.anchor).map(|v| v as f32 / PT);
        let part = match &o.content {
            Content::Group(v) => v.get(w.member).map_or([0., 0., 1., 1.], |m| m.0),
            _ => [0., 0., 1., 1.],
        };
        w.lay((bw * part[2], bh * part[3]), &self.workbook.styles.theme, f);
    }
    /// Whether there is anywhere for the cursor in it.
    pub fn writes_somewhere(&self) -> bool {
        self.writing.as_ref().and_then(|w| w.laid.as_ref()).is_some_and(|l| !l.1.view.checkpoints.is_empty())
    }
    /// The box in the window of the shape that is written in, in the part of the sheet that has that
    /// point, or in the first one.
    fn writing_box(&self, at: Option<(f32, f32)>) -> Option<Rect> {
        let w = self.writing.as_ref().filter(|w| w.sheet == self.idx)?;
        let b = self.object_boxes(w.object).find(|b| at.is_none_or(|p| inside(b.1, p.0, p.1)))?.0;
        match &self.workbook.sheets.get(w.sheet)?.objects.get(w.object)?.content {
            Content::Group(v) => {
                let c = v.placed(b).nth(w.member)?.0;
                // From right to left the group is drawn the other way round in its box.
                Some(if self.rtl() { [2. * b[0] + b[2] - c[0] - c[2], c[1], c[2], c[3]] } else { c })
            }
            _ => Some(b),
        }
    }
    /// A point of the window in that shape, in points and before turning it.
    fn in_writing(&self, b: Rect, (x, y): (f32, f32)) -> Option<(f32, f32)> {
        let (size, laid) = self.writing.as_ref()?.laid.as_ref()?;
        let x = if self.rtl() { b[0] + b[2] - x } else { x - b[0] };
        Some(laid.unturned((x / b[2].max(0.01) * size.0, (y - b[1]) / b[3].max(0.01) * size.1)))
    }
    /// Whether that point is for the text that is being written, and not for its shape.
    pub fn over_writing(&self, x: f32, y: f32) -> bool {
        let Some(b) = self.writing_box(Some((x, y))) else { return false };
        let turn = self.writing.as_ref().map_or(0., |w| if self.rtl() { -w.shape.rotation } else { w.shape.rotation });
        let p = turned((x, y), (b[0] + b[2] / 2., b[1] + b[3] / 2.), -turn);
        let (ex, ey) = (EDGE.min(b[2] / 4.), EDGE.min(b[3] / 4.));
        inside([b[0] + ex, b[1] + ey, b[2] - 2. * ex, b[3] - 2. * ey], p.0, p.1)
    }
    /// The word that is not in the dictionary at a point of the window, and where it is.
    pub fn wrong_word_at(&self, x: f32, y: f32) -> Option<(InShape, String)> {
        if self.writing.is_none() {
            return self.spell.in_shape_at((x, y));
        }
        let p = self.writing_box(Some((x, y))).and_then(|b| self.in_writing(b, (x, y)))?;
        let w = self.writing.as_ref()?;
        let (a, b) = w.wrong_at(p)?;
        Some((InShape { a, b, ..self.writing_from()? }, w.says(a.p).get(a.i..b.i)?.to_string()))
    }
    /// The middle of the lines under those words, in the window, if nothing is turned.
    #[cfg(test)]
    pub fn marks_of_words(&self) -> Vec<(f32, f32)> {
        let (Some(b), Some(w)) = (self.writing_box(None), &self.writing) else { return vec![] };
        let Some((size, laid)) = &w.laid else { return vec![] };
        let boxes = w.marked().flat_map(|x| text_moves::marks(&laid.view, x.0, x.1));
        boxes.map(|[x, y, w, h]| (b[0] + (x + w / 2.) / size.0 * b[2], b[1] + (y + h * 0.92) / size.1 * b[3])).collect()
    }
    /// Takes the cursor of that text to a point.
    pub fn write_at(&mut self, x: f32, y: f32, extend: bool) {
        let Some(p) = self.writing_box(Some((x, y))).or_else(|| self.writing_box(None)).and_then(|b| self.in_writing(b, (x, y))) else { return };
        if let Some(w) = &mut self.writing {
            if let Some(to) = w.laid.as_ref().map(|l| text_moves::pos_at(&l.1.view, p)) {
                w.go(to, extend);
            }
        }
    }
    /// The equation at a point of the text that is being written.
    pub fn equation_under(&self, x: f32, y: f32) -> Option<BodyPos> {
        let (x, y) = self.writing_box(Some((x, y))).and_then(|b| self.in_writing(b, (x, y)))?;
        let all = &self.writing.as_ref()?.laid.as_ref()?.1.view.checkpoints;
        let k = all.iter().find(|k| k.is_equation() && (k.x..=k.x + k.shape.width * k.size).contains(&x) && (k.y..=k.y + k.h).contains(&y))?;
        Some(BodyPos { p: k.para, i: k.begin })
    }
    /// The cursor in the window, for the input methods.
    pub fn writing_caret(&self) -> Option<Rect> {
        let b = self.writing_box(None)?;
        let w = self.writing.as_ref().filter(|w| !w.elsewhere)?;
        let (size, laid) = w.laid.as_ref()?;
        let (x, y, h) = text_moves::cursor_pos(&laid.view, w.cur)?;
        let on = |p| {
            let (x, y) = laid.turned(p);
            (b[0] + x / size.0.max(0.01) * b[2], b[1] + y / size.1.max(0.01) * b[3])
        };
        let (p, q) = (on((x, y)), on((x, y + h)));
        // As it is seen: from right to left the box is at the other side, and what it has is not.
        let left = if self.rtl() { self.mirror_x(b[0] + b[2]) - b[0] } else { 0. };
        Some([p.0.min(q.0) + left, p.1.min(q.1), 1.3, (p.1 - q.1).abs().max(4.)])
    }
    /// Draws the shape that is written in, with what is chosen and the cursor. `false` if it is not that one.
    pub(super) fn draw_writing(&mut self, i: usize, member: usize, b: Rect, z: f32, f: &mut Fonts, o: &mut Vec<Command>) -> bool {
        if self.paper || !self.writing.as_ref().is_some_and(|w| (w.sheet, w.object, w.member) == (self.idx, i, member)) {
            return false;
        }
        self.lay_writing(f);
        if let Some(w) = &mut self.writing {
            w.check(&self.spell);
        }
        let Some(w) = &self.writing else { return false };
        let Some((_, laid)) = &w.laid else { return false };
        shapes::draw(&w.shape, b, z, &mut self.letters, None, &self.workbook.styles.theme, f, o);
        let k = z * PT;
        if self.marking {
            let now = Written { body: Default::default(), links: w.links.clone(), color: None, major: false };
            self.letters.links.extend(laid.links.iter().map(|l| shape_links::seen(l, &now, (b[0], b[1]), k)));
        }
        o.extend(laid.commands.iter().map(|c| {
            let mut c = c.clone();
            shapes::grow(&mut c, k);
            render::translate(&mut c, b[0], b[1]);
            c
        }));
        let on = |p: (f32, f32)| {
            let p = laid.turned(p);
            (b[0] + p.0 * k, b[1] + p.1 * k)
        };
        let (from, to) = w.range();
        for [x, y, w, h] in text_moves::marks(&laid.view, from, to) {
            let corners = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].map(on).to_vec();
            o.push(Command::Figure(Figure { contours: vec![(corners, true)], fill: Some(Paint::Solid(CHOSEN, 0.3)), stroke: None }.into()));
        }
        for [x, y, w, h] in w.marked().flat_map(|x| text_moves::marks(&laid.view, x.0, x.1)) {
            if let Command::Polygon { mut points, color } = wavy(x, x + w, y + h * 0.92, 1. / k) {
                points.iter_mut().for_each(|p| *p = on(*p));
                o.push(Command::Polygon { points, color });
            }
        }
        if let Some((x, y, h)) = text_moves::cursor_pos(&laid.view, w.cur).filter(|_| !w.elsewhere) {
            let (p, q) = (on((x, y)), on((x, y + h)));
            // Of the colour of its letters, that are seen over whatever there is.
            let color = w.letter().map_or(0, |l| l.color);
            o.push(Command::Line { x0: p.0, y0: p.1, x1: q.0, y1: q.1, thickness: 1.6, color, dash: Dash::Solid });
        }
        true
    }
}
