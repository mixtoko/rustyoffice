//! The Morph transition: what is on one slide goes to its place on the next one. Everything is
//! laid out once; a frame only finds where each thing is between its two places.
mod between;
mod pairs;
mod side;
#[cfg(test)]
mod tests;
mod words;
pub use side::{Object, Side};
use ooxml::light_sort::LightSort as _;
use crate::transition::By;
use between::{Frame, Pair};
use render::sprite::{sprite, Placement, Sprite};
use render::{Canvas, Command, Painter};

/// Most pixels of what is moved as a picture, all together: eight screens in 4K.
const MAX_PIXELS: usize = 64 << 20;
/// Most orders of a slide; with more, one slide fades into the other.
const MAX_ORDERS: usize = 60_000;

/// Most pixels of all of a picture of which a part is seen.
const MAX_WHOLE: usize = 24 << 20;

/// Where all of a picture would be, if what is seen of it is there.
fn uncropped([x, y, w, h]: [f32; 4], c: &[f32; 4]) -> Option<[f32; 4]> {
    let (across, down) = (1. - c[0] - c[2], 1. - c[1] - c[3]);
    let r = [x - c[0] * w / across, y - c[1] * h / down, w / across, h / down];
    // With less than nothing cut there is room around it, which is not in the picture.
    (across > 1e-3 && down > 1e-3 && c.iter().all(|v| *v >= 0.) && r.iter().all(|v| v.is_finite())).then_some(r)
}

/// Where the slide is on the screen: pixels in a unit, and its corner.
#[derive(Clone, Copy)]
struct Fit {
    s: f32,
    at: (f32, f32),
    page: (f32, f32),
    screen: (usize, usize),
}
impl Fit {
    /// An affine change of the units of the page as one of the pixels where they are drawn.
    fn in_pixels(&self, m: [f32; 6]) -> [f32; 6] {
        let (s, (x, y)) = (self.s, self.at);
        [m[0], m[1], m[2], m[3], m[4] * s + x - m[0] * x - m[1] * y, m[5] * s + y - m[2] * x - m[3] * y]
    }
}
/// How something painted once is seen at each moment.
#[derive(Clone, Copy, PartialEq)]
enum Seen {
    Always,
    /// It goes or comes little by little.
    Going,
    Coming,
    /// The same, while the other one of its pair is whole: together they are never see-through.
    Under,
    Over,
}
impl Seen {
    fn at(self, k: f32) -> f32 {
        match self {
            Seen::Always => 1.,
            Seen::Going => 1. - k,
            Seen::Coming => k,
            Seen::Under => (2. - 2. * k).min(1.),
            Seen::Over => (2. * k).min(1.),
        }
    }
}
enum Layer {
    /// Orders with two states.
    Moving(Vec<Pair>, Frame),
    /// A picture of them, stretched as its frame goes if `stretched`; `last` is its end of it.
    Picture { image: Sprite, frame: Option<Frame>, last: bool, stretched: bool, seen: Seen },
    /// A picture whose crop changes, scaled once: all of it, and only a part of it is seen at each moment.
    Cropped(Pair, Frame, Sprite),
    /// Letters that come or go.
    Letters { cmds: Vec<Command>, frame: Frame, last: bool, seen: Seen },
}
/// A transition ready to be drawn.
pub struct Morph {
    fit: Fit,
    /// What is under everything that moves, and the same at the end if it is not equal.
    under: Vec<u32>,
    after: Option<Vec<u32>>,
    layers: Vec<Layer>,
    buffer: Vec<Command>,
}

