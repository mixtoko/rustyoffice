//! What moves on a slide of the show. A click's effects become a scene: one image with what stays
//! still and, over it, a sprite for each shape (or word, or letter) that moves. Each frame only
//! places those sprites where their timelines say, so its cost does not depend on what is drawn.
use ooxml::light_sort::LightSort as _;
use super::effects::{split, transform};
use super::film::{hole, Films};
use super::*;
use presentation::anim::filter::Filter;
use presentation::anim::options::TextBy;
use presentation::anim::play::{self, Recolor, State, Timeline};
use render::film::Hole;
use render::sprite::{bounds, recoloured, Placement, sprite, Role, Sprite};

/// Moments of an effect looked at to know how far it reaches.
const SAMPLES: usize = 48;
/// The most effects played in a click to know that; past it, each is taken to reach the whole screen.
const MAX_LOOKS: usize = 4_000_000;

/// An effect that is playing.
#[derive(Clone)]
pub(super) struct Playing {
    pub a: Animation,
    pub tl: Arc<Timeline>,
    /// When it began, if it comes from an earlier click.
    pub begun: Option<Instant>,
    /// Milliseconds from the start of the scene (negative for those).
    pub since: f32,
}

/// How a part of the slide looks after some clicks.
struct Look {
    state: State,
    /// How it is without effects.
    rest: State,
    tints: Vec<(play::Part, Recolor)>,
}
impl Look {
    fn plain(&self) -> bool {
        self.state == self.rest && self.tints.is_empty()
    }
}
/// Orders of the slide that go together, from the bottom up.
struct Group {
    part: Option<Part>,
    look: Option<Look>,
    cmds: Vec<Command>,
}

/// What a shape is seen by: the fill under its text, its text or its line.
fn most_of(cmds: &[Command]) -> play::Part {
    let text = cmds.iter().position(|c| matches!(c, Command::Text { .. }));
    let filled = |c: &Command| match c {
        Command::Rect { .. } | Command::Polygon { .. } => true,
        Command::Figure(g) => matches!(&g.fill, Some(p) if !matches!(p, render::figure::Paint::Image { .. })),
        _ => false,
    };
    match text {
        _ if cmds[..text.unwrap_or(cmds.len())].iter().any(filled) => play::Part::Fill,
        Some(_) => play::Part::Text,
        None => play::Part::Line,
    }
}
fn colours(cmds: &[Command], tints: &[(play::Part, Recolor)]) -> Vec<Command> {
    let most = if tints.iter().any(|t| t.0 == play::Part::Most) { most_of(cmds) } else { play::Part::Most };
    let v = recoloured(cmds, &|role, c| {
        let part = match role {
            Role::Fill => play::Part::Fill,
            Role::Line => play::Part::Line,
            Role::Text => play::Part::Text,
        };
        tints.iter().filter(|t| t.0 == part || t.0 == play::Part::Most && part == most).fold(c, |c, t| t.1.apply(c))
    });
    let has = |x: Recolor| tints.iter().any(|t| t.1 == x);
    match (has(Recolor::Bold), has(Recolor::Underlined)) {
        (false, false) => v,
        (bold, line) => v.into_iter().flat_map(|c| lettered(c, bold, line)).collect(),
    }
}
/// A text with thicker letters and a line under it, in the place it has: what is around does not move.
fn lettered(c: Command, bold: bool, line: bool) -> Vec<Command> {
    let Command::Text { x, y, size, color, shape, rotation } = &c else { return vec![c] };
    let (sin, cos) = rotation.to_radians().sin_cos();
    // Along the line and down from it.
    let at = |u: f32, v: f32| (x + u * cos + v * sin, y - u * sin + v * cos);
    let mut o = vec![];
    if line {
        let ((x0, y0), (x1, y1)) = (at(0., 0.12 * size), at(shape.width * size, 0.12 * size));
        o.push(Command::Line { x0, y0, x1, y1, thickness: size / 16., color: *color, dash: render::Dash::Solid });
    }
    if bold {
        for u in [-size / 60., size / 60.] {
            let (x, y) = at(u, 0.);
            o.push(Command::Text { x, y, size: *size, color: *color, shape: shape.clone(), rotation: *rotation });
        }
    }
    o.push(c);
    o
}

