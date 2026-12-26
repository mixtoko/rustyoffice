//! Pictures with their brightness, contrast and colours changed. Whoever paints them changes the
//! pixels it has already decoded and scaled; only what needs a file gets another file.
use crate::canvas::MAX_PIXELS;
use crate::figure::{Figure, Paint};
use crate::Command;
use image::DynamicImage;
use ooxml::picture::{Look, Tone};
use std::collections::HashSet;
use std::sync::Arc;

/// Changed files get no larger: it is enough for a page on paper.
const LARGEST: u32 = 2400;

/// A look to the thousandth, that can be compared and looked for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Filter([u8; 22]);
impl Filter {
    /// That of a picture; the colours of a drawing (a metafile) stay as they are.
    pub fn of(data: &[u8], l: &Look) -> Filter {
        if l.is_plain() || crate::metafile::is_metafile(data) { Filter::default() } else { (*l).into() }
    }
    pub fn is_plain(&self) -> bool {
        self.0 == [0; 22]
    }
    /// What is done to the pixels of the file, before they are scaled: only a transparent colour,
    /// that has to be exactly that one. And the rest, that is done to those that are seen.
    pub fn split(&self) -> (Filter, Filter) {
        let (mut first, mut then) = (Filter::default(), *self);
        first.0[7..11].copy_from_slice(&self.0[7..11]);
        then.0[7..11].fill(0);
        (first, then)
    }
    /// With more or less red, green and blue (per cent of the whole) and that gamma (per cent too),
    /// which only LibreOffice has.
    pub fn toned(mut self, rgb: [i8; 3], gamma: u16) -> Filter {
        self.0[11..14].copy_from_slice(&rgb.map(|v| v.clamp(-100, 100) as u8));
        self.0[14..16].copy_from_slice(&(gamma.clamp(1, 1000) as i16 - 100).to_le_bytes());
        self
    }
    /// What each level becomes, for red, green and blue.
    fn levels(&self) -> [[u8; 256]; 3] {
        let l = self.look();
        let slope = ooxml::picture::slope(l.contrast);
        let off = (l.bright * 255.).round();
        let gamma = 100. / (i16::from_le_bytes([self.0[14], self.0[15]]) as f32 + 100.);
        std::array::from_fn(|k| {
            let more = self.0[11 + k] as i8 as f32 * 2.55;
            std::array::from_fn(|i| {
                let v = (i as f32 + off / 2. - 128.) * slope + 128. + off / 2. + more;
                (if gamma == 1. { v } else { (v.clamp(0., 255.) / 255.).powf(gamma) * 255. + 0.5 }) as u8
            })
        })
    }
    fn clear(&self) -> Option<[u8; 3]> {
        (self.0[7] == 1).then(|| [self.0[8], self.0[9], self.0[10]])
    }
    /// The picture of a file without its transparent colour. In a JPEG a flat colour is not read
    /// the same to the last level by every program.
    pub fn cleared(&self, file: &[u8], im: DynamicImage) -> DynamicImage {
        let Some(c) = self.clear() else { return im };
        let near = if file.starts_with(&[0xFF, 0xD8]) { 2 } else { 0 };
        let mut p = im.into_rgba8();
        for q in p.chunks_exact_mut(4) {
            if (0..3).all(|k| q[k].abs_diff(c[k]) <= near) {
                q[3] = 0;
            }
        }
        p.into()
    }
    /// At another size. The colour that was made transparent does not tinge the pixels beside it.
    pub fn resized(&self, im: DynamicImage, w: u32, h: u32) -> DynamicImage {
        let Some(c) = self.clear() else { return crate::image_write::resized(im, w, h) };
        let mut p = im.into_rgba8();
        for q in p.chunks_exact_mut(4).filter(|q| q[3] < 255) {
            let a = q[3] as u32;
            q[..3].iter_mut().for_each(|v| *v = ((*v as u32 * a + 127) / 255) as u8);
        }
        let mut p = crate::image_write::resized(p.into(), w, h).into_rgba8();
        for q in p.chunks_exact_mut(4).filter(|q| q[3] < 255) {
            match q[3] as u32 {
                0 => q[..3].copy_from_slice(&c),
                a => q[..3].iter_mut().for_each(|v| *v = ((*v as u32 * 255 + a / 2) / a).min(255) as u8),
            }
        }
        p.into()
    }
    pub fn look(&self) -> Look {
        let v = |i: usize| i16::from_le_bytes([self.0[i], self.0[i + 1]]) as f32 / 1000.;
        let tone = match self.0[6] {
            0 => Tone::Color,
            1 => Tone::Grey,
            2 => Tone::BlackWhite,
            _ => {
                let c = |i: usize| [self.0[i], self.0[i + 1], self.0[i + 2]];
                Tone::Two(c(16), c(19))
            }
        };
        Look { bright: v(0), contrast: v(2), alpha: 1. - v(4), tone, clear: self.clear() }
    }
    /// Changes pixels, 0xAARRGGBB; all but the transparent colour.
    pub fn apply(&self, px: &mut [u32]) {
        if self.split().1.is_plain() {
            return;
        }
        let l = self.look();
        let [tr, tg, tb] = self.levels();
        let alpha = (l.alpha * 256.).round() as u32;
        for p in px {
            let [a, r, g, b] = p.to_be_bytes();
            let c = match l.tone {
                Tone::Color => [r, g, b],
                Tone::Two(from, to) => {
                    let y = (r as i32 * 54 + g as i32 * 183 + b as i32 * 19) >> 8;
                    let part = |a: u8, b: u8| (a as i32 + ((b as i32 - a as i32) * y + 127).div_euclid(255)) as u8;
                    std::array::from_fn(|k| part(from[k], to[k]))
                }
                _ => {
                    let y = ((r as u32 * 76 + g as u32 * 151 + b as u32 * 29) >> 8) as u8;
                    [if l.tone == Tone::Grey { y } else if y >= 128 { 255 } else { 0 }; 3]
                }
            };
            *p = u32::from_be_bytes([((a as u32 * alpha + 128) >> 8) as u8, tr[c[0] as usize], tg[c[1] as usize], tb[c[2] as usize]]);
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
        let [r, g, blue] = l.clear.unwrap_or_default();
        let (tone, two) = match l.tone {
            Tone::Color => (0, Default::default()),
            Tone::Grey => (1, Default::default()),
            Tone::BlackWhite => (2, Default::default()),
            Tone::Two(a, b) => (3, (a, b)),
        };
        let ([r0, g0, b0], [r1, g1, b1]) = two;
        Filter([b[0], b[1], c[0], c[1], a[0], a[1], tone, l.clear.is_some() as u8, r, g, blue, 0, 0, 0, 0, 0, r0, g0, b0, r1, g1, b1])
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
    change(data, f, [0.; 4]).map_or_else(|| data.clone(), Arc::new)
}

/// Those written in a format that knows of no transparent colour: the pictures without theirs, as
/// PNG. Each one is read again, so there is an end to them.
pub struct Clearing(u64);
impl Default for Clearing {
    fn default() -> Clearing {
        Clearing(512_000_000)
    }
}
impl Clearing {
    /// Nothing if it cannot be read, or there have been too many.
    pub fn of(&mut self, data: &[u8], colour: [u8; 3]) -> Option<Vec<u8>> {
        let (w, h) = crate::image_read::dimensions(data)?;
        self.0 = self.0.checked_sub((w as u64 * h as u64).max(10_000))?;
        change(data, Look { clear: Some(colour), ..Look::default() }.into(), [0.; 4])
    }
    /// The same of one whose crop or whose looks cannot be said either: only what is seen of it, as it is seen.
    pub fn seen(&mut self, data: &[u8], clip: [f32; 4], f: Filter) -> Option<Vec<u8>> {
        let (w, h) = crate::image_read::dimensions(data)?;
        self.0 = self.0.checked_sub((w as u64 * h as u64).max(10_000))?;
        change(data, f, clip)
    }
}

fn change(b: &[u8], f: Filter, clip: [f32; 4]) -> Option<Vec<u8>> {
    let (w, h) = crate::image_read::dimensions(b)?;
    if w as u64 * h as u64 > MAX_PIXELS {
        return None;
    }
    let mut im = f.cleared(b, crate::image_read::decode(b)?);
    let (mut w, mut h) = (im.width().max(1), im.height().max(1));
    if clip != [0.; 4] {
        let [l, t, r, d] = clip.map(|c| if c.is_finite() { c.clamp(0., 1.) } else { 0. });
        let at = |k: f32, n: u32| ((k * n as f32).round() as u32).min(n - 1);
        let end = |k: f32, n: u32, from: u32| (((1. - k) * n as f32).round() as u32).clamp(from + 1, n) - from;
        let (x, y) = (at(l, w), at(t, h));
        (w, h) = (end(r, w, x), end(d, h, y));
        im = im.crop_imm(x, y, w, h);
    }
    if w.max(h) > LARGEST {
        let k = LARGEST as f64 / w.max(h) as f64;
        let side = |n: u32| ((n as f64 * k).round() as u32).max(1);
        im = f.resized(im, side(w), side(h));
    }
    let photo = b.starts_with(&[0xFF, 0xD8]) && f.look().alpha >= 1. && f.clear().is_none();
    let mut p = im.into_rgba8();
    f.apply_rgba(&mut p);
    let im = DynamicImage::from(p);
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
        let y = (200 * 76 + 100 * 151 + 50 * 29) / 256;
        assert_eq!(pixel(&d, Look { tone: Tone::Grey, ..l }), [y as u8, y as u8, y as u8, 255]);
        assert_eq!(pixel(&d, Look { tone: Tone::BlackWhite, ..l }), [0, 0, 0, 255]);
        assert_eq!(pixel(&d, Look { alpha: 0.5, ..l }), [200, 100, 50, 128]);
        let bad = Arc::new(b"not a picture".to_vec());
        assert!(Arc::ptr_eq(&adjusted(&bad, Look { bright: 0.1, ..l }.into()), &bad));
    }
    #[test]
    fn the_colours_only_libreoffice_changes() {
        let d = png([200, 100, 50, 255]);
        let seen = |rgb, gamma| crate::image_read::decode(&adjusted(&d, Filter::default().toned(rgb, gamma))).unwrap().into_rgba8().get_pixel(1, 1).0;
        assert_eq!(seen([20, -20, 0], 100), [251, 49, 50, 255]);
        assert_eq!(seen([0; 3], 200), [226, 160, 113, 255]);
        assert!(Filter::default().toned([0; 3], 100).is_plain());
        // What is done before scaling does not change them twice.
        assert!(Filter::default().toned([5, 0, 0], 100).split().0.is_plain());
    }
    /// Two columns of the colour and two that nearly are, and what they are when seen.
    #[test]
    fn only_what_is_seen() {
        let im = image::RgbaImage::from_fn(40, 20, |x, y| image::Rgba([x as u8, y as u8, 0, 255]));
        let d = crate::image_write::png_of(&im.into()).unwrap();
        let read = |b: Vec<u8>| crate::image_read::decode(&b).unwrap().into_rgba8();
        let p = read(Clearing::default().seen(&d, [0.25, 0.1, 0.25, 0.], Filter::default()).unwrap());
        assert_eq!((p.dimensions(), p[(0, 0)].0, p[(19, 17)].0), ((20, 18), [10, 2, 0, 255], [29, 19, 0, 255]));
        for clip in [[0.99, 0.99, 0.99, 0.99], [1., 0., 0., 0.], [f32::NAN, -3., 9., 0.]] {
            read(Clearing::default().seen(&d, clip, Filter::default()).unwrap());
        }
        assert!(Clearing(0).seen(&d, [0.; 4], Filter::default()).is_none());
    }
    #[test]
    fn two_tones() {
        let two = |a, b| Look { tone: Tone::Two(a, b), ..Look::default() };
        let l = two([0, 0, 96], [255, 224, 192]);
        assert_eq!(pixel(&png([0, 0, 0, 255]), l), [0, 0, 96, 255]);
        assert_eq!(pixel(&png([255, 255, 255, 128]), l), [255, 224, 192, 128]);
        let [r, g, b, _] = pixel(&png([128, 128, 128, 255]), two([200, 0, 0], [0, 0, 100]));
        assert!(r.abs_diff(100) < 2 && g == 0 && b.abs_diff(50) < 2, "{r} {g} {b}");
        let f: Filter = l.into();
        assert_eq!(f.look(), l);
        assert_ne!(f, two([0, 0, 96], [255, 224, 193]).into());
    }
    #[test]
    fn a_transparent_colour() {
        let l = Look { clear: Some([255, 255, 255]), ..Look::default() };
        let (gone, near, ink) = ([255, 255, 255, 255], [254, 255, 255, 255], [20, 40, 200, 255]);
        let png = |v: &[[u8; 4]]| Arc::new(crate::image_write::png(v.as_flattened(), v.len() as u32, 1, image::ExtendedColorType::Rgba8).unwrap());
        let d = png(&[gone, near, ink, gone]);
        let p = crate::image_read::decode(&adjusted(&d, l.into())).unwrap().into_rgba8();
        assert_eq!([0, 1, 2, 3].map(|x| p.get_pixel(x, 0).0[3]), [0, 255, 255, 0], "exactly that one");
        // With other changes, the colour is that of the file.
        let p = crate::image_read::decode(&adjusted(&d, Look { bright: -0.4, ..l }.into())).unwrap().into_rgba8();
        assert_eq!((p.get_pixel(0, 0).0[3], p.get_pixel(2, 0).0), (0, [0, 0, 98, 255]));
        // On screen, over green, at its size and at half of it.
        let seen = |look: Look, w: usize| {
            let mut px = vec![0x00FF00u32; w];
            crate::Painter::default().paint(&mut crate::Canvas::new(&mut px, w, 1), &[command([0., 0., w as f32, 1.], d.clone(), [0.; 4], look.into())], 1., 0., 0.);
            px.iter().map(|p| p & 0xFFFFFF).collect::<Vec<_>>()
        };
        assert_eq!(seen(l, 4), [0x00FF00, 0xFEFFFF, 0x1428C8, 0x00FF00]);
        assert_eq!(seen(Look::default(), 4)[0], 0xFFFFFF);
        let half = seen(l, 2)[1];
        assert!([(16, 10), (8, 148), (0, 100)].iter().all(|(d, v)| (half >> d & 255).abs_diff(*v) <= 2), "half of the ink and none of the white: {half:06X}");
    }
    #[test]
    fn a_flat_colour_of_a_photo() {
        let im = image::RgbImage::from_fn(64, 64, |x, _| image::Rgb(if x < 32 { [250, 251, 249] } else { [30, 60, 90] }));
        let d = Arc::new(crate::image_write::jpeg_of(im.into(), 90).unwrap());
        let p = crate::image_read::decode(&adjusted(&d, Look { clear: Some([251, 250, 249]), ..Look::default() }.into())).unwrap().into_rgba8();
        assert_eq!((p.get_pixel(4, 4).0[3], p.get_pixel(60, 4).0[3]), (0, 255));
        let mut c = Clearing(6000);
        assert!(c.of(b"no picture", [0; 3]).is_none() && c.of(&d, [0; 3]).is_none(), "more than what is left");
        assert!(Clearing::default().of(&d, [0; 3]).unwrap().starts_with(b"\x89PNG"));
    }
    #[test]
    fn small_and_exact() {
        for bright in [-1., -0.401, 0., 0.7, 1.] {
            for tone in [Tone::Color, Tone::Grey, Tone::BlackWhite] {
                for alpha in [0., 0.123, 1.] {
                    let l = Look { bright, contrast: -bright, tone, alpha, clear: Some([1, 2, 3]).filter(|_| alpha > 0.) };
                    let b = Filter::from(l).look();
                    assert!((b.bright - l.bright).abs() < 1e-5 && (b.contrast - l.contrast).abs() < 1e-5 && (b.alpha - l.alpha).abs() < 1e-5 && b.tone == tone && b.clear == l.clear, "{l:?} {b:?}");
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
