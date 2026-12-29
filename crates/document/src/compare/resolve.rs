//! Accepts or rejects every tracked change of a tree in one pass.
use super::Op;
use ooxml::tree::{Child, Elem};
use crate::edit::anchors;
use std::collections::HashSet;

/// Wrapper of inserted, deleted or moved text. Where the line of a freeform shape begins (`a:moveTo`)
/// has the name of one, and is not.
pub(crate) fn is_wrapper(e: &Elem) -> bool {
    matches!(e.local(), "ins" | "del" | "moveFrom") || e.is("moveTo") && e.child("pt").is_none()
}
pub(crate) fn deletes(e: &Elem) -> bool {
    matches!(e.local(), "del" | "moveFrom" | "cellDel")
}
fn is_range_mark(n: &str) -> bool {
    matches!(n, "moveFromRangeStart" | "moveFromRangeEnd" | "moveToRangeStart" | "moveToRangeEnd")
}
/// There is something to accept or reject in it.
pub fn has_changes(e: &Elem) -> bool {
    let n = e.local();
    is_wrapper(e) || matches!(n, "cellIns" | "cellDel") || n.ends_with("Change") && n != "Change" || is_range_mark(n) || e.elems().any(has_changes)
}

fn rename(e: &mut Elem, n: &str) {
    let pre = e.prefix().to_string();
    e.name = if pre.is_empty() { n.into() } else { format!("{pre}:{n}").into() };
}
/// Deleted text becomes normal text again. What is deleted again inside keeps its own state.
pub(crate) fn undelete(e: &mut Elem) {
    match e.local() {
        "delText" => rename(e, "t"),
        "delInstrText" => rename(e, "instrText"),
        "del" | "moveFrom" => return,
        _ => {}
    }
    e.elems_mut().for_each(undelete);
}
/// The text becomes deleted. That of a text box or an equation is not: they are deleted whole.
pub(crate) fn mark_deleted(e: &mut Elem) {
    match e.local() {
        "t" => rename(e, "delText"),
        "instrText" => rename(e, "delInstrText"),
        // Nor is the text of a drawing, `a:t`, the one of a paragraph.
        "txbxContent" | "oMath" | "oMathPara" | "graphicData" => return,
        _ => {}
    }
    e.elems_mut().for_each(mark_deleted);
}

/// The sign of a comment, which nobody sees in the text.
pub(crate) fn is_sign(r: &Elem) -> bool {
    r.is("r") && r.child("commentReference").is_some() && r.elems().all(|x| matches!(x.local(), "rPr" | "commentReference"))
}
/// Something that shows in a paragraph, and not only its properties or loose marks.
fn is_content(e: &Elem) -> bool {
    !is_sign(e) && !matches!(
        e.local(),
        "pPr" | "bookmarkStart" | "bookmarkEnd" | "proofErr" | "commentRangeStart" | "commentRangeEnd" | "permStart" | "permEnd" | "moveFromRangeStart" | "moveFromRangeEnd" | "moveToRangeStart" | "moveToRangeEnd"
    )
}
pub(crate) fn is_empty(p: &Elem) -> bool {
    !p.elems().any(is_content)
}
/// Nothing of what a paragraph had stays when its changes are accepted, or rejected: it is empty, or
/// all that is left in it is new.
pub(crate) fn emptied(p: &Elem, accept: bool) -> bool {
    /// If something goes, and if something stays.
    fn look(e: &Elem, accept: bool, r: &mut (bool, bool)) {
        for x in e.elems().filter(|x| is_content(x) && !x.local().ends_with("Pr")) {
            match x.local() {
                _ if is_wrapper(x) => {
                    let any = x.elems().any(is_content);
                    if deletes(x) == accept {
                        r.0 |= any;
                    } else if !accept {
                        r.1 |= any;
                    }
                }
                "hyperlink" | "fldSimple" | "smartTag" | "customXml" | "dir" | "bdo" | "sdt" | "sdtContent" => look(x, accept, r),
                // What says how it is read goes with the text.
                "r" if x.child("ruby").is_some() => x.elems().filter(|y| !y.is("rPr")).for_each(|y| match y.child("rubyBase") {
                    Some(b) => look(b, accept, r),
                    None => r.1 = true,
                }),
                _ => r.1 = true,
            }
        }
    }
    let mut r = (false, false);
    look(p, accept, &mut r);
    !r.1 && (r.0 || is_empty(p))
}
/// Change of the mark of a paragraph. Of one that somebody inserted and another deleted, the
/// deletion, which is the last one.
pub(crate) fn mark_change(p: &Elem) -> Option<&Elem> {
    let r = p.child("pPr")?.child("rPr")?;
    let mut marks = r.elems().filter(|x| is_wrapper(x));
    let first = marks.next()?;
    if deletes(first) { Some(first) } else { Some(marks.find(|x| deletes(x)).unwrap_or(first)) }
}
pub(crate) fn is_block(e: &Elem) -> bool {
    matches!(e.local(), "p" | "tbl")
}

