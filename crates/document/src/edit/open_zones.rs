//! The parts of a protected document that anybody may change (`w:permStart` to `w:permEnd`, for
//! «everyone»). Whatever an order does, what is left out of them has to be as it was: it is looked at
//! once it is done, and it is undone if it is not so. What is not understood is not open.
use super::*;
use ooxml::protection::Allows;
use std::hash::{Hash, Hasher};

pub(super) const OUTSIDE: &str = "el documento está protegido: solo se puede cambiar lo que está marcado";
/// More than this is no document of anybody.
const MAX_ZONES: usize = 10_000;

#[cfg(test)]
thread_local!(pub(super) static READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });

/// What there is outside of the zones, to compare it.
#[derive(Default)]
pub(super) struct Zones {
    /// By the number that both ends have, in the part they are in (the document, or a name).
    open: HashSet<(String, String)>,
    /// What is outside, of each part.
    outside: HashMap<String, Vec<u64>>,
    /// How many of them each paragraph begins in, and its part.
    begins: HashMap<u32, (usize, Arc<str>)>,
    /// Their numbers, for what is written at their edges.
    numbers: Arc<HashSet<String>>,
    /// Where they are in each paragraph, once it has been asked.
    spans: Option<Spans>,
}
/// Stretches of paragraphs.
pub type Spans = HashMap<u32, Vec<(u32, u32)>>;

fn is_end(e: &Elem) -> bool {
    e.is("permStart") || e.is("permEnd")
}
/// Whether it goes in the line of a paragraph and has no place of its own for a zone to be in.
fn is_block(e: &Elem) -> bool {
    !matches!(e.local(), "p" | "r" | "hyperlink" | "ins" | "del" | "moveFrom" | "moveTo" | "smartTag" | "fldSimple" | "dir" | "bdo" | "customXml" | "sdt")
}
/// The zones of a part that are understood: for everybody, and with both ends in the same place, each
/// in the line of a paragraph or between two.
fn understood(root: &Elem) -> HashSet<String> {
    struct End {
        begins: bool,
        /// The element it is in, that has paragraphs. Zero if it is further inside.
        place: u32,
        everyone: bool,
    }
    fn go(e: &Elem, place: u32, direct: bool, all: &mut Vec<(String, End)>) {
        for x in e.elems() {
            if is_end(x) {
                let v = x.attributes();
                let known = |k: &str| matches!(k.rsplit(':').next(), Some("id" | "edGrp" | "displacedByCustomXml"));
                // A name that is broken is not written again as it was.
                let whole = x.name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b':') && x.name.matches(':').count() < 2;
                let everyone = whole && v.iter().all(|a| known(&a.0)) && (x.is("permEnd") || x.attr("edGrp").as_deref() == Some("everyone"));
                all.push((x.attr("id").unwrap_or_default(), End { begins: x.is("permStart"), place: if direct { place } else { 0 }, everyone }));
            } else if x.is("pPr") {
                // No zone begins in the format of a paragraph, that may go: nobody else looks there.
            } else if x.is("p") {
                go(x, place, direct && is_block(e), all);
            } else if is_block(x) {
                go(x, x.id, true, all);
            } else {
                go(x, place, false, all);
            }
        }
    }
    let mut all = vec![];
    go(root, root.id, true, &mut all);
    if all.len() > 2 * MAX_ZONES {
        return HashSet::new();
    }
    let mut by: HashMap<String, Vec<End>> = HashMap::new();
    for (id, e) in all {
        by.entry(id).or_default().push(e);
    }
    let good = |v: &[End]| matches!(v, [a, b] if a.begins && !b.begins && a.everyone && b.everyone && a.place != 0 && a.place == b.place);
    by.into_iter().filter(|(id, v)| !id.is_empty() && good(v)).map(|x| x.0).collect()
}

