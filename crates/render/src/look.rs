//! Pictures with their brightness, contrast and colours changed. Whoever paints them changes the
//! pixels it has already decoded and scaled; only what needs a file gets another file.
use crate::canvas::MAX_PIXELS;
use crate::figure::{Figure, Paint};
use crate::Command;
use ooxml::picture::{Look, Tone};
use std::collections::HashSet;
use std::sync::Arc;

/// Changed files get no larger: it is enough for a page on paper.
const LARGEST: u32 = 2400;

/// A look to the thousandth, that can be compared and looked for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Filter([u8; 7]);
impl Filter {
    /// That of a picture; the colours of a drawing (a metafile) stay as they are.
    pub fn of(data: &[u8], l: &Look) -> Filter {
        if l.is_plain() || crate::metafile::is_metafile(data) { Filter::default() } else { (*l).into() }
    }
    pub fn is_plain(&self) -> bool {
        self.0 == [0; 7]
    }
    pub fn look(&self) -> Look {
        let v = |i: usize| i16::from_le_bytes([self.0[i], self.0[i + 1]]) as f32 / 1000.;
        let tone = match self.0[6] {
            0 => Tone::Color,
            1 => Tone::Grey,
            _ => Tone::BlackWhite,
        };
        Look { bright: v(0), contrast: v(2), alpha: 1. - v(4), tone }
    }
    /// Changes pixels, 0xAARRGGBB.
    pub fn apply(&self, px: &mut [u32]) {
        if self.is_plain() {
            return;
        }
        let l = self.look();
        let t = levels(&l);
        let alpha = (l.alpha * 256.).round() as u32;
        for p in px {
            let [a, r, g, b] = p.to_be_bytes();
            let c = match l.tone {
                Tone::Color => [r, g, b],
                _ => {
                    let y = ((r as u32 * 54 + g as u32 * 183 + b as u32 * 19) >> 8) as u8;
                    [if l.tone == Tone::Grey { y } else if y >= 128 { 255 } else { 0 }; 3]
                }
            };
            *p = u32::from_be_bytes([((a as u32 * alpha + 128) >> 8) as u8, t[c[0] as usize], t[c[1] as usize], t[c[2] as usize]]);
        }
    }
    /// The same with the bytes of each pixel: red, green, blue and alpha.
    pub fn apply_rgba(&self, px: &mut [u8]) {
        for q in px.chunks_exact_mut(4) {
            let mut p = [u32::from_be_bytes([q[3], q[0], q[1], q[2]])];
            self.apply(&mut p);
            let [a, r, g, b] = p[0].to_be_bytes();
            q.copy_from_slice(&[r, g, b, a]);
        }
    }
}
impl From<Look> for Filter {
    fn from(l: Look) -> Filter {
        let l = l.tidy();
        let v = |v: f32| ((v * 1000.).round() as i16).to_le_bytes();
        let (b, c, a) = (v(l.bright), v(l.contrast), v(1. - l.alpha));
        Filter([b[0], b[1], c[0], c[1], a[0], a[1], l.tone as u8])
    }
}

/// Paints a picture upright in its box. With its own colours, which is nearly always, it is the
/// simplest command: the others are no larger so that this one can have more.
pub fn command([x, y, w, h]: [f32; 4], data: Arc<Vec<u8>>, clip: [f32; 4], look: Filter) -> Command {
    if look.is_plain() {
        return Command::Image { x, y, w, h, data, clip };
    }
    let fill = Paint::Image { data, clip, m: [w, 0., 0., h, x, y], alpha: 1., look };
    Command::Figure(Box::new(Figure { contours: vec![(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true)], fill: Some(fill), stroke: None }))
}

/// What may be spent in one document on changing pictures, beyond once for each: a small file can
/// ask for a huge picture a thousand times, each with a look of its own.
pub struct Budget {
    seen: HashSet<usize>,
    pixels: u64,
}
impl Default for Budget {
    fn default() -> Budget {
        Budget { seen: HashSet::new(), pixels: 512_000_000 }
    }
}
impl Budget {
    /// The look it can have: once it is all spent, that of the file. The pictures have to live
    /// for as long as this does.
    pub fn allows(&mut self, data: &Arc<Vec<u8>>, f: Filter) -> Filter {
        if f.is_plain() || self.seen.insert(Arc::as_ptr(data) as usize) {
            return f;
        }
        let n = crate::image_read::dimensions(data).map_or(0, |(w, h)| w as u64 * h as u64).max(10_000);
        if n > self.pixels {
            return Filter::default();
        }
        self.pixels -= n;
        f
    }
}

