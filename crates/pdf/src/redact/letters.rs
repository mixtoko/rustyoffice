//! The letters of a page, wherever they are: which ones an area has, and where some text is, also
//! in pieces, turned, or one letter at a time.
use ooxml::light_sort::LightSort as _;
use super::{meets, Area};
use document::redact::{places, Secrets};
use render::fonts::Glyph;
use render::{metafile, Command, Fonts, Shape};
use std::collections::{BTreeMap, HashMap, HashSet};
use swash::scale::ScaleContext;

/// The width of a mark is rounded up to this, so that it does not measure the word.
const STEP: f32 = 6.;
/// Most marks of one search on a page.
const MAX_FOUND: usize = 1000;
/// Letters further apart than this, in ems, are of two words.
const GAP: f32 = 0.15;

/// The outline of each glyph, in ems and with its height upwards; nothing for a space.
#[derive(Default)]
pub(super) struct Ink {
    known: HashMap<(u64, u16), Option<Area>>,
    cx: ScaleContext,
}
impl Ink {
    fn of(&mut self, s: &Shape, g: &Glyph) -> Option<Area> {
        let f = &s.faces[g.face as usize];
        let cx = &mut self.cx;
        let ink = *self.known.entry((f.key, g.id)).or_insert_with(|| {
            let mut e = cx.builder(f.font()).size(1000.).hint(false).variations(f.variations()).build();
            let o = e.scale_outline(g.id)?;
            let b = o.bounds();
            let mut b = [b.min.x, b.min.y, b.max.x, b.max.y].map(|v| v / 1000.);
            if !(b[2] > b[0] && b[3] > b[1]) || b.iter().any(|v| !v.is_finite()) {
                return None;
            }
            if f.fake_italic {
                let k = 12f32.to_radians().tan();
                b = [b[0] + (b[1] * k).min(0.), b[1], b[2] + (b[3] * k).max(0.), b[3]];
            }
            if f.fake_bold {
                b = [b[0] - 0.02, b[1] - 0.02, b[2] + 0.02, b[3] + 0.02];
            }
            Some(b)
        });
        let k = s.look.stretch;
        if k == 1. { ink } else { ink.map(|b| [b[0] * k, b[1], b[2] * k, b[3]]) }
    }
}

/// The sine and the cosine of a turn. Those of a right angle are the exact ones: with others, where
/// something is along its line would show in the last digits of how high it is.
pub(super) fn turn(rotation: f32) -> (f32, f32) {
    match rotation.rem_euclid(360.) {
        0. => (0., 1.),
        90. => (1., 0.),
        180. => (0., -1.),
        270. => (-1., 0.),
        _ => rotation.to_radians().sin_cos(),
    }
}