/// Goes over a part, taking note of what is outside of the zones.
struct Reader<'a> {
    open: &'a HashSet<(String, String)>,
    part: Arc<str>,
    /// How many of the open ones it is in.
    inside: usize,
    h: std::hash::DefaultHasher,
    /// How the last letters were: pieces that are the same count as one.
    look: Option<String>,
    begins: Option<&'a mut HashMap<u32, (usize, Arc<str>)>>,
}
impl Reader<'_> {
    fn say(&mut self, what: &str, x: &str) {
        self.look = None;
        (what, x).hash(&mut self.h);
    }
    fn whole(&mut self, e: &Elem) {
        let mut o = String::new();
        e.write(&mut o);
        self.say("whole", &o);
    }
    fn head(&mut self, e: &Elem) {
        self.look = None;
        e.name.hash(&mut self.h);
        // Which time each was saved is no change.
        for (k, v) in e.attributes().iter().filter(|a| !a.0.contains("rsid") && !matches!(a.0.rsplit(':').next(), Some("paraId" | "textId"))) {
            (k, v).hash(&mut self.h);
        }
    }
    fn children(&mut self, e: &Elem, place: u32) {
        for h in &e.children {
            match h {
                Child::E(x) => self.one(x, place),
                Child::T(t) if self.inside == 0 => self.say("text", t),
                Child::T(_) => {}
            }
        }
    }
    fn end(&mut self, x: &Elem, place: u32) {
        self.look = None;
        (&*x.name, x.attributes(), place).hash(&mut self.h);
        let id = x.attr("id").unwrap_or_default();
        if self.open.contains(&(self.part.to_string(), id)) {
            self.inside = if x.is("permStart") { self.inside + 1 } else { self.inside.saturating_sub(1) };
        }
    }
    fn one(&mut self, x: &Elem, place: u32) {
        #[cfg(test)]
        READ.set(READ.get() + 1);
        if is_end(x) {
            return self.end(x, place);
        }
        if x.is("p") {
            if let Some(b) = &mut self.begins {
                b.insert(x.id, (self.inside, self.part.clone()));
            }
            for h in &x.children {
                if let Child::E(k) = h {
                    if !k.is("pPr") {
                        self.one(k, place);
                    }
                }
            }
            // Its format goes with the mark at its end.
            let pr = x.child("pPr");
            if self.inside == 0 {
                self.say("mark", "");
                if let Some(pr) = pr.filter(|p| !p.children.is_empty()) {
                    self.whole(pr);
                }
            } else if let Some(s) = pr.and_then(|p| p.child("sectPr")) {
                self.whole(s);
            }
            return;
        }
        if self.inside > 0 {
            // Only what is never to go or to come: the ends of the zones and the sections.
            if x.is("sectPr") {
                return self.whole(x);
            }
            let place = if is_block(x) { x.id } else { place };
            for k in x.elems() {
                self.one(k, place);
            }
            return;
        }
        if x.is("r") {
            let mut look = String::new();
            if let Some(p) = x.child("rPr").filter(|p| !p.children.is_empty()) {
                p.write(&mut look);
            }
            for k in x.elems().filter(|k| !k.is("rPr") && !k.is("lastRenderedPageBreak")) {
                let words = k.is("t") || k.is("delText");
                let text = if words { k.text() } else { String::new() };
                if words && text.is_empty() {
                    continue;
                }
                // Letters go on from those of the piece before.
                let now = if words { format!("{} {look}", k.local()) } else { look.clone() };
                if !words || self.look.as_ref() != Some(&now) {
                    self.say("look", &now);
                    self.look = Some(now);
                }
                if words {
                    text.chars().for_each(|c| c.hash(&mut self.h));
                } else if k.elems().next().is_none() {
                    let mut o = String::new();
                    k.write(&mut o);
                    self.say("sign", &o);
                } else {
                    self.head(k);
                    self.children(k, k.id);
                    self.say("end", "");
                }
            }
            return;
        }
        if x.is("proofErr") {
            return;
        }
        self.head(x);
        self.children(x, if is_block(x) { x.id } else { place });
        self.say("end", "");
    }
}