impl Anim {
    /// Clicks that come one after the other (the trigger ones wait for their shape).
    pub(super) fn main(&self) -> usize {
        self.steps.len() - self.trig.len()
    }
    fn animated(&self, p: Part) -> bool {
        p.1.is_none() && self.hidden.contains(&p.0) || self.steps.iter().flatten().any(|a| (a.id, a.para) == p && (a.after.is_some() || !matches!(a.effect, animation::Effect::Media(_))))
    }
    /// What a part goes with: the shape of a paragraph, the group of a shape.
    fn holder(&self, p: Part) -> Option<Part> {
        if p.1.is_some() { Some((p.0, None)) } else { self.within.get(&p.0).map(|g| (*g, None)) }
    }
    /// Whether a shape has come in after `click` clicks, and the groups it is in too.
    pub(super) fn shows(&self, id: u32, click: usize) -> bool {
        std::iter::successors(Some(id), |g| self.within.get(g).copied()).all(|g| animation::visible(&self.steps, g, click))
    }
    /// What `click` clicks have made of a part; `going`: and what the next one does as it comes.
    fn look(&self, part: Part, click: usize, going: bool) -> Look {
        let b = self.ranges.get(&part).map_or([0.; 4], |r| r.1);
        let rest = State::at(b, self.page.width, self.page.height);
        let mut l = Look { state: rest, rest, tints: vec![] };
        l.state.visible = animation::visible_part(&self.steps, part.0, part.1, 0);
        // What the effects of a click left for the next one.
        let mut waiting: Vec<Option<u32>> = vec![];
        for (j, step) in self.steps.iter().enumerate().take(click + going as usize) {
            for c in waiting.drain(..) {
                match c {
                    Some(c) => l.tints.push((play::Part::Most, Recolor::To(c))),
                    None => l.state.visible = false,
                }
            }
            if j < click {
                self.play_out(part, step, &mut l, &mut waiting);
            }
        }
        l.state.visible &= part.1.is_some() || !self.hidden.contains(&part.0);
        // The paragraphs of a shape go where it goes, and the shapes of a group too.
        if let Some(q) = self.holder(part) {
            let s = self.look(q, click, going);
            (l.state.x, l.state.y) = (l.state.x + s.state.x - s.rest.x, l.state.y + s.state.y - s.rest.y);
            l.state.visible &= s.state.visible;
        }
        l
    }
    /// The effects of a click on a part, played to their end.
    fn play_out(&self, part: Part, step: &[Animation], l: &mut Look, waiting: &mut Vec<Option<u32>>) {
        for a in step.iter().filter(|a| (a.id, a.para) == part) {
            let t = self.timelines.get(&a.node);
            if let Some((true, c)) = t.and_then(|t| t.after) {
                waiting.push(c);
            }
            if matches!(a.effect, animation::Effect::Media(_)) {
                continue;
            }
            let Some(t) = t.filter(|t| !t.endless()) else {
                if !a.effect.emphasis() {
                    l.state.visible = !a.output;
                }
                continue;
            };
            t.apply(f32::INFINITY, 0, 1, &mut l.state);
            if std::mem::take(&mut l.state.tint) >= 0.5 {
                l.tints.extend(t.tints.iter().copied());
            }
            l.state.mask = None;
        }
    }
    /// The orders of the slide by shape, from the bottom up, after `click` clicks. Those in
    /// `moving` are there even when they cannot be seen, and those in `films` are always on their own.
    fn groups(&self, click: usize, moving: &[Part], films: &[u32], going: bool) -> Vec<Group> {
        let total = self.page.commands.len();
        // Which group each order belongs to: 0 is the slide itself.
        let mut owner = vec![0usize; total];
        let mut v = vec![Group { part: None, look: None, cmds: vec![] }];
        let mut parts: Vec<(&Part, (usize, usize))> = self.ranges.iter().map(|(p, r)| (p, r.0)).collect();
        // Shapes before their paragraphs, and groups before their shapes, which take their orders
        // from them.
        let depth = |p: Part| std::iter::successors(self.holder(p), |q| self.holder(*q)).count();
        parts.light_sort_by_cached_key(|p| (p.0 .1.is_some(), depth(*p.0), p.1, p.0 .0));
        for (p, (i0, i1)) in parts {
            let film = p.1.is_none() && films.contains(&p.0);
            let look = (film || self.animated(*p) || moving.contains(p)).then(|| self.look(*p, click, going));
            if let Some(q) = self.holder(*p) {
                let Some(l) = &look else { continue };
                // A paragraph or a shape that is just there is part of what holds it.
                let s = self.look(q, click, going);
                let near = |a: f32, b: f32| (a - b).abs() < 1e-6;
                let moved_with = near(l.state.x - l.rest.x, s.state.x - s.rest.x) && near(l.state.y - l.rest.y, s.state.y - s.rest.y);
                let same = (l.state.w, l.state.h, l.state.rot, l.state.opacity) == (l.rest.w, l.rest.h, 0., 1.);
                if l.state.visible && l.tints.is_empty() && !film && !moving.contains(p) && moved_with && same {
                    continue;
                }
            }
            v.push(Group { part: Some(*p), look, cmds: vec![] });
            let n = v.len() - 1;
            owner[i0.min(total)..i1.min(total).max(i0.min(total))].fill(n);
        }
        // Each group goes where its first order was. The slide's own ones are its background.
        let mut order: Vec<usize> = vec![];
        // What each owner has now: another piece after a shape of a group that goes on its own.
        let mut piece: Vec<Option<usize>> = vec![None; v.len()];
        let numbers: HashMap<Part, usize> = v.iter().enumerate().filter_map(|(n, g)| Some((g.part?, n))).collect();
        let mut last = usize::MAX;
        for (o, c) in owner.iter().zip(&self.page.commands) {
            if *o != last {
                last = *o;
                let shape = v[*o].part.filter(|p| p.1.is_none());
                for q in std::iter::successors(shape.and_then(|p| self.holder(p)), |q| self.holder(*q)) {
                    if let Some(n) = numbers.get(&q) {
                        piece[*n] = None;
                    }
                }
            }
            let n = *piece[*o].get_or_insert_with(|| {
                let n = if v[*o].cmds.is_empty() { *o } else {
                    let g = &v[*o];
                    let look = g.look.as_ref().map(|l| Look { state: l.state, rest: l.rest, tints: l.tints.clone() });
                    v.push(Group { part: g.part, look, cmds: vec![] });
                    v.len() - 1
                };
                order.push(n);
                n
            });
            v[n].cmds.push(c.clone());
        }
        let mut slots: Vec<Option<Group>> = v.into_iter().map(Some).collect();
        let seen = |g: &Group| g.look.as_ref().is_none_or(|l| l.state.visible) || g.part.is_some_and(|p| moving.contains(&p));
        order.into_iter().filter_map(|o| slots[o].take()).filter(seen).collect()
    }
    /// The slide after `click` clicks, as orders. See-through emphasis is the only thing left out.
    pub(super) fn page_with(&self, click: usize) -> Page {
        let mut commands = vec![];
        for g in self.groups(click, &[], &[], false) {
            match &g.look {
                Some(l) if !l.plain() => commands.extend(self.placed(&g.cmds, l)),
                _ => commands.extend(g.cmds),
            }
        }
        Page { width: self.page.width, height: self.page.height, commands, ..Default::default() }
    }
    /// Puts an object where the effects of `id` (itself, or a group it is in) have left it.
    pub(super) fn moved(&self, o: &mut presentation::morph::Object, id: u32, click: usize) {
        let l = self.look((id, None), click, false);
        if l.plain() {
            return;
        }
        o.cmds = self.placed(&o.cmds, &l);
        let (now, rest) = (&l.state, &l.rest);
        let (kw, kh) = (now.w / rest.w, now.h / rest.h);
        let c = (o.bbox[0] + o.bbox[2] / 2. - rest.x * self.page.width, o.bbox[1] + o.bbox[3] / 2. - rest.y * self.page.height);
        let (sin, cos) = now.rot.to_radians().sin_cos();
        let (x, y) = (c.0 * kw, c.1 * kh);
        let (w, h) = (o.bbox[2] * kw, o.bbox[3] * kh);
        let to = (now.x * self.page.width + x * cos - y * sin, now.y * self.page.height + x * sin + y * cos);
        o.bbox = [to.0 - w / 2., to.1 - h / 2., w, h];
        o.rotation += now.rot;
    }
    /// The orders of a part where its look puts them.
    fn placed(&self, cmds: &[Command], l: &Look) -> Vec<Command> {
        let m = placement(&l.state, &l.rest, 1., (0., 0.), 1., (self.page.width, self.page.height)).m;
        let o = colours(cmds, &l.tints);
        if m == [1., 0., 0., 1., 0., 0.] {
            return o;
        }
        transform(&o, &|(x, y)| (m[0] * x + m[1] * y + m[4], m[2] * x + m[3] * y + m[5]), -l.state.rot)
    }
}

