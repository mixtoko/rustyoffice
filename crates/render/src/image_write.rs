//! Pictures as PNG or JPEG files, and their changes of size: see `pixels`.
use image::codecs::png::{CompressionType, FilterType};
pub use pixels::{jpeg, jpeg_of, png, png_of, png_with, resized};

/// PNG of these pixels (red, green, blue and opacity) for a picture that is only drawn: fast.
pub fn fast_png(px: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    png_with(px, w, h, image::ExtendedColorType::Rgba8, CompressionType::Fast, FilterType::Sub)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{imageops, DynamicImage};
    #[test]
    fn every_kind_of_pixels_goes_and_comes_back() {
        let im = DynamicImage::ImageRgba8(image::RgbaImage::from_fn(20, 10, |x, y| image::Rgba([x as u8 * 12, y as u8 * 25, 90, 255 - x as u8])));
        for im in [im.clone(), im.to_rgb8().into(), im.to_luma8().into(), im.to_luma_alpha8().into(), im.to_rgb16().into(), im.to_rgba16().into(), im.to_luma16().into()] {
            let b = png_of(&im).unwrap();
            assert_eq!(crate::image_read::decode(&b).unwrap(), im);
            for (w, h) in [(5, 5), (40, 30), (20, 10), (30, 4)] {
                let r = resized(im.clone(), w, h);
                assert_eq!((r.width(), r.height(), r.color().has_alpha()), (w, h, im.color().has_alpha()));
            }
            let j = jpeg_of(im, 90).unwrap();
            assert_eq!(crate::image_read::dimensions(&j), Some((20, 10)));
        }
    }
    #[test]
    fn sizes_change_as_in_the_library() {
        let p = image::RgbImage::from_fn(40, 20, |x, y| image::Rgb([x as u8 * 6, y as u8 * 12, 50]));
        assert_eq!(resized(p.clone().into(), 11, 7), DynamicImage::from(p.clone()).thumbnail_exact(11, 7));
        assert_eq!(resized(p.clone().into(), 91, 33), DynamicImage::from(p).resize_exact(91, 33, imageops::FilterType::Triangle));
    }
}
