//! Brings the changes recorded in a copy of the document: both share the text there was before them.
use ooxml::light_sort::LightSort as _;
use super::atoms::{Atom, What};
use super::resolve::{deletes, has_changes, is_wrapper, mark_change};
use super::side::{Hash, Look, Side};
use super::{apply, cells, child, diff, Engine, Op, NONE};
use ooxml::tree::{Child, Elem};

/// Paragraphs up to one that was there before the changes, a table, a row or a control.
struct Unit {
    from: usize,
    to: usize,
    /// Of the text before the changes, and of the text with them accepted.
    before: u64,
    after: u64,
    /// It was there before the changes.
    old: bool,
    changed: bool,
    kind: u8,
}

/// Mark of a row inserted or deleted.
fn row_change(tr: &Elem) -> Option<&Elem> {
    tr.child("trPr")?.elems().find(|x| is_wrapper(x))
}
fn inserted(m: Option<&Elem>) -> bool {
    m.is_some_and(|m| !deletes(m))
}

fn units(s: &Side, c: &Elem, part: usize) -> Vec<Unit> {
    let mut v: Vec<Unit> = vec![];
    let row = c.is("tbl");
    let mut i = 0;
    while i < c.children.len() {
        let from = i;
        i += 1;
        let Some(e) = child(c, from) else { continue };
        let (kind, old) = match e.local() {
            "p" if !row => {
                let mut old = true;
                let mut k = from;
                while child(c, k).is_some_and(|x| x.is("p") && inserted(mark_change(x))) {
                    k += 1;
                    if child(c, k).is_none_or(|x| !x.is("p")) {
                        // Nothing after to join with: they are all new.
                        old = false;
                        k -= 1;
                        break;
                    }
                }
                i = k + 1;
                (b'p', old)
            }
            "tr" if row => (b'r', !inserted(row_change(e))),
            "tbl" => (b't', e.elems().filter(|x| x.is("tr")).any(|r| !inserted(row_change(r))) || e.child("tr").is_none()),
            "sdt" => (b's', true),
            _ => continue,
        };
        let (mut before, mut after) = (Hash::new(), Hash::new());
        let mut changed = false;
        for x in (from..i).filter_map(|k| child(c, k)) {
            s.feed(x, part, Look::Before, &mut before);
            s.feed(x, part, Look::After, &mut after);
            changed |= has_changes(x);
        }
        v.push(Unit { from, to: i, before: before.0, after: after.0, old, changed: changed || !old, kind });
    }
    v
}

/// Whether the text of its notes has changes, which do not show in the paragraph itself.
fn notes_changed(s: &Side, e: &Elem) -> bool {
    let mut r = false;
    e.walk(&mut |x| {
        if !r && matches!(x.local(), "footnoteReference" | "endnoteReference") {
            r = s.note(x).is_some_and(|n| has_changes(n.1));
        }
    });
    r
}

