//! Two versions of a presentation, slide by slide: which ones are new, gone, somewhere else or
//! different in the other one, and bringing here the differences that are chosen.
use super::*;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Words of a slide that are looked at to know it again.
const MAX_WORDS: usize = 400;
/// The most alike that are kept for each slide while looking for its pair.
const MAX_ALIKE: usize = 8;
/// Slides here times slides there that are put in order at once.
const MAX_TABLE: usize = 50_000_000;
const STOPPED: &str = "cancelado";

/// What is different in a slide that is in both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub text: bool,
    /// Its shapes and pictures, or how they or the letters look.
    pub look: bool,
    pub notes: bool,
    /// Its transition or its animations.
    pub motion: bool,
    pub comments: bool,
    /// Shown in one and hidden in the other.
    pub hidden: bool,
    pub layout: bool,
}
impl Changes {
    pub fn any(&self) -> bool {
        *self != Changes::default()
    }
}
/// A difference: a slide that is only here (it was removed there), only there (it was added), or
/// in both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Difference {
    pub here: Option<usize>,
    pub there: Option<usize>,
    pub moved: bool,
    pub changes: Changes,
}
#[derive(Clone, Debug, Default)]
pub struct Comparison {
    /// In the order of the other presentation, with the ones that are only here in between.
    pub rows: Vec<Difference>,
    /// How many slides are the same, in the same place.
    pub same: usize,
    /// The masters do not look the same: that is not a change of every slide.
    pub design: bool,
    /// The slides that are the same one, here and there.
    pairs: Vec<(usize, usize)>,
}

/// What a slide says and how it looks, to tell it from another.
struct Print {
    sid: u32,
    title: String,
    words: Vec<u64>,
    text: u64,
    look: u64,
    notes: u64,
    motion: u64,
    comments: u64,
    hidden: bool,
    layout: String,
    design: u64,
}
impl Print {
    fn changes(&self, o: &Print) -> Changes {
        Changes {
            text: self.text != o.text,
            look: self.look != o.look,
            notes: self.notes != o.notes,
            motion: self.motion != o.motion,
            comments: self.comments != o.comments,
            hidden: self.hidden != o.hidden,
            layout: self.layout != o.layout,
        }
    }
    fn whole(&self) -> u64 {
        hash(&(self.text, self.look, self.notes, self.motion, self.comments, self.hidden, &self.layout))
    }
    /// How alike the words of two slides are, from 0 to 1.
    fn alike(&self, o: &Print) -> f32 {
        let (a, b) = (&self.words, &o.words);
        let (mut i, mut j, mut n) = (0, 0, 0);
        while i < a.len() && j < b.len() {
            match a[i].cmp(&b[j]) {
                std::cmp::Ordering::Less => i += 1,
                std::cmp::Ordering::Greater => j += 1,
                std::cmp::Ordering::Equal => (i, j, n) = (i + 1, j + 1, n + 1),
            }
        }
        part(n, a, b)
    }
}
/// How much of what two slides say is the words that both have.
fn part(common: usize, a: &[u64], b: &[u64]) -> f32 {
    if common == 0 { 0. } else { 2. * common as f32 / (a.len() + b.len()) as f32 }
}
/// Which slides have each word: what one has in common with thousands is counted at once.
#[derive(Default)]
struct Index {
    words: Vec<u64>,
    slides: Vec<u32>,
}
impl Index {
    /// Of the ones that are free.
    fn of(v: &[Print], free: &[bool]) -> Index {
        let mut all: Vec<(u64, u32)> = v.iter().enumerate().filter(|x| free[x.0]).flat_map(|(j, p)| each(&p.words).map(move |w| (w, j as u32))).collect();
        all.sort_unstable();
        Index { words: all.iter().map(|x| x.0).collect(), slides: all.iter().map(|x| x.1).collect() }
    }
    /// How many of these words each slide has.
    fn common(&self, words: &[u64], n: &mut [u16]) {
        n.fill(0);
        for w in each(words) {
            let from = self.words.partition_point(|x| *x < w);
            let many = self.words[from..].iter().take_while(|x| **x == w).count();
            self.slides[from..from + many].iter().for_each(|j| n[*j as usize] += 1);
        }
    }
}
/// The words, in order, with the second time that one is said as another word, and so on.
fn each(words: &[u64]) -> impl Iterator<Item = u64> + '_ {
    let mut last = (0, 0u32);
    words.iter().map(move |w| {
        last = if last.0 == *w { (*w, last.1 + 1) } else { (*w, 1) };
        if last.1 == 1 { *w } else { hash(&last) }
    })
}
pub(super) fn hash(x: &(impl Hash + ?Sized)) -> u64 {
    let mut h = DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}

