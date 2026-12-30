//! What is deleted with tracking. ODF keeps it apart from the text, as the paragraphs, lists, tables
//! and sections it was; Word leaves it where it was, with a mark in each piece.
use super::model::*;
use std::collections::HashMap;

/// How many blocks and rows are looked at to join the deleted ends of a text.
const MAX_LOOKED_AT: usize = 4_000_000;

/// The end of a paragraph deleted with tracking.
#[derive(Clone, Debug, PartialEq)]
pub struct DeletedBreak {
    pub mark: Mark,
    /// How the paragraph after it was, if it is said.
    pub next: Option<Look>,
    /// How the paragraph it ends was, where it is the first one and it is not as the one it is in now.
    pub was: Option<Look>,
    /// The tables and indexes that went between both, and the sections that started or ended there.
    pub between: Vec<Block>,
    /// Nothing but `between` goes before the next one: there was no paragraph.
    pub bare: bool,
}

impl Look {
    pub fn of(p: &Paragraph) -> Look {
        Look { style: p.style.clone(), pp: p.pp.clone(), list: p.list.clone() }
    }
    /// How it was before its change of format, if it has one.
    fn before(p: &Paragraph) -> Look {
        p.before.as_ref().map_or_else(|| Look::of(p), |b| Look { style: b.style.clone(), pp: b.pp.clone(), list: b.list.clone() })
    }
    pub fn paragraph(self, ins: Vec<Ins>) -> Paragraph {
        Paragraph { style: self.style, pp: self.pp, list: self.list, ins, ..Default::default() }
    }
}

impl Paragraph {
    /// What it is once its deleted breaks are put back. `None` if it has none.
    pub fn at_deleted_breaks(&self) -> Option<Vec<Block>> {
        let first = self.ins.iter().find_map(|i| if let Ins::DeletedBreak(b) = i { Some(b) } else { None })?;
        let mut left = self.ins.iter().filter(|i| matches!(i, Ins::DeletedBreak(_))).count();
        let mut now = Paragraph { ins: vec![], mark: None, ..self.clone() };
        let mut after = Paragraph { before: None, ..now.clone() };
        after.list.iter_mut().for_each(|l| l.restart = None);
        (after.pp.page_break_before, after.pp.drop_cap) = (None, None);
        // What starts a page is the text that stays: after them, if there is none before.
        let last = self.ins.iter().rposition(|i| matches!(i, Ins::DeletedBreak(_))).unwrap_or(0);
        let moved = first.was.is_some() || first.bare || !stays(&self.ins[..last]);
        if let Some(l) = &first.was {
            now = l.clone().paragraph(vec![]);
        }
        // With all of it deleted, what is seen of it if the changes are shown begins there.
        let nothing = !first.bare && !stays(&self.ins);
        if nothing {
            now.pp.page_break_before = self.pp.page_break_before.or(now.pp.page_break_before);
        }
        let mut v = vec![];
        for i in &self.ins {
            let Ins::DeletedBreak(b) = i else {
                now.ins.push(i.clone());
                continue;
            };
            left -= 1;
            let next = match &b.next {
                Some(l) => l.clone().paragraph(vec![]),
                None if left == 0 && moved && !(nothing && self.pp.page_break_before == Some(true)) => Paragraph { ins: vec![], mark: None, before: None, ..self.clone() },
                None => after.clone(),
            };
            let mut p = std::mem::replace(&mut now, next);
            if b.bare {
                // The change that is open goes on after the table.
                now.ins = p.ins;
            } else {
                p.mark = Some(Box::new(b.mark.clone()));
                v.push(Block::P(p));
            }
            v.extend(b.between.iter().cloned());
        }
        now.mark = self.mark.clone();
        now.pc = self.pc.clone();
        v.push(Block::P(now));
        if self.before.is_some() {
            // The change of format is of the one that gives its look to what is left.
            let mut open: Vec<Ins> = vec![];
            let k = v.iter().position(|b| {
                let Block::P(p) = b else { return false };
                let ins: Vec<Ins> = open.iter().chain(&p.ins).cloned().collect();
                open.clear();
                for i in &ins {
                    match i {
                        Ins::ChangeStart { .. } => open.push(i.clone()),
                        Ins::ChangeEnd(_) => drop(open.pop()),
                        _ => {}
                    }
                }
                stays(&ins)
            });
            let last = v.len() - 1;
            if let Block::P(p) = &mut v[k.unwrap_or(last)] {
                p.before = self.before.clone();
            }
        }
        Some(v)
    }
}