/// Changed properties: keeps the new ones or goes back to the old ones.
fn properties(e: &mut Elem, accept: bool) {
    let name = e.local().to_string();
    let change = format!("{name}Change");
    if let Some(c) = e.child(&change) {
        // LibreOffice writes nothing inside when the letters had no format of their own.
        let old = c.child(&name).map(|x| x.children.clone()).or_else(|| (name == "rPr").then(Vec::new));
        e.remove(&change);
        if let Some(old) = old.filter(|_| !accept) {
            // What the change does not record stays.
            let keep: &[&str] = match &name[..] {
                "pPr" => &["rPr", "sectPr"],
                "sectPr" => &["headerReference", "footerReference"],
                "trPr" => &["ins", "del"],
                "tcPr" => &["cellIns", "cellDel", "cellMerge"],
                _ => &[],
            };
            let (mut first, mut last): (Vec<Child>, Vec<Child>) = Default::default();
            for h in std::mem::take(&mut e.children) {
                match &h {
                    Child::E(x) if keep.contains(&x.local()) => if name == "sectPr" { first.push(h) } else { last.push(h) },
                    _ => {}
                }
            }
            first.extend(old);
            first.append(&mut last);
            e.children = first;
        }
    }
    e.remove("numberingChange");
    e.elems_mut().filter(|x| x.local().ends_with("Pr") || x.is("tblGrid") || x.is("tblPrEx")).for_each(|x| properties(x, accept));
}
/// Removes a mark of change among the properties; `Some(false)` if its element has to go.
pub(super) fn take_state(pr: Option<&mut Elem>, accept: bool) -> Option<bool> {
    let pr = pr?;
    let is_mark = |x: &Elem| is_wrapper(x) || matches!(x.local(), "cellIns" | "cellDel");
    pr.elems().find(|x| is_mark(x))?;
    // Inserted by one and deleted by another: it only stays if both say so.
    let k = pr.elems().filter(|x| is_mark(x)).all(|x| accept != deletes(x));
    pr.children.retain(|h| !matches!(h, Child::E(x) if is_mark(x)));
    Some(k)
}

