//! Track changes: record what is typed and deleted, and accept or reject it.
use super::*;

/// Wrapper of inserted, deleted or moved text.
pub(super) fn is_rev(e: &Elem) -> bool {
    matches!(e.local(), "ins" | "del" | "moveFrom" | "moveTo")
}
fn deletes(e: &Elem) -> bool {
    matches!(e.local(), "del" | "moveFrom")
}
/// The innermost change an element of the paragraph is in.
pub(super) fn rev_of(p: &Elem, id: u32) -> Option<&Elem> {
    let c = p.path(id)?;
    (1..c.len()).rev().filter_map(|k| p.at_path(&c[..k])).find(|e| is_rev(e))
}
/// Deleted text becomes normal text again.
fn undelete(e: &mut Elem) {
    e.walk_mut(&mut |x| {
        let n = match x.local() {
            "delText" => "t",
            "delInstrText" => "instrText",
            _ => return,
        };
        let pre = x.prefix().to_string();
        x.name = if pre.is_empty() { n.into() } else { format!("{pre}:{n}").into() };
    });
}
/// The text becomes deleted.
fn mark_deleted(e: &mut Elem) {
    e.walk_mut(&mut |x| {
        let n = match x.local() {
            "t" => "delText",
            "instrText" => "delInstrText",
            _ => return,
        };
        let pre = x.prefix().to_string();
        x.name = if pre.is_empty() { n.into() } else { format!("{pre}:{n}").into() };
    });
}

/// Current date and time in UTC, as Word stores them.
pub fn now() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    let (d, r) = (s.div_euclid(86400), s.rem_euclid(86400));
    // From days since 1970 to a date (Howard Hinnant's algorithm).
    let z = d + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + (month <= 2) as i64;
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", r / 3600, r % 3600 / 60, r % 60)
}

/// What a change holds.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Blank {
    /// Inserted, deleted or moved text: the element that wraps it.
    Wrapper(u32),
    /// Changed format of a run.
    Format(u32),
    /// Inserted or deleted paragraph mark.
    Mark,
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

