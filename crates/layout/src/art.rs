//! Drawing shapes with everything: outline, turn, flips, gradient, dashes and arrowheads.
use document::Drawing;
use document::art::{Art, Cap, Fill, Head, HeadShape, Line};
use render::effects::{Effects, Made, Shadow};
use render::{geometry, Command, Figure, LineCap, Paint, Stroke};

type Point = (f32, f32);

/// The picture that fills it, if it is one with the form of a shape.
pub(crate) fn picture(a: &Art) -> Option<Paint> {
    let Some(Drawing::Image { data, clip, look }) = a.inside.as_deref() else { return None };
    Some(Paint::Image { data: data.clone(), clip: *clip, m: [1., 0., 0., 1., 0., 0.], alpha: 1., look: render::look::Filter::of(data, look) })
}

/// Where each point of a box of `w` × `h` goes, mirrored and then turned over its centre.
pub(crate) fn placed(turn: f32, flip: (bool, bool), w: f32, h: f32) -> impl Fn(Point) -> Point {
    let (sin, cos) = turn.to_radians().sin_cos();
    move |p| {
        let x = if flip.0 { w / 2. - p.0 } else { p.0 - w / 2. };
        let y = if flip.1 { h / 2. - p.1 } else { p.1 - h / 2. };
        (x * cos - y * sin + w / 2., x * sin + y * cos + h / 2.)
    }
}

/// The shape in a box of `w` × `h`, turned those degrees: what goes under its contents and what goes over them.
pub(crate) fn draw(a: &Art, turn: f32, w: f32, h: f32, made: &mut Kept) -> (Vec<Command>, Vec<Command>) {
    let paths = geometry::of_node(&a.geometry, w, h).or_else(|| geometry::preset("rect", &|_| None, w, h)).unwrap_or_default();
    // What shines is made first, before it turns.
    let place = placed(if a.effects.is_some() { 0. } else { turn }, a.flip, w, h);
    let mut shadow = vec![];
    if let Some(e) = &a.effects {
        shadow = fallen(a, e, &paths, turn, &place, made.get());
    }
    let (mut under, mut over) = (vec![], vec![]);
    let mut seen = picture(a);
    if let Some(Paint::Image { m, .. }) = &mut seen {
        *m = [w, 0., 0., h, 0., 0.];
    }
    for t in paths {
        if let Some(f) = seen.clone().or_else(|| a.fill.as_ref().map(|f| repeated(f, w, h))).filter(|_| t.fill) {
            let mut q = Figure { contours: t.contours.clone(), fill: Some(t.shaded(f)), stroke: None };
            q.transform(&place);
            under.push(Command::Figure(q.into()));
        }
        if let Some(l) = a.line.as_ref().filter(|_| t.line) {
            let mut q = Figure { contours: t.contours, fill: None, stroke: Some(Stroke { thickness: l.thickness, color: l.color, alpha: l.alpha, dash: dash(l), cap: cap(l), join: l.join }) };
            q.transform(&place);
            for (i, c) in [(0, q.contours.first()), (1, q.contours.last())] {
                if let (Some(e), Some((v, false))) = (l.heads[i], c) {
                    let points: Vec<Point> = if i == 0 { v.clone() } else { v.iter().rev().copied().collect() };
                    over.extend(head(&points, e, l));
                }
            }
            over.push(Command::Figure(q.into()));
        }
    }
    if let Some(e) = &a.effects {
        shine(e, turn, shadow, &mut under, &mut over, made.get());
        let place = placed(turn, (false, false), w, h);
        for c in under.iter_mut().chain(&mut over).filter(|_| turn != 0.) {
            if let Command::Figure(q) = c {
                q.transform(&place);
            }
        }
    }
    (under, over)
}
/// All of a shape that is not in a text, in a box of `w` × `h`, turned those degrees.
pub fn alone(a: &Art, turn: f32, w: f32, h: f32) -> Vec<Command> {
    let (mut under, over) = draw(a, turn, w, h, &mut Kept::default());
    under.extend(over);
    under
}
fn dash(l: &Line) -> render::Dash {
    l.own_dash.map_or_else(|| render::Dash::preset(&l.dash), |(long, gap)| render::Dash::Own(long, gap))
}
fn cap(l: &Line) -> LineCap {
    match l.cap {
        Cap::Flat => LineCap::Flat,
        Cap::Round => LineCap::Round,
        Cap::Square => LineCap::Square,
    }
}
/// The shadow of a shape that will be turned afterwards.
fn fallen(a: &Art, e: &document::art::Effects, paths: &[geometry::GeomPath], turn: f32, place: &dyn Fn(Point) -> Point, made: &mut Made) -> Vec<Command> {
    let mut o = vec![];
    let filled = a.fill.is_some() || picture(a).is_some();
    let Some(s) = Shadow::read(&e.list, None, &e.theme, turn).filter(|_| filled || a.line.is_some()) else { return o };
    let mut paths = paths.to_vec();
    paths.iter_mut().flat_map(|p| &mut p.contours).flat_map(|c| &mut c.0).for_each(|p| *p = place(*p));
    let stroke = a.line.as_ref().map(|l| Stroke { thickness: l.thickness, color: l.color, alpha: l.alpha, dash: dash(l), cap: cap(l), join: l.join });
    s.draw(&paths, filled && paths.iter().any(|t| t.fill), stroke, turn, made, &mut o);
    o
}
/// The other effects of a shape. Its text, which goes between its fill and its line, has none.
fn shine(e: &document::art::Effects, turn: f32, mut shadow: Vec<Command>, under: &mut Vec<Command>, over: &mut Vec<Command>, made: &mut Made) {
    let f = Effects::read(&e.list, None, &e.theme);
    f.soften(0, made, &mut shadow);
    if f != Effects::default() && !(under.is_empty() && over.is_empty()) {
        let mut all: Vec<Command> = under.iter().chain(over.iter()).cloned().collect();
        let n = all.len();
        f.inner(0, made, &mut all);
        under.extend_from_slice(&all[n..]);
        if f.soft.is_some() {
            f.soften(0, made, &mut all);
            if all.len() == 1 {
                (*under, *over) = (all.clone(), vec![]);
            }
        }
        shadow.extend(f.glow_of(0, made, &all));
        let n = all.len();
        f.reflect(0, turn, made, &mut all);
        shadow.extend(all.drain(n..));
    }
    under.splice(0..0, shadow);
}

