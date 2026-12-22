//! Reads the pictures of documents: PNG, JPEG, GIF, BMP, TIFF and WebP.
//!
//! `image::ImageReader` builds its JPEG decoder over two kinds of input and TIFF builds a third,
//! so the binary carried three copies of the JPEG decoder (about 1 MB). Here JPEG goes straight to
//! zune-jpeg over the same input type TIFF uses, and the other formats to their own decoders, so
//! there is only one. Every picture the suite reads should come through here.
use image::{DynamicImage, ExtendedColorType, ImageDecoder, ImageFormat, Limits};
use std::io::Cursor;
use zune_core::bytestream::ZCursor;
use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;

/// The most a decoded picture may take, as `image::Limits::default()`.
const MAX_ALLOC: u64 = 512 << 20;

// With the bytes in a `Vec`, as TIFF uses it: with a slice there would be another copy of all its code.
type Jpeg = zune_jpeg::JpegDecoder<ZCursor<Vec<u8>>>;

fn jpeg_options() -> DecoderOptions {
    DecoderOptions::default().set_strict_mode(false).set_max_width(u16::MAX as usize).set_max_height(u16::MAX as usize)
}

/// A JPEG decoder with its headers read, and what it will give: its size and colours.
fn jpeg(b: &[u8]) -> Option<(Jpeg, u32, u32, ColorSpace)> {
    let mut d = Jpeg::new_with_options(ZCursor::new(b.to_vec()), jpeg_options());
    d.decode_headers().ok()?;
    let (w, h) = d.dimensions()?;
    let c = match d.input_colorspace()? {
        c @ (ColorSpace::RGB | ColorSpace::RGBA | ColorSpace::Luma | ColorSpace::LumaA) => c,
        // CMYK, YCCK and the rest come out as RGB.
        _ => ColorSpace::RGB,
    };
    Some((d, w as u32, h as u32, c))
}

fn jpeg_color(c: ColorSpace) -> ExtendedColorType {
    match c {
        ColorSpace::RGBA => ExtendedColorType::Rgba8,
        ColorSpace::Luma => ExtendedColorType::L8,
        ColorSpace::LumaA => ExtendedColorType::La8,
        _ => ExtendedColorType::Rgb8,
    }
}

/// The decoder of any other format.
fn other<'a>(f: ImageFormat, b: &'a [u8]) -> Option<Box<dyn ImageDecoder + 'a>> {
    use image::codecs::*;
    let r = Cursor::new(b);
    Some(match f {
        ImageFormat::Png => {
            let mut l = Limits::default();
            l.max_alloc = Some(MAX_ALLOC);
            Box::new(png::PngDecoder::with_limits(r, l).ok()?)
        }
        ImageFormat::Gif => Box::new(gif::GifDecoder::new(r).ok()?),
        ImageFormat::Bmp => Box::new(bmp::BmpDecoder::new(r).ok()?),
        ImageFormat::Tiff => Box::new(tiff::TiffDecoder::new(r).ok()?),
        ImageFormat::WebP => Box::new(webp::WebPDecoder::new(r).ok()?),
        _ => return None,
    })
}

/// The format, by its first bytes.
pub fn format(b: &[u8]) -> Option<ImageFormat> {
    image::guess_format(b).ok()
}

/// Width, height and the colours as `color_type` gives them, reading only what is needed.
pub fn header(b: &[u8]) -> Option<(u32, u32, ExtendedColorType)> {
    match format(b)? {
        ImageFormat::Jpeg => jpeg(b).map(|(_, w, h, c)| (w, h, jpeg_color(c))),
        f => other(f, b).map(|d| (d.dimensions().0, d.dimensions().1, d.original_color_type())),
    }
}

/// Width and height, reading only what is needed for them.
pub fn dimensions(b: &[u8]) -> Option<(u32, u32)> {
    match format(b)? {
        ImageFormat::Jpeg => jpeg(b).map(|(_, w, h, _)| (w, h)),
        f => other(f, b).map(|d| d.dimensions()),
    }
}

/// The colours as stored (a CMYK JPEG says RGB, which is what it is decoded to).
pub fn color_type(b: &[u8]) -> Option<ExtendedColorType> {
    match format(b)? {
        ImageFormat::Jpeg => jpeg(b).map(|(_, _, _, c)| jpeg_color(c)),
        f => other(f, b).map(|d| d.original_color_type()),
    }
}

