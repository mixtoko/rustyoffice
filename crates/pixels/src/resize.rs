//! Pictures at another size.
use image::{imageops, DynamicImage, ImageBuffer, Pixel};

/// The picture as `w` by `h` pixels, of eight bits each channel.
pub fn resized(im: DynamicImage, w: u32, h: u32) -> DynamicImage {
    let smaller = w <= im.width() && h <= im.height();
    match im {
        DynamicImage::ImageRgb8(p) if smaller => shrunk::<image::Rgb<u8>, 3>(&p, w, h).into(),
        DynamicImage::ImageRgb8(p) => imageops::resize(&p, w, h, imageops::FilterType::Triangle).into(),
        DynamicImage::ImageRgba8(p) if smaller => shrunk::<image::Rgba<u8>, 4>(&p, w, h).into(),
        DynamicImage::ImageRgba8(p) => imageops::resize(&p, w, h, imageops::FilterType::Triangle).into(),
        im if im.color().has_alpha() => resized(im.into_rgba8().into(), w, h),
        im => resized(im.into_rgb8().into(), w, h),
    }
}

/// The same of one that stays, without a copy of it.
pub fn resized_rgba(im: &image::RgbaImage, w: u32, h: u32) -> image::RgbaImage {
    if w <= im.width() && h <= im.height() { shrunk::<image::Rgba<u8>, 4>(im, w, h) } else { imageops::resize(im, w, h, imageops::FilterType::Triangle) }
}

/// The most pixels of a row that are added up for one.
const MOST: u32 = u32::MAX / 255;

/// Each pixel is the mean of those it takes the place of, as in `image::imageops::thumbnail`, which
/// goes over the picture by columns: here by rows.
fn shrunk<P: Pixel<Subpixel = u8>, const N: usize>(im: &ImageBuffer<P, Vec<u8>>, w: u32, h: u32) -> ImageBuffer<P, Vec<u8>> {
    let mut o = ImageBuffer::new(w, h);
    let (iw, ih) = im.dimensions();
    if [w, h, iw, ih].contains(&0) {
        return o;
    }
    // The pixels that go into each one, at least one, and no more than the library adds up in 32 bits.
    let parts = |n: u32, of: u32| -> Vec<(usize, usize)> {
        let k = of as f32 / n as f32;
        (0..n)
            .map(|i| {
                let from = i as f32 * k;
                let a = (from.ceil() as u32).min(of - 1);
                (a as usize, ((from + k).ceil() as u32).clamp(a + 1, of).min(a + MOST) as usize)
            })
            .collect()
    };
    let (columns, rows) = (parts(w, iw), parts(h, ih));
    let (line, src) = (iw as usize * N, im.as_raw());
    let widths = || columns.iter().map(|(a, b)| b - a);
    let (least, most, mut by) = (widths().min().unwrap_or(1), widths().max().unwrap_or(1), vec![]);
    let mut sums = vec![[0u64; N]; w as usize];
    let mut down = vec![0u16; line];
    for ((y0, y1), out) in rows.into_iter().zip(o.chunks_exact_mut(w as usize * N)) {
        sums.fill([0; N]);
        // First downwards, many bytes at once, and then what that gives across. As many rows as fit in 16 bits.
        for some in src[y0 * line..y1 * line].chunks(line * 257) {
            down.fill(0);
            for row in some.chunks_exact(line) {
                down.iter_mut().zip(row).for_each(|(s, p)| *s += *p as u16);
            }
            let (down, _) = down.as_chunks::<N>();
            if most <= 2 {
                // As it is in a slide that nearly fits: the second one counts, or it does not.
                for ((a, b), s) in columns.iter().zip(&mut sums) {
                    let (p, q, two) = (&down[*a], &down[*b - 1], (b - a - 1) as u32);
                    for c in 0..N {
                        s[c] += (p[c] as u32 + q[c] as u32 * two) as u64;
                    }
                }
                continue;
            }
            for ((a, b), s) in columns.iter().zip(&mut sums) {
                for p in &down[*a..*b] {
                    for c in 0..N {
                        s[c] += p[c] as u64;
                    }
                }
            }
        }
        // Dividing is slow, and there are two or three numbers to divide by.
        let n = |width: usize| (width * (y1 - y0)) as u64;
        by.clear();
        by.extend((least..=most).map(|x| (1 << 55) / n(x) + 1));
        // Right while what is divided, at most 256 times the number, is less than 2^55 between it.
        let exact = n(most) < 1 << 23;
        for (((a, b), s), p) in columns.iter().zip(&sums).zip(out.chunks_exact_mut(N)) {
            let (n, by) = (n(b - a), by[b - a - least]);
            for c in 0..N {
                let x = s[c] + n / 2;
                p[c] = if exact { x * by >> 55 } else { x / n } as u8;
            }
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_very_wide_one() {
        let p = image::RgbImage::from_pixel(MOST + 5000, 1, image::Rgb([255, 9, 0]));
        assert_eq!(resized(p.into(), 1, 1).into_rgb8().as_raw(), &[255, 9, 0]);
    }
    /// More rows than fit in 16 bits, all white.
    #[test]
    fn a_very_tall_one() {
        let p = image::RgbImage::from_fn(2, 1500, |x, _| image::Rgb([255, x as u8 * 200, 0]));
        assert_eq!(resized(p.into(), 2, 2).into_rgb8().as_raw(), &[255, 0, 0, 255, 200, 0, 255, 0, 0, 255, 200, 0]);
    }
    #[test]
    fn shrinks_as_the_library() {
        let p = image::RgbaImage::from_fn(97, 61, |x, y| image::Rgba([(x * 37 + y * 11) as u8, (x * y) as u8, ((x ^ y) * 3) as u8, 255 - x as u8]));
        let q = DynamicImage::from(p.clone()).into_rgb8();
        for (w, h) in [(1, 1), (96, 60), (97, 61), (50, 61), (33, 7), (3, 59), (64, 31), (97, 1)] {
            assert!(resized(p.clone().into(), w, h).into_rgba8() == imageops::thumbnail(&p, w, h), "{w}x{h}");
            assert!(resized(q.clone().into(), w, h).into_rgb8() == imageops::thumbnail(&q, w, h), "{w}x{h}");
        }
    }
}
