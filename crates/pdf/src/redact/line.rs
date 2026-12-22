//! The lines of text that go by an area, laid out again. The spaces of a justified line, and its
//! letters set apart or closer, add up to its width: with them anybody could work out how wide
//! what was covered is. So every stretch of what is left starts at a whole point, and goes on with
//! the spaces and the letters as the font has them.
use super::letters::Place;
use super::{letters, Area};
use layout::PageLink;
use render::fonts::Glyph;
use render::{Command, Face, Shape};
use std::sync::Arc;

/// Letters set apart on purpose stay so, in steps of this many points.
const STEP: f32 = 0.5;
/// Two places are the same one.
const NEAR: f32 = 0.06;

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
    /// Goes on from the one before it.
    joined: bool,
    /// An area comes before it.
    after: bool,
}

/// The letters with the widths of their font, and where the first one starts and the last one ends,
/// before and now.
fn natural(s: &Shape, size: f32) -> Option<(Shape, (f32, f32), (f32, f32))> {
    let widths: Vec<Widths> = s.faces.iter().map(|f| Widths::new(f)).collect();
    let own: Vec<f32> = s.glyphs.iter().map(|g| widths.get(g.face as usize).map_or(g.advance, |w| w.of(g.id))).collect();
    // What every letter has besides its width; the last one may have been closer to one that is gone.
    let whole = |i: usize| ((s.glyphs[i].advance - own[i]) * 10_000.).round() as i32;
    let n = s.glyphs.len();
    let mut more: Vec<i32> = (0..if n > 1 { n - 1 } else { n }).map(whole).collect();
    more.sort_unstable();
    let set = more.chunk_by(|a, b| a == b).max_by_key(|c| (c.len(), -c[0].abs())).map_or(0, |c| c[0]) as f32 / 10_000.;
    let apart = (set * size / STEP).round() * STEP / size;
    let (mut was, mut now) = (0f32, 0f32);
    let (mut a, mut b): (Option<(f32, f32)>, (f32, f32)) = (None, (0., 0.));
    let mut glyphs = Vec::with_capacity(n);
    for (i, g) in s.glyphs.iter().enumerate() {
        // Kerning, in units of the font.
        let kern = g.advance - own[i] - set;
        let em = widths.get(g.face as usize).map_or(1000., |w| w.em);
        let kern = if i + 1 == n || kern.abs() < 2e-4 { 0. } else { (kern * em).round() / em };
        let advance = own[i] + kern + apart;
        if !s.text.get(g.byte as usize..).and_then(|t| t.chars().next()).is_none_or(char::is_whitespace) {
            a.get_or_insert((was, now));
            b = (was + g.advance, now + own[i] + kern);
        }
        glyphs.push(Glyph { x: now + ((g.x - was) * em).round() / em, advance, ..*g });
        was += g.advance;
        now += advance;
    }
    let a = a?;
    Some((Shape { text: s.text.clone(), faces: s.faces.clone(), glyphs, width: now, rtl: s.rtl }, (a.0, b.0), (a.1, b.1)))
}

