//! Shadows, glow, soft edges, inner shadows and reflections of what a shape draws. But for the
//! sharpest shadows they are pictures made from it: made once, with few pixels, and kept while the
//! shape stays the same, so that moving it or painting it again costs nothing.
use crate::geometry::GeomPath;
use crate::Stroke;
use ooxml::theme::{Color, Theme};
use ooxml::xml::Node;
use crate::figure::{Figure, Paint};
use crate::{canvas::Painter, Command};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

const EMU: f32 = 12_700.;
/// Most pixels of a glow, which is all blur, and of a shape with soft edges.
const GLOW: f32 = 400_000.;
const SOFT: f32 = 1_500_000.;
/// Pixels all those of one slide may add up to; shapes past it are drawn without.
const SLIDE: usize = 12_000_000;
/// Square points their pictures may cover on a slide, counting those used again: about sixty
/// whole slides, one over another.
const COVER: f32 = 30_000_000.;
/// Bytes kept from one drawing to the next.
const KEPT: usize = 32 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Effects {
    /// Colour, opacity and how far it gets, in points.
    pub glow: Option<(Color, f32, f32)>,
    /// How wide the faded edge is.
    pub soft: Option<f32>,
    pub inner: Option<Inner>,
    /// The light and the dark side of an edge that stands out.
    pub bevel: Option<Bevel>,
    pub mirror: Option<Mirror>,
}
/// A shadow of the edge of the shape on itself. Lengths in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inner {
    color: Color,
    opacity: f32,
    blur: f32,
    by: (f32, f32),
}
/// How wide it is, how far each side falls, away from the light, and the opacity of the light one and of the dark one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bevel {
    pub wide: f32,
    pub by: (f32, f32),
    pub opacity: [f32; 2],
}
/// What the shape leaves on the floor: opacity and place, as a part of its height, where it starts
/// and where it ends fading, how tall it is, and how far it falls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mirror {
    from: (f32, f32),
    until: (f32, f32),
    tall: f32,
    by: (f32, f32),
    turns: bool,
}
#[derive(Clone, Copy, Debug)]
enum Kind {
    Glow(Color, f32),
    /// The shadow of a shape: its colour and opacity.
    Shade(Color, f32),
    Soft,
    Inner(Inner),
    Bevel(Bevel),
    Mirror(Mirror),
}
impl Kind {
    fn hash(&self, s: &mut DefaultHasher) {
        std::mem::discriminant(self).hash(s);
        match self {
            Kind::Glow(c, a) | Kind::Shade(c, a) => (c, a.to_bits()).hash(s),
            Kind::Soft => {}
            Kind::Inner(i) => (i.color, [i.opacity, i.by.0, i.by.1].map(f32::to_bits)).hash(s),
            Kind::Bevel(b) => [b.by.0, b.by.1, b.opacity[0], b.opacity[1]].map(f32::to_bits).hash(s),
            // How tall it is and where it falls change its place, not its pixels.
            Kind::Mirror(m) => [m.from.0, m.from.1, m.until.0, m.until.1].map(f32::to_bits).hash(s),
        }
    }
}
struct One {
    png: Arc<Vec<u8>>,
    /// Its place from the corner of what it was made from: left, top, width and height.
    at: [f32; 4],
    /// The pictures it was made from, told apart by where they are in memory.
    _from: Vec<Arc<Vec<u8>>>,
}
/// Those already made, by what they were made from.
#[derive(Default)]
pub struct Made {
    v: HashMap<u64, Option<One>>,
    size: usize,
    /// Pixels made for the slide being drawn.
    spent: usize,
    /// What the pictures already placed on it cover.
    cover: f32,
    /// How many slides it may take as much as, besides one.
    more: usize,
}

/// Most figures a soft edge is made of.
const LAYERS: usize = 6;

