//! The lines of text that go by an area, laid out again. The spaces of a justified line, and its
//! letters set apart or closer, add up to its width: with them anybody could work out how wide
//! what was covered is. So every stretch of what is left starts at a whole point, and goes on with
//! the spaces and the letters as the font has them.
use ooxml::light_sort::LightSort as _;
use super::letters::{turn, Place};
use super::{letters, Area, Doubt};
use layout::PageLink;
use render::fonts::Glyph;
use render::{Command, Face, Shape};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

/// Letters set apart on purpose stay so, in steps of this many points.
const STEP: f32 = 0.5;
/// Two places are the same one.
const NEAR: f32 = 0.06;
/// What goes with turned lines is looked at for each turn there is; no more than this in all.
const MAX_TURNED: usize = 5_000_000;
/// Things looked at in all the lines of a page: large letters between small ones make thousands of
/// lines, each with everything of the page near it.
const MAX_LOOKED: usize = 20_000_000;
/// Things that begin at the same place of a line, looked at one by one.
const SAME: usize = 16;

/// The advances as the font has them, in ems.
struct Widths<'a> {
    font: swash::FontRef<'a>,
    coords: Vec<i16>,
    em: f32,
}
impl<'a> Widths<'a> {
    fn new(f: &'a Face) -> Self {
        let font = f.font();
        let coords = font.variations().normalized_coords(f.variations()).collect();
        Widths { font, coords, em: font.metrics(&[]).units_per_em.max(1) as f32 }
    }
    fn of(&self, g: u16) -> f32 {
        self.font.glyph_metrics(&self.coords).advance_width(g) / self.em
    }
    fn space(&self) -> f32 {
        let g = self.font.charmap().map(' ');
        let w = if g == 0 { 0. } else { self.of(g) };
        if (0.1..0.8).contains(&w) { w } else { 0.25 }
    }
}

/// Something on the line: along it, in points, where it was and where it goes.
struct Item {
    at: usize,
    was: (f32, f32),
    goes: (f32, f32),
    size: f32,
    /// How wide a space of its font is.
    space: f32,
    /// From where the text is drawn to its first letter.
    lead: f32,
    shape: Option<Arc<Shape>>,
    /// How wide it is now.
    wide: f32,
    /// From how many of its letters some width can be taken, and how many are before the first seen.
    letters: (usize, usize),
    /// Where it was drawn, and how.
    old: Option<(f32, Arc<Shape>)>,
    /// Goes on from the one before it.
    joined: bool,
    /// An area comes before it.
    after: bool,
    /// The area that is over or under it, if it is seen because it does not reach it.
    zone: Option<usize>,
}

/// The letters with the widths of their font, and where the first one starts and the last one ends,
/// before and now; and how many letters are between both, and before.
type Fitted = (Shape, (f32, f32), (f32, f32), (usize, usize));
fn natural(s: &Shape, size: f32) -> Option<Fitted> {
    let widths: Vec<Widths> = s.faces.iter().map(|f| Widths::new(f)).collect();
    let own: Vec<f32> = s.glyphs.iter().map(|g| widths.get(g.face as usize).map_or(g.advance, |w| w.of(g.id) * s.look.stretch)).collect();
    // What every letter has besides its width; the last one may have been closer to one that is gone.
    let whole = |i: usize| ((s.glyphs[i].advance - own[i]) * 10_000.).round() as i32;
    let n = s.glyphs.len();
    let mut more: Vec<i32> = (0..if n > 1 { n - 1 } else { n }).map(whole).collect();
    more.sort_unstable();
    let set = more.chunk_by(|a, b| a == b).max_by_key(|c| (c.len(), -c[0].abs())).map_or(0, |c| c[0]) as f32 / 10_000.;
    // A little is only to fit, and tells how much there was to fit.
    let apart = if (set * size).abs() < 1. { 0. } else { (set * size / STEP).round() * STEP / size };
    let (mut was, mut now) = (0f32, 0f32);
    let (mut a, mut b): (Option<(f32, f32)>, (f32, f32)) = (None, (0., 0.));
    let mut seen = (0, 0);
    let mut glyphs = Vec::with_capacity(n);
    for (i, g) in s.glyphs.iter().enumerate() {
        // Kerning, in units of the font.
        let kern = g.advance - own[i] - set;
        let em = widths.get(g.face as usize).map_or(1000., |w| w.em);
        let kern = if i + 1 == n || kern.abs() < 2e-4 { 0. } else { (kern * em).round() / em };
        let advance = own[i] + kern + apart;
        if !s.text.get(g.byte as usize..).and_then(|t| t.chars().next()).is_none_or(char::is_whitespace) {
            if a.is_none() {
                (a, seen.0) = (Some((was, now)), i);
            }
            seen.1 = i;
            b = (was + g.advance, now + own[i] + kern);
        }
        glyphs.push(Glyph { x: now + ((g.x - was) * em).round() / em, advance, ..*g });
        was += g.advance;
        now += advance;
    }
    let a = a?;
    Some((Shape { text: s.text.clone(), faces: s.faces.clone(), glyphs, width: now, rtl: s.rtl, look: s.look }, (a.0, b.0), (a.1, b.1), (seen.1 - seen.0, seen.0)))
}

