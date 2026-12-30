//! Track changes: record what is typed and deleted, and accept or reject it.
use super::*;
use crate::compare::{controls, table_cells};
use crate::compare::resolve::{self, deletes, mark_deleted, undelete};
pub(super) use crate::compare::resolve::is_wrapper as is_rev;

/// The innermost change an element of the paragraph is in.
pub(super) fn rev_of(p: &Elem, id: u32) -> Option<&Elem> {
    #[cfg(test)]
    many::WALKS.set(many::WALKS.get() + p.children.len());
    let c = p.path(id)?;
    (1..c.len()).rev().filter_map(|k| p.at_path(&c[..k])).find(|e| is_rev(e))
}

/// Current date and time as Word stores and shows them: local time, although it ends in Z.
pub fn now() -> String {
    format!("{}Z", ooxml::when::local_now())
}

/// What a change holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Blank {
    /// Inserted, deleted or moved text: the element that wraps it.
    Wrapper(u32),
    /// Changed format of a run.
    Format(u32),
    /// Inserted or deleted paragraph mark.
    Mark,
    /// Paragraph inserted or deleted whole, with its mark.
    Whole,
    /// Inserted or deleted table row, with all it holds.
    Row(u32),
    /// The inserted or deleted cells of a column: the first of them.
    Column(u32),
    /// Changed properties of a table, its rows and its cells.
    Table(u32),
    /// Changed paragraph format.
    Paragraph,
}

/// What goes before `trackRevisions` in the settings.
const BEFORE_TRACK_REVISIONS: &[&str] = &[
    "writeProtection", "view", "zoom", "removePersonalInformation", "removeDateAndTime", "doNotDisplayPageBoundaries", "displayBackgroundShape", "printPostScriptOverText",
    "printFractionalCharacterWidth", "printFormsData", "embedTrueTypeFonts", "embedSystemFonts", "saveSubsetFonts", "saveFormsData", "mirrorMargins", "alignBordersAndEdges",
    "bordersDoNotSurroundHeader", "bordersDoNotSurroundFooter", "gutterAtTop", "hideSpellingErrors", "hideGrammaticalErrors", "activeWritingStyle", "proofState", "formsDesign",
    "attachedTemplate", "linkStyles", "stylePaneFormatFilter", "stylePaneSortMethod", "documentType", "mailMerge", "revisionView", "trackRevisions",
];

/// Of the properties of a paragraph, the changes of its mark.
pub(super) fn marks_of(q: Option<&Elem>) -> Vec<Child> {
    q.and_then(|q| q.child("rPr")).into_iter().flat_map(|r| r.elems()).filter(|m| is_rev(m)).cloned().map(Child::E).collect()
}

/// Without saying that a paragraph mark was inserted or deleted.
pub(super) fn drop_marks(q: &mut Elem) {
    if let Some(r) = q.child_mut("rPr").filter(|r| r.elems().any(is_rev)) {
        r.children.retain(|h| !matches!(h, Child::E(m) if is_rev(m)));
        if r.children.is_empty() {
            q.remove("rPr");
        }
    }
}

