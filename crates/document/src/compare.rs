//! Compares the open document with another version, or brings the changes recorded in a copy.
//! Works on XML trees, without a window, so it can run on another thread: `Editor::snapshot`
//! gives one side, `run` a `Patch`, and `Editor::apply_patch` leaves it as tracked changes.
mod atoms;
mod combine;
pub(crate) mod controls;
pub mod diff;
mod import;
pub mod resolve;
mod side;
pub(crate) mod table_cells;
pub(crate) use side::{rels_of, Rel, Rels};
#[cfg(test)]
mod tests;

use atoms::Atom;
use ooxml::tree::{Child, Elem};
use ooxml::Package;
use side::{Look, Side};
use std::collections::{HashMap, HashSet};

type R<T> = Result<T, String>;

/// Replacement of some children of an element.
#[derive(Clone, Debug)]
pub struct Op {
    pub parent: u32,
    pub i: usize,
    pub n: usize,
    pub new: Vec<Child>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Task {
    /// The differences become tracked changes.
    Compare,
    /// The changes tracked in the other one are added to those here.
    Combine,
    /// All its text, to put it somewhere with `Editor::insert_document`.
    Insert,
}
/// The open document as it was when asked.
pub struct Snapshot {
    pub(crate) parts: Vec<(String, Elem)>,
    pub(crate) rels: Vec<side::Rels>,
    pub(crate) styles: Option<Elem>,
    pub(crate) numbering: Option<Elem>,
    /// Parts of the package, not to repeat their names.
    pub(crate) names: HashSet<String>,
    pub(crate) next: u32,
    pub(crate) version: u64,
    pub(crate) author: String,
    pub(crate) date: String,
    pub(crate) pre: String,
}
/// What there is to tell about the result.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub insertions: usize,
    pub deletions: usize,
    /// Paragraphs with the same text and different formatting.
    pub format_only: usize,
    /// One of the two had tracked changes, which counted as accepted.
    pub accepted: bool,
    /// Headers or footers that could not be compared.
    pub stories: bool,
    /// Objects of the other document that could not be brought.
    pub lost: usize,
    /// Changes of the other document with no place here.
    pub missed: usize,
}
#[derive(Default)]
pub(crate) struct Brought {
    pub styles: Vec<Elem>,
    pub nums: Vec<Elem>,
    /// Name, content and type.
    pub parts: Vec<(String, Vec<u8>, String)>,
    pub rels: Vec<NewRel>,
    /// Whether it is an endnote, and the note.
    pub notes: Vec<(bool, Elem)>,
}
pub(crate) struct NewRel {
    pub from: String,
    pub id: String,
    pub kind: String,
    pub target: String,
    pub external: bool,
}
/// Changes ready to be put in the document.
pub struct Patch {
    pub report: Report,
    /// Accept first the changes there were.
    pub(crate) accept: bool,
    pub(crate) ops: Vec<Op>,
    pub(crate) brought: Brought,
    /// Identifiers of the new elements.
    pub(crate) ids: std::ops::Range<u32>,
    pub(crate) version: u64,
}
impl Patch {
    /// There is nothing to change.
    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }
}

/// Identifier of the changes made here, until they get theirs.
pub(crate) const NEW_ID: &str = "?";
const NONE: u32 = 0;
const INS: u32 = 1;
const DEL: u32 = 2;
/// How much two pieces have to share, from 0 to 1, to be the same one changed.
const ALIKE: f32 = 0.35;