impl Editor {
    /// Saves in the settings whether changes are tracked, so other programs keep doing it.
    pub(super) fn save_tracking(&mut self) {
        let wants = self.doc.track_changes;
        let has = self.part_of("settings").and_then(|p| self.q.xml(&p).ok()).and_then(|n| n.child("trackRevisions").map(|x| x.active())).unwrap_or(false);
        if wants == has {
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
    fn rev_mark(&mut self, kind: &str) -> Elem {
        let id = self.annotation_id();
        let author = self.author.clone();
        self.e(kind, &[("id", &id), ("author", &author), ("date", &now())])
    }
    fn is_own(&self, e: &Elem) -> bool {
        e.attr("author").as_deref() == Some(self.author.as_str())
    }

    /// Types outside other people's changes; if `tracks`, as inserted by the author.
    /// `how` is the format it will have, otherwise that of the position.
    pub(super) fn insert_tracked(&mut self, p: &mut Elem, f: &[Font], i: u32, s: &str, tracks: bool, how: Option<Option<Elem>>) {
        if s.is_empty() {
            return;
        }
        open_at(p, f, i);
        // What is typed next goes into what is already inserted.
        if tracks && how.is_none() && !s.contains(['\t', '\n', '\u{c}']) {
            let left = runs(f).find(|(a, x)| i > *a && i <= a + x.len && x.id != 0 && x.text && !x.deleted);
            if let Some((a, x)) = left {
                if rev_of(p, x.id).is_some_and(|r| r.is("ins") && self.is_own(r)) && alternate(p, x.id).is_none() {
                    if let Some(t) = p.find_mut(x.id) {
                        let mut v = t.text();
                        v.insert_str((i - a) as usize, s);
                        set_t(t, &v);
                        return;
                    }
                }
            }
        }
        let rpr = how.unwrap_or_else(|| format_at(p, f, i));
        let mut fresh = self.run(s, rpr.as_ref());
        if tracks {
            let mut w = self.rev_mark("ins");
            w.children.push(Child::E(fresh));
            fresh = w;
        }
        let Some((c, m)) = border(p, f, i).or_else(|| point(p, f, i)) else {
            let k = if i == 0 && !f.is_empty() { after_ppr(p) } else { p.children.len() };
            p.children.insert(k, Child::E(fresh));
            return;
        };
        // It is cut at the outermost change it is in, so it ends up outside it.
        let r = c.len() - 1;
        let k = (1..r).find(|k| p.at_path(&c[..*k]).is_some_and(is_rev)).unwrap_or(r);
        if k == 0 {
            return;
        }
        let parent = c[..k - 1].to_vec();
        let Some(e) = p.at_path_mut(&c[..k]) else { return };
        let n = cut(&mut self.tree, e, &c[k..], m);
        let excess = stub(e);
        let Some(x) = p.at_path_mut(&parent) else { return };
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
    }

    /// Marks a stretch of a single paragraph as deleted; what the author inserted is really removed.
    /// Returns how many bytes were really removed and keeps `f` up to date.
    pub(super) fn strike_at(&mut self, p: &mut Elem, f: &mut Vec<Font>, a: u32, b: u32) -> u32 {
        if a >= b {
            return 0;
        }
        isolate(&mut self.tree, p, f, a);
        isolate(&mut self.tree, p, f, b);
        let mut run_ids: Vec<u32> = vec![];
        for (begin, x) in runs(f) {
            if x.id == 0 || x.deleted || x.len == 0 || begin < a || begin + x.len > b {
                continue;
            }
            let Some(c) = path(p, x.id) else { continue };
            let Some(r) = p.at_path(&c[..c.len() - 1]).filter(|r| r.is("r")) else { continue };
            if !run_ids.contains(&r.id) {
                run_ids.push(r.id);
            }
        }
        let mut removed = 0;
        for r in run_ids {
            let Some(c) = p.path(r) else { continue };
            let Some(t) = p.at_path(&c) else { continue };
            let mut inside = HashSet::new();
            t.walk(&mut |y| {
                inside.insert(y.id);
            });
            if rev_of(p, r).is_some_and(|v| matches!(v.local(), "ins" | "moveTo") && self.is_own(v)) {
                remove(p, r);
                removed += f.iter().filter(|x| inside.contains(&x.id)).map(|x| x.len).sum::<u32>();
                f.retain(|x| !inside.contains(&x.id));
                continue;
            }
            f.iter_mut().filter(|x| inside.contains(&x.id)).for_each(|x| x.deleted = true);
            let (k, rest) = c.split_last().unwrap_or((&0, &[]));
            let k = *k;
            let before = k.checked_sub(1).and_then(|j| p.at_path(rest)?.children.get(j)).is_some_and(|h| matches!(h, Child::E(e) if e.is("del") && self.is_own(e)));
            let after = p.at_path(rest).and_then(|x| x.children.get(k + 1)).is_some_and(|h| matches!(h, Child::E(e) if e.is("del") && self.is_own(e)));
            let w = if before || after { None } else { Some(self.rev_mark("del")) };
            let Some(x) = p.at_path_mut(rest) else { continue };
            let Child::E(mut t) = x.children.remove(k) else { continue };
            mark_deleted(&mut t);
            match (before, after, w) {
                (true, _, _) => {
                    if let Some(Child::E(d)) = x.children.get_mut(k - 1) {
                        if !d.children.last_mut().is_some_and(|u| if let Child::E(u) = u { merge_runs(u, &t, false) } else { false }) {
                            d.children.push(Child::E(t));
                        }
                    }
                }
                (_, true, _) => {
                    if let Some(Child::E(d)) = x.children.get_mut(k) {
                        let j = d.children.iter().position(|h| matches!(h, Child::E(e) if e.is("r"))).unwrap_or(d.children.len());
                        if !d.children.get_mut(j).is_some_and(|u| if let Child::E(u) = u { merge_runs(u, &t, true) } else { false }) {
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
            r.remove("ins");
            r.remove("del");
            r.children.insert(0, Child::E(w));
        }
    }
    fn mark_of(&self, p: u32) -> Option<&Elem> {
        let e = self.root(p).find(p)?.child("pPr")?.child("rPr")?;
        e.child("ins").or(e.child("del"))
    }
    /// Deletes a selection, leaving it marked as deleted.
    pub(super) fn delete_tracked(&mut self, s: Selection) -> R<TextPos> {
        let (a, b) = self.normalized(s);
        if a == b {
            return Ok(a);
        }
        let ps = self.spans((a, b));
        let (pa, ia, _) = self.place(a.p)?;
        let (pb, ib, _) = self.place(b.p)?;
        let root = self.root(pa);
        let consecutive = pa == pb && root.find(pa).is_some_and(|x| x.children[ia..=ib].iter().all(|h| !matches!(h, Child::E(e) if !e.is("p"))));
        let mut v = vec![];
        for p in &ps {
            let mut f = self.fonts(*p);
            let (d, h) = (if *p == a.p { a.i } else { 0 }, if *p == b.p { b.i } else { len(&f) });
            let (pp, i, mut e) = self.place(*p)?;
            self.strike_at(&mut e, &mut f, d, h);
            v.push((pp, i, e));
        }
        if !consecutive || v.len() < 2 {
            for (pp, i, e) in v {
                self.set_paragraph(pp, i, e);
            }
            return Ok(a);
        }
        // The paragraph marks in between are left deleted; those the author added are removed.
        let mut es: Vec<Elem> = v.into_iter().map(|x| x.2).collect();
        for k in (0..es.len() - 1).rev() {
            let custom = es[k].child("pPr").and_then(|x| x.child("rPr")).and_then(|x| x.child("ins")).is_some_and(|x| self.is_own(x));
            if custom {
                let mut next = es.remove(k + 1);
                take_mark(&mut es[k], &next);
                self.join_at(&mut es[k], &mut next, false, false);
            } else {
                self.mark_paragraph(&mut es[k], "del");
            }
        }
        es.iter().for_each(|e| {
            self.touched.insert(e.id);
        });
        self.subst(pa, ia, ib - ia + 1, es.into_iter().map(Child::E).collect());
        Ok(a)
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
        if s.i >= len(&f) && self.mark_of(s.p).is_some() {
            return Some(Blank::Mark);
        }
        e.child("pPr").and_then(|x| x.child("pPrChange")).map(|_| Blank::Paragraph)
    }
    /// What a change spans in its paragraph.
    fn scope(&self, p: u32, b: Blank) -> Selection {
        let f = self.fonts(p);
        let end = len(&f);
        let r = |id: u32| -> Option<(u32, u32)> {
            let e = self.root(p).find(id)?;
            let v: Vec<(u32, u32)> = runs(&f).filter(|(_, x)| x.id != 0 && e.find(x.id).is_some()).map(|(a, x)| (a, a + x.len)).collect();
            Some((v.iter().map(|x| x.0).min()?, v.iter().map(|x| x.1).max()?))
        };
        let (a, b) = match b {
            Blank::Wrapper(id) | Blank::Format(id) => r(id).unwrap_or((0, 0)),
            Blank::Mark => (end, end),
            Blank::Paragraph => (0, end),
        };
        (TextPos { p, i: a }, TextPos { p, i: b })
    }
    /// Changes of a paragraph, in order.
    fn changes_of(&self, p: u32) -> Vec<(Selection, Blank)> {
        let Some(para) = self.paragraph(p) else { return vec![] };
        let Some(e) = self.root(p).find(p) else { return vec![] };
        let mut v = vec![];
        if e.child("pPr").and_then(|x| x.child("pPrChange")).is_some() {
            v.push(Blank::Paragraph);
        }
        if para.chunks.iter().any(|t| t.prop.change.is_some()) {
            for (_, x) in runs(&para.fonts).filter(|x| x.1.id != 0) {
                let b = match rev_of(e, x.id) {
                    Some(r) => Blank::Wrapper(r.id),
                    None => match path(e, x.id).and_then(|c| e.at_path(&c[..c.len() - 1])) {
                        Some(r) if r.child("rPr").and_then(|y| y.child("rPrChange")).is_some() => Blank::Format(r.id),
                        _ => continue,
                    },
                };
                if !v.contains(&b) {
                    v.push(b);
                }
            }
        }
        if self.mark_of(p).is_some() {
            v.push(Blank::Mark);
        }
        v.into_iter().map(|b| (self.scope(p, b), b)).collect()
    }
    /// Next change from a position (or previous, with negative `d`), wrapping around at the end.
    pub fn next_change(&self, from: TextPos, d: i32) -> Option<Selection> {
        if !self.doc.has_changes {
            return None;
        }
        let k = *self.order.get(&from.p).unwrap_or(&0);
        let n = self.ids.len();
        for step in 0..=n {
            let j = if d >= 0 { (k + step) % n } else { (k + n * 2 - step) % n };
            let p = self.ids[j];
            let mut v = self.changes_of(p);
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
    /// Accepts or rejects the change at the position or, if there is none, the next one. Returns where it ends up.
    pub fn decide(&mut self, sel: Selection, accept: bool) -> R<Selection> {
        let s = self.normalized(sel).1;
        let (s, b) = match self.blank_at(s).or_else(|| self.blank_at(self.normalized(sel).0)) {
            Some(b) => (s, b),
            None => {
                let x = self.next_change(s, 1).ok_or("no hay cambios registrados")?;
                (x.1, self.blank_at(x.1).or_else(|| self.blank_at(x.0)).ok_or("no hay cambios registrados")?)
            }
        };
        let r = self.step(sel, false, |e| {
            e.resolve(s.p, b, accept)?;
            Ok((TextPos { p: s.p, i: 0 }, TextPos { p: s.p, i: 0 }))
        })?;
        // Stays at the place of the change, or at the next one.
        let a = TextPos { i: self.scope(s.p, b).0.i.min(self.len(s.p)), ..s };
        let a = if self.exists(a) { a } else { r.0 };
        Ok(self.next_change(a, 1).filter(|x| x.0.p == a.p && x.0.i == a.i).unwrap_or((a, a)))
    }
    fn resolve(&mut self, p: u32, b: Blank, accept: bool) -> R<()> {
        let (pp, i, mut e) = self.place(p)?;
        let merges = match b {
            Blank::Wrapper(id) => {
                resolve_wrapper(&mut e, id, accept);
                false
            }
            Blank::Format(id) => {
                if let Some(r) = e.find_mut(id) {
                    resolve_format(r, "rPr", accept);
                }
                false
            }
            Blank::Paragraph => {
                resolve_format(&mut e, "pPr", accept);
                false
            }
            Blank::Mark => {
                let r = e.child_mut("pPr").and_then(|x| x.child_mut("rPr"));
                let Some(r) = r else { return Ok(()) };
                let ins = r.child("ins").is_some();
                r.remove("ins");
                r.remove("del");
                ins != accept
            }
        };
        if merges {
            if let Some((pb, ib, mut eb)) = self.neighbor(p, 1).and_then(|q| self.place(q).ok()).filter(|x| x.0 == pp && x.1 == i + 1) {
                let _ = pb;
                take_mark(&mut e, &eb);
                self.join_at(&mut e, &mut eb, false, false);
                self.touched.insert(e.id);
                self.subst(pp, i, ib - i + 1, vec![Child::E(e)]);
                return Ok(());
            }
        }
        self.set_paragraph(pp, i, e);
        Ok(())
    }
    /// Accepts or rejects all changes in the document, in a single step.
    pub fn resolve_all_changes(&mut self, sel: Selection, accept: bool) -> R<Selection> {
        let ids = self.ids.clone();
        let r = self.step(sel, false, |e| {
            // Everything is read again, to know that no change is left.
            e.pending.all = true;
            // Back to front: joining paragraphs does not move the earlier ones.
            for p in ids.iter().rev() {
                if !e.exists(TextPos { p: *p, i: 0 }) {
                    continue;
                }
                let v = e.changes_of(*p);
                if v.is_empty() {
                    continue;
                }
                let (pp, i, mut x) = e.place(*p)?;
                let mut mark = false;
                for (_, b) in &v {
                    match *b {
                        Blank::Wrapper(id) => resolve_wrapper(&mut x, id, accept),
                        Blank::Format(id) => {
                            if let Some(r) = x.find_mut(id) {
                                resolve_format(r, "rPr", accept);
                            }
                        }
                        Blank::Paragraph => resolve_format(&mut x, "pPr", accept),
                        Blank::Mark => mark = true,
                    }
                }
                e.set_paragraph(pp, i, x);
                if mark {
                    e.resolve(*p, Blank::Mark, accept)?;
                }
            }
            // Inserted or deleted rows, and other changed formats.
            let mut rows = vec![];
            let mut inspect = |r: &Elem| {
                r.walk(&mut |x| {
                    if x.is("tr") {
                        if let Some(m) = x.child("trPr").and_then(|t| t.child("ins").or(t.child("del"))) {
                            rows.push((x.id, m.is("ins")));
                        }
                    }
                })
            };
            inspect(&e.tree.root);
            e.others.iter().for_each(|o| inspect(&o.tree.root));
            for (f, ins) in rows {
                let r = e.root(f);
                let Some(c) = r.path(f) else { continue };
                let Some((k, rest)) = c.split_last() else { continue };
                let Some(parent) = r.at_path(rest).map(|x| x.id) else { continue };
                if ins != accept {
                    e.subst(parent, *k, 1, vec![]);
                } else if let Some(mut x) = r.at_path(&c).cloned() {
                    if let Some(t) = x.child_mut("trPr") {
                        t.remove("ins");
                        t.remove("del");
                    }
                    e.subst(parent, *k, 1, vec![Child::E(x)]);
                }
            }
            let s = e.start();
            Ok((s, s))
        })?;
        Ok(r)
    }
}

/// Joins the deleted text of two runs with the same format.
fn merge_runs(u: &mut Elem, t: &Elem, in_front: bool) -> bool {
    let only = |r: &Elem| r.is("r") && r.elems().all(|x| matches!(x.local(), "rPr" | "delText")) && r.elems().filter(|x| x.is("delText")).count() == 1;
    let pr = |r: &Elem| {
        let mut o = String::new();
        if let Some(x) = r.child("rPr") {
            x.write(&mut o);
        }
        o
    };
    if !only(u) || !only(t) || pr(u) != pr(t) {
        return false;
    }
    let new = t.child("delText").map(|x| x.text()).unwrap_or_default();
    let Some(d) = u.child_mut("delText") else { return false };
    let v = if in_front { new + &d.text() } else { d.text() + &new };
    set_t(d, &v);
    true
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
fn resolve_wrapper(p: &mut Elem, id: u32, accept: bool) {
    let Some(c) = p.path(id) else { return };
    let Some((k, rest)) = c.split_last() else { return };
    let Some(x) = p.at_path_mut(rest) else { return };
    let Some(Child::E(w)) = x.children.get_mut(*k) else { return };
    let remaining = accept != deletes(w);
    if remaining {
        let mut v = std::mem::take(&mut w.children);
        if deletes(w) {
            v.iter_mut().for_each(|h| if let Child::E(e) = h { undelete(e) });
        }
        x.children.splice(*k..*k + 1, v);
    } else {
        x.children.remove(*k);
    }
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
