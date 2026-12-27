//! The object of a photo told apart from what is behind it.
//!
//! On a small copy: first a guess of what stands out, by how much each patch of colour goes along the
//! edges of the picture (Zhu and others, «Saliency optimization from robust background detection»,
//! 2014); then the mixtures of colours of both sides and the cheapest cut between them (Rother and
//! others, «GrabCut», 2004), which what is marked by hand corrects. Then, on the picture at any size,
//! how much of each side there is in the pixels of the edge.
mod colors;
mod edge;
mod flow;
mod guess;
#[cfg(test)]
mod tests;

use colors::{Lab, Mixture, ToLab};
use image::RgbaImage;
use std::sync::atomic::{AtomicBool, Ordering};

/// Pixels of the longest side of the copy that is cut.
const SIDE: u32 = 440;
/// How much two neighbours of the same colour hold together.
const TOGETHER: f32 = 50.;
/// The most that a pixel says about itself: more is noise.
const SURE: f32 = 12.;
/// What the guess and the marks weigh against the colours.
const GUESS: f32 = 2.5;
const NEAR_MARK: f32 = 16.;
/// And what was well before a mark.
const STAYS: f32 = 5.;
/// How far, in colour, a mark reaches.
const REACH: f32 = 14.;
/// Steps that can be undone.
const STEPS: usize = 40;

const NONE: u8 = 0;
const KEEP: u8 = 1;
const REMOVE: u8 = 2;
/// With one of those: the middle of a line, whose colours are looked for around.
const CORE: u8 = 4;

#[derive(Clone)]
struct Step {
    kept: Vec<bool>,
    marks: Vec<u8>,
}
/// A photo and what is kept of it.
pub struct CutOut {
    w: usize,
    h: usize,
    /// The small copy.
    px: Vec<[u8; 4]>,
    colors: Vec<Lab>,
    /// How much each pixel holds to the next one, the three below it and to the right.
    links: Vec<[f32; 4]>,
    /// How different two neighbours use to be.
    noise: f32,
    /// What stood out at first, from -1 to 1.
    guess: Vec<f32>,
    now: Step,
    before: Vec<Step>,
}

/// How much a place, from 0 to 1 across and down, is where photos have what they are of.
fn middle([x, y]: [f32; 2]) -> f32 {
    (-((x - 0.5).powi(2) + (y - 0.52).powi(2) * 0.7) / (2. * 0.27 * 0.27)).exp()
}
/// The size of a picture within `side`.
fn within(w: u32, h: u32, side: u32) -> (u32, u32) {
    let k = (side as f32 / w.max(h).max(1) as f32).min(1.);
    (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1))
}