/// Compares or combines. Takes as long as reading the other file does; better on another thread.
pub fn run(s: Snapshot, mut other: Package, task: Task) -> R<Patch> {
    let mut b = Side::read(&mut other)?;
    let pre = b.parts[0].root.prefix().to_string();
    if pre != s.pre {
        return Err("usa una variante de formato que no se puede comparar".into());
    }
    let parts = s.parts.into_iter().zip(s.rels).map(|((name, root), rels)| side::Part { name, root, rels }).collect();
    let mut a = Side::new(parts, s.styles, s.numbering);
    let mut report = Report::default();
    let mut accept = false;
    if task == Task::Insert {
        b.accept();
    }
    if task == Task::Compare {
        accept = a.has_changes();
        report.accepted = accept || b.has_changes();
        a.accept();
        b.accept();
    }
    let mut e = Engine {
        a: &a,
        b: &b,
        q: &mut other,
        next: s.next,
        budget: diff::BUDGET,
        revs: vec![],
        runs: vec![],
        report,
        ops: vec![],
        notes_done: HashSet::new(),
        imp: import::Import::new(&a, &b, s.names),
        out: Brought::default(),
        pre: s.pre,
    };
    e.revs.push(vec![]);
    for k in ["ins", "del"] {
        let mut x = e.elem(k);
        for (n, v) in [("id", NEW_ID), ("author", &s.author), ("date", &s.date)] {
            x.set_attr(&format!("{}:{n}", e.pre), v);
        }
        e.revs.push(vec![x]);
    }
    let (Some(ca), Some(cb)) = (a.body(), b.body()) else { return Err("falta el texto del documento".into()) };
    match task {
        Task::Compare => {
            let v = e.container(ca, cb, 0, 0, true);
            e.ops.extend(v);
        }
        Task::Insert => {
            let new: Vec<Child> = cb.elems().filter_map(|x| e.adopt(x, Some(0), 0)).map(Child::E).collect();
            if new.is_empty() {
                return Err("ese documento está vacío".into());
            }
            e.ops.push(Op { parent: ca.id, i: 0, n: 0, new });
        }
        Task::Combine => {
            let v = e.combine(ca, cb, 0, 0);
            e.ops.extend(v);
        }
    }
    if task != Task::Insert {
        e.stories(task);
    }
    let (ops, brought, report, next) = (e.ops, e.out, e.report, e.next);
    Ok(Patch { report, accept, ops, brought, ids: s.next..next, version: s.version })
}

/// Applies replacements that are in order to the element they belong to.
fn apply(e: &mut Elem, v: Vec<Op>) {
    for o in v.into_iter().rev() {
        e.children.splice(o.i..o.i + o.n, o.new);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Paragraph,
    Table,
    Row,
    Control,
    /// Replaced whole: a field across paragraphs, or something unusual.
    Solid,
}
/// Block or row: which children of its container it spans.
#[derive(Clone, Debug)]
struct Unit {
    from: usize,
    to: usize,
    key: u64,
    kind: Kind,
}

struct Engine<'a> {
    /// The open document.
    a: &'a Side,
    /// The other one.
    b: &'a Side,
    q: &'a mut Package,
    next: u32,
    budget: usize,
    /// Wrappers of each state of the text, from outside in: nothing, inserted, deleted…
    revs: Vec<Vec<Elem>>,
    /// Runs without text that the atoms refer to.
    runs: Vec<Elem>,
    report: Report,
    ops: Vec<Op>,
    notes_done: HashSet<u32>,
    imp: import::Import,
    out: Brought,
    pre: String,
}

fn child(c: &Elem, i: usize) -> Option<&Elem> {
    match c.children.get(i) {
        Some(Child::E(e)) => Some(e),
        _ => None,
    }
}
/// How deep in fields a paragraph leaves what follows, and whether it closes some it did not open.
fn field_balance(e: &Elem) -> (i32, bool) {
    let (mut d, mut low) = (0, false);
    e.walk(&mut |x| {
        if x.is("fldChar") {
            match x.attr("fldCharType").as_deref() {
                Some("begin") => d += 1,
                Some("end") => {
                    d -= 1;
                    low |= d < 0;
                }
                _ => {}
            }
        }
    });
    (d, low)
}
/// Cells of a row and the columns of each, if there is nothing unusual between them.
fn cells(tr: &Elem) -> Option<Vec<(usize, String)>> {
    let mut v = vec![];
    for (i, h) in tr.children.iter().enumerate() {
        let Child::E(x) = h else { continue };
        match x.local() {
            "tc" => v.push((i, x.child("tcPr").and_then(|p| p.child("gridSpan")).and_then(|g| g.attr("val")).unwrap_or_default())),
            "sdt" | "customXml" | "ins" | "del" => return None,
            _ => {}
        }
    }
    Some(v)
}