/// Along the line and down the page, of a point, and back.
fn turned(x: f32, y: f32, (sin, cos): (f32, f32)) -> (f32, f32) {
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
fn lines(o: &[Command], areas: &[Area]) -> Vec<Line> {
    let mut v: Vec<(f32, f32, f32, usize)> = vec![];
    for (i, c) in o.iter().enumerate() {
        if let Command::Text { x, y, size, rotation, .. } = c {
            if *size > 0. && areas.iter().any(|a| letters::on_line(*a, (*x, *y), *size, *rotation)) {
                let t = rotation.to_radians().sin_cos();
                v.push((*rotation, turned(*x, *y, t).1, *size, i));
            }
        }
    }
    v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.3.cmp(&b.3)));
    let mut o: Vec<Line> = vec![];
    for (rotation, height, size, i) in v {
        match o.last_mut() {
            // Also what is raised or lowered on it.
            Some(l) if l.rotation == rotation && height - l.height < 0.5 * size.max(l.size) => {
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

/// Lays out again the lines that go by an area, with what underlines them, the pictures between
/// their words and their links.
pub(super) fn settle(o: &mut Vec<Command>, links: &mut [PageLink], areas: &[Area]) {
    let lines = lines(o, areas);
    if lines.is_empty() {
        return;
    }
    let mut gone = vec![false; o.len()];
    // What is with a line already is not of the next one.
    let mut done = vec![false; o.len()];
    let mut linked = vec![false; links.len()];
    for l in lines {
        one(&l, o, links, areas, &mut gone, &mut done, &mut linked);
    }
    let mut gone = gone.into_iter();
    o.retain(|_| !gone.next().unwrap_or(false));
}
fn one(l: &Line, o: &mut [Command], links: &mut [PageLink], areas: &[Area], gone: &mut [bool], done: &mut [bool], linked: &mut [bool]) {
    let t = if l.rotation == 0. { (0., 1.) } else { l.rotation.to_radians().sin_cos() };
    let rtl = l.texts.iter().filter(|i| matches!(&o[**i], Command::Text { shape, .. } if shape.rtl)).count() * 2 > l.texts.len();
    // A line that is read from the right is laid out from there.
    let way = if rtl { -1. } else { 1. };
    let span = |a: f32, b: f32| (a * way).min(b * way)..(a * way).max(b * way);
    let mut v: Vec<Item> = vec![];
    for &i in &l.texts {
        let Command::Text { x, y, size, shape, .. } = &o[i] else { continue };
        done[i] = true;
        // Spaces alone are only seen by their place.
        let Some((s, was, now)) = natural(shape, *size) else {
            gone[i] = true;
            continue;
        };
        let u = turned(*x, *y, t).0;
        let was = span(u + was.0 * size, u + was.1 * size);
        let space = s.glyphs.first().and_then(|g| s.faces.get(g.face as usize)).map_or(0.25, |f| Widths::new(f).space()) * size;
        v.push(Item { at: i, was: (was.start, was.end), goes: (0., (now.1 - now.0) * size), size: *size, space, lead: now.0 * size, shape: Some(Arc::new(s)), joined: false, after: false });
    }
    if v.is_empty() {
        return;
    }
    let hidden: Vec<(f32, f32)> = areas
        .iter()
        .filter(|a| letters::on_line(**a, back(0., l.height, t), l.size, l.rotation))
        .map(|a| {
            let b = Place::seen_from(*a, back(0., l.height, t), l.rotation);
            // From the start of the line, that is, from the corner of the page.
            let r = span(b[0], b[2]);
            (r.start, r.end)
        })
        .collect();
    if l.rotation == 0. {
        let (first, last) = v.iter().fold((f32::MAX, f32::MIN), |r, i| (r.0.min(i.was.0), r.1.max(i.was.1)));
        let space = v[0].space;
        for (i, c) in o.iter().enumerate() {
            let Command::Image { x, y, w, h, .. } = c else { continue };
            let was = span(*x, x + w);
            let on = (y + h - l.height).abs() < 0.35 * l.size && was.end > first - l.size && was.start < last + l.size;
            // One that is partly covered was painted black where it is.
            if on && !done[i] && !areas.iter().any(|a| super::meets([*x, *y, x + w, y + h], *a)) {
                done[i] = true;
                v.push(Item { at: i, was: (was.start, was.end), goes: (0., *w), size: l.size, space, lead: 0., shape: None, joined: false, after: false });
            }
        }
    }
    v.sort_by(|a, b| a.was.0.total_cmp(&b.was.0).then(a.at.cmp(&b.at)));
    place(&mut v, &hidden);

    for i in &v {
        let from = if rtl { -i.goes.1 } else { i.goes.0 } - i.lead;
        match (&mut o[i.at], &i.shape) {
            (Command::Text { x, y, shape, .. }, Some(s)) => {
                let h = turned(*x, *y, t).1;
                (*x, *y) = back(from, h, t);
                *shape = s.clone();
            }
            (Command::Image { x, .. }, None) => *x = from,
            _ => {}
        }
    }

    // What goes with the words: underlines, what is behind them, links.
    let near = |h: f32, up: f32, down: f32| h > l.height - up * l.size && h < l.height + down * l.size;
    let moved = |u: f32| map(&v, &hidden, u * way) * way;
    // Both ends of something: if it begins with a word, it ends with one, or with the space after it.
    let (start, end) = (v[0].was.0 - NEAR, v[v.len() - 1].was.1 + NEAR);
    let after = v[v.len() - 1].goes.1 + v[v.len() - 1].space;
    let both = |a: f32, b: f32| {
        let r = span(a, b);
        if r.start < start && r.end > end || r.start > end {
            return (a, b);
        }
        if hidden.iter().any(|h| r.end > h.0 - STEP && r.end < h.1 + STEP) {
            return (moved(a), moved(b));
        }
        let m = |u: f32| if u * way > end { after * way } else { moved(u) };
        (m(a), m(b))
    };
    let mut waves: Vec<(usize, u32)> = vec![];
    for (i, c) in o.iter_mut().enumerate() {
        if done[i] {
            continue;
        }
        match c {
            Command::Line { x0, y0, x1, y1, color, .. } => {
                let (a, b) = (turned(*x0, *y0, t), turned(*x1, *y1, t));
                if !near(a.1, 1.1, 0.45) || !near(b.1, 1.1, 0.45) {
                    continue;
                }
                done[i] = true;
                let (a, b) = if (a.1 - b.1).abs() < 0.02 {
                    let m = both(a.0, b.0);
                    ((m.0, a.1), (m.1, b.1))
                } else if (a.0 - b.0).abs() < l.size {
                    // A wave has its bends at fixed places of the page: a straight line for each word.
                    let r = span(a.0, b.0);
                    let m = (r.start + r.end) / 2.;
                    let Some(k) = v.iter().position(|i| m >= i.was.0 && m <= i.was.1).filter(|k| !waves.contains(&(*k, *color))) else {
                        gone[i] = true;
                        continue;
                    };
                    waves.push((k, *color));
                    let h = l.height + 0.15 * l.size;
                    ((v[k].goes.0 * way, h), (v[k].goes.1 * way, h))
                } else {
                    continue;
                };
                (*x0, *y0) = back(a.0, a.1, t);
                (*x1, *y1) = back(b.0, b.1, t);
            }
            Command::Rect { x, y, w, h, .. } | Command::Overlay { x, y, w, h, .. } if l.rotation == 0. => {
                if near(*y, 1.8, 0.5) && near(*y + *h, 1.8, 1.) {
                    done[i] = true;
                    let (a, b) = both(*x, *x + *w);
                    (*x, *w) = (a.min(b), (b - a).abs());
                }
            }
            Command::Polygon { points, .. } if l.rotation == 0. => {
                if thin(points.iter().copied(), l.size) && points.iter().all(|p| near(p.1, 1.1, 0.45)) {
                    done[i] = true;
                    points.iter_mut().for_each(|p| p.0 = moved(p.0));
                }
            }
            Command::Figure(g) if l.rotation == 0. => {
                let all = || g.contours.iter().flat_map(|c| c.0.iter().copied());
                if thin(all(), l.size) && all().all(|p| near(p.1, 1.1, 0.45)) {
                    done[i] = true;
                    g.contours.iter_mut().flat_map(|c| &mut c.0).for_each(|p| p.0 = moved(p.0));
                }
            }
            _ => {}
        }
    }
    if l.rotation == 0. {
        for (k, e) in links.iter_mut().zip(linked) {
            let [x, y, w, h] = k.bbox;
            if !*e && near(y, 1.8, 0.5) && near(y + h, 1.8, 1.) {
                *e = true;
                let (a, b) = both(x, x + w);
                (k.bbox[0], k.bbox[2]) = (a.min(b), (b - a).abs());
            }
        }
    }
}
/// Whether it is the line under some words.
fn thin(p: impl Iterator<Item = (f32, f32)>, size: f32) -> bool {
    let b = p.fold((f32::MAX, f32::MIN), |b, p| (b.0.min(p.1), b.1.max(p.1)));
    b.1 - b.0 < 0.3 * size
}

/// Where each thing goes: whole points where a stretch starts, and from there its own widths.
fn place(v: &mut [Item], hidden: &[(f32, f32)]) {
    let gaps: Vec<f32> = v.windows(2).map(|w| w[1].was.0 - w[0].was.1).collect();
    // A justified line of few words has wide spaces, but all the same; those of a table are not.
    let wide = |gap: f32, i: &Item| gap > (4. * i.space).max(1.2 * i.size) && (gap > 3. * i.size || gaps.iter().filter(|g| (**g - gap).abs() < NEAR).count() < 2);
    let mut from = 0;
    while from < v.len() {
        // The start of a stretch.
        let was = v[from].was.0;
        let mut at = was.round();
        for h in hidden {
            if at < h.1 && was >= h.1 - STEP {
                at = h.1.ceil();
            }
        }
        if from > 0 {
            at = at.max(v[from - 1].goes.1);
        }
        let mut n = from + 1;
        while n < v.len() {
            let gap = v[n].was.0 - v[n - 1].was.1;
            v[n].after = hidden.iter().any(|h| h.1 > v[n - 1].was.1 - NEAR && h.0 < v[n].was.0 + NEAR && (h.0 + h.1) / 2. > v[n - 1].was.0 && (h.0 + h.1) / 2. < v[n].was.1);
            if v[n].after || wide(gap, &v[n]) {
                break;
            }
            v[n].joined = true;
            n += 1;
        }
        // It does not reach what comes next.
        let end = v[n - 1].was;
        let limit = hidden.iter().filter(|h| (h.0 + h.1) / 2. > end.0).map(|h| h.0).chain(v.get(n).map(|i| i.was.0.round())).fold(f32::MAX, f32::min);
        let mut less = 0.;
        loop {
            let mut tight = true;
            for k in from..n {
                let wide = v[k].goes.1 - v[k].goes.0;
                let start = if k == from {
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
                v[k].goes = (start, start + wide);
            }
            if tight || v[n - 1].goes.1 <= limit {
                break;
            }
            less += STEP;
        }
        from = n;
    }
}
/// Where a place of the line goes.
fn map(v: &[Item], hidden: &[(f32, f32)], u: f32) -> f32 {
    for i in v {
        if (u - i.was.0).abs() < NEAR {
            return i.goes.0;
        }
        if (u - i.was.1).abs() < NEAR {
            return i.goes.1;
        }
    }
    let round = |d: f32| (d / STEP).round() * STEP;
    let Some(k) = v.iter().rposition(|i| i.was.0 < u) else { return u };
    let i = &v[k];
    if u < i.was.1 {
        return i.goes.0 + round((u - i.was.0) * (i.goes.1 - i.goes.0) / (i.was.1 - i.was.0).max(0.01));
    }
    if hidden.iter().any(|h| u > h.0 - STEP && u < h.1 + STEP) {
        return u;
    }
    match v.get(k + 1) {
        Some(n) if n.joined => (i.goes.1 + round(u - i.was.1)).min(n.goes.0),
        // Between a word and an area, the space that follows it; from the area to the next one, that one.
        Some(n) if n.after && hidden.iter().any(|h| u > h.1 && h.0 > i.was.0) => n.goes.0,
        Some(n) if n.after => i.goes.1 + i.space,
        None if u - i.was.1 < 3. * i.size => i.goes.1 + i.space,
        _ => u,
    }
}
