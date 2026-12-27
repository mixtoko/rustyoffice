//! Paragraphs in thousands of pieces, as those of a converted PDF or of a text with every word in
//! its own run: what is done to all of them looks at the paragraph once, and not once for each.
use super::*;

#[cfg(test)]
thread_local! {
    /// How much was gone over looking for something: children of the paragraphs.
    pub(super) static WALKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// To compare with what comes out doing each replacement on its own.
    pub(super) static ALONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Where the pieces of a paragraph are.
#[derive(Default)]
pub(super) struct Homes {
    /// Of runs and what is in them: its innermost run and the child of the paragraph it is in.
    places: HashMap<u32, (u32, u32)>,
    /// Only of what stands for a field: what `shown_field` gives.
    shown: HashMap<u32, (usize, usize)>,
    /// What there is in the runs, in order: fields inside others share it.
    order: Vec<u32>,
    /// What is in a simple field, and that field with its runs.
    simple: HashMap<u32, (u32, std::rc::Rc<Vec<u32>>)>,
    /// There are drawings or texts with alternatives.
    pub alternates: bool,
}
impl Homes {
    pub fn of(p: &Elem) -> Homes {
        #[cfg(test)]
        WALKS.set(WALKS.get() + p.children.len());
        fn go(e: &Elem, run: u32, top: u32, h: &mut Homes) {
            for x in e.elems().filter(|x| !matches!(x.local(), "rPr" | "pPr")) {
                h.alternates |= x.is("AlternateContent");
                let is = x.is("r");
                if run != 0 || is {
                    h.places.insert(x.id, (run, top));
                }
                go(x, if is { x.id } else { run }, top, h);
            }
        }
        /// The order in which `shown_field` goes over the fields.
        fn fields(e: &Elem, h: &mut Homes, begins: &mut Vec<usize>) {
            for x in e.elems().filter(|x| !matches!(x.local(), "txbxContent" | "pPr" | "rPr")) {
                if x.is("r") {
                    for y in x.elems().filter(|y| !y.is("rPr")) {
                        let kind = if y.is("fldChar") { y.attr("fldCharType") } else { None };
                        if kind.as_deref() == Some("begin") {
                            begins.push(h.order.len());
                        }
                        h.order.push(y.id);
                        if kind.as_deref() == Some("end") {
                            let begin = begins.pop().unwrap_or(h.order.len() - 1);
                            h.shown.insert(y.id, (begin, h.order.len()));
                        }
                    }
                    continue;
                }
                if x.is("fldSimple") && !h.simple.contains_key(&x.id) {
                    let (mut runs, mut ids) = (vec![], vec![]);
                    x.walk(&mut |r| {
                        runs.extend(r.is("r").then_some(r.id));
                        ids.push(r.id);
                    });
                    let runs = std::rc::Rc::new(runs);
                    ids.into_iter().for_each(|i| drop(h.simple.insert(i, (x.id, runs.clone()))));
                }
                fields(x, h, begins);
            }
        }
        let mut h = Homes::default();
        for (i, x) in p.children.iter().enumerate() {
            let Child::E(x) = x else { continue };
            if x.is("pPr") {
                continue;
            }
            h.alternates |= x.is("AlternateContent");
            let is = x.is("r");
            if is {
                h.places.insert(x.id, (0, i as u32));
            }
            go(x, if is { x.id } else { 0 }, i as u32, &mut h);
        }
        fields(p, &mut h, &mut vec![]);
        h
    }
    /// As [`shown_field`].
    pub fn shown_field(&self, id: u32) -> &[u32] {
        match self.simple.get(&id) {
            Some(x) => std::slice::from_ref(&x.0),
            None => self.shown.get(&id).map_or(&[], |(a, b)| &self.order[*a..*b]),
        }
    }
    fn run(&self, id: u32) -> Option<u32> {
        self.places.get(&id).map(|x| x.0).filter(|r| *r != 0)
    }
    /// As [`runs_of`].
    pub fn runs_of(&self, x: &Font) -> Vec<u32> {
        match if x.text { &[] } else { self.shown_field(x.id) } {
            [] => self.run(x.id).into_iter().collect(),
            [simple] if *simple != x.id => self.simple.get(simple).map(|s| s.1.to_vec()).unwrap_or_default(),
            field => {
                let mut v: Vec<u32> = field.iter().filter_map(|id| self.run(*id)).collect();
                v.dedup();
                v
            }
        }
    }
    /// The element, while the children of the paragraph are the ones there were.
    pub fn find_mut<'a>(&self, p: &'a mut Elem, id: u32) -> Option<&'a mut Elem> {
        let top = self.places.get(&id)?.1 as usize;
        match p.children.get_mut(top) {
            Some(Child::E(x)) => x.find_mut(id),
            _ => None,
        }
    }
}