impl<'a> Engine<'a> {
    /// Replacements that add to a container the changes recorded in the other one.
    pub(super) fn combine(&mut self, ca: &'a Elem, cb: &'a Elem, pa: usize, pb: usize) -> Vec<Op> {
        let (a, b) = (self.a, self.b);
        let mut ub = units(b, cb, pb);
        for u in &mut ub {
            u.changed |= (u.from..u.to).filter_map(|k| child(cb, k)).any(|e| notes_changed(b, e));
        }
        if !ub.iter().any(|u| u.changed) {
            return vec![];
        }
        let ua = units(a, ca, pa);
        let old = |u: &[Unit]| u.iter().enumerate().filter(|x| x.1.old).map(|x| (x.0, x.1.before)).unzip::<usize, u64, Vec<_>, Vec<_>>();
        let ((ia, ka), (ib, kb)) = (old(&ua), old(&ub));
        let mut pairs = vec![];
        let mut from = (0, 0);
        for (i, j) in diff::align(&ka, &kb, &mut self.budget).into_iter().map(Some).chain([None]).map(|x| x.unwrap_or((ka.len(), kb.len()))) {
            // Text that differs without being recorded: the closest piece, if its changes matter.
            if (from.1..j).any(|k| ub[ib[k]].changed) {
                let words = |s: &Side, c: &Elem, u: &Unit| {
                    let mut v = vec![];
                    (u.from..u.to).filter_map(|k| child(c, k)).for_each(|e| s.words(e, Look::Before, &mut v));
                    v
                };
                let wa: Vec<_> = (from.0..i).map(|k| words(a, ca, &ua[ia[k]])).collect();
                let wb: Vec<_> = (from.1..j).map(|k| words(b, cb, &ub[ib[k]])).collect();
                let v = self.pair_up(&wa, &wb, &|x, y| ua[ia[from.0 + x]].kind == ub[ib[from.1 + y]].kind);
                pairs.extend(v.into_iter().map(|(x, y)| (ia[from.0 + x], ib[from.1 + y])));
            }
            if i < ka.len() || j < kb.len() {
                pairs.push((ia[i], ib[j]));
            }
            from = (i + 1, j + 1);
        }

        let mut ops: Vec<Op> = vec![];
        let mut mate = vec![None; ub.len()];
        pairs.iter().for_each(|(i, j)| mate[*j] = Some(*i));
        // After which piece of here goes what is new.
        let mut place: Option<usize> = None;
        for (j, u) in ub.iter().enumerate() {
            if u.old {
                match mate[j] {
                    Some(i) => {
                        place = Some(i);
                        if u.changed {
                            let v = self.combine_unit(ca, cb, &ua[i], u, pa, pb);
                            if !v.is_empty() {
                                ops.push(Op { parent: ca.id, i: ua[i].from, n: ua[i].to - ua[i].from, new: v });
                            }
                        }
                    }
                    None => self.report.missed += usize::from(u.changed),
                }
                continue;
            }
            // Already here, from combining the same copy before.
            let k = place.map_or(0, |i| i + 1);
            if ua[k..].iter().take_while(|x| !x.old).any(|x| x.after == u.after) {
                continue;
            }
            let new: Vec<Child> = (u.from..u.to).filter_map(|k| self.adopt(child(cb, k)?, Some(pa), pb)).map(Child::E).collect();
            let at = k + ua[k..].iter().take_while(|x| !x.old).count();
            let i = ua.get(at).map_or(ua.last().map_or(0, |u| u.to), |u| u.from);
            self.report.insertions += 1;
            match ops.last_mut().filter(|o| o.i == i && o.n == 0) {
                Some(o) => o.new.extend(new),
                None => ops.push(Op { parent: ca.id, i, n: 0, new }),
            }
        }
        ops.light_sort_by_key(|o| (o.i, o.n > 0));
        ops
    }

    fn combine_unit(&mut self, ca: &'a Elem, cb: &'a Elem, ua: &Unit, ub: &Unit, pa: usize, pb: usize) -> Vec<Child> {
        let (Some(xa), Some(xb)) = (child(ca, ua.from), child(cb, ub.from)) else { return vec![] };
        match ub.kind {
            b'p' => self.combine_paragraphs(&ca.children[ua.from..ua.to], &cb.children[ub.from..ub.to], pa, pb),
            b't' => {
                let v = self.combine(xa, xb, pa, pb);
                let mut t = xa.clone();
                apply(&mut t, v);
                vec![Child::E(t)]
            }
            b's' => {
                let mut t = xa.clone();
                if let (Some(x), Some(y)) = (xa.child("sdtContent"), xb.child("sdtContent")) {
                    let v = self.combine(x, y, pa, pb);
                    if let Some(c) = t.child_mut("sdtContent") {
                        apply(c, v);
                    }
                }
                vec![Child::E(t)]
            }
            _ => {
                let mut r = xa.clone();
                let (Some(ta), Some(tb)) = (cells(xa), cells(xb)) else {
                    self.report.missed += 1;
                    return vec![];
                };
                if ta.len() != tb.len() {
                    self.report.missed += 1;
                    return vec![];
                }
                for ((i, _), (j, _)) in ta.into_iter().zip(tb) {
                    if let (Some(x), Some(y)) = (child(xa, i), child(xb, j)) {
                        let v = self.combine(x, y, pa, pb);
                        if let Some(Child::E(c)) = r.children.get_mut(i) {
                            apply(c, v);
                        }
                    }
                }
                if let Some(m) = row_change(xb).filter(|_| row_change(xa).is_none()) {
                    let m = self.wrapper_of(m);
                    if r.child("trPr").is_none() {
                        let p = self.elem("trPr");
                        r.children.insert(0, Child::E(p));
                    }
                    if let Some(p) = r.child_mut("trPr") {
                        p.children.push(Child::E(m));
                    }
                    self.report.deletions += 1;
                }
                vec![Child::E(r)]
            }
        }
    }