/// Along the line and down the page, of a point, and back.
pub(super) fn turned(x: f32, y: f32, (sin, cos): (f32, f32)) -> (f32, f32) {
    (x * cos - y * sin, x * sin + y * cos)
}
fn back(u: f32, v: f32, (sin, cos): (f32, f32)) -> (f32, f32) {
    (u * cos + v * sin, v * cos - u * sin)
}

/// A line: its texts, by their place in the orders.
struct Line {
    rotation: f32,
    height: f32,
    size: f32,
    texts: Vec<usize>,
}
fn lines(o: &[Command], areas: &[Area], cancel: &AtomicBool) -> Vec<Line> {
    let mut v: Vec<(f32, f32, f32, usize)> = vec![];
    for (i, c) in o.iter().enumerate() {
        if cancel.load(Relaxed) {
            return vec![];
        }
        if let Command::Text { x, y, size, rotation, .. } = c {
            if *size > 0. && areas.iter().any(|a| letters::on_line(*a, (*x, *y), *size, *rotation)) {
                let t = turn(*rotation);
                v.push((*rotation, turned(*x, *y, t).1, *size, i));
            }
        }
    }
    v.light_sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.3.cmp(&b.3)));
    let mut o: Vec<Line> = vec![];
    for (rotation, height, size, i) in v {
        // Also what is raised or lowered on it; but a big text next to several lines is not of them all.
        let on = |l: &&mut Line| {
            let (big, small, apart) = (size.max(l.size), size.min(l.size), (height - l.height).abs());
            l.rotation == rotation && apart < 0.5 * big && (big < 1.9 * small || apart < 0.5 * small)
        };
        match o.iter_mut().rev().take(4).find(on) {
            Some(l) => {
                if size > l.size {
                    (l.size, l.height) = (size, height);
                }
                l.texts.push(i);
            }
            _ => o.push(Line { rotation, height, size, texts: vec![i] }),
        }
    }
    o
}

/// The areas as a line sees them, one after another and apart.
pub(super) struct Hidden(Vec<(f32, f32)>);
impl Hidden {
    /// The one that has the middle of something, or its own middle in it.
    pub fn zone(&self, a: f32, b: f32) -> Option<usize> {
        let m = (a + b) / 2.;
        let k = self.0.partition_point(|h| h.1 < m);
        [k.checked_sub(1), Some(k)].into_iter().flatten().find(|k| self.0.get(*k).is_some_and(|h| h.0 <= m && m <= h.1 || a < middle(h) && middle(h) < b))
    }
    pub fn new(mut v: Vec<(f32, f32)>) -> Self {
        v.light_sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut o: Vec<(f32, f32)> = vec![];
        for h in v {
            match o.last_mut() {
                Some(l) if h.0 <= l.1 => l.1 = l.1.max(h.1),
                _ => o.push(h),
            }
        }
        Hidden(o)
    }
    /// The last one that `f` is true for; it is for all before it too.
    fn last(&self, f: impl Fn(&(f32, f32)) -> bool) -> Option<(f32, f32)> {
        self.0[..self.0.partition_point(f)].last().copied()
    }
    fn first(&self, f: impl Fn(&(f32, f32)) -> bool) -> Option<(f32, f32)> {
        self.0.get(self.0.partition_point(|h| !f(h))).copied()
    }
    /// The one that a place is in or next to, as what was cut there.
    fn at(&self, u: f32) -> Option<(f32, f32)> {
        self.last(|h| h.0 - STEP < u).filter(|h| u < h.1 + STEP)
    }
    /// Whether there is one between two things.
    fn between(&self, a: (f32, f32), b: (f32, f32)) -> bool {
        self.first(|h| h.1 > a.1 - NEAR && middle(h) > a.0).is_some_and(|h| h.0 < b.0 + NEAR && middle(&h) < b.1)
    }
}
fn middle(h: &(f32, f32)) -> f32 {
    (h.0 + h.1) / 2.
}