/// The tracked changes around the pieces of a paragraph.
#[derive(Default)]
pub(super) struct Marked {
    /// Of each element: the change it is in, or the run with another format, and which of both.
    changes: HashMap<u32, (u32, bool)>,
    /// From where to where the text of a change goes.
    extents: HashMap<u32, (u32, u32)>,
    /// Changes of what has no place in the text, as a deleted break or note, and where they are.
    pub unseen: Vec<(u32, u32)>,
    /// How far the text goes, going through it.
    far: u32,
}
impl Marked {
    pub fn of(p: &Elem, f: &[Font]) -> Marked {
        type Extent = Option<(u32, u32)>;
        fn both(a: Extent, b: Extent) -> Extent {
            match (a, b) {
                (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))),
                _ => a.or(b),
            }
        }
        fn go(e: &Elem, wrapper: Option<u32>, run: Option<u32>, own: &HashMap<u32, (u32, u32)>, m: &mut Marked) -> Extent {
            let mut all = own.get(&e.id).copied();
            if all.is_some() {
                m.far = all.map_or(m.far, |x| x.1.max(m.far));
                m.changes.extend(wrapper.map(|w| (w, true)).or(run.map(|r| (r, false))).map(|c| (e.id, c)));
            }
            let is = changes::is_rev(e);
            let unseen = m.unseen.len();
            let wrapper = if is { Some(e.id) } else { wrapper };
            let run = if e.is("r") { e.child("rPr").and_then(|y| y.child("rPrChange")).map(|_| e.id) } else { run };
            // What is written in a box has changes of its own.
            for x in e.elems().filter(|x| !x.is("txbxContent")) {
                all = both(all, go(x, wrapper, run, own, m));
            }
            if is && all.is_none() && m.unseen.len() == unseen && !resolve::is_empty(e) {
                m.unseen.push((e.id, m.far));
            }
            if let Some(x) = all.filter(|_| is || run == Some(e.id)) {
                m.extents.insert(e.id, x);
            }
            all
        }
        let mut own: HashMap<u32, (u32, u32)> = HashMap::new();
        for (a, x) in runs(f).filter(|x| x.1.id != 0) {
            let here = Some((a, a + x.len));
            own.extend(both(own.get(&x.id).copied(), here).map(|b| (x.id, b)));
        }
        let mut m = Marked::default();
        for x in p.elems() {
            go(x, None, None, &own, &mut m);
        }
        m
    }
    /// The innermost change a piece is in; true if it wraps it, false if it is of its format.
    pub fn change(&self, id: u32) -> Option<(u32, bool)> {
        self.changes.get(&id).copied()
    }
    pub fn extent(&self, id: u32) -> (u32, u32) {
        self.extents.get(&id).copied().unwrap_or((0, 0))
    }
}

/// Removes some elements and whatever is left empty around them, as [`remove`] one by one. Whether
/// there was any.
pub(super) fn remove_all(e: &mut Elem, ids: &HashSet<u32>) -> bool {
    let mut any = false;
    e.children.retain_mut(|h| {
        let Child::E(x) = h else { return true };
        if ids.contains(&x.id) {
            any = true;
            return false;
        }
        let inside = remove_all(x, ids);
        any |= inside;
        !(inside && stub(x))
    });
    any
}
/// The path to an element in a paragraph, looking first near the child the last one was in.
pub(super) fn path_near(p: &Elem, id: u32, last: &mut usize) -> Option<Vec<usize>> {
    // Those before it at the end: one may have grown with everything done until now.
    for i in (*last..*last + 4).chain(last.saturating_sub(2)..*last) {
        if let Some(Child::E(x)) = p.children.get(i) {
            if let Some(mut c) = x.path(id) {
                c.insert(0, i);
                *last = i;
                return Some(c);
            }
        }
    }
    let c = p.path(id)?;
    *last = c.first().copied().unwrap_or(0);
    Some(c)
}