/// The outer shadow of a shape. Lengths in points; the angle, clockwise from the right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub color: Color,
    /// From 0 to 1.
    pub opacity: f32,
    pub blur: f32,
    pub distance: f32,
    pub angle: f32,
}
impl Default for Shadow {
    fn default() -> Self {
        Shadow { color: 0, opacity: 0.4, blur: 4., distance: 3., angle: 45. }
    }
}
impl Shadow {
    /// The outer one of a list of effects, in a shape turned `rotation` degrees.
    pub fn read(list: &Node, ph: Option<Color>, t: &Theme, rotation: f32) -> Option<Shadow> {
        let n = list.child("outerShdw")?;
        let (color, alpha) = t.color_alpha(n, ph)?;
        let length = |k: &str| n.num::<f32>(k).filter(|v| v.is_finite()).map_or(0., |v| (v / EMU).clamp(0., 1000.));
        let angle = n.num::<f32>("dir").filter(|v| v.is_finite()).map_or(0., |v| v / 60_000.);
        // It turns with the shape unless it says otherwise.
        let turn = if matches!(n.attr("rotWithShape"), None) || on(n.attr("rotWithShape")) { rotation } else { 0. };
        Some(Shadow { color, opacity: alpha as f32, blur: length("blurRad"), distance: length("dist"), angle: (angle + turn).rem_euclid(360.) })
    }
    /// How far it falls, in a shape that will be turned `rotation` degrees after being drawn.
    pub fn offset(&self, rotation: f32) -> (f32, f32) {
        let (s, c) = (self.angle - rotation).to_radians().sin_cos();
        (self.distance * c, self.distance * s)
    }
    /// Draws it for these outlines, filled or only stroked.
    pub fn draw(&self, v: &[GeomPath], filled: bool, stroke: Option<Stroke>, rotation: f32, made: &mut Made, o: &mut Vec<Command>) {
        if self.opacity <= 0. {
            return;
        }
        let paths: Vec<_> = v.iter().filter(|t| if filled { t.fill } else { t.line }).flat_map(|t| t.contours.iter()).collect();
        let points = || paths.iter().flat_map(|c| &c.0);
        let (x0, y0, x1, y1) = points().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |m, p| (m.0.min(p.0), m.1.min(p.1), m.2.max(p.0), m.3.max(p.1)));
        if x0 > x1 {
            return;
        }
        let (cx, cy, w, h) = ((x0 + x1) / 2., (y0 + y1) / 2., x1 - x0, y1 - y0);
        let (dx, dy) = self.offset(rotation);
        // A wide edge would show its layers, one inside another: a picture of it, blurred.
        if self.blur > 0.7 * LAYERS as f32 {
            let contours = paths.iter().map(|(p, closed)| (p.iter().map(|p| (p.0 + dx, p.1 + dy)).collect(), *closed)).collect();
            let stroke = stroke.map(|s| Stroke { color: self.color, alpha: 1., ..s });
            let whole = [Command::Figure(Box::new(Figure { contours, fill: filled.then_some(Paint::Solid(self.color, 1.)), stroke }))];
            if let Some(c) = made.shade(&whole, self.color, self.opacity, self.blur) {
                o.push(c);
                return;
            }
        }
        let n = if self.blur < 0.5 { 1 } else { ((self.blur / 0.7).ceil() as usize).clamp(2, LAYERS) };
        // Layers on top of each other add up to the opacity in the middle.
        let alpha = 1. - (1. - self.opacity.min(0.999)).powf(1. / n as f32);
        for k in 0..n {
            let soft = if n == 1 { 0. } else { self.blur * (0.5 - k as f32 / (n - 1) as f32) };
            // The border of a filled shape makes its shadow wider too.
            let grow = soft + if filled { stroke.as_ref().map_or(0., |s| s.thickness / 2.) } else { 0. };
            let scale = |side: f32| if side > 0.1 { ((side + 2. * grow) / side).max(0.) } else { 1. };
            let (ex, ey) = if filled { (scale(w), scale(h)) } else { (1., 1.) };
            let contours = paths.iter().map(|(p, closed)| (p.iter().map(|p| (cx + (p.0 - cx) * ex + dx, cy + (p.1 - cy) * ey + dy)).collect(), *closed)).collect();
            let stroke = if filled { None } else { stroke.map(|s| Stroke { thickness: (s.thickness + 2. * grow).max(0.2), color: self.color, alpha, ..s }) };
            o.push(Command::Figure(Box::new(Figure { contours, fill: filled.then_some(Paint::Solid(self.color, alpha)), stroke })));
        }
    }
}
fn on(s: Option<&str>) -> bool {
    matches!(s, Some("1" | "true" | "on"))
}
impl Effects {
    /// What a list of effects says, but for its outer shadow. `ph`: the colour of the style it comes from.
    pub fn read(l: &Node, ph: Option<Color>, t: &Theme) -> Effects {
        let radius = |n: &Node| n.num::<f32>("rad").map(|v| v / EMU).filter(|v| *v >= 0.5).map(|v| v.min(500.));
        let length = |n: &Node, k: &str| n.num::<f32>(k).filter(|v| v.is_finite()).map_or(0., |v| (v / EMU).clamp(0., 1000.));
        let fall = |n: &Node| {
            let (s, c) = (n.num::<f32>("dir").filter(|v| v.is_finite()).unwrap_or(0.) / 60_000.).to_radians().sin_cos();
            (length(n, "dist") * c, length(n, "dist") * s)
        };
        Effects {
            glow: l.child("glow").and_then(|g| {
                let (c, a) = t.color_alpha(g, ph)?;
                Some((c, a as f32, radius(g)?)).filter(|g| g.1 > 0.)
            }),
            soft: l.child("softEdge").and_then(radius),
            inner: l.child("innerShdw").and_then(|n| {
                let (color, a) = t.color_alpha(n, ph)?;
                Some(Inner { color, opacity: a as f32, blur: length(n, "blurRad"), by: fall(n) }).filter(|i| i.opacity > 0. && (i.blur >= 0.5 || i.by.0.hypot(i.by.1) >= 0.5))
            }),
            mirror: l.child("reflection").and_then(|n| {
                let part = |k: &str, d: f32| n.num::<f32>(k).filter(|v| v.is_finite()).map_or(d, |v| (v / 100_000.).clamp(0., 1.));
                // Only those upside down, which are those that PowerPoint offers.
                let tall = -n.num::<f32>("sy").filter(|v| v.is_finite())? / 100_000.;
                let m = Mirror { from: (part("stA", 1.), part("stPos", 0.)), until: (part("endA", 0.), part("endPos", 1.)), tall: tall.min(5.), by: fall(n), turns: on(n.attr("rotWithShape").or(Some("1"))) };
                Some(m).filter(|m| m.tall > 0.01 && m.from.0.max(m.until.0) > 0.)
            }),
            bevel: None,
        }
    }
    /// The glow of what is drawn from `begin` on, to go under it.
    pub fn glow_of(&self, begin: usize, made: &mut Made, o: &[Command]) -> Option<Command> {
        let (color, alpha, radius) = self.glow?;
        made.picture(&o[begin..], radius, Kind::Glow(color, alpha))
    }
    /// What is drawn from `begin` on, with its edge faded.
    pub fn soften(&self, begin: usize, made: &mut Made, o: &mut Vec<Command>) {
        let Some(radius) = self.soft else { return };
        if let Some(c) = made.picture(&o[begin..], radius, Kind::Soft) {
            o.truncate(begin);
            o.push(c);
        }
    }
    /// The inner shadow of what is drawn from `begin` on, over it.
    pub fn inner(&self, begin: usize, made: &mut Made, o: &mut Vec<Command>) {
        let bevel = self.bevel.and_then(|b| made.picture(&o[begin..], b.wide, Kind::Bevel(b)));
        let inner = self.inner.and_then(|i| made.picture(&o[begin..], i.blur, Kind::Inner(i)));
        o.extend(bevel.into_iter().chain(inner));
    }
    /// The reflection of what is drawn from `begin` on, for a shape turned `rotation` degrees
    /// afterwards. One that stays level while its shape turns is not drawn.
    pub fn reflect(&self, begin: usize, rotation: f32, made: &mut Made, o: &mut Vec<Command>) {
        let Some(m) = self.mirror.filter(|m| rotation == 0. || m.turns) else { return };
        o.extend(made.picture(&o[begin..], 0., Kind::Mirror(m)));
    }
}
impl Made {
    /// To draw another slide.
    pub fn again(self) -> Made {
        Made { spent: 0, cover: 0., ..self }
    }
    /// For so many pages together, and not for one.
    pub fn for_pages(self, n: usize) -> Made {
        Made { more: n.clamp(1, 20) - 1, ..self }
    }
    /// The bytes of its pictures.
    pub fn size(&self) -> usize {
        self.size
    }
    /// Some orders, where a shadow falls, as that shadow.
    pub fn shade(&mut self, cmds: &[Command], color: Color, opacity: f32, blur: f32) -> Option<Command> {
        self.picture(cmds, blur, Kind::Shade(color, opacity))
    }
    /// The glow of some orders, or the orders themselves with soft edges.
    fn picture(&mut self, cmds: &[Command], radius: f32, kind: Kind) -> Option<Command> {
        let b = crate::sprite::bounds(cmds)?;
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        // A shape narrower than its two edges would be all edge.
        let radius = if matches!(kind, Kind::Soft) { radius.min(w.min(h) / 2.) } else { radius };
        if radius < 0.5 && matches!(kind, Kind::Soft | Kind::Glow(..)) || !(w > 0. && h > 0. && w < 20_000. && h < 20_000.) {
            return None;
        }
        let margin = if matches!(kind, Kind::Glow(..) | Kind::Shade(..)) { 2. * radius } else { 0. };
        let cover = (w + margin) * (h + margin);
        if self.cover + cover > COVER * (self.more + 1) as f32 {
            return None;
        }
        let mut from = vec![];
        let k = key(cmds, (b[0], b[1]), radius, kind, &mut from);
        if !self.v.contains_key(&k) {
            let (one, spent) = make(cmds, b, radius, kind, (SLIDE * (self.more + 1)).saturating_sub(self.spent));
            self.spent += spent;
            if spent == 0 {
                return None;
            }
            let size = one.as_ref().map_or(0, |o| o.0.len());
            if self.size + size > KEPT || self.v.len() > 2000 {
                *self = Made { spent: self.spent, cover: self.cover, more: self.more, ..Made::default() };
            }
            self.size += size;
            self.v.insert(k, one.map(|(png, at)| One { png: Arc::new(png), at, _from: from }));
        }
        let one = self.v.get(&k)?.as_ref()?;
        self.cover += cover;
        let [x, y, w, h] = one.at;
        let (x, mut y, mut h) = (x + b[0], y + b[1], h);
        let mut x = x;
        if let Kind::Mirror(m) = kind {
            // From the foot of the shape down.
            (x, y) = (x + m.by.0, b[3] + (y - b[1]) * m.tall + m.by.1);
            h *= m.tall;
        }
        Some(Command::Figure(Box::new(Figure {
            contours: vec![(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true)],
            fill: Some(Paint::Image { data: one.png.clone(), clip: [0.; 4], m: [w, 0., 0., h, x, y], alpha: 1., look: Default::default() }),
            stroke: None,
        })))
    }
}