/// What may go with a line: by its height, for one of the turns there are.
struct Near(Vec<(f32, usize)>);
impl Near {
    fn new(mut v: Vec<(f32, usize)>) -> Self {
        v.light_sort_by(|a, b| a.0.total_cmp(&b.0));
        Near(v)
    }
    /// What is near a line, in the order it is drawn. Nothing when there is no more `left` to look at.
    fn of(&self, l: &Line, left: &mut Option<usize>) -> Vec<usize> {
        let (a, b) = (l.height - 1.9 * l.size, l.height + 0.6 * l.size);
        let from = self.0.partition_point(|x| x.0 < a);
        let to = self.0.partition_point(|x| x.0 <= b).max(from);
        *left = left.and_then(|n| n.checked_sub(to - from));
        if left.is_none() {
            return vec![];
        }
        let mut v: Vec<usize> = self.0[from..to].iter().map(|x| x.1).collect();
        v.sort_unstable();
        v
    }
}

/// Lays out again the lines that go by an area, with what underlines them, the pictures between
/// their words and their links. `whole` is from where to where each thing went down the page before
/// it was cut: a piece of the background of the page may be as high as a line. All the texts are
/// laid out, also when it fails.
pub(super) fn settle(o: &mut Vec<Command>, whole: &[Area], links: &mut [PageLink], areas: &[Area], cancel: &AtomicBool) -> Result<(), Doubt> {
    let lines = lines(o, areas, cancel);
    if lines.is_empty() {
        return Ok(());
    }
    let biggest = lines.iter().fold(0f32, |m, l| m.max(l.size));
    let mut s = Settling {
        gone: vec![false; o.len()],
        done: vec![false; o.len()],
        linked: vec![false; links.len()],
        images: Near::new(o.iter().enumerate().filter_map(|(i, c)| if let Command::Image { y, h, .. } = c { Some((y + h, i)) } else { None }).collect()),
        links: Near::new(links.iter().enumerate().map(|(i, l)| (l.bbox[1], i)).collect()),
        whole,
        left: Some(MAX_LOOKED),
    };
    let drawn = |c: &Command| matches!(c, Command::Line { .. } | Command::Rect { .. } | Command::Overlay { .. } | Command::Polygon { .. } | Command::Figure(_));
    let drawn: Vec<usize> = (0..o.len()).filter(|i| drawn(&o[*i])).collect();
    let mut by_turn: HashMap<u32, Near> = HashMap::new();
    let mut left = MAX_TURNED;
    let mut all = Ok(());
    for l in lines {
        if cancel.load(Relaxed) {
            return Err(Doubt);
        }
        let near = by_turn.entry(l.rotation.to_bits()).or_insert_with(|| {
            if l.rotation != 0. {
                if left < drawn.len() {
                    all = Err(Doubt);
                    return Near(vec![]);
                }
                left -= drawn.len();
            }
            let t = turn(l.rotation);
            Near::new(drawn.iter().map(|i| (extent(&o[*i], whole.get(*i), l.rotation, t)[1], *i)).collect())
        });
        s.one(&l, o, links, areas, near);
    }
    if s.left.is_none() {
        all = Err(Doubt);
    }
    if all.is_err() {
        // Some of what goes with the words is where it was, and would measure them in the picture.
        for i in drawn {
            let b = whole.get(i).copied().unwrap_or_default();
            s.gone[i] |= !s.done[i] && (b[2] - b[0]).min(b[3] - b[1]) < 2.5 * biggest;
        }
    }
    let mut gone = s.gone.into_iter();
    o.retain(|_| !gone.next().unwrap_or(false));
    all
}
/// A box as a line sees it.
fn seen(b: Area, t: (f32, f32)) -> Area {
    let p = [(b[0], b[1]), (b[2], b[1]), (b[0], b[3]), (b[2], b[3])].map(|p| turned(p.0, p.1, t));
    p.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)])
}
/// The box of a drawing as a line sees it: before it was cut, but at an angle that box is of
/// another shape, and its own points are looked at.
pub(super) fn extent(c: &Command, whole: Option<&Area>, rotation: f32, t: (f32, f32)) -> Area {
    if rotation % 90. == 0. {
        return seen(whole.copied().unwrap_or_default(), t);
    }
    let around = |p: &mut dyn Iterator<Item = (f32, f32)>| p.map(|p| turned(p.0, p.1, t)).fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
    match c {
        Command::Line { x0, y0, x1, y1, .. } => around(&mut [(*x0, *y0), (*x1, *y1)].into_iter()),
        Command::Polygon { points, .. } => around(&mut points.iter().copied()),
        Command::Figure(g) => around(&mut g.contours.iter().flat_map(|c| c.0.iter().copied())),
        _ => seen(whole.copied().unwrap_or_default(), t),
    }
}
struct Settling<'a> {
    gone: Vec<bool>,
    /// What is with a line already is not of the next one.
    done: Vec<bool>,
    linked: Vec<bool>,
    images: Near,
    links: Near,
    whole: &'a [Area],
    /// How much can still be looked at (`MAX_LOOKED`).
    left: Option<usize>,
}
impl Settling<'_> {
    fn one(&mut self, l: &Line, o: &mut [Command], links: &mut [PageLink], areas: &[Area], drawn: &Near) {
        let t = turn(l.rotation);
        let rtl = l.texts.iter().filter(|i| matches!(&o[**i], Command::Text { shape, .. } if shape.rtl)).count() * 2 > l.texts.len();
        // A line that is read from the right is laid out from there.
        let way = if rtl { -1. } else { 1. };
        let span = |a: f32, b: f32| ((a * way).min(b * way), (a * way).max(b * way));
        let mut v: Vec<Item> = vec![];
        for &i in &l.texts {
            let Command::Text { x, y, size, shape, .. } = &o[i] else { continue };
            self.done[i] = true;
            // Spaces alone are only seen by their place.
            let Some((s, was, now, letters)) = natural(shape, *size) else {
                self.gone[i] = true;
                continue;
            };
            let u = turned(*x, *y, t).0;
            let space = s.glyphs.first().and_then(|g| s.faces.get(g.face as usize)).map_or(0.25, |f| Widths::new(f).space()) * size;
            v.push(Item { at: i, was: span(u + was.0 * size, u + was.1 * size), goes: (0., 0.), size: *size, space, lead: now.0 * size, shape: Some(Arc::new(s)), wide: (now.1 - now.0) * size, letters, old: Some((u, shape.clone())), joined: false, after: false, zone: None });
        }
        if v.is_empty() {
            return;
        }
        let near: Vec<&Area> = areas.iter().filter(|a| letters::on_line(**a, back(0., l.height, t), l.size, l.rotation)).collect();
        let hidden = Hidden::new(near.iter().map(|a| {
            // From the start of the line, that is, from the corner of the page.
            let b = Place::seen_from(**a, back(0., l.height, t), l.rotation);
            span(b[0], b[2])
        }).collect());
        if l.rotation == 0. {
            let (first, last) = v.iter().fold((f32::MAX, f32::MIN), |r, i| (r.0.min(i.was.0), r.1.max(i.was.1)));
            let space = v[0].space;
            for i in self.images.of(l, &mut self.left) {
                let Command::Image { x, y, w, h, .. } = &o[i] else { continue };
                let was = span(*x, x + w);
                let on = (y + h - l.height).abs() < 0.35 * l.size && was.1 > first - l.size && was.0 < last + l.size;
                // One that is partly covered was painted black where it is.
                if on && !self.done[i] && !areas.iter().any(|a| super::meets([*x, *y, x + w, y + h], *a)) {
                    self.done[i] = true;
                    v.push(Item { at: i, was, goes: (0., 0.), size: l.size, space, lead: 0., shape: None, wide: *w, letters: (0, 0), old: None, joined: false, after: false, zone: None });
                }
            }
        }
        v.light_sort_by(|a, b| a.was.0.total_cmp(&b.was.0).then(a.at.cmp(&b.at)));
        for i in &mut v {
            // By its own height: one that is higher or smaller than the rest may be out of its way.
            let own = |x: &f32, y: &f32| near.iter().any(|a| letters::on_line(**a, (*x, *y), i.size, l.rotation));
            i.zone = hidden.zone(i.was.0, i.was.1).filter(|_| !matches!(&o[i.at], Command::Text { x, y, .. } if !own(x, y)));
        }
        place(&mut v, &hidden);
        // How high things are depends on where they are along a line at an angle, by a hair: from the
        // first one, in steps.
        let base = match &o[v[0].at] {
            Command::Text { x, y, .. } => (turned(*x, *y, t).1 * 10.).round() / 10.,
            _ => l.height,
        };
        let level = |h: f32| if l.rotation % 90. == 0. { h } else { base + ((h - base) * 10.).round() / 10. };

        for i in &v {
            let from = i.from(rtl);
            match (&mut o[i.at], &i.shape) {
                (Command::Text { x, y, shape, .. }, Some(s)) => {
                    let h = level(turned(*x, *y, t).1);
                    (*x, *y) = back(from, h, t);
                    *shape = s.clone();
                }
                (Command::Image { x, .. }, None) => *x = from,
                _ => {}
            }
        }

        // What goes with the words: underlines, what is behind them, links.
        let near = |h: f32, up: f32, down: f32| h > l.height - up * l.size && h < l.height + down * l.size;
        let with = With { v: &v, hidden: &hidden, rtl, way };
        let mut waves: HashSet<(usize, u32)> = HashSet::new();
        for i in drawn.of(l, &mut self.left) {
            if self.done[i] {
                continue;
            }
            let b = extent(&o[i], self.whole.get(i), l.rotation, t);
            let under = near(b[1], 1.05, 0.45) && near(b[3], 1.05, 0.5) && b[3] - b[1] < 0.35 * l.size;
            let behind = near(b[1], 1.8, 0.5) && near(b[3], 1.8, 1.);
            if !under && !behind {
                continue;
            }
            match &mut o[i] {
                Command::Line { x0, y0, x1, y1, color, .. } => {
                    let (a, b) = (turned(*x0, *y0, t), turned(*x1, *y1, t));
                    if !under {
                        continue;
                    }
                    let (a, b) = if (a.1 - b.1).abs() < 0.02 {
                        let Some(m) = with.both(a.0, b.0) else { continue };
                        ((m.0, a.1), (m.1, b.1))
                    } else if (a.0 - b.0).abs() < l.size {
                        // A wave has its bends at fixed places of the page: a straight line for each word.
                        let m = middle(&span(a.0, b.0));
                        let k = v.partition_point(|i| i.was.0 <= m);
                        let Some(k) = k.checked_sub(1).filter(|k| m <= v[*k].was.1 && waves.insert((*k, *color))) else {
                            self.gone[i] = true;
                            continue;
                        };
                        let h = l.height + 0.15 * l.size;
                        ((v[k].goes.0 * way, h), (v[k].goes.1 * way, h))
                    } else {
                        continue;
                    };
                    self.done[i] = true;
                    self.gone[i] |= (a.0 - b.0).abs() < 0.01;
                    (*x0, *y0) = back(a.0, level(a.1), t);
                    (*x1, *y1) = back(b.0, level(b.1), t);
                }
                Command::Rect { x, y, w, h, .. } | Command::Overlay { x, y, w, h, .. } if l.rotation % 90. == 0. => {
                    let b = seen([*x, *y, *x + *w, *y + *h], t);
                    let Some(m) = with.both(b[0], b[2]) else { continue };
                    self.done[i] = true;
                    self.gone[i] |= (m.0 - m.1).abs() < 0.01;
                    let (p, q) = (back(m.0, b[1], t), back(m.1, b[3], t));
                    if l.rotation == 0. || l.rotation.abs() == 180. {
                        (*x, *w) = (p.0.min(q.0), (p.0 - q.0).abs());
                    } else {
                        (*y, *h) = (p.1.min(q.1), (p.1 - q.1).abs());
                    }
                }
                Command::Polygon { points, .. } => {
                    self.left = self.left.and_then(|n| n.checked_sub(points.len()));
                    self.done[i] |= self.left.is_some() && with.outline(points, t, level);
                }
                Command::Figure(g) => {
                    self.left = self.left.and_then(|n| n.checked_sub(g.contours.iter().map(|c| c.0.len() + 1).sum()));
                    if self.left.is_none() {
                        break;
                    }
                    for c in &mut g.contours {
                        self.done[i] |= with.outline(&mut c.0, t, level);
                    }
                    g.contours.retain(|c| !c.0.is_empty());
                    self.gone[i] |= g.contours.is_empty();
                }
                _ => {}
            }
        }
        if l.rotation == 0. {
            for i in self.links.of(l, &mut self.left) {
                let [x, y, w, h] = links[i].bbox;
                if self.linked[i] || !near(y, 1.8, 0.5) || !near(y + h, 1.8, 1.) {
                    continue;
                }
                if let Some((a, b)) = with.both(x, x + w) {
                    self.linked[i] = true;
                    (links[i].bbox[0], links[i].bbox[2]) = (a.min(b), (b - a).abs());
                }
            }
        }
    }
}
impl Item {
    /// Where its text is drawn from.
    fn from(&self, rtl: bool) -> f32 {
        if rtl { -self.goes.1 - self.lead } else { self.goes.0 - self.lead }
    }
}

