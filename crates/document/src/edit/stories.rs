//! The text the cursor moves in: a box is one of its own, and what floats is not in the way.
use super::*;

impl Editor {
    /// The box a paragraph is in, the closest one, or zero.
    pub fn box_of(&self, p: u32) -> u32 {
        let Some(c) = self.path(p) else { return 0 };
        let r = self.root(p);
        (0..c.len()).rev().find_map(|k| r.at_path(&c[..k]).filter(|x| x.is("txbxContent"))).map_or(0, |x| x.id)
    }
    /// Whether a paragraph is written in an object.
    pub fn is_in(&self, p: u32, object: u32) -> bool {
        self.root(p).find(object).is_some_and(|x| x.find(p).is_some())
    }
    /// The blocks where a paragraph is, however deep, and the change that lays them out again.
    pub(super) fn place_of_text(&self, p: u32) -> Option<(&[Block], Change)> {
        let group = *self.groups.get(&p)? as usize;
        let has = |b: &Block| {
            let mut has = false;
            paragraphs(std::slice::from_ref(b), &mut |q| has |= q.id == p);
            has
        };
        if let Some(n) = group.checked_sub(1) {
            if let Some(n) = self.doc.notes.get(n) {
                return Some((&n.blocks, Change::All));
            }
            let stories = self.doc.sections.iter().flat_map(|s| s.headers.iter().chain(&s.footers)).flatten();
            return stories.map(|z| &z[..]).find(|z| z.iter().any(has)).map(|z| (z, Change::Story));
        }
        self.doc.sections.iter().enumerate().find_map(|(s, x)| {
            let k = x.blocks.iter().position(has)?;
            Some((&x.blocks[k..=k], Change::Paragraph(s, k)))
        })
    }
    /// Whether the text of a paragraph is seen turned, with the shape it is in.
    pub fn is_turned(&self, p: u32) -> bool {
        // Of a chain, any of its boxes.
        self.box_of(p) != 0 && if self.in_linked_box(p) { self.chain_turns(p) } else { self.place_of_text(p).is_some_and(|x| crate::turned_text(x.0, p)) }
    }
    /// The shapes that have this paragraph are seen straight, and those that were go back to their
    /// turn: with 0, only that. It is how the document is seen, and not a change to undo or to save.
    pub fn straighten(&mut self, p: u32) {
        let old = std::mem::replace(&mut self.doc.straight, p);
        for q in [old, p].into_iter().filter(|_| old != p) {
            // What is gone has nothing to lay out.
            if let Some((_, mut c)) = self.place_of_text(q) {
                if self.in_linked_box(q) {
                    c = Change::All;
                }
                self.change = if self.change == Change::Nothing || self.change == c { c } else { Change::All };
            }
        }
    }
    /// All the text of a shape, or of those of a group: from the beginning of each box to its end.
    /// None of those without a letter.
    pub fn texts_in(&self, id: u32) -> Vec<Selection> {
        let owner = self.text_owner(id);
        let Some(d) = self.root(owner).find(owner) else { return vec![] };
        let mut v = vec![];
        fn boxes<'a>(e: &'a Elem, v: &mut Vec<&'a Elem>) {
            for x in e.elems().filter(|x| !x.is("Fallback")) {
                if x.is("txbxContent") { v.push(x) } else { boxes(x, v) }
            }
        }
        boxes(d, &mut v);
        let texts = v.into_iter().filter_map(|b| {
            let mut ps = vec![];
            b.walk(&mut |x| if x.is("p") && self.paragraph(x.id).is_some() { ps.push(x.id) });
            let (a, z) = (*ps.first()?, *ps.last()?);
            ps.iter().any(|p| self.len(*p) > 0).then(|| (TextPos { p: a, i: 0 }, TextPos { p: z, i: self.len(z) }))
        });
        texts.collect()
    }
    /// Without those of a box that hangs from another of them.
    pub(super) fn not_boxed(&self, ps: Vec<u32>) -> Vec<u32> {
        let all: HashSet<u32> = ps.iter().copied().collect();
        ps.into_iter()
            .filter(|p| {
                let Some(c) = self.path(*p) else { return false };
                let r = self.root(*p);
                !(1..c.len()).any(|k| r.at_path(&c[..k]).is_some_and(|x| x.is("p") && all.contains(&x.id)))
            })
            .collect()
    }
    /// Whether the cursor can go with the keys from one paragraph to another: both are in the
    /// body, or in the same box, note, header or footer.
    pub fn same_story(&self, a: u32, b: u32) -> bool {
        a == b || self.same_text(a, b) && self.box_of(a) == self.box_of(b)
    }
    /// The paragraph before or after in the same story: a box anchored between is not entered,
    /// nor left from inside.
    pub fn story_neighbor(&self, p: u32, d: i32) -> Option<u32> {
        let own = self.box_of(p);
        let mut q = p;
        loop {
            q = self.neighbor(q, d)?;
            if self.box_of(q) == own {
                return Some(q);
            }
            // Out of the box: there is no more of it.
            if own != 0 && !self.root(q).find(own).is_some_and(|b| b.find(q).is_some()) {
                return None;
            }
        }
    }
    /// What is deleted of a selection of several paragraphs: what floats beside the text is not, if
    /// of its paragraph there is only the end, or the start.
    pub(super) fn but_floats(&self, (a, b): Selection) -> Selection {
        if a.p == b.p {
            return (a, b);
        }
        let (x, y) = (self.past_floats(a, 1), self.past_floats(b, -1));
        (if a.i > 0 && x.i == self.len(a.p) { x } else { a }, if y.i == 0 { y } else { b })
    }
    /// The pieces of a selected word that has something that floats anchored inside: writing over the word,
    /// or deleting it, leaves what floats. `None` for any other selection.
    pub(super) fn around_floats(&self, sel: Selection) -> Option<Vec<Selection>> {
        let (a, b) = self.normalized(sel);
        if a.p != b.p || a == b {
            return None;
        }
        let t = self.logical(a.p);
        let word = t.get(a.i as usize..b.i as usize)?;
        if !word.contains('\u{1}') || !word.contains(char::is_alphanumeric) || word.contains(char::is_whitespace) {
            return None;
        }
        let (mut v, mut from, mut at) = (vec![], a.i, 0);
        for c in &self.paragraph(a.p)?.chunks {
            let n = c.content.len() as u32;
            if at >= a.i && at + n <= b.i && matches!(&c.content, RunContent::Object(o) if o.anchor.is_some()) {
                v.push((from, at));
                from = at + n;
            }
            at += n;
        }
        if v.is_empty() {
            return None;
        }
        v.push((from, b.i));
        Some(v.into_iter().filter(|r| r.0 < r.1).map(|r| (TextPos { p: a.p, i: r.0 }, TextPos { p: a.p, i: r.1 })).collect())
    }
    /// What replaces each match with something floating among its letters, with the parts it is in. Whoever
    /// looks for a word reads it whole, and what floats stays.
    pub(super) fn split_by_floats(&self, pattern: &search::Pattern, by: &str, only: Option<TextPos>) -> Vec<(Selection, String)> {
        let mut o = vec![];
        // What has to look in some way is looked for in each stretch.
        if !self.format.empty() || !self.new_format.empty() {
            return o;
        }
        let locked = if only.is_none() { self.protected_paragraphs() } else { Default::default() };
        for p in only.map_or_else(|| self.ids.clone(), |s| vec![s.p]) {
            let Some(q) = self.paragraph(p).filter(|_| !locked.contains(&p)) else { continue };
            let (mut at, mut spans) = (0, vec![]);
            for c in &q.chunks {
                let n = c.content.len();
                if matches!(&c.content, RunContent::Object(o) if o.anchor.is_some()) {
                    spans.push((at, at + n));
                }
                at += n;
            }
            if spans.is_empty() {
                continue;
            }
            let t = self.logical(p);
            let (mut bare, mut from) = (String::new(), 0);
            for x in &spans {
                bare += t.get(from..x.0).unwrap_or("");
                from = x.1;
            }
            bare += t.get(from..).unwrap_or("");
            // From a place of the text without them to the same one with them; those there, before or after.
            let real = |i: usize, past: bool| spans.iter().fold(i, |i, x| if x.0 < i || past && x.0 == i { i + x.1 - x.0 } else { i });
            let mut v: Vec<(usize, usize, String)> = pattern.replacements(&bare, by).into_iter().map(|x| (real(x.0, true), real(x.1, false), x.2)).collect();
            v.retain(|x| spans.iter().any(|s| x.0 < s.0 && s.1 < x.1) && only.is_none_or(|s| s.i as usize == x.0));
            self.keep_within(p, &t, &mut v, false);
            let gone: Vec<_> = runs(&self.fonts(p)).filter(|(_, x)| x.deleted && x.len > 0).map(|(a, x)| (a as usize, (a + x.len) as usize)).collect();
            v.retain(|x| !gone.iter().any(|g| x.0 < g.1 && g.0 < x.1));
            o.extend(v.into_iter().map(|x| ((TextPos { p, i: x.0 as u32 }, TextPos { p, i: x.1 as u32 }), x.2)).filter(|x| self.around_floats(x.0).is_some()));
        }
        o
    }
    /// Replaces those too: after the others, so that what is new is not looked at again.
    pub(super) fn replace_split(&mut self, pattern: &search::Pattern, by: &str, only: Option<TextPos>, sel: Selection) -> R<(usize, Selection)> {
        let mut n = 0;
        let s = self.as_one(|e| {
            let mut s = sel;
            if only.is_none() {
                (n, s) = e.replace_whole(pattern, by, None, sel)?;
            }
            for (at, fresh) in e.split_by_floats(pattern, by, only).into_iter().rev() {
                let was = e.len(at.0.p);
                let r = if fresh.is_empty() { e.delete(at)? } else { e.write(at, &fresh, &[])? };
                n += 1;
                if only.is_some() {
                    s = r;
                } else if s.1.p == at.0.p && s.1.i >= at.1.i {
                    let i = (s.1.i + e.len(at.0.p)).saturating_sub(was);
                    s = (TextPos { i, ..s.1 }, TextPos { i, ..s.1 });
                }
            }
            Ok(s)
        })?;
        Ok((n, s))
    }
    /// The place past the floating objects next to it: they are anchored there, but in the text
    /// there is nothing to stop at.
    pub fn past_floats(&self, s: TextPos, d: i32) -> TextPos {
        let Some(p) = self.paragraph(s.p) else { return s };
        let floats = |c: &RunContent| matches!(c, RunContent::Object(o) if o.anchor.is_some());
        if !p.chunks.iter().any(|c| floats(&c.content)) {
            return s;
        }
        let (mut at, mut spans) = (0, vec![]);
        for c in &p.chunks {
            let n = c.content.len() as u32;
            if floats(&c.content) {
                spans.push((at, at + n));
            }
            at += n;
        }
        let mut i = s.i;
        if d > 0 {
            spans.iter().for_each(|(a, b)| if *a == i { i = *b });
        } else {
            spans.iter().rev().for_each(|(a, b)| if *b == i { i = *a });
        }
        TextPos { i, ..s }
    }
}
