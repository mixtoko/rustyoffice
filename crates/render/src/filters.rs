//! Effects over the pixels of a picture. Their size goes with that of the picture, so that a small
//! copy looks as the whole one.
use image::RgbaImage;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    Blur,
    Sharpen,
    /// Each pixel that is not as those around it goes with them.
    Clean,
    Sepia,
    Negative,
    /// Few levels of each colour.
    Poster,
    Mosaic,
    Pencil,
    Relief,
}
/// Of the longest side: the widest blur and the largest tile of a mosaic.
const WIDEST: f32 = 0.03;
const TILE: f32 = 0.08;

/// Changes the picture, from 0 to 1. What is transparent stays so, except at a blurred edge.
pub fn apply(im: &mut RgbaImage, f: Filter, much: f32) {
    let much = if much.is_finite() { much.clamp(0., 1.) } else { 0. };
    let (w, h) = (im.width() as usize, im.height() as usize);
    if much == 0. || w == 0 || h == 0 {
        return;
    }
    let side = w.max(h) as f32;
    let fine = ((side / 1_000.).round() as usize).max(1);
    match f {
        Filter::Blur => {
            let r = ((side * WIDEST * much).round() as usize).max(1);
            premultiply(im);
            blur(im, r);
            unmultiply(im);
        }
        Filter::Sharpen => {
            let soft = blurred(im, fine);
            each(im, &soft, |v, s| v + (v - s) * (0.5 + 2.5 * much));
        }
        Filter::Clean => {
            let old = im.clone();
            clean(im, &old);
            each(im, &old, |v, o| o + (v - o) * much);
        }
        Filter::Sepia => im.pixels_mut().for_each(|p| {
            let g = grey(p.0);
            for (c, k) in p.0.iter_mut().zip([1.07, 0.87, 0.65]) {
                *c = byte(*c as f32 + (g * k - *c as f32) * much);
            }
        }),
        Filter::Negative => im.pixels_mut().for_each(|p| p.0[..3].iter_mut().for_each(|c| *c = byte(*c as f32 + (255. - 2. * *c as f32) * much))),
        Filter::Poster => {
            let n = (9. - 7. * much).round().max(2.) - 1.;
            let table: [u8; 256] = std::array::from_fn(|v| byte((v as f32 / 255. * n).round() / n * 255.));
            im.pixels_mut().for_each(|p| p.0[..3].iter_mut().for_each(|c| *c = table[*c as usize]));
        }
        Filter::Mosaic => mosaic(im, ((side * TILE * much).round() as usize).max(2)),
        Filter::Pencil => {
            // What is lighter than what is around it is paper.
            let soft = blurred(im, ((side * (0.002 + 0.01 * much)).round() as usize).max(1));
            im.pixels_mut().zip(soft.pixels()).for_each(|(p, s)| {
                let v = byte(grey(p.0) * 255. / grey(s.0).max(1.));
                p.0[..3].fill(v);
            });
        }
        Filter::Relief => {
            let old = im.clone();
            let d = fine as i64;
            let at = |x: i64, y: i64| grey(old.get_pixel(x.clamp(0, w as i64 - 1) as u32, y.clamp(0, h as i64 - 1) as u32).0);
            for (x, y, p) in im.enumerate_pixels_mut() {
                let (x, y) = (x as i64, y as i64);
                p.0[..3].fill(byte(128. + (at(x + d, y + d) - at(x - d, y - d)) * (0.3 + 1.7 * much)));
            }
        }
    }
}
fn byte(v: f32) -> u8 {
    v.round().clamp(0., 255.) as u8
}
fn grey(p: [u8; 4]) -> f32 {
    0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
}
fn each(im: &mut RgbaImage, other: &RgbaImage, f: impl Fn(f32, f32) -> f32) {
    for (p, o) in im.pixels_mut().zip(other.pixels()) {
        for (c, o) in p.0.iter_mut().zip(o.0).take(3) {
            *c = byte(f(*c as f32, o as f32));
        }
    }
}
fn premultiply(im: &mut RgbaImage) {
    im.pixels_mut().filter(|p| p.0[3] < 255).for_each(|p| {
        let a = p.0[3] as u32;
        p.0[..3].iter_mut().for_each(|c| *c = ((*c as u32 * a + 127) / 255) as u8);
    });
}
fn unmultiply(im: &mut RgbaImage) {
    im.pixels_mut().filter(|p| (1..255).contains(&p.0[3])).for_each(|p| {
        let a = p.0[3] as u32;
        p.0[..3].iter_mut().for_each(|c| *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8);
    });
}
fn blurred(im: &RgbaImage, r: usize) -> RgbaImage {
    let mut o = im.clone();
    premultiply(&mut o);
    blur(&mut o, r);
    unmultiply(&mut o);
    o
}
/// The mean of what is up to `r` pixels away, twice in each direction: it costs the same whatever `r` is.
fn blur(im: &mut RgbaImage, r: usize) {
    let (w, h) = (im.width() as usize, im.height() as usize);
    let mut line = vec![[0u8; 4]; w.max(h)];
    let mut run = |b: &mut [u8], start: usize, step: usize, n: usize| {
        for (k, l) in line[..n].iter_mut().enumerate() {
            l.copy_from_slice(&b[start + k * step..][..4]);
        }
        let all = 2 * r as u64 + 1;
        // Past the ends, it goes on as they are.
        let at = |k: i64| line[k.clamp(0, n as i64 - 1) as usize];
        let mut sum = [0u64; 4];
        for (c, s) in sum.iter_mut().enumerate() {
            let (inside, after) = (r.min(n - 1), r.saturating_sub(n - 1) as u64);
            *s = line[..=inside].iter().map(|p| p[c] as u64).sum::<u64>() + at(0)[c] as u64 * r as u64 + at(n as i64)[c] as u64 * after;
        }
        for k in 0..n {
            let (new, old) = (at((k + r + 1) as i64), at(k as i64 - r as i64));
            for c in 0..4 {
                b[start + k * step + c] = ((sum[c] + all / 2) / all) as u8;
                sum[c] = sum[c] + new[c] as u64 - old[c] as u64;
            }
        }
    };
    let b: &mut [u8] = &mut *im;
    for _ in 0..2 {
        (0..h).for_each(|y| run(b, y * w * 4, 4, w));
        (0..w).for_each(|x| run(b, x * 4, w * 4, h));
    }
}
/// The median of each pixel and the eight around it, channel by channel.
fn clean(im: &mut RgbaImage, old: &RgbaImage) {
    let (w, h) = (im.width() as i64, im.height() as i64);
    for (x, y, p) in im.enumerate_pixels_mut() {
        let near: [[u8; 4]; 9] = std::array::from_fn(|k| {
            let (dx, dy) = (k as i64 % 3 - 1, k as i64 / 3 - 1);
            old.get_pixel((x as i64 + dx).clamp(0, w - 1) as u32, (y as i64 + dy).clamp(0, h - 1) as u32).0
        });
        for c in 0..3 {
            let mut v = near.map(|q| q[c]);
            v.sort_unstable();
            p.0[c] = v[4];
        }
    }
}
fn mosaic(im: &mut RgbaImage, n: usize) {
    premultiply(im);
    let (w, h) = (im.width(), im.height());
    let n = n as u32;
    for y0 in (0..h).step_by(n as usize) {
        for x0 in (0..w).step_by(n as usize) {
            let (x1, y1) = (x0.saturating_add(n).min(w), y0.saturating_add(n).min(h));
            let mut sum = [0u64; 4];
            for y in y0..y1 {
                for x in x0..x1 {
                    sum.iter_mut().zip(im.get_pixel(x, y).0).for_each(|(s, c)| *s += c as u64);
                }
            }
            let all = (x1 - x0) as u64 * (y1 - y0) as u64;
            let mean = image::Rgba(sum.map(|s| ((s + all / 2) / all) as u8));
            for y in y0..y1 {
                for x in x0..x1 {
                    im.put_pixel(x, y, mean);
                }
            }
        }
    }
    unmultiply(im);
}