fn is_deleted(p: &Paragraph) -> bool {
    p.mark.as_ref().is_some_and(|m| m.kind == ChangeKind::Deleted)
}
/// Who deleted a whole table or index.
fn gone(b: &Block) -> Option<Mark> {
    match b {
        Block::T(t) => {
            let first = t.rows.first().and_then(|r| r.mark.as_deref())?;
            // If only some of its rows had been inserted, it is told in the text of each one: in one
            // piece, rejecting would leave them as if they had always been there.
            let all = t.float.is_none() && t.rows.iter().all(|r| r.mark.as_ref().is_some_and(|m| m.kind == ChangeKind::Deleted && m.inserted == first.inserted));
            all.then(|| first.clone())
        }
        Block::Index(x) => {
            // Word does not have the mark of the last end of the index: there is nothing to join.
            let all = |v: &[Block]| v.iter().enumerate().all(|(k, b)| matches!(b, Block::P(p) if (is_deleted(p) || k + 1 == v.len() && p.ins.iter().any(deletes)) && !stays(&p.ins)));
            let one = x.title.iter().chain(&x.blocks).find_map(|b| if let Block::P(p) = b { p.ins.iter().find(|i| deletes(i)) } else { None })?;
            change(one).filter(|_| all(&x.title) && all(&x.blocks))
        }
        _ => None,
    }
}
/// If an insertion can go from the end of paragraph `k` to the next one: there may be tables between
/// them, if they were inserted whole with it.
pub fn insertion_goes_on(bs: &[Block], k: usize) -> bool {
    let of = |b: &Block| if let Block::P(p) = b { p.mark.as_deref().cloned() } else { None };
    let (k, own) = (k + 1, bs.get(k).and_then(of));
    let inserted = |b: &&Block| {
        let Block::T(t) = b else { return false };
        let Some(m) = t.rows.first().and_then(|r| r.mark.as_deref()).filter(|m| m.kind == ChangeKind::Insertion && own.as_ref() == Some(m)) else { return false };
        let mut only = t.float.is_none() && t.rows.iter().all(|r| r.mark.as_deref() == Some(m));
        look(std::slice::from_ref(*b), &mut |p| only &= p.mark.as_deref().is_none_or(|x| x == m) && p.ins.iter().all(|i| change(i).is_none_or(|x| x == *m)));
        only
    };
    let n = bs.get(k..).map_or(0, |b| b.iter().take_while(inserted).count());
    matches!(bs.get(k + n), Some(Block::P(_)))
}
fn look(b: &[Block], f: &mut dyn FnMut(&Paragraph)) {
    for x in b {
        match x {
            Block::P(p) => f(p),
            Block::T(t) => t.rows.iter().flat_map(|r| &r.cells).for_each(|c| look(&c.blocks, f)),
            Block::Index(x) => {
                look(&x.title, f);
                look(&x.blocks, f);
            }
            Block::Open(_) | Block::Close(_) => {}
        }
    }
}
/// If something deleted has in it a change of format: ODF has no place for it there.
pub fn formats_in_deleted(b: &[Block]) -> bool {
    // Nor for more than one in the paragraphs that are one without their deleted ends.
    let (mut joined, mut kept, mut told) = (false, false, None);
    let more = b.iter().any(|b| {
        let Block::P(p) = b else { return false };
        if !joined {
            (kept, told) = (false, None);
        }
        let lost = joined && if kept { p.before.is_some() && told != Some(&p.before) } else { told.is_some_and(|t| t.is_some() && *t != p.before) };
        if !kept {
            (kept, told) = (stays(&p.ins), Some(&p.before));
        }
        joined = is_deleted(p);
        lost
    });
    more || b.iter().any(|b| match b {
        Block::P(p) => formats_deleted(&p.ins),
        Block::T(t) => t.rows.iter().any(|r| {
            let mut any = false;
            if r.mark.as_ref().is_some_and(|m| m.kind == ChangeKind::Deleted) {
                r.cells.iter().for_each(|c| look(&c.blocks, &mut |p| any |= p.before.is_some() || p.ins.iter().any(|i| matches!(i, Ins::FormatStart(_)))));
            }
            any || r.cells.iter().any(|c| formats_in_deleted(&c.blocks))
        }),
        Block::Index(x) => formats_in_deleted(&x.title) || formats_in_deleted(&x.blocks),
        Block::Open(_) | Block::Close(_) => false,
    })
}
fn formats_deleted(ins: &[Ins]) -> bool {
    let mut open = vec![];
    ins.iter().any(|i| {
        match i {
            Ins::ChangeStart { .. } => open.push(deletes(i)),
            Ins::ChangeEnd(_) => drop(open.pop()),
            Ins::FormatStart(_) => return open.contains(&true),
            _ => {}
        }
        false
    })
}
fn deletes(i: &Ins) -> bool {
    matches!(i, Ins::ChangeStart { kind: ChangeKind::Deleted, .. })
}
/// If something of it is not deleted.
pub fn stays(ins: &[Ins]) -> bool {
    outside(ins, ChangeKind::Deleted)
}
/// Who inserted or deleted a whole row: LibreOffice does not say it apart from its text.
pub fn of_row(r: &Row) -> Option<Box<Mark>> {
    let (mut first, mut all) = (None, true);
    r.cells.iter().for_each(|c| look(&c.blocks, &mut |p| {
        if first.is_none() {
            first = p.ins.iter().find_map(change);
        }
    }));
    let m = first?;
    r.cells.iter().for_each(|c| look(&c.blocks, &mut |p| all &= !outside(&p.ins, m.kind)));
    all.then(|| Box::new(m))
}
/// Who inserted a whole index: ODF only says it of the text of each paragraph.
pub fn of_index(x: &Index) -> Option<Mark> {
    let all = || x.title.iter().chain(&x.blocks);
    let first = all().find_map(|b| if let Block::P(p) = b { p.ins.iter().find_map(change) } else { None }).filter(|m| m.kind == ChangeKind::Insertion)?;
    let of_it = |p: &Paragraph| p.ins.iter().filter_map(change).all(|m| m == first) && p.ins.iter().any(|i| change(i).is_some()) && !outside(&p.ins, ChangeKind::Insertion);
    all().all(|b| matches!(b, Block::P(p) if of_it(p))).then_some(first)
}
/// Who inserted or deleted all that is in a link, or in a form field, that begins outside of any change.
pub fn of_link(ins: &[Ins]) -> Option<Mark> {
    let end = ins.iter().position(|i| matches!(i, Ins::LinkEnd | Ins::LinkStart(_) | Ins::FormEnd)).unwrap_or(ins.len());
    let first = ins[..end].iter().find_map(change)?;
    let one = ins[..end].iter().filter_map(change).all(|m| m == first) && !outside(&ins[..end], first.kind);
    one.then_some(first)
}
/// If something of it is not in a change of that kind.
pub fn outside(ins: &[Ins], of: ChangeKind) -> bool {
    let mut open = vec![];
    // A control is as what is in it, and one with nothing is not in the change.
    let mut bare = false;
    ins.iter().any(|i| {
        match i {
            Ins::ChangeStart { kind, inserted, .. } => open.push(*kind == of || of == ChangeKind::Insertion && inserted.is_some()),
            Ins::ChangeEnd(_) => {
                open.pop();
            }
            Ins::Text { t, .. } => {
                bare &= t.is_empty();
                return !t.is_empty() && !open.contains(&true);
            }
            Ins::FormStart(_) => bare = !open.contains(&true),
            Ins::FormEnd => return std::mem::take(&mut bare),
            Ins::BookmarkStart(_) | Ins::BookmarkEnd(_) | Ins::CommentStart(_) | Ins::CommentEnd(_) | Ins::FormatStart(_) | Ins::FormatEnd | Ins::LinkStart(_) | Ins::LinkEnd | Ins::RubyStart(_) | Ins::RubyEnd | Ins::DeletedBreak(_) => {}
            _ => {
                bare = false;
                return !open.contains(&true);
            }
        }
        false
    })
}