impl<'a> Engine<'a> {
    fn id(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }
    fn elem(&mut self, n: &str) -> Elem {
        let id = self.id();
        Elem::new(id, &format!("{}:{n}", self.pre))
    }

    // ---------- Blocks ----------

    fn units(&self, s: &Side, c: &Elem, part: usize) -> Vec<Unit> {
        let mut v: Vec<Unit> = vec![];
        let row = c.is("tbl");
        let mut i = 0;
        while i < c.children.len() {
            let Some(e) = child(c, i) else {
                i += 1;
                continue;
            };
            let kind = match e.local() {
                "p" if !row => Kind::Paragraph,
                "tr" if row => Kind::Row,
                "tbl" if e.elems().all(|x| !matches!(x.local(), "sdt" | "customXml" | "ins" | "del")) => Kind::Table,
                "sdt" if e.child("sdtContent").is_some_and(|c| c.elems().any(resolve::is_block)) => Kind::Control,
                "tbl" | "sdt" | "customXml" | "oMathPara" | "altChunk" => Kind::Solid,
                _ => {
                    i += 1;
                    continue;
                }
            };
            let mut u = Unit { from: i, to: i + 1, key: 0, kind };
            if kind == Kind::Paragraph {
                let (mut d, low) = field_balance(e);
                if d != 0 || low {
                    u.kind = Kind::Solid;
                }
                // Up to where the field ends.
                let mut j = i + 1;
                while d > 0 && j < c.children.len() && j - i < 5000 {
                    d += child(c, j).map_or(0, |x| field_balance(x).0);
                    j += 1;
                }
                if d == 0 {
                    u.to = j;
                }
            }
            let mut h = side::Hash::new();
            (u.from..u.to).filter_map(|k| child(c, k)).for_each(|x| s.feed(x, part, Look::Plain, &mut h));
            u.key = h.0;
            i = u.to;
            v.push(u);
        }
        v
    }

    /// Which pieces of a stretch are the same one changed: positions in both, and how alike.
    fn pair_up(&mut self, wa: &[Vec<(u64, u32)>], wb: &[Vec<(u64, u32)>], fits: &dyn Fn(usize, usize) -> bool) -> Vec<(usize, usize)> {
        if wa.is_empty() || wb.is_empty() {
            return vec![];
        }
        let flat = |w: &[Vec<(u64, u32)>]| -> (Vec<u64>, Vec<(usize, u32)>) { w.iter().enumerate().flat_map(|(k, v)| v.iter().map(move |x| (x.0, (k, x.1)))).unzip() };
        let total = |v: &[(u64, u32)]| v.iter().map(|x| x.1 as f32).sum::<f32>();
        let ((ka, oa), (kb, ob)) = (flat(wa), flat(wb));
        // The words of the whole stretch vote: a pair is worth the letters it shares.
        let mut c: Vec<(usize, usize, f32)> = vec![];
        for (i, j) in diff::align(&ka, &kb, &mut self.budget) {
            let (x, y, w) = (oa[i].0, ob[j].0, oa[i].1 as f32);
            match c.last_mut() {
                Some(u) if (u.0, u.1) == (x, y) => u.2 += w,
                _ => c.push((x, y, w)),
            }
        }
        c.retain(|(x, y, w)| 2. * w >= ALIKE * (total(&wa[*x]) + total(&wb[*y])) && fits(*x, *y));
        // Candidates grow in both positions: the best chain without repeating any, in one pass.
        let mut best: Vec<(f32, Option<usize>)> = vec![];
        let mut top: Vec<usize> = vec![];
        for (k, (x, y, w)) in c.iter().enumerate() {
            let p = c[..k].partition_point(|q| q.0 < *x).min(c[..k].partition_point(|q| q.1 < *y));
            let before = p.checked_sub(1).map(|q| top[q]);
            best.push((w + before.map_or(0., |q| best[q].0), before));
            let t = top.last().copied().filter(|t| best[*t].0 >= best[k].0).unwrap_or(k);
            top.push(t);
        }
        let mut r = vec![];
        let mut k = top.last().copied();
        while let Some(i) = k {
            r.push((c[i].0, c[i].1));
            k = best[i].1;
        }
        r.reverse();
        r
    }

