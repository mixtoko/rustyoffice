//! Comments and bookmarks when the text they are on is deleted, cut or pasted: they go with it.
use super::*;

/// What is on a stretch of text: whether it is a bookmark, and its number.
pub(crate) type Anchor = (bool, String);

/// Where one begins or ends, and which: `Some((bookmark, begins, number))`.
fn end_of_anchor(x: &Elem) -> Option<(bool, bool, String)> {
    let (bookmark, begins) = match x.local() {
        "bookmarkStart" => (true, true),
        "bookmarkEnd" => (true, false),
        "commentRangeStart" => (false, true),
        "commentRangeEnd" => (false, false),
        _ => return None,
    };
    Some((bookmark, begins, x.attr("id")?))
}
fn is_seen(x: &Elem) -> bool {
    match x.local() {
        "t" | "delText" | "instrText" => !x.text().is_empty(),
        l => matches!(l, "tab" | "br" | "cr" | "sym" | "drawing" | "pict" | "object" | "fldChar" | "oMath" | "ptab" | "noBreakHyphen") || is_note(x),
    }
}
/// The ones of a paragraph that begin and end with nothing between.
pub(super) fn empty_anchors(p: &Elem) -> HashSet<Anchor> {
    empty_in(std::iter::once(p))
}
/// The same among some elements that go one after the other.
pub(crate) fn empty_in<'a>(v: impl Iterator<Item = &'a Elem>) -> HashSet<Anchor> {
    let (mut seen, mut begun, mut empty) = (0u32, HashMap::new(), HashSet::new());
    v.for_each(|p| p.walk(&mut |x| {
        seen += is_seen(x) as u32;
        match end_of_anchor(x) {
            Some((b, true, id)) => {
                begun.insert((b, id), seen);
            }
            Some((b, false, id)) => {
                let k = (b, id);
                if begun.get(&k) == Some(&seen) {
                    empty.insert(k);
                }
            }
            None => {}
        }
    }));
    empty
}
/// Removes those that have been left empty, with the sign of the comments; not the ones that were.
pub(super) fn drop_emptied(p: &mut Elem, before: &HashSet<Anchor>) {
    drop_anchors(p, &empty_anchors(p).difference(before).cloned().collect());
}
/// The ones that deleting a stretch of a paragraph would leave empty.
pub(super) fn emptied_by(p: &Elem, f: &[Font], a: u32, b: u32) -> HashSet<Anchor> {
    let mut any = false;
    if a < b {
        p.walk(&mut |x| any |= end_of_anchor(x).is_some());
    }
    if !any {
        return HashSet::new();
    }
    let mut q = p.clone();
    delete_in(&mut q, f, a, b);
    empty_anchors(&q).difference(&empty_anchors(p)).cloned().collect()
}
pub(crate) fn drop_anchors(p: &mut Elem, gone: &HashSet<Anchor>) {
    if gone.is_empty() {
        return;
    }
    let of = |x: &Elem| match end_of_anchor(x) {
        Some((b, _, id)) => gone.contains(&(b, id)),
        None => x.is("commentReference") && x.attr("id").is_some_and(|i| gone.contains(&(false, i))),
    };
    p.walk_mut(&mut |x| {
        let is_run = |h: &Child| matches!(h, Child::E(r) if r.is("r") && r.elems().any(|y| y.is("commentReference") && of(y)) && r.elems().all(|y| matches!(y.local(), "rPr" | "commentReference")));
        x.children.retain(|h| !is_run(h) && !matches!(h, Child::E(y) if of(y)));
    });
}
/// Of what is deleted whole, the ends of the ones whose other end is somewhere else, and the sign
/// of the comments that end there: without it there is no comment.
pub(super) fn half_anchors(gone: &[Child]) -> Vec<Child> {
    let mut v: Vec<(Anchor, Elem)> = vec![];
    let mut signs: HashMap<String, Elem> = HashMap::new();
    for h in gone {
        let Child::E(e) = h else { continue };
        e.walk(&mut |x| {
            if let Some(id) = x.child("commentReference").filter(|_| x.is("r")).and_then(|c| c.attr("id")) {
                let mut r = x.clone();
                r.children.retain(|h| matches!(h, Child::E(y) if matches!(y.local(), "rPr" | "commentReference")));
                signs.insert(id, r);
            }
            let Some((b, begins, id)) = end_of_anchor(x) else { return };
            let k = (b, id);
            match v.iter().position(|y| y.0 == k).filter(|_| !begins) {
                Some(i) => drop(v.remove(i)),
                None => v.push((k, x.clone())),
            }
        });
    }
    let sign = |k: &Anchor, x: &Elem, signs: &mut HashMap<String, Elem>| if k.0 || !x.is("commentRangeEnd") { None } else { signs.remove(&k.1) };
    v.into_iter().flat_map(|(k, x)| [sign(&k, &x, &mut signs).map(Child::E), Some(Child::E(x))].into_iter().rev().flatten().collect::<Vec<_>>()).collect()
}