/// The names of the shapes of a slide and of what it leads to, which change without anything
/// being different: the first by their order and the second by what is in them.
#[derive(Default)]
struct Names {
    shapes: HashMap<String, usize>,
    targets: HashMap<String, u64>,
}
impl Names {
    /// What an element says, without what each program writes in its own way.
    fn feed(&self, e: &Elem, h: &mut DefaultHasher) {
        // Marks of when it was made or changed.
        let mark = |e: &Elem| e.is("ext") && e.elems().next().is_some() && e.elems().all(|x| matches!(x.local(), "creationId" | "modId"));
        if e.is("endParaRPr") || mark(e) || e.is("extLst") && e.elems().all(mark) {
            return;
        }
        let mut attrs = e.attributes();
        attrs.retain(|(k, _)| !k.starts_with("xmlns") && !matches!(k.as_str(), "dirty" | "err" | "smtClean" | "smtId" | "noProof" | "lang" | "altLang"));
        if matches!(e.local(), "cNvPr" | "cTn") {
            attrs.retain(|(k, _)| !matches!(k.as_str(), "id" | "name"));
        }
        // As if it was not there.
        if e.is("rPr") && attrs.is_empty() && e.elems().next().is_none() {
            return;
        }
        attrs.sort();
        e.local().hash(h);
        for (k, v) in attrs {
            let l = k.rsplit(':').next().unwrap_or(&k);
            l.hash(h);
            let shape = l == "spid" || l == "id" && matches!(e.local(), "stCxn" | "endCxn");
            match (self.shapes.get(&v).filter(|_| shape), self.targets.get(&v).filter(|_| k.contains(':'))) {
                (Some(n), _) => n.hash(h),
                (_, Some(n)) => n.hash(h),
                _ => v.hash(h),
            }
        }
        if e.is("txBody") {
            // How its letters look, not how many pieces they are in: what they say goes apart.
            let mut last = 0;
            for p in e.elems() {
                let runs = p.elems().filter(|r| is_text(r)).flat_map(|r| r.child("rPr"));
                for x in p.child("pPr").into_iter().chain(runs).chain(Some(p).filter(|p| !p.is("p"))) {
                    let mut one = DefaultHasher::new();
                    self.feed(x, &mut one);
                    let one = one.finish();
                    if one != std::mem::replace(&mut last, one) {
                        one.hash(h);
                    }
                }
            }
        } else if e.elems().next().is_some() {
            e.elems().for_each(|x| self.feed(x, h));
        } else {
            e.text().trim().hash(h);
        }
        0u8.hash(h);
    }
}
fn is_text(e: &Elem) -> bool {
    matches!(e.local(), "r" | "fld" | "br")
}
/// The text of a slide; the fields say what they are, not the number they had.
fn said(e: &Elem, o: &mut String) {
    if e.is("fld") {
        o.push_str(&e.attr("type").unwrap_or_default());
    } else if e.is("t") || ooxml::math_run::of_elem(e).is_some() {
        text_of(e, o);
    } else {
        e.elems().for_each(|x| said(x, o));
        if e.is("p") && !o.is_empty() && !o.ends_with('\n') {
            o.push('\n');
        }
    }
}

/// The parts already looked at: many slides have the same ones.
#[derive(Default)]
struct Parts {
    /// What is in each picture, chart...
    inside: HashMap<String, u64>,
    /// How each layout looks with its master.
    designs: HashMap<String, u64>,
}