    /// Replacements that leave the differences between two containers as changes.
    /// `needs`: it cannot be left without a paragraph at the end.
    fn container(&mut self, ca: &'a Elem, cb: &'a Elem, pa: usize, pb: usize, needs: bool) -> Vec<Op> {
        let (a, b) = (self.a, self.b);
        let (ua, ub) = (self.units(a, ca, pa), self.units(b, cb, pb));
        let keys = |u: &[Unit]| u.iter().map(|x| x.key).collect::<Vec<_>>();
        let same = diff::align(&keys(&ua), &keys(&ub), &mut self.budget);
        // Pairs: positions, whether they are equal and whether their text is alike.
        let mut pairs: Vec<(usize, usize, bool, bool)> = vec![];
        let mut from = (0, 0);
        for (i, j) in same.into_iter().map(Some).chain([None]).map(|x| x.unwrap_or((ua.len(), ub.len()))) {
            let (ga, gb) = (&ua[from.0..i], &ub[from.1..j]);
            if !ga.is_empty() && !gb.is_empty() {
                let words = |s: &Side, c: &Elem, u: &[Unit]| {
                    u.iter()
                        .map(|u| {
                            let mut v = vec![];
                            (u.from..u.to).filter_map(|k| child(c, k)).for_each(|e| s.words(e, Look::Plain, &mut v));
                            v
                        })
                        .collect::<Vec<_>>()
                };
                let (wa, wb) = (words(a, ca, ga), words(b, cb, gb));
                let fits = |x: usize, y: usize| {
                    ga[x].kind == gb[y].kind
                        && match ga[x].kind {
                            Kind::Solid => false,
                            Kind::Row => {
                                let n = |c: &Elem, u: &Unit| child(c, u.from).and_then(cells).map(|v| v.into_iter().map(|x| x.1).collect::<Vec<_>>());
                                let r = n(ca, &ga[x]);
                                r.is_some() && r == n(cb, &gb[y])
                            }
                            _ => true,
                        }
                };
                let v = self.pair_up(&wa, &wb, &fits);
                pairs.extend(v.into_iter().map(|(x, y)| (from.0 + x, from.1 + y, false, true)));
            }
            if i < ua.len() || j < ub.len() {
                pairs.push((i, j, true, true));
            }
            from = (i + 1, j + 1);
        }
        // The last paragraph of each cannot go away, so they are always the same one.
        let last = pairs.last().map_or((0, 0), |p| (p.0 + 1, p.1 + 1));
        if needs && last.0 < ua.len() && last.1 < ub.len() && ua[ua.len() - 1].kind == Kind::Paragraph && ub[ub.len() - 1].kind == Kind::Paragraph {
            pairs.push((ua.len() - 1, ub.len() - 1, false, false));
        }

        let mut ops: Vec<Op> = vec![];
        let mut from = (0, 0);
        let end = ua.last().map_or(0, |u| u.to);
        for p in pairs.iter().copied().map(Some).chain([None]) {
            let (i, j) = p.map_or((ua.len(), ub.len()), |p| (p.0, p.1));
            let (ga, gb) = (&ua[from.0..i], &ub[from.1..j]);
            let mut gone: Vec<Child> = vec![];
            for u in gb {
                for e in (u.from..u.to).filter_map(|k| child(cb, k)) {
                    if let Some(mut x) = self.adopt(e, Some(pa), pb) {
                        self.mark_whole(&mut x, DEL);
                        gone.push(Child::E(x));
                    }
                }
            }
            let mut here: Vec<Op> = vec![];
            for u in ga {
                let new = ca.children[u.from..u.to]
                    .iter()
                    .map(|h| match h {
                        Child::E(e) => {
                            let mut e = e.clone();
                            self.mark_whole(&mut e, INS);
                            Child::E(e)
                        }
                        h => h.clone(),
                    })
                    .collect();
                here.push(Op { parent: ca.id, i: u.from, n: u.to - u.from, new });
            }
            self.report.deletions += usize::from(!gone.is_empty());
            self.report.insertions += usize::from(!here.is_empty());
            // At the end, the mark that comes or goes is the one before: the last one always stays.
            let plain = |u: &[Unit]| !u.is_empty() && u.iter().all(|x| x.kind == Kind::Paragraph);
            let tail = needs && p.is_none() && (ga.is_empty() && plain(gb) || gb.is_empty() && plain(ga));
            if let Some(before) = pairs.last().map(|p| &ua[p.0]).filter(|u| tail && u.kind == Kind::Paragraph) {
                if ops.last().is_none_or(|o| o.i != before.from) {
                    ops.push(Op { parent: ca.id, i: before.from, n: 1, new: vec![ca.children[before.from].clone()] });
                }
                if let Some(Child::E(p)) = ops.last_mut().and_then(|o| o.new.last_mut()) {
                    self.mark_paragraph(p, if ga.is_empty() { DEL } else { INS });
                }
                let last = if ga.is_empty() { gone.last_mut() } else { here.last_mut().and_then(|o| o.new.last_mut()) };
                if let Some(r) = last.and_then(|h| if let Child::E(p) = h { p.child_mut("pPr")?.child_mut("rPr") } else { None }) {
                    r.children.retain(|h| !matches!(h, Child::E(x) if resolve::is_wrapper(x)));
                }
            }
            if !gone.is_empty() {
                ops.push(Op { parent: ca.id, i: ua.get(from.0).map_or(end, |u| u.from), n: 0, new: gone });
            }
            ops.append(&mut here);
            let Some((_, _, equal, alike)) = p else { break };
            from = (i + 1, j + 1);
            let (Some(xa), Some(xb)) = (child(ca, ua[i].from), child(cb, ub[j].from)) else { continue };
            if equal {
                if ua[i].kind == Kind::Paragraph && a.format(xa) != b.format(xb) {
                    self.report.format_only += 1;
                }
                continue;
            }
            let new = match ua[i].kind {
                Kind::Paragraph => self.paragraph(xa, xb, pa, pb, alike),
                Kind::Table => {
                    let v = self.container(xa, xb, pa, pb, false);
                    let mut t = xa.clone();
                    apply(&mut t, v);
                    t
                }
                Kind::Row => self.row(xa, xb, pa, pb),
                _ => {
                    let mut t = xa.clone();
                    if let (Some(x), Some(y)) = (xa.child("sdtContent"), xb.child("sdtContent")) {
                        let v = self.container(x, y, pa, pb, false);
                        if let Some(c) = t.child_mut("sdtContent") {
                            apply(c, v);
                        }
                    }
                    t
                }
            };
            ops.push(Op { parent: ca.id, i: ua[i].from, n: 1, new: vec![Child::E(new)] });
        }
        ops
    }
    fn row(&mut self, xa: &'a Elem, xb: &'a Elem, pa: usize, pb: usize) -> Elem {
        let mut r = xa.clone();
        let (Some(ta), Some(tb)) = (cells(xa), cells(xb)) else { return r };
        for ((i, _), (j, _)) in ta.into_iter().zip(tb) {
            if let (Some(x), Some(y)) = (child(xa, i), child(xb, j)) {
                let v = self.container(x, y, pa, pb, true);
                if let Some(Child::E(c)) = r.children.get_mut(i) {
                    apply(c, v);
                }
            }
        }
        r
    }