/// What goes on the screen, from the bottom up.
enum Item<'a> {
    Still(&'a [Command]),
    Both(&'a Object, &'a Object),
    Goes(&'a Object),
    Comes(&'a Object),
}

struct Builder<'a> {
    fit: Fit,
    painter: &'a mut Painter,
    left: usize,
    looks: usize,
    layers: Vec<Layer>,
}
impl Builder<'_> {
    fn picture(&mut self, cmds: &[Command], frame: Option<Frame>, last: bool, stretched: bool, seen: Seen) {
        let f = self.fit;
        let (w, h) = (f.screen.0 as i32, f.screen.1 as i32);
        // What is beyond a screen away is not going to be seen.
        let Some(image) = sprite(self.painter, cmds, f.s, f.at.0, f.at.1, [-w, -h, 2 * w, 2 * h]) else { return };
        let grown = frame.filter(|_| stretched).map_or(1., |f| f.greatest(last));
        // What it costs to draw goes with its size where it is greatest, and no more than the screen.
        let n = image.w * image.h;
        let cost = ((n as f32 * grown).min((w as f32) * (h as f32)) as usize).max(n);
        if cost > self.left {
            return;
        }
        self.left -= cost;
        self.layers.push(Layer::Picture { image, frame, last, stretched, seen });
    }
    /// All of a picture that is cropped in another way at each end, as big as it is going to be seen.
    /// To scale it again in every frame is what takes longest of a slide.
    fn whole(&mut self, p: &Pair, f: &Frame) -> Option<Sprite> {
        let end = |k: f32| match p.at(k, &f.turn(k)) {
            Command::Image { x, y, w, h, data, clip } => uncropped([x, y, w, h], &clip).map(|r| (data, r)),
            _ => None,
        };
        let ((data, a), (_, b)) = (end(0.)?, end(1.)?);
        let (w, h) = ((a[2].max(b[2]) * self.fit.s).ceil(), (a[3].max(b[3]) * self.fit.s).ceil());
        // Of one that is hardly seen, the whole may be enormous: then it is scaled each time.
        if !(1. ..=16384.).contains(&w) || !(1. ..=16384.).contains(&h) || w * h > self.left.min(MAX_WHOLE) as f32 {
            return None;
        }
        self.left -= (w * h) as usize;
        sprite(self.painter, &[Command::Image { x: 0., y: 0., w, h, data, clip: [0.; 4] }], 1., 0., 0., [0, 0, w as i32, h as i32])
    }
    /// What is drawn of two paired objects, without their text.
    fn bodies(&mut self, a: &Object, b: &Object, f: Frame) {
        let (x, y) = (a.body(), b.body());
        if x.is_empty() && y.is_empty() {
            return;
        }
        // One picture only, if it is the same and has nothing around that would stretch with it.
        if let (true, Some(last)) = (between::same_picture(&x, &y), f.resembles()) {
            return self.picture(if last { &y } else { &x }, Some(f), last, true, Seen::Always);
        }
        let alike = !a.kind.is_empty() && a.kind == b.kind;
        match between::pairs(&x, &y, &f, alike, &mut self.looks) {
            Some(v) => {
                let whole = if let [p] = &v[..] { self.whole(p, &f) } else { None };
                self.layers.push(match (whole, v) {
                    (Some(image), mut v) if v.len() == 1 => Layer::Cropped(v.remove(0), f, image),
                    (_, v) => Layer::Moving(v, f),
                })
            }
            None => {
                self.picture(&x, Some(f), false, true, Seen::Under);
                self.picture(&y, Some(f), true, true, Seen::Over);
            }
        }
    }
}