/// Where a sprite goes: drawn at `z` times the size it has at rest, on a page of `(pw, ph)`
/// that is `s` times bigger on the screen, from `at`.
fn placement(now: &State, rest: &State, s: f32, at: (f32, f32), z: f32, (pw, ph): (f32, f32)) -> Placement {
    let px = |x: f32, y: f32, k: f32| ((x * pw * s + at.0) * k, (y * ph * s + at.1) * k);
    Placement::new(px(rest.x, rest.y, z), px(now.x, now.y, 1.), (now.w / rest.w / z, now.h / rest.h / z), now.rot, now.opacity)
}

/// Where the slide is on the screen: scale and corner.
#[derive(Clone, Copy)]
pub(super) struct Fit {
    pub s: f32,
    pub at: (f32, f32),
    pub page: (f32, f32),
    pub screen: (usize, usize),
}
impl Fit {
    fn of(p: &Page, w: usize, h: usize) -> Fit {
        let (pw, ph) = (p.width.max(1.), p.height.max(1.));
        let s = super::impress::scale_to_fit((pw, ph), w, h);
        Fit { s, at: (((w as f32 - pw * s) / 2.).round(), ((h as f32 - ph * s) / 2.).round()), page: (pw, ph), screen: (w, h) }
    }
    fn clip(&self, l: &mut Canvas) {
        l.push_clip(self.at.0, self.at.1, self.page.0 * self.s, self.page.1 * self.s);
    }
    /// Sprites are kept up to a screen away: they may come in from there.
    fn sprite(&self, painter: &mut Painter, cmds: &[Command], z: f32) -> Option<Sprite> {
        let (w, h) = (self.screen.0 as f32 * z, self.screen.1 as f32 * z);
        let r = [-w, -h, 2. * w, 2. * h].map(|v| v as i32);
        sprite(painter, cmds, self.s * z, self.at.0 * z, self.at.1 * z, r)
    }
    fn place(&self, now: &State, rest: &State, z: f32) -> Placement {
        placement(now, rest, self.s, self.at, z, self.page)
    }
}