/// Where a paragraph can be divided to make many changes in it, in order, without going over all of
/// it for each: the child, the piece and the place in the text where each part starts. Only between
/// two runs, outside the fields and, if they `join` what is before them, not where one ends: where one
/// starts, what is before it is a run that nobody touches.
fn windows(p: &Elem, f: &[Font], changes: &[(u32, u32)], join: bool) -> Vec<(usize, usize, u32)> {
    const SIZE: usize = 32;
    if changes.len() < 2 || f.len() < SIZE * 2 || changes.windows(2).any(|w| w[0].1 > w[1].0) || changes.iter().any(|c| c.0 > c.1) {
        return vec![];
    }
    #[cfg(test)]
    if ALONE.get() {
        return vec![];
    }
    let homes = Homes::of(p);
    let top = |k: usize| homes.places.get(&f[k].id).filter(|_| f[k].len > 0).map(|x| x.1 as usize);
    // How many fields are open after each child.
    let (mut open, mut depth) = (vec![], 0i32);
    for x in &p.children {
        let mut lost = false;
        if let Child::E(x) = x {
            x.walk(&mut |y| if y.is("fldChar") {
                match y.attr("fldCharType").as_deref() {
                    Some("begin") => depth += 1,
                    Some("end") => depth -= 1,
                    _ => {}
                }
                lost |= depth < 0;
            });
        }
        if lost {
            return vec![];
        }
        open.push(depth);
    }
    if depth != 0 {
        return vec![];
    }
    let plain = |i: usize| matches!(&p.children[i], Child::E(x) if x.is("r"));
    let (mut v, mut last, mut at, mut c) = (vec![], 0, 0, 0);
    for k in 1..f.len() {
        at += f[k - 1].len;
        if k - last < SIZE {
            continue;
        }
        let (Some(a), Some(b)) = (top(k - 1), top(k)) else { continue };
        while changes.get(c).is_some_and(|x| x.1 <= at) {
            c += 1;
        }
        let touched = join && c > 0 && changes[c - 1].1 == at || changes.get(c).is_some_and(|x| x.0 < at);
        // What is between both, as the end of a field, stays with the first.
        if !touched && a < b && open[b - 1] == 0 && (a..=b).all(plain) {
            v.push((b, k, at));
            last = k;
        }
    }
    v
}
impl Editor {
    /// Makes the changes of a paragraph by parts of it, from the last with `back`. Each is given the
    /// part, its pieces, where it starts and which changes are in it.
    pub(super) fn by_windows(&mut self, p: &mut Elem, f: &mut Vec<Font>, changes: &[(u32, u32)], back: bool, each: &mut dyn FnMut(&mut Self, &mut Elem, &mut Vec<Font>, u32, std::ops::Range<usize>)) {
        let v = windows(p, f, changes, back);
        if v.is_empty() {
            return each(self, p, f, 0, 0..changes.len());
        }
        let mut children = std::mem::take(&mut p.children);
        let shell = p.clone();
        let properties = children.iter().find(|h| matches!(h, Child::E(x) if x.is("pPr"))).cloned();
        let mut parts = vec![];
        let mut end = changes.len();
        for (child, piece, at) in v.into_iter().rev().chain([(0, 0, 0)]) {
            let mut part = shell.clone();
            let own = children.split_off(child);
            let lent = child > 0 && properties.is_some();
            part.children.extend(properties.clone().filter(|_| lent));
            part.children.extend(own);
            let pieces = f.split_off(piece);
            let first = if child == 0 { 0 } else { changes[..end].partition_point(|c| c.0 < at) };
            parts.push((part, pieces, at, first..end, lent as usize));
            end = first;
        }
        if !back {
            parts.reverse();
        }
        let mut done: Vec<Vec<Child>> = parts.into_iter().map(|(mut part, mut pieces, at, which, lent)| {
            each(self, &mut part, &mut pieces, at, which);
            part.children.split_off(lent)
        }).collect();
        if back {
            done.reverse();
        }
        p.children = done.into_iter().flatten().collect();
    }
}