/// The pictures of the effects that were made for the last text that had any: they are the same while it is written.
static LAST: std::sync::Mutex<Option<Made>> = std::sync::Mutex::new(None);
/// Most bytes of them that wait for the next time.
const MOST_KEPT: usize = 8 << 20;
/// Pages full of effects that a text may have.
const PAGES: usize = 10;
/// Those pictures, only if something has effects.
#[derive(Default)]
pub(crate) struct Kept(Option<Made>);
impl Kept {
    fn get(&mut self) -> &mut Made {
        self.0.get_or_insert_with(|| LAST.lock().map(|mut l| l.take()).ok().flatten().unwrap_or_default().again().for_pages(PAGES))
    }
}
impl Drop for Kept {
    fn drop(&mut self) {
        if let (Some(m), Ok(mut l)) = (self.0.take().filter(|m| m.size() <= MOST_KEPT), LAST.lock()) {
            *l = Some(m);
        }
    }
}

/// The letters of a WordArt, bent along its warp, in a box of `w` × `h`; `None` if its warp is
/// not one that is known.
pub(crate) fn fontwork(a: &Art, w: f32, h: f32, f: &mut render::Fonts) -> Option<Vec<Command>> {
    let warp = a.warp.as_ref().filter(|x| render::fontwork::is_warp(&x.preset))?;
    let lines: Vec<Vec<render::fontwork::Run>> = warp
        .lines
        .iter()
        .map(|l| {
            l.iter()
                .map(|p| {
                    let face = f.find(&p.font, p.bold, p.italic);
                    render::fontwork::Run { shape: f.shape_text(&face, &p.text), size: p.size, style: 0 }
                })
                .collect()
        })
        .collect();
    let options = render::fontwork::Options { align: warp.align, ..Default::default() };
    let bent = render::fontwork::warp(f, &warp.preset, &warp.adj, w, h, &lines, options)?;
    let place = placed(a.rotation, a.flip, w, h);
    let stroke = a.line.as_ref().map(|l| Stroke { thickness: l.thickness, color: l.color, alpha: l.alpha, dash: render::Dash::Solid, cap: Default::default(), join: l.join });
    let fill = a.fill.as_ref().map(|x| paint(x, w, h));
    let mut o = vec![];
    if let Some(s) = &warp.shadow {
        for (_, c) in &bent.letters {
            let mut q = Figure { contours: c.clone(), fill: Some(Paint::Solid(s.color, s.alpha)), stroke: None };
            q.transform(&|p| place((p.0 + s.dx, p.1 + s.dy)));
            o.push(Command::Figure(q.into()));
        }
    }
    for (_, c) in &bent.letters {
        let mut q = Figure { contours: c.clone(), fill: fill.clone(), stroke };
        q.transform(&place);
        o.push(Command::Figure(q.into()));
    }
    Some(o)
}

