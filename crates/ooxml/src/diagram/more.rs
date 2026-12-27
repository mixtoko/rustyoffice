//! The other ways of laying out a list: a timeline, a matrix, a Venn diagram and a funnel.
use super::*;

/// How far the centres of two neighbours of a Venn diagram are, in radii.
const APART: f32 = 1.2;

fn bare(preset: &'static str, bbox: [f32; 4], look: Look) -> Part {
    Part { preset, adjust: None, ..Part::new(bbox, look, vec![]) }
}
/// The texts one under another beside a drawing, each as tall as what it says.
fn column(blocks: &[std::ops::Range<usize>], [x, y, w, h]: [f32; 4]) -> Vec<Part> {
    let weights: Vec<f32> = blocks.iter().map(|b| (b.len() as f32).powf(0.8)).collect();
    let unit = h / weights.iter().sum::<f32>();
    let gap = (unit * 0.06).min(4.);
    let mut top = y;
    blocks.iter().zip(weights).map(|(b, k)| {
        let c = [x, top + gap, w, unit * k - 2. * gap];
        top += unit * k;
        Part { left: true, ..Part::new(c, Look::Soft, b.clone().collect()) }
    }).collect()
}

impl Diagram {
    /// A line from side to side with a mark for each one, their texts above and below by turns; or from top to bottom.
    pub(super) fn timeline(&self, w: f32, h: f32) -> Vec<Plan> {
        let blocks = self.blocks();
        let n = blocks.len();
        let mark = (h * 0.07).min(w / n as f32 * 0.3).clamp(1., 18.);
        let mut across = Plan::default();
        across.parts.push(bare("rightArrow", [0., (h - mark) / 2., w, mark], Look::Soft));
        // Without the point of the arrow.
        let room = w - mark;
        // Those of a side have the room of the ones between them.
        let wide = (2. * room / (1.05 * (n - 1) as f32 + 2.)).min(room * 0.45);
        let step = if n > 1 { (room - wide) / (n - 1) as f32 } else { 0. };
        let tall = (h - mark) / 2. - h * 0.07;
        for (k, b) in blocks.iter().enumerate() {
            let up = k % 2 == 0;
            let left = if n > 1 { step * k as f32 } else { (room - wide) / 2. };
            let x = left + wide / 2.;
            let high = tall.min(wide * if b.len() > 1 { 1. } else { 0.5 });
            let y = if up { tall - high } else { h - tall };
            let at = across.parts.len();
            across.parts.push(bare("ellipse", [x - mark / 2., (h - mark) / 2., mark, mark], Look::Solid));
            across.parts.push(Part::new([left, y, wide, high], Look::Solid, b.clone().collect()));
            across.links.push(Link { from: (at + 1, if up { 2 } else { 0 }), to: (at, if up { 0 } else { 2 }), kind: ConnectorKind::Straight, arrow: false });
        }
        let texts = column(&blocks, [0., 0., 1., h]);
        let mark = texts.iter().map(|p| p.bbox[3] * 0.6).fold(16f32.min(w * 0.05), f32::min).max(0.5);
        let mut down = Plan::default();
        down.parts.push(bare("downArrow", [0., 0., mark, h], Look::Soft));
        for mut t in texts {
            let x = mark * 2.;
            let [_, y, _, high] = t.bbox;
            down.parts.push(bare("ellipse", [0., y + (high - mark) / 2., mark, mark], Look::Solid));
            t.bbox = [x, y, w - x, high];
            down.parts.push(t);
        }
        vec![across, down]
    }

    /// Two by two, or as many as make it square.
    pub(super) fn matrix(&self, w: f32, h: f32) -> Vec<Plan> {
        let blocks = self.blocks();
        let n = blocks.len();
        let square = (1..=n).find(|c| c * c >= n).unwrap_or(1);
        let others = (1..=6.min(n)).filter(|c| *c != square);
        [square].into_iter().chain(others).map(|cols| {
            let rows = n.div_ceil(cols);
            let gap = (w / cols as f32).min(h / rows as f32) * 0.04;
            let (bw, bh) = ((w - gap * (cols - 1) as f32) / cols as f32, (h - gap * (rows - 1) as f32) / rows as f32);
            let parts = blocks.iter().enumerate().map(|(k, b)| Part::new([(k % cols) as f32 * (bw + gap), (k / cols) as f32 * (bh + gap), bw, bh], Look::Solid, b.clone().collect())).collect();
            Plan { parts, links: vec![] }
        }).collect()
    }