/// The picture of a file with an effect, and the extension it has now.
pub fn filtered(b: &[u8], f: Filter, much: f32) -> Result<(Vec<u8>, &'static str), String> {
    let mut im = crate::image_read::decode(b).ok_or(crate::recolor::ONLY_PIXELS)?.into_rgba8();
    apply(&mut im, f, much);
    crate::recolor::written(im, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    const ALL: [Filter; 9] = [Filter::Blur, Filter::Sharpen, Filter::Clean, Filter::Sepia, Filter::Negative, Filter::Poster, Filter::Mosaic, Filter::Pencil, Filter::Relief];

    fn sample(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| Rgba([(x * 7) as u8, (y * 11) as u8, ((x ^ y) * 5) as u8, if x < w / 4 { 0 } else { 255 }]))
    }
    #[test]
    fn any_size_with_any_strength() {
        for (w, h) in [(1, 1), (1, 9), (9, 1), (2, 2), (40, 30)] {
            for f in ALL {
                for much in [0., 0.01, 0.5, 1., f32::NAN, 9.] {
                    let (old, mut im) = (sample(w, h), sample(w, h));
                    apply(&mut im, f, much);
                    assert_eq!(im.dimensions(), (w, h));
                    if much == 0. || much.is_nan() {
                        assert_eq!(im, old);
                    }
                    if !matches!(f, Filter::Blur | Filter::Mosaic) {
                        assert!(im.pixels().zip(old.pixels()).all(|(a, b)| a.0[3] == b.0[3]), "{f:?}");
                    }
                }
            }
        }
    }
    #[test]
    fn each_one_does_its_own() {
        // A flat colour stays flat, and blurring does not make it darker, beyond the picture included.
        for r in [1, 3, 50] {
            let flat = RgbaImage::from_pixel(10, 7, Rgba([200, 100, 50, 255]));
            assert_eq!(blurred(&flat, r), flat);
        }
        let one = |f, much, c: [u8; 3]| {
            let mut im = RgbaImage::from_pixel(5, 5, Rgba([c[0], c[1], c[2], 255]));
            apply(&mut im, f, much);
            im.get_pixel(2, 2).0
        };
        assert_eq!(one(Filter::Negative, 1., [255, 0, 55]), [0, 255, 200, 255]);
        assert_eq!(one(Filter::Poster, 1., [200, 100, 5]), [255, 0, 0, 255]);
        assert_eq!(one(Filter::Pencil, 0.5, [90, 90, 90])[..3], [255; 3]);
        assert_eq!(one(Filter::Relief, 0.5, [90, 20, 90])[..3], [128; 3]);
        let [r, g, b, _] = one(Filter::Sepia, 1., [100, 100, 100]);
        assert!(r > g && g > b);
        // A lone point goes, and an edge gets sharper.
        let mut dot = RgbaImage::from_fn(9, 9, |x, y| if (x, y) == (4, 4) { Rgba([255; 4]) } else { Rgba([0, 0, 0, 255]) });
        apply(&mut dot, Filter::Clean, 1.);
        assert!(dot.pixels().all(|p| p.0[0] == 0));
        let mut edge = RgbaImage::from_fn(9, 9, |x, _| if x < 4 { Rgba([80, 80, 80, 255]) } else { Rgba([160, 160, 160, 255]) });
        apply(&mut edge, Filter::Sharpen, 0.5);
        assert!(edge.get_pixel(3, 4).0[0] < 80 && edge.get_pixel(4, 4).0[0] > 160);
        // What cannot be seen lends no colour.
        let mut half = RgbaImage::from_fn(20, 20, |x, _| if x < 10 { Rgba([255, 0, 0, 0]) } else { Rgba([0, 0, 255, 255]) });
        apply(&mut half, Filter::Blur, 1.);
        assert!(half.pixels().all(|p| p.0[0] == 0));
    }
    #[test]
    fn a_large_picture_does_not_take_long() {
        let t = testdir::CpuTimer::start();
        for f in ALL {
            apply(&mut sample(1_500, 1_000), f, 1.);
        }
        assert!(t.elapsed().as_secs_f32() < 8., "{:?}", t.elapsed());
    }
}
