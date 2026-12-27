//! A photo without what is behind its object: from the file of the picture to that of the new one.
use crate::canvas::MAX_PIXELS;
use image::RgbaImage;
use pixels::cut_out::CutOut;
use std::sync::atomic::{AtomicBool, Ordering};

/// Dots per inch that are kept, at the size the picture is seen in, and the least on its longest side.
/// With holes it has to be a PNG, which for a photo takes several times more than a JPEG.
const DPI: f32 = 220.;
const LEAST: f32 = 1600.;
/// Pixels that are kept at most, however large it is seen.
const MOST: f32 = 6e6;
/// Of the longest side of what is seen in the dialog.
const SEEN: u32 = 1000;
/// What is removed is seen under this.
const TINT: [u8; 3] = [214, 32, 178];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fault {
    NotPixels,
    TooLarge,
    Stopped,
}
pub struct Photo {
    /// What is seen of the picture, as large as it will be.
    im: RgbaImage,
    small: RgbaImage,
    cut: CutOut,
    /// The size of the whole picture now, and where what is seen starts.
    whole: (u32, u32),
    at: (u32, u32),
    /// The size it had.
    pub was: (u32, u32),
}
impl Photo {
    /// `clip` is what is cropped on each side, and `size` that of its box, in points.
    pub fn open(b: &[u8], clip: [f32; 4], size: (f32, f32), stop: &AtomicBool) -> Result<Photo, Fault> {
        let (w, h) = crate::image_read::dimensions(b).ok_or(Fault::NotPixels)?;
        if w as u64 * h as u64 > MAX_PIXELS {
            return Err(Fault::TooLarge);
        }
        let im = crate::image_read::decode(b).ok_or(Fault::NotPixels)?;
        let (w, h) = (im.width(), im.height());
        if stop.load(Ordering::Relaxed) || w == 0 || h == 0 {
            return Err(Fault::Stopped);
        }
        let part = |a: f32, b: f32, n: u32| {
            let from = ((a.clamp(0., 1.) * n as f32).round() as u32).min(n - 1);
            (from, n.saturating_sub((b.clamp(0., 1.) * n as f32).round() as u32).clamp(from + 1, n))
        };
        let ((x0, x1), (y0, y1)) = (part(clip[0], clip[2], w), part(clip[1], clip[3], h));
        let (cw, ch) = (x1 - x0, y1 - y0);
        // As many dots as are seen, in the direction that needs more.
        let need = (size.0 / 72. * DPI / cw as f32).max(size.1 / 72. * DPI / ch as f32).max(LEAST / cw.max(ch) as f32).min((MOST / (cw as f32 * ch as f32)).sqrt());
        // Hardly smaller is not worth it.
        let k = if need.is_finite() && need < 0.9 { need } else { 1. };
        let im = if (cw, ch) == (w, h) { im } else { im.crop_imm(x0, y0, cw, ch) };
        let by = |n: u32| ((n as f32 * k).round() as u32).max(1);
        let im = if k < 1. { crate::image_write::resized(im, by(cw), by(ch)) } else { im }.into_rgba8();
        let whole = if k < 1. { (by(w), by(h)) } else { (w, h) };
        let whole = (whole.0.max(im.width()), whole.1.max(im.height()));
        let at = (((x0 as f32 * k).round() as u32).min(whole.0 - im.width()), ((y0 as f32 * k).round() as u32).min(whole.1 - im.height()));
        let s = (SEEN as f32 / im.width().max(im.height()) as f32).min(1.);
        let to = |n: u32| ((n as f32 * s) as u32).max(1);
        let small = if s < 1. { pixels::resized_rgba(&im, to(im.width()), to(im.height())) } else { im.clone() };
        let cut = CutOut::new(&small, stop).ok_or(Fault::Stopped)?;
        Ok(Photo { im, small, cut, whole, at, was: (w, h) })
    }
    pub fn size(&self) -> (u32, u32) {
        self.whole
    }
    pub fn cut(&mut self) -> &mut CutOut {
        &mut self.cut
    }
    /// What is seen of it, for the dialog: with what goes tinted, or without it.
    pub fn seen(&self, tinted: bool) -> Option<Vec<u8>> {
        let mut o = self.small.clone();
        self.cut.apply(&mut o);
        if tinted {
            for (p, was) in o.pixels_mut().zip(self.small.pixels()).filter(|(p, was)| p.0[3] < was.0[3]) {
                let stays = p.0[3] as u32 * 255 / was.0[3].max(1) as u32;
                // A grey of the photo is still seen below.
                let grey = (was.0[0] as u32 * 77 + was.0[1] as u32 * 150 + was.0[2] as u32 * 29) >> 8;
                for k in 0..3 {
                    let gone = (grey * 2 + TINT[k] as u32 * 3) / 5;
                    p.0[k] = ((was.0[k] as u32 * stays + gone * (255 - stays)) / 255) as u8;
                }
                p.0[3] = was.0[3];
            }
        }
        crate::image_write::fast_png(&o, o.width(), o.height())
    }
    /// The new picture, a PNG as large as the whole one: what was cropped is left empty. `None` if
    /// nothing is removed, or nothing is left.
    pub fn done(&self) -> Option<Vec<u8>> {
        if self.cut.sides() != (true, true) {
            return None;
        }
        let mut o = self.im.clone();
        self.cut.apply(&mut o);
        if o.dimensions() != self.whole {
            let mut all = RgbaImage::new(self.whole.0, self.whole.1);
            let (row, from) = (self.whole.0 as usize * 4, self.at.0 as usize * 4);
            let wide = o.width() as usize * 4;
            for (to, r) in all.chunks_exact_mut(row).skip(self.at.1 as usize).zip(o.chunks_exact(wide)) {
                to[from..from + wide].copy_from_slice(r);
            }
            o = all;
        }
        crate::image_write::png(&o, o.width(), o.height(), image::ExtendedColorType::Rgba8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const GO: AtomicBool = AtomicBool::new(false);

    /// A red disc on a pale wall, with something of the noise of a camera.
    fn photo(w: u32, h: u32) -> Vec<u8> {
        let im = image::RgbImage::from_fn(w, h, |x, y| {
            let n = (x.wrapping_mul(7919) ^ y.wrapping_mul(104_729)).wrapping_mul(2_654_435_761) >> 28;
            let (dx, dy) = (x as f32 / w as f32 - 0.5, (y as f32 - h as f32 / 2.) / w as f32);
            image::Rgb(if dx.hypot(dy) < 0.2 { [200, 40 + n as u8, 40] } else { [210 + n as u8, 214, 220] })
        });
        crate::image_write::jpeg_of(im.into(), 90).unwrap()
    }
    #[test]
    fn a_large_photo_ends_as_large_as_it_is_seen() {
        let b = photo(4000, 3000);
        let p = Photo::open(&b, [0.; 4], (300., 225.), &GO).unwrap();
        assert_eq!((p.was, p.size()), ((4000, 3000), (1600, 1200)));
        let png = p.done().unwrap();
        assert!(png.len() < 3 * b.len().max(1 << 20), "{} of {}", png.len(), b.len());
        let im = crate::image_read::decode(&png).unwrap().into_rgba8();
        assert_eq!((im.dimensions(), im.get_pixel(800, 600).0[3], im.get_pixel(20, 20).0), ((1600, 1200), 255, [0; 4]));
        assert_eq!(Photo::open(&b, [0.; 4], (9e3, 9e3), &GO).unwrap().size(), (2828, 2121));
        // In a large box, more; and one that is small already stays as it is.
        assert_eq!(Photo::open(&b, [0.; 4], (900., 675.), &GO).unwrap().size(), (2750, 2063));
        assert_eq!(Photo::open(&photo(640, 480), [0.; 4], (60., 45.), &GO).unwrap().size(), (640, 480));
    }
    #[test]
    fn what_is_cropped_is_empty_and_the_rest_stays_in_its_place() {
        let b = photo(800, 600);
        let p = Photo::open(&b, [0.25, 0.1, 0., 0.], (300., 200.), &GO).unwrap();
        let im = crate::image_read::decode(&p.done().unwrap()).unwrap().into_rgba8();
        assert_eq!((im.dimensions(), im.get_pixel(400, 300).0[3], im.get_pixel(552, 300).0[3], im.get_pixel(568, 300).0[3], im.get_pixel(100, 300).0[3]), ((800, 600), 255, 255, 0, 0));
    }
    #[test]
    fn what_cannot_be_done_is_said() {
        assert_eq!(Photo::open(b"<svg/>", [0.; 4], (1., 1.), &GO).err(), Some(Fault::NotPixels));
        // Only the header of one of 20,000 by 20,000.
        let mut b = photo(16, 16);
        let at = b.windows(2).position(|m| m == [0xFF, 0xC0]).unwrap();
        b[at + 5..at + 9].copy_from_slice(&[0x4E, 0x20, 0x4E, 0x20]);
        assert_eq!(Photo::open(&b, [0.; 4], (1., 1.), &GO).err(), Some(Fault::TooLarge));
        assert_eq!(Photo::open(&photo(64, 64), [0.; 4], (1., 1.), &AtomicBool::new(true)).err(), Some(Fault::Stopped));
        for clip in [[1.; 4], [-3., 0., 9., f32::NAN], [0.5, 0.5, 0.5, 0.5]] {
            let _ = Photo::open(&photo(33, 5), clip, (0., f32::INFINITY), &GO).map(|p| (p.done(), p.seen(true)));
        }
    }
}