/// Paints a group that is still.
fn paint_still(g: &Group, a: &Anim, f: &Fit, l: &mut Canvas, painter: &mut Painter) {
    let Some(look) = g.look.as_ref().filter(|k| !k.plain()) else {
        return painter.paint(l, &g.cmds, f.s, f.at.0, f.at.1);
    };
    // Pictures cannot be turned as orders.
    let as_image = look.state.opacity < 1. || look.state.rot % 360. != 0. && g.cmds.iter().any(|c| matches!(c, Command::Image { .. } | Command::Clip { .. }));
    if !as_image {
        return painter.paint(l, &a.placed(&g.cmds, look), f.s, f.at.0, f.at.1);
    }
    if let Some(s) = f.sprite(painter, &colours(&g.cmds, &look.tints), 1.) {
        s.draw(l, &f.place(&look.state, &look.rest, 1.), None);
    }
}

struct Piece {
    index: usize,
    /// Drawn this many times bigger than it is at rest.
    z: f32,
    image: Sprite,
    tinted: Option<Sprite>,
    /// Without effects, and when the scene begins.
    rest: State,
    from: State,
    /// A video that plays while it moves.
    film: Option<Film>,
}
/// The shape of a video, with the hole of its frames.
struct Film {
    shape: u32,
    hole: Hole,
    /// The frame it has now.
    number: u64,
}
impl Film {
    fn new(shape: u32, hole: Hole) -> Film {
        Film { shape, hole, number: 0 }
    }
}
struct Actor {
    plays: Vec<usize>,
    pieces: Vec<Piece>,
    /// Words or letters.
    n: usize,
}
enum Layer {
    Still(Sprite, Placement),
    Film(Film, Placement),
    Moving(Actor),
}
/// A click being played.
pub(super) struct Scene {
    pub base: Map,
    fit: Fit,
    layers: Vec<Layer>,
    plays: Vec<Playing>,
    /// When everything that ends has ended, in milliseconds.
    pub length: f32,
    /// Something goes on after that.
    pub endless: bool,
    began: Instant,
    /// Sounds still to play: when, and their relationship.
    sounds: Vec<(f32, String)>,
    /// The videos it was made with, and the size of each one on the screen.
    pub films: Vec<u32>,
    pub wishes: Vec<(u32, (u32, u32))>,
}

impl Actor {
    fn state(&self, p: &Piece, plays: &[Playing], ms: f32) -> State {
        let mut s = p.from;
        for k in &self.plays {
            let x = &plays[*k];
            let (item, n) = if x.tl.text.is_some() { (p.index, self.n) } else { (0, 1) };
            x.tl.apply(ms - x.since, item, n, &mut s);
        }
        s
    }
    /// Everywhere its pieces go, in pixels. `looks` counts the effects played for it in all the click.
    fn reach(&self, plays: &[Playing], fit: &Fit, looks: &mut usize) -> Option<[f32; 4]> {
        let mut r: Option<[f32; 4]> = None;
        // With many letters, a few of them tell where all go.
        let step = (self.pieces.len() / 40).max(1);
        for p in self.pieces.iter().step_by(step).chain(self.pieces.last()) {
            let mut times = vec![0f32, f32::INFINITY];
            for x in self.plays.iter().map(|k| &plays[*k]) {
                let gap = x.tl.text.map_or(0., |t| t.1 * p.index as f32);
                times.extend((0..=SAMPLES).map(|i| x.since.max(0.) + gap + x.tl.cycle * i as f32 / SAMPLES as f32));
            }
            // Effects that go together share their moments.
            times.light_sort_by(|a, b| a.total_cmp(b));
            times.dedup();
            *looks += times.len() * self.plays.len();
            if *looks > MAX_LOOKS {
                return Some([0., 0., fit.screen.0 as f32, fit.screen.1 as f32]);
            }
            for t in times {
                let s = self.state(p, plays, t);
                if s.visible {
                    let b = covered(&p.image, &fit.place(&s, &p.rest, p.z));
                    r = Some(r.map_or(b, |r| [r[0].min(b[0]), r[1].min(b[1]), r[2].max(b[2]), r[3].max(b[3])]));
                }
            }
        }
        // Between two samples it may stick out a little.
        r.map(|r| {
            let (gx, gy) = ((r[2] - r[0]) * 0.03 + 4., (r[3] - r[1]) * 0.03 + 4.);
            [r[0] - gx, r[1] - gy, r[2] + gx, r[3] + gy]
        })
    }
}