pub(crate) fn paint(f: &Fill, w: f32, h: f32) -> Paint {
    match f {
        Fill::Solid(c, a) => Paint::Solid(*c, *a),
        Fill::Gradient { stops, radial: true, .. } => Paint::Radial { center: (w / 2., h / 2.), radio: w.hypot(h) / 2., stops: stops.clone() },
        Fill::Gradient { stops, angle, .. } => {
            let (s, c) = angle.to_radians().sin_cos();
            let half = (w * c.abs() + h * s.abs()) / 2.;
            Paint::Linear { a: (w / 2. - c * half, h / 2. - s * half), b: (w / 2. + c * half, h / 2. + s * half), stops: stops.clone() }
        }
        Fill::Rayed { stops, from, square: true } => Paint::Rectangular { m: [w, 0., 0., h, 0., 0.], focus: *from, stops: stops.clone() },
        Fill::Rayed { stops, from: [l, t, r, b], .. } => {
            let (x, y) = (w * (l + r) / 2., h * (t + b) / 2.);
            Paint::Radial { center: (x, y), radio: x.max(w - x).hypot(y.max(h - y)).max(1.), stops: stops.clone() }
        }
        // What is seen of it from far, where it cannot be repeated.
        Fill::Pattern(_, _, back) => Paint::Solid(*back, 1.),
        Fill::Picture(d, how) => {
            let num = |k: &[&str], a: &str| how.as_ref().and_then(|f| f.path(k)?.num::<f32>(a)).filter(|v| v.is_finite()).map(|v| v / 100_000.);
            // The room left at each side: a picture that is there only once.
            let [l, t, r, b] = ["l", "t", "r", "b"].map(|k| num(&["stretch", "fillRect"], k).unwrap_or(0.).clamp(-100., 0.99));
            let m = [w * (1. - l - r).max(0.001), 0., 0., h * (1. - t - b).max(0.001), w * l, h * t];
            let alpha = num(&["blip", "alphaModFix"], "amt").unwrap_or(1.).clamp(0., 1.);
            let clip = ooxml::picture::some_seen(["l", "t", "r", "b"].map(|k| num(&["srcRect"], k).unwrap_or(0.).clamp(0., 0.95)));
            Paint::Image { data: d.clone(), clip, m, alpha, look: Default::default() }
        }
    }
}
/// What is seen from `from` to `from + h` of the gradient behind a paragraph whose box is `w` × `whole`.
pub fn shade(g: &ooxml::shade::Gradient, [x, y, w, h]: [f32; 4], from: f32, whole: f32) -> Command {
    use ooxml::shade::Kind;
    let stops = g.stops.iter().map(|s| (s.0, s.1, 1.)).collect();
    let fill = match g.kind {
        Kind::Linear(angle) => paint(&Fill::Gradient { stops, angle, radial: false }, w, whole),
        Kind::Round(cx, cy) | Kind::Square(cx, cy) => Paint::Radial { center: (w * cx, whole * cy), radio: w.hypot(whole) / 2., stops },
    };
    let mut q = Figure { contours: vec![(vec![(0., from), (w, from), (w, from + h), (0., from + h)], true)], fill: Some(fill), stroke: None };
    q.transform(&|p| (p.0 + x, p.1 + y - from));
    Command::Figure(q.into())
}
/// The same, with a picture that is to be repeated as many times as it takes.
fn repeated(f: &Fill, w: f32, h: f32) -> Paint {
    let one = paint(f, w, h);
    match f {
        Fill::Pattern(name, front, back) => render::pattern::picture_of_any(name, *front, Some(*back)).and_then(|data| {
            let one = Paint::Image { data, clip: [0.; 4], m: [1., 0., 0., 1., 0., 0.], alpha: 1., look: Default::default() };
            render::tiles::tiles(&ooxml::xml::Node::read(render::pattern::TILE.as_bytes()).ok()?, &one, [0., 0., w, h])
        }),
        Fill::Picture(_, Some(how)) => how.child("tile").and_then(|t| render::tiles::tiles(t, &one, [0., 0., w, h])),
        _ => None,
    }
    .unwrap_or(one)
}

/// An arrowhead on the first point of a line.
fn head(p: &[Point], e: Head, l: &Line) -> Option<Command> {
    let a = *p.first()?;
    let b = p.iter().find(|q| (q.0 - a.0).hypot(q.1 - a.1) > 0.5)?;
    let d = (b.0 - a.0).hypot(b.1 - a.1);
    let (ux, uy) = ((b.0 - a.0) / d, (b.1 - a.1) / d);
    let unit = l.thickness.max(ooxml::shapes::LEAST_HEADED);
    let (len, width) = (e.length * unit, e.width * unit / 2.);
    let at = |d: f32, n: f32| (a.0 + ux * d - uy * n, a.1 + uy * d + ux * n);
    // It sticks out a little to cover the square end of the line.
    let s = -l.thickness * 0.6;
    let points = match e.shape {
        HeadShape::Oval => (0..16).map(|i| (i as f32 / 16. * std::f32::consts::TAU).sin_cos()).map(|(s, c)| at(c * len / 2., s * width)).collect(),
        HeadShape::Diamond => vec![at(-len / 2., 0.), at(0., width), at(len / 2., 0.), at(0., -width)],
        HeadShape::Stealth => vec![at(s, 0.), at(len, width), at(len * 0.6, 0.), at(len, -width)],
        HeadShape::Triangle => vec![at(s, 0.), at(len, width), at(len, -width)],
    };
    Some(Command::Figure(Figure { contours: vec![(points, true)], fill: Some(Paint::Solid(l.color, l.alpha)), stroke: None }.into()))
}