impl Editor {
    fn print_of(&mut self, i: usize, seen: &mut Parts) -> R<Print> {
        let title = self.title(i);
        let notes = hash(self.notes(i).trim());
        let c = self.comments(i);
        let comments = hash(&c.iter().map(|c| (c.author.as_str(), c.text.as_str(), c.done)).collect::<Vec<_>>());
        let layout = self.layout_of(i).and_then(|k| self.layouts.get(k)).map(|l| (l.name.clone(), l.part.clone())).unwrap_or_default();
        let design = match seen.designs.get(&layout.1) {
            Some(d) => *d,
            None => {
                let master = Self::master_of_layout(&mut self.q, &layout.1);
                let look = master.and_then(|m| Self::look_of_master(&mut self.q, &m));
                let d = hash(&look);
                seen.designs.insert(layout.1.clone(), d);
                d
            }
        };
        self.load(i)?;
        let d = self.d(i).ok_or("no existe esa diapositiva")?.clone();
        let x = d.x.as_deref().ok_or("no existe esa diapositiva")?;
        let mut names = Names::default();
        for (id, r) in list_rels(&x.1, dir_of(&d.part)) {
            let v = match r.kind.as_str() {
                _ if r.external => hash(&r.target),
                // To which one it goes is not known by its name.
                "slide" => 1,
                "slideLayout" | "notesSlide" => continue,
                _ => match seen.inside.get(&r.target) {
                    Some(v) => *v,
                    None => {
                        let v = self.q.part(&r.target).map_or(0, |b| hash(&b));
                        seen.inside.insert(r.target.clone(), v);
                        v
                    }
                },
            };
            names.targets.insert(id, v);
        }
        let root = &x.0.root;
        root.walk(&mut |e| {
            if e.is("cNvPr") {
                let n = names.shapes.len();
                names.shapes.entry(e.attr("id").unwrap_or_default()).or_insert(n);
            }
        });
        let (mut look, mut motion) = (DefaultHasher::new(), DefaultHasher::new());
        for e in root.elems() {
            // A newer transition comes inside something else.
            let moves = |e: &Elem| matches!(e.local(), "transition" | "timing");
            let inside = e.is("AlternateContent") && e.elems().flat_map(|x| x.elems()).any(moves);
            names.feed(e, if moves(e) || inside { &mut motion } else { &mut look });
        }
        let mut text = String::new();
        if let Some(t) = tree_of(root) {
            said(t, &mut text);
        }
        let mut words: Vec<u64> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(MAX_WORDS).map(|w| hash(&w.to_lowercase())).collect();
        words.sort_unstable();
        Ok(Print {
            sid: d.sid,
            title,
            words,
            text: hash(text.trim()),
            look: look.finish(),
            notes,
            motion: motion.finish(),
            comments,
            hidden: matches!(root.attr("show").as_deref(), Some("0" | "false")),
            layout: layout.0,
            design,
        })
    }
    /// What is different in `other`. `stop` is asked before each slide.
    pub fn compare(&mut self, other: &mut Editor, stop: &dyn Fn() -> bool) -> R<Comparison> {
        let prints = |e: &mut Editor| {
            let mut seen = Parts::default();
            (0..e.num()).map(|i| if stop() { Err(STOPPED.to_string()) } else { e.print_of(i, &mut seen) }).collect::<R<Vec<_>>>()
        };
        let (a, b) = (prints(self)?, prints(other)?);
        let pairs = pair(&a, &b, stop)?;
        let still = in_order(&pairs);
        let there: HashMap<usize, usize> = pairs.iter().copied().collect();
        let mut rows = vec![];
        let mut same = 0;
        let mut only_there: HashSet<usize> = (0..b.len()).collect();
        // The ones only here go after the one they follow.
        let mut after = 0;
        for i in 0..a.len() {
            let Some(j) = there.get(&i).copied() else {
                rows.push(((after, 1, i), Difference { here: Some(i), there: None, moved: false, changes: Changes::default() }));
                continue;
            };
            only_there.remove(&j);
            let d = Difference { here: Some(i), there: Some(j), moved: !still.contains(&i), changes: a[i].changes(&b[j]) };
            if !d.moved {
                after = j + 1;
            }
            if d.moved || d.changes.any() {
                rows.push(((j + 1, 0, i), d));
            } else {
                same += 1;
            }
        }
        rows.extend(only_there.into_iter().map(|j| ((j + 1, 0, 0), Difference { here: None, there: Some(j), moved: false, changes: Changes::default() })));
        rows.sort_unstable_by_key(|r| r.0);
        let design = pairs.iter().any(|(i, j)| a[*i].design != b[*j].design);
        Ok(Comparison { rows: rows.into_iter().map(|r| r.1).collect(), same, design, pairs })
    }
    /// Makes here, in one step, those differences of `c`, by their place in its rows: what was
    /// added comes, what was removed goes, what was moved goes to its place, and what changed is
    /// put in the place of what there was. Returns where what came or moved is.
    pub fn bring(&mut self, from: &mut Editor, c: &Comparison, chosen: &[usize], design: bool) -> R<Vec<usize>> {
        let mut rows: Vec<Difference> = (0..c.rows.len()).filter(|k| chosen.contains(k)).map(|k| c.rows[k]).collect();
        let (n, m) = (self.num(), from.num());
        if c.pairs.iter().any(|(i, j)| *i >= n || *j >= m) || rows.iter().any(|r| r.here.is_some_and(|i| i >= n) || r.there.is_some_and(|j| j >= m)) {
            return Err("la presentación ha cambiado: compárala otra vez".into());
        }
        #[derive(Clone, Copy, PartialEq)]
        enum From {
            Here(usize),
            /// And the one here whose place it takes.
            There(usize, Option<usize>),
        }
        // Each slide of the other one, if it is here, and what stays where it is.
        let mut now: Vec<Option<From>> = vec![None; m];
        for (i, j) in &c.pairs {
            now[*j] = Some(From::Here(*i));
        }
        let mut order: Vec<From> = (0..n).map(From::Here).collect();
        let moved: HashSet<usize> = c.rows.iter().filter(|r| r.moved).filter_map(|r| r.there).collect();
        let mut placed: Vec<bool> = (0..m).map(|j| now[j].is_some() && !moved.contains(&j)).collect();
        order.retain(|x| !rows.iter().any(|r| *x == From::Here(r.here.unwrap_or(n)) && (r.there.is_none() || r.moved)));
        for r in &rows {
            if let (Some(i), Some(j)) = (r.here, r.there.filter(|_| r.changes.any())) {
                let new = From::There(j, Some(i));
                now[j] = Some(new);
                order.iter_mut().filter(|x| **x == From::Here(i)).for_each(|x| *x = new);
            }
        }
        // From the first to the last: each one after the one it follows there.
        rows.sort_unstable_by_key(|r| r.there);
        for r in rows.iter().filter(|r| r.moved || r.here.is_none()) {
            let Some(j) = r.there else { continue };
            let new = now[j].unwrap_or(From::There(j, None));
            let before = (0..j).rev().find(|k| placed[*k]).and_then(|k| now[k]);
            let at = before.and_then(|b| order.iter().position(|x| *x == b)).map_or(0, |p| p + 1);
            order.insert(at, new);
            now[j] = Some(new);
            placed[j] = true;
        }
        if order.is_empty() {
            return Err("una presentación necesita al menos una diapositiva".into());
        }
        let came: Vec<usize> = order.iter().filter_map(|x| if let From::There(j, _) = x { Some(*j) } else { None }).collect();
        // The links of what comes to slides that are here already.
        let known: HashMap<String, String> = c.pairs.iter().filter_map(|(i, j)| Some((key(&from.d(*j)?.part), self.d(*i)?.part.clone()))).collect();
        self.all_or_nothing(|e| {
            if !came.is_empty() {
                e.import_known(from, &came, n, design, known)?;
            }
            e.make(None, |e| {
                let old = e.state.slides.clone();
                let mut next = n;
                let mut taken: HashMap<String, String> = HashMap::new();
                e.state.slides = order
                    .iter()
                    .map(|x| match x {
                        From::Here(i) => old[*i].clone(),
                        From::There(_, place) => {
                            next += 1;
                            let mut d = old[next - 1].clone();
                            if let Some(was) = place.map(|i| &old[i]) {
                                // Custom shows and sections go on having it.
                                let d = Arc::make_mut(&mut d);
                                (d.sid, d.rid, d.section) = (was.sid, was.rid.clone(), was.section.clone());
                                taken.insert(key(&was.part), d.part.clone());
                            }
                            d
                        }
                    })
                    .collect();
                for (k, x) in order.iter().enumerate() {
                    let new = matches!(x, From::There(_, None)) || rows.iter().any(|r| r.moved && *x == now[r.there.unwrap_or(0)].unwrap_or(From::Here(n)));
                    if new {
                        e.settle(k..k + 1, false);
                    }
                }
                e.lead_to(&taken)
            })
        })?;
        Ok((0..order.len()).filter(|k| matches!(order[*k], From::There(..)) || rows.iter().any(|r| r.moved && r.there.and_then(|j| now[j]) == Some(order[*k]))).collect())
    }
    /// The links to some slides go to the ones that took their place.
    fn lead_to(&mut self, taken: &HashMap<String, String>) -> R<()> {
        if taken.is_empty() {
            return Ok(());
        }
        for i in 0..self.num() {
            let d = self.state.slides[i].clone();
            let dir = dir_of(&d.part);
            let rels = match d.x.as_deref() {
                Some(x) => list_rels(&x.1, dir),
                None => self.q.relationships(&d.part),
            };
            let to: Vec<(String, String)> = rels.into_iter().filter(|(_, r)| r.kind == "slide" && !r.external).filter_map(|(id, r)| Some((id, relative(dir, taken.get(&key(&r.target))?)))).collect();
            if to.is_empty() {
                continue;
            }
            for e in self.touch(i)?.1.root.elems_mut() {
                if let Some(t) = e.attr("Id").and_then(|id| to.iter().find(|t| t.0 == id)) {
                    e.set_attr("Target", &t.1);
                }
            }
        }
        Ok(())
    }
}