impl Scene {
    /// The scene of a click: `click` clicks are already shown.
    /// Without effects it is the slide standing still, with the videos in `films` playing in it.
    pub fn build(a: &Anim, click: usize, plays: Vec<Playing>, films: Vec<u32>, w: usize, h: usize, painter: &mut Painter) -> Scene {
        let (w, h) = (w.clamp(1, 8000), h.clamp(1, 8000));
        Scene::build_in(a, click, plays, films, Fit::of(&a.page, w, h), 0, painter)
    }
    /// The same with the slide anywhere, over a colour.
    pub fn build_in(a: &Anim, click: usize, mut plays: Vec<Playing>, films: Vec<u32>, fit: Fit, ground: u32, painter: &mut Painter) -> Scene {
        let (w, h) = fit.screen;
        let began = Instant::now();
        for p in &mut plays {
            if let Some(b) = p.begun {
                p.since = -(began.saturating_duration_since(b).as_secs_f32() * 1000.);
            }
        }
        let mut moving: Vec<Part> = plays.iter().map(|p| (p.a.id, p.a.para)).collect();
        moving.light_sort();
        moving.dedup();
        // Where something passes, in pixels: what is over it there cannot be in the base.
        let mut reach: Vec<[f32; 4]> = vec![];
        let mut looks = 0;
        let (mut layers, mut wishes) = (vec![], vec![]);
        let (mut length, mut endless) = (0f32, false);
        let mut px = vec![ground; w * h];
        let mut l = Canvas::new(&mut px, w, h);
        fit.clip(&mut l);
        for g in &a.groups(click, &moving, &films, !plays.is_empty()) {
            let film = g.part.filter(|p| p.1.is_none() && films.contains(&p.0)).map(|p| p.0);
            let Some((part, look)) = g.part.filter(|p| moving.contains(p)).zip(g.look.as_ref()) else {
                if let (Some(id), Some(look)) = (film, &g.look) {
                    let bbox = a.ranges.get(&(id, None)).map_or([0.; 4], |r| r.1);
                    let made = hole(&colours(&g.cmds, &look.tints), bbox, (fit.s, fit.at.0, fit.at.1), &mut |c| fit.sprite(painter, c, 1.));
                    if let Some((made, wish)) = made {
                        let at = fit.place(&look.state, &look.rest, 1.);
                        reach.push(covered(&made.image, &at));
                        wishes.push((id, wish));
                        layers.push(Layer::Film(Film::new(id, made), at));
                        continue;
                    }
                }
                // Over what moves, it is an image of its own.
                let still = g.look.as_ref().filter(|l| !l.plain());
                let at = still.map_or(Placement { m: [1., 0., 0., 1., 0., 0.], opacity: 1. }, |l| fit.place(&l.state, &l.rest, 1.));
                let over = !reach.is_empty() && bounds(&g.cmds).is_some_and(|b| {
                    let b = [b[0] * fit.s + fit.at.0, b[1] * fit.s + fit.at.1, b[2] * fit.s + fit.at.0, b[3] * fit.s + fit.at.1];
                    let b = moved_box(b, &at);
                    reach.iter().any(|r| b[0] - 2. < r[2] && r[0] < b[2] + 2. && b[1] - 2. < r[3] && r[1] < b[3] + 2.)
                });
                if !over {
                    paint_still(g, a, &fit, &mut l, painter);
                    continue;
                }
                let cmds = still.map_or_else(|| g.cmds.clone(), |l| colours(&g.cmds, &l.tints));
                if let Some(s) = fit.sprite(painter, &cmds, 1.) {
                    reach.push(covered(&s, &at));
                    layers.push(Layer::Still(s, at));
                }
                continue;
            };
            let mine: Vec<usize> = (0..plays.len()).filter(|k| (plays[*k].a.id, plays[*k].a.para) == part).collect();
            let by = mine.iter().find_map(|k| plays[*k].tl.text).map_or(TextBy::All, |t| t.0);
            let cmds = colours(&g.cmds, &look.tints);
            let (items, n) = if by == TextBy::All { (vec![super::effects::Item { index: 0, cmds, bbox: None }], 1) } else { split(&cmds, by) };
            let mut actor = Actor { plays: mine, pieces: vec![], n };
            let tints: Vec<(play::Part, Recolor)> = actor.plays.iter().flat_map(|k| plays[*k].tl.tints.iter().copied()).collect();
            for it in items {
                let rest = it.bbox.map_or(look.rest, |b| State::at(b, a.page.width, a.page.height));
                // What earlier clicks did to the shape, on this piece of it.
                let (s, r) = (&look.state, &look.rest);
                let from = State { visible: s.visible, x: rest.x + s.x - r.x, y: rest.y + s.y - r.y, w: rest.w * s.w / r.w, h: rest.h * s.h / r.h, rot: s.rot, opacity: s.opacity, ..rest };
                let mut p = Piece { index: it.index, z: 1., image: Sprite::default(), tinted: None, rest, from, film: None };
                // Sharp at the size it ends with, if it grows.
                let end = actor.state(&p, &plays, f32::INFINITY);
                let z = (end.w / rest.w).max(end.h / rest.h).clamp(1., 2.);
                p.z = if z < 1.05 { 1. } else { z };
                if let Some(id) = film.filter(|_| n == 1) {
                    let bbox = a.ranges.get(&(id, None)).map_or([0.; 4], |r| r.1);
                    if let Some((made, wish)) = hole(&it.cmds, bbox, (fit.s * p.z, fit.at.0 * p.z, fit.at.1 * p.z), &mut |c| fit.sprite(painter, c, p.z)) {
                        wishes.push((id, wish));
                        // Where it goes is known by its image, also before its first frame.
                        p.image = made.image.clone();
                        p.film = Some(Film::new(id, made));
                        actor.pieces.push(p);
                        continue;
                    }
                }
                let Some(image) = fit.sprite(painter, &it.cmds, p.z) else { continue };
                p.image = image;
                p.tinted = if tints.is_empty() { None } else { fit.sprite(painter, &colours(&it.cmds, &tints), p.z) };
                actor.pieces.push(p);
            }
            for x in actor.plays.iter().map(|k| &plays[*k]) {
                let one = x.tl.length(if x.tl.text.is_some() { n } else { 1 });
                endless |= one.is_none();
                length = length.max(x.since + one.unwrap_or(x.tl.cycle));
            }
            reach.extend(actor.reach(&plays, &fit, &mut looks));
            layers.push(Layer::Moving(actor));
        }
        let mut sounds: Vec<(f32, String)> = plays.iter().filter(|p| p.begun.is_none()).filter_map(|p| Some((p.since, p.tl.sound.clone()?))).collect();
        sounds.light_sort_by(|a, b| a.0.total_cmp(&b.0));
        length = length.max(sounds.last().map_or(0., |s| s.0));
        Scene { base: Map { w, h, px }, fit, layers, plays, length, endless, began: Instant::now(), sounds, films, wishes }
    }
    /// The frames that the videos of slide `k` have now.
    pub fn feed(&mut self, k: usize, films: &Films) {
        let all = self.layers.iter_mut().flat_map(|l| match l {
            Layer::Film(f, _) => vec![f],
            Layer::Moving(a) => a.pieces.iter_mut().filter_map(|p| p.film.as_mut()).collect(),
            Layer::Still(..) => vec![],
        });
        for f in all {
            if let Some(x) = films.frame(k, f.shape).filter(|x| x.number != f.number) {
                f.hole.fill(&x.px, x.w, x.h);
                f.number = x.number;
            }
        }
    }
    /// It takes the place of another one of the same click, that has already begun.
    pub fn go_on_from(&mut self, old: &Scene) {
        (self.began, self.sounds) = (old.began, old.sounds.clone());
        for (p, o) in self.plays.iter_mut().zip(&old.plays) {
            p.since = o.since;
        }
        (self.length, self.endless) = (old.length, old.endless);
    }
    /// Draws the scene `ms` milliseconds after it began.
    pub fn draw(&self, l: &mut Canvas, ms: f32) {
        l.dump(0, 0, self.base.w, self.base.h, &self.base.px);
        self.fit.clip(l);
        for x in &self.layers {
            let actor = match x {
                Layer::Still(s, at) => {
                    s.draw(l, at, None);
                    continue;
                }
                Layer::Film(f, at) => {
                    f.hole.image.draw(l, at, None);
                    continue;
                }
                Layer::Moving(a) => a,
            };
            for p in &actor.pieces {
                let s = actor.state(p, &self.plays, ms);
                if !s.visible || s.opacity <= 0. {
                    continue;
                }
                let mut at = self.fit.place(&s, &p.rest, p.z);
                let mixed;
                let image = match &p.tinted {
                    _ if p.film.is_some() => p.film.as_ref().map_or(&p.image, |f| &f.hole.image),
                    Some(t) if s.tint >= 1. => t,
                    Some(t) if s.tint > 0. => {
                        mixed = p.image.mix(t, s.tint);
                        &mixed
                    }
                    _ => &p.image,
                };
                match s.mask {
                    None => image.draw(l, &at, None),
                    Some((Filter::Slide(d), k, out)) => {
                        // It comes out of the edge of its own box.
                        let b = covered(image, &at);
                        let far = if out { k } else { 1. - k };
                        let (dx, dy) = match d {
                            Direction::Left => (-1., 0.),
                            Direction::Right => (1., 0.),
                            Direction::Up => (0., -1.),
                            Direction::Down => (0., 1.),
                        };
                        at.m[4] += dx * far * (b[2] - b[0]);
                        at.m[5] += dy * far * (b[3] - b[1]);
                        l.push_clip(b[0], b[1], b[2] - b[0], b[3] - b[1]);
                        image.draw(l, &at, None);
                        l.pop_clip();
                    }
                    Some((f, k, out)) => image.draw(l, &at, Some(&|w, h, y, v: &mut Vec<(usize, usize)>| f.runs(w, h, y, k, out, v))),
                }
            }
        }
        l.pop_clip();
    }
    pub fn elapsed(&self) -> f32 {
        self.began.elapsed().as_secs_f32() * 1000.
    }
    /// As if it had begun `d` before: tests do not wait for the clock.
    #[cfg(test)]
    pub fn advance(&mut self, d: Duration) {
        self.began -= d;
    }
    /// Everything that ends has ended.
    pub fn settled(&self) -> bool {
        self.elapsed() >= self.length
    }
    /// Those that go on until the slide ends, for the next click.
    pub fn carried(&self) -> Vec<Playing> {
        let begin = |p: &Playing| self.began + Duration::from_secs_f32(p.since.max(0.) / 1000.);
        self.plays.iter().filter(|p| p.tl.endless() && p.tl.after.is_none_or(|a| !a.0)).map(|p| Playing { begun: Some(p.begun.unwrap_or_else(|| begin(p))), ..p.clone() }).collect()
    }
    /// The same, when that much of it has been seen, whatever the clock says.
    pub fn carried_at(&self, ms: f32) -> Vec<Playing> {
        let now = Instant::now();
        let begun = |p: &Playing| now.checked_sub(Duration::from_secs_f32((ms - p.since).max(0.) / 1000.)).unwrap_or(now);
        self.carried().into_iter().map(|p| Playing { begun: Some(begun(&p)), ..p }).collect()
    }
    /// Sounds whose time has come.
    pub fn due_sounds(&mut self) -> Vec<String> {
        let t = self.elapsed();
        let n = self.sounds.partition_point(|s| s.0 <= t);
        self.sounds.drain(..n).map(|s| s.1).collect()
    }
}