/// A row where some vertical merge begins.
pub(crate) fn begins_merge(r: &Elem) -> bool {
    r.elems().filter_map(|c| c.child("tcPr")?.child("vMerge")).any(|m| m.attr("val").as_deref() == Some("restart"))
}
/// The vertical merges that began in a row that goes begin in the next one.
pub(crate) fn hand_over<'a>(gone: &Elem, after: impl Iterator<Item = &'a mut Child>) {
    let begins = |c: &Elem| c.child("tcPr").and_then(|p| p.child("vMerge")).map(|m| m.attr("val").as_deref() == Some("restart"));
    let span = |c: &Elem| c.child("tcPr").and_then(|p| p.child("gridSpan")).and_then(|g| g.attr("val")).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).clamp(1, 1000);
    let skipped = |r: &Elem| r.child("trPr").and_then(|p| p.child("gridBefore")).and_then(|g| g.attr("val")).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0).min(1000);
    let mut places = HashSet::new();
    let mut k = skipped(gone);
    for c in gone.elems().filter(|x| x.is("tc")) {
        if begins(c) == Some(true) {
            places.insert(k);
        }
        k += span(c);
    }
    if places.is_empty() {
        return;
    }
    let Some(r) = after.filter_map(|h| if let Child::E(x) = h { x.is("tr").then_some(x) } else { None }).next() else { return };
    let mut k = skipped(r);
    for c in r.elems_mut().filter(|x| x.is("tc")) {
        let n = span(c);
        if places.contains(&k) && begins(c) == Some(false) {
            if let Some(m) = c.child_mut("tcPr").and_then(|p| p.child_mut("vMerge")) {
                let pre = m.prefix().to_string();
                m.set_attr(&if pre.is_empty() { "val".into() } else { format!("{pre}:val") }, "restart");
            }
        }
        k += n;
    }
}
/// Resolves what an element has inside, without its own mark.
pub(crate) fn resolve(e: &mut Elem, accept: bool) {
    if !has_changes(e) {
        return;
    }
    if e.is("sdt") {
        let s = super::controls::swap(e);
        resolve_inside(e, accept);
        if let Some(s) = s {
            super::controls::settle(e, &s);
        }
        return;
    }
    resolve_inside(e, accept);
}
fn resolve_inside(e: &mut Elem, accept: bool) {
    if e.local().ends_with("Pr") || matches!(e.local(), "tblGrid" | "tblPrEx") {
        return properties(e, accept);
    }
    if e.is("tbl") {
        wrapped(&mut e.children, accept);
        super::table_cells::resolve_cells(e, accept, None);
        let goes = |h: &Child| matches!(h, Child::E(x) if x.is("tr") && x.child("trPr").is_some_and(|q| q.elems().any(|m| is_wrapper(m) && deletes(m) == accept)));
        for k in 0..e.children.len() {
            if goes(&e.children[k]) {
                let (a, b) = e.children.split_at_mut(k + 1);
                if let Some(Child::E(r)) = a.last() {
                    hand_over(r, b.iter_mut());
                }
            }
        }
        e.children.retain_mut(|h| {
            let Child::E(x) = h else { return true };
            let keep = !x.is("tr") || take_state(x.child_mut("trPr"), accept).unwrap_or(true);
            if keep {
                resolve(x, accept);
            }
            keep && !(x.is("tr") && x.child("tc").is_none() && x.child("sdt").is_none() && x.child("customXml").is_none())
        });
        return;
    }
    if e.is("tr") {
        e.children.retain_mut(|h| {
            let Child::E(x) = h else { return true };
            let keep = !x.is("tc") || take_state(x.child_mut("tcPr"), accept).unwrap_or(true);
            if keep {
                resolve(x, accept);
            }
            keep
        });
        return;
    }
    let blocks = e.elems().any(|x| is_block(x) || is_wrapper(x) && x.elems().any(is_block) || x.is("sdt") && x.child("sdtContent").is_some_and(|c| c.elems().any(is_block)));
    if blocks && !e.is("p") {
        let v = std::mem::take(&mut e.children);
        e.children = list(v, accept, !e.is("sdtContent"), false, true);
        return;
    }
    // Text.
    let mut changed = e.elems().any(is_wrapper);
    wrapped(&mut e.children, accept);
    e.children.retain_mut(|h| {
        let Child::E(x) = h else { return true };
        if is_range_mark(x.local()) {
            return false;
        }
        let holds = |x: &Elem| match x.local() {
            "hyperlink" | "fldSimple" | "smartTag" | "customXml" | "dir" | "bdo" => x.elems().any(|y| is_content(y) && !y.local().ends_with("Pr")),
            "sdt" => x.child("sdtContent").is_some_and(|c| c.elems().any(is_content)),
            "ruby" => x.child("rubyBase").is_some_and(|c| c.elems().any(is_content)),
            "r" => x.elems().any(|y| !y.is("rPr")),
            _ => true,
        };
        let before = holds(x);
        resolve(x, accept);
        // A link or a control whose text goes away goes with it.
        let stays = !before || holds(x);
        changed |= !stays;
        stays
    });
    if changed {
        let mut k = 1;
        while k < e.children.len() {
            if !mend(&mut e.children, k) {
                k += 1;
            }
        }
    }
}
/// Joins a child with the one before it if they are the two halves of a link or a control that was
/// cut to insert something in the middle.
fn mend(v: &mut Vec<Child>, k: usize) -> bool {
    let (Some(Child::E(a)), Some(Child::E(b))) = (k.checked_sub(1).and_then(|k| v.get(k)), v.get(k)) else { return false };
    let own = |e: &Elem| {
        let mut q = e.child("sdtPr").cloned();
        q.as_mut().map(|q| q.remove("id"));
        q.map(|q| {
            let mut s = String::new();
            q.write(&mut s);
            s
        })
    };
    let halves = match (a.local(), b.local()) {
        ("hyperlink", "hyperlink") => a.list() == b.list(),
        // The second one has no number of its own.
        ("sdt", "sdt") => b.child("sdtPr").is_none_or(|q| q.child("id").is_none()) && b.child("sdtContent").is_some() && own(a) == own(b),
        _ => false,
    };
    if !halves {
        return false;
    }
    let Child::E(mut b) = v.remove(k) else { return false };
    if let Some(Child::E(a)) = v.get_mut(k - 1) {
        if a.is("sdt") {
            if let (Some(x), Some(y)) = (a.child_mut("sdtContent"), b.child_mut("sdtContent")) {
                x.children.append(&mut y.children);
            }
        } else {
            a.children.append(&mut b.children);
        }
    }
    true
}
/// Unwraps or removes the changed text among some children.
fn wrapped(v: &mut Vec<Child>, accept: bool) {
    if !v.iter().any(|h| matches!(h, Child::E(x) if is_wrapper(x))) {
        return;
    }
    let mut out = Vec::with_capacity(v.len());
    for h in std::mem::take(v) {
        match h {
            Child::E(mut x) if is_wrapper(&x) => {
                if accept != deletes(&x) {
                    let mut inside = std::mem::take(&mut x.children);
                    if deletes(&x) {
                        inside.iter_mut().for_each(|h| if let Child::E(e) = h { undelete(e) });
                    }
                    wrapped(&mut inside, accept);
                    out.append(&mut inside);
                }
            }
            h => out.push(h),
        }
    }
    *v = out;
}

