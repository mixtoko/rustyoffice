//! Glow and soft edges. Both are pictures made from what the shape draws: made once, with few
//! pixels, and kept while the shape stays the same, so that moving it or painting it again costs
//! nothing.
use crate::{Batch, Slide};
use ooxml::theme::Color;
use ooxml::xml::Node;
use render::figure::{Figure, Paint};
use render::{canvas::Painter, Command};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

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
/// Pixels a blur spreads: with more, it is made smaller first.
const SPREAD: f32 = 8.;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Effects {
    /// Colour, opacity and how far it gets, in points.
    pub glow: Option<(Color, f32, f32)>,
    /// How wide the faded edge is.
    pub soft: Option<f32>,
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
pub(crate) struct Made {
    v: HashMap<u64, Option<One>>,
    size: usize,
    /// Pixels made for the slide being drawn.
    spent: usize,
    /// What the pictures already placed on it cover.
    cover: f32,
}

impl Slide<'_, '_> {
    /// The list of effects of a shape: its own, inherited or from its style, with its colour.
    pub(crate) fn effect_list<'n>(&'n self, sp: &[&'n Node], s: &Node) -> Option<(&'n Node, Option<Color>)> {
        if let Some(l) = sp.iter().find_map(|p| p.child("effectLst").or(p.child("effectDag"))) {
            return Some((l, None));
        }
        let r = s.path(&["style", "effectRef"])?;
        let i = r.num::<usize>("idx").filter(|i| *i > 0)?;
        Some((self.format("effectStyleLst", i - 1)?.child("effectLst")?, self.theme.color_dml(r)))
    }
    pub(crate) fn effects(&self, sp: &[&Node], s: &Node) -> Effects {
        let Some((l, ph)) = self.effect_list(sp, s) else { return Effects::default() };
        let radius = |n: &Node| n.num::<f32>("rad").map(|v| v / crate::EMU).filter(|v| *v >= 0.5).map(|v| v.min(500.));
        Effects {
            glow: l.child("glow").and_then(|g| {
                let (c, a) = self.theme.color_alpha(g, ph)?;
                Some((c, a as f32, radius(g)?)).filter(|g| g.1 > 0.)
            }),
            soft: l.child("softEdge").and_then(radius),
        }
    }
}
impl Effects {
    /// Puts the glow of what is drawn from `begin` on under it.
    pub(crate) fn glow(&self, begin: usize, made: &mut Made, o: &mut Batch) {
        let Some((color, alpha, radius)) = self.glow else { return };
        let Some(c) = made.picture(&o.cmds[begin..], radius, Some((color, alpha))) else { return };
        o.cmds.insert(begin, c);
        for m in &mut o.para_marks {
            if m.1 .0 >= begin {
                m.1 = (m.1 .0 + 1, m.1 .1 + 1);
            }
        }
    }
    /// What is drawn from `begin` on, with its edge faded.
    pub(crate) fn soften(&self, begin: usize, made: &mut Made, o: &mut Vec<Command>) {
        let Some(radius) = self.soft else { return };
        if let Some(c) = made.picture(&o[begin..], radius, None) {
            o.truncate(begin);
            o.push(c);
        }
    }
}
impl Made {
    /// To draw another slide.
    pub(crate) fn again(self) -> Made {
        Made { spent: 0, cover: 0., ..self }
    }
    /// The glow of some orders, or the orders themselves with soft edges.
    fn picture(&mut self, cmds: &[Command], radius: f32, glow: Option<(Color, f32)>) -> Option<Command> {
        let b = render::sprite::bounds(cmds)?;
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        // A shape narrower than its two edges would be all edge.
        let radius = if glow.is_some() { radius } else { radius.min(w.min(h) / 2.) };
        if radius < 0.5 || !(w < 20_000. && h < 20_000.) {
            return None;
        }
        let margin = if glow.is_some() { 2. * radius } else { 0. };
        let cover = (w + margin) * (h + margin);
        if self.cover + cover > COVER {
            return None;
        }
        let mut from = vec![];
        let k = key(cmds, (b[0], b[1]), radius, glow, &mut from);
        if !self.v.contains_key(&k) {
            let (one, spent) = make(cmds, b, radius, glow, SLIDE.saturating_sub(self.spent));
            self.spent += spent;
            if spent == 0 {
                return None;
            }
            let size = one.as_ref().map_or(0, |o| o.0.len());
            if self.size + size > KEPT || self.v.len() > 2000 {
                *self = Made { spent: self.spent, cover: self.cover, ..Made::default() };
            }
            self.size += size;
            self.v.insert(k, one.map(|(png, at)| One { png: Arc::new(png), at, _from: from }));
        }
        let one = self.v.get(&k)?.as_ref()?;
        self.cover += cover;
        let [x, y, w, h] = one.at;
        let (x, y) = (x + b[0], y + b[1]);
        Some(Command::Figure(Box::new(Figure {
            contours: vec![(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true)],
            fill: Some(Paint::Image { data: one.png.clone(), clip: [0.; 4], m: [w, 0., 0., h, x, y], alpha: 1., look: Default::default() }),
            stroke: None,
        })))
    }
}

/// What tells apart the pictures of two shapes, wherever they are on the slide.
fn key(cmds: &[Command], o: (f32, f32), radius: f32, glow: Option<(Color, f32)>, from: &mut Vec<Arc<Vec<u8>>>) -> u64 {
    let s = &mut DefaultHasher::new();
    // Thousandths of a point: the same shape elsewhere does not measure exactly the same.
    let len = |s: &mut DefaultHasher, v: f32| ((v as f64 * 500.).round() as i64).hash(s);
    let at = |s: &mut DefaultHasher, x: f32, y: f32| {
        len(s, x - o.0);
        len(s, y - o.1);
    };
    len(s, radius);
    glow.map(|g| (g.0, g.1.to_bits())).hash(s);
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
                    Some(Paint::Rectangular { m, focus, .. }) => {
                        m[..4].iter().for_each(|v| len(s, *v));
                        at(s, m[4], m[5]);
                        focus.map(f32::to_bits).hash(s);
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
                f.stroke.map(|t| (len(s, t.thickness), t.color, t.alpha.to_bits(), format!("{:?}", t.dash))).hash(s);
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
fn make(cmds: &[Command], b: [f32; 4], radius: f32, glow: Option<(Color, f32)>, left: usize) -> (Option<(Vec<u8>, [f32; 4])>, usize) {
    let margin = if glow.is_some() { radius + 1. } else { 0. };
    let (w, h) = (b[2] - b[0] + 2. * margin, b[3] - b[1] + 2. * margin);
    let (most, dense) = if glow.is_some() { (GLOW, (SPREAD / radius).min(2.)) } else { (SOFT, 2.) };
    let scale = dense.min((most / (w * h).max(1.)).sqrt());
    // One more pixel on each side, always empty: that is where the edge starts.
    let (pw, ph) = ((w * scale).ceil() as usize + 2, (h * scale).ceil() as usize + 2);
    let n = pw * ph;
    if n > left || n > 4 * most as usize {
        return (None, 0);
    }
    let (dx, dy) = (1. + (margin - b[0]) * scale, 1. + (margin - b[1]) * scale);
    let Some(s) = render::sprite::sprite(&mut Painter::default(), cmds, scale, dx, dy, [1, 1, pw as i32 - 1, ph as i32 - 1]) else { return (None, n) };
    let mut px = vec![0u32; n];
    for (k, row) in s.px.chunks(s.w.max(1)).enumerate() {
        let i = (s.y as usize + k) * pw + s.x as usize;
        px[i..i + row.len()].copy_from_slice(row);
    }
    let alpha: Vec<u8> = px.iter().map(|p| (p >> 24) as u8).collect();
    let mut out = Vec::with_capacity(n * 4);
    match glow {
        Some((c, a)) => {
            let m = spread(alpha, pw, ph, radius * scale, true);
            out.extend(m.iter().flat_map(|m| [(c >> 16) as u8, (c >> 8) as u8, c as u8, (*m as f32 * a.clamp(0., 1.)).round() as u8]));
        }
        None => {
            // The mask changes slowly: made smaller, and read in between.
            let f = ((radius * scale / SPREAD).ceil() as usize).max(1);
            let (sw, sh) = (pw.div_ceil(f) + 2, ph.div_ceil(f) + 2);
            let mut sum = vec![0u32; sw * sh];
            for (i, a) in alpha.iter().enumerate() {
                sum[(i / pw / f + 1) * sw + i % pw / f + 1] += *a as u32;
            }
            let small = sum.iter().map(|v| (v / (f * f) as u32) as u8).collect();
            let m = spread(small, sw, sh, radius * scale / f as f32, false);
            for (i, p) in px.iter().enumerate() {
                let a = p >> 24;
                if a == 0 {
                    out.extend([0; 4]);
                    continue;
                }
                let place = |v: usize| {
                    let v = (v as f32 + 0.5) / f as f32 + 0.5;
                    (v as usize, v.fract())
                };
                let ((x, u), (y, v)) = (place(i % pw), place(i / pw));
                let get = |x: usize, y: usize| m[y.min(sh - 1) * sw + x.min(sw - 1)] as f32;
                let mask = (get(x, y) * (1. - u) + get(x + 1, y) * u) * (1. - v) + (get(x, y + 1) * (1. - u) + get(x + 1, y + 1) * u) * v;
                let c = |s: u32| ((p >> s & 255) * 255 / a).min(255) as u8;
                out.extend([c(16), c(8), c(0), (a as f32 * mask / 255.).round() as u8]);
            }
        }
    }
    let png = render::image_write::fast_png(&out, pw as u32, ph as u32);
    (png.map(|p| (p, [-margin - 1. / scale, -margin - 1. / scale, pw as f32 / scale, ph as f32 / scale])), n)
}

/// A mask that grows `r` pixels fading away, or that fades that much from its edge inwards.
fn spread(mut m: Vec<u8>, w: usize, h: usize, r: f32, grow: bool) -> Vec<u8> {
    // Half the way whole, and a blur as wide as the other half on both sides of there.
    let whole = (r / 2.).round() as usize;
    let blur = [(r / 4.).ceil() as usize, (r / 4.).floor() as usize];
    let mut o = vec![0; m.len()];
    // Rows, and what comes out turned, so that columns are rows the second time.
    for (w, h) in [(w, h), (h, w)] {
        for (y, row) in m.chunks(w).enumerate() {
            for x in 0..w {
                let near = &row[x.saturating_sub(whole)..(x + whole + 1).min(w)];
                o[x * h + y] = if grow { near.iter().max() } else { near.iter().min() }.copied().unwrap_or(0);
            }
        }
        std::mem::swap(&mut m, &mut o);
    }
    for b in blur.into_iter().filter(|b| *b > 0) {
        for (w, h) in [(w, h), (h, w)] {
            for (y, row) in m.chunks(w).enumerate() {
                let mut sum: u32 = row[..b.min(w)].iter().map(|v| *v as u32).sum();
                for x in 0..w {
                    sum += row.get(x + b).map_or(0, |v| *v as u32);
                    o[x * h + y] = (sum / (2 * b as u32 + 1)) as u8;
                    sum -= if x >= b { row[x - b] as u32 } else { 0 };
                }
            }
            std::mem::swap(&mut m, &mut o);
        }
    }
    m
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
    mod image_of {
        pub type Rgba = (usize, usize, Vec<u32>);
        /// Drawn over black and over white, as the screen does.
        pub fn read(d: &std::sync::Arc<Vec<u8>>) -> Rgba {
            let (w, h, _) = render::canvas::image_size(d).unwrap();
            let c = [render::Command::Image { x: 0., y: 0., w: w as f32, h: h as f32, data: d.clone(), clip: [0.; 4] }];
            let s = render::sprite::sprite(&mut Default::default(), &c, 1., 0., 0., [0, 0, w as i32, h as i32]).unwrap();
            (s.w, s.h, s.px)
        }
    }

    #[test]
    fn a_glow_fades_outwards_and_a_soft_edge_inwards() {
        let mut made = Made::default();
        let c = made.picture(&rect(100., 50., 200., 100.), 10., Some((0xFF0000, 1.))).unwrap();
        let (m, (w, h, px)) = pixels(&c);
        // It gets its radius past the shape on each side.
        assert!((m[4] - 88.).abs() < 3. && (m[0] - 224.).abs() < 6., "{m:?}");
        let a = |x: f32, y: f32| px[((y - m[5]) / m[3] * h as f32) as usize * w + ((x - m[4]) / m[0] * w as f32) as usize] >> 24;
        assert!(a(200., 100.) > 250 && a(97., 100.) > 120 && a(97., 100.) > a(94., 100.) && a(94., 100.) > a(91., 100.) && a(89., 100.) < 30, "{:?}", [a(97., 100.), a(94., 100.), a(91., 100.), a(89., 100.)]);

        let c = made.picture(&rect(100., 50., 200., 100.), 10., None).unwrap();
        let (m, (w, h, px)) = pixels(&c);
        let at = |x: f32, y: f32| px[((y - m[5]) / m[3] * h as f32) as usize * w + ((x - m[4]) / m[0] * w as f32) as usize];
        let a = |x: f32, y: f32| at(x, y) >> 24;
        assert!(a(200., 100.) == 255 && at(200., 100.) & 0xFFFFFF == 0x2060C0);
        assert!(a(100.6, 100.) < 30 && a(105., 100.) > 60 && a(105., 100.) < 200 && a(111., 100.) > 240, "{:?}", [a(100.6, 100.), a(105., 100.), a(111., 100.)]);
    }
    #[test]
    fn they_are_made_once_and_never_too_big() {
        let mut made = Made::default();
        let get = |made: &mut Made, c: &[Command]| match made.picture(c, 12., None) {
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