fn moved_box([x0, y0, x1, y1]: [f32; 4], p: &Placement) -> [f32; 4] {
    let m = &p.m;
    let c = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(u, v)| (m[0] * u + m[1] * v + m[4], m[2] * u + m[3] * v + m[5]));
    c.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)])
}
/// The box a sprite covers where it is placed.
fn covered(s: &Sprite, p: &Placement) -> [f32; 4] {
    moved_box([s.x as f32, s.y as f32, (s.x + s.w as i32) as f32, (s.y + s.h as i32) as f32], p)
}

/// The slide after `click` clicks, on the whole screen, with its videos as they are now.
pub(super) fn still(a: &Anim, click: usize, films: &Films, w: usize, h: usize, painter: &mut Painter) -> Map {
    let (w, h) = (w.clamp(1, 8000), h.clamp(1, 8000));
    let mut px = vec![0; w * h];
    let on = films.on(a.k);
    if !on.is_empty() {
        let mut s = Scene::build(a, click, vec![], on, w, h, painter);
        s.feed(a.k, films);
        s.draw(&mut Canvas::new(&mut px, w, h), 0.);
        return Map { w, h, px };
    }
    let mut l = Canvas::new(&mut px, w, h);
    let f = Fit::of(&a.page, w, h);
    f.clip(&mut l);
    for g in a.groups(click, &[], &[], false) {
        paint_still(&g, a, &f, &mut l, painter);
    }
    Map { w, h, px }
}