impl Editor {
    /// Saves in the settings whether changes are tracked, so other programs keep doing it.
    pub(super) fn save_tracking(&mut self) {
        let wants = self.doc.track_changes;
        let has = self.part_of("settings").and_then(|p| self.q.xml(&p).ok()).and_then(|n| n.child("trackRevisions").map(|x| x.active())).unwrap_or(false);
        if wants == has || self.forms_only {
            return;
        }
        let is_blank = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:settings xmlns:w=\"{W}\"/>");
        let Ok((part, mut a)) = self.read_part("settings", "settings", &is_blank) else { return };
        a.root.remove("trackRevisions");
        if wants {
            let pre = a.root.prefix().to_string();
            let e = a.new(&format!("{pre}:trackRevisions"));
            insert(&mut a.root, e, BEFORE_TRACK_REVISIONS);
        }
        self.q.set(&part, a.write());
    }
    /// New identifier for a change or a comment, not repeating any in the document.
    pub(super) fn annotation_id(&mut self) -> String {
        if self.next_rev == 0 {
            let mut m = 0u64;
            let mut inspect = |e: &Elem| {
                e.walk(&mut |x| {
                    if matches!(x.local(), "ins" | "del" | "moveFrom" | "moveTo" | "comment" | "commentRangeStart" | "bookmarkStart" | "footnote" | "endnote") || x.local().ends_with("Change") {
                        m = m.max(x.attr("id").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0).min(1 << 40));
                    }
                })
            };
            inspect(&self.tree.root);
            self.others.iter().for_each(|p| inspect(&p.tree.root));
            self.next_rev = m + 1;
        }
        self.next_rev += 1;
        (self.next_rev - 1).to_string()
    }
    pub(super) fn rev_mark(&mut self, kind: &str) -> Elem {
        let id = self.annotation_id();
        let author = self.author.clone();
        self.e(kind, &[("id", &id), ("author", &author), ("date", &now())])
    }
    /// What cannot be rejected later is said.
    pub(super) fn not_recorded(&mut self) {
        self.unrecorded |= self.doc.track_changes;
    }
    pub(super) fn is_own(&self, e: &Elem) -> bool {
        e.attr("author").as_deref() == Some(self.author.as_str()) && (self.own_from == 0 || e.attr("id").and_then(|v| v.parse::<u64>().ok()).is_some_and(|n| n >= self.own_from))
    }
    /// From now on only what is changed from now on is of the author, and not what was already there with the same name.
    pub fn own_from_now(&mut self) {
        self.own_from = self.annotation_id().parse().unwrap_or(u64::MAX);
    }

    /// Types outside other people's changes; if `tracks`, as inserted by the author.
    /// `how` is the format it will have, otherwise that of the position. With `inside`, in the same
    /// link, control or field as what is on its left, though it ends there. Returns where it is.
    pub(super) fn insert_tracked(&mut self, p: &mut Elem, f: &[Font], i: u32, s: &str, tracks: bool, how: Look, inside: bool) -> u32 {
        if s.is_empty() {
            return i;
        }
        open_at(p, f, i);
        // What is typed next goes into what is already inserted.
        if tracks && how.is_none() && !s.contains(['\t', '\n', '\u{b}', '\u{c}']) {
            let left = runs(f).find(|(a, x)| i > *a && i <= a + x.len && x.id != 0 && x.text && !x.deleted);
            // But not into the result of a field that ends there: it is lost when it is worked out again.
            // Nor into a link: what follows it is not of it.
            let left = left.filter(|_| !matches!(border(p, f, i), Some((_, Cut::After))) && !leaves_link(p, f, i));
            // Nor into a comment that ends there.
            let left = left.filter(|(a, x)| i < a + x.len || comment_after(p, x.id).is_none());
            if let Some((a, x)) = left {
                if rev_of(p, x.id).is_some_and(|r| r.is("ins") && self.is_own(r)) && alternate(p, x.id).is_none() {
                    if let Some(t) = p.find_mut(x.id) {
                        let mut v = t.text();
                        v.insert_str((i - a) as usize, s);
                        set_t(t, &v);
                        return i;
                    }
                }
            }
        }
        let rpr = how.unwrap_or_else(|| links::format_typed(p, f, i));
        let mut fresh = self.run(s, rpr.as_ref());
        if tracks {
            let mut w = self.rev_mark("ins");
            w.children.push(Child::E(fresh));
            fresh = w;
        }
        self.put_outside(p, f, i, fresh, inside)
    }
    /// Puts some new elements at a position between two runs: with the changes tracked, as inserted
    /// by the author. Returns where they are.
    pub(super) fn put_new(&mut self, p: &mut Elem, f: &mut Vec<Font>, i: u32, mut v: Vec<Elem>) -> u32 {
        if self.put_in_zone(p, f, i, &mut v) {
            return i;
        }
        // In a box to tick, or in a field with a value, there is no place for them.
        if let Some((parent, k, at)) = super::forms::beside_value(p, f, i) {
            let v = if self.doc.track_changes { vec![self.as_inserted(v)] } else { v };
            if let Some(x) = p.at_path_mut(&parent) {
                x.children.splice(k..k, v.into_iter().map(Child::E));
            }
            return at;
        }
        if !self.doc.track_changes {
            // Neither in the link that ends there nor in the one the paragraph begins with.
            let edge = if leaves_link(p, f, i) { runs(f).find(|(a, x)| i > *a && i == a + x.len) } else { None };
            let first = runs(f).find(|(_, x)| x.len > 0 && x.id != 0).filter(|(a, x)| i == 0 && *a == 0 && in_link(p, x.id));
            let k = match (edge, first) {
                (Some((_, x)), _) => p.path(x.id).map_or(p.children.len(), |c| c[0] + 1),
                (_, Some((_, x))) => p.path(x.id).map_or(0, |c| c[0]),
                _ => {
                    super::comments::put_at(&mut self.tree, p, f, i, v);
                    return i;
                }
            };
            p.children.splice(k..k, v.into_iter().map(Child::E));
            return i;
        }
        open_at(p, f, i);
        let w = self.as_inserted(v);
        self.put_outside(p, f, i, w, false)
    }
    /// The field struck out whole that an element is in the result of: where its end is, and up to
    /// where it takes in the text.
    fn struck_field(&self, p: &Elem, f: &[Font], e: &Elem) -> Option<(Vec<usize>, u32)> {
        let v = fields(p);
        let c = v.iter().find(|c| !c.simple && c.begin.is_some() && Some(e.id) != c.end && (c.inside.contains(&e.id) || e.elems().any(|y| c.inside.contains(&y.id))))?;
        let struck = |id: u32| p.path(id).is_some_and(|t| (1..t.len()).any(|k| p.at_path(&t[..k]).is_some_and(|e| e.is("del"))));
        let end = c.end.filter(|id| struck(*id)).and_then(|id| p.path(id))?;
        if !struck(c.begin?) {
            return None;
        }
        let after = runs(f).filter(|(_, x)| c.inside.contains(&x.id)).map(|(a, x)| a + x.len).max().unwrap_or(0);
        Some((end, after))
    }
    pub(super) fn as_inserted(&mut self, v: Vec<Elem>) -> Elem {
        let mut w = self.rev_mark("ins");
        w.children = v.into_iter().map(Child::E).collect();
        w
    }
    /// Puts an element at a position, outside the changes that are there: these are cut in two.
    /// Returns where it is: after a link of which what follows is struck out, after that too.
    pub(super) fn put_outside(&mut self, p: &mut Elem, f: &[Font], i: u32, fresh: Elem, inside: bool) -> u32 {
        // Before the number of a note, which is not of the text.
        if i == 0 && f.iter().find(|x| x.len > 0).is_some_and(|x| x.id == 0) {
            p.children.insert(after_ppr(p), Child::E(fresh));
            return 0;
        }
        let edge = if inside { None } else { border(p, f, i) };
        let leaves = !inside && edge.is_none() && leaves_link(p, f, i);
        // Its first letter is there, and not a field struck out that takes no room any more.
        let left = if inside { runs(f).find(|(a, x)| x.id != 0 && i > *a && i == a + x.len).and_then(|(_, x)| path(p, x.id)) } else { None };
        // After a comment that ends there, and not in it.
        let past = |(c, m): (Vec<usize>, Cut)| match m {
            Cut::After if !inside => match after_comment(p, &c[..c.len().saturating_sub(1)]) {
                Some(c) => (c, m),
                None => (c, m),
            },
            _ => (c, m),
        };
        let Some((mut c, mut m)) = left.map(|c| (c, Cut::After)).or(edge).or_else(|| point(p, f, i)).map(past) else {
            let k = if i == 0 && !f.is_empty() { after_ppr(p) } else { p.children.len() };
            p.children.insert(k, Child::E(fresh));
            return i;
        };
        let mut at = i;
        // Not inside a field that shows a single thing, as a page number, nor after a link in it.
        let whole = |e: &Elem| e.is("fldSimple") && !inside || e.is("hyperlink") && leaves;
        if let Some(k) = (1..c.len()).find(|k| p.at_path(&c[..*k]).is_some_and(whole)) {
            c.truncate(k);
            m = if matches!(m, Cut::Before) { m } else { Cut::After };
            if let (Cut::After, Some(e)) = (m, p.at_path(&c)) {
                let mut ids = HashSet::new();
                e.walk(&mut |x| {
                    ids.insert(x.id);
                });
                at = runs(f).filter(|(_, x)| ids.contains(&x.id)).map(|(a, x)| a + x.len).fold(at, u32::max);
            }
        }
        // Nor inside one that is struck out whole: rejecting would leave it in its result.
        if (1..c.len()).any(|k| p.at_path(&c[..k]).is_some_and(|e| e.is("del"))) {
            if let Some((end, after)) = p.at_path(&c).and_then(|e| self.struck_field(p, f, e)) {
                (c, m) = (end, Cut::After);
                at = at.max(after);
            }
        }
        // Between two elements, and in no change: there it goes.
        if !(1..c.len()).any(|k| p.at_path(&c[..k]).is_some_and(|e| is_rev(e) || e.is("r"))) {
            let Some((k, parent)) = c.split_last() else { return at };
            if let Some(x) = p.at_path_mut(parent) {
                x.children.insert(k + matches!(m, Cut::After) as usize, Child::E(fresh));
            }
            return at;
        }
        // It is cut at the outermost change it is in, so it ends up outside it.
        let r = c.len() - 1;
        let k = (1..r).find(|k| p.at_path(&c[..*k]).is_some_and(is_rev)).unwrap_or(r);
        if k == 0 {
            return at;
        }
        let parent = c[..k - 1].to_vec();
        let Some(e) = p.at_path_mut(&c[..k]) else { return at };
        let n = cut(&mut self.tree, e, &c[k..], m);
        let excess = stub(e);
        let Some(x) = p.at_path_mut(&parent) else { return at };
        let mut pos = c[k - 1];
        if excess {
            x.children.remove(pos);
        } else {
            pos += 1;
        }
        if !stub(&n) {
            x.children.insert(pos, Child::E(n));
        }
        x.children.insert(pos, Child::E(fresh));
        at
    }

    /// What to strike out for an equation, which is in no run: itself, or the paragraph of equations
    /// it is in if all of them go. In there one alone cannot be struck out: it stays, and it is said.
    /// `all` keeps what was found of each of those paragraphs, which may have thousands.
    fn whole_equation(&mut self, p: &Elem, f: &[Font], id: u32, (a, b): (u32, u32), all: &mut HashMap<u32, bool>) -> Option<u32> {
        let c = p.path(id)?;
        p.at_path(&c).filter(|e| e.is("oMath"))?;
        let Some(m) = c.split_last().and_then(|(_, c)| p.at_path(c)).filter(|m| m.is("oMathPara")) else { return Some(id) };
        let whole = *all.entry(m.id).or_insert_with(|| {
            let its: HashSet<u32> = m.elems().map(|e| e.id).collect();
            runs(f).all(|(i, x)| i >= a && i + x.len <= b || x.id == 0 || !its.contains(&x.id))
        });
        if whole {
            return Some(m.id);
        }
        self.unrecorded = true;
        None
    }
    /// Marks a stretch of a single paragraph as deleted; what the author inserted is really removed.
    /// Returns how many bytes are no longer in the text and keeps `f` up to date.
    pub(super) fn strike_at(&mut self, p: &mut Elem, f: &mut Vec<Font>, a: u32, b: u32) -> u32 {
        self.strike_part(p, f, a, b, Taken::Between)
    }
    /// The same, with the marks for the indexes that this part of a selection takes.
    fn strike_part(&mut self, p: &mut Elem, f: &mut Vec<Font>, a: u32, b: u32, what: Taken) -> u32 {
        if a >= b {
            return 0;
        }
        let mut hidden = hidden_marks::found(p, f, (a, b), what, true);
        if hidden.iter().any(|h| h.0) {
            self.open_fields(p, Some(&hidden.iter().filter(|h| h.0).flat_map(|h| h.1.iter().copied()).collect()));
            hidden = hidden_marks::found(p, f, (a, b), what, true);
        }
        isolate(&mut self.tree, p, f, a);
        isolate(&mut self.tree, p, f, b);
        let mut run_ids: Vec<u32> = vec![];
        let mut known = HashSet::new();
        // A short stretch is found sooner than all of them.
        let homes = if b - a > 200 { Some(many::Homes::of(p)) } else { None };
        let mut paragraphs = HashMap::new();
        for (begin, x) in runs(f) {
            if x.id == 0 || x.deleted || x.len == 0 || begin < a || begin + x.len > b {
                continue;
            }
            let mut v = homes.as_ref().map_or_else(|| runs_of(p, &x), |h| h.runs_of(&x));
            if v.is_empty() && !x.text {
                v.extend(self.whole_equation(p, f, x.id, (a, b), &mut paragraphs));
            }
            for r in v {
                if known.insert(r) {
                    run_ids.push(r);
                }
            }
        }
        // A field of which nothing stays goes whole, with its instruction.
        let mut v = fields(p);
        if v.iter().any(|c| c.simple) {
            let whole = |c: &&Field| {
                let mut left = runs(f).filter(|(_, x)| x.len > 0 && !x.deleted && c.inside.contains(&x.id)).map(|(i, x)| i >= a && i + x.len <= b).peekable();
                c.simple && left.peek().is_some() && left.all(|x| x)
            };
            let which: HashSet<u32> = v.iter().filter(whole).filter_map(|c| c.begin).collect();
            if !which.is_empty() {
                self.open_fields(p, Some(&which));
                v = fields(p);
            }
        }
        if v.iter().any(|c| !c.simple) {
            // Of each piece not deleted before, if it goes now.
            let goes: HashMap<u32, bool> = runs(f).filter(|(_, x)| x.len > 0 && !x.deleted).map(|(i, x)| (x.id, i >= a && i + x.len <= b)).fold(HashMap::new(), |mut m, (id, goes)| {
                *m.entry(id).or_insert(true) &= goes;
                m
            });
            let mut marks: HashSet<u32> = hidden.iter().flat_map(|h| h.1.iter().copied()).collect();
            for c in v.iter().filter(|c| !c.simple && c.begin.is_some() && c.end.is_some()) {
                let mut left = c.inside.iter().filter_map(|id| goes.get(id)).peekable();
                if left.peek().is_some() && left.all(|x| *x) {
                    marks.extend(c.marks.iter().copied());
                }
            }
            if !marks.is_empty() {
                run_ids.clear();
                p.walk(&mut |x| if x.is("r") && (known.contains(&x.id) || x.elems().any(|y| marks.contains(&y.id))) {
                    run_ids.push(x.id);
                });
            }
        }
        let mut removed = 0;
        let mut near = 0;
        let mut pieces: HashMap<u32, Vec<usize>> = HashMap::new();
        for (k, x) in f.iter().enumerate() {
            pieces.entry(x.id).or_default().push(k);
        }
        let mut gone = HashSet::new();
        for r in run_ids {
            let Some(c) = many::path_near(p, r, &mut near) else { continue };
            let Some(t) = p.at_path(&c) else { continue };
            let mut inside = vec![];
            t.walk(&mut |y| inside.extend(pieces.get(&y.id).into_iter().flatten().copied().filter(|k| !gone.contains(k))));
            let change = (1..c.len()).rev().filter_map(|k| p.at_path(&c[..k])).find(|e| is_rev(e));
            if change.is_some_and(|v| matches!(v.local(), "ins" | "moveTo") && self.is_own(v)) {
                // Only in the child where it is.
                let top = c[0];
                if let Some(Child::E(y)) = p.children.get_mut(top) {
                    if y.id == r || remove(y, r) && stub(y) {
                        p.children.remove(top);
                    }
                }
                removed += inside.iter().map(|k| f[*k].len).sum::<u32>();
                gone.extend(inside);
                continue;
            }
            // Of what is struck out, only the text, the tabs, the pictures and the equations are seen.
            // Also those of an alternative, as Word writes its shapes.
            let others = t.elems().filter(|y| y.is("AlternateContent")).flat_map(Elem::elems).flat_map(Elem::elems);
            let mut seen: HashSet<u32> = t.elems().chain(others).filter(|y| matches!(y.local(), "t" | "tab" | "drawing" | "pict" | "object" | "oMath")).map(|y| y.id).collect();
            seen.extend(t.is("oMath").then_some(t.id));
            for k in inside.iter().copied() {
                let x = &mut f[k];
                x.deleted = true;
                if !seen.contains(&x.id) || !x.text && t.find(x.id).is_some_and(|y| y.is("t")) {
                    removed += std::mem::take(&mut x.len);
                }
            }
            let (k, rest) = c.split_last().unwrap_or((&0, &[]));
            let k = *k;
            let before = k.checked_sub(1).and_then(|j| p.at_path(rest)?.children.get(j)).is_some_and(|h| matches!(h, Child::E(e) if e.is("del") && self.is_own(e)));
            let after = p.at_path(rest).and_then(|x| x.children.get(k + 1)).is_some_and(|h| matches!(h, Child::E(e) if e.is("del") && self.is_own(e)));
            let w = if before || after { None } else { Some(self.rev_mark("del")) };
            let Some(x) = p.at_path_mut(rest) else { continue };
            let Child::E(mut t) = x.children.remove(k) else { continue };
            mark_deleted(&mut t);
            // The format of what goes does not matter any more, and LibreOffice does not delete what
            // has its format changed too.
            if t.child("rPr").and_then(|q| q.child("rPrChange")).is_some_and(|m| self.is_own(m)) {
                resolve_format(&mut t, "rPr", false);
                if t.child("rPr").is_some_and(|q| q.children.is_empty()) {
                    t.remove("rPr");
                }
            }
            // The text it is joined to, if it is.
            let mut joined = None;
            match (before, after, w) {
                (true, _, _) => {
                    if let Some(Child::E(d)) = x.children.get_mut(k - 1) {
                        joined = d.children.last_mut().and_then(|u| if let Child::E(u) = u { merge_runs(u, &t, false) } else { None });
                        if joined.is_none() {
                            d.children.push(Child::E(t));
                        }
                    }
                }
                (_, true, _) => {
                    if let Some(Child::E(d)) = x.children.get_mut(k) {
                        let j = d.children.iter().position(|h| matches!(h, Child::E(e) if e.is("r"))).unwrap_or(d.children.len());
                        joined = d.children.get_mut(j).and_then(|u| if let Child::E(u) = u { merge_runs(u, &t, true) } else { None });
                        if joined.is_none() {
                            d.children.insert(j, Child::E(t));
                        }
                    }
                }
                (_, _, Some(mut w)) => {
                    w.children.push(Child::E(t));
                    x.children.insert(k, Child::E(w));
                }
                _ => {}
            }
            // Its piece is part of that one's: what is written beside it is looked for there.
            let Some(id) = joined else { continue };
            let beside = |f: &[Font], j: usize, k: usize| f[j.min(k) + 1..j.max(k)].iter().all(|x| x.len == 0);
            for k in inside {
                match pieces.get(&id).and_then(|v| v.iter().find(|j| **j != k && !gone.contains(*j) && beside(f, **j, k))) {
                    Some(j) => {
                        f[*j].len += f[k].len;
                        gone.insert(k);
                    }
                    None => {
                        f[k].id = id;
                        pieces.entry(id).or_default().push(k);
                    }
                }
            }
        }
        if !gone.is_empty() {
            let mut k = 0;
            f.retain(|_| {
                k += 1;
                !gone.contains(&(k - 1))
            });
        }
        removed
    }
    /// Inserted or deleted paragraph mark.
    pub(super) fn mark_paragraph(&mut self, p: &mut Elem, kind: &str) {
        let w = self.rev_mark(kind);
        if p.child("pPr").is_none() {
            let pp = self.e("pPr", &[]);
            p.children.insert(0, Child::E(pp));
        }
        let rpr = self.e("rPr", &[]);
        let Some(pp) = p.child_mut("pPr") else { return };
        if pp.child("rPr").is_none() {
            insert(pp, rpr, PPR_ORDER);
        }
        if let Some(r) = pp.child_mut("rPr") {
            if deletes(&w) {
                // Whoever inserted it still did: rejecting all takes it away, as before. And it is
                // only deleted once.
                let k = r.children.iter().position(|h| !matches!(h, Child::E(m) if is_rev(m))).unwrap_or(r.children.len());
                if !r.elems().any(|m| is_rev(m) && deletes(m)) {
                    r.children.insert(k, Child::E(w));
                }
                return;
            }
            r.children.retain(|h| !matches!(h, Child::E(m) if is_rev(m)));
            r.children.insert(0, Child::E(w));
        }
    }
    fn mark_of(&self, p: u32) -> Option<&Elem> {
        resolve::mark_change(self.root(p).find(p)?)
    }
    pub(super) fn mark_is_deleted(&self, p: u32) -> bool {
        self.mark_of(p).is_some_and(deletes)
    }
    /// Marks what is pasted as inserted, with the marks of its paragraphs but, with `open`, the last
    /// one. The text that was deleted where it was copied is not.
    pub(super) fn mark_pasted(&mut self, v: &mut [Elem], open: bool) {
        let n = v.len();
        for (i, x) in v.iter_mut().enumerate() {
            tracked_blocks::join_cells(x);
            clear_changes(x);
            self.mark_block(x, !open || i + 1 < n);
        }
    }
    pub(super) fn mark_block(&mut self, x: &mut Elem, mark: bool) {
        match x.local() {
            "p" => {
                self.wrap_inserted(x);
                if mark {
                    self.mark_paragraph(x, "ins");
                }
            }
            "tbl" => {
                for r in x.elems_mut() {
                    if r.is("tr") {
                        self.mark_row(r);
                    } else if !matches!(r.local(), "tblPr" | "tblGrid") {
                        self.mark_cells(r);
                    }
                }
            }
            // An index, or a control that holds paragraphs.
            "sdt" => {
                if let Some(c) = x.child_mut("sdtContent") {
                    c.elems_mut().for_each(|y| self.mark_block(y, true));
                }
            }
            "customXml" => x.elems_mut().for_each(|y| self.mark_block(y, true)),
            _ => {}
        }
    }
    /// The text of an inserted table is inserted too: for LibreOffice the row alone is not enough.
    pub(super) fn mark_cells(&mut self, x: &mut Elem) {
        for e in x.elems_mut().filter(|e| !matches!(e.local(), "tblPr" | "trPr" | "tcPr" | "tblGrid" | "sdtPr")) {
            if e.is("p") {
                self.wrap_inserted(e);
                self.mark_paragraph(e, "ins");
            } else {
                self.mark_cells(e);
            }
        }
    }
    /// With its properties, if it had none.
    pub(super) fn row_properties(&mut self, r: &mut Elem) {
        if r.child("trPr").is_none() {
            let q = self.e("trPr", &[]);
            let k = r.children.iter().position(|h| !matches!(h, Child::E(e) if e.is("tblPrEx"))).unwrap_or(r.children.len());
            r.children.insert(k, Child::E(q));
        }
    }
    pub(super) fn pasted_run(&mut self, s: &str, rpr: Option<&Elem>) -> Elem {
        let r = self.run(s, rpr);
        if !self.doc.track_changes {
            return r;
        }
        let mut w = self.rev_mark("ins");
        w.children.push(Child::E(r));
        w
    }
    /// The simple fields, with their instruction in runs of its own: a change can only hold runs, and
    /// around the result alone the field would be left there without it.
    fn open_fields(&mut self, x: &mut Elem, which: Option<&HashSet<u32>>) {
        let mut k = 0;
        while k < x.children.len() {
            if let Child::E(h) = &mut x.children[k] {
                if which.is_some() && matches!(h.local(), "hyperlink" | "smartTag" | "sdt" | "sdtContent" | "customXml") {
                    self.open_fields(h, which);
                }
            }
            let simple = matches!(&x.children[k], Child::E(f) if f.is("fldSimple") && which.is_none_or(|v| v.contains(&f.id)) && f.elems().all(|r| r.is("r")));
            let instr = if let (true, Child::E(f)) = (simple, &x.children[k]) { f.attr("instr") } else { None };
            let Some(instr) = instr else {
                k += 1;
                continue;
            };
            let Child::E(f) = x.children.remove(k) else { continue };
            let look = f.elems().find_map(|r| r.child("rPr")).cloned();
            let run = |e: &mut Self, c: Elem| {
                let mut r = e.e("r", &[]);
                r.children.extend(look.as_ref().map(|q| Child::E(e.tree.copy(q))));
                r.children.push(Child::E(c));
                Child::E(r)
            };
            let mark = |e: &mut Self, kind: &str| e.e("fldChar", &[("fldCharType", kind)]);
            let mut i = self.e("instrText", &[]);
            i.set_attr("xml:space", "preserve");
            i.children.push(Child::T(instr.as_str().into()));
            let (a, b, c) = (mark(self, "begin"), mark(self, "separate"), mark(self, "end"));
            let mut v = vec![run(self, a), run(self, i), run(self, b)];
            v.extend(f.children);
            v.push(run(self, c));
            let n = v.len();
            x.children.splice(k..k, v);
            k += n;
        }
    }
    /// Each group of runs of a paragraph, or of a link of it, inside a change.
    pub(super) fn wrap_inserted(&mut self, x: &mut Elem) {
        let mut v: Vec<Child> = vec![];
        self.open_fields(x, None);
        for mut h in std::mem::take(&mut x.children) {
            match &mut h {
                Child::E(e) if e.is("r") => {
                    if let Some(Child::E(w)) = v.last_mut().filter(|w| matches!(w, Child::E(w) if w.is("ins"))) {
                        w.children.push(h);
                    } else {
                        let mut w = self.rev_mark("ins");
                        w.children.push(h);
                        v.push(Child::E(w));
                    }
                    continue;
                }
                Child::E(e) if matches!(e.local(), "hyperlink" | "smartTag" | "fldSimple" | "customXml" | "dir" | "bdo") => self.wrap_inserted(e),
                Child::E(e) if e.is("sdt") => {
                    if let Some(c) = e.child_mut("sdtContent") {
                        self.wrap_inserted(c);
                    }
                }
                _ => {}
            }
            v.push(h);
        }
        x.children = v;
    }
    /// The runs of a paragraph that this author has not just inserted.
    pub(super) fn not_own(&self, p: &Elem) -> HashSet<u32> {
        fn go(e: &Editor, x: &Elem, v: &mut HashSet<u32>) {
            for y in x.elems().filter(|y| !matches!(y.local(), "pPr" | "txbxContent") && !(y.is("ins") && e.is_own(y))) {
                if y.is("r") {
                    v.insert(y.id);
                }
                go(e, y, v);
            }
        }
        let mut v = HashSet::new();
        go(self, p, &mut v);
        v
    }
    /// A paragraph that this author has just inserted, with nothing in it that was there: its format
    /// is not a change.
    pub(super) fn is_new(&self, x: &Elem) -> bool {
        let own_mark = x.child("pPr").and_then(|q| q.child("rPr")).and_then(|r| r.child("ins")).is_some_and(|m| self.is_own(m));
        own_mark && self.not_own(x).is_empty()
    }
    /// The same of a paragraph, a table or a control.
    pub(super) fn is_all_new(&self, x: &Elem) -> bool {
        match x.local() {
            "p" => self.is_new(x),
            "tbl" => x.elems().filter(|r| !matches!(r.local(), "tblPr" | "tblGrid")).all(|r| self.is_own_row(r)),
            "sdt" => x.child("sdtContent").is_some_and(|c| c.elems().all(|y| self.is_all_new(y))),
            _ => true,
        }
    }
    /// Keeps in a `rPr` or a `pPr` how it was, as a tracked change, if it is another now.
    pub(super) fn note_format(&mut self, now: &mut Elem, mut old: Elem) {
        let kind = format!("{}Change", now.local());
        // One that is there already says how it was before any of them.
        if let Some(c) = old.child(&kind).cloned() {
            old.remove(&kind);
            if now.child(&kind).is_none() {
                now.children.push(Child::E(c));
            }
        }
        if now.child(&kind).is_some() || format!("{:?}", now.to_node()) == format!("{:?}", old.to_node()) {
            return;
        }
        for n in ["rPr", "sectPr", "ins", "del", "moveFrom", "moveTo", "cellIns", "cellDel"] {
            old.remove(n);
        }
        let mut c = self.rev_mark(&kind);
        c.children.push(Child::E(self.tree.copy(&old)));
        now.children.push(Child::E(c));
    }
    /// Gives a paragraph the format of another, keeping its mark and its section.
    pub(super) fn format_as(&mut self, p: u32, mut q: Elem) -> R<()> {
        let (pp, i, mut x) = self.place(p)?;
        let old = x.child("pPr").cloned();
        for n in ["rPr", "sectPr", "pPrChange"] {
            q.remove(n);
        }
        let mut q = self.tree.copy(&q);
        for n in ["rPr", "sectPr"] {
            if let Some(y) = old.as_ref().and_then(|o| o.child(n)) {
                insert(&mut q, y.clone(), PPR_ORDER);
            }
        }
        let old = old.unwrap_or_else(|| self.e("pPr", &[]));
        self.note_format(&mut q, old);
        x.remove("pPr");
        x.children.insert(0, Child::E(q));
        self.set_paragraph(pp, i, x);
        Ok(())
    }
    /// Joins to a paragraph whose mark this author had inserted the next one, whose mark stays.
    pub(super) fn join_new(&mut self, a: &mut Elem, b: &mut Elem) {
        // If all of it was new, how the paragraph was is told by the other.
        let old = self.is_new(a).then(|| b.child("pPr").cloned());
        take_mark(a, b);
        self.join_at(a, b, false, false);
        if let Some(old) = old {
            self.same_mark(a, old);
        }
    }
    /// The mark of a paragraph is the one it had, inserted or deleted by whom it was, though its
    /// format is that of what has been pasted; `old` were its properties.
    pub(super) fn same_mark(&mut self, x: &mut Elem, old: Option<Elem>) {
        if x.child("pPr").is_none() {
            let q = self.e("pPr", &[]);
            x.children.insert(0, Child::E(q));
        }
        let old = old.unwrap_or_else(|| self.e("pPr", &[]));
        let marks = marks_of(Some(&old));
        let whole = marks.iter().any(|m| matches!(m, Child::E(m) if m.is("ins") && self.is_own(m))) && self.not_own(x).is_empty();
        let Some(q) = x.child_mut("pPr") else { return };
        if let Some(r) = q.child_mut("rPr") {
            r.children.retain(|h| !matches!(h, Child::E(m) if is_rev(m)));
        }
        if !marks.is_empty() {
            self.rpr(q, PPR_ORDER);
            if let Some(r) = q.child_mut("rPr") {
                r.children.splice(0..0, marks);
            }
        }
        if self.doc.track_changes && !whole {
            self.note_format(q, old);
        }
    }
    /// Deletes a selection, leaving it marked as deleted. Returns where it begins and where it ends.
    pub(super) fn delete_tracked(&mut self, s: Selection) -> R<Selection> {
        let (mut a, b) = self.but_floats(self.reach(s));
        if a == b {
            return Ok((a, a));
        }
        // What is in a box anchored on the way goes with it, and is not of this text.
        let ps = self.not_boxed(self.spans((a, b)).into_iter().filter(|p| *p == a.p || *p == b.p || self.same_story(a.p, *p)).collect());
        let (pa, ia, _) = self.place(a.p)?;
        let (pb, ib, _) = self.place(b.p)?;
        let root = self.root(pa);
        let consecutive = pa == pb && root.find(pa).is_some_and(|x| x.children[ia..=ib].iter().all(|h| !matches!(h, Child::E(e) if !e.is("p"))));
        let mut v = vec![];
        let mut end = b;
        // Those that had nothing already, neither a bookmark nor the end of a section.
        let mut bare = HashSet::new();
        for p in &ps {
            let mut f = self.fonts(*p);
            let (d, h) = (if *p == a.p { a.i } else { 0 }, if *p == b.p { b.i } else { len(&f) });
            let (pp, i, mut e) = self.place(*p)?;
            if e.elems().all(|x| x.is("pPr") && x.child("sectPr").is_none()) {
                bare.insert(*p);
            }
            let empty = anchors::empty_anchors(&e);
            let removed = self.strike_part(&mut e, &mut f, d, h, Taken::of(*p, (a, b)));
            if removed > 0 {
                anchors::drop_emptied(&mut e, &empty);
            }
            if *p == b.p {
                end.i -= removed;
            }
            v.push((pp, i, e, len(&f)));
        }
        if !consecutive || v.len() < 2 {
            let blocks = if a.p == b.p { None } else { self.across(a, b) };
            let lengths = v.iter().map(|x| (x.2.id, x.3)).collect();
            // Between cells what is typed goes in the first one, as when they are not tracked.
            let end = if v.len() < 2 || blocks.is_some() { end } else { TextPos { p: a.p, i: v[0].3 } };
            for (pp, i, e, _) in v {
                self.set_paragraph(pp, i, e);
            }
            return Ok(match blocks {
                Some(k) => self.strike_blocks(k, lengths, (a, end)),
                None => (a, end),
            });
        }
        // The paragraph marks in between are left deleted; those the author added are removed.
        let lengths: Vec<u32> = v.iter().map(|x| x.3).collect();
        let mut es: Vec<Elem> = v.into_iter().map(|x| x.2).collect();
        for k in (0..es.len() - 1).rev() {
            let custom = es[k].child("pPr").and_then(|x| x.child("rPr")).and_then(|x| x.child("ins")).is_some_and(|x| self.is_own(x));
            // An empty one of the author's own just goes, and the one beside it stays as it was.
            let (this, next) = (es[k].id, es[k + 1].id);
            if custom && bare.contains(&this) {
                for t in [&mut a, &mut end] {
                    if t.p == this {
                        *t = TextPos { p: next, i: 0 };
                    }
                }
                es.remove(k);
                continue;
            }
            // But the end of a section that is deleted has to be struck out.
            let section = es[k].child("pPr").is_some_and(|q| q.child("sectPr").is_some());
            // With its mark struck out already, the one after it is what ends the line.
            let was = resolve::mark_change(&es[k]).is_some_and(deletes);
            if !custom && !section && !was && bare.contains(&next) && !bare.contains(&this) && self.is_new(&es[k + 1]) {
                for t in [&mut a, &mut end] {
                    if t.p == next {
                        *t = TextPos { p: this, i: lengths[k] };
                    }
                }
                es.remove(k + 1);
                continue;
            }
            if custom {
                if end.p == es[k + 1].id {
                    end = TextPos { p: es[k].id, i: end.i + lengths[k] };
                }
                let mut next = es.remove(k + 1);
                self.join_new(&mut es[k], &mut next);
            } else {
                self.mark_paragraph(&mut es[k], "del");
            }
        }
        es.iter().for_each(|e| {
            self.touched.insert(e.id);
        });
        self.subst(pa, ia, ib - ia + 1, es.into_iter().map(Child::E).collect());
        Ok((a, end))
    }

    // ---------- Accept and reject ----------

    /// Change at a position, looking to the left first.
    /// What is inserted in the middle of a deleted text goes after it, or it would be deleted too.
    pub(super) fn outside_deletion(&self, s: TextPos) -> TextPos {
        let f = self.fonts(s.p);
        let mut i = s.i;
        for (a, x) in runs(&f) {
            if x.deleted && a < i && i < a + x.len {
                i = a + x.len;
            }
        }
        TextPos { i, ..s }
    }
    /// There is a tracked change at the cursor.
    pub fn change_at(&self, s: TextPos) -> bool {
        self.doc.has_changes && self.blank_at(s).is_some()
    }
    fn blank_at(&self, s: TextPos) -> Option<Blank> {
        let e = self.root(s.p).find(s.p)?;
        let f = self.fonts(s.p);
        let around = self.changed_around(s.p);
        if let Some((b, _)) = around.whole {
            // What others changed in it, first.
            let own = self.paragraph(s.p).map_or(vec![], |p| Self::changes_in(p, e, table_changes::Around { whole: Some((b, false)), ..around }));
            return own.iter().find(|x| x.0.0.i < s.i && s.i <= x.0.1.i).or(own.iter().find(|x| x.0.0.i <= s.i && s.i <= x.0.1.i)).map(|x| x.1).or(Some(b));
        }
        if Self::changed_whole(e) {
            return Some(Blank::Whole);
        }
        let left = runs(&f).filter(|(a, x)| x.id != 0 && s.i > *a && s.i <= a + x.len).map(|x| x.1.id);
        let right = runs(&f).filter(|(a, x)| x.id != 0 && s.i >= *a && s.i < a + x.len).map(|x| x.1.id);
        for id in left.chain(right) {
            if let Some(r) = rev_of(e, id) {
                return Some(Blank::Wrapper(r.id));
            }
            let c = path(e, id)?;
            let r = e.at_path(&c[..c.len() - 1])?;
            if r.child("rPr").and_then(|x| x.child("rPrChange")).is_some() {
                return Some(Blank::Format(r.id));
            }
        }
        if let Some(x) = many::Marked::of(e, &f).unseen.iter().find(|x| x.1 == s.i) {
            return Some(Blank::Wrapper(x.0));
        }
        if s.i >= len(&f) && self.mark_of(s.p).is_some() {
            return Some(Blank::Mark);
        }
        if e.child("pPr").and_then(|x| x.child("pPrChange")).is_some() {
            return Some(Blank::Paragraph);
        }
        around.table.map(Blank::Table)
    }
    /// The paragraph and its mark are the same change.
    fn changed_whole(e: &Elem) -> bool {
        let Some(m) = resolve::mark_change(e) else { return false };
        let one = |x: &Elem| deletes(x) == deletes(m) && x.attr("author") == m.attr("author");
        // What somebody else deleted of what was inserted is a change of its own.
        let same = |x: &Elem| {
            let mut all = is_rev(x);
            x.walk(&mut |y| all &= !is_rev(y) || one(y));
            all
        };
        let holds = |x: &Elem| same(x) || matches!(x.local(), "pPr" | "bookmarkStart" | "bookmarkEnd" | "commentRangeStart" | "commentRangeEnd" | "proofErr") || matches!(x.local(), "hyperlink" | "fldSimple") && x.elems().all(same);
        e.elems().all(holds) && e.elems().any(|x| !x.is("pPr"))
    }
    /// What a change spans in its paragraph.
    fn scope(&self, p: u32, b: Blank) -> Selection {
        match self.root(p).find(p) {
            Some(e) => Self::scope_in(e, &self.fonts(p), b),
            None => (TextPos { p, i: 0 }, TextPos { p, i: 0 }),
        }
    }
    fn scope_in(e: &Elem, f: &[Font], b: Blank) -> Selection {
        let p = e.id;
        let end = len(f);
        let r = |id: u32| -> Option<(u32, u32)> {
            let e = e.find(id)?;
            let v: Vec<(u32, u32)> = runs(f).filter(|(_, x)| x.id != 0 && e.find(x.id).is_some()).map(|(a, x)| (a, a + x.len)).collect();
            Some((v.iter().map(|x| x.0).min()?, v.iter().map(|x| x.1).max()?))
        };
        let (a, b) = match b {
            Blank::Wrapper(id) | Blank::Format(id) => r(id).unwrap_or((0, 0)),
            Blank::Mark => (end, end),
            Blank::Paragraph | Blank::Whole | Blank::Row(_) | Blank::Column(_) | Blank::Table(_) => (0, end),
        };
        (TextPos { p, i: a }, TextPos { p, i: b })
    }
    /// The changes of a paragraph, in the order of its text, knowing what of a table it is in.
    pub(super) fn changes_in(para: &Paragraph, e: &Elem, around: table_changes::Around) -> Vec<(Selection, Blank)> {
        let all = |b: Blank| vec![(Self::scope_in(e, &para.fonts, b), b)];
        let mut v = around.table.map_or(vec![], |t| all(Blank::Table(t)));
        if let Some((b, first)) = around.whole {
            if first {
                v.extend(all(b));
            }
            // What was changed by others than who put it or took it.
            let other = |m: &Elem| (is_rev(m) || m.is("rPrChange") || m.is("pPrChange")) && !around.who.contains(&table_changes::who(Some(m)));
            // Those changes, and the runs with a format that they changed.
            let mut said = HashSet::new();
            let mut any = false;
            e.walk(&mut |x| {
                let is = other(x);
                any |= is;
                if is && is_rev(x) || x.is("r") && x.child("rPr").is_some_and(|q| q.elems().any(other)) {
                    said.insert(x.id);
                }
            });
            if any {
                v.extend(Self::changes_in(para, e, Default::default()).into_iter().filter(|(_, b)| match b {
                    Blank::Wrapper(id) | Blank::Format(id) => said.contains(id),
                    Blank::Paragraph => e.child("pPr").and_then(|q| q.child("pPrChange")).is_some_and(other),
                    Blank::Mark | Blank::Whole => resolve::mark_change(e).is_some_and(other),
                    _ => false,
                }));
            }
            return v;
        }
        if Self::changed_whole(e) {
            v.extend(all(Blank::Whole));
            return v;
        }
        if e.child("pPr").and_then(|x| x.child("pPrChange")).is_some() {
            v.push((Self::scope_in(e, &para.fonts, Blank::Paragraph), Blank::Paragraph));
        }
        if e.elems().any(resolve::has_changes) {
            let homes = many::Marked::of(e, &para.fonts);
            let mut seen = HashSet::new();
            for (_, x) in runs(&para.fonts).filter(|x| x.1.id != 0) {
                let Some((id, wrapper)) = homes.change(x.id).filter(|x| seen.insert(x.0)) else { continue };
                let b = if wrapper { Blank::Wrapper(id) } else { Blank::Format(id) };
                let (from, to) = homes.extent(id);
                v.push(((TextPos { p: e.id, i: from }, TextPos { p: e.id, i: to }), b));
            }
            // Each in its place, after those that begin there too.
            if !homes.unseen.is_empty() {
                v.extend(homes.unseen.into_iter().map(|(id, i)| ((TextPos { p: e.id, i }, TextPos { p: e.id, i }), Blank::Wrapper(id))));
                v.light_sort_by(|a, b| a.0.0.i.cmp(&b.0.0.i));
            }
        }
        if resolve::mark_change(e).is_some() {
            v.push((Self::scope_in(e, &para.fonts, Blank::Mark), Blank::Mark));
        }
        v
    }
    /// Next change from a position (or previous, with negative `d`), wrapping around at the end.
    pub fn next_change(&self, from: TextPos, d: i32) -> Option<Selection> {
        if !self.doc.has_changes {
            return None;
        }
        let k = *self.order.get(&from.p).unwrap_or(&0);
        let n = self.ids.len();
        // Looking closely at every paragraph of a long document would take seconds.
        let mut changed = HashMap::new();
        for r in std::iter::once(&self.tree.root).chain(self.others.iter().map(|p| &p.tree.root)) {
            change_list::each_changed(r, &mut |e, around| {
                changed.insert(e.id, (e, around));
            });
        }
        for step in 0..=n {
            let j = if d >= 0 { (k + step) % n } else { (k + n * 2 - step) % n };
            let p = self.ids[j];
            let (Some((e, around)), Some(para)) = (changed.get(&p), self.paragraph(p)) else { continue };
            let mut v = Self::changes_in(para, e, *around);
            if d < 0 {
                v.reverse();
            }
            let valid = |s: &Selection| match (step, d >= 0) {
                (0, true) => s.0.i > from.i || s.0.i == from.i && s.1.i > from.i,
                (0, false) => s.1.i < from.i,
                (x, _) if x == n => if d >= 0 { s.0.i <= from.i } else { s.1.i >= from.i },
                _ => true,
            };
            if let Some((s, _)) = v.into_iter().find(|(s, _)| valid(s)) {
                return Some(s);
            }
        }
        None
    }
    /// Whether there is a change where the cursor or the selection is: the one `decide` would take.
    pub fn in_change(&self, sel: Selection) -> bool {
        let (a, b) = self.normalized(sel);
        self.blank_at(b).or_else(|| self.blank_at(a)).is_some() || a != b && !self.changes_across(sel).is_empty()
    }
    /// The changes that a selection of more than one of them takes; none if it is just what one spans.
    fn changes_across(&self, sel: Selection) -> Vec<change_list::ListedChange> {
        let (a, b) = self.normalized(sel);
        if a == b || !self.doc.has_changes {
            return vec![];
        }
        let k = |x: TextPos| (self.order.get(&x.p).copied().unwrap_or(0), x.i);
        let (from, to) = (k(a), k(b));
        let mut v = self.list_changes();
        v.retain(|c| {
            let (x, y) = (k(c.sel.0), k(c.sel.1));
            self.same_story(c.sel.0.p, a.p) && if x == y { from <= x && x < to } else { x < to && y > from }
        });
        if v.iter().any(|c| c.sel == (a, b)) { vec![] } else { v }
    }
    /// Accepts or rejects the changes in the selection, the one at the position or, if there is none, the next one.
    /// Returns where it ends up.
    pub fn decide(&mut self, sel: Selection, accept: bool) -> R<Selection> {
        self.may_decide()?;
        let across = self.changes_across(sel);
        if across.len() > 1 {
            return self.resolve_changes(sel, &across, accept);
        }
        let s = self.normalized(sel).1;
        let (s, b) = match self.blank_at(s).or_else(|| self.blank_at(self.normalized(sel).0)) {
            Some(b) => (s, b),
            None => {
                let x = self.next_change(s, 1).ok_or("no hay cambios registrados")?;
                (x.1, self.blank_at(x.1).or_else(|| self.blank_at(x.0)).ok_or("no hay cambios registrados")?)
            }
        };
        let near = self.neighbor(s.p, 1).or_else(|| self.neighbor(s.p, -1));
        self.step(sel, false, |e| {
            e.keeping_captions(|e| e.resolve(s.p, b, accept))?;
            Ok((s, s))
        })?;
        let r = [Some(s.p), near].into_iter().flatten().map(|p| TextPos { p, i: 0 }).find(|x| self.exists(*x)).unwrap_or_else(|| self.start());
        // Stays at the place of the change, or at the next one.
        let a = TextPos { i: self.scope(s.p, b).0.i.min(self.len(s.p)), ..s };
        let a = if self.exists(a) { a } else { r };
        Ok(self.next_change(a, 1).filter(|x| x.0.p == a.p && x.0.i == a.i).unwrap_or((a, a)))
    }
    pub(super) fn resolve(&mut self, p: u32, b: Blank, accept: bool) -> R<()> {
        if let Blank::Row(r) = b {
            let t = self.root(r);
            let c = t.path(r).ok_or("no se encuentra la fila")?;
            let (Some(k), Some(whole)) = (c.last().copied(), t.at_path(&c[..c.len() - 1])) else { return Err("no se encuentra la fila".into()) };
            // Only this row of the table: with thousands of them, not a copy of all for each one.
            let was = whole.children[k].clone();
            let mut table = whole.childless();
            table.children.push(was.clone());
            let is_row = |h: &&Child| matches!(h, Child::E(x) if x.is("tr"));
            let next = whole.children[k + 1..].iter().find(is_row).filter(|_| matches!(&was, Child::E(x) if resolve::begins_merge(x))).cloned();
            let alone = next.is_none() && !whole.children[k + 1..].iter().chain(whole.children[..k].iter().rev()).any(|h| is_row(&h));
            if let Some(Child::E(r)) = table.children.first_mut() {
                // One that somebody inserted and is deleted is still inserted without that.
                let del = r.child("trPr").is_some_and(|q| q.elems().any(|m| is_rev(m) && deletes(m)));
                if accept == del {
                    table.children.clear();
                } else {
                    let by = table_changes::authors(r)[del as usize];
                    table_changes::settle_those(r, by, del);
                    r.children.retain(|h| !matches!(h, Child::E(q) if q.is("trPr") && q.children.is_empty()));
                }
            }
            if let (true, Child::E(was)) = (table.children.is_empty(), was) {
                if let Some(mut next) = next {
                    resolve::hand_over(&was, std::iter::once(&mut next));
                    if let Child::E(r) = next {
                        self.change_elem(r.id, Some(r));
                    }
                }
            }
            if table.children.is_empty() && alone {
                self.change_elem(table.id, None);
            } else {
                self.subst(table.id, k, 1, table.children);
            }
            return Ok(());
        }
        if let Blank::Column(_) | Blank::Table(_) = b {
            return self.resolve_in_table(b, accept);
        }
        let at = self.place(p)?;
        self.resolve_at(at, &[b], accept)
    }
    /// A change that is not a row, in a paragraph taken from its place; or several of its text and format.
    pub(super) fn resolve_at(&mut self, (pp, i, mut e): (u32, usize, Elem), these: &[Blank], accept: bool) -> R<()> {
        let Some(&b) = these.first() else { return Ok(()) };
        // What is on text that goes, goes with it; and what marks the text of a comment, with its sign.
        let signs = |e: &Elem| {
            let mut v = HashSet::new();
            e.walk(&mut |x| if x.is("commentReference") { v.extend(x.attr("id").map(|i| (false, i))) });
            v
        };
        let (empty, had) = (anchors::empty_anchors(&e), signs(&e));
        let mark = resolve::mark_change(&e).map(|m| m.childless());
        let swaps = controls::swaps(&e);
        let full = controls::full(&e);
        let merges = match b {
            Blank::Wrapper(_) | Blank::Format(_) | Blank::Paragraph => {
                let (mut wrappers, mut formats) = (HashSet::new(), HashSet::new());
                for b in these {
                    match b {
                        Blank::Wrapper(id) => drop(wrappers.insert(*id)),
                        Blank::Format(id) => drop(formats.insert(*id)),
                        Blank::Paragraph => resolve_format(&mut e, "pPr", accept),
                        _ => {}
                    }
                }
                if !formats.is_empty() {
                    e.walk_mut(&mut |r| if formats.contains(&r.id) { resolve_format(r, "rPr", accept) });
                }
                if !wrappers.is_empty() {
                    resolve_wrappers(&mut e, &wrappers, accept);
                }
                false
            }
            Blank::Row(_) | Blank::Column(_) | Blank::Table(_) => false,
            Blank::Mark | Blank::Whole => {
                if b == Blank::Whole {
                    let pp = e.child("pPr").cloned();
                    resolve::resolve(&mut e, accept);
                    // The format has its own change.
                    if let (Some(x), Some(pp)) = (e.child_mut("pPr"), pp) {
                        *x = pp;
                    }
                }
                let Some((id, del)) = resolve::mark_change(&e).map(|m| (m.id, deletes(m))) else { return Ok(()) };
                if let Some(r) = e.child_mut("pPr").and_then(|x| x.child_mut("rPr")) {
                    // One that is inserted and deleted: accepting that it goes settles both.
                    r.children.retain(|h| !matches!(h, Child::E(m) if m.id == id || del == accept && is_rev(m)));
                }
                del == accept
            }
        };
        // What is left with only a mark of a comment or of a bookmark is not in the list: it would stay
        // for ever.
        let mut left = vec![];
        for x in e.elems().filter(|x| !x.is("pPr")) {
            x.walk(&mut |x| if is_rev(x) { left.push((x.id, resolve::is_empty(x))) });
        }
        if left.iter().all(|x| x.1) {
            resolve_wrappers(&mut e, &left.iter().map(|x| x.0).collect(), accept);
        }
        // A control of which nothing is left goes, as when all of it is resolved at once.
        if !full.is_empty() {
            controls::drop_emptied(&mut e, &full);
        }
        if !swaps.is_empty() {
            e.walk_mut(&mut |x| if let Some(s) = swaps.get(&x.id) { controls::settle(x, s) });
        }
        let mut gone: HashSet<_> = had.difference(&signs(&e)).cloned().collect();
        if accept {
            gone.extend(anchors::empty_anchors(&e).difference(&empty).cloned());
        }
        anchors::drop_anchors(&mut e, &gone);
        if let Some(m) = mark.filter(|m| merges && !deletes(m)) {
            // A table that came with it, in the middle of a paragraph, goes with it: with the table
            // between them, the two halves could not be joined any more.
            let same = |r: &Elem| r.child("trPr").and_then(|q| q.child("ins")).is_some_and(|x| x.attr("author") == m.attr("author") && x.attr("date") == m.attr("date"));
            let whole = |h: &Child| matches!(h, Child::E(t) if t.is("tbl") && table_cells::rows(t).next().is_some() && table_cells::rows(t).all(same));
            let n = self.root(pp).find(pp).map_or(0, |x| x.children[i + 1..].iter().take_while(|h| whole(h)).count());
            if n > 0 {
                self.subst(pp, i + 1, n, vec![]);
            }
        }
        if merges && resolve::is_empty(&e) {
            // Alone in a control, this one goes with it.
            let root = self.root(pp);
            let alone = root.find(pp).is_some_and(|x| x.is("sdtContent") && x.elems().count() == 1);
            if let Some((c, k)) = root.path(pp).filter(|_| alone).and_then(|mut c| { c.pop(); c.pop().map(|k| (c, k)) }) {
                let after = root.at_path(&c).filter(|x| x.children[k + 1..].iter().any(|h| matches!(h, Child::E(x) if resolve::is_block(x))));
                if let Some(id) = after.map(|x| x.id) {
                    self.subst(id, k, 1, vec![]);
                    return Ok(());
                }
            }
            // It leaves nothing behind, unless it is the only paragraph there.
            let parent = self.root(pp).find(pp);
            let beside = |k: Option<usize>| k.and_then(|k| parent?.children.get(k)).is_some_and(|h| matches!(h, Child::E(x) if x.is("p")));
            if beside(Some(i + 1)) || beside(i.checked_sub(1)) || parent.is_some_and(|x| x.children[i + 1..].iter().any(|h| matches!(h, Child::E(x) if resolve::is_block(x)))) {
                self.subst(pp, i, 1, vec![]);
                return Ok(());
            }
        }
        if merges {
            let next = self.root(pp).find(pp).and_then(|x| x.children.get(i + 1)).and_then(|h| if let Child::E(x) = h { x.is("p").then(|| x.clone()) } else { None });
            if let Some(mut eb) = next {
                let (one, other) = (resolve::emptied(&e, accept), resolve::emptied(&eb, accept));
                take_mark(&mut e, &eb);
                self.join_at(&mut e, &mut eb, one, other);
                self.touched.insert(e.id);
                self.subst(pp, i, 2, vec![Child::E(e)]);
                return Ok(());
            }
        }
        self.set_paragraph(pp, i, e);
        Ok(())
    }
    /// Accepts or rejects all changes in the document, in a single step. The cursor stays where it was,
    /// or where what it was in has been.
    pub fn resolve_all_changes(&mut self, sel: Selection, accept: bool) -> R<Selection> {
        self.may_decide()?;
        let at = sel.1;
        let mut before: Vec<(u32, u32)> = runs(&self.fonts(at.p)).take_while(|(a, _)| *a < at.i).map(|(a, x)| (x.id, x.len.min(at.i - a))).collect();
        before.reverse();
        let paragraphs = self.order.get(&at.p).map(|k| self.ids[..=*k].to_vec()).unwrap_or_default();
        self.step(sel, false, |e| {
            e.keeping_captions(|e| {
                e.resolve_parts(accept);
                Ok(())
            })?;
            let s = e.start();
            Ok((s, s))
        })?;
        let Some(p) = paragraphs.into_iter().rev().find(|p| self.order.contains_key(p)) else { return Ok((self.start(), self.start())) };
        let f = self.fonts(p);
        let i = before.iter().find_map(|(id, n)| runs(&f).find(|(_, x)| x.id == *id).map(|(a, x)| a + x.len.min(*n)));
        let s = self.whole_letters(TextPos { p, i: i.unwrap_or(if p == at.p { 0 } else { len(&f) }) });
        Ok((s, s))
    }
}

