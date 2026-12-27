//! How much of the object there is in each pixel of its edge, and of which colour. Near the cut, the
//! colour of a pixel is looked for between the ones that both sides have there: that also finds hair
//! that is thinner than the pixels of the small copy. Where both sides look alike, or are full of
//! texture, that says nothing and the cut itself decides.
use super::*;

/// Pixels of the small copy around the cut that are looked at: out of it and inside.
const OUT: f32 = 8.;
const INSIDE: f32 = 8.;
/// How far the colours of a pixel move the cut, for how much more they are of one side.
const MOVES: f32 = 0.35;

/// What is known at a pixel of the small copy: the colour of the object, that of what is behind, how
/// much to trust them, and how far the cut is (above zero, inside).
type Known = [f32; 8];

pub(super) fn apply(c: &CutOut, im: &mut RgbaImage) {
    let (iw, ih) = (im.width() as usize, im.height() as usize);
    if iw == 0 || ih == 0 {
        return;
    }
    let known = known(c);
    let of = |side: bool| Mixture::of(c.colors.iter().zip(&known).zip(&c.px).filter(move |((_, k), p)| (k[7] > 0.) == side && k[7].abs() > 1.6 && p[3] > 0).map(|((c, _), _)| *c));
    let sides = (of(true), of(false), ToLab::new());
    let sides = &sides;
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8);
    let rows = ih.div_ceil(threads);
    std::thread::scope(|s| {
        for (k, part) in im.chunks_mut(rows * iw * 4).enumerate() {
            let known = &known;
            s.spawn(move || {
                for (y, row) in part.chunks_exact_mut(iw * 4).enumerate() {
                    line(c, known, sides, row, k * rows + y, (iw, ih));
                }
            });
        }
    });
}
fn line(c: &CutOut, known: &[Known], sides: &(Mixture, Mixture, ToLab), row: &mut [u8], y: usize, (iw, ih): (usize, usize)) {
    let (kx, ky) = (c.w as f32 / iw as f32, c.h as f32 / ih as f32);
    // Between which two rows or columns, and how near the second one.
    let between = |p: f32, n: usize| {
        let p = (p - 0.5).clamp(0., (n - 1) as f32);
        let a = p as usize;
        (a, (a + 1).min(n - 1), p - a as f32)
    };
    let fy = (y as f32 + 0.5) * ky;
    let (y0, y1, ty) = between(fy, c.h);
    let marks = &c.now.marks[(fy as usize).min(c.h - 1) * c.w..][..c.w];
    for (x, p) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let fx = (x as f32 + 0.5) * kx;
        let (x0, x1, tx) = between(fx, c.w);
        let four = [&known[y0 * c.w + x0], &known[y0 * c.w + x1], &known[y1 * c.w + x0], &known[y1 * c.w + x1]];
        let weights = [(1. - tx) * (1. - ty), tx * (1. - ty), (1. - tx) * ty, tx * ty];
        let at = |k: usize| four.iter().zip(weights).map(|(v, w)| v[k] * w).sum::<f32>();
        let far = at(7);
        if far <= -OUT || p[3] == 0 {
            *p = [0; 4];
            continue;
        }
        if far >= INSIDE {
            continue;
        }
        let v: Known = std::array::from_fn(at);
        let color = &sides.2.of(p);
        let told = (sides.0.likely(color) - sides.1.likely(color)).clamp(-SURE, SURE);
        // Out of the cut, less: a dark pixel of the grass is not a piece of the dog.
        let told = if far < 0. { told.min(SURE / 2.) } else { told };
        let cut = ((far + told * MOVES) / 1.8 + 0.5).clamp(0., 1.);
        let own = [p[0] as f32, p[1] as f32, p[2] as f32];
        let (mut up, mut down, mut own2) = (0., 1e-3, 0.);
        for k in 0..3 {
            let d = v[k] - v[k + 3];
            up += (own[k] - v[k + 3]) * d;
            down += d * d;
            own2 += (own[k] - v[k + 3]).powi(2);
        }
        let part = ((up / down - 0.08) / 0.84).clamp(0., 1.);
        let seen = if far < 0. { part * (1.2 * (1. + far / OUT)).min(1.) * ((told + 4.) / 4.).clamp(0., 1.) } else { 1. - (1. - part) * (1. - far / INSIDE) };
        // A colour that is not between both is something else.
        let aside = (own2 - up * up / down).max(0.);
        let trust = v[6] * (-aside / 1800.).exp();
        let mut a = cut + (seen - cut) * trust;
        match marks[(fx as usize).min(c.w - 1)] & !CORE {
            KEEP => a = a.max((far / 1.3 + 0.5).clamp(0., 1.)),
            REMOVE => a = a.min((far / 1.3 + 0.5).clamp(0., 1.)),
            _ => {}
        }
        if a < 0.01 {
            *p = [0; 4];
            continue;
        }
        if a > 0.99 {
            continue;
        }
        // Without what is seen of the other side through it.
        for k in 0..3 {
            let alone = ((own[k] - (1. - a) * v[k + 3]) / a.max(0.05)).clamp(0., 255.);
            let alone = alone + (v[k] - alone) * (1. - a) * 0.7;
            p[k] = (own[k] + (alone - own[k]) * trust.max(0.35)).round().clamp(0., 255.) as u8;
        }
        p[3] = (p[3] as f32 * a).round() as u8;
    }
}