/// A line that is laid out, for what goes with it.
struct With<'a> {
    v: &'a [Item],
    hidden: &'a Hidden,
    rtl: bool,
    way: f32,
}
impl With<'_> {
    /// The things that a place may be of: the last ones that begin before it.
    fn around(&self, u: f32) -> &[Item] {
        let k = self.v.partition_point(|i| i.was.0 <= u + self.near());
        &self.v[k.saturating_sub(SAME)..k]
    }
    fn near(&self) -> f32 {
        (0.025 * self.v[0].size).max(NEAR)
    }
    /// Where what was cut at an area ends: at the word next to it, as how far that was does not show.
    fn edge(&self, u: f32) -> Option<f32> {
        let h = self.hidden.at(u)?;
        let k = self.v.partition_point(|i| i.was.0 < middle(&h));
        let far = 3. * self.v[0].size;
        Some(if u < middle(&h) {
            k.checked_sub(1).map(|k| self.v[k].goes.1).filter(|e| *e <= h.0 && h.0 - e < far).unwrap_or(h.0 - STEP)
        } else {
            self.v.get(k).map(|i| i.goes.0).filter(|e| *e >= h.1 && e - h.1 < far).unwrap_or(h.1 + STEP)
        })
    }
    /// Both ends of something: if it begins with a word, it ends with one, or with the space after
    /// it. Nothing if it goes with no word, such as the border of a table.
    fn both(&self, a: f32, b: f32) -> Option<(f32, f32)> {
        let (v, near) = (self.v, self.near());
        let r = ((a * self.way).min(b * self.way), (a * self.way).max(b * self.way));
        let (start, end) = (v[0].was.0 - near, v[v.len() - 1].was.1 + near);
        if r.0 < start && r.1 > end {
            return None;
        }
        // What is left of something under a word that is gone, at the end of the line.
        if r.0 > end {
            let left = self.edge(r.0).is_some() && r.1 - r.0 < 3. * v[0].size;
            return left.then(|| {
                let m = |u: f32| self.edge(u * self.way).unwrap_or((u * self.way).round()) * self.way;
                (m(a), m(b))
            });
        }
        let touches = |u: f32| self.around(u).iter().any(|i| u > i.was.0 - near && u < i.was.1 + near);
        if !touches(r.0) && !touches(r.1) {
            return None;
        }
        let after = v[v.len() - 1].goes.1 + v[v.len() - 1].space;
        let m = |u: f32| self.edge(u * self.way).unwrap_or_else(|| if u * self.way > end { after } else { self.map(u * self.way) }) * self.way;
        Some((m(a), m(b)))
    }
    /// An outline whose ends go with some words, and what there is between them.
    fn outline(&self, p: &mut Vec<(f32, f32)>, t: (f32, f32), level: impl Fn(f32) -> f32) -> bool {
        let at: Vec<(f32, f32)> = p.iter().map(|p| turned(p.0, p.1, t)).collect();
        let r = at.iter().fold((f32::MAX, f32::MIN), |r, p| (r.0.min(p.0), r.1.max(p.0)));
        let Some(m) = self.both(r.0, r.1) else { return false };
        if (m.0 - m.1).abs() < 0.01 {
            p.clear();
            return true;
        }
        for (p, q) in p.iter_mut().zip(at) {
            let u = if q.0 - r.0 < NEAR { m.0 } else if r.1 - q.0 < NEAR { m.1 } else { self.map(q.0 * self.way) * self.way };
            *p = back(u, level(q.1), t);
        }
        true
    }
    /// Where a place of the line goes.
    fn map(&self, u: f32) -> f32 {
        let near = self.near();
        for i in self.around(u) {
            if (u - i.was.0).abs() < near {
                return i.goes.0;
            }
            if (u - i.was.1).abs() < near {
                return i.goes.1;
            }
        }
        let round = |d: f32| (d / STEP).round() * STEP;
        let Some(k) = self.v.partition_point(|i| i.was.0 < u).checked_sub(1) else { return u };
        let i = &self.v[k];
        if u < i.was.1 {
            // Between two letters: the nearest place.
            if let (Some((from, old)), Some(new)) = (&i.old, &i.shape) {
                let x = (u * self.way - from) / i.size;
                let n = old.glyphs.partition_point(|g| g.x < x);
                let n = (n.saturating_sub(1)..=n).filter(|n| *n < old.glyphs.len()).min_by(|a, b| (old.glyphs[*a].x - x).abs().total_cmp(&(old.glyphs[*b].x - x).abs()));
                if let Some(g) = n.and_then(|n| new.glyphs.get(n)) {
                    return ((i.from(self.rtl) + g.x * i.size) * self.way).clamp(i.goes.0, i.goes.1.max(i.goes.0));
                }
            }
            return i.goes.0 + round((u - i.was.0) * (i.goes.1 - i.goes.0) / (i.was.1 - i.was.0).max(0.01));
        }
        if let Some(u) = self.edge(u) {
            return u;
        }
        match self.v.get(k + 1) {
            Some(n) if n.joined => (i.goes.1 + round(u - i.was.1)).min(n.goes.0),
            // Between a word and an area, the space that follows it; from the area to the next one, that one.
            Some(n) if n.after && self.hidden.last(|h| h.1 < u).is_some_and(|h| h.0 > i.was.0) => n.goes.0,
            Some(n) if n.after => i.goes.1 + i.space,
            None if u - i.was.1 < 3. * i.size => i.goes.1 + i.space,
            _ => u,
        }
    }
}