/// A replacement inside a piece of text, which leaves the rest of the paragraph as it is.
pub(super) struct Inside {
    /// Of the element with the text.
    pub id: u32,
    /// Stretches of it with what goes in them, in order.
    pub changes: Vec<(usize, usize, usize)>,
}
/// Separates the replacements that only change the text of an element, by the element, from the ones
/// that have to be done one by one. `v` is in order, and so are the places given back.
pub(super) fn sort_out(p: &Elem, f: &[Font], v: &[(usize, usize, String)]) -> (Vec<Inside>, Vec<usize>) {
    #[cfg(test)]
    if ALONE.get() {
        return (vec![], (0..v.len()).collect());
    }
    let homes = Homes::of(p);
    let in_field: HashSet<u32> = fields(p).into_iter().flat_map(|c| c.inside).collect();
    let mut alternate = HashSet::new();
    if homes.alternates {
        fn go(e: &Elem, inside: bool, v: &mut HashSet<u32>) {
            for x in e.elems() {
                if inside {
                    v.insert(x.id);
                }
                go(x, inside || x.is("AlternateContent"), v);
            }
        }
        go(p, false, &mut alternate);
    }
    // For each one, the piece it is in.
    let pieces: Vec<(usize, usize, Font)> = runs(f).filter(|(_, x)| x.len > 0).map(|(a, x)| (a as usize, (a + x.len) as usize, x)).collect();
    let mut at = 0;
    let mut home: Vec<Option<usize>> = v.iter().map(|(a, b, s)| {
        while pieces.get(at).is_some_and(|x| x.1 <= *a) {
            at += 1;
        }
        let (from, to, x) = pieces.get(at)?;
        let ok = a < b && from <= a && b <= to && x.text && x.id != 0 && !in_field.contains(&x.id) && !alternate.contains(&x.id)
            && if s.is_empty() { (a, b) != (from, to) } else { !s.contains(['\t', '\n', '\u{b}', '\u{c}']) };
        ok.then_some(at)
    }).collect();
    // One that is not like that needs the pieces it touches as they were.
    let mut busy = HashSet::new();
    for ((a, b, _), _) in v.iter().zip(&home).filter(|x| x.1.is_none()) {
        let first = pieces.partition_point(|x| x.1 < *a);
        busy.extend((first..pieces.len()).take_while(|i| pieces[*i].0 <= *b));
    }
    home.iter_mut().filter(|h| h.is_some_and(|i| busy.contains(&i))).for_each(|h| *h = None);
    let (mut inside, mut others): (Vec<Inside>, Vec<usize>) = Default::default();
    for (k, ((a, b, _), h)) in v.iter().zip(&home).enumerate() {
        let Some(i) = h else {
            others.push(k);
            continue;
        };
        let (from, _, x) = pieces[*i];
        if inside.last().is_none_or(|l| l.id != x.id) {
            inside.push(Inside { id: x.id, changes: vec![] });
        }
        inside.last_mut().into_iter().for_each(|l| l.changes.push((a - from, b - from, k)));
    }
    (inside, others)
}
/// Makes them.
pub(super) fn replace_inside(p: &mut Elem, mut inside: Vec<Inside>, v: &[(usize, usize, String)]) {
    if let [x] = &inside[..] {
        // The usual: a paragraph with one piece.
        if let Some(t) = p.find_mut(x.id) {
            rewrite(t, x, v);
        }
        return;
    }
    let by: HashMap<u32, Inside> = inside.drain(..).map(|x| (x.id, x)).collect();
    p.walk_mut(&mut |t| {
        if let Some(x) = by.get(&t.id) {
            rewrite(t, x, v);
        }
    });
}
fn rewrite(t: &mut Elem, x: &Inside, v: &[(usize, usize, String)]) {
    let old = t.text();
    let (mut s, mut end) = (String::with_capacity(old.len()), 0);
    for (a, b, k) in &x.changes {
        s += &old[end..*a];
        s += &v[*k].2;
        end = *b;
    }
    s += &old[end..];
    // As if they were made one by one from the last: a space at an end or two together, even if
    // only on the way, leave their mark in the file.
    let (double, mut next) = (old.find("  ").map_or(usize::MAX, |i| i + 2), old.len());
    let (mut after, mut keep) = (None, false);
    for (a, b, k) in x.changes.iter().rev() {
        let between = &old[*b..next];
        after = v[*k].2.bytes().next().or(between.bytes().next()).or(after);
        let before = old[..*a].bytes().next_back();
        keep |= double <= *a || if *a == 0 { after == Some(b' ') } else { old.starts_with(' ') || before == Some(b' ') && after.is_none_or(|c| c == b' ') };
        next = *a;
    }
    set_t(t, &s);
    if keep {
        t.set_attr("xml:space", "preserve");
    }
}