impl CutOut {
    /// The first proposal. `None` if it is told to stop.
    pub fn new(im: &RgbaImage, stop: &AtomicBool) -> Option<CutOut> {
        let (w, h) = within(im.width(), im.height(), SIDE);
        let small = if (w, h) == im.dimensions() { im.clone() } else { crate::resized_rgba(im, w, h) };
        let mut c = CutOut::blank(small);
        // The guess and the first rounds, on a quarter of the pixels.
        let half = crate::resized_rgba(&RgbaImage::from_raw(w, h, c.px.as_flattened().to_vec())?, w.div_ceil(2), h.div_ceil(2));
        let mut half = CutOut::blank(half);
        half.guess = guess::guess(&half.colors, half.w, half.h);
        let whole = half.rounds(stop)?;
        if whole < 0.6 {
            // Pieces here and there: too much stands out. What is in the middle, then.
            let first = (half.now.kept.clone(), half.guess.clone());
            half.guess = (0..half.px.len()).map(|i| (middle([(i % half.w) as f32 / half.w as f32, (i / half.w) as f32 / half.h as f32]) * 2.5 - 1.).clamp(-1., 1.)).collect();
            if half.rounds(stop)? < whole {
                (half.now.kept, half.guess) = first;
            }
        }
        // And then the edge, with all of them.
        let far = edge::distance(&half.now.kept, half.w, half.h);
        let up = |i: usize| (i / c.w * half.h / c.h).min(half.h - 1) * half.w + (i % c.w * half.w / c.w).min(half.w - 1);
        let far: Vec<f32> = (0..c.px.len()).map(|i| far[up(i)]).collect();
        c.guess = (0..c.px.len()).map(|i| half.guess[up(i)]).collect();
        c.now.kept = far.iter().zip(&c.px).map(|(d, p)| *d > 0. && p[3] > 0).collect();
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        c.now.kept = c.cut(0.4, Some(&far));
        c.tidy();
        Some(c)
    }
    /// The cut that comes out of the guess, again and again until it does not change, without what
    /// is far from the middle. How much of it stays, from 0 to 1.
    fn rounds(&mut self, stop: &AtomicBool) -> Option<f32> {
        self.now.kept = self.guess.iter().zip(&self.px).map(|(g, p)| *g > 0. && p[3] > 0).collect();
        for round in 0..6 {
            if stop.load(Ordering::Relaxed) {
                return None;
            }
            let new = self.cut(1. - round as f32 * 0.15, None);
            let changed = new.iter().zip(&self.now.kept).filter(|(a, b)| a != b).count();
            self.now.kept = new;
            if changed < self.px.len() / 1000 {
                break;
            }
        }
        let n = |v: &[bool]| v.iter().filter(|k| **k).count() as f32;
        let all = n(&self.now.kept);
        self.only_the_main();
        Some(n(&self.now.kept) / all.max(1.))
    }
    /// Of a small copy, before anything is known.
    fn blank(small: RgbaImage) -> CutOut {
        let (w, h) = (small.width() as usize, small.height() as usize);
        let px: Vec<[u8; 4]> = small.as_raw().as_chunks::<4>().0.to_vec();
        let to = ToLab::new();
        let colors: Vec<Lab> = px.iter().map(|p| to.of(p)).collect();
        let (links, noise) = links(&colors, w, h);
        CutOut { links, noise, guess: vec![0.; w * h], now: Step { kept: vec![false; w * h], marks: vec![NONE; w * h] }, before: vec![], w, h, px, colors }
    }
    /// Whether anything is kept, and whether anything is removed.
    pub fn sides(&self) -> (bool, bool) {
        (self.now.kept.contains(&true), self.now.kept.contains(&false))
    }
    /// A line drawn over the picture, with places from 0 to 1 and a radius that is a part of its
    /// longest side: what it goes over, and what is like it around, is kept or not.
    pub fn mark(&mut self, line: &[[f32; 2]], radius: f32, keep: bool) {
        let which = if keep { KEEP } else { REMOVE };
        let was = self.now.clone();
        let r = (radius * self.w.max(self.h) as f32).max(0.8);
        let (mut under, mut core) = (vec![false; self.w * self.h], vec![false; self.w * self.h]);
        let to = |p: &[f32; 2]| (p[0].clamp(0., 1.) * self.w as f32, p[1].clamp(0., 1.) * self.h as f32);
        for (i, a) in line.iter().enumerate() {
            let (a, b) = (to(a), to(line.get(i + 1).unwrap_or(a)));
            self.dab(&mut under, a, b, r);
            self.dab(&mut core, a, b, r.min(0.8));
        }
        if !under.contains(&true) {
            return;
        }
        for i in 0..under.len() {
            if under[i] {
                self.now.marks[i] = which | if core[i] { CORE } else { 0 };
                self.now.kept[i] = keep && self.px[i][3] > 0;
            }
        }
        let mut new = self.cut(0.4, None);
        // Only what the line touches changes, through what looks like it: the rest was fine, or would
        // have been marked.
        let near = self.near(which);
        let changed: Vec<bool> = new.iter().zip(&was.kept).zip(&near).map(|((a, b), n)| *a == keep && a != b && *n > 0.1).collect();
        let reached = flood(&changed, &under, self.w, self.h);
        for i in 0..new.len() {
            new[i] = if reached[i] { keep } else { was.kept[i] };
        }
        self.now.kept = new;
        self.without_rims(&reached, !keep);
        self.tidy();
        if self.before.len() == STEPS {
            self.before.remove(0);
        }
        self.before.push(was);
    }
    /// Without the last mark. Whether there was one.
    pub fn back(&mut self) -> bool {
        let last = self.before.pop();
        last.map(|s| self.now = s).is_some()
    }
    /// How many marks can be taken back.
    pub fn marked(&self) -> usize {
        self.before.len()
    }
    /// Without any mark.
    pub fn restart(&mut self) {
        if let Some(s) = self.before.first().cloned() {
            (self.now, self.before) = (s, vec![]);
        }
    }
    /// The pixels of the picture this was made of, at any size, without what is not kept.
    pub fn apply(&self, im: &mut RgbaImage) {
        edge::apply(self, im);
    }

