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

/// The most pixels of a row that are added up for one.
const MOST: u32 = u32::MAX / 255;

/// Each pixel is the mean of those it takes the place of, as in `image::imageops::thumbnail`, which
/// goes over the picture by columns: here each row of the picture is added up at once.
fn shrunk<P: Pixel<Subpixel = u8>, const N: usize>(im: &ImageBuffer<P, Vec<u8>>, w: u32, h: u32) -> ImageBuffer<P, Vec<u8>> {
    let mut o = ImageBuffer::new(w, h);
    let (iw, ih) = im.dimensions();
    if [w, h, iw, ih].contains(&0) {
        return o;
    }
    // The pixels that go into each one, at least one, and no more than can be added up in 32 bits.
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
    let mut sums = vec![[0u64; N]; w as usize];
    for ((y0, y1), out) in rows.into_iter().zip(o.chunks_exact_mut(w as usize * N)) {
        sums.fill([0; N]);
        for row in src[y0 * line..y1 * line].chunks_exact(line) {
            let (row, _) = row.as_chunks::<N>();
            for ((a, b), s) in columns.iter().zip(&mut sums) {
                let mut t = [0u32; N];
                for p in &row[*a..*b] {
                    for c in 0..N {
                        t[c] += p[c] as u32;
                    }
                }
                for c in 0..N {
                    s[c] += t[c] as u64;
                }
            }
        }
        for (((a, b), s), p) in columns.iter().zip(&sums).zip(out.chunks_exact_mut(N)) {
            let n = ((b - a) * (y1 - y0)) as u64;
            for c in 0..N {
                p[c] = ((s[c] + n / 2) / n) as u8;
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
