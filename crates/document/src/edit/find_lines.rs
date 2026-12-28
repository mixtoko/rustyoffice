//! Find and replace what goes from one paragraph to another: joining the lines of a text, removing
//! the empty ones, making two of one. It stays in its text: it does not go out of a cell, a note or
//! a box, nor over a table or the end of a section.
use super::*;
use search::{covers, join, Pattern, PARAGRAPH};
use std::ops::Range;

pub(super) mod tidy;

struct Line {
    p: u32,
    /// Its place among the children of what holds it.
    at: usize,
    /// Where it is in the text of the story.
    start: usize,
    len: usize,
    /// It begins a page: empty, it is still there for something.
    keep: bool,
}
impl Line {
    fn end(&self) -> usize {
        self.start + self.len
    }
}
/// Paragraphs in a row that can be joined, and their text with [`PARAGRAPH`] between them.
struct Story {
    parent: u32,
    text: String,
    lines: Vec<Line>,
}
impl Story {
    fn line_at(&self, i: usize) -> usize {
        self.lines.partition_point(|l| l.start <= i).saturating_sub(1)
    }
    fn of(&self, k: usize) -> &str {
        &self.text[self.lines[k].start..self.lines[k].end()]
    }
    /// What a stretch takes of each paragraph.
    fn portions(&self, a: usize, b: usize) -> impl Iterator<Item = (usize, u32, u32)> + '_ {
        (self.line_at(a)..=self.line_at(b)).map(move |k| {
            let l = &self.lines[k];
            (k, (a.max(l.start) - l.start) as u32, (b.min(l.end()) - l.start) as u32)
        })
    }
}
struct Hit {
    a: usize,
    b: usize,
    by: String,
}
/// Something to replace inside a paragraph, in positions of it.
struct Change {
    a: usize,
    b: usize,
    by: String,
}
/// What is to be done to the paragraphs of a story.
struct Plan {
    changes: Vec<Vec<Change>>,
    /// Those whose end goes.
    joined: Vec<bool>,
    done: usize,
}
impl Plan {
    fn of(s: &Story, hits: Vec<Hit>, blank: bool) -> Plan {
        let n = s.lines.len();
        let mut p = Plan { changes: (0..n).map(|_| vec![]).collect(), joined: vec![false; n], done: 0 };
        // The last paragraph that stays.
        let mut alive = None;
        let mut seen = 0;
        for h in hits {
            if blank && h.by.is_empty() {
                let k = s.line_at(h.a);
                alive = (seen..k).next_back().or(alive);
                seen = k + 1;
                let l = &s.lines[k];
                let from = if k + 1 < n { Some(k) } else { alive };
                match from.filter(|_| !l.keep) {
                    Some(from) if k + 1 < n => p.joined[from] = true,
                    Some(from) => p.joined[from..k].fill(true),
                    None => {
                        alive = Some(k);
                        if l.len == 0 {
                            continue;
                        }
                    }
                }
                p.change(k, 0, l.len, "");
            } else {
                p.replace(s, h);
            }
            p.done += 1;
        }
        p
    }
    fn change(&mut self, k: usize, a: usize, b: usize, by: &str) {
        if a == b && by.is_empty() {
            return;
        }
        // What only goes in beside what is replaced goes in with it.
        match self.changes[k].last_mut().filter(|c| c.b == a && (a == b || c.a == c.b)) {
            Some(c) => (c.b, c.by) = (b, format!("{}{by}", c.by)),
            None => self.changes[k].push(Change { a, b, by: by.to_string() }),
        }
    }
    fn replace(&mut self, s: &Story, h: Hit) {
        let (mut a, mut b, mut by) = (h.a, h.b, &h.by[..]);
        // What stays the same at either side keeps its format, and its paragraph.
        while let Some(c) = s.text[a..b].chars().next().filter(|c| by.starts_with(*c)) {
            a += c.len_utf8();
            by = &by[c.len_utf8()..];
        }
        while let Some(c) = s.text[a..b].chars().next_back().filter(|c| by.ends_with(*c)) {
            b -= c.len_utf8();
            by = &by[..by.len() - c.len_utf8()];
        }
        let (first, last) = (s.line_at(a), s.line_at(b));
        let ends = by.matches(PARAGRAPH).count();
        // The first ends of one are those of the other. After them, there are more in one of them.
        let same = ends.min(last - first);
        let mut parts = by.splitn(same + 1, PARAGRAPH);
        for (k, from, to) in s.portions(a, b).take(same) {
            self.change(k, from as usize, to as usize, parts.next().unwrap_or_default());
        }
        let mut rest = parts.next().unwrap_or_default();
        for (k, from, to) in s.portions(a, b).skip(same) {
            self.change(k, from as usize, to as usize, std::mem::take(&mut rest));
            self.joined[k] |= k < last;
        }
    }
    /// The paragraphs that change, those that are joined together.
    fn groups(&self) -> Vec<Range<usize>> {
        let mut v: Vec<Range<usize>> = vec![];
        for k in 0..self.changes.len() {
            if k > 0 && self.joined[k - 1] {
                if let Some(r) = v.last_mut() {
                    r.end = k + 1;
                }
            } else if self.joined[k] || !self.changes[k].is_empty() {
                v.push(k..k + 1);
            }
        }
        v
    }
}
/// The text of a story once replaced, and where each place of it is now.
struct Now {
    text: String,
    starts: Vec<usize>,
}
impl Now {
    fn of(s: &Story, p: &Plan) -> Now {
        let mut n = Now { text: String::with_capacity(s.text.len()), starts: vec![] };
        for (k, v) in p.changes.iter().enumerate() {
            let t = s.of(k);
            n.starts.push(n.text.len());
            let mut at = 0;
            for c in v {
                n.text += &t[at..c.a];
                n.text += &c.by;
                at = c.b;
            }
            n.text += &t[at..];
            if !p.joined[k] && k + 1 < s.lines.len() {
                n.text.push(PARAGRAPH);
            }
        }
        n
    }
    /// With `after`, past what is put right there.
    fn place(&self, p: &Plan, k: usize, i: usize, after: bool) -> usize {
        let (mut d, mut gone, mut at) = (0, 0, i);
        for c in &p.changes[k] {
            if c.a > i || c.a == i && !after {
                break;
            }
            // Inside what is replaced, at its end.
            (d, gone, at) = (d + c.by.len(), gone + c.b - c.a, at.max(c.b));
        }
        self.starts[k] + at + d - gone
    }
}
/// What may be between two paragraphs without being anything.
fn is_loose(x: &Elem) -> bool {
    matches!(x.local(), "bookmarkStart" | "bookmarkEnd" | "commentRangeStart" | "commentRangeEnd" | "proofErr" | "permStart" | "permEnd")
}
fn is_bare(x: &Elem) -> bool {
    x.elems().all(|y| y.is("pPr") && y.child("sectPr").is_none())
}