    /// Words of some paragraphs in a row, with their marks among them.
    fn stream(&mut self, s: &Side, v: &[Child], part: usize) -> Vec<Atom> {
        let mut out = vec![];
        for h in v {
            let Child::E(p) = h else { continue };
            if !p.is("p") {
                out.push(Atom { key: 0, what: What::Loose(p.clone()), rev: NONE });
                continue;
            }
            out.extend(self.flatten(s, p, part, Look::Before));
            let mut shell = p.childless();
            shell.children.extend(p.child("pPr").cloned().map(Child::E));
            let mut rev = NONE;
            if let Some(m) = mark_change(p) {
                let w = self.wrapper_of(m);
                self.revs.push(vec![w]);
                rev = self.revs.len() as u32 - 1;
                if let Some(r) = shell.child_mut("pPr").and_then(|x| x.child_mut("rPr")) {
                    r.children.retain(|h| !matches!(h, Child::E(x) if is_wrapper(x)));
                }
            }
            out.push(Atom { key: 1, what: What::Mark(shell), rev });
        }
        out
    }
    fn is_old(&self, rev: u32) -> bool {
        self.revs[rev as usize].iter().all(deletes)
    }
    fn author(&self, rev: u32) -> String {
        self.revs[rev as usize].first().and_then(|x| x.attr("author")).unwrap_or_default()
    }
    fn combine_paragraphs(&mut self, va: &[Child], vb: &[Child], pa: usize, pb: usize) -> Vec<Child> {
        let bad = |v: &[Child]| v.iter().any(|h| matches!(h, Child::E(x) if super::field_balance(x) != (0, false)));
        if bad(va) || bad(vb) {
            self.report.missed += 1;
            return vec![];
        }
        let (a, b) = (self.stream(self.a, va, pa), self.stream(self.b, vb, pb));
        let old = |s: &Self, v: &[Atom]| v.iter().enumerate().filter(|(_, x)| !x.is_loose() && s.is_old(x.rev)).map(|(i, x)| (i, x.key)).unzip::<usize, u64, Vec<_>, Vec<_>>();
        let ((ia, ka), (ib, kb)) = (old(self, &a), old(self, &b));
        let mut mate = vec![None; b.len()];
        for (i, j) in diff::align(&ka, &kb, &mut self.budget) {
            mate[ib[j]] = Some(ia[i]);
        }
        let new_marks = |s: &Self, v: &[Atom]| v.iter().any(|x| matches!(x.what, What::Mark(_)) && !s.is_old(x.rev));
        let takes_format = new_marks(self, &b) && !new_marks(self, &a);
        let is_mine = |s: &Self, x: &Atom| x.is_loose() || !s.is_old(x.rev);
        // What is put before each position of here.
        let mut extra: Vec<Vec<Atom>> = (0..=a.len()).map(|_| vec![]).collect();
        let mut a: Vec<Atom> = a;
        let mut place = 0;
        let mut run: Vec<Atom> = vec![];
        let (mut gone, mut fresh) = (false, 0);
        let flush = |s: &mut Self, run: &mut Vec<Atom>, place: usize, a: &[Atom], extra: &mut [Vec<Atom>]| {
            if run.is_empty() {
                return 0;
            }
            let v = std::mem::take(run);
            let end = place + a[place..].iter().take_while(|x| is_mine(s, x)).count();
            let same = |x: &Atom, y: &Atom| x.key == y.key && s.author(x.rev) == s.author(y.rev);
            let here: Vec<&Atom> = a[place..end].iter().filter(|x| !x.is_loose()).collect();
            if here.windows(v.len()).any(|w| w.iter().zip(&v).all(|(x, y)| same(x, y))) {
                return 0;
            }
            extra[end].extend(v.into_iter().filter_map(|x| s.adopt_atom(x, pa, pb)));
            1
        };
        for (j, x) in b.into_iter().enumerate() {
            if x.is_loose() {
                continue;
            }
            if !self.is_old(x.rev) {
                run.push(x);
                continue;
            }
            fresh += flush(self, &mut run, place, &a, &mut extra);
            let Some(i) = mate[j] else {
                self.report.missed += usize::from(x.rev != NONE);
                gone = false;
                continue;
            };
            place = i + 1;
            // Changes inside a link or a field that is also here: it goes whole or not at all.
            self.report.missed += usize::from(matches!(&x.what, What::Whole(v) if v.iter().any(has_changes)));
            self.combine_format(&mut a[i], &x, pa, pb, takes_format);
            self.same_note(&a[i], &x, true);
            if x.rev != NONE && self.revs[a[i].rev as usize].iter().all(|w| !deletes(w)) {
                let mut v = self.revs[a[i].rev as usize].clone();
                v.extend(self.revs[x.rev as usize].iter().cloned());
                // The same one for a stretch deleted at once, so it goes in a single change.
                if a[i].rev == NONE {
                    a[i].rev = x.rev;
                } else {
                    self.revs.push(v);
                    a[i].rev = self.revs.len() as u32 - 1;
                }
                self.report.deletions += usize::from(!gone);
                gone = true;
            } else {
                gone = false;
            }
        }
        fresh += flush(self, &mut run, place, &a, &mut extra);
        self.report.insertions += fresh;

        let mut out = vec![];
        let mut line: Vec<Atom> = vec![];
        let mut extra = extra.into_iter();
        let mut a = a.into_iter();
        while let Some(v) = extra.next() {
            for x in v.into_iter().chain(a.next()) {
                let Atom { what: What::Mark(mut p), rev, .. } = x else {
                    line.push(x);
                    continue;
                };
                let t = self.render(std::mem::take(&mut line));
                p.children.extend(t);
                if rev != NONE {
                    self.mark_paragraph(&mut p, rev);
                }
                out.push(Child::E(p));
            }
        }
        // Loose elements after the last paragraph.
        let t = self.render(line);
        out.extend(t);
        out
    }
    /// Recorded format changes, if the text here has none.
    fn combine_format(&mut self, x: &mut Atom, y: &Atom, pa: usize, pb: usize, takes: bool) {
        let recorded = |p: &Elem, k: &str| p.child(k).is_some_and(|r| r.child(&format!("{k}Change")).is_some());
        match (&mut x.what, &y.what) {
            (What::Mark(p), What::Mark(q)) => {
                if recorded(q, "pPr") && !recorded(p, "pPr") || takes && y.rev == NONE {
                    let Some(new) = q.child("pPr").cloned().and_then(|r| self.adopt(&r, Some(pa), pb)) else { return };
                    let keep: Vec<Child> = p.child("pPr").into_iter().flat_map(|r| r.children.iter()).filter(|h| matches!(h, Child::E(x) if matches!(x.local(), "rPr" | "sectPr"))).cloned().collect();
                    let mut new = new;
                    new.remove("rPr");
                    let k = new.children.iter().position(|h| matches!(h, Child::E(x) if x.is("pPrChange"))).unwrap_or(new.children.len());
                    new.children.splice(k..k, keep);
                    p.remove("pPr");
                    p.children.insert(0, Child::E(new));
                }
            }
            (What::Text(v), What::Text(w)) => {
                // Only when both are cut the same way: the usual, since they are copies.
                if v.len() == w.len() && v.iter().zip(w).all(|(x, y)| x.1.len() == y.1.len()) {
                    for (m, n) in v.iter_mut().zip(w) {
                        if recorded(&self.runs[n.0 as usize], "rPr") && !recorded(&self.runs[m.0 as usize], "rPr") {
                            m.0 = self.adopt_run(n.0, pa, pb);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}