impl Morph {
    /// `None` if there is too much to move, or the slides have not the same size: one fades into the other.
    pub fn new(a: &Side, b: &Side, by: By, (w, h): (usize, usize), painter: &mut Painter) -> Option<Morph> {
        let (w, h) = (w.clamp(1, 8000), h.clamp(1, 8000));
        let page = (b.width.max(1.), b.height.max(1.));
        if (a.width - b.width).abs() > 0.01 || (a.height - b.height).abs() > 0.01 || a.orders().max(b.orders()) > MAX_ORDERS {
            return None;
        }
        let s = (w as f32 / page.0).min(h as f32 / page.1);
        let fit = Fit { s, at: (((w as f32 - page.0 * s) / 2.).round(), ((h as f32 - page.1 * s) / 2.).round()), page, screen: (w, h) };
        let mates = pairs::pairs(&a.objects, &b.objects)?;
        let mut items: Vec<((usize, u8, usize), Item)> = vec![];
        let mut mine: Vec<Option<usize>> = vec![None; a.objects.len()];
        for (j, o) in b.objects.iter().enumerate() {
            let item = match mates[j] {
                Some(i) => {
                    mine[i] = Some(j);
                    if between::equal(&a.objects[i].cmds, &o.cmds) { Item::Still(&o.cmds) } else { Item::Both(&a.objects[i], o) }
                }
                None => Item::Comes(o),
            };
            items.push(((j + 1, 0, 0), item));
        }
        // What goes away stays over what it was over.
        let mut at = 0;
        for (i, o) in a.objects.iter().enumerate() {
            match mine[i] {
                Some(j) => at = j + 1,
                None => items.push(((at, 1, i), Item::Goes(o))),
            }
        }
        items.light_sort_by_key(|i| i.0);
        let mut looks = between::ALL_LOOKS;
        let mut flights = words::flights(items.iter().map(|i| &i.1), by, &mut looks);
        let mut t = Builder { fit, painter, left: MAX_PIXELS, looks, layers: vec![] };
        // What does not change and has nothing moving under it is part of the background.
        let first = items.iter().position(|i| !matches!(i.1, Item::Still(_))).unwrap_or(items.len());
        let ground = |back: &[Command], painter: &mut Painter| {
            let mut px = vec![0; w * h];
            let mut l = Canvas::new(&mut px, w, h);
            l.push_clip(fit.at.0, fit.at.1, page.0 * s, page.1 * s);
            painter.paint(&mut l, back, s, fit.at.0, fit.at.1);
            for i in &items[..first] {
                if let Item::Still(v) = i.1 {
                    painter.paint(&mut l, v, s, fit.at.0, fit.at.1);
                }
            }
            px
        };
        let under = ground(&a.back, t.painter);
        let after = (!between::equal(&a.back, &b.back)).then(|| ground(&b.back, t.painter));
        let mut still: Vec<Command> = vec![];
        for (n, (_, item)) in items.iter().enumerate().skip(first) {
            if let Item::Still(v) = item {
                still.extend_from_slice(v);
                continue;
            }
            if !still.is_empty() {
                t.picture(&std::mem::take(&mut still), None, true, false, Seen::Always);
            }
            match item {
                Item::Both(a, b) => {
                    let f = Frame::new(a, b);
                    t.bodies(a, b, f);
                }
                Item::Goes(o) => t.picture(&o.body(), None, false, false, Seen::Going),
                Item::Comes(o) => t.picture(&o.body(), None, true, false, Seen::Coming),
                Item::Still(_) => {}
            }
            t.layers.append(&mut flights[n]);
        }
        if !still.is_empty() {
            t.picture(&still, None, true, false, Seen::Always);
        }
        Some(Morph { fit, under, after, layers: t.layers, buffer: vec![] })
    }
    /// Draws the moment `k`, from 0 to 1.
    pub fn draw(&mut self, l: &mut Canvas, k: f32, painter: &mut Painter) {
        let k = k.clamp(0., 1.);
        // It starts and stops slowly.
        let k = k * k * (3. - 2. * k);
        let (f, (w, h)) = (self.fit, self.fit.screen);
        l.dump(0, 0, w, h, &self.under);
        if let Some(m) = &self.after {
            l.mix(0, 0, w, h, m, k);
        }
        l.push_clip(f.at.0, f.at.1, f.page.0 * f.s, f.page.1 * f.s);
        for c in &self.layers {
            match c {
                Layer::Moving(v, frame) => {
                    self.buffer.clear();
                    let turn = frame.turn(k);
                    self.buffer.extend(v.iter().map(|p| p.at(k, &turn)));
                    painter.paint(l, &self.buffer, f.s, f.at.0, f.at.1);
                }
                Layer::Cropped(p, frame, image) => {
                    let c = p.at(k, &frame.turn(k));
                    if let Command::Image { x, y, w, h, clip, .. } = &c {
                        if let Some(r) = uncropped([*x, *y, *w, *h], clip) {
                            let on = |v: f32, d: f32| v * f.s + d;
                            let (rx, ry) = (r[2] * f.s / image.w as f32, r[3] * f.s / image.h as f32);
                            l.push_clip(on(*x, f.at.0), on(*y, f.at.1), w * f.s, h * f.s);
                            image.draw(l, &Placement { m: [rx, 0., 0., ry, on(r[0], f.at.0), on(r[1], f.at.1)], opacity: 1. }, None);
                            l.pop_clip();
                        }
                    }
                }
                Layer::Letters { cmds, frame, last, seen } => {
                    let alpha = seen.at(k);
                    if alpha > 0. {
                        self.buffer.clear();
                        let turn = frame.carry(k, *last);
                        self.buffer.extend(cmds.iter().map(|c| between::faded(c, alpha, &turn)));
                        painter.paint(l, &self.buffer, f.s, f.at.0, f.at.1);
                    }
                }
                Layer::Picture { image, frame, last, stretched, seen } => {
                    let m = frame.map_or([1., 0., 0., 1., 0., 0.], |f| f.matrix(k, *last, *stretched));
                    image.draw(l, &Placement { m: f.in_pixels(m), opacity: seen.at(k) }, None);
                }
            }
        }
        l.pop_clip();
    }
}