/// Where a glyph is painted: in its line, and that line on the page.
#[derive(Clone, Copy, Debug)]
pub(super) struct Place {
    /// Along the line and above it, in points.
    own: Area,
    at: (f32, f32),
    sin: f32,
    cos: f32,
    size: f32,
}
impl Place {
    fn point(&self, u: f32, v: f32) -> (f32, f32) {
        (self.at.0 + u * self.cos - v * self.sin, self.at.1 - u * self.sin - v * self.cos)
    }
    /// The box around it on the page.
    pub fn page(&self) -> Area {
        around([(0, 1), (2, 1), (0, 3), (2, 3)].map(|(i, j)| self.point(self.own[i], self.own[j])))
    }
    /// An area as a line that goes by `at` sees it: along it, from the corner of the page.
    pub fn seen_from(a: Area, at: (f32, f32), rotation: f32) -> Area {
        let (sin, cos) = turn(rotation);
        let b = on(&Place { own: a, at, sin, cos, size: 1. }, a);
        let zero = at.0 * cos - at.1 * sin;
        [b[0] + zero, b[1], b[2] + zero, b[3]]
    }
    /// Whether an area has more of it than a sliver.
    pub fn is_in(&self, a: Area) -> bool {
        let deep = |b: Area, a: Area| {
            (0..2).all(|k| {
                let least = (0.08 * (b[k + 2] - b[k])).min(0.06 * self.size).min(0.4 * (a[k + 2] - a[k]));
                b[k + 2].min(a[k + 2]) - b[k].max(a[k]) > least
            })
        };
        // From the page and from the line: at an angle, both have to agree.
        deep(self.page(), a) && (self.sin == 0. || deep(self.own, on(self, a)))
    }
}
fn around(p: [(f32, f32); 4]) -> Area {
    p.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)])
}
/// An area as the line sees it.
fn on(l: &Place, a: Area) -> Area {
    around([(0, 1), (2, 1), (0, 3), (2, 3)].map(|(i, j)| {
        let (x, y) = (a[i] - l.at.0, a[j] - l.at.1);
        (x * l.cos - y * l.sin, -x * l.sin - y * l.cos)
    }))
}
/// From where to where an area is along a line of text, from where the text begins.
pub(super) fn along(a: Area, at: (f32, f32), rotation: f32) -> (f32, f32) {
    let (sin, cos) = turn(rotation);
    let b = on(&Place { own: a, at, sin, cos, size: 1. }, a);
    (b[0], b[2])
}
/// Whether a line of text that begins at `at` goes by an area, before or after it.
pub(super) fn on_line(a: Area, at: (f32, f32), size: f32, rotation: f32) -> bool {
    let (sin, cos) = turn(rotation);
    let b = on(&Place { own: a, at, sin, cos, size }, a);
    b[1] < 0.9 * size && b[3] > -0.3 * size
}
pub(super) fn box_of(s: &Shape, g: &Glyph, at: (f32, f32), size: f32, rotation: f32, ink: &mut Ink) -> Place {
    let (sin, cos) = turn(rotation);
    // A space is as wide as it is, and as high as a small letter. A font of pictures says no more.
    let color = || [b"COLR", b"CBDT", b"sbix", b"SVG "].iter().any(|t| s.faces[g.face as usize].font().table(swash::tag_from_bytes(t)).is_some());
    let i = ink.of(s, g).unwrap_or_else(|| if color() { [0., -0.2, g.advance.max(0.05), 0.9] } else { [0., 0., g.advance.max(0.01), 0.5] });
    Place { own: [(g.x + i[0]) * size, (g.y + i[1]) * size, (g.x + i[2]) * size, (g.y + i[3]) * size], at, sin, cos, size }
}