    /// Circles that share a part, each text where its own is alone.
    pub(super) fn venn(&self, w: f32, h: f32) -> Vec<Plan> {
        use std::f32::consts::PI;
        let blocks = self.blocks();
        let n = blocks.len();
        // With a radius of 1: where they are, and which way is out.
        let circles: Vec<([f32; 2], [f32; 2])> = (0..n).map(|k| {
            let a = if n == 2 { [1., 0.][k] } else { k as f32 / n as f32 * 2. - 0.5 } * PI;
            let far = if n == 1 { 0. } else { APART / 2. / (PI / n as f32).sin() };
            ([far * a.cos(), far * a.sin()], if n == 1 { [0., 0.] } else { [a.cos(), a.sin()] })
        }).collect();
        let edge = |i: usize, s: f32| circles.iter().map(|c| c.0[i] * s).fold(f32::MIN, f32::max) + 1.;
        let (x1, y1, x0, y0) = (edge(0, 1.), edge(1, 1.), -edge(0, -1.), -edge(1, -1.));
        let draw = |w: f32| {
            let r = (w / (x1 - x0)).min(h / (y1 - y0));
            let (x, y) = ((w - r * (x1 + x0)) / 2., (h - r * (y1 + y0)) / 2.);
            let round = circles.iter().map(|(c, _)| bare("ellipse", [x + (c[0] - 1.) * r, y + (c[1] - 1.) * r, 2. * r, 2. * r], Look::Through)).collect::<Vec<_>>();
            (r, x, y, round)
        };
        let (r, x, y, mut parts) = draw(w);
        for (b, (c, out)) in blocks.iter().zip(&circles) {
            let [tw, th] = if n == 1 { [1.4, 1.] } else { [1., 0.64] };
            let at = [x + (c[0] + 0.36 * out[0] - tw / 2.) * r, y + (c[1] + 0.36 * out[1] - th / 2.) * r, tw * r, th * r];
            parts.push(Part { left: false, items: b.clone().collect(), ..bare("rect", at, Look::Bare) });
        }
        let inside = Plan { parts, links: vec![] };
        let mut parts = draw(w * 0.4).3;
        parts.extend(column(&blocks, [w * 0.44, 0., w * 0.56, h]));
        vec![inside, Plan { parts, links: vec![] }]
    }

    /// Each one narrower than the one above it.
    pub(super) fn funnel(&self, w: f32, h: f32) -> Vec<Plan> {
        const LEAST: f32 = 0.3;
        let blocks = self.blocks();
        let n = blocks.len() as f32;
        // The layers between these heights.
        let layer = |side: f32, x: f32, top: f32, bottom: f32| {
            let wide = |y: f32| side * (1. - (1. - LEAST) * y / h);
            let (a, b) = (wide(top), wide(bottom));
            let c = [x + (side - a) / 2., top, a, bottom - top];
            let adjust = Some(((a - b) / 2. / c[2].min(c[3]).max(0.1) * 100_000.) as i64);
            (Part { adjust, turned: true, ..bare("trapezoid", c, Look::Solid) }, b)
        };
        let side = w.min(h * 1.8);
        let gap = (h / n * 0.05).min(3.);
        let mut inside = Plan::default();
        for (k, b) in blocks.iter().enumerate() {
            let top = h / n * k as f32;
            let bottom = top + h / n - if k + 1 < blocks.len() { gap } else { 0. };
            let (p, wide) = layer(side, (w - side) / 2., top, bottom);
            let c = [(w - wide) / 2., top, wide, bottom - top];
            inside.parts.push(p);
            inside.parts.push(Part { left: false, items: b.clone().collect(), ..bare("rect", c, Look::On) });
        }
        let side = (w * 0.35).min(h * 1.2);
        let texts = column(&blocks, [side * 1.08, 0., w - side * 1.08, h]);
        let mut beside = Plan::default();
        for t in texts {
            beside.parts.push(layer(side, 0., t.bbox[1], t.bbox[1] + t.bbox[3]).0);
            beside.parts.push(t);
        }
        vec![inside, beside]
    }
}