pub fn change(i: &Ins) -> Option<Mark> {
    match i {
        Ins::ChangeStart { kind, author, date, inserted, .. } => Some(Mark { kind: *kind, author: author.clone(), date: date.clone(), inserted: inserted.clone() }),
        _ => None,
    }
}
fn cut(p: &Paragraph) -> bool {
    p.ins.iter().any(|i| matches!(i, Ins::Break(Break::Page | Break::Column, _)))
}

/// The last paragraph that is one with what starts at `from`, once what is deleted goes away, if
/// there is one after it: with the sections that start or end in between whole. `left` is what can
/// still be looked at: nothing joins the tables of a long run, and each one would look at the rest.
fn last_one(bs: &[Block], from: usize, left: &mut usize) -> Option<usize> {
    let (mut depth, mut last) = (0usize, None);
    for (k, b) in bs.iter().enumerate().skip(from) {
        *left = left.checked_sub(1 + if let Block::T(t) = b { t.rows.len() } else { 0 })?;
        match b {
            Block::P(p) => {
                if cut(p) {
                    break;
                }
                if depth == 0 && k > from {
                    last = Some(k);
                }
                if !is_deleted(p) {
                    break;
                }
            }
            Block::Open(_) => depth += 1,
            Block::Close(_) => match depth.checked_sub(1) {
                Some(d) => depth = d,
                None => break,
            },
            b if gone(b).is_none() => break,
            _ => {}
        }
    }
    last
}