/// Where each thing goes: whole points where a stretch starts, and from there its own widths.
fn place(v: &mut [Item], hidden: &Hidden) {
    let mut gaps: Vec<f32> = v.windows(2).map(|w| w[1].was.0 - w[0].was.1).collect();
    gaps.sort_unstable_by(f32::total_cmp);
    // A justified line of few words has wide spaces, but all the same; those of a table are not.
    let same = |gap: f32| gaps.partition_point(|g| *g < gap + NEAR) - gaps.partition_point(|g| *g <= gap - NEAR);
    let wide = |gap: f32, i: &Item| gap > (4. * i.space).max(1.2 * i.size) && (gap > 3. * i.size || same(gap) < 2);
    let mut from = 0;
    while from < v.len() {
        // The start of a stretch.
        let was = v[from].was.0;
        let mut at = was.round();
        let zone = v[from].zone;
        // What was out of the areas stays out of them, whole.
        if let Some(h) = hidden.last(|h| h.0 <= was).filter(|h| zone.is_none() && at < h.1) {
            at = h.1.ceil();
        }
        // One that was drawn over the one before it is not after it.
        let before = match from.checked_sub(1).map(|k| &v[k]) {
            Some(p) if was - p.was.1 > -0.3 * v[from].size => p.goes.1,
            _ => f32::MIN,
        };
        at = at.max(before);
        let mut n = from + 1;
        while n < v.len() {
            let gap = v[n].was.0 - v[n - 1].was.1;
            v[n].after = v[n].zone != zone || hidden.between(v[n - 1].was, v[n].was);
            if v[n].after || wide(gap, &v[n]) {
                break;
            }
            v[n].joined = true;
            n += 1;
        }
        // It does not reach what comes next.
        let end = v[n - 1].was;
        let next = v.get(n).map_or(f32::MAX, |i| i.was.0.round());
        let area = match zone {
            Some(k) => hidden.0.get(k + 1).copied(),
            None => hidden.first(|h| middle(h) > middle(&end)),
        };
        let limit = area.map_or(next, |h| h.0.min(next));
        let c = &mut v[from..n];
        // Not in many steps, for letters as big as a wall.
        let step = STEP * (c.iter().fold(0f32, |m, i| m.max(i.space)) / 50. / STEP).ceil().max(1.);
        let mut less = 0.;
        while !lay(c, at, less, 0.) && reach(c) > limit {
            less += step;
        }
        // Not even with narrow spaces: its letters, a little closer. It depends only on what is seen.
        let over = reach(c) - limit;
        let letters: usize = c.iter().map(|i| i.letters.0).sum();
        if over > 0. && letters > 0 {
            let closer = (over / letters as f32 * 1.01).min(0.1 * c.iter().fold(f32::MAX, |m, i| m.min(i.size)));
            lay(c, at, less, closer);
            for i in c.iter_mut() {
                i.lead -= closer * i.letters.1 as f32;
                i.shape = i.shape.as_ref().map(|s| layout::letter_space(s, -closer / i.size));
            }
        }
        // A letter alone, or one too long: a little before, if there is room.
        let over = area.map_or(0., |h| (reach(c) - h.0).min(at - before));
        if over > 0. && over < c[0].size {
            for i in c.iter_mut() {
                i.goes = (i.goes.0 - over, i.goes.1 - over);
            }
        }
        from = n;
    }
}
/// Where a stretch ends: a text drawn over another may begin after it and end before.
fn reach(v: &[Item]) -> f32 {
    v.iter().fold(f32::MIN, |m, i| m.max(i.goes.1))
}
/// One after another, with their spaces less wide by `less` and their letters closer; whether the
/// spaces cannot be narrower.
fn lay(v: &mut [Item], at: f32, less: f32, closer: f32) -> bool {
    let mut tight = true;
    for k in 0..v.len() {
        let start = if k == 0 {
            at
        } else {
            let (p, i) = (&v[k - 1], &v[k]);
            let gap = i.was.0 - p.was.1;
            if gap > 0.1 * i.size {
                let least = 0.1 * i.size;
                tight &= i.space - less <= least;
                p.goes.1 + (i.space - less).max(least)
            } else if gap > -0.3 * i.size {
                p.goes.1 + (gap / STEP).round() * STEP
            } else {
                // Over the one before it, like letters painted twice.
                p.goes.0 + ((i.was.0 - p.was.0) / STEP).round() * STEP
            }
        };
        v[k].goes = (start, start + v[k].wide - closer * v[k].letters.0 as f32);
    }
    tight
}