/// What there is before the text of a paragraph, from those that have been joined to it: apart until
/// all are, not to move it again with each one.
#[derive(Default)]
struct Ahead {
    v: Vec<Child>,
    /// Some of it is text.
    text: bool,
}
impl Ahead {
    fn is_empty(&self, p: &Elem) -> bool {
        !self.text && is_empty(p)
    }
    /// Joins a paragraph whose mark goes away with the next one.
    /// `second`: the format is that of the second one, and not that of the first. An empty one leaves
    /// nothing of its own behind.
    fn join(&mut self, mut a: Elem, mut b: Elem, second: bool) -> Elem {
        self.text |= !is_empty(&a);
        let mut pa = a.child("pPr").cloned();
        a.remove("pPr");
        self.v.append(&mut a.children);
        if second {
            // Its loose marks (bookmarks) stay at the start of the next one.
            return b;
        }
        let pb = b.child("pPr").cloned();
        b.remove("pPr");
        // The mark that stays is that of the second one, with its section.
        let ends: Vec<Child> = pb.iter().flat_map(|p| p.children.iter()).filter(|h| matches!(h, Child::E(x) if matches!(x.local(), "rPr" | "sectPr"))).cloned().collect();
        if pa.is_none() && !ends.is_empty() {
            pa = pb.map(|p| p.childless());
        }
        if let Some(p) = &mut pa {
            p.remove("rPr");
            p.remove("sectPr");
            let k = p.children.iter().position(|h| matches!(h, Child::E(x) if x.is("pPrChange"))).unwrap_or(p.children.len());
            p.children.splice(k..k, ends);
        }
        if !b.children.is_empty() {
            let first = b.children.remove(0);
            self.text |= matches!(&first, Child::E(x) if is_content(x));
            self.v.push(first);
            let k = self.v.len() - 1;
            mend(&mut self.v, k);
        }
        a.children.extend(pa.map(Child::E));
        a.children.append(&mut b.children);
        a
    }
    /// Puts it in its paragraph.
    fn put(&mut self, p: &mut Option<Child>) {
        let v = std::mem::take(self).v;
        if let (Some(Child::E(p)), false) = (p, v.is_empty()) {
            let k = p.children.iter().position(|h| matches!(h, Child::E(x) if x.is("pPr"))).map_or(0, |k| k + 1);
            p.children.splice(k..k, v);
        }
    }
}