/// If there is a paragraph at `k`, or there will be once what is deleted goes away.
pub fn goes_on(bs: &[Block], k: usize) -> bool {
    match bs.get(k) {
        Some(Block::P(_)) => true,
        // A section that ends or starts there.
        Some(Block::Open(_) | Block::Close(_)) => bs[k..].iter().any(|b| matches!(b, Block::P(_))),
        Some(b) => gone(b).is_some() && {
            // The first one is enough.
            let end = bs[k..].iter().position(|b| matches!(b, Block::P(_))).map_or(bs.len(), |n| k + n + 1);
            last_one(&bs[..end], k, &mut { usize::MAX }).is_some()
        },
        None => false,
    }
}

/// The paragraphs whose end is deleted joined with the next one, as ODF has them, with the deleted
/// tables between them. Not those with a page break inside, where the paragraph is cut. `None` if
/// there are none.
pub fn at_deleted_ends(bs: &[Block]) -> Option<Vec<Block>> {
    if !bs.iter().any(|b| matches!(b, Block::P(p) if is_deleted(p)) || gone(b).is_some()) {
        return None;
    }
    let mut v: Vec<Block> = Vec::with_capacity(bs.len());
    let (mut k, mut left) = (0, MAX_LOOKED_AT.max(4 * bs.len()));
    while k < bs.len() {
        let gone = gone(&bs[k]);
        let end = if gone.is_some() || matches!(&bs[k], Block::P(p) if is_deleted(p)) { last_one(bs, k, &mut left) } else { None };
        let next = |from: usize| (from..=end?).find(|n| matches!(bs[*n], Block::P(_)));
        let mut a = match (&bs[k], &gone, next(k)) {
            (Block::P(p), ..) => p.clone(),
            // A deleted table with no deleted paragraph before it.
            (_, Some(m), Some(n)) => {
                let Block::P(b) = &bs[n] else { return None };
                let mut p = Paragraph { ins: vec![], ..b.clone() };
                p.ins.push(m.start(0));
                p.ins.push(Ins::DeletedBreak(Box::new(DeletedBreak { mark: m.clone(), next: None, was: None, between: unmarked(&bs[k..n]), bare: true })));
                let goes_on = b.ins.first().and_then(change).as_ref() == Some(m);
                if !goes_on {
                    p.ins.push(Ins::ChangeEnd(0));
                }
                p.ins.extend(b.ins.iter().skip(goes_on as usize).cloned());
                k = n;
                p
            }
            (b, ..) => {
                v.push(b.clone());
                k += 1;
                continue;
            }
        };
        k += 1;
        let mut last = a.ins.iter().rev().find_map(change);
        let mut kept = stays(&a.ins);
        let mut alone = !a.ins.iter().any(|i| matches!(i, Ins::DeletedBreak(b) if !b.bare));
        while let Some(n) = next(k) {
            let Block::P(b) = &bs[n] else { break };
            let Some(m) = a.mark.take() else { break };
            // With the text deleted before and after it by the same person, it is one change.
            if last.as_ref() == Some(&*m) && matches!(a.ins.last(), Some(Ins::ChangeEnd(_))) {
                a.ins.pop();
            } else {
                a.ins.push(m.start(0));
            }
            // With nothing left of the first one, what stays is as the second.
            // Only one of them can tell its change of format: the others are as if it was rejected.
            let (mut was, next) = (None, if kept { Look::before(b) } else { Look::of(b) });
            if !kept {
                was = alone.then(|| Look::before(&a));
                a = Paragraph { ins: a.ins, mark: None, ..b.clone() };
            }
            let goes_on = b.ins.first().and_then(change).as_ref() == Some(&*m);
            last = b.ins.iter().rev().find_map(change).or_else(|| Some((*m).clone()));
            a.ins.push(Ins::DeletedBreak(Box::new(DeletedBreak { mark: *m, next: Some(next), was, between: unmarked(&bs[k..n]), bare: false })));
            alone = false;
            if !goes_on {
                a.ins.push(Ins::ChangeEnd(0));
            }
            a.ins.extend(b.ins.iter().skip(goes_on as usize).cloned());
            kept |= stays(&b.ins);
            a.pc = b.pc.clone();
            a.mark = b.mark.clone();
            k = n + 1;
        }
        v.push(Block::P(a));
    }
    Some(v)
}