/// The whole picture (the first frame of an animation), if it takes at most 512 MB.
pub fn decode(b: &[u8]) -> Option<DynamicImage> {
    match format(b)? {
        ImageFormat::Jpeg => {
            let (mut d, w, h, c) = jpeg(b)?;
            let n = c.num_components() as u64;
            if w == 0 || w as u64 * h as u64 * n > MAX_ALLOC {
                return None;
            }
            // A height given after the data (DNL) gets a buffer for the highest it may be.
            // One of few bytes cannot be that high.
            let of_data = if h == 0 { (b.len() as u64 * 4000 / w as u64).max(1) } else { u64::MAX };
            let most = (MAX_ALLOC / (w as u64 * n)).min(u16::MAX as u64).min(of_data) as usize;
            d.set_options(jpeg_options().set_max_height(most).jpeg_set_out_colorspace(c));
            let px = d.decode().ok()?;
            let (w, h) = d.dimensions().map(|(w, h)| (w as u32, h as u32))?;
            match c {
                ColorSpace::RGBA => image::RgbaImage::from_raw(w, h, px).map(DynamicImage::ImageRgba8),
                ColorSpace::Luma => image::GrayImage::from_raw(w, h, px).map(DynamicImage::ImageLuma8),
                ColorSpace::LumaA => image::GrayAlphaImage::from_raw(w, h, px).map(DynamicImage::ImageLumaA8),
                _ => image::RgbImage::from_raw(w, h, px).map(DynamicImage::ImageRgb8),
            }
        }
        f => {
            let mut d = other(f, b)?;
            let mut l = Limits::default();
            l.max_alloc = Some(MAX_ALLOC);
            l.reserve(d.total_bytes()).ok()?;
            d.set_limits(l).ok()?;
            DynamicImage::from_decoder(d).ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encoded(im: &DynamicImage, f: ImageFormat) -> Vec<u8> {
        let mut o = vec![];
        im.write_to(&mut Cursor::new(&mut o), f).unwrap();
        o
    }

    fn sample(w: u32, h: u32) -> DynamicImage {
        DynamicImage::ImageRgb8(image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 7) as u8, (y * 5) as u8, 128])))
    }

    #[test]
    fn jpeg_as_image_reads_it() {
        let im = sample(37, 21);
        let mut j = vec![];
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut j, 90).encode_image(&im).unwrap();
        assert_eq!(dimensions(&j), Some((37, 21)));
        assert_eq!(color_type(&j), Some(ExtendedColorType::Rgb8));
        let d = decode(&j).unwrap();
        assert_eq!((d.width(), d.height()), (37, 21));
        assert!(matches!(d, DynamicImage::ImageRgb8(_)));
        // Lossy, but close to the original.
        let (a, b) = (d.to_rgb8(), im.to_rgb8());
        let diff = a.as_raw().iter().zip(b.as_raw()).map(|(x, y)| (*x as i32 - *y as i32).abs()).max().unwrap();
        assert!(diff < 40, "{diff}");
        let g = DynamicImage::ImageLuma8(im.to_luma8());
        let mut j = vec![];
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut j, 90).encode_image(&g).unwrap();
        let old = image::ImageReader::new(Cursor::new(&j)).with_guessed_format().unwrap().into_decoder().unwrap().original_color_type();
        assert_eq!(color_type(&j), Some(old));
        assert_eq!(decode(&j).unwrap().color(), image::load_from_memory(&j).unwrap().color());
    }

    #[test]
    fn other_formats() {
        let im = sample(9, 4);
        for f in [ImageFormat::Png, ImageFormat::Gif, ImageFormat::Bmp, ImageFormat::Tiff] {
            let b = encoded(&im, f);
            assert_eq!(format(&b), Some(f));
            assert_eq!(dimensions(&b), Some((9, 4)), "{f:?}");
            let d = decode(&b).unwrap();
            assert_eq!((d.width(), d.height()), (9, 4), "{f:?}");
        }
        let b = encoded(&im, ImageFormat::Png);
        assert_eq!(decode(&b).unwrap().to_rgb8(), im.to_rgb8());
    }

    #[test]
    fn broken_input_is_none() {
        let im = sample(16, 16);
        let mut j = vec![];
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut j, 90).encode_image(&im).unwrap();
        let p = encoded(&im, ImageFormat::Png);
        for b in [&j[..20], &p[..30], b"\xFF\xD8\xFF", b"GIF89a", b"not a picture"] {
            let _ = dimensions(b);
            let _ = color_type(b);
            assert!(decode(b).is_none_or(|d| d.width() <= 16));
        }
        assert!(decode(b"").is_none());
    }
}