    /// The changes inside a paragraph that is in both.
    fn paragraph(&mut self, xa: &'a Elem, xb: &'a Elem, pa: usize, pb: usize, alike: bool) -> Elem {
        let (va, vb) = (self.flatten(self.a, xa, pa, Look::Plain), self.flatten(self.b, xb, pb, Look::Plain));
        let solid = |v: &[Atom]| v.iter().enumerate().filter(|(_, x)| !x.is_loose()).map(|(i, x)| (i, x.key)).unzip::<usize, u64, Vec<_>, Vec<_>>();
        let ((ia, ka), (ib, kb)) = (solid(&va), solid(&vb));
        let mut m = if alike { diff::align(&ka, &kb, &mut self.budget) } else { vec![] };
        tidy(&mut m, |i| va[ia[i]].is_separator(), (ka.len(), kb.len()));
        let mut out: Vec<Atom> = vec![];
        let (mut na, mut nb) = (va.into_iter(), vb.into_iter());
        let (mut da, mut db) = (0, 0);
        for (i, j) in m.into_iter().map(|(i, j)| (ia[i], ib[j])).map(Some).chain([None]).map(|x| x.unwrap_or((usize::MAX, usize::MAX))) {
            let (mut gone, mut fresh) = (0, 0);
            for x in nb.by_ref().take(j - db) {
                if let Some(mut x) = self.adopt_atom(x, pa, pb) {
                    x.rev = DEL;
                    out.push(x);
                    gone = 1;
                }
            }
            for mut x in na.by_ref().take(i - da) {
                if !x.is_loose() {
                    x.rev = INS;
                    fresh = 1;
                }
                out.push(x);
            }
            self.report.deletions += gone;
            self.report.insertions += fresh;
            if let (Some(x), Some(y)) = (na.next(), nb.next()) {
                self.same_note(&x, &y, false);
                out.push(x);
            }
            (da, db) = (i.saturating_add(1), j.saturating_add(1));
        }
        let mut p = xa.childless();
        p.children.extend(xa.child("pPr").cloned().map(Child::E));
        let v = self.render(out);
        p.children.extend(v);
        p
    }
    /// The text of a note that is in both is compared inside the note.
    fn same_note(&mut self, x: &Atom, y: &Atom, combines: bool) {
        let (Some(rx), Some(ry)) = (x.note_reference(), y.note_reference()) else { return };
        let (Some((pa, na)), Some((pb, nb))) = (self.a.note(rx), self.b.note(ry)) else { return };
        if !self.notes_done.insert(na.id) {
            return;
        }
        let v = if combines { self.combine(na, nb, pa, pb) } else { self.container(na, nb, pa, pb, true) };
        self.ops.extend(v);
    }