impl Zones {
    fn has(&self, part: &str, id: &str) -> bool {
        self.open.contains(&(part.to_string(), id.to_string()))
    }
    /// What is outside of the zones of a part.
    fn read(&mut self, part: &str, root: &Elem) -> Vec<u64> {
        // Those that are named in the text may be more than there were, and no other thing.
        if root.is("styles") || root.is("numbering") {
            return root.elems().map(|e| {
                let mut o = String::new();
                e.write(&mut o);
                let mut h = std::hash::DefaultHasher::new();
                o.hash(&mut h);
                h.finish()
            }).collect();
        }
        let mut r = Reader { open: &self.open, part: part.into(), inside: 0, h: Default::default(), look: None, begins: Some(&mut self.begins) };
        r.one(root, root.id);
        vec![r.h.finish()]
    }
    fn learn(&mut self, part: &str, root: &Elem) {
        self.open.extend(understood(root).into_iter().map(|id| (part.to_string(), id)));
        let v = self.read(part, root);
        self.outside.insert(part.to_string(), v);
    }
    /// A paragraph that is still where it was: whether what is outside of a zone in it is the same. `None`
    /// if it cannot be told without the rest.
    fn same_line(&self, old: &Elem, new: &Elem) -> Option<bool> {
        let (begins, part) = self.begins.get(&old.id)?;
        let of = |e: &Elem| {
            let mut r = Reader { open: &self.open, part: part.clone(), inside: *begins, h: Default::default(), look: None, begins: None };
            r.one(e, 0);
            (r.h.finish(), r.inside)
        };
        // A box in it has paragraphs of its own.
        let plain = |e: &Elem| {
            let mut n = 0;
            e.walk(&mut |x| n += (x.is("p") || x.is("sectPr")) as usize);
            n == 1
        };
        (plain(old) && plain(new)).then(|| of(old) == of(new))
    }
}
/// The new ones among the old, that are all there and in their order. A new style neither is the usual
/// one nor has the name of another.
fn only_more(old: &[u64], new: &[u64], root: &Elem) -> bool {
    let mut left = old.iter().peekable();
    let known: HashSet<&u64> = old.iter().collect();
    let mut ids: HashMap<(String, String), usize> = HashMap::new();
    let id = |e: &Elem| ["styleId", "abstractNumId", "numId"].iter().find_map(|k| e.attr(k)).map(|v| (if e.is("style") { "style".to_string() } else { e.local().to_string() }, v));
    root.elems().filter_map(id).for_each(|k| *ids.entry(k).or_default() += 1);
    for (h, e) in new.iter().zip(root.elems()) {
        if left.peek() == Some(&h) {
            left.next();
        } else if known.contains(h) || !(e.is("style") || e.is("abstractNum") || e.is("num")) || e.attr("default").is_some() || id(e).is_none_or(|k| ids[&k] > 1) {
            return false;
        }
    }
    left.next().is_none()
}

/// Where what each element says ends, in the text of its paragraph.
fn ends_of(f: &[Font]) -> HashMap<u32, u32> {
    let mut m: HashMap<u32, u32> = HashMap::new();
    for (i, x) in runs(f) {
        let end = m.entry(x.id).or_default();
        *end = (*end).max(i + x.len);
    }
    m
}
fn end_of(ends: &HashMap<u32, u32>, e: &Elem) -> Option<u32> {
    let mut end = None;
    e.walk(&mut |y| end = end.max(ends.get(&y.id).copied()));
    end
}

