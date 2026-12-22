//! Axial and radial shadings (ISO 32000-2, 8.7.4.5) as the gradients a drawing has: they run
//! along the whole box of the shape, so their colours are worked out again for each one.
use ooxml::light_sort::LightSort;
use crate::color::{nums, Function, Space};
use crate::content::{apply, M};
use crate::file::File;
use crate::object::{Dict, Obj};
use std::fmt::Write;

/// Colours a shading is sampled at.
const SAMPLES: usize = 256;
/// Work for each of them, in each function.
const SAMPLE_WORK: usize = 128;
/// Most colours in a gradient written: what the readers take.
const MAX_STOPS: usize = 48;

#[derive(Debug, Clone, PartialEq)]
pub struct Shade {
    /// Page to the space of the shading.
    inv: M,
    /// How much longer things are in the page.
    scale: f64,
    from: [f64; 3],
    to: [f64; 3],
    radial: bool,
    /// Whether it goes on before its start and after its end.
    pub extend: [bool; 2],
    colors: Vec<u32>,
}

pub fn inverse(m: &M) -> Option<M> {
    let d = m[0] * m[3] - m[1] * m[2];
    if !d.is_finite() || d.abs() < 1e-12 {
        return None;
    }
    let i = [m[3] / d, -m[1] / d, -m[2] / d, m[0] / d];
    let o = [i[0], i[1], i[2], i[3], -(m[4] * i[0] + m[5] * i[2]), -(m[4] * i[1] + m[5] * i[3])];
    o.iter().all(|v| v.is_finite()).then_some(o)
}

impl Shade {
    /// `None` for the other kinds. `m`: from the space of the shading to the page.
    pub fn load(f: &File, o: &Obj, resources: Option<&Dict>, m: &M) -> Option<Shade> {
        let o = f.resolve(o);
        let d = o.as_dict()?;
        let kind = d.get(b"ShadingType").and_then(|x| f.resolve(x).as_i64())?;
        let c = nums(d.get(b"Coords"), f);
        let (from, to) = match (kind, &c[..]) {
            (2, [a, b, x, y]) => ([*a, *b, 0.], [*x, *y, 0.]),
            (3, [a, b, r, x, y, s]) => ([*a, *b, r.max(0.)], [*x, *y, s.max(0.)]),
            _ => return None,
        };
        if !from.iter().chain(&to).all(|v| v.abs() < 1e7) {
            return None;
        }
        let space = d.get(b"ColorSpace").map(|c| Space::load(f, c, resources, 0)).unwrap_or(Space::Rgb);
        let dom = nums(d.get(b"Domain"), f);
        let (d0, d1) = if dom.len() >= 2 { (dom[0], dom[1]) } else { (0., 1.) };
        let funcs: Vec<Function> = match &*f.resolve(d.get(b"Function")?) {
            Obj::Array(a) => a.iter().take(32).map(|x| Function::load(f, x, 0)).collect::<Option<_>>()?,
            _ => vec![Function::load(f, d.get(b"Function")?, 0)?],
        };
        if funcs.is_empty() || !f.spend(SAMPLES * SAMPLE_WORK * funcs.len()) {
            return None;
        }
        let colors = (0..=SAMPLES)
            .map(|i| {
                let t = d0 + (d1 - d0) * i as f64 / SAMPLES as f64;
                let c: Vec<f64> = if funcs.len() == 1 { funcs[0].eval(t, 0) } else { funcs.iter().map(|g| g.eval(t, 0).first().copied().unwrap_or(0.)).collect() };
                space.rgb(&c)
            })
            .collect();
        let ext = d.get(b"Extend").map(|x| f.resolve(x));
        let ext = |i: usize| ext.as_ref().and_then(|e| e.as_array()).and_then(|a| a.get(i)).is_some_and(|x| *f.resolve(x) == Obj::Bool(true));
        Some(Shade { inv: inverse(m)?, scale: (m[0] * m[3] - m[1] * m[2]).abs().sqrt(), from, to, radial: kind == 3, extend: [ext(0), ext(1)], colors })
    }

    fn color(&self, s: f64) -> u32 {
        self.colors[(s.clamp(0., 1.) * SAMPLES as f64).round() as usize]
    }
    /// The middle colour, for what cannot have a gradient.
    pub fn middle(&self) -> u32 {
        self.color(0.5)
    }

    /// An axial one along the page: its value at a point is `a·x + b·y + c`.
    fn plane(&self) -> [f64; 3] {
        let (dx, dy) = (self.to[0] - self.from[0], self.to[1] - self.from[1]);
        let l = (dx * dx + dy * dy).max(1e-12);
        let i = &self.inv;
        [(i[0] * dx + i[1] * dy) / l, (i[2] * dx + i[3] * dy) / l, ((i[4] - self.from[0]) * dx + (i[5] - self.from[1]) * dy) / l]
    }
    /// Centre in the page and radius of the larger circle.
    fn circle(&self) -> ((f64, f64), f64) {
        let c = if self.to[2] >= self.from[2] { self.to } else { self.from };
        let p = inverse(&self.inv).map_or((0., 0.), |m| apply(&m, c[0], c[1]));
        (p, c[2] * self.scale)
    }