    /// Headers and footers that are in both, section by section.
    fn stories(&mut self, task: Task) {
        // Section, kind of story and which one: the part that has it.
        fn list(s: &Side) -> Vec<HashMap<(bool, String), usize>> {
            let mut v = vec![];
            s.parts[0].root.walk(&mut |x| {
                if x.is("sectPr") {
                    let mut m = HashMap::new();
                    for r in x.elems().filter(|r| matches!(r.local(), "headerReference" | "footerReference")) {
                        let k = r.attr("id").and_then(|i| s.parts[0].rels.get(&i)).and_then(|r| s.part_named(&r.target));
                        if let Some(k) = k {
                            m.insert((r.is("footerReference"), r.attr("type").unwrap_or_else(|| "default".into())), k);
                        }
                    }
                    v.push(m);
                }
            });
            v
        }
        let (a, b) = (self.a, self.b);
        let (la, lb) = (list(a), list(b));
        let key = |s: &Side, k: usize| s.key(&s.parts[k].root, k, Look::After);
        if la.len() != lb.len() {
            let all = |s: &Side, l: &[HashMap<_, usize>]| l.iter().flat_map(|m| m.values()).map(|k| key(s, *k)).collect::<HashSet<_>>();
            self.report.stories = task == Task::Compare && all(a, &la) != all(b, &lb);
            return;
        }
        let blank = |s: &Side, k: usize| {
            let mut v = vec![];
            s.words(&s.parts[k].root, Look::After, &mut v);
            v.is_empty()
        };
        let mut done = HashSet::new();
        for (ma, mb) in la.iter().zip(&lb) {
            for (t, ka) in ma {
                match mb.get(t) {
                    Some(kb) if done.insert(*ka) => {
                        let v = match task {
                            Task::Compare => self.container(&a.parts[*ka].root, &b.parts[*kb].root, *ka, *kb, true),
                            Task::Insert => vec![],
                            Task::Combine => self.combine(&a.parts[*ka].root, &b.parts[*kb].root, *ka, *kb),
                        };
                        self.ops.extend(v);
                    }
                    Some(_) => {}
                    None => self.report.stories |= task == Task::Compare && !blank(a, *ka),
                }
            }
            self.report.stories |= task == Task::Compare && mb.iter().any(|(t, k)| !ma.contains_key(t) && !blank(b, *k));
        }
    }