/// The comments whose sign goes when the changes of an element are resolved.
fn comments_lost(e: &Elem, accept: bool, goes: bool, v: &mut HashSet<String>) {
    if goes && e.is("commentReference") {
        v.extend(e.attr("id"));
    }
    for x in e.elems() {
        comments_lost(x, accept, goes || is_wrapper(x) && deletes(x) == accept, v);
    }
}
/// Takes away what marks the text of some comments.
fn drop_ranges(e: &mut Elem, ids: &HashSet<String>) {
    e.children.retain(|h| !matches!(h, Child::E(x) if matches!(x.local(), "commentRangeStart" | "commentRangeEnd") && x.attr("id").is_some_and(|id| ids.contains(&id))));
    e.elems_mut().for_each(|x| drop_ranges(x, ids));
}
/// Resolves some consecutive blocks. `needs`: a paragraph has to remain at the end of the container.
/// `after`: there is a paragraph right before them. `ends`: nothing else comes after.
fn list(v: Vec<Child>, accept: bool, needs: bool, after: bool, ends: bool) -> Vec<Child> {
    let mut out: Vec<Option<Child>> = Vec::with_capacity(v.len());
    // Paragraph whose mark goes away, waiting for the next one.
    let mut waiting: Option<usize> = None;
    let mut ahead = Ahead::default();
    // Nothing of what it had is left in it.
    let mut hollow = false;
    let mut last_is_p = after;
    let mut stack: Vec<Child> = v.into_iter().rev().collect();
    while let Some(h) = stack.pop() {
        let mut e = match h {
            Child::E(e) => e,
            h => {
                out.push(Some(h));
                continue;
            }
        };
        if is_wrapper(&e) {
            if accept != deletes(&e) {
                if deletes(&e) {
                    e.elems_mut().for_each(undelete);
                }
                stack.extend(e.children.into_iter().rev());
            }
            continue;
        }
        if is_range_mark(e.local()) {
            continue;
        }
        if !e.is("p") {
            if e.is("sectPr") || !is_block(&e) && !matches!(e.local(), "sdt" | "customXml") {
                resolve(&mut e, accept);
                out.push(Some(Child::E(e)));
                continue;
            }
            let had = has_changes(&e);
            resolve(&mut e, accept);
            let empty = match e.local() {
                "tbl" => e.child("tr").is_none() && e.child("sdt").is_none() && e.child("customXml").is_none(),
                "sdt" => e.child("sdtContent").is_none_or(|c| c.elems().next().is_none()),
                _ => false,
            };
            if had && empty {
                continue;
            }
            if let Some(i) = waiting.take() {
                ahead.put(&mut out[i]);
                close(&mut out, i);
            }
            last_is_p = false;
            out.push(Some(Child::E(e)));
            continue;
        }
        // An empty one that is new has lost nothing.
        let new = mark_change(&e).is_some_and(|m| !deletes(m)) && is_empty(&e);
        let left = accept && !new && (waiting.is_some() || mark_change(&e).is_some_and(deletes)) && emptied(&e, true);
        resolve(&mut e, accept);
        let goes = take_state(e.child_mut("pPr").and_then(|p| p.child_mut("rPr")), accept) == Some(false);
        let i = match waiting.take() {
            Some(i) => {
                if let Some(Child::E(a)) = out[i].take() {
                    // As when it is deleted without tracking: the format of a paragraph of which
                    // nothing is left goes with it, unless nothing is left of the other either.
                    let second = if accept { hollow && !left } else { ahead.is_empty(&a) };
                    e = ahead.join(a, e, second);
                }
                hollow &= left;
                i
            }
            None => {
                hollow = left;
                out.push(None);
                out.len() - 1
            }
        };
        out[i] = Some(Child::E(e));
        if goes {
            waiting = Some(i);
        } else {
            ahead.put(&mut out[i]);
            last_is_p = true;
        }
    }
    if let Some(i) = waiting {
        ahead.put(&mut out[i]);
        let empty = matches!(&out[i], Some(Child::E(p)) if is_empty(p));
        // The last one of a cell or of the document has to stay.
        if empty && (!ends || last_is_p || !needs) {
            close(&mut out, i);
        }
    }
    out.into_iter().flatten().collect()
}
/// A paragraph without a mark and with nothing after it to join: it goes away if it has no text.
fn close(out: &mut [Option<Child>], i: usize) {
    if matches!(&out[i], Some(Child::E(p)) if is_empty(p)) {
        out[i] = None;
    }
}