    /// Where it paints, if it does not go on for ever and that shows in the box.
    pub fn limits(&self, b: [f64; 4]) -> Option<Vec<crate::content::Seg>> {
        use crate::content::Seg;
        if self.radial {
            let outer = if self.to[2] >= self.from[2] { self.extend[1] } else { self.extend[0] };
            let ((x, y), r) = self.circle();
            let far = (b[0] - x).abs().max((b[2] - x).abs()).hypot((b[1] - y).abs().max((b[3] - y).abs()));
            if outer || r >= far || r < 0.01 {
                return None;
            }
            let k = r * 0.552_284_75;
            return Some(vec![Seg::M(x + r, y), Seg::C(x + r, y + k, x + k, y + r, x, y + r), Seg::C(x - k, y + r, x - r, y + k, x - r, y), Seg::C(x - r, y - k, x - k, y - r, x, y - r), Seg::C(x + k, y - r, x + r, y - k, x + r, y), Seg::Z]);
        }
        let [a, bb, c] = self.plane();
        let l = a.hypot(bb);
        if l < 1e-9 || self.extend == [true; 2] {
            return None;
        }
        let (d, (cx, cy)) = ((a / l, bb / l), ((b[0] + b[2]) / 2., (b[1] + b[3]) / 2.));
        let m = (b[2] - b[0]).hypot(b[3] - b[1]);
        let s = a * cx + bb * cy + c;
        // Along the gradient, from the middle of the box.
        let t0 = if self.extend[0] { -m } else { (-s / l).max(-m) };
        let t1 = if self.extend[1] { m } else { ((1. - s) / l).min(m) };
        let half = ((b[2] - b[0]) * d.0.abs() + (b[3] - b[1]) * d.1.abs()) / 2.;
        if t0 <= -half + 0.1 && t1 >= half - 0.1 {
            return None;
        }
        let p = |t: f64, u: f64| (cx + d.0 * t - d.1 * u, cy + d.1 * t + d.0 * u);
        let q = [p(t0, -m), p(t1.max(t0), -m), p(t1.max(t0), m), p(t0, m)];
        Some(vec![Seg::M(q[0].0, q[0].1), Seg::L(q[1].0, q[1].1), Seg::L(q[2].0, q[2].1), Seg::L(q[3].0, q[3].1), Seg::Z])
    }

    /// The attributes and the colours of the gradient of a shape with this box.
    pub fn gradient(&self, b: [f64; 4]) -> String {
        let (w, h) = ((b[2] - b[0]).max(0.01), (b[3] - b[1]).max(0.01));
        let (cx, cy) = (b[0] + w / 2., b[1] + h / 2.);
        let along = |d: (f64, f64)| (w * d.0.abs() + h * d.1.abs()) / 2.;
        let degrees = |d: (f64, f64)| (90. - d.1.atan2(d.0).to_degrees()).rem_euclid(360.);
        let mut o = String::new();
        // Value of the shading at the start and at the end of the gradient of the shape.
        let (s0, s1) = if self.radial {
            // Around the smaller circle, which is where the light of the picture is.
            let c = if self.to[2] >= self.from[2] { self.from } else { self.to };
            let (x, y) = inverse(&self.inv).map_or((0., 0.), |m| apply(&m, c[0], c[1]));
            let (r0, r1) = (self.from[2] * self.scale, self.to[2] * self.scale);
            let k = if (r1 - r0).abs() < 1e-6 { 1e6 } else { 1. / (r1 - r0) };
            let (fx, fy) = ((x - b[0]) / w, (y - b[1]) / h);
            if (-0.001..=1.001).contains(&fx) && (-0.001..=1.001).contains(&fy) {
                let far = (b[0] - x).abs().max((b[2] - x).abs()).hypot((b[1] - y).abs().max((b[3] - y).abs()));
                let _ = write!(o, "draw:style=\"radial\" draw:cx=\"{:.1}%\" draw:cy=\"{:.1}%\" draw:angle=\"0deg\"", (fx * 100.).clamp(0., 100.), (fy * 100.).clamp(0., 100.));
                // ODF begins outside.
                ((far - r0) * k, -r0 * k)
            } else {
                // Its centre is not in the shape: nearly straight there.
                let d = (cx - x, cy - y);
                let l = d.0.hypot(d.1).max(1e-6);
                let d = (d.0 / l, d.1 / l);
                let _ = write!(o, "draw:style=\"linear\" draw:angle=\"{:.1}deg\"", degrees(d));
                let m = along(d);
                (((l - m).max(0.) - r0) * k, (l + m - r0) * k)
            }
        } else {
            let [a, bb, c] = self.plane();
            let l = a.hypot(bb).max(1e-12);
            let d = (a / l, bb / l);
            let _ = write!(o, "draw:style=\"linear\" draw:angle=\"{:.1}deg\"", degrees(d));
            let (s, m) = (a * cx + bb * cy + c, along(d) * l);
            (s - m, s + m)
        };
        let v = self.stops(s0, s1);
        let hex = |c: u32| format!("#{:06x}", c & 0xFF_FFFF);
        let _ = write!(o, " draw:start-color=\"{}\" draw:end-color=\"{}\" draw:start-intensity=\"100%\" draw:end-intensity=\"100%\" draw:border=\"0%\">", hex(v[0].1), hex(v[v.len() - 1].1));
        for (p, c) in v {
            let _ = write!(o, "<loext:gradient-stop svg:offset=\"{p:.4}\" loext:color-type=\"rgb\" loext:color-value=\"{}\"/>", hex(c));
        }
        o
    }