/// Joins the deleted text of two runs with the same format. Returns the element that has it.
fn merge_runs(u: &mut Elem, t: &Elem, in_front: bool) -> Option<u32> {
    let only = |r: &Elem| r.is("r") && r.elems().all(|x| matches!(x.local(), "rPr" | "delText")) && r.elems().filter(|x| x.is("delText")).count() == 1;
    let pr = |r: &Elem| {
        let mut o = String::new();
        if let Some(x) = r.child("rPr") {
            x.write(&mut o);
        }
        o
    };
    if !only(u) || !only(t) || pr(u) != pr(t) {
        return None;
    }
    let new = t.child("delText").map(|x| x.text()).unwrap_or_default();
    let d = u.child_mut("delText")?;
    let v = if in_front { new + &d.text() } else { d.text() + &new };
    set_t(d, &v);
    Some(d.id)
}
/// When removing the mark of a paragraph, it takes that of the next one.
fn take_mark(a: &mut Elem, b: &Elem) {
    let m = b.child("pPr").and_then(|x| x.child("rPr")).cloned();
    let Some(pp) = a.child_mut("pPr") else { return };
    pp.remove("rPr");
    if let Some(m) = m {
        insert(pp, m, PPR_ORDER);
    }
}
/// Removes the wrapper of a change, keeping or removing what it holds.
fn resolve_wrappers(e: &mut Elem, these: &HashSet<u32>, accept: bool) {
    let mut out = Vec::with_capacity(e.children.len());
    for h in std::mem::take(&mut e.children) {
        let Child::E(mut w) = h else {
            out.push(h);
            continue;
        };
        let had = !w.children.is_empty();
        resolve_wrappers(&mut w, these, accept);
        // What was all deleted inside of what somebody inserted leaves nothing of it.
        if had && w.children.is_empty() && is_rev(&w) {
            continue;
        }
        if !these.contains(&w.id) {
            out.push(Child::E(w));
        } else if accept != deletes(&w) {
            if deletes(&w) {
                w.children.iter_mut().for_each(|h| if let Child::E(e) = h { undelete(e) });
            }
            out.append(&mut w.children);
        }
    }
    e.children = out;
}
/// Keeps the new format, or goes back to the one before the change.
fn resolve_format(e: &mut Elem, pr: &str, accept: bool) {
    let change = format!("{pr}Change");
    let Some(x) = e.child_mut(pr) else { return };
    let Some(old) = x.child(&change).and_then(|c| c.child(pr)).cloned() else {
        x.remove(&change);
        return;
    };
    if accept {
        x.remove(&change);
        return;
    }
    // What is not format (the paragraph mark, the section) stays.
    let mut remaining: Vec<Child> = x.children.iter().filter(|h| matches!(h, Child::E(y) if matches!(y.local(), "rPr" | "sectPr") && pr == "pPr")).cloned().collect();
    x.children = old.children;
    x.children.append(&mut remaining);
}
