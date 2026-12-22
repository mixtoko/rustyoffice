//! Pictures as PNG or JPEG files, and their changes of size. Always into memory and for few kinds
//! of pixels: `DynamicImage` brings the code for all the formats and depths it knows wherever it
//! is asked for one of them.
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{imageops, DynamicImage, ExtendedColorType, ImageEncoder};

/// PNG of these pixels.
pub fn png(px: &[u8], w: u32, h: u32, kind: ExtendedColorType) -> Option<Vec<u8>> {
    png_with(px, w, h, kind, CompressionType::default(), FilterType::default())
}
/// The same, choosing between speed and size.
pub fn png_with(px: &[u8], w: u32, h: u32, kind: ExtendedColorType, compression: CompressionType, filter: FilterType) -> Option<Vec<u8>> {
    let mut o = vec![];
    PngEncoder::new_with_quality(&mut o, compression, filter).write_image(px, w, h, kind).ok()?;
    Some(o)
}
/// JPEG of these pixels, without transparency.
pub fn jpeg(px: &[u8], w: u32, h: u32, kind: ExtendedColorType, quality: u8) -> Option<Vec<u8>> {
    let mut o = vec![];
    JpegEncoder::new_with_quality(&mut o, quality).write_image(px, w, h, kind).ok()?;
    Some(o)
}
/// PNG of a picture, with the pixels it has if there can be such a PNG.
pub fn png_of(im: &DynamicImage) -> Option<Vec<u8>> {
    if matches!(im.color(), image::ColorType::Rgb32F | image::ColorType::Rgba32F) {
        return png(&im.to_rgba8(), im.width(), im.height(), ExtendedColorType::Rgba8);
    }
    png(im.as_bytes(), im.width(), im.height(), im.color().into())
}
/// JPEG of a picture. Without transparency.
pub fn jpeg_of(im: DynamicImage, quality: u8) -> Option<Vec<u8>> {
    let (w, h) = (im.width(), im.height());
    match im {
        DynamicImage::ImageLuma8(p) => jpeg(&p, w, h, ExtendedColorType::L8, quality),
        im => jpeg(&im.into_rgb8(), w, h, ExtendedColorType::Rgb8, quality),
    }
}

/// The picture as `w` by `h` pixels, of eight bits each channel.
pub fn resized(im: DynamicImage, w: u32, h: u32) -> DynamicImage {
    let smaller = w <= im.width() && h <= im.height();
    match im {
        DynamicImage::ImageRgb8(p) if smaller => imageops::thumbnail(&p, w, h).into(),
        DynamicImage::ImageRgb8(p) => imageops::resize(&p, w, h, imageops::FilterType::Triangle).into(),
        DynamicImage::ImageRgba8(p) if smaller => imageops::thumbnail(&p, w, h).into(),
        DynamicImage::ImageRgba8(p) => imageops::resize(&p, w, h, imageops::FilterType::Triangle).into(),
        im if im.color().has_alpha() => resized(im.into_rgba8().into(), w, h),
        im => resized(im.into_rgb8().into(), w, h),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