/// What tells apart the pictures of two shapes, wherever they are on the slide.
fn key(cmds: &[Command], o: (f32, f32), radius: f32, kind: Kind, from: &mut Vec<Arc<Vec<u8>>>) -> u64 {
    let s = &mut DefaultHasher::new();
    // Thousandths of a point: the same shape elsewhere does not measure exactly the same.
    let len = |s: &mut DefaultHasher, v: f32| ((v as f64 * 500.).round() as i64).hash(s);
    let at = |s: &mut DefaultHasher, x: f32, y: f32| {
        len(s, x - o.0);
        len(s, y - o.1);
    };
    len(s, radius);
    kind.hash(s);
    let mut picture = |s: &mut DefaultHasher, d: &Arc<Vec<u8>>, clip: &[f32; 4]| {
        (Arc::as_ptr(d) as usize, d.len(), clip.map(f32::to_bits)).hash(s);
        from.push(d.clone());
    };
    for c in cmds {
        std::mem::discriminant(c).hash(s);
        match c {
            Command::Rect { x, y, w, h, color } => {
                at(s, *x, *y);
                (len(s, *w), len(s, *h));
                color.hash(s);
            }
            Command::Overlay { x, y, w, h, color, alpha } => {
                at(s, *x, *y);
                (len(s, *w), len(s, *h));
                (color, alpha.to_bits()).hash(s);
            }
            Command::Line { x0, y0, x1, y1, thickness, color, dash } => {
                at(s, *x0, *y0);
                at(s, *x1, *y1);
                len(s, *thickness);
                (color, format!("{dash:?}")).hash(s);
            }
            Command::Polygon { points, color } => {
                points.iter().for_each(|p| at(s, p.0, p.1));
                (points.len(), color).hash(s);
            }
            Command::Text { x, y, size, color, shape, rotation } => {
                at(s, *x, *y);
                len(s, *size);
                (color, &shape.text, rotation.to_bits(), shape.width.to_bits()).hash(s);
                shape.faces.iter().for_each(|f| f.key.hash(s));
            }
            Command::Image { x, y, w, h, data, clip } => {
                at(s, *x, *y);
                (len(s, *w), len(s, *h));
                picture(s, data, clip);
            }
            Command::Figure(f) => {
                for (v, closed) in &f.contours {
                    v.iter().for_each(|p| at(s, p.0, p.1));
                    (v.len(), closed).hash(s);
                }
                match &f.fill {
                    None => {}
                    Some(Paint::Solid(c, a)) => (c, a.to_bits()).hash(s),
                    Some(Paint::Linear { a, b, .. }) => {
                        at(s, a.0, a.1);
                        at(s, b.0, b.1);
                    }
                    Some(Paint::Radial { center, radio, .. }) => {
                        at(s, center.0, center.1);
                        len(s, *radio);
                    }
                    Some(Paint::Oval { m, .. }) => {
                        m[..4].iter().for_each(|v| len(s, *v));
                        at(s, m[4], m[5]);
                    }
                    Some(Paint::Rectangular { m, focus, .. }) => {
                        m[..4].iter().for_each(|v| len(s, *v));
                        at(s, m[4], m[5]);
                        focus.map(f32::to_bits).hash(s);
                    }
                    Some(Paint::Tiled(t)) => {
                        t.m[..4].iter().for_each(|v| len(s, *v));
                        at(s, t.m[4], t.m[5]);
                        (t.alpha.to_bits(), t.look, t.count, t.flips).hash(s);
                        picture(s, &t.data, &t.clip);
                    }
                    Some(Paint::Image { data, clip, m, alpha, look }) => {
                        m[..4].iter().for_each(|v| len(s, *v));
                        at(s, m[4], m[5]);
                        (alpha.to_bits(), look).hash(s);
                        picture(s, data, clip);
                    }
                }
                for g in f.fill.iter().filter_map(|f| f.stops()).flatten() {
                    (g.0.to_bits(), g.1, g.2.to_bits()).hash(s);
                }
                f.stroke.map(|t| (len(s, t.thickness), t.color, t.alpha.to_bits(), t.cap, t.join, format!("{:?}", t.dash))).hash(s);
            }
            Command::Clip { x, y, w, h } => {
                at(s, *x, *y);
                (len(s, *w), len(s, *h));
            }
            Command::EndClip | Command::ScreenOnly(_) => {}
        }
    }
    s.finish()
}