fn known(c: &CutOut) -> Vec<Known> {
    let (w, h) = (c.w, c.h);
    let far = distance(&c.now.kept, w, h);
    let mut o = vec![[0.; 8]; w * h];
    for side in [true, false] {
        // Colours, their squares and how many, away from the cut itself.
        let of: Vec<[f32; 5]> = (0..w * h).map(|i| {
            let sure = c.now.kept[i] == side && far[i].abs() > 1.6 && c.px[i][3] > 0;
            let [r, g, b, _] = c.px[i].map(|v| v as f32);
            // Deep in the object, more: at its edge there may be hair with what is behind between it.
            let much = if side { (far[i].min(INSIDE + 1.) / INSIDE).powi(2) } else { 1. };
            if sure { [r, g, b, r * r + g * g + b * b, 1.].map(|v| v * much) } else { [0.; 5] }
        }).collect();
        let all = of.iter().fold([0f32; 5], |t, v| std::array::from_fn(|k| t[k] + v[k]));
        let n = all[4].max(1.);
        let (near, wide) = (around(&of, w, h, if side { 9 } else { 5 }), around(&of, w, h, 20));
        let to = if side { 0 } else { 3 };
        for i in 0..w * h {
            // Those near by, if there are any.
            let v: [f32; 5] = std::array::from_fn(|k| near[i][k] + wide[i][k] * 0.02 + all[k] / n * 1e-3);
            let m = v[4].max(1e-6);
            let mean = [v[0] / m, v[1] / m, v[2] / m];
            (0..3).for_each(|k| o[i][to + k] = mean[k]);
            o[i][6] += (v[3] / m - mean.iter().map(|v| v * v).sum::<f32>()).max(0.);
        }
    }
    for v in &mut o {
        let d = (0..3).map(|k| (v[k] - v[k + 3]).powi(2)).sum::<f32>();
        let t = ((d / (d + 3. * v[6] + 300.) - 0.45) / 0.4).clamp(0., 1.);
        v[6] = t * t * (3. - 2. * t);
    }
    // Without the steps of the pixels of the copy.
    let one: Vec<[f32; 1]> = far.iter().map(|d| [*d]).collect();
    let soft = around(&one, w, h, 1);
    for i in 0..w * h {
        let (x, y) = (i % w, i / w);
        let n = (3 - (x == 0) as usize - (x + 1 == w) as usize) * (3 - (y == 0) as usize - (y + 1 == h) as usize);
        o[i][7] = soft[i][0] / n.max(1) as f32;
    }
    o
}
/// How far the cut is from each pixel, below zero out of what is kept.
pub(super) fn distance(kept: &[bool], w: usize, h: usize) -> Vec<f32> {
    const FAR: f32 = 1e6;
    let mut d: Vec<f32> = (0..kept.len()).map(|i| {
        let mut other = false;
        beside(i, w, h, |j| other |= kept[j] != kept[i]);
        if other { 0.5 } else { FAR }
    }).collect();
    let slant = std::f32::consts::SQRT_2;
    let mut pass = |i: usize, near: [Option<usize>; 4]| {
        for (j, s) in near.into_iter().zip([1., 1., slant, slant]) {
            if let Some(j) = j {
                d[i] = d[i].min(d[j] + s);
            }
        }
    };
    for i in 0..w * h {
        let (x, y) = (i % w, i / w);
        pass(i, [(x > 0).then(|| i - 1), (y > 0).then(|| i - w), (x > 0 && y > 0).then(|| i - w - 1), (x + 1 < w && y > 0).then(|| i - w + 1)]);
    }
    for i in (0..w * h).rev() {
        let (x, y) = (i % w, i / w);
        pass(i, [(x + 1 < w).then_some(i + 1), (y + 1 < h).then_some(i + w), (x + 1 < w && y + 1 < h).then_some(i + w + 1), (x > 0 && y + 1 < h).then_some(i + w - 1)]);
    }
    d.iter_mut().zip(kept).filter(|x| !*x.1).for_each(|x| *x.0 = -*x.0);
    d
}
/// The sum of what is within `r` pixels of each one, across and down.
fn around<const N: usize>(v: &[[f32; N]], w: usize, h: usize, r: usize) -> Vec<[f32; N]> {
    let along = |v: &[[f32; N]], from: usize, step: usize, n: usize, o: &mut [[f32; N]]| {
        let mut s = [0f64; N];
        let add = |i: usize, by: f64, s: &mut [f64; N]| s.iter_mut().zip(v[from + i * step]).for_each(|(s, v)| *s += v as f64 * by);
        (0..r.min(n)).for_each(|i| add(i, 1., &mut s));
        for i in 0..n {
            if i + r < n {
                add(i + r, 1., &mut s);
            }
            if i > r {
                add(i - r - 1, -1., &mut s);
            }
            o[from + i * step] = s.map(|s| s as f32);
        }
    };
    let (mut a, mut b) = (vec![[0.; N]; v.len()], vec![[0.; N]; v.len()]);
    (0..h).for_each(|y| along(v, y * w, 1, w, &mut a));
    (0..w).for_each(|x| along(&a, x, w, h, &mut b));
    b
}