fn each(b: &mut [Block], row: &mut dyn FnMut(&mut Row), f: &mut dyn FnMut(&mut Paragraph)) {
    for x in b {
        match x {
            Block::P(p) => f(p),
            Block::T(t) => {
                for r in &mut t.rows {
                    row(r);
                    r.cells.iter_mut().for_each(|c| each(&mut c.blocks, row, f));
                }
            }
            Block::Index(x) => {
                each(&mut x.title, row, f);
                each(&mut x.blocks, row, f);
            }
            Block::Open(_) | Block::Close(_) => {}
        }
    }
}
fn is_mark(i: &Ins) -> bool {
    matches!(i, Ins::ChangeStart { .. } | Ins::ChangeEnd(_) | Ins::FormatStart(_) | Ins::FormatEnd)
}
/// Without the marks of having been inserted: the changes of format are kept.
pub fn not_inserted(t: &Table) -> Table {
    let mut v = [Block::T(t.clone())];
    each(&mut v, &mut |r| r.mark = None, &mut |p| {
        p.ins.retain(|i| !matches!(i, Ins::ChangeStart { .. } | Ins::ChangeEnd(_)));
        p.mark = None;
    });
    let [Block::T(t)] = v else { unreachable!() };
    t
}
/// Without the marks of each piece: the deletion they are in says it once.
fn unmarked(b: &[Block]) -> Vec<Block> {
    let mut v = b.to_vec();
    each(&mut v, &mut |r| r.mark = None, &mut |p| {
        p.ins.retain(|i| !is_mark(i));
        (p.mark, p.before) = (None, None);
    });
    v
}
/// With a mark in each piece, as Word has them.
pub fn strike(b: &mut [Block], m: &Mark, id: &mut usize) {
    let mark = || Some(Box::new(m.clone()));
    each(b, &mut |r| r.mark = mark(), &mut |p| {
        p.ins.retain(|i| !is_mark(i));
        (p.mark, p.before) = (mark(), None);
        if !p.ins.is_empty() {
            p.ins.insert(0, m.start(*id));
            p.ins.push(Ins::ChangeEnd(*id));
            *id += 1;
        }
    });
}