impl Editor {
    fn may_have_zones(&self) -> bool {
        !self.let_through && (self.guarded(Allows::Nothing) || self.guarded(Allows::Comments))
    }
    /// What there is outside of the zones that may be changed. `None` if there are none, or it does not
    /// matter now.
    pub(super) fn take_zones(&mut self) -> Option<Zones> {
        if !self.may_have_zones() {
            return None;
        }
        if let Some(z) = self.zones.take() {
            return Some(z).filter(|z| !z.open.is_empty());
        }
        let mut z = Zones::default();
        z.learn("", &self.tree.root);
        for p in &self.others {
            z.learn(&p.name, &p.tree.root);
        }
        if z.open.is_empty() {
            self.zones = Some(z);
            return None;
        }
        z.numbers = Arc::new(z.open.iter().map(|k| k.1.clone()).collect());
        // Those that an order may need are read then, and what they say has to be known from before.
        let mut more: Vec<String> = self.q.relationships(&self.part).into_values().filter(|r| !r.external && matches!(r.kind.as_str(), "styles" | "numbering" | "settings")).map(|r| r.target).collect();
        more.retain(|n| !z.outside.contains_key(n));
        for n in more {
            if let Some(t) = self.q.part(&n).ok().and_then(|b| Tree::read(&b).ok()) {
                let v = z.read(&n, &t.root);
                z.outside.insert(n, v);
            }
        }
        Some(z)
    }
    pub(super) fn zone_numbers(z: &Zones) -> Arc<HashSet<String>> {
        z.numbers.clone()
    }
    /// After an order: whether it has only changed what may be.
    pub(super) fn within_zones(&mut self, z: &mut Zones) -> R<()> {
        // What is typed is in a paragraph that is in the same place.
        // An order that does many things is looked at once, as a whole.
        if self.in_progress.len() <= 32 && self.others.iter().all(|p| z.outside.contains_key(&p.name)) {
            let mut first: Vec<&Elem> = vec![];
            let lines = self.in_progress.iter().all(|s| match &s.new_ones[..] {
                [Child::E(e)] if e.is("p") && e.id != s.parent && s.n == 1 && self.at_id(s.parent).and_then(|x| x.children.get(s.i)).is_some_and(|h| matches!(h, Child::E(x) if x.id == e.id)) => {
                    if first.iter().all(|x| x.id != e.id) {
                        first.push(e);
                    }
                    true
                }
                _ => false,
            });
            let same = |old: &&Elem| z.same_line(old, self.at_id(old.id)?);
            if let Some(v) = Some(&first).filter(|v| lines && v.len() <= 4).and_then(|v| v.iter().map(same).collect::<Option<Vec<bool>>>()) {
                if v.contains(&false) {
                    return Err(OUTSIDE.into());
                }
                let ids: Vec<u32> = first.iter().map(|e| e.id).collect();
                if let Some(mut spans) = z.spans.take() {
                    for p in ids {
                        match self.spans_of_line(z, p) {
                            Some(v) if !v.is_empty() => _ = spans.insert(p, v),
                            _ => _ = spans.remove(&p),
                        }
                    }
                    z.spans = Some(spans);
                }
                return Ok(());
            }
        }
        // What is known stays as it is if the order is undone.
        let mut then = Zones { open: std::mem::take(&mut z.open), numbers: z.numbers.clone(), ..Default::default() };
        let r = self.compare_all(z, &mut then);
        if r.is_ok() {
            *z = then;
        } else {
            z.open = then.open;
        }
        r
    }
    /// An element, by the place of its part that was found last.
    fn at_id(&self, id: u32) -> Option<&Elem> {
        let path = self.path(id)?;
        self.root(id).at_path(&path)
    }
    fn compare_all(&self, was_all: &Zones, z: &mut Zones) -> R<()> {
        let now = z.read("", &self.tree.root);
        if was_all.outside.get("") != Some(&now) {
            return Err(OUTSIDE.into());
        }
        // Those that are not among the parts now were read once, and nobody has changed them.
        z.outside = was_all.outside.clone();
        let mut fresh = vec![(String::new(), now)];
        for p in &self.others {
            let now = z.read(&p.name, &p.tree.root);
            // One that was not there can only be of styles or of lists.
            let was = was_all.outside.get(&p.name).cloned().unwrap_or_default();
            let grows = p.tree.root.is("styles") || p.tree.root.is("numbering");
            if was != now && !(grows && only_more(&was, &now, &p.tree.root)) {
                return Err(OUTSIDE.into());
            }
            fresh.push((p.name.clone(), now));
        }
        z.outside.extend(fresh);
        Ok(())
    }