struct Letter {
    /// What it stands for: several, for a ligature.
    text: String,
    place: Place,
    /// Where it starts and ends along its line.
    span: (f32, f32),
    /// The direction of the line, and how far it is from the corner of the page.
    turn: i32,
    height: f32,
}
/// In the order they are drawn, and each text as it is read.
fn all(commands: &[Command], ink: &mut Ink) -> Vec<Letter> {
    let mut o = vec![];
    for c in commands {
        let Command::Text { x, y, size, shape, rotation, .. } = c else { continue };
        let mut by_byte: BTreeMap<u32, Letter> = BTreeMap::new();
        for g in shape.glyphs.iter().filter(|g| (g.face as usize) < shape.faces.len()) {
            let p = box_of(shape, g, (*x, *y), *size, *rotation, ink);
            // From the corner of the page, so that all the texts of a line agree.
            let zero = x * p.cos - y * p.sin;
            let span = (zero + g.x * size, zero + (g.x + g.advance) * size);
            by_byte
                .entry(g.byte)
                .and_modify(|l| {
                    l.span = (l.span.0.min(span.0), l.span.1.max(span.1));
                    let (a, b) = (l.place.own, p.own);
                    l.place.own = [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
                })
                .or_insert_with(|| Letter { text: String::new(), span, turn: rotation.rem_euclid(360.).round() as i32 % 360, height: x * p.sin + y * p.cos, place: p });
        }
        let starts: Vec<u32> = by_byte.keys().copied().collect();
        for (k, (b, mut l)) in by_byte.into_iter().enumerate() {
            let end = starts.get(k + 1).map_or(shape.text.len(), |b| *b as usize);
            l.text = shape.text.get(b as usize..end).unwrap_or("").to_string();
            o.push(l);
        }
    }
    o
}
impl Letter {
    fn same_line(&self, o: &Letter) -> bool {
        self.turn == o.turn && (self.height - o.height).abs() < 0.3 * self.place.size.max(o.place.size)
    }
}

/// Text to look in, with the letter each character is of. Lines end in `\n`.
type Read = Vec<(char, Option<usize>)>;
/// The letters in some order, with the spaces that only their places tell.
fn read(v: &[Letter], order: &[usize]) -> Read {
    let mut o: Read = vec![];
    let mut last: Option<&Letter> = None;
    for &i in order {
        let l = &v[i];
        if let Some(p) = last {
            if !p.same_line(l) {
                o.push(('\n', None));
            } else {
                // Letters painted twice to look bold are read once.
                if p.text == l.text && (p.span.0 - l.span.0).abs() < 0.1 * l.place.size && !l.text.trim().is_empty() {
                    continue;
                }
                let gap = if l.span.0 >= p.span.0 { l.span.0 - p.span.1 } else { p.span.0 - l.span.1 };
                if gap.abs() > GAP * l.place.size.max(p.place.size) {
                    o.push((' ', None));
                }
            }
        }
        o.extend(l.text.chars().map(|c| (c, Some(i))));
        last = Some(l);
    }
    o
}
/// By lines, from top to bottom, whatever the order they were drawn in.
fn by_place(v: &[Letter]) -> Vec<usize> {
    let mut o: Vec<usize> = (0..v.len()).collect();
    o.light_sort_by(|a, b| v[*a].turn.cmp(&v[*b].turn).then(v[*a].height.total_cmp(&v[*b].height)));
    let mut from = 0;
    for i in 1..=o.len() {
        if i == o.len() || !v[o[i]].same_line(&v[o[i - 1]]) {
            o[from..i].light_sort_by(|a, b| v[*a].span.0.total_cmp(&v[*b].span.0));
            from = i;
        }
    }
    o
}

/// A place where the text is: one area for each line it is in.
pub type Found = Vec<Area>;

/// Every place where some text is on a page, in what it writes and in its vector pictures. What is
/// seen in photos and scanned pages is not text.
pub fn find(commands: &[Command], want: &str) -> Vec<Found> {
    let mut fonts: Option<Box<Fonts>> = None;
    let drawn = metafile::expand(commands, &mut fonts);
    let mut ink = Ink::default();
    let v = all(drawn.as_deref().unwrap_or(commands), &mut ink);
    let mut hits: Vec<Vec<usize>> = vec![];
    let mut known: HashSet<Vec<usize>> = HashSet::new();
    let letters = want.chars().filter(|c| c.is_alphanumeric()).count();
    let spaceless: String = want.chars().filter(|c| !c.is_whitespace()).collect();
    for order in [(0..v.len()).collect(), by_place(&v)] {
        let r = read(&v, &order);
        // A word cut at the end of a line, and letters set apart: `Z o r a`.
        let mut joined: Read = Vec::with_capacity(r.len());
        for c in &r {
            if c.0 == '\n' && joined.last().is_some_and(|c| matches!(c.0, '-' | '\u{AD}' | '\u{2010}')) {
                joined.pop();
                continue;
            }
            joined.push(*c);
        }
        let plain: Read = r.iter().filter(|c| !c.0.is_whitespace()).copied().collect();
        // Where a word begins or ends in it.
        let mut edges: HashSet<Option<usize>> = HashSet::new();
        for (i, c) in r.iter().enumerate() {
            if i == 0 || !r[i - 1].0.is_alphanumeric() || r.get(i + 1).is_none_or(|n| !n.0.is_alphanumeric()) {
                edges.insert(c.1);
            }
        }
        for (r, want, whole) in [(&r, want, false), (&joined, want, false), (&plain, &*spaceless, true)] {
            if whole && letters < 5 {
                continue;
            }
            let text: String = r.iter().map(|c| c.0).collect();
            let at: HashMap<usize, usize> = text.char_indices().enumerate().map(|(k, (b, _))| (b, k)).collect();
            for (a, b) in places(&text, want) {
                let (a, b) = (at.get(&a).copied().unwrap_or(0), at.get(&b).copied().unwrap_or(r.len()));
                let mut h: Vec<usize> = r[a..b].iter().filter_map(|c| c.1).collect();
                h.light_sort();
                h.dedup();
                let ends = |i: usize| r.get(i).is_some_and(|c| edges.contains(&c.1));
                if h.is_empty() || whole && !(ends(a) && ends(b - 1)) || hits.len() >= MAX_FOUND || !known.insert(h.clone()) {
                    continue;
                }
                hits.push(h);
            }
        }
    }
    // A hit whose letters are all in another one says nothing new.
    let sets: Vec<HashSet<usize>> = hits.iter().map(|h| h.iter().copied().collect()).collect();
    let marked: HashSet<usize> = hits.iter().flatten().copied().collect();
    let more: Vec<&Letter> = v.iter().enumerate().filter(|(i, l)| !marked.contains(i) && !l.text.trim().is_empty()).map(|x| x.1).collect();
    let mut o: Vec<Found> = vec![];
    let mut taken: HashSet<usize> = HashSet::new();
    for (k, h) in hits.iter().enumerate() {
        if sets.iter().enumerate().any(|(j, s)| j != k && s.len() > h.len() && h.iter().all(|i| s.contains(i))) || h.iter().all(|i| taken.contains(i)) {
            continue;
        }
        taken.extend(h);
        let mut lines: Vec<Vec<usize>> = vec![];
        for i in h {
            let l = &v[*i];
            // At an angle, a box around several letters would take in those of other lines.
            let near = |q: &Vec<usize>| q.last().is_some_and(|j| l.turn % 90 == 0 && l.same_line(&v[*j]) && (l.span.0 - v[*j].span.1).max(v[*j].span.0 - l.span.1) < 3. * l.place.size);
            match lines.last_mut().filter(|q| near(q)) {
                Some(q) => q.push(*i),
                None => lines.push(vec![*i]),
            }
        }
        o.push(lines.iter().map(|q| mark(&v, q, &more)).collect());
    }
    o
}
/// An area for some letters of one line, a little wider than they are but without its neighbours.
fn mark(v: &[Letter], line: &[usize], others: &[&Letter]) -> Area {
    let first = &v[line[0]];
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for i in line {
        let p = v[*i].place.page();
        b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[2]), b[3].max(p[3])];
    }
    // As high for a word without tall letters as for any other.
    let k = if first.turn % 180 == 90 { 1 } else { 0 };
    let near: Vec<&&Letter> = others.iter().filter(|l| meets(l.place.page(), [b[0] - 40., b[1] - 40., b[2] + 40., b[3] + 40.])).collect();
    let free = |a: Area| !near.iter().any(|l| l.place.is_in(a));
    if first.turn % 90 == 0 {
        let line = first.place;
        let full = around([line.point(0., -0.22 * line.size), line.point(0., 0.78 * line.size), line.point(0., 0.), line.point(0., 0.)]);
        for j in [1 - k, 3 - k] {
            let mut a = b;
            a[j] = if j < 2 { b[j].min(full[j]) } else { b[j].max(full[j]) };
            if free(a) {
                b = a;
            }
        }
    }
    b = [b[0] - 0.2, b[1] - 0.2, b[2] + 0.2, b[3] + 0.2];
    if first.turn % 90 != 0 {
        return b;
    }
    // In whole points, so that its edges do not say exactly where the word began.
    let mut a = b;
    (a[k], a[k + 2]) = (b[k].floor(), b[k + 2].ceil());
    if !free(a) {
        return b;
    }
    // And a little at each side, while it steps on nothing.
    let mut stuck = [false; 2];
    while (a[k + 2] - a[k]) % STEP > 0.01 && stuck != [true; 2] {
        for (s, side) in [k + 2, k].into_iter().enumerate() {
            let mut c = a;
            c[side] += if s == 0 { 1. } else { -1. };
            stuck[s] = !free(c);
            if !stuck[s] && (a[k + 2] - a[k]) % STEP > 0.01 {
                a = c;
            }
        }
    }
    a
}

/// What the areas have, by lines.
pub(super) fn covered(commands: &[Command], areas: &[Area], ink: &mut Ink) -> Vec<String> {
    let v: Vec<Letter> = all(commands, ink).into_iter().filter(|l| areas.iter().any(|a| l.place.is_in(*a))).collect();
    let mut o = vec![];
    for order in [(0..v.len()).collect(), by_place(&v)] {
        let s: String = read(&v, &order).iter().map(|c| c.0).collect();
        o.extend(s.lines().map(|l| l.trim().to_string()));
        // A name in two lines is one.
        if s.lines().count() == 2 {
            o.push(s.replace('\n', " "));
        }
    }
    o.light_sort();
    o.dedup();
    o.retain(|s| s.chars().filter(|c| c.is_alphanumeric()).count() > 3);
    o
}
/// How many lines say something of what was covered.
pub(super) fn lines_with(commands: &[Command], s: &Secrets, ink: &mut Ink) -> usize {
    if s.is_empty() {
        return 0;
    }
    let v = all(commands, ink);
    let count = |order: Vec<usize>| read(&v, &order).iter().map(|c| c.0).collect::<String>().lines().filter(|l| s.are_in(l)).count();
    count((0..v.len()).collect()).max(count(by_place(&v)))
}