    /// Colours from `s0` to `s1` of the shading, as few as follow it.
    fn stops(&self, s0: f64, s1: f64) -> Vec<(f64, u32)> {
        let at = |s: f64| if (s1 - s0).abs() < 1e-12 { 0. } else { (s - s0) / (s1 - s0) };
        let mut v = vec![(0., self.color(s0)), (1., self.color(s1))];
        for i in 0..=SAMPLES {
            let u = at(i as f64 / SAMPLES as f64);
            if u > 0. && u < 1. {
                v.push((u, self.colors[i]));
            }
        }
        v.light_sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut tolerance = 2.5;
        loop {
            let r = thin(&v, tolerance);
            if r.len() <= MAX_STOPS {
                return r;
            }
            tolerance *= 1.6;
        }
    }
}

/// The colours without those that the ones around already give.
fn thin(v: &[(f64, u32)], tolerance: f64) -> Vec<(f64, u32)> {
    let mut keep = vec![false; v.len()];
    (keep[0], keep[v.len() - 1]) = (true, true);
    let mut todo = vec![(0, v.len() - 1)];
    while let Some((a, b)) = todo.pop() {
        let ch = |c: u32, k: u32| (c >> k & 0xFF) as f64;
        let mut worst = (tolerance, 0);
        for i in a + 1..b {
            let t = (v[i].0 - v[a].0) / (v[b].0 - v[a].0).max(1e-12);
            for k in [0, 8, 16] {
                let e = (ch(v[a].1, k) + (ch(v[b].1, k) - ch(v[a].1, k)) * t - ch(v[i].1, k)).abs();
                if e > worst.0 {
                    worst = (e, i);
                }
            }
        }
        if worst.1 > 0 {
            keep[worst.1] = true;
            todo.extend([(a, worst.1), (worst.1, b)]);
        }
    }
    v.iter().zip(keep).filter(|x| x.1).map(|x| *x.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shade(radial: bool, m: M, from: [f64; 3], to: [f64; 3]) -> Shade {
        // Red to blue.
        let colors = (0..=SAMPLES as u32).map(|i| { let t = i * 255 / SAMPLES as u32; (255 - t) << 16 | t }).collect();
        Shade { inv: inverse(&m).unwrap(), scale: (m[0] * m[3]).abs().sqrt(), from, to, radial, extend: [true; 2], colors }
    }

    #[test]
    fn axial() {
        // Y up in the PDF: from the bottom to the top of a page of 800.
        let s = shade(false, [1., 0., 0., -1., 0., 800.], [0., 100., 0.], [0., 200., 0.]);
        // The whole of it: upwards in the page.
        let g = s.gradient([0., 600., 50., 700.]);
        assert!(g.starts_with("draw:style=\"linear\" draw:angle=\"180.0deg\" draw:start-color=\"#ff0000\" draw:end-color=\"#0000ff\""), "{g}");
        assert_eq!(g.matches("<loext").count(), 2);
        // Half of it, and with the colour of the end beyond it.
        let g = s.gradient([0., 500., 50., 650.]);
        assert!(g.contains("draw:start-color=\"#80007f\"") && g.contains("svg:offset=\"0.3333\" loext:color-type=\"rgb\" loext:color-value=\"#0000ff\""), "{g}");
        assert!(s.limits([0., 500., 50., 650.]).is_none());
        let s = Shade { extend: [true, false], ..s };
        assert!(s.limits([0., 500., 50., 650.]).is_some() && s.limits([0., 610., 50., 690.]).is_none());
    }

    #[test]
    fn radial() {
        let s = shade(true, [1., 0., 0., 1., 0., 0.], [50., 50., 0.], [50., 50., 50.]);
        let g = s.gradient([0., 0., 100., 100.]);
        assert!(g.contains("draw:cx=\"50.0%\"") && g.contains("draw:start-color=\"#0000ff\" draw:end-color=\"#ff0000\""), "{g}");
        // The corner is farther than the circle.
        assert!(g.contains("svg:offset=\"0.29"), "{g}");
        assert!(s.gradient([200., 0., 300., 100.]).contains("linear"));
        // Nothing here divides by zero.
        for (a, b) in [([0.; 3], [0.; 3]), ([1., 1., 5.], [1., 1., 5.])] {
            for r in [false, true] {
                let s = Shade { extend: [false; 2], ..shade(r, [1e-3, 0., 0., 1e3, 0., 0.], a, b) };
                assert!(!s.gradient([0., 0., 0., 0.]).contains("NaN"));
                s.limits([0., 0., 1., 1.]);
            }
        }
    }
}