    /// Pixels nearer than `r` to the line from `a` to `b`.
    fn dab(&self, o: &mut [bool], a: (f32, f32), b: (f32, f32), r: f32) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let long = (dx * dx + dy * dy).max(1e-6);
        let range = |p: f32, q: f32, n: usize| ((p.min(q) - r).floor().max(0.) as usize, ((p.max(q) + r).ceil().max(0.) as usize).min(n));
        let ((x0, x1), (y0, y1)) = (range(a.0, b.0, self.w), range(a.1, b.1, self.h));
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f32 + 0.5 - a.0, y as f32 + 0.5 - a.1);
                let t = ((px * dx + py * dy) / long).clamp(0., 1.);
                if (px - t * dx).hypot(py - t * dy) <= r {
                    o[y * self.w + x] = true;
                }
            }
        }
    }
    /// The cheapest cut with the colours that both sides have now. With how far the last one was, what
    /// is away from it and looks well where it is stays.
    fn cut(&self, guess: f32, last: Option<&[f32]>) -> Vec<bool> {
        let of = |side: bool| Mixture::of(self.colors.iter().zip(&self.now.kept).zip(&self.px).filter(move |((_, k), p)| **k == side && p[3] > 0).map(|((c, _), _)| *c));
        let (mine, other) = (of(true), of(false));
        let stays = if self.now.marks.iter().any(|m| *m != NONE) { STAYS } else { 0. };
        let (keeps, removes) = (self.near(KEEP), self.near(REMOVE));
        let own: Vec<f32> = (0..self.colors.len())
            .map(|i| match self.now.marks[i] & !CORE {
                _ if self.px[i][3] == 0 => -1e4,
                KEEP => 1e4,
                REMOVE => -1e4,
                _ => {
                    let c = &self.colors[i];
                    let told = (mine.likely(c) - other.likely(c)).clamp(-SURE, SURE);
                    if last.is_some_and(|d| d[i].abs() > 4. && d[i] * told > 0.) {
                        return if told > 0. { 1e4 } else { -1e4 };
                    }
                    told + self.guess[i] * GUESS * guess + (keeps[i] - removes[i]) * NEAR_MARK + if self.now.kept[i] { stays } else { -stays }
                }
            })
            .collect();
        flow::cut(&own, &self.links, self.w, self.h)
    }
    /// How near the marks of a side are, from 0 to 1: going to each pixel through the ones that look
    /// like them.
    fn near(&self, which: u8) -> Vec<f32> {
        const FAR: f32 = 1e9;
        let mut d: Vec<f32> = self.now.marks.iter().map(|m| if *m == which | CORE { 0. } else { FAR }).collect();
        if !self.now.marks.contains(&(which | CORE)) {
            d.fill(0.);
            return d;
        }
        let (w, h) = (self.w, self.h);
        let step = |i: usize, j: usize| (colors::apart(&self.colors[i], &self.colors[j]) - self.noise).max(0.) + 0.1;
        for _ in 0..3 {
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    if x > 0 {
                        d[i] = d[i].min(d[i - 1] + step(i, i - 1));
                    }
                    if y > 0 {
                        d[i] = d[i].min(d[i - w] + step(i, i - w));
                    }
                }
            }
            for y in (0..h).rev() {
                for x in (0..w).rev() {
                    let i = y * w + x;
                    if x + 1 < w {
                        d[i] = d[i].min(d[i + 1] + step(i, i + 1));
                    }
                    if y + 1 < h {
                        d[i] = d[i].min(d[i + w] + step(i, i + w));
                    }
                }
            }
        }
        d.iter_mut().for_each(|v| *v = (-*v / REACH).exp());
        d
    }
    /// Of what was found in several places, what is small or far from the middle for how large it is goes.
    fn only_the_main(&mut self) {
        let (names, sizes) = pieces(&self.now.kept, true, self.w, self.h);
        let mut much = vec![0f32; sizes.len()];
        for (i, k) in names.iter().enumerate().filter(|x| *x.1 != usize::MAX) {
            much[*k] += middle([(i % self.w) as f32 / self.w as f32, (i / self.w) as f32 / self.h as f32]);
        }
        let most = much.iter().copied().fold(0., f32::max);
        for (i, k) in names.iter().enumerate().filter(|x| *x.1 != usize::MAX) {
            self.now.kept[i] = much[*k] > most * 0.35;
        }
    }
    /// What a line changes does not reach the pixels of its edge, which are a mixture: the thin pieces
    /// that are left there of a side go with it.
    fn without_rims(&mut self, changed: &[bool], side: bool) {
        let (w, h) = (self.w, self.h);
        let (names, sizes) = pieces(&self.now.kept, side, w, h);
        let far = edge::distance(&self.now.kept, w, h);
        let (mut deep, mut stays, mut touches) = (vec![0f32; sizes.len()], vec![false; sizes.len()], vec![false; sizes.len()]);
        for (i, k) in names.iter().enumerate().filter(|x| *x.1 != usize::MAX) {
            deep[*k] = deep[*k].max(far[i].abs());
            stays[*k] |= self.now.marks[i] & !CORE != NONE;
            beside(i, w, h, |j| touches[*k] |= changed[j]);
        }
        for (i, k) in names.iter().enumerate().filter(|x| *x.1 != usize::MAX) {
            if touches[*k] && !stays[*k] && deep[*k] < 3. && self.px[i][3] > 0 {
                self.now.kept[i] = !side;
            }
        }
    }
    /// Specks that are left and small holes change sides, if they were not marked.
    fn tidy(&mut self) {
        let (w, h) = (self.w, self.h);
        for (side, part) in [(true, 0.02), (false, 0.004)] {
            let (names, sizes) = pieces(&self.now.kept, side, w, h);
            let mut stays: Vec<bool> = {
                let most = sizes.iter().copied().max().unwrap_or(0);
                let least = if side { most as f32 * part } else { (w * h) as f32 * part * 0.25 };
                sizes.iter().map(|n| *n as f32 >= least).collect()
            };
            let mark = if side { KEEP } else { REMOVE };
            for i in 0..names.len() {
                if names[i] != usize::MAX && self.now.marks[i] & !CORE == mark {
                    stays[names[i]] = true;
                }
            }
            for i in 0..names.len() {
                if names[i] != usize::MAX && !stays[names[i]] && self.px[i][3] > 0 {
                    self.now.kept[i] = !side;
                }
            }
        }
    }
}