/// Elements whose children are blocks, in a part.
pub fn containers(root: &Elem) -> Vec<&Elem> {
    match root.local() {
        "document" => root.child("body").into_iter().collect(),
        "footnotes" | "endnotes" => root.elems().filter(|x| matches!(x.local(), "footnote" | "endnote")).collect(),
        "hdr" | "ftr" => vec![root],
        _ => vec![],
    }
}

fn each(v: &[Child]) -> impl Iterator<Item = &Elem> {
    v.iter().filter_map(|h| if let Child::E(e) = h { Some(e) } else { None })
}
fn has_anchors(e: &Elem) -> bool {
    matches!(e.local(), "commentRangeStart" | "commentRangeEnd" | "bookmarkStart" | "bookmarkEnd") || e.elems().any(has_anchors)
}
/// Replacements that resolve every change of a container, in order.
pub fn ops(c: &Elem, accept: bool) -> Vec<Op> {
    let (mut v, mut i) = (vec![], 0);
    let n = c.children.len();
    let mut after = false;
    while i < n {
        let Child::E(e) = &c.children[i] else {
            i += 1;
            continue;
        };
        if !has_changes(e) {
            after = match e.local() {
                "p" => true,
                _ if is_block(e) || e.is("sdt") => false,
                _ => after,
            };
            i += 1;
            continue;
        }
        // Up to a paragraph without changes, which may take the text before it.
        let mut j = i;
        while j < n {
            j += 1;
            if matches!(&c.children[j - 1], Child::E(x) if x.is("p") && !has_changes(x)) {
                break;
            }
        }
        let mut lost = HashSet::new();
        for h in &c.children[i..j] {
            if let Child::E(e) = h {
                comments_lost(e, accept, is_wrapper(e) && deletes(e) == accept, &mut lost);
            }
        }
        let mut old = c.children[i..j].to_vec();
        // Before, for them not to pile up in the paragraph that stays.
        if !lost.is_empty() {
            old.iter_mut().for_each(|h| if let Child::E(e) = h { drop_ranges(e, &lost) });
        }
        // What a comment or a bookmark was on may go: it goes with it, as when deleting without
        // tracking. Rejecting, it was there before the text that goes.
        let anchored = accept && each(&old).any(has_anchors);
        let before = anchored.then(|| anchors::empty_in(each(&old)));
        let ends = anchored.then(|| anchors::Ends::of(&old));
        let mut new = list(old, accept, true, after, j == n);
        if let Some(before) = before {
            let gone = anchors::empty_in(each(&new)).difference(&before).cloned().collect();
            new.iter_mut().for_each(|h| if let Child::E(e) = h { anchors::drop_anchors(e, &gone) });
        }
        // What began before a paragraph that goes and ended in it ends where that one was.
        let ends = ends.map_or(vec![], |x| x.missing(&new));
        let mut from = i;
        if !ends.is_empty() {
            let is_p = |h: &Child| matches!(h, Child::E(x) if x.is("p"));
            let near = v.last().is_some_and(|o: &Op| o.i + o.n == i);
            if !new.iter().any(is_p) && !near && i > 0 && is_p(&c.children[i - 1]) {
                from = i - 1;
                new.insert(0, c.children[from].clone());
            }
            let here = new.iter().rposition(is_p);
            let place = match here {
                Some(k) => new.get_mut(k),
                None => v.last_mut().filter(|_| near).and_then(|o| o.new.iter_mut().rfind(|h| is_p(h))),
            };
            if let Some(Child::E(x)) = place {
                x.children.extend(ends);
            }
        }
        v.push(Op { parent: c.id, i: from, n: j - from, new });
        after = true;
        i = j;
    }
    v
}

/// A whole part with every change accepted or rejected.
pub fn apply(root: &mut Elem, accept: bool) {
    let v: Vec<Op> = containers(root).into_iter().flat_map(|c| ops(c, accept)).collect();
    for o in v.into_iter().rev() {
        if let Some(c) = root.find_mut(o.parent) {
            c.children.splice(o.i..o.i + o.n, o.new);
        }
    }
}