/// Its PNG and its place from the corner of `b`, and the pixels it took: none if there were not
/// `left` for it.
#[allow(clippy::type_complexity)]
fn make(cmds: &[Command], b: [f32; 4], radius: f32, kind: Kind, left: usize) -> (Option<(Vec<u8>, [f32; 4])>, usize) {
    let glow = matches!(kind, Kind::Glow(..) | Kind::Shade(..));
    let margin = if glow { radius + 1. } else { 0. };
    let (w, h) = (b[2] - b[0] + 2. * margin, b[3] - b[1] + 2. * margin);
    let (most, dense) = if glow { (GLOW, (crate::blur::SPREAD / radius).min(2.)) } else { (SOFT, 2.) };
    let scale = dense.min((most / (w * h).max(1.)).sqrt());
    // One more pixel on each side, always empty: that is where the edge starts.
    let (pw, ph) = ((w * scale).ceil() as usize + 2, (h * scale).ceil() as usize + 2);
    let n = pw * ph;
    if n > left || n > 4 * most as usize {
        return (None, 0);
    }
    let (dx, dy) = (1. + (margin - b[0]) * scale, 1. + (margin - b[1]) * scale);
    let Some(s) = crate::sprite::sprite(&mut Painter::default(), cmds, scale, dx, dy, [1, 1, pw as i32 - 1, ph as i32 - 1]) else { return (None, n) };
    let mut px = vec![0u32; n];
    for (k, row) in s.px.chunks(s.w.max(1)).enumerate() {
        let i = (s.y as usize + k) * pw + s.x as usize;
        px[i..i + row.len()].copy_from_slice(row);
    }
    let out = match kind {
        Kind::Glow(c, a) => crate::blur::glow(&px, pw, ph, radius * scale, c, a),
        Kind::Shade(c, a) => crate::blur::shade(&px, pw, ph, radius * scale, c, a),
        Kind::Soft => crate::blur::soft(&px, pw, ph, radius * scale),
        Kind::Inner(i) => crate::blur::inner(&px, pw, ph, radius * scale, (i.by.0 * scale, i.by.1 * scale), i.color, i.opacity),
        Kind::Bevel(b) => crate::blur::bevel(&px, pw, ph, radius * scale, (b.by.0 * scale, b.by.1 * scale), b.opacity),
        Kind::Mirror(m) => crate::blur::mirrored(&px, pw, ph, |k| {
            let (a, b) = (m.from, m.until);
            if k <= a.1 { a.0 } else if k >= b.1 { b.0 } else { a.0 + (b.0 - a.0) * (k - a.1) / (b.1 - a.1) }
        }),
    };
    let png = crate::image_write::fast_png(&out, pw as u32, ph as u32);
    (png.map(|p| (p, [-margin - 1. / scale, -margin - 1. / scale, pw as f32 / scale, ph as f32 / scale])), n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Vec<Command> {
        vec![Command::Rect { x, y, w, h, color: 0x2060C0 }]
    }
    fn pixels(c: &Command) -> ([f32; 6], image_of::Rgba) {
        let Command::Figure(f) = c else { panic!("{c:?}") };
        let Some(Paint::Image { data, m, .. }) = &f.fill else { panic!("{f:?}") };
        (*m, image_of::read(data))
    }
    pub mod image_of {
        pub type Rgba = (usize, usize, Vec<u32>);
        /// Drawn over black and over white, as the screen does.
        pub fn read(d: &std::sync::Arc<Vec<u8>>) -> Rgba {
            let (w, h, _) = crate::canvas::image_size(d).unwrap();
            let c = [crate::Command::Image { x: 0., y: 0., w: w as f32, h: h as f32, data: d.clone(), clip: [0.; 4] }];
            let s = crate::sprite::sprite(&mut Default::default(), &c, 1., 0., 0., [0, 0, w as i32, h as i32]).unwrap();
            (s.w, s.h, s.px)
        }
    }

    #[test]
    fn a_glow_fades_outwards_and_a_soft_edge_inwards() {
        let mut made = Made::default();
        let c = made.picture(&rect(100., 50., 200., 100.), 10., Kind::Glow(0xFF0000, 1.)).unwrap();
        let (m, (w, h, px)) = pixels(&c);
        // It gets its radius past the shape on each side.
        assert!((m[4] - 88.).abs() < 3. && (m[0] - 224.).abs() < 6., "{m:?}");
        let a = |x: f32, y: f32| px[((y - m[5]) / m[3] * h as f32) as usize * w + ((x - m[4]) / m[0] * w as f32) as usize] >> 24;
        assert!(a(200., 100.) > 250 && a(97., 100.) > 120 && a(97., 100.) > a(94., 100.) && a(94., 100.) > a(91., 100.) && a(89., 100.) < 30, "{:?}", [a(97., 100.), a(94., 100.), a(91., 100.), a(89., 100.)]);

        let c = made.picture(&rect(100., 50., 200., 100.), 10., Kind::Soft).unwrap();
        let (m, (w, h, px)) = pixels(&c);
        let at = |x: f32, y: f32| px[((y - m[5]) / m[3] * h as f32) as usize * w + ((x - m[4]) / m[0] * w as f32) as usize];
        let a = |x: f32, y: f32| at(x, y) >> 24;
        assert!(a(200., 100.) == 255 && at(200., 100.) & 0xFFFFFF == 0x2060C0);
        assert!(a(100.6, 100.) < 30 && a(105., 100.) > 60 && a(105., 100.) < 200 && a(111., 100.) > 240, "{:?}", [a(100.6, 100.), a(105., 100.), a(111., 100.)]);
    }
    #[test]
    fn an_inner_shadow_darkens_one_side_and_a_reflection_fades_downwards() {
        let mut made = Made::default();
        let shape = rect(100., 50., 200., 100.);
        let at = |c: &Command, x: f32, y: f32| {
            let (m, (w, h, px)) = pixels(c);
            px[((y - m[5]) / m[3] * h as f32) as usize * w + ((x - m[4]) / m[0] * w as f32) as usize]
        };
        // Towards the lower right: it is seen above and on the left.
        let i = Inner { color: 0x102030, opacity: 0.5, blur: 6., by: (8., 8.) };
        let c = made.picture(&shape, i.blur, Kind::Inner(i)).unwrap();
        let a = |x: f32, y: f32| at(&c, x, y) >> 24;
        assert!(a(200., 53.).abs_diff(127) < 4 && a(103., 100.).abs_diff(127) < 4, "{} {}", a(200., 53.), a(103., 100.));
        assert!(a(200., 100.) == 0 && a(297., 100.) == 0 && a(200., 147.) == 0);
        assert!(a(200., 58.) > 30 && a(200., 58.) < 100, "{}", a(200., 58.));

        let two = [shape, rect(100., 140., 200., 10.).into_iter().map(|_| Command::Rect { x: 100., y: 140., w: 200., h: 10., color: 0xFF0000 }).collect()].concat();
        let m = Mirror { from: (0.5, 0.), until: (0., 0.8), tall: 1., by: (0., 4.), turns: false };
        let c = made.picture(&two, 0., Kind::Mirror(m)).unwrap();
        let p = |y: f32| at(&c, 200., y);
        // The foot of the shape comes first, in its colour.
        assert!((p(158.) >> 16 & 255) > 2 * (p(158.) & 255).max(20));
        let v = [158., 180., 220., 240.].map(|y| p(y) >> 24);
        assert!(v[0] > 110 && v[0] > v[1] && v[1] > v[2] && v[2] > 0 && v[3] == 0, "{v:?}");
        // Lengths out of all measure draw nothing or little, and never hang.
        for by in [(1e9, -1e9), (f32::NAN, 0.)] {
            made.picture(&two, 1000., Kind::Inner(Inner { by, blur: 1000., ..i }));
        }
    }
    #[test]
    fn they_are_made_once_and_never_too_big() {
        let mut made = Made::default();
        let get = |made: &mut Made, c: &[Command]| match made.picture(c, 12., Kind::Soft) {
            Some(Command::Figure(f)) => match f.fill {
                Some(Paint::Image { data, .. }) => Some(data),
                _ => None,
            },
            _ => None,
        };
        let a = get(&mut made, &rect(10., 10., 300., 200.)).unwrap();
        let spent = made.spent;
        // Somewhere else it is the same picture.
        let b = get(&mut made, &rect(33.3, 71.7, 300., 200.)).unwrap();
        assert!(Arc::ptr_eq(&a, &b) && made.spent == spent);
        assert!(!Arc::ptr_eq(&a, &get(&mut made, &rect(10., 10., 301., 200.)).unwrap()));
        // As big as a poster, no more pixels.
        let before = made.spent;
        assert!(get(&mut made, &rect(0., 0., 3000., 4000.)).is_some());
        assert!(made.spent - before < 1_600_000);
        for i in 0..40 {
            get(&mut made, &rect(0., 0., 3000. + i as f32, 4000.));
        }
        assert!(made.spent <= SLIDE);
        // The same one thousands of times: made once, but painting it costs too.
        let mut made = Made::default();
        let placed = (0..4000).filter(|i| get(&mut made, &rect(*i as f32, 0., 960., 540.)).is_some()).count();
        assert!((50..70).contains(&placed), "{placed}");
        made = made.again();
        assert!(get(&mut made, &rect(0., 0., 960., 540.)).is_some());
        // Nothing to draw, a line and places out of any page.
        assert!(get(&mut made, &[]).is_none() && get(&mut made, &rect(0., 0., 300., 0.)).is_none() && get(&mut made, &rect(0., 0., 1e9, 1e9)).is_none() && get(&mut made, &rect(f32::NAN, 0., 10., 10.)).is_none());
    }
}