/// Which slides are the same one, by their place here. `stop` is asked before each slide too.
fn pair(a: &[Print], b: &[Print], stop: &dyn Fn() -> bool) -> R<Vec<(usize, usize)>> {
    let mut there: Vec<Option<usize>> = vec![None; a.len()];
    let mut free = vec![true; b.len()];
    let join = |i: usize, j: usize, there: &mut [Option<usize>], free: &mut [bool]| {
        if there[i].is_none() && free[j] {
            (there[i], free[j]) = (Some(j), false);
        }
    };
    // The ones that did not change at all, in the same order as far as they are; then the rest.
    let whole = |v: &[Print]| v.iter().map(Print::whole).collect::<Vec<_>>();
    let (wa, wb) = (whole(a), whole(b));
    for (i, j) in common(&wa, &wb, stop)? {
        join(i, j, &mut there, &mut free);
    }
    let mut places: HashMap<u64, Vec<usize>> = HashMap::new();
    (0..b.len()).rev().for_each(|j| places.entry(wb[j]).or_default().push(j));
    for i in 0..a.len() {
        while there[i].is_none() {
            let Some(j) = places.get_mut(&wa[i]).and_then(Vec::pop) else { break };
            join(i, j, &mut there, &mut free);
        }
    }
    // The same number in the file, if they say something alike: two files that have nothing to do
    // with each other have the same numbers.
    let numbers: HashMap<u32, usize> = b.iter().enumerate().map(|(j, p)| (p.sid, j)).collect();
    for i in 0..a.len() {
        if let Some(j) = numbers.get(&a[i].sid) {
            let (x, y) = (&a[i], &b[*j]);
            if !x.title.is_empty() && x.title == y.title || x.alike(y) >= 0.3 {
                join(i, *j, &mut there, &mut free);
            }
        }
    }
    // The most alike ones first.
    let mut alike: Vec<(f32, usize, usize)> = vec![];
    let index = if there.contains(&None) { Index::of(b, &free) } else { Index::default() };
    let mut common = vec![0; b.len()];
    for i in (0..a.len()).filter(|i| there[*i].is_none()) {
        if stop() {
            return Err(STOPPED.into());
        }
        let mut v: Vec<(f32, usize, usize)> = vec![];
        index.common(&a[i].words, &mut common);
        for (j, p) in b.iter().enumerate().filter(|x| free[x.0]) {
            let title = !p.title.is_empty() && p.title == a[i].title;
            let s = part(common[j] as usize, &a[i].words, &p.words).max(if title { 0.6 } else { 0. });
            if s >= 0.5 {
                v.push((s, i, j));
            }
        }
        v.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.2.abs_diff(i).cmp(&y.2.abs_diff(i))));
        v.truncate(MAX_ALIKE);
        alike.extend(v);
    }
    alike.sort_by(|x, y| y.0.total_cmp(&x.0));
    for (_, i, j) in alike {
        join(i, j, &mut there, &mut free);
    }
    // Without words: a slide of pictures alone between the same two is the same one.
    for i in 0..a.len() {
        let j = if i == 0 { Some(0) } else { there[i - 1].map(|j| j + 1) };
        let next = there.get(i + 1).copied();
        let Some(j) = j.filter(|j| *j < b.len() && free[*j]) else { continue };
        let ends = next.map_or(j + 1 == b.len(), |n| n == Some(j + 1));
        if ends && a[i].words.is_empty() && b[j].words.is_empty() {
            join(i, j, &mut there, &mut free);
        }
    }
    Ok(there.into_iter().enumerate().filter_map(|(i, j)| Some((i, j?))).collect())
}
/// The longest run of equal things in the same order in both.
fn common(a: &[u64], b: &[u64], stop: &dyn Fn() -> bool) -> R<Vec<(usize, usize)>> {
    let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let mut v: Vec<(usize, usize)> = (0..start).map(|k| (k, k)).collect();
    let (a, b) = (&a[start..], &b[start..]);
    let w = b.len() + 1;
    let size = (a.len() + 1) * w;
    let mut t = vec![0u16; if size > MAX_TABLE { 1 } else { size }];
    // It takes the one times the other: with far more slides than anybody has, only the start counts.
    if t.len() == 1 {
        return Ok(v);
    }
    for i in (0..a.len()).rev() {
        if stop() {
            return Err(STOPPED.into());
        }
        for j in (0..b.len()).rev() {
            t[i * w + j] = if a[i] == b[j] { t[(i + 1) * w + j + 1] + 1 } else { t[(i + 1) * w + j].max(t[i * w + j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            v.push((i + start, j + start));
            (i, j) = (i + 1, j + 1);
        } else if t[(i + 1) * w + j] >= t[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    Ok(v)
}
/// The slides here that did not have to be moved: the most that are in the same order in both.
fn in_order(pairs: &[(usize, usize)]) -> HashSet<usize> {
    // The end of the best run of each length, and which one goes before each.
    let mut ends: Vec<usize> = vec![];
    let mut before = vec![usize::MAX; pairs.len()];
    for (k, p) in pairs.iter().enumerate() {
        let n = ends.partition_point(|e| pairs[*e].1 < p.1);
        if n > 0 {
            before[k] = ends[n - 1];
        }
        if n == ends.len() { ends.push(k) } else { ends[n] = k }
    }
    let mut v = HashSet::new();
    let mut k = ends.last().copied().unwrap_or(usize::MAX);
    while let Some(p) = pairs.get(k) {
        v.insert(p.0);
        k = before[k];
    }
    v
}

#[cfg(test)]
#[path = "versions_tests.rs"]
mod tests;