    // ---------- Whole pieces ----------

    /// Leaves a whole block or row as inserted or deleted.
    fn mark_whole(&mut self, e: &mut Elem, rev: u32) {
        match e.local() {
            "p" => {
                let v = std::mem::take(&mut e.children);
                let (mut first, rest): (Vec<Child>, Vec<Child>) = v.into_iter().partition(|h| matches!(h, Child::E(x) if x.is("pPr")));
                first.extend(self.wrap(rest, rev));
                e.children = first;
                self.mark_paragraph(e, rev);
            }
            "tr" => {
                if e.child("trPr").is_none() {
                    let p = self.elem("trPr");
                    let k = e.children.iter().rposition(|h| matches!(h, Child::E(x) if x.is("tblPrEx"))).map_or(0, |k| k + 1);
                    e.children.insert(k, Child::E(p));
                }
                let marks = self.fresh_marks(rev);
                if let Some(p) = e.child_mut("trPr") {
                    let k = p.children.iter().position(|h| matches!(h, Child::E(x) if x.is("trPrChange"))).unwrap_or(p.children.len());
                    p.children.splice(k..k, marks);
                }
                e.elems_mut().for_each(|x| self.mark_whole(x, rev));
            }
            "tbl" | "tc" | "sdt" | "sdtContent" | "customXml" => e.elems_mut().for_each(|x| self.mark_whole(x, rev)),
            _ => {}
        }
    }
    fn fresh_marks(&mut self, rev: u32) -> Vec<Child> {
        let v = self.revs[rev as usize].clone();
        v.into_iter()
            .map(|mut x| {
                x.id = self.id();
                Child::E(x)
            })
            .collect()
    }
    /// Inserted or deleted paragraph mark.
    fn mark_paragraph(&mut self, p: &mut Elem, rev: u32) {
        if p.child("pPr").is_none() {
            let x = self.elem("pPr");
            p.children.insert(0, Child::E(x));
        }
        let (r, marks) = (self.elem("rPr"), self.fresh_marks(rev));
        let Some(pp) = p.child_mut("pPr") else { return };
        if pp.child("rPr").is_none() {
            let k = pp.children.iter().position(|h| matches!(h, Child::E(x) if matches!(x.local(), "sectPr" | "pPrChange"))).unwrap_or(pp.children.len());
            pp.children.insert(k, Child::E(r));
        }
        if let Some(r) = pp.child_mut("rPr") {
            r.children.splice(0..0, marks);
        }
    }
}

/// Drops the matches that are only spaces or punctuation between two changes: phrases read better.
fn tidy(m: &mut Vec<(usize, usize)>, separator: impl Fn(usize) -> bool, ends: (usize, usize)) {
    let mut keep = vec![true; m.len()];
    let mut i = 0;
    while i < m.len() {
        let mut j = i + 1;
        while j < m.len() && m[j].0 == m[j - 1].0 + 1 && m[j].1 == m[j - 1].1 + 1 {
            j += 1;
        }
        let first = i == 0 && (m[0].0 == 0 || m[0].1 == 0);
        let last = j == m.len() && (m[j - 1].0 + 1 == ends.0 || m[j - 1].1 + 1 == ends.1);
        if !first && !last && (i..j).all(|k| separator(m[k].0)) {
            keep[i..j].fill(false);
        }
        i = j;
    }
    let mut k = keep.into_iter();
    m.retain(|_| k.next().unwrap_or(true));
}