impl Editor {
    fn text_stories(&self) -> Vec<Story> {
        let mut texts: HashMap<u32, String> = HashMap::new();
        all_paragraphs(&self.doc, &mut |p| {
            if p.id != 0 {
                texts.entry(p.id).or_insert_with(|| p.logical());
            }
        });
        let locked = self.protected_paragraphs();
        let mut v: Vec<Story> = vec![];
        for root in std::iter::once(&self.tree.root).chain(self.others.iter().map(|x| &x.tree.root)) {
            root.walk(&mut |x| {
                let mut goes_on = false;
                for (at, h) in x.children.iter().enumerate() {
                    let Child::E(c) = h else { continue };
                    if !c.is("p") {
                        goes_on &= is_loose(c);
                        continue;
                    }
                    let Some(t) = texts.remove(&c.id).filter(|_| !locked.contains(&c.id)) else {
                        goes_on = false;
                        continue;
                    };
                    let has = |n: &str| c.child("pPr").is_some_and(|q| q.child(n).is_some());
                    // The letters of a drop cap, or what floats.
                    let apart = has("framePr");
                    if !goes_on || apart {
                        v.push(Story { parent: x.id, text: String::new(), lines: vec![] });
                    }
                    if let Some(s) = v.last_mut() {
                        if !s.lines.is_empty() {
                            s.text.push(PARAGRAPH);
                        }
                        s.lines.push(Line { p: c.id, at, start: s.text.len(), len: t.len(), keep: has("pageBreakBefore") });
                        // One of its own would be taken for an end of paragraph.
                        s.text += &if t.contains(PARAGRAPH) { t.replace(PARAGRAPH, "\u{2028}") } else { t };
                    }
                    goes_on = !apart && !has("sectPr") && !resolve::mark_change(c).is_some_and(resolve::deletes);
                }
            });
        }
        v
    }
    /// What there is of a pattern in a story, with what replaces it.
    fn hits(&self, s: &Story, pattern: &Pattern, by: &str, looks: Option<&HashMap<u32, Vec<(u32, u32)>>>) -> Vec<Hit> {
        let mut v: Vec<Hit> = if pattern.no_text() {
            let of = |k: usize| looks.and_then(|m| m.get(&s.lines[k].p)).into_iter().flatten().map(move |x| (k, x));
            (0..s.lines.len()).flat_map(of).map(|(k, x)| Hit { a: s.lines[k].start + x.0 as usize, b: s.lines[k].start + x.1 as usize, by: by.to_string() }).collect()
        } else if pattern.blank() {
            (0..s.lines.len()).filter(|k| pattern.fits(s.of(*k))).map(|k| Hit { a: s.lines[k].start, b: s.lines[k].end(), by: pattern.instead(s.of(k), by) }).collect()
        } else {
            pattern.replacements(&s.text, by).into_iter().map(|(a, b, by)| Hit { a, b, by }).collect()
        };
        let mut gone: (usize, Vec<(u32, u32)>) = (usize::MAX, vec![]);
        v.retain(|h| {
            s.portions(h.a, h.b).all(|(k, a, b)| {
                let l = &s.lines[k];
                // What somebody deleted would be there again.
                if self.doc.has_changes {
                    if gone.0 != k {
                        gone = (k, runs(&self.fonts(l.p)).filter(|(_, x)| x.deleted && x.len > 0).map(|(a, x)| (a, a + x.len)).collect());
                    }
                    if gone.1.iter().any(|g| a < g.1 && g.0 < b) {
                        return false;
                    }
                }
                if let Some(m) = looks {
                    let fits = if a < b {
                        m.get(&l.p).is_some_and(|ok| covers(ok, a, b))
                    } else {
                        // Without letters, only its style can be told.
                        let only = search::Format { style: self.format.style.clone(), ..Default::default() };
                        h.a < h.b && l.len > 0 || only == self.format && self.paragraph(l.p).is_some_and(|p| Some(&p.prop.style) == only.style.as_ref())
                    };
                    if !fits {
                        return false;
                    }
                }
                let Some(w) = self.within() else { return true };
                let Some(w) = w.get(&l.p) else { return false };
                // From one paragraph to another, the end of the first one has to be there too.
                let (from, to) = (if s.line_at(h.a) < k { 0 } else { a }, if k < s.line_at(h.b) { l.len as u32 } else { b });
                l.len == 0 || if from < to { covers(w, from, to) } else { w.iter().any(|x| x.0 <= from && from <= x.1) }
            })
        });
        v
    }
    /// The stretches with the format being looked for, if there is one.
    fn looks(&self) -> Option<HashMap<u32, Vec<(u32, u32)>>> {
        (!self.format.empty()).then(|| self.format_ranges(&self.format))
    }
    /// What a pattern that goes from one paragraph to another finds: what it takes of each one.
    pub fn find_across(&self, pattern: &Pattern) -> Vec<Vec<(u32, u32, u32)>> {
        let looks = self.looks();
        let of = |s: &Story| -> Vec<_> { self.hits(s, pattern, "", looks.as_ref()).iter().map(|h| s.portions(h.a, h.b).map(|(k, a, b)| (s.lines[k].p, a, b)).collect()).collect() };
        self.text_stories().iter().flat_map(of).collect()
    }
    /// Replaces what [`Self::find_across`] finds, all of it or what begins at `only`.
    pub(super) fn replace_across(&mut self, pattern: &Pattern, by: &str, only: Option<TextPos>, sel: Selection) -> R<(usize, Selection)> {
        let look = self.new_look()?;
        let looks = self.looks();
        self.rewrite_lines(sel, only, (by.is_empty(), pattern.blank()), look, &|e, s| e.hits(s, pattern, by, looks.as_ref()))
    }
    /// Does in each story what `find` says of it. `bare`: nothing is put in place of anything, so that with a
    /// look only that changes. `blank`: whole paragraphs go.
    fn rewrite_lines(&mut self, sel: Selection, only: Option<TextPos>, (bare, blank): (bool, bool), look: find_format::Look, find: &dyn Fn(&Editor, &Story) -> Vec<Hit>) -> R<(usize, Selection)> {
        let mut n = 0;
        let s = self.step(sel, false, |e| {
            let only_look = bare && !look.is_empty();
            let mut end = sel.1;
            // From the last one to the first: several may be in the same place.
            for s in e.text_stories().into_iter().rev() {
                let holds = |q: TextPos| s.lines.iter().position(|l| l.p == q.p).map(|k| (k, (q.i as usize).min(s.lines[k].len)));
                let this = only.map(holds);
                if this == Some(None) {
                    continue;
                }
                let mut hits = find(e, &s);
                if let Some(Some((k, i))) = this {
                    hits.retain(|h| h.a == s.lines[k].start + i);
                }
                if hits.is_empty() {
                    continue;
                }
                let mut looked: HashMap<usize, Vec<(usize, usize, String)>> = HashMap::new();
                if !look.is_empty() {
                    for (k, a, b) in hits.iter().flat_map(|h| s.portions(h.a, h.b)) {
                        looked.entry(k).or_default().push((a as usize, b as usize, String::new()));
                    }
                }
                let at = if only.is_some() { hits.first().map(|h| (s.line_at(h.b), h.b - s.lines[s.line_at(h.b)].start)) } else { holds(sel.1) };
                let plan = if only_look {
                    n += hits.len();
                    Plan { changes: s.lines.iter().map(|_| vec![]).collect(), joined: vec![false; s.lines.len()], done: 0 }
                } else {
                    Plan::of(&s, hits, blank)
                };
                n += plan.done;
                for k in looked.keys().filter(|k| plan.changes[**k].is_empty() && !plan.joined[**k] && (**k == 0 || !plan.joined[**k - 1])) {
                    let (pp, i, mut x) = e.place(s.lines[*k].p)?;
                    let mut f = e.fonts(x.id);
                    e.put_look(&mut x, &mut f, &looked[k], &look);
                    e.set_paragraph(pp, i, x);
                }
                let mut ids: Vec<u32> = s.lines.iter().map(|l| l.p).collect();
                // From the last one to the first: the places of the others stay.
                for g in plan.groups().into_iter().rev() {
                    let (new, cursor) = e.changed_lines(&s, &plan, g.clone(), &looked, &look, at)?;
                    end = cursor.unwrap_or(end);
                    let (from, to) = (s.lines[g.start].at, s.lines[g.end - 1].at);
                    ids.splice(g, new.iter().filter_map(|h| if let Child::E(x) = h { x.is("p").then_some(x.id) } else { None }));
                    e.subst(s.parent, from, to + 1 - from, new);
                }
                if e.doc.track_changes {
                    continue;
                }
                let now = Now::of(&s, &plan);
                let mut starts = vec![0];
                starts.extend(now.text.match_indices(PARAGRAPH).map(|x| x.0 + PARAGRAPH.len_utf8()));
                debug_assert_eq!(starts.len(), ids.len(), "paragraphs after replacing");
                if starts.len() != ids.len() {
                    continue;
                }
                if let Some((k, i)) = at {
                    let i = now.place(&plan, k, i, true);
                    let k = starts.partition_point(|x| *x <= i) - 1;
                    end = TextPos { p: ids[k], i: (i - starts[k]) as u32 };
                }
                e.places_now(&s, &plan, &now, &starts, &ids);
            }
            e.reread()?;
            if !e.exists(end) {
                end = if e.exists(TextPos { i: 0, ..end }) { e.end_of(end.p) } else { e.start() };
            }
            let end = e.whole_letters(end);
            Ok((end, end))
        })?;
        Ok((n, s))
    }
    /// Where it is looked for, in the paragraphs that there are now.
    fn places_now(&mut self, s: &Story, plan: &Plan, now: &Now, starts: &[usize], ids: &[u32]) {
        let Some(w) = self.within() else { return };
        // Where each stretch is, and if it reaches the end of its paragraph.
        let mut v: Vec<(usize, usize, bool)> = vec![];
        for (k, l) in s.lines.iter().enumerate() {
            let Some(of) = w.get(&l.p) else { continue };
            if l.len == 0 {
                v.push((now.place(plan, k, 0, false), now.place(plan, k, 0, true), true));
            }
            v.extend(of.iter().map(|x| (now.place(plan, k, x.0 as usize, false), now.place(plan, k, (x.1 as usize).min(l.len), true), x.1 as usize >= l.len)));
        }
        let mut new: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();
        for (a, b, open) in v {
            for k in starts.partition_point(|x| *x <= a) - 1..starts.partition_point(|x| *x <= b) {
                let end = starts.get(k + 1).map_or(now.text.len(), |x| x - PARAGRAPH.len_utf8());
                let own = new.entry(ids[k]).or_default();
                let (from, to) = (a.max(starts[k]) - starts[k], b.min(end) - starts[k]);
                if from < to {
                    join(own, from as u32, if b > end || b == end && open { u32::MAX } else { to as u32 });
                }
            }
        }
        for (p, v) in new {
            self.set_within(p, v);
        }
    }
    /// The paragraphs of a group once replaced what there is in them, and where a place of one of
    /// them is now.
    fn changed_lines(&mut self, s: &Story, plan: &Plan, g: Range<usize>, looked: &HashMap<usize, Vec<(usize, usize, String)>>, look: &find_format::Look, at: Option<(usize, usize)>) -> R<(Vec<Child>, Option<TextPos>)> {
        let (from, to) = (s.lines[g.start].at, s.lines[g.end - 1].at);
        let path = self.path(s.parent).ok_or("el documento está dañado")?;
        let old: Vec<Child> = self.root(s.parent).at_path(&path).and_then(|x| x.children.get(from..=to)).ok_or("el documento está dañado")?.to_vec();
        let mut o: Vec<Child> = vec![];
        let mut end = None;
        // How long the last one is.
        let mut long = 0;
        let mut k = g.start;
        for h in old {
            let Child::E(mut x) = h else { continue };
            let joined = k > g.start && plan.joined[k - 1];
            if !x.is("p") {
                match o.last_mut() {
                    Some(Child::E(a)) if joined && a.is("p") && !self.doc.track_changes => a.children.push(Child::E(x)),
                    _ => o.push(Child::E(x)),
                }
                continue;
            }
            let mut f = self.fonts(x.id);
            if let Some(v) = looked.get(&k) {
                self.put_look(&mut x, &mut f, v, look);
            }
            let (parts, cursor) = self.changed_line(x, f, &plan.changes[k], at.filter(|q| q.0 == k).map(|q| q.1));
            end = cursor.or(end);
            k += 1;
            for (i, (b, len)) in parts.into_iter().enumerate() {
                self.touched.insert(b.id);
                if i > 0 || !joined {
                    long = len;
                    o.push(Child::E(b));
                    continue;
                }
                // The one before it, though there may be something loose between them.
                let Some(at) = o.iter().rposition(|h| matches!(h, Child::E(a) if a.is("p"))) else { continue };
                let Child::E(a) = o.remove(at) else { continue };
                let (first, second) = (a.id, b.id);
                let v = self.join_lines(a, b);
                let [Child::E(one)] = &v[..] else {
                    long = len;
                    let after = o.split_off(at);
                    let mut v = v.into_iter();
                    o.extend(v.next());
                    o.extend(after);
                    o.extend(v);
                    continue;
                };
                if let Some(q) = &mut end {
                    if q.p == second && one.id == first {
                        *q = TextPos { p: first, i: q.i + long };
                    } else if q.p == first && one.id == second {
                        *q = TextPos { p: second, i: 0 };
                    }
                }
                long = if one.id == first { long + len } else { len };
                o.splice(at..at, v);
            }
        }
        Ok((o, end))
    }
    /// Two paragraphs without what was between them. What is left is as the first one, unless there
    /// is nothing in it.
    fn join_lines(&mut self, mut a: Elem, mut b: Elem) -> Vec<Child> {
        if !self.doc.track_changes {
            if !resolve::is_empty(&a) || resolve::is_empty(&b) {
                self.join_at(&mut a, &mut b, false, false);
                return vec![Child::E(a)];
            }
            let at = after_ppr(&b);
            b.children.splice(at..at, a.children.into_iter().filter(|h| !matches!(h, Child::E(x) if x.is("pPr"))));
            return vec![Child::E(b)];
        }
        let own = a.child("pPr").and_then(|x| x.child("rPr")).and_then(|x| x.child("ins")).is_some_and(|x| self.is_own(x));
        if own && is_bare(&a) {
            return vec![Child::E(b)];
        }
        if own {
            self.join_new(&mut a, &mut b);
            return vec![Child::E(a)];
        }
        if is_bare(&b) && !is_bare(&a) && self.is_new(&b) {
            return vec![Child::E(a)];
        }
        self.mark_paragraph(&mut a, "del");
        vec![Child::E(a), Child::E(b)]
    }
    /// A paragraph once replaced what there is in it, in as many as are needed and with how long each
    /// one is; and where a place of it is now.
    fn changed_line(&mut self, mut x: Elem, mut f: Vec<Font>, v: &[Change], at: Option<usize>) -> (Vec<(Elem, u32)>, Option<TextPos>) {
        let empty = anchors::empty_anchors(&x);
        let tracks = self.doc.track_changes;
        let mut o: Vec<(Elem, u32)> = vec![];
        let mut end = at.map(|i| TextPos { p: x.id, i: i as u32 });
        // If some change has moved it already: those before it only move it more.
        let mut placed = false;
        let mut long = len(&f) as i64;
        // Back to front: the places before it are the same.
        for c in v.iter().rev() {
            let (a, b) = (c.a as u32, c.b as u32);
            let mut parts = c.by.split(PARAGRAPH);
            let first = parts.next().unwrap_or_default();
            let rest: Vec<&str> = parts.collect();
            let within = !placed && end.is_some_and(|q| q.i >= a && q.i <= b);
            let moves = end.filter(|q| q.p == x.id && (placed || q.i >= a));
            placed |= moves.is_some();
            if !rest.is_empty() {
                let look = format_at(&x, &f, if a < b { a + 1 } else { a });
                let whole = long;
                if b > 0 && b < len(&f) {
                    isolate(&mut self.tree, &mut x, &mut f, b);
                }
                let right = self.split_at_pos(&mut x, &f, b);
                let mut at = 0;
                f.retain(|x| {
                    at += x.len;
                    at <= b
                });
                long = b as i64;
                let bare = right.child("pPr").cloned();
                let mut new = vec![(right, whole - b as i64)];
                for _ in 1..rest.len() {
                    let mut p = self.e("p", &[]);
                    if let Some(q) = &bare {
                        let mut q = self.tree.copy(q);
                        q.remove("sectPr");
                        changes::drop_marks(&mut q);
                        p.children.push(Child::E(q));
                    }
                    new.insert(0, (p, 0));
                }
                let count = new.len();
                for (i, ((p, n), t)) in new.iter_mut().zip(&rest).enumerate() {
                    if !t.is_empty() {
                        let r = self.pasted_run(t, look.as_ref());
                        p.children.insert(after_ppr(p), Child::E(r));
                        *n += t.len() as i64;
                    }
                    if tracks && i + 1 < count {
                        self.mark_paragraph(p, "ins");
                    }
                    if i + 1 == count {
                        end = moves.map(|q| TextPos { p: p.id, i: t.len() as u32 + if within { 0 } else { q.i - b } }).or(end);
                    }
                }
                o.extend(new.into_iter().rev().map(|(p, n)| (p, n.max(0) as u32)));
            }
            let (gone, at) = if !first.is_empty() {
                self.replace_in(&mut x, &f, a, b, first)
            } else if tracks {
                (self.strike_at(&mut x, &mut f.clone(), a, b), b)
            } else {
                delete_in(&mut x, &f, a, b);
                (b - a, b)
            };
            if let Some(q) = moves.filter(|_| rest.is_empty()) {
                let i = if !within {
                    q.i + first.len() as u32 - gone.min(q.i)
                } else if first.is_empty() {
                    at - gone.min(at)
                } else {
                    at + first.len() as u32
                };
                end = Some(TextPos { p: x.id, i });
            }
            long += first.len() as i64 - gone as i64;
            if tracks && !rest.is_empty() {
                self.mark_paragraph(&mut x, "ins");
            }
        }
        anchors::drop_emptied(&mut x, &empty);
        o.push((x, long.max(0) as u32));
        o.reverse();
        (o, end)
    }
}

#[cfg(test)]
#[path = "find_lines_tests.rs"]
mod tests;
