//! Some colours of a picture turned into others, or into nothing.
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

/// Colours that are changed at once.
pub const MOST: usize = 4;
/// Of what was a JPEG: flat colours show the marks of a lower one.
const QUALITY: u8 = 95;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Change {
    /// `0xRRGGBB`.
    pub from: u32,
    /// How far from it a colour may be in each of red, green and blue, from 0 to 100.
    pub tolerance: u8,
    /// `None`: transparent.
    pub to: Option<u32>,
}

pub(crate) const ONLY_PIXELS: &str = "Solo se cambian los colores de las imágenes de puntos, como las PNG o las JPEG";

/// Whether any pixel changes. The first change that suits a pixel is the one it gets, and what
/// cannot be seen stays.
pub fn apply(im: &mut RgbaImage, changes: &[Change]) -> bool {
    let changes: Vec<([(u8, u8); 3], Option<[u8; 3]>)> = changes
        .iter()
        .take(MOST)
        .map(|c| {
            let far = (c.tolerance.min(100) as u32 * 255 / 100) as u8;
            let [_, r, g, b] = c.from.to_be_bytes();
            ([r, g, b].map(|v| (v.saturating_sub(far), v.saturating_add(far))), c.to.map(|t| [(t >> 16) as u8, (t >> 8) as u8, t as u8]))
        })
        .collect();
    let mut any = false;
    for Rgba(p) in im.pixels_mut().filter(|p| p.0[3] > 0) {
        let Some((_, to)) = changes.iter().find(|(near, _)| near.iter().zip(&*p).all(|((a, b), v)| a <= v && v <= b)) else { continue };
        let new = to.map_or([0; 4], |t| [t[0], t[1], t[2], p[3]]);
        any |= new != *p;
        *p = new;
    }
    any
}

/// The picture of a file with those changes, and the extension it has now. `None` if nothing changes.
pub fn replace(b: &[u8], changes: &[Change]) -> Result<Option<(Vec<u8>, &'static str)>, String> {
    let mut im = crate::image_read::decode(b).ok_or(ONLY_PIXELS)?.into_rgba8();
    if !apply(&mut im, changes) {
        return Ok(None);
    }
    written(im, b).map(Some)
}
/// A changed picture as it was in the file `b`: a photo stays one while nothing is seen through it.
pub(crate) fn written(im: RgbaImage, b: &[u8]) -> Result<(Vec<u8>, &'static str), String> {
    let opaque = im.pixels().all(|p| p.0[3] == 255);
    let photo = opaque && crate::image_read::format(b) == Some(ImageFormat::Jpeg);
    let im = if opaque { DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(im).into_rgb8()) } else { im.into() };
    let new = if photo { crate::image_write::jpeg_of(im, QUALITY).map(|b| (b, "jpg")) } else { crate::image_write::png_of(&im).map(|b| (b, "png")) };
    new.ok_or_else(|| "No se ha podido escribir la imagen".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_change_within_their_tolerance() {
        let im = RgbaImage::from_fn(5, 1, |x, _| Rgba([[200, 0, 0, 255], [190, 9, 0, 255], [0, 0, 200, 100], [0, 0, 0, 0], [0, 255, 0, 255]][x as usize]));
        let png = crate::image_write::png_of(&im.clone().into()).unwrap();
        let to = |v: &[Change]| {
            let (b, ext) = replace(&png, v).unwrap().unwrap();
            assert_eq!(ext, "png");
            crate::image_read::decode(&b).unwrap().into_rgba8().pixels().map(|p| p.0).collect::<Vec<_>>()
        };
        let red = |tolerance, to| Change { from: 0xC80000, tolerance, to };
        // Alone, and with those near it: 5 % is 12 of 255.
        assert_eq!(to(&[red(0, Some(0x010203))])[..2], [[1, 2, 3, 255], [190, 9, 0, 255]]);
        // Half transparent stays so, and what is not seen is not touched.
        let blue = Change { from: 0x0000C8, tolerance: 0, to: Some(0xFFFFFF) };
        assert_eq!(to(&[red(5, None), blue, red(100, Some(0))]), [[0; 4], [0; 4], [255, 255, 255, 100], [0; 4], [0, 0, 0, 255]]);
        assert_eq!(replace(&png, &[Change { from: 0x123456, tolerance: 0, to: None }]), Ok(None));
        assert!(replace(b"<svg/>", &[red(0, None)]).is_err());
    }
    #[test]
    fn a_photo_stays_one_unless_it_is_seen_through() {
        let im = image::RgbImage::from_pixel(16, 16, image::Rgb([10, 20, 30]));
        let b = crate::image_write::jpeg_of(im.into(), 90).unwrap();
        let ext = |to| replace(&b, &[Change { from: 0x0A141E, tolerance: 3, to }]).unwrap().unwrap().1;
        assert_eq!((ext(Some(0xFF0000)), ext(None)), ("jpg", "png"));
    }
}