/// The file as it has to be seen, for those who need a file. One that cannot be read stays as it is.
pub fn adjusted(data: &Arc<Vec<u8>>, f: Filter) -> Arc<Vec<u8>> {
    if f.is_plain() {
        return data.clone();
    }
    change(data, f).map_or_else(|| data.clone(), Arc::new)
}

/// What each level becomes with that brightness and contrast, as Office and LibreOffice do.
fn levels(l: &Look) -> [u8; 256] {
    let slope = ooxml::picture::slope(l.contrast);
    let off = (l.bright * 255.).round();
    std::array::from_fn(|i| ((i as f32 + off / 2. - 128.) * slope + 128. + off / 2.) as u8)
}

fn change(b: &[u8], f: Filter) -> Option<Vec<u8>> {
    let (w, h) = crate::image_read::dimensions(b)?;
    if w as u64 * h as u64 > MAX_PIXELS {
        return None;
    }
    let mut im = crate::image_read::decode(b)?;
    if w.max(h) > LARGEST {
        let k = LARGEST as f64 / w.max(h) as f64;
        let side = |n: u32| ((n as f64 * k).round() as u32).max(1);
        im = crate::image_write::resized(im, side(w), side(h));
    }
    let photo = b.starts_with(&[0xFF, 0xD8]) && f.look().alpha >= 1.;
    let mut p = im.into_rgba8();
    f.apply_rgba(&mut p);
    let im = image::DynamicImage::from(p);
    if photo { crate::image_write::jpeg_of(im, 92) } else { crate::image_write::png_of(&im) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(c: [u8; 4]) -> Arc<Vec<u8>> {
        Arc::new(crate::image_write::png(&c.repeat(12), 4, 3, image::ExtendedColorType::Rgba8).unwrap())
    }
    fn pixel(d: &Arc<Vec<u8>>, l: Look) -> [u8; 4] {
        crate::image_read::decode(&adjusted(d, l.into())).unwrap().into_rgba8().get_pixel(1, 1).0
    }
    #[test]
    fn each_change() {
        let d = png([200, 100, 50, 255]);
        let l = Look::default();
        assert!(Arc::ptr_eq(&adjusted(&d, l.into()), &d), "with nothing to change, the same");
        assert_eq!(pixel(&d, Look { bright: 0.2, ..l }), [251, 151, 101, 255]);
        assert_eq!(pixel(&d, Look { bright: -0.4, ..l }), [98, 0, 0, 255]);
        assert_eq!(pixel(&d, Look { contrast: -1., ..l }), [128, 127, 127, 255]);
        assert_eq!(pixel(&d, Look { contrast: 0.5, ..l }), [255, 72, 0, 255]);
        let y = (200 * 54 + 100 * 183 + 50 * 19) / 256;
        assert_eq!(pixel(&d, Look { tone: Tone::Grey, ..l }), [y as u8, y as u8, y as u8, 255]);
        assert_eq!(pixel(&d, Look { tone: Tone::BlackWhite, ..l }), [0, 0, 0, 255]);
        assert_eq!(pixel(&d, Look { alpha: 0.5, ..l }), [200, 100, 50, 128]);
        let bad = Arc::new(b"not a picture".to_vec());
        assert!(Arc::ptr_eq(&adjusted(&bad, Look { bright: 0.1, ..l }.into()), &bad));
    }
    #[test]
    fn small_and_exact() {
        for bright in [-1., -0.401, 0., 0.7, 1.] {
            for tone in [Tone::Color, Tone::Grey, Tone::BlackWhite] {
                for alpha in [0., 0.123, 1.] {
                    let l = Look { bright, contrast: -bright, tone, alpha };
                    let b = Filter::from(l).look();
                    assert!((b.bright - l.bright).abs() < 1e-5 && (b.contrast - l.contrast).abs() < 1e-5 && (b.alpha - l.alpha).abs() < 1e-5 && b.tone == tone, "{l:?} {b:?}");
                }
            }
        }
        assert!(Filter::from(Look::default()).is_plain());
        // There are thousands of them in a page.
        assert!(size_of::<Command>() <= 48, "{}", size_of::<Command>());
    }
    #[test]
    fn a_look_too_many() {
        let d = Arc::new(crate::image_write::png(&vec![0; 8000 * 8000], 8000, 8000, image::ExtendedColorType::L8).unwrap());
        let other = png([1, 2, 3, 255]);
        let mut b = Budget::default();
        let looks = (1..1000).map(|i| Filter::from(Look { alpha: i as f32 / 1000., ..Look::default() }));
        assert_eq!(looks.clone().filter(|f| !b.allows(&d, *f).is_plain()).count(), 9);
        assert!(!b.allows(&other, looks.last().unwrap()).is_plain(), "each picture has at least one");
    }
}
