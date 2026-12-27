//! What stands out in a picture that nobody has said anything about yet.
use super::colors::{apart, apart2, Lab};

/// Patches it is divided into, more or less.
const PATCHES: usize = 380;

struct Patch {
    color: Lab,
    at: [f32; 2],
    n: f32,
    edge: bool,
    /// Only of the lower one.
    low: bool,
}

/// From -1, what is behind, to 1.
pub(super) fn guess(c: &[Lab], w: usize, h: usize) -> Vec<f32> {
    let (names, v) = patches(c, w, h);
    let n = v.len();
    if n < 4 {
        return vec![1.; w * h];
    }
    let side = |a: usize, b: usize| apart(&v[a].color, &v[b].color);
    let near = neighbors(&names, n, w, h);
    // Differences that are found everywhere are texture, or a gradient: going through them is free.
    let long = w.max(h) as f32;
    let small = near.iter().enumerate().map(|(a, l)| l.iter().map(|b| side(a, *b)).fold(f32::MAX, f32::min)).filter(|d| *d < f32::MAX).sum::<f32>() / n as f32;
    let (width, free) = ((small * 3.).clamp(5., 10.), small);
    let edges: Vec<usize> = (0..n).filter(|k| v[*k].edge).collect();
    // How much each patch goes along the edges, for its size.
    let edgy: Vec<f32> = (0..n).map(|a| {
        let d = ways(a, &near, &edges, &|a, b| (side(a, b) - free).max(0.), n);
        let (mut area, mut along) = (0., 0.);
        for b in 0..n {
            let k = (-d[b] * d[b] / (2. * width * width)).exp();
            area += k;
            // A person is often cut by the lower edge.
            along += if !v[b].edge { 0. } else if v[b].low { 0.3 * k } else { k };
        }
        along / f32::sqrt(area)
    }).collect();
    let behind: Vec<f32> = edgy.iter().map(|e| 1. - (-e * e / 2.).exp()).collect();
    // What is not as what is behind stands out, more if it is near.
    let mut stands: Vec<f32> = (0..n).map(|a| {
        (0..n).filter(|b| *b != a).map(|b| {
            let far = (v[a].at[0] - v[b].at[0]).powi(2) + (v[a].at[1] - v[b].at[1]).powi(2);
            side(a, b) * (-far / (2. * 0.4 * 0.4)).exp() * behind[b] * v[b].n
        }).sum::<f32>() * (0.25 + 0.75 * super::middle([v[a].at[0] * long / w as f32, v[a].at[1] * long / h as f32]))
    }).collect();
    let most = stands.iter().copied().fold(1e-6, f32::max);
    stands.iter_mut().for_each(|s| *s /= most);
    let mean = stands.iter().sum::<f32>() / n as f32;
    stands.iter_mut().for_each(|s| *s = if *s < mean { 0. } else { *s });
    // Both things at once, and like its neighbours.
    let link = |a: usize, b: usize| (-side(a, b).powi(2) / (2. * width * width)).exp() + 0.1;
    let mut s: Vec<f32> = stands.clone();
    for _ in 0..200 {
        for a in 0..n {
            let (mut up, mut down) = (stands[a], stands[a] + 5. * behind[a] + 1e-4);
            let along = near[a].iter().map(|b| (*b, link(a, *b)));
            let round = edges.iter().filter(|b| v[a].edge && **b != a && !near[a].contains(b)).map(|b| (*b, link(a, *b) / edges.len() as f32));
            for (b, l) in along.chain(round) {
                up += l * s[b];
                down += l;
            }
            s[a] = up / down;
        }
    }
    let most = s.iter().copied().fold(1e-6, f32::max);
    s.iter_mut().for_each(|s| *s /= most);
    let limit = halfway(&s, &v);
    names.iter().map(|k| ((s[*k as usize] - limit) / if s[*k as usize] > limit { 1. - limit } else { limit }.max(0.05)).clamp(-1., 1.)).collect()
}
/// The value that tells best two groups apart (Otsu).
fn halfway(s: &[f32], v: &[Patch]) -> f32 {
    let mut all: Vec<(f32, f32)> = s.iter().zip(v).map(|(s, p)| (*s, p.n)).collect();
    all.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let (n, sum) = all.iter().fold((0., 0.), |t, x| (t.0 + x.1, t.1 + x.0 * x.1));
    let (mut below, mut of, mut best) = (0., 0., (0f32, 0.5f32));
    for p in all.windows(2) {
        below += p[0].1;
        of += p[0].0 * p[0].1;
        let d = of / below - (sum - of) / (n - below).max(1e-6);
        let k = below * (n - below) * d * d;
        if k > best.0 {
            best = (k, (p[0].0 + p[1].0) / 2.);
        }
    }
    best.1.clamp(0.15, 0.7)
}
/// The least that it takes to go from a patch to each other one. Those of the edge are all together.
fn ways(from: usize, near: &[Vec<usize>], edges: &[usize], cost: &dyn Fn(usize, usize) -> f32, n: usize) -> Vec<f32> {
    let (mut d, mut done) = (vec![f32::MAX; n], vec![false; n]);
    d[from] = 0.;
    let mut round = false;
    for _ in 0..n {
        let Some(a) = (0..n).filter(|k| !done[*k] && d[*k] < f32::MAX).min_by(|a, b| d[*a].total_cmp(&d[*b])) else { break };
        done[a] = true;
        for b in &near[a] {
            d[*b] = d[*b].min(d[a] + cost(a, *b));
        }
        if !round && edges.contains(&a) {
            round = true;
            for b in edges {
                d[*b] = d[*b].min(d[a] + cost(a, *b));
            }
        }
    }
    d
}
fn neighbors(names: &[u16], n: usize, w: usize, h: usize) -> Vec<Vec<usize>> {
    let mut o = vec![vec![]; n];
    let mut join = |a: u16, b: u16| {
        let (a, b) = (a as usize, b as usize);
        if a != b && !o[a].contains(&b) {
            o[a].push(b);
            o[b].push(a);
        }
    };
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if x + 1 < w {
                join(names[i], names[i + 1]);
            }
            if y + 1 < h {
                join(names[i], names[i + w]);
            }
        }
    }
    o
}
/// Patches of one colour, of much the same size (Achanta and others, «SLIC superpixels», 2012).
fn patches(c: &[Lab], w: usize, h: usize) -> (Vec<u16>, Vec<Patch>) {
    let step = ((w * h) as f32 / PATCHES as f32).sqrt().max(1.);
    let (nx, ny) = (((w as f32 / step).round() as usize).max(1), ((h as f32 / step).round() as usize).max(1));
    let mut centers: Vec<(Lab, [f32; 2])> = (0..nx * ny).map(|k| {
        let (x, y) = (((k % nx) as f32 + 0.5) * w as f32 / nx as f32, ((k / nx) as f32 + 0.5) * h as f32 / ny as f32);
        (c[(y as usize).min(h - 1) * w + (x as usize).min(w - 1)], [x, y])
    }).collect();
    let mut names = vec![0u16; w * h];
    let flat = (7. / step).powi(2);
    for _ in 0..6 {
        let mut best = vec![f32::MAX; w * h];
        for (k, (color, [cx, cy])) in centers.iter().enumerate() {
            let range = |p: f32, n: usize| ((p - 1.6 * step).max(0.) as usize, ((p + 1.6 * step).ceil() as usize).min(n));
            let ((x0, x1), (y0, y1)) = (range(*cx, w), range(*cy, h));
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = y * w + x;
                    let far = (x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2);
                    let d = apart2(&c[i], color) + far * flat;
                    if d < best[i] {
                        (best[i], names[i]) = (d, k as u16);
                    }
                }
            }
        }
        let mut sums = vec![[0f32; 6]; centers.len()];
        for (i, k) in names.iter().enumerate() {
            let s = &mut sums[*k as usize];
            let v = [c[i][0], c[i][1], c[i][2], (i % w) as f32 + 0.5, (i / w) as f32 + 0.5, 1.];
            s.iter_mut().zip(v).for_each(|(s, v)| *s += v);
        }
        for (c, s) in centers.iter_mut().zip(&sums).filter(|x| x.1[5] > 0.) {
            *c = ([s[0] / s[5], s[1] / s[5], s[2] / s[5]], [s[3] / s[5], s[4] / s[5]]);
        }
    }
    // Those left without pixels go.
    let mut new = vec![u16::MAX; centers.len()];
    let mut v: Vec<Patch> = vec![];
    let long = w.max(h) as f32;
    for i in 0..w * h {
        let k = names[i] as usize;
        if new[k] == u16::MAX {
            new[k] = v.len() as u16;
            let (color, [x, y]) = centers[k];
            v.push(Patch { color, at: [x / long, y / long], n: 0., edge: false, low: true });
        }
        names[i] = new[k];
        let p = &mut v[names[i] as usize];
        p.n += 1.;
        let (x, y) = (i % w, i / w);
        let other = x == 0 || y == 0 || x + 1 == w;
        p.edge |= other || y + 1 == h;
        p.low &= !other;
    }
    (names, v)
}