/// How much each pixel holds to the one on its right and to those below: right, below left, below, below right.
fn links(c: &[Lab], w: usize, h: usize) -> (Vec<[f32; 4]>, f32) {
    let to = [(1i32, 0i32), (-1, 1), (0, 1), (1, 1)];
    let mut o = vec![[f32::NAN; 4]; w * h];
    let (mut sum, mut n) = (0f64, 0u32);
    for y in 0..h {
        for x in 0..w {
            for (k, (dx, dy)) in to.iter().enumerate() {
                let (u, v) = (x as i32 + dx, y as i32 + dy);
                if u >= 0 && u < w as i32 && v < h as i32 {
                    let d = colors::apart2(&c[y * w + x], &c[v as usize * w + u as usize]);
                    o[y * w + x][k] = d;
                    sum += d as f64;
                    n += 1;
                }
            }
        }
    }
    let mean = (sum / n.max(1) as f64) as f32;
    let by = 1. / (2. * mean).max(0.5);
    for l in &mut o {
        for (k, v) in l.iter_mut().enumerate() {
            let far = if k % 2 == 1 { std::f32::consts::FRAC_1_SQRT_2 } else { 1. };
            *v = if v.is_nan() { 0. } else { TOGETHER * (-by * *v).exp() * far };
        }
    }
    (o, mean.sqrt().min(6.))
}
/// The part of `of` that is joined to some of `from`.
fn flood(of: &[bool], from: &[bool], w: usize, h: usize) -> Vec<bool> {
    let mut o: Vec<bool> = from.to_vec();
    let mut left: Vec<usize> = (0..o.len()).filter(|i| o[*i]).collect();
    while let Some(i) = left.pop() {
        beside(i, w, h, |j| {
            if of[j] && !o[j] {
                o[j] = true;
                left.push(j);
            }
        });
    }
    o
}
fn beside(i: usize, w: usize, h: usize, mut f: impl FnMut(usize)) {
    let (x, y) = (i % w, i / w);
    if x > 0 {
        f(i - 1);
    }
    if x + 1 < w {
        f(i + 1);
    }
    if y > 0 {
        f(i - w);
    }
    if y + 1 < h {
        f(i + w);
    }
}
/// The pieces of a side: which one each pixel is of, and their sizes.
fn pieces(kept: &[bool], side: bool, w: usize, h: usize) -> (Vec<usize>, Vec<usize>) {
    let (mut names, mut sizes, mut left) = (vec![usize::MAX; kept.len()], vec![], vec![]);
    for i in 0..kept.len() {
        if kept[i] != side || names[i] != usize::MAX {
            continue;
        }
        let name = sizes.len();
        names[i] = name;
        left.push(i);
        let mut n = 0;
        while let Some(i) = left.pop() {
            n += 1;
            beside(i, w, h, |j| {
                if kept[j] == side && names[j] == usize::MAX {
                    names[j] = name;
                    left.push(j);
                }
            });
        }
        sizes.push(n);
    }
    (names, sizes)
}