    /// Where in the line of a paragraph there is place inside of a zone that begins or ends at a
    /// position, and whether it begins there.
    fn zone_edge(&self, p: &Elem, f: &[Font], i: u32) -> Option<(usize, bool)> {
        let z = self.checking.as_ref()?;
        if !p.elems().any(is_end) {
            return None;
        }
        let (mut at, ends) = (0, ends_of(f));
        let mut found = None;
        for (k, x) in p.children.iter().enumerate().filter_map(|(k, h)| if let Child::E(x) = h { Some((k, x)) } else { None }) {
            if is_end(x) && at == i && x.attr("id").is_some_and(|id| z.contains(&id)) {
                if x.is("permStart") {
                    found = Some((k + 1, true));
                } else if found.is_none() {
                    return Some((k, false));
                }
                continue;
            }
            at = end_of(&ends, x).unwrap_or(at);
            if at > i {
                break;
            }
        }
        found
    }
    /// Text at the edge of a zone goes in it. `None` if it is not at one, or it goes there anyway.
    pub(super) fn insert_in_zone(&mut self, p: &mut Elem, f: &[Font], i: u32, s: &str, how: &Look) -> Option<u32> {
        let (k, begins) = self.zone_edge(p, f, i)?;
        // After letters of the zone it goes on from them.
        let after = p.children[..k].iter().rev().find_map(|h| if let Child::E(x) = h { Some(x) } else { None }).is_some_and(|x| x.is("r") && x.child("t").is_some());
        if !begins && after && how.is_none() && !s.contains(['\t', '\n', '\u{b}', '\u{c}']) && !self.doc.track_changes {
            return None;
        }
        let near = if begins { p.children[k..].iter().find_map(|h| if let Child::E(r) = h { r.is("r").then_some(r) } else { None }) } else { None };
        let look = match how {
            Some(l) => l.clone(),
            None => near.map(|r| r.child("rPr").cloned()).unwrap_or_else(|| links::format_typed(p, f, i)),
        };
        let mut r = self.run(s, look.as_ref());
        if self.doc.track_changes {
            let mut w = self.rev_mark("ins");
            w.children.push(Child::E(r));
            r = w;
        }
        p.children.insert(k, Child::E(r));
        Some(i)
    }
    /// Whole elements there.
    pub(super) fn put_in_zone(&mut self, p: &mut Elem, f: &[Font], i: u32, v: &mut Vec<Elem>) -> bool {
        let Some((k, _)) = self.zone_edge(p, f, i) else { return false };
        let v = std::mem::take(v);
        let v = if self.doc.track_changes { vec![self.as_inserted(v)] } else { v };
        p.children.splice(k..k, v.into_iter().map(Child::E));
        true
    }
    /// A paragraph cut at the edge of a zone is cut inside of it.
    pub(super) fn cut_in_zone(&self, first: &mut Elem, second: &mut Elem) {
        let Some(z) = &self.checking else { return };
        let mine = |h: &Child, n: &str| matches!(h, Child::E(x) if x.is(n) && x.attr("id").is_some_and(|id| z.contains(&id)));
        let nothing = |h: &Child| match h {
            Child::E(x) => {
                let mut o = String::new();
                texts(x, &mut o);
                !x.is("pPr") && o.is_empty() && !x.elems().any(|y| !y.is("rPr") && !y.is("t"))
            }
            Child::T(_) => true,
        };
        let from = first.children.iter().rposition(|h| !nothing(h)).map_or(0, |k| k + 1);
        let mut ends = vec![];
        for k in (from..first.children.len()).rev() {
            if mine(&first.children[k], "permEnd") {
                ends.insert(0, first.children.remove(k));
            }
        }
        let head = usize::from(second.child("pPr").is_some());
        let until = second.children.iter().skip(head).position(|h| !nothing(h)).map_or(second.children.len(), |k| k + head);
        for k in (head..until).rev() {
            if mine(&second.children[k], "permStart") {
                let x = second.children.remove(k);
                first.children.push(x);
            }
        }
        second.children.splice(head..head, ends);
    }