fn e_size(app: &mut App, k: usize) -> Option<(f32, f32)> {
    Some(app.show_view()?.editor.as_ref()?.size_of(k))
}

impl App {
    /// The target of the topmost link at a point of the show, if it is in sight.
    pub(super) fn show_link(&mut self, x: f32, y: f32) -> Option<Arc<str>> {
        let p = self.show.as_ref()?;
        let (k, click, (tw, th)) = (*p.order.get(p.i)?, p.click, p.size);
        if p.busy() || p.screen.is_some() {
            return None;
        }
        // With effects, the page of the scene; without, the one in view.
        self.show_steps(k);
        let animated = self.show.as_ref()?.anim.as_ref().is_some_and(|a| a.k == k);
        let plain = if animated { None } else { self.show_page(k, click) };
        let page: &Page = match &plain {
            Some(p) => p,
            None => &self.show.as_ref()?.anim.as_ref()?.page,
        };
        let s = (tw / page.width.max(1.)).min(th / page.height.max(1.));
        if s <= 0. {
            return None;
        }
        let (x, y) = ((x - (tw - page.width * s) / 2.) / s, (y - (th - page.height * s) / 2.) / s);
        let within = |b: &[f32; 4], x: f32, y: f32| x >= b[0] && x <= b[0] + b[2] && y >= b[1] && y <= b[1] + b[3];
        let l = page.links.iter().rev().find(|l| within(&l.bbox, x, y))?;
        // What has not come in yet, or has gone, cannot be clicked.
        if let Some(a) = self.show.as_ref()?.anim.as_ref().filter(|a| a.k == k) {
            let (cx, cy) = (l.bbox[0] + l.bbox[2] / 2., l.bbox[1] + l.bbox[3] / 2.);
            if a.ranges.iter().any(|((id, part), (_, b))| part.is_none() && within(b, cx, cy) && !presentation::animation::visible(&a.steps, *id, click)) {
                return None;
            }
        }
        Some(l.target.clone())
    }
    /// The slide and the sound of the topmost shape at a point of the show that makes one, if it is in sight.
    pub(in crate::ui) fn show_spot(&mut self, x: f32, y: f32) -> Option<(usize, String)> {
        let p = self.show.as_ref()?;
        let (k, click, (tw, th)) = (*p.order.get(p.i)?, p.click, p.size);
        if p.busy() || p.screen.is_some() {
            return None;
        }
        // The places are looked for once in each slide: this is asked with every move of the pointer.
        if p.extra.spots.as_ref().is_none_or(|s| s.0 != k) {
            let e = self.show_view()?.editor.as_mut()?;
            let sounds = e.click_sounds(k);
            let shapes = if sounds.is_empty() { vec![] } else { e.draw(k, &mut Fonts::default()).map(|d| d.1).unwrap_or_default() };
            let spots = shapes.iter().filter_map(|f| Some((f.id, f.bbox, sounds.iter().find(|s| s.0 == f.id)?.1 .0.clone()))).collect();
            self.show.as_mut()?.extra.spots = Some((k, e_size(self, k)?, spots));
        }
        let p = self.show.as_ref()?;
        let (_, (w, h), spots) = p.extra.spots.as_ref()?;
        let s = (tw / w.max(1.)).min(th / h.max(1.));
        if s <= 0. || spots.is_empty() {
            return None;
        }
        let (x, y) = ((x - (tw - w * s) / 2.) / s, (y - (th - h * s) / 2.) / s);
        let hidden = |id: u32| p.anim.as_ref().is_some_and(|a| a.k == k && !presentation::animation::visible(&a.steps, id, click));
        let (.., rel) = spots.iter().rev().find(|(id, b, _)| x >= b[0] && x <= b[0] + b[2] && y >= b[1] && y <= b[1] + b[3] && !hidden(*id))?;
        Some((k, rel.clone()))
    }
    /// A click on the show over a link: another slide, a move or a web page.
    pub(super) fn link_click(&mut self, x: f32, y: f32) -> Option<Option<WindowCommand>> {
        let sound = self.show_spot(x, y);
        if let Some((k, rel)) = &sound {
            self.effect_sound(*k, rel);
        }
        let Some(target) = self.show_link(x, y) else { return sound.map(|_| None) };
        if ooxml::is_safe_link(&target) {
            return Some(Some(WindowCommand::OpenExternal(target.to_string())));
        }
        // Where the slide is now is known by the editor.
        self.prepare_slides().ok()?;
        let n = self.show.as_ref()?.order.len();
        match self.show_view()?.editor.as_mut()?.action_at(&target)? {
            presentation::ClickAction::Slide(k) => {
                if !self.zoom_into(x, y, k) {
                    self.go_to_slide_shown(k);
                }
            }
            presentation::ClickAction::Web(_) => {}
            presentation::ClickAction::File(f) => self.ask_in_show(&f),
            presentation::ClickAction::Jump(j) => match presentation::JUMPS.get(j)?.0 {
                "nextslide" => {
                    let i = self.show.as_ref()?.i + 1;
                    if i >= n {
                        return Some(self.end_show());
                    }
                    self.go_to_show_slide(i);
                }
                "previousslide" => {
                    let i = self.show.as_ref()?.i.saturating_sub(1);
                    self.go_to_show_slide(i);
                }
                "firstslide" => self.go_to_show_slide(0),
                "lastslide" => self.go_to_show_slide(n.saturating_sub(1)),
                "lastslideviewed" => {
                    let k = self.show.as_ref()?.extra.last?;
                    self.go_to_slide_shown(k);
                }
                _ => return Some(self.end_show()),
            },
        }
        Some(None)
    }
}

#[cfg(test)]
#[path = "show_play_tests.rs"]
mod tests;