/// The comments and bookmarks that end in some blocks: each with whether it begins there too, and
/// its end, with the sign if it is a comment.
pub(crate) struct Ends(Vec<(Anchor, bool, Vec<Child>)>);

impl Ends {
    pub(crate) fn of(v: &[Child]) -> Ends {
        let (mut ends, mut begun, mut signs) = (vec![], HashSet::new(), HashMap::new());
        for h in v {
            let Child::E(e) = h else { continue };
            e.walk(&mut |x| {
                if let Some(id) = x.child("commentReference").filter(|_| x.is("r")).and_then(|c| c.attr("id")) {
                    let mut r = x.clone();
                    r.children.retain(|h| matches!(h, Child::E(y) if matches!(y.local(), "rPr" | "commentReference")));
                    signs.insert(id, r);
                }
                match end_of_anchor(x) {
                    Some((b, true, id)) => drop(begun.insert((b, id))),
                    Some((b, false, id)) => ends.push(((b, id), x.clone())),
                    None => {}
                }
            });
        }
        let with_sign = |(k, x): (Anchor, Elem)| {
            let sign = if k.0 { None } else { signs.remove(&k.1) };
            (k.clone(), begun.contains(&k), [Some(x), sign].into_iter().flatten().map(Child::E).collect())
        };
        Ends(ends.into_iter().map(with_sign).collect())
    }
    /// What is to be put back once the blocks are these others: of the ones that still begin, there
    /// or before, those that would end nowhere.
    pub(crate) fn missing(self, now: &[Child]) -> Vec<Child> {
        let mut there = HashSet::new();
        for h in now {
            if let Child::E(e) = h {
                e.walk(&mut |x| there.extend(end_of_anchor(x)));
            }
        }
        let has = |k: &Anchor, begins| there.contains(&(k.0, begins, k.1.clone()));
        self.0.into_iter().filter(|(k, begun, _)| !has(k, false) && (!begun || has(k, true))).flat_map(|x| x.2).collect()
    }
}

/// The numbers of the bookmarks with something in them that is not struck out.
fn with_text(root: &Elem) -> HashSet<String> {
    fn go(e: &Elem, seen: &mut u32, begun: &mut HashMap<String, u32>, v: &mut HashSet<String>) {
        for x in e.elems().filter(|x| !matches!(x.local(), "del" | "moveFrom")) {
            match end_of_anchor(x) {
                Some((true, true, id)) => begun.extend([(id, *seen)]),
                Some((true, false, id)) if begun.get(&id).is_some_and(|k| k < seen) => v.extend([id]),
                _ => {
                    *seen += is_seen(x) as u32;
                    go(x, seen, begun, v);
                }
            }
        }
    }
    let mut v = HashSet::new();
    go(root, &mut 0, &mut HashMap::new(), &mut v);
    v
}

/// The name of a bookmark in what has been moved with the changes tracked, while the one of the text
/// that is struck out has its own: the number tells apart those moved more than once. Hidden, as all
/// that begin so.
const MOVED: &str = "_Mv";
/// The longest name that Word takes.
const LONGEST: usize = 40;

/// Of a name like that, its number and the name it is to have.
pub(super) fn moved_name(n: &str) -> Option<(u32, &str)> {
    let (k, name) = n.get(..MOVED.len()).filter(|m| m.eq_ignore_ascii_case(MOVED)).map(|_| &n[MOVED.len()..])?.split_once('_')?;
    Some((k.parse().ok()?, name)).filter(|x| !x.1.is_empty())
}