    /// Whether something of a document that is protected may be changed.
    pub fn has_open_zones(&mut self) -> bool {
        let z = self.take_zones();
        let any = z.is_some();
        self.zones = z.or(self.zones.take());
        any
    }
    /// What may be changed of it, in order: from where to where.
    pub fn open_zones(&mut self) -> Vec<Selection> {
        let Some(z) = self.take_zones() else { return vec![] };
        let mut out = vec![];
        for (part, root) in std::iter::once(("", &self.tree.root)).chain(self.others.iter().map(|p| (p.name.as_str(), &p.tree.root))) {
            if z.open.iter().any(|k| k.0 == part) {
                let mut w = Places { ed: self, z: &z, part, last: None, waiting: vec![], begun: HashMap::new(), out: &mut out };
                w.go(root);
            }
        }
        self.zones = Some(z);
        out
    }
}
impl Editor {
    /// Where they are in a paragraph, from what is known of where it begins.
    fn spans_of_line(&self, z: &Zones, p: u32) -> Option<Vec<(u32, u32)>> {
        let (begins, part) = z.begins.get(&p)?;
        let e = self.at_id(p)?;
        let (mut inside, mut from) = (*begins, 0);
        let mut v: Vec<(u32, u32)> = vec![];
        let mut add = |a: u32, b: u32| match v.last_mut().filter(|l| l.1 >= a) {
            Some(l) => l.1 = b,
            None => v.push((a, b)),
        };
        if e.elems().any(is_end) {
            let (mut at, ends) = (0, ends_of(&self.fonts(p)));
            for k in e.elems() {
                if !is_end(k) {
                    at = end_of(&ends, k).unwrap_or(at);
                } else if k.attr("id").is_some_and(|id| z.has(part, &id)) {
                    if k.is("permStart") {
                        if inside == 0 {
                            from = at;
                        }
                        inside += 1;
                    } else {
                        inside = inside.saturating_sub(1);
                        if inside == 0 {
                            add(from, at);
                        }
                    }
                }
            }
        }
        if inside > 0 {
            add(from, self.len(p));
        }
        Some(v)
    }
    /// Looks for where they are, if it is not known. Typing does not make it look again.
    pub fn look_for_spans(&mut self) {
        let Some(mut z) = self.take_zones() else { return };
        if z.spans.is_none() {
            self.zones = Some(z);
            let spans = self.open_ranges();
            let Some(again) = self.take_zones() else { return };
            z = again;
            z.spans = Some(spans);
        }
        self.zones = Some(z);
    }
    /// What may be changed of a paragraph, after [`Editor::look_for_spans`].
    pub fn open_in(&self, p: u32) -> &[(u32, u32)] {
        self.zones.as_ref().filter(|_| self.may_have_zones()).and_then(|z| z.spans.as_ref()?.get(&p)).map_or(&[], |v| v)
    }
    /// The same by paragraphs, looking at all of them.
    pub fn open_ranges(&mut self) -> Spans {
        let mut m: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();
        // One inside another is seen once, and gone over once.
        let mut v: Vec<_> = self.open_zones().into_iter().filter_map(|(a, b)| Some(((self.order_of(a.p)?, a), (self.order_of(b.p)?, b)))).collect();
        let key = |x: &(usize, TextPos)| (x.0, x.1.i);
        v.sort_by_key(|z| key(&z.0));
        let mut all: Vec<((usize, TextPos), (usize, TextPos))> = vec![];
        for z in v {
            match all.last_mut().filter(|l| key(&z.0) <= key(&l.1)) {
                Some(l) if key(&z.1) > key(&l.1) => l.1 = z.1,
                Some(_) => {}
                None => all.push(z),
            }
        }
        for ((from, a), (until, b)) in all {
            for p in self.ids.iter().take(until + 1).skip(from) {
                let (i, j) = (if *p == a.p { a.i } else { 0 }, if *p == b.p { b.i } else { self.len(*p) });
                m.entry(*p).or_default().push((i, j));
            }
        }
        m
    }
    /// The next one after the start of what is selected, going round.
    pub fn next_open_zone(&mut self, sel: Selection) -> Option<Selection> {
        let from = self.normalized(sel).0;
        let mut v = self.open_zones();
        let key = |x: TextPos| (self.order_of(x.p), x.i);
        v.sort_by_key(|z| key(z.0));
        v.iter().find(|z| key(z.0) > key(from)).or(v.first()).copied()
    }
}
/// Looks for the zones as places of the text.
struct Places<'a> {
    ed: &'a Editor,
    z: &'a Zones,
    part: &'a str,
    /// The end of the last paragraph.
    last: Option<TextPos>,
    /// Begun between two paragraphs: at the start of the next.
    waiting: Vec<String>,
    begun: HashMap<String, TextPos>,
    out: &'a mut Vec<Selection>,
}
impl Places<'_> {
    fn end(&mut self, x: &Elem, here: Option<TextPos>) {
        let Some(id) = x.attr("id").filter(|id| self.z.has(self.part, id)) else { return };
        if x.is("permStart") {
            match here {
                Some(h) => _ = self.begun.insert(id, h),
                None => self.waiting.push(id),
            }
        } else if let Some(a) = self.begun.remove(&id) {
            if let Some(b) = here.or(self.last) {
                self.out.push((a, b));
            }
        }
    }
    fn go(&mut self, e: &Elem) {
        for x in e.elems() {
            #[cfg(test)]
            READ.set(READ.get() + 1);
            if is_end(x) {
                self.end(x, None);
            } else if x.is("p") {
                if !self.ed.exists(TextPos { p: x.id, i: 0 }) {
                    continue;
                }
                let start = TextPos { p: x.id, i: 0 };
                self.begun.extend(self.waiting.drain(..).map(|id| (id, start)));
                if x.elems().any(is_end) {
                    let f = self.ed.fonts(x.id);
                    let (mut at, ends) = (0, ends_of(&f));
                    for k in x.elems() {
                        if is_end(k) {
                            self.end(k, Some(TextPos { p: x.id, i: at }));
                            continue;
                        }
                        at = end_of(&ends, k).unwrap_or(at);
                    }
                }
                self.last = Some(TextPos { p: x.id, i: self.ed.len(x.id) });
                // And the text boxes that hang from it.
                for k in x.elems().filter(|k| !is_end(k)) {
                    let last = self.last;
                    self.go(k);
                    self.last = last;
                }
            } else {
                self.go(x);
            }
        }
    }
}
