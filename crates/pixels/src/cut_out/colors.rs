//! Colours as they are seen, and mixtures of them.
pub(super) type Lab = [f32; 3];

pub(super) fn apart2(a: &Lab, b: &Lab) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
}
pub(super) fn apart(a: &Lab, b: &Lab) -> f32 {
    apart2(a, b).sqrt()
}
/// CIE L*a*b* of the pixels of a screen.
pub(super) struct ToLab([f32; 256]);
impl ToLab {
    pub fn new() -> ToLab {
        ToLab(std::array::from_fn(|v| {
            let v = v as f32 / 255.;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        }))
    }
    /// What cannot be seen is as no other colour.
    pub fn of(&self, p: &[u8; 4]) -> Lab {
        if p[3] == 0 {
            return [-60., 0., 0.];
        }
        let f = |t: f32| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16. / 116. };
        let [r, g, b] = [0, 1, 2].map(|k| self.0[p[k] as usize]);
        let x = f((0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.9505);
        let y = f(0.2126 * r + 0.7152 * g + 0.0722 * b);
        let z = f((0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.089);
        [116. * y - 16., 500. * (x - y), 200. * (y - z)]
    }
}

const PARTS: usize = 7;
/// Pixels that are enough to know the colours of a side.
const ENOUGH: usize = 24_000;

struct Part {
    mean: Lab,
    /// The inverse of its covariance: xx, xy, xz, yy, yz, zz.
    inv: [f32; 6],
    /// Logarithm of its weight, with what makes it add up to one.
    log: f32,
}
impl Part {
    fn far(&self, c: &Lab) -> f32 {
        let [x, y, z] = [c[0] - self.mean[0], c[1] - self.mean[1], c[2] - self.mean[2]];
        let i = &self.inv;
        x * (i[0] * x + 2. * (i[1] * y + i[2] * z)) + y * (i[3] * y + 2. * i[4] * z) + i[5] * z * z
    }
    fn like(&self, c: &Lab) -> f32 {
        self.log - 0.5 * self.far(c)
    }
}
/// The colours of a side: a few clouds of them.
pub(super) struct Mixture(Vec<Part>);

/// Of a color no mixture knows about.
const UNKNOWN: f32 = -16.;

impl Mixture {
    pub fn of(all: impl Iterator<Item = Lab> + Clone) -> Mixture {
        let n = all.clone().count();
        let v: Vec<Lab> = all.step_by((n / ENOUGH).max(1)).collect();
        if v.len() < 8 {
            return Mixture(vec![]);
        }
        // Seeds as far from each other as can be, starting at the mean.
        let mean = [0, 1, 2].map(|k| v.iter().map(|c| c[k] as f64).sum::<f64>() as f32 / v.len() as f32);
        let mut seeds = vec![mean];
        let mut near: Vec<f32> = v.iter().map(|c| apart2(c, &mean)).collect();
        while seeds.len() < PARTS {
            // The one with a fifth of the rest further away: the furthest would be an odd pixel.
            let mut sorted = near.clone();
            let at = sorted.len() * 9 / 10;
            let (_, limit, _) = sorted.select_nth_unstable_by(at, f32::total_cmp);
            let limit = *limit;
            let Some(k) = near.iter().position(|d| *d >= limit && *d > 1.) else { break };
            seeds.push(v[k]);
            near.iter_mut().zip(&v).for_each(|(d, c)| *d = d.min(apart2(c, &v[k])));
        }
        let mut of = vec![0u8; v.len()];
        for _ in 0..6 {
            let mut sums = vec![([0f64; 3], 0u32); seeds.len()];
            for (c, o) in v.iter().zip(&mut of) {
                let (mut best, mut least) = (0, f32::MAX);
                for (k, s) in seeds.iter().enumerate() {
                    let d = apart2(c, s);
                    if d < least {
                        (best, least) = (k, d);
                    }
                }
                *o = best as u8;
                let s = &mut sums[best];
                (0..3).for_each(|k| s.0[k] += c[k] as f64);
                s.1 += 1;
            }
            for (s, (t, n)) in seeds.iter_mut().zip(&sums) {
                if *n > 0 {
                    *s = t.map(|t| (t / *n as f64) as f32);
                }
            }
        }
        let mut m = Mixture::fitted(&v, &of, seeds.len());
        // Again with the shape of each cloud.
        for _ in 0..2 {
            for (c, o) in v.iter().zip(&mut of) {
                *o = m.0.iter().enumerate().map(|(k, p)| (k, p.like(c))).max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |x| x.0) as u8;
            }
            m = Mixture::fitted(&v, &of, m.0.len());
        }
        m
    }
    fn fitted(v: &[Lab], of: &[u8], n: usize) -> Mixture {
        let mut o = vec![];
        for k in 0..n {
            let (mut s, mut t, mut m) = ([0f64; 3], [0f64; 6], 0u32);
            for (c, _) in v.iter().zip(of).filter(|x| *x.1 as usize == k) {
                let [x, y, z] = c.map(|v| v as f64);
                s = [s[0] + x, s[1] + y, s[2] + z];
                t = [t[0] + x * x, t[1] + x * y, t[2] + x * z, t[3] + y * y, t[4] + y * z, t[5] + z * z];
                m += 1;
            }
            if m < 4 {
                continue;
            }
            let [x, y, z] = s.map(|v| v / m as f64);
            let q = t.map(|v| v / m as f64);
            // A flat colour has some width too.
            let least = 2.5;
            let (a, b, c, d, e, f) = (q[0] - x * x + least, q[1] - x * y, q[2] - x * z, q[3] - y * y + least, q[4] - y * z, q[5] - z * z + least);
            let det = (a * (d * f - e * e) - b * (b * f - c * e) + c * (b * e - c * d)).max(1e-3);
            let inv = [d * f - e * e, c * e - b * f, b * e - c * d, a * f - c * c, b * c - a * e, a * d - b * b].map(|v| (v / det) as f32);
            let log = (m as f64 / v.len() as f64).ln() - 0.5 * det.ln() - 1.5 * std::f64::consts::TAU.ln();
            o.push(Part { mean: [x as f32, y as f32, z as f32], inv, log: log as f32 });
        }
        Mixture(o)
    }
    /// The logarithm of how likely a colour is in this side.
    pub fn likely(&self, c: &Lab) -> f32 {
        let (mut most, mut sum) = (UNKNOWN, 0.);
        let each: [f32; PARTS] = std::array::from_fn(|k| self.0.get(k).map_or(f32::MIN, |p| p.like(c)));
        for v in each {
            most = most.max(v);
        }
        for v in each {
            let d = v - most;
            if d > -12. {
                sum += d.exp();
            }
        }
        most + if sum > 0. { sum.max(1.).ln() } else { 0. }
    }
}