impl Editor {
    fn walk_names(&self, f: &mut dyn FnMut(&Elem, String)) {
        for r in std::iter::once(&self.tree.root).chain(self.others.iter().map(|p| &p.tree.root)) {
            r.walk(&mut |x| if x.is("bookmarkStart") {
                if let Some(n) = x.attr("name") {
                    f(x, n);
                }
            });
        }
    }
    /// With the changes tracked, what is moved is in two places until that is decided, and a name can
    /// only be in one: that of what is new is another, until it is the only one. `struck` if what was
    /// moved is struck out already: a bookmark that still has something else stays with it.
    pub(super) fn names_to_move(&mut self, new: &mut [Elem], struck: bool) {
        let mut any = false;
        new.iter().for_each(|y| y.walk(&mut |x| any |= x.is("bookmarkStart")));
        if !any || !self.doc.track_changes {
            return;
        }
        let (mut taken, mut were) = (HashSet::new(), HashSet::new());
        self.walk_names(&mut |x, n| {
            were.extend(x.attr("id").filter(|_| moved_name(&n).is_some()));
            taken.insert(n.to_lowercase());
        });
        let mut there = HashSet::new();
        let mut stay = if struck { empty_in(new.iter()) } else { HashSet::new() };
        if struck {
            let live: HashSet<String> = std::iter::once(&self.tree.root).chain(self.others.iter().map(|p| &p.tree.root)).flat_map(with_text).collect();
            // Pasted more than once, the first one has it.
            self.walk_names(&mut |x, n| if let Some((_, n)) = moved_name(&n) {
                if x.attr("id").is_some_and(|id| live.contains(&id)) {
                    there.insert(n.to_lowercase());
                }
            });
            stay.extend(live.into_iter().map(|id| (true, id)));
        }
        for y in new {
            y.walk_mut(&mut |x| {
                let Some(n) = x.attr("name").filter(|n| x.is("bookmarkStart") && taken.contains(&n.to_lowercase())) else { return };
                if x.attr("id").is_some_and(|id| stay.contains(&(true, id))) {
                    return;
                }
                let name = moved_name(&n).map_or(n.as_str(), |m| m.1);
                if there.contains(&name.to_lowercase()) {
                    return;
                }
                let free = (1u32..).map(|k| format!("{MOVED}{k}_{name}")).find(|n| !taken.contains(&n.to_lowercase()));
                if let Some(n) = free.filter(|n| n.chars().count() <= LONGEST) {
                    taken.insert(n.to_lowercase());
                    x.set_attr("name", &n);
                }
            });
        }
        self.names_moved = Some(were);
    }
    /// The bookmarks with a name of what was moved: each with whether there is nothing in it.
    pub(super) fn moved_names(&self) -> Option<HashMap<String, bool>> {
        let mut v = HashMap::new();
        self.walk_names(&mut |x, n| if moved_name(&n).is_some() { v.extend([(x.attr("id").unwrap_or_default(), false)]) });
        if v.is_empty() {
            return None;
        }
        for (bookmark, id) in empty_in([&self.tree.root].into_iter().chain(self.others.iter().map(|p| &p.tree.root))) {
            if let Some(e) = v.get_mut(&id).filter(|_| bookmark) {
                *e = true;
            }
        }
        Some(v)
    }
    /// Once some changes are decided: those that have been left with nothing in them go, as what they
    /// were on is again where it was.
    pub(super) fn drop_moved(&mut self, before: Option<HashMap<String, bool>>) {
        let (before, now) = (before.unwrap_or_default(), self.moved_names().unwrap_or_default());
        self.names_moved = Some(before.keys().cloned().collect());
        let gone: HashSet<String> = now.into_iter().filter(|(id, empty)| *empty && before.get(id) == Some(&false)).map(|x| x.0).collect();
        if gone.is_empty() {
            return;
        }
        self.drop_bookmarks(&gone);
    }
    pub(super) fn drop_bookmarks(&mut self, gone: &HashSet<String>) {
        let mut these = vec![];
        for r in [&self.tree.root].into_iter().chain(self.others.iter().map(|p| &p.tree.root)) {
            r.walk(&mut |x| if matches!(end_of_anchor(x), Some((true, _, id)) if gone.contains(&id)) { these.push(x.id) });
        }
        these.into_iter().for_each(|id| self.change_elem(id, None));
    }
    /// The bookmarks of what was moved have their name again, once nothing else has it. `were` are
    /// those there were: if only the end of one is left, it goes too.
    pub(super) fn names_back(&mut self, mut were: HashSet<String>) {
        if !were.is_empty() {
            self.walk_names(&mut |x, _| if let Some(id) = x.attr("id") { drop(were.take(&id)) });
            if !were.is_empty() {
                self.drop_bookmarks(&were);
            }
        }
        let mut moved: Vec<(u32, String, Elem)> = vec![];
        self.walk_names(&mut |x, n| if let Some((k, n)) = moved_name(&n) { moved.push((k, n.to_string(), x.clone())) });
        if moved.is_empty() {
            return;
        }
        let mut taken: HashSet<String> = HashSet::new();
        self.walk_names(&mut |_, n| taken.extend([n.to_lowercase()]));
        // The last place it was moved to, if there are several.
        moved.sort_by_key(|m| std::cmp::Reverse(m.0));
        for (_, name, mut x) in moved {
            if taken.insert(name.to_lowercase()) {
                x.set_attr("name", &name);
                self.change_elem(x.id, Some(x));
            }
        }
    }
    /// Copied text leaves behind what may only be once in a document, but what was cut takes it
    /// along: a bookmark whose name is free, and a comment that is not in the text any more.
    pub(super) fn own_anchors(&mut self, v: &mut [Elem], in_body: bool) {
        let (mut begin, mut end) = (HashMap::new(), HashSet::new());
        v.iter().for_each(|y| y.walk(&mut |x| match end_of_anchor(x) {
            Some((b, true, id)) => drop(begin.insert((b, id), x.attr("name").unwrap_or_default())),
            Some((b, false, id)) => drop(end.insert((b, id))),
            None => {}
        }));
        begin.retain(|k, _| end.contains(k));
        if !begin.is_empty() {
            // The names and the comments there are already: each one is looked up once.
            let (mut texts, mut names, mut here) = (HashSet::new(), HashSet::new(), HashSet::new());
            for r in std::iter::once(&self.tree.root).chain(self.others.iter().map(|p| &p.tree.root)) {
                r.walk(&mut |x| match x.local() {
                    "bookmarkStart" => names.extend(x.attr("name")),
                    "commentReference" | "commentRangeStart" => here.extend(x.attr("id")),
                    "comment" => texts.extend(x.attr("id")),
                    _ => {}
                });
            }
            begin.retain(|k, name| if k.0 { !name.is_empty() && !names.contains(name) } else { in_body && texts.contains(&k.1) && !here.contains(&k.1) });
        }
        // The numbers of the bookmarks are those of the changes too: they get new ones.
        let mut numbers: HashMap<Anchor, String> = HashMap::new();
        for k in begin.into_keys() {
            let id = if k.0 { self.annotation_id() } else { k.1.clone() };
            numbers.insert(k, id);
        }
        for y in v {
            y.walk_mut(&mut |z| {
                z.children.retain_mut(|h| {
                    let Child::E(x) = h else { return true };
                    let k = match end_of_anchor(x) {
                        Some((b, _, id)) => (b, id),
                        None if x.is("commentReference") => (false, x.attr("id").unwrap_or_default()),
                        None => return true,
                    };
                    let Some(id) = numbers.get(&k) else { return false };
                    if let Some((name, _)) = x.attributes().into_iter().find(|a| a.0 == "id" || a.0.ends_with(":id")) {
                        x.set_attr(&name, id);
                    }
                    true
                });
                z.remove_attr("paraId");
                z.remove_attr("textId");
            });
        }
    }
    /// The place of each note in the text: whether it is an endnote, and its number.
    pub(super) fn order_of_notes(&self) -> HashMap<(bool, String), usize> {
        let mut order = HashMap::new();
        if self.others.iter().any(|p| matches!(p.tree.root.local(), "footnotes" | "endnotes")) {
            self.tree.root.walk(&mut |x| {
                if let Some(id) = x.attr("id").filter(|_| is_note(x)) {
                    let n = order.len();
                    order.entry((x.is("endnoteReference"), id)).or_insert(n);
                }
            });
        }
        order
    }
}
/// The numbers for the notes of a part to go up as the text has them, if they do not: the same ones,
/// given to others. Each with whether it is an endnote.
pub(super) fn in_sequence(root: &Elem, order: &HashMap<(bool, String), usize>) -> Option<Vec<((bool, String), String)>> {
    let end = root.is("endnotes");
    if !end && !root.is("footnotes") {
        return None;
    }
    let notes = root.elems().filter(|x| matches!(x.local(), "footnote" | "endnote") && x.attr("type").is_none_or(|t| t == "normal"));
    let mut v = notes.map(|x| x.attr("id").and_then(|i| Some((order.get(&(end, i.clone())).copied().unwrap_or(usize::MAX), i.parse::<i64>().ok()?, i)))).collect::<Option<Vec<_>>>()?;
    v.light_sort_by_key(|x| x.0);
    // Those without a mark are not looked at, if the others are right.
    let marked = v.partition_point(|x| x.0 < usize::MAX);
    if v[..marked].is_sorted_by_key(|x| x.1) {
        return None;
    }
    let mut numbers: Vec<(i64, String)> = v.iter().map(|x| (x.1, x.2.clone())).collect();
    numbers.light_sort();
    if numbers.windows(2).any(|w| w[0].0 == w[1].0) {
        return None;
    }
    Some(v.into_iter().zip(numbers).map(|(x, n)| ((end, x.2), n.1)).collect())
}
/// Gives other numbers to the notes and to their marks.
pub(super) fn renumber(root: &mut Elem, numbers: &HashMap<(bool, String), String>) {
    root.walk_mut(&mut |x| {
        let end = match x.local() {
            "footnote" | "footnoteReference" => false,
            "endnote" | "endnoteReference" => true,
            _ => return,
        };
        if let Some((name, old)) = x.attributes().into_iter().find(|a| a.0 == "id" || a.0.ends_with(":id")) {
            if let Some(new) = numbers.get(&(end, old.to_string())).filter(|n| **n != *old) {
                x.set_attr(&name, new);
            }
        }
    });
}
/// Sorts the notes of a part as the text has them, if they are not: so does Word, and LibreOffice
/// sometimes gives the first mark the first note that is written. The ones that are for the lines above
/// the notes stay first, and last the ones that nothing marks.
pub(super) fn put_in_order(t: &mut std::borrow::Cow<Tree>, order: &HashMap<(bool, String), usize>) -> bool {
    let last = t.root.is("endnotes");
    if !last && !t.root.is("footnotes") {
        return false;
    }
    let place = |h: &Child| match h {
        Child::E(x) if matches!(x.local(), "footnote" | "endnote") && x.attr("type").is_none_or(|t| t == "normal") => x.attr("id").and_then(|i| order.get(&(last, i)).copied()).map_or(usize::MAX, |n| n + 1),
        _ => 0,
    };
    let sorted = t.root.children.iter().map(place).is_sorted();
    if !sorted {
        t.to_mut().root.children.sort_by_cached_key(place);
    }
    !sorted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notes_are_written_in_the_order_of_the_text() {
        let mut e = Editor::blank();
        let p = e.start().p;
        let at = |i| (TextPos { p, i }, TextPos { p, i });
        e.write(at(0), "one two three", &[]).unwrap();
        // The last one first, and the one in the middle at the end.
        for (i, text) in [(13, "third"), (3, "first"), (8, "second"), (0, "gone")] {
            let s = e.insert_note(at(i), false).unwrap();
            e.write(s, text, &[]).unwrap();
        }
        e.delete((TextPos { p, i: 0 }, TextPos { p, i: 1 })).unwrap();
        let b = e.bytes().unwrap();
        let mut q = Package::from_bytes(b.clone()).unwrap();
        let t = Tree::read(&q.part("word/footnotes.xml").unwrap()).unwrap();
        let mut written = vec![];
        for n in t.root.elems().filter(|n| n.attr("type").is_none()) {
            let mut s = String::new();
            n.walk(&mut |x| if x.is("t") { s += &x.text() });
            written.push(s.trim().to_string());
        }
        assert_eq!(written[..3], ["first", "second", "third"]);
        // LibreOffice takes them by their numbers: they go up as in the text, and here nothing changes.
        let ids = |b: &[u8]| {
            let mut v = vec![];
            Tree::read(&Package::from_bytes(b.to_vec()).unwrap().part("word/document.xml").unwrap()).unwrap().root.walk(&mut |x| v.extend(x.attr("id").filter(|_| is_note(x)).map(|i| i.parse::<i64>().unwrap())));
            v
        };
        assert!(ids(&b).len() == 3 && ids(&b).is_sorted(), "{:?}", ids(&b));
        assert_eq!(e.bytes().unwrap(), b);
        e.undo(false);
        assert_eq!(ids(&e.bytes().unwrap()).len(), 4);
        // And read again, each one is that of its mark.
        let r = Editor::new(b).unwrap();
        assert_eq!(r.logical(r.start().p), "one\u{1} two\u{1} three\u{1}");
        let said: Vec<(String, String)> = r.doc.notes.iter().map(|n| {
            let mut s = String::new();
            paragraphs(&n.blocks, &mut |p| s += &p.text());
            (n.mark.clone(), s.trim().to_string())
        }).collect();
        let is = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(said, [is("1", "1 first"), is("2", "2 second"), is("3", "3 third")]);
    }
}