/// Each deletion with only what can go apart from the text: half a link, bookmark or comment, and
/// the fields to fill in, go after it. `None` if there are no deletions.
pub fn told_apart(ins: &[Ins]) -> Option<Vec<Ins>> {
    if !ins.iter().any(deletes) {
        return None;
    }
    let mut v = Vec::with_capacity(ins.len());
    let (mut link, mut k) = (false, 0);
    while k < ins.len() {
        let x = &ins[k];
        k += 1;
        match x {
            Ins::LinkStart(_) => link = true,
            Ins::LinkEnd => link = false,
            _ => {}
        }
        if !deletes(x) {
            v.push(x.clone());
            continue;
        }
        let (mut depth, begin) = (1, k);
        while k < ins.len() && depth > 0 {
            match &ins[k] {
                Ins::ChangeStart { .. } => depth += 1,
                Ins::ChangeEnd(_) => depth -= 1,
                _ => {}
            }
            k += 1;
            if depth == 0 {
                // Word cuts a deletion at each bookmark, comment and link there is in it.
                let next = ins[k..].iter().position(|i| !is_start(i) && !is_end(i));
                if let Some(n) = next.map(|n| k + n).filter(|n| change(&ins[*n]).is_some_and(|m| Some(m) == change(x))) {
                    (depth, k) = (1, n + 1);
                }
            }
        }
        // And those that start just before it and end just after it are of what is deleted.
        let before = v.iter().rev().take(16).take_while(|i| is_start(i)).count();
        let after = ins[k..].iter().take(16).take_while(|i| is_end(i)).count();
        let mut inner = v.split_off(v.len() - before);
        inner.extend_from_slice(&ins[begin..k]);
        inner.extend_from_slice(&ins[k..k + after]);
        k += after;
        let no_links = link && !inner[..before].iter().any(|i| matches!(i, Ins::LinkStart(_)));
        let mut whole = pairs(&inner, no_links || inner.iter().any(|i| matches!(i, Ins::FormStart(_) | Ins::FormEnd)));
        let own = inner.split_off(before);
        let mut moved = vec![];
        for (i, whole) in inner.into_iter().zip(whole.drain(..before)) {
            if whole { &mut moved } else { &mut v }.push(i);
        }
        v.push(x.clone());
        v.append(&mut moved);
        let mut out = vec![];
        for (i, whole) in own.iter().zip(whole) {
            match i {
                Ins::ChangeStart { .. } | Ins::ChangeEnd(_) | Ins::FormatStart(_) | Ins::Break(Break::Page | Break::Column, _) => {}
                Ins::FormStart(_) | Ins::FormEnd | Ins::FormatEnd => out.push(i.clone()),
                Ins::LinkStart(_) | Ins::LinkEnd | Ins::BookmarkStart(_) | Ins::BookmarkEnd(_) | Ins::CommentStart(_) | Ins::CommentEnd(_) if !whole => {
                    match i {
                        Ins::LinkStart(_) => link = true,
                        Ins::LinkEnd => link = false,
                        _ => {}
                    }
                    out.push(i.clone());
                }
                _ => {
                    // The whole link went in there.
                    link &= !matches!(i, Ins::LinkEnd);
                    v.push(i.clone());
                }
            }
        }
        v.push(Ins::ChangeEnd(0));
        v.extend(out);
    }
    Some(v)
}
fn is_start(i: &Ins) -> bool {
    matches!(i, Ins::LinkStart(_) | Ins::BookmarkStart(_) | Ins::CommentStart(_))
}
fn is_end(i: &Ins) -> bool {
    matches!(i, Ins::LinkEnd | Ins::BookmarkEnd(_) | Ins::CommentEnd(_))
}
/// Which starts and ends have the other one in there too.
fn pairs(ins: &[Ins], no_links: bool) -> Vec<bool> {
    let mut whole = vec![false; ins.len()];
    let mut link = None;
    let mut names: HashMap<&str, usize> = HashMap::new();
    let mut comments: HashMap<usize, usize> = HashMap::new();
    for (k, i) in ins.iter().enumerate() {
        let start = match i {
            Ins::LinkStart(_) if !no_links => {
                link = Some(k);
                None
            }
            Ins::LinkEnd => link.take(),
            // It cannot be in two paragraphs.
            Ins::DeletedBreak(_) => {
                link = None;
                None
            }
            Ins::BookmarkStart(n) => {
                names.insert(n, k);
                None
            }
            Ins::BookmarkEnd(n) => names.remove(n.as_str()),
            Ins::CommentStart(n) => {
                comments.insert(*n, k);
                None
            }
            Ins::CommentEnd(n) => comments.remove(n),
            _ => None,
        };
        if let Some(s) = start {
            (whole[s], whole[k]) = (true, true);
        }
    }
    whole
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mark() -> Option<Box<Mark>> {
        Some(Box::new(Mark { kind: ChangeKind::Deleted, author: "Ana".into(), date: String::new(), inserted: None }))
    }
    fn table() -> Block {
        let row = Row { mark: mark(), cells: vec![Cell::default()], ..Default::default() };
        Block::T(Table { rows: vec![row], ..Default::default() })
    }
    /// Deleted tables with no paragraph after them: each one looks at all the others.
    #[test]
    fn many_deleted_tables() {
        let t = testdir::CpuTimer::start();
        let n = 60_000;
        let mut b: Vec<Block> = (0..n).map(|_| table()).collect();
        assert_eq!(at_deleted_ends(&b).unwrap().len(), n);
        // With a paragraph after each one, all of them are one.
        let p = |mark| Block::P(Paragraph { mark, ..Default::default() });
        b = (0..n).flat_map(|_| [p(mark()), table()]).collect();
        assert!((0..n).all(|k| k + 1 == n || goes_on(&b, 2 * k + 1)) && !goes_on(&b, 2 * n - 1));
        b.push(p(None));
        let v = at_deleted_ends(&b).unwrap();
        assert_eq!(v.len(), 1);
        let Block::P(p) = &v[0] else { panic!("not a paragraph") };
        assert_eq!(p.at_deleted_breaks().unwrap().len(), 2 * n + 1);
        assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
        println!("{:?}", t.elapsed());
    }
}
