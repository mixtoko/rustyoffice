//! Pictures as PNG or JPEG files. Always into memory and for few kinds
//! of pixels: `DynamicImage` brings the code for all the formats and depths it knows wherever it
//! is asked for one of them.
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{DynamicImage, ExtendedColorType, ImageEncoder};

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
/// PNG of these pixels (red, green, blue and opacity) for a picture that is only drawn: fast.
pub fn fast_png(px: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    png_with(px, w, h, ExtendedColorType::Rgba8, CompressionType::Fast, FilterType::Sub)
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
