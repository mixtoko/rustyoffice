//! Pictures of a redacted PDF: a PDF keeps the whole picture and clips it, so what was cropped, or stays
//! out of its shape or of the page, is taken out of its pixels. Vector pictures go as pixels, without their
//! text or anything else they carry, and are covered if they say what must not be read.
use render::look::Filter;
use ooxml::light_sort::LightSort as _;
use super::Area;
use document::redact::{clean_jpeg, Secrets};
use image::{DynamicImage, ImageFormat};
use layout::Page;
use render::{image_read, metafile, Command, Fonts};
use render::figure::{Figure, Paint};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

type Bytes = Arc<Vec<u8>>;
/// Outlines, in fractions of the picture: only what is inside is seen.
type Mask = Vec<Vec<(f32, f32)>>;
/// Pixels per point of a vector picture.
const DETAIL: f32 = 3.;
const JPEG_QUALITY: u8 = 92;

pub struct Pictures<'a> {
    secrets: &'a Secrets,
    pub fonts: Option<Box<Fonts>>,
    /// What each one became, with the original, so that its address stays taken.
    #[allow(clippy::type_complexity)]
    done: HashMap<(usize, Vec<u32>), (Bytes, Option<Bytes>)>,
    /// Those that are still seen.
    seen: HashSet<usize>,
    /// Room for the copies of repeated ones.
    left: usize,
    /// How many were covered.
    pub covered: usize,
}

impl<'a> Pictures<'a> {
    pub fn new(secrets: &'a Secrets) -> Pictures<'a> {
        Pictures { secrets, fonts: None, done: HashMap::new(), seen: HashSet::new(), left: render::tiles::MOST_POINTS, covered: 0 }
    }
    pub fn seen(&self) -> usize {
        self.seen.len()
    }
    pub fn clean(&mut self, p: &mut Page) {
        render::tiles::apart(&mut p.commands, &mut self.left);
        let mut clips = vec![[0., 0., p.width, p.height]];
        for c in &mut p.commands {
            let clip = clips[clips.len() - 1];
            match c {
                Command::Clip { x, y, w, h } => clips.push([clip[0].max(*x), clip[1].max(*y), clip[2].min(*x + *w), clip[3].min(*y + *h)]),
                Command::EndClip if clips.len() > 1 => _ = clips.pop(),
                Command::Image { x, y, w, h, data, clip: crop } => {
                    let m = [*w, 0., 0., *h, *x, *y];
                    self.picture(data, crop, &mut Filter::default(), m, bounded(m, clip));
                }
                Command::Figure(g) => {
                    let Figure { contours, fill, .. } = &mut **g;
                    if let Some(Paint::Image { data, clip: crop, m, look, .. }) = fill {
                        let mut masks = bounded(*m, clip);
                        masks.push(contours.iter().map(|c| within(*m, &c.0)).collect());
                        self.picture(data, crop, look, *m, masks);
                    }
                }
                _ => {}
            }
        }
    }
    fn picture(&mut self, data: &mut Bytes, crop: &mut [f32; 4], look: &mut Filter, m: [f32; 6], mut masks: Vec<Mask>) {
        masks.retain(|k| !is_all(k));
        let size = [m[0].hypot(m[1]), m[2].hypot(m[3])];
        let points = masks.iter().flat_map(|k| k.iter().flat_map(|c| c.iter().flat_map(|p| [p.0, p.1]).chain([f32::NAN])).chain([f32::NAN]));
        let key = (Arc::as_ptr(data) as usize, crop.iter().copied().chain(size).chain(points).map(f32::to_bits).collect());
        if !self.done.contains_key(&key) {
            let r = self.safe(data, *crop, size, &masks);
            self.done.insert(key.clone(), (data.clone(), r));
        }
        *crop = [0.; 4];
        // A drawing never had it, and what covers something is never seen through.
        if metafile::is_metafile(data) || self.done[&key].1.is_none() {
            *look = Filter::default();
        }
        match &self.done[&key].1 {
            Some(b) => {
                self.seen.insert(key.0);
                *data = b.clone();
            }
            None => {
                self.covered += 1;
                *data = black();
            }
        }
    }
    /// The picture with only what is seen of it; nothing if it cannot be known or says what it must not.
    fn safe(&mut self, data: &Bytes, crop: [f32; 4], [w, h]: [f32; 2], masks: &[Mask]) -> Option<Bytes> {
        if ooxml::stand_in::of(data).is_some() {
            let seen = ooxml::stand_in::now(data).filter(|b| ooxml::stand_in::of(b).is_none())?;
            return self.safe(&seen, crop, [w, h], masks);
        }
        let crop = crop.map(|v| if v.is_finite() { v.clamp(0., 0.99) } else { 0. });
        if metafile::is_metafile(data) {
            let f = &mut **self.fonts.get_or_insert_with(Default::default);
            // All of it, also what is cropped or below something else.
            if self.secrets.within(&said(&metafile::read(data, f, w.max(1.), h.max(1.))?)) {
                return None;
            }
            let side = |v: f32| (v * DETAIL).clamp(1., 3000.) as u32;
            let png = metafile::png(data, f, side(w), side(h), crop)?;
            if masks.is_empty() {
                return Some(Arc::new(png));
            }
            return written(masked(image_read::decode(&png)?, masks), false);
        }
        let jpeg = image_read::format(data)? == ImageFormat::Jpeg;
        let (iw, ih) = image_read::dimensions(data)?;
        if crop == [0.; 4] && masks.is_empty() {
            // Any other format goes as pixels, not as it is.
            return Some(if jpeg { Arc::new(clean_jpeg(data)?) } else { data.clone() });
        }
        let im = image_read::decode(data)?;
        let from = |v: f32, n: u32| ((v * n as f32).ceil() as u32).min(n.saturating_sub(1));
        let (x, y) = (from(crop[0], iw), from(crop[1], ih));
        let (cw, ch) = (iw.saturating_sub(x + from(crop[2], iw)).max(1), ih.saturating_sub(y + from(crop[3], ih)).max(1));
        written(masked(im.crop_imm(x, y, cw, ch), masks), jpeg)
    }
}
/// The text of some commands, together: a vector picture may place each letter on its own.
pub fn said(v: &[Command]) -> String {
    v.iter().filter_map(|c| if let Command::Text { shape, .. } = c { Some(&*shape.text) } else { None }).collect()
}
/// Paints black the pixels that a picture has in some areas, and what a photo spreads from them to
/// the ones around: it is kept in squares, that share their colours. `m` places on the page what
/// `crop` leaves. What cannot be read becomes black.
pub(super) fn black_out(data: &mut Bytes, crop: &mut [f32; 4], m: [f32; 6], areas: &[Area], fonts: &mut Option<Box<Fonts>>) {
    if areas.is_empty() {
        return;
    }
    let inside = |b: Area, more: f32| areas.iter().any(|a| b[0] - more < a[2] && b[2] + more > a[0] && b[1] - more < a[3] && b[3] + more > a[1]);
    // Where a part of the picture is, in fractions of what is seen of it.
    let place = |u0: f32, v0: f32, u1: f32, v1: f32| {
        let p = [(u0, v0), (u1, v0), (u0, v1), (u1, v1)].map(|(u, v)| (m[0] * u + m[2] * v + m[4], m[1] * u + m[3] * v + m[5]));
        p.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)])
    };
    if ooxml::stand_in::of(data).is_some() {
        *data = ooxml::stand_in::now(data).filter(|b| ooxml::stand_in::of(b).is_none()).unwrap_or_else(black);
    }
    if metafile::is_metafile(data) {
        if !inside(place(0., 0., 1., 1.), 1.) {
            return;
        }
        let side = |v: f32| (v * DETAIL).clamp(1., 3000.) as u32;
        let f = &mut **fonts.get_or_insert_with(Default::default);
        let png = metafile::png(data, f, side(m[0].hypot(m[1])), side(m[2].hypot(m[3])), crop.map(|v| v.clamp(0., 0.99)));
        *data = png.map_or_else(black, Arc::new);
        *crop = [0.; 4];
    }
    let c = crop.map(|v| if v.is_finite() { v.clamp(0., 0.99) } else { 0. });
    let (sw, sh) = ((1. - c[0] - c[2]).max(0.01), (1. - c[1] - c[3]).max(0.01));
    // All of it, also what is cropped.
    if !inside(place(-c[0] / sw, -c[1] / sh, (1. - c[0]) / sw, (1. - c[1]) / sh), 1.) {
        return;
    }
    let r = (|| {
        let photo = image_read::format(data)? == ImageFormat::Jpeg;
        let im = image_read::decode(data)?;
        let (w, h) = (im.width() as usize, im.height() as usize);
        let ((bw, bh), spread) = if photo { squares(data) } else { ((1, 1), 0) };
        let u = |x: usize| (x as f32 / w as f32 - c[0]) / sw;
        let v = |y: usize| (y as f32 / h as f32 - c[1]) / sh;
        let mut any = false;
        let photo = photo && !im.color().has_alpha();
        let mut px = im.into_rgba8();
        // One pixel more around each square: the crop is rounded.
        for y in (0..h).step_by(bh) {
            let (y0, y1) = (y.saturating_sub(1), (y + bh + 1).min(h));
            if !inside(place(-c[0] / sw, v(y0), (1. - c[0]) / sw, v(y1)), 0.) {
                continue;
            }
            for x in (0..w).step_by(bw) {
                if inside(place(u(x.saturating_sub(1)), v(y0), u((x + bw + 1).min(w)), v(y1)), 0.) {
                    any = true;
                    for j in y.saturating_sub(spread)..(y + bh + spread).min(h) {
                        let at = |x: usize| (j * w + x) * 4;
                        let row = &mut px.as_mut()[at(x.saturating_sub(spread))..at((x + bw + spread).min(w))];
                        row.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[0, 0, 0, 255]));
                    }
                }
            }
        }
        if !any {
            return Some(None);
        }
        let im = DynamicImage::ImageRgba8(px);
        written(if photo { im.into_rgb8().into() } else { im }, photo).map(Some)
    })();
    match r {
        Some(None) => {}
        Some(Some(b)) => *data = b,
        None => (*data, *crop) = (black(), [0.; 4]),
    }
}
/// The squares a JPEG is made of, in pixels, and how far beyond them their colours reach.
fn squares(b: &[u8]) -> ((usize, usize), usize) {
    let mut i = 2;
    while let Some(&[0xFF, kind, hi, lo]) = b.get(i..i + 4) {
        if kind == 0xFF {
            i += 1;
            continue;
        }
        if matches!(kind, 0xC0..=0xCF) && !matches!(kind, 0xC4 | 0xC8 | 0xCC) {
            let n = b.get(i + 9).copied().unwrap_or(0) as usize;
            let f = (0..n).filter_map(|k| b.get(i + 11 + k * 3));
            let (x, y) = f.fold((1, 1), |m, f| (m.0.max(f >> 4), m.1.max(f & 15)));
            return if (x, y) == (1, 1) { ((8, 8), 0) } else { ((x.min(4) as usize * 8, y.min(4) as usize * 8), 4) };
        }
        i += 2 + u16::from_be_bytes([hi, lo]) as usize;
    }
    ((32, 32), 4)
}
pub(super) fn black() -> Bytes {
    static BLACK: std::sync::OnceLock<Bytes> = std::sync::OnceLock::new();
    BLACK.get_or_init(|| written(DynamicImage::new_rgb8(1, 1), false).unwrap_or_default()).clone()
}
fn written(im: DynamicImage, jpeg: bool) -> Option<Bytes> {
    let o = if jpeg && !im.color().has_alpha() { render::image_write::jpeg_of(im, JPEG_QUALITY) } else { render::image_write::png_of(&im) };
    o.map(Arc::new)
}

/// Points of the page as fractions of the picture that `m` places.
fn within(m: [f32; 6], v: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let d = m[0] * m[3] - m[1] * m[2];
    v.iter().map(|p| (p.0 - m[4], p.1 - m[5])).map(|(x, y)| ((x * m[3] - y * m[2]) / d, (y * m[0] - x * m[1]) / d)).filter(|p| p.0.is_finite() && p.1.is_finite()).collect()
}
/// What is seen through a rectangle of the page, if it is not all of it.
fn bounded(m: [f32; 6], [x0, y0, x1, y1]: [f32; 4]) -> Vec<Mask> {
    let inside = |u: f32, v: f32| {
        let (x, y) = (m[0] * u + m[2] * v + m[4], m[1] * u + m[3] * v + m[5]);
        x >= x0 - 0.5 && x <= x1 + 0.5 && y >= y0 - 0.5 && y <= y1 + 0.5
    };
    if inside(0., 0.) && inside(1., 0.) && inside(0., 1.) && inside(1., 1.) {
        return vec![];
    }
    let (x1, y1) = (x1.max(x0), y1.max(y0));
    vec![vec![within(m, &[(x0, y0), (x1, y0), (x1, y1), (x0, y1)])]]
}
/// A single outline that goes around everything.
fn is_all(k: &Mask) -> bool {
    let near = |p: &(f32, f32), c: (f32, f32)| (p.0 - c.0).abs() < 0.002 && (p.1 - c.1).abs() < 0.002;
    matches!(&k[..], [c] if (4..=5).contains(&c.len()) && [(0., 0.), (1., 0.), (0., 1.), (1., 1.)].iter().all(|q| c.iter().any(|p| near(p, *q))) && c.iter().all(|p| [(0., 0.), (1., 0.), (0., 1.), (1., 1.)].iter().any(|q| near(p, *q))))
}
/// Only the pixels inside every mask, and one more around so that its edge looks the same.
fn masked(im: DynamicImage, masks: &[Mask]) -> DynamicImage {
    if masks.is_empty() {
        return im;
    }
    let (w, h) = (im.width() as usize, im.height() as usize);
    let keep = |y: usize| {
        let mut row = vec![true; w];
        for k in masks {
            let mut here = vec![false; w];
            for d in [-1., 0., 1.] {
                let v = (y as f32 + 0.5 + d) / h as f32;
                let mut x: Vec<f32> = vec![];
                for c in k {
                    for (i, a) in c.iter().enumerate() {
                        let b = c[(i + 1) % c.len()];
                        if (a.1 <= v) != (b.1 <= v) {
                            x.push((a.0 + (v - a.1) / (b.1 - a.1) * (b.0 - a.0)) * w as f32);
                        }
                    }
                }
                x.light_sort_by(f32::total_cmp);
                for p in x.chunks_exact(2) {
                    let (a, b) = ((p[0] - 1.).floor().clamp(0., w as f32) as usize, (p[1] + 1.).ceil().clamp(0., w as f32) as usize);
                    here[a..b.max(a)].fill(true);
                }
            }
            row.iter_mut().zip(here).for_each(|(a, b)| *a &= b);
        }
        row
    };
    if im.color().has_alpha() {
        let mut im = im.into_rgba8();
        for (y, r) in im.chunks_exact_mut(w * 4).enumerate() {
            r.chunks_exact_mut(4).zip(keep(y)).filter(|x| !x.1).for_each(|x| x.0.fill(0));
        }
        return im.into();
    }
    let mut im = im.into_rgb8();
    for (y, r) in im.chunks_exact_mut(w * 3).enumerate() {
        r.chunks_exact_mut(3).zip(keep(y)).filter(|x| !x.1).for_each(|x| x.0.fill(255));
    }
    im.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Red on the left half and blue on the right.
    fn halves(f: ImageFormat) -> Bytes {
        let mut o = vec![];
        image::RgbImage::from_fn(64, 32, |x, _| image::Rgb(if x < 32 { [250, 0, 0] } else { [0, 0, 250] })).write_to(&mut std::io::Cursor::new(&mut o), f).unwrap();
        Arc::new(o)
    }
    fn count(b: &[u8], what: fn(&image::Rgb<u8>) -> bool) -> usize {
        image_read::decode(b).unwrap().into_rgb8().pixels().filter(|p| what(p)).count()
    }
    const RED: fn(&image::Rgb<u8>) -> bool = |p| p[0] > 100 && p[1] < 100 && p[2] < 100;
    const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="50"><title>NAME</title><text x="5" y="20">Zo</text><text x="25" y="20">raida</text><rect width="200" height="50" fill="#333"/></svg>"##;

    #[test]
    fn cropped_for_good() {
        let s = Secrets::new(["zoraida"]);
        let mut k = Pictures::new(&s);
        for f in [ImageFormat::Jpeg, ImageFormat::Png] {
            let d = halves(f);
            assert!(count(&d, RED) > 900);
            // Cropped, half out of the page, and inside a shape that only shows the right side.
            let cropped = Command::Image { x: 10., y: 10., w: 50., h: 50., data: d.clone(), clip: [0.6, 0., 0., 0.] };
            let out = Command::Image { x: -60., y: 10., w: 100., h: 50., data: d.clone(), clip: [0.; 4] };
            let m = [100., 0., 0., 50., 20., 20.];
            let shape = Command::Figure(Box::new(Figure { contours: vec![(vec![(80., 20.), (120., 45.), (80., 70.)], true)], fill: Some(Paint::Image { data: d.clone(), clip: [0.; 4], m, alpha: 1., look: Default::default() }), stroke: None }));
            let whole = Command::Image { x: 10., y: 10., w: 50., h: 50., data: d.clone(), clip: [0.; 4] };
            let mut p = Page { width: 300., height: 300., commands: vec![cropped, out, shape, whole], ..Default::default() };
            k.clean(&mut p);
            let of = |i: usize| match &p.commands[i] {
                Command::Image { data, clip, .. } => (data.clone(), *clip),
                Command::Figure(g) => match &g.fill {
                    Some(Paint::Image { data, clip, .. }) => (data.clone(), *clip),
                    _ => panic!(),
                },
                _ => panic!(),
            };
            for i in 0..3 {
                let (d, clip) = of(i);
                assert_eq!(clip, [0.; 4]);
                assert_eq!(count(&d, RED), 0, "{f:?} {i}");
                assert!(count(&d, |p| p[2] > 200 && p[0] < 60) > 100, "{f:?} {i}");
            }
            assert!(count(&of(3).0, RED) > 900);
        }
        assert_eq!((k.seen(), k.covered), (2, 0));
    }
    /// An EMF that writes each piece in its own record.
    fn emf(pieces: &[&str]) -> Vec<u8> {
        let words = |v: &[i32]| v.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>();
        let mut o = words(&[1, 108, 0, 0, 100, 100, 0, 0, 2646, 2646]);
        o.extend(b" EMF");
        o.extend(words(&[0x10000, 0, 0, 1, 0, 0, 0, 960, 960, 254, 254, 0, 0, 0, 0, 0]));
        for (i, s) in pieces.iter().enumerate() {
            let mut t = words(&[0, 0, 0, 0, 1, 0, 0, 10 + 20 * i as i32, 50, s.len() as i32, 76, 0, 0, 0, 0, 0, 0]);
            t.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
            t.resize(t.len().next_multiple_of(4), 0);
            o.extend(words(&[84, 8 + t.len() as i32]));
            o.extend(t);
        }
        o.extend(words(&[14, 20, 0, 16, 20]));
        o
    }
    #[test]
    fn metafiles_that_say_it() {
        let s = Secrets::new(["zoraida"]);
        let mut k = Pictures::new(&s);
        let image = |t: &[&str]| Command::Image { x: 10., y: 10., w: 100., h: 100., data: Arc::new(emf(t)), clip: [0.; 4] };
        let v = vec![image(&["Zo", "raida"]), image(&["Lo", "raida"])];
        // It is written in the PDF as text: it would be there.
        assert!(said(&metafile::expand(&v, &mut None).unwrap()).contains("Zoraida"));
        let mut p = Page { width: 300., height: 300., commands: v, ..Default::default() };
        k.clean(&mut p);
        assert_eq!((k.covered, k.seen()), (1, 1));
        assert!(metafile::expand(&p.commands, &mut None).is_none());
    }
    #[test]
    fn vector_pictures_go_as_pixels() {
        let s = Secrets::new(["zoraida"]);
        let mut k = Pictures::new(&s);
        let image = |t: String| Command::Image { x: 10., y: 10., w: 100., h: 25., data: Arc::new(t.into_bytes()), clip: [0.; 4] };
        // It says it below a rectangle; the second one only in what nobody sees; the third is broken.
        let mut p = Page { width: 300., height: 300., commands: vec![image(SVG.into()), image(SVG.replace("Zo<", "Lo<")), image("\u{1}\u{2}".into())], ..Default::default() };
        k.clean(&mut p);
        let d: Vec<Bytes> = p.commands.iter().map(|c| if let Command::Image { data, .. } = c { data.clone() } else { panic!() }).collect();
        assert!(d[0] == black() && d[2] == black() && d[1].starts_with(b"\x89PNG") && image_read::dimensions(&d[1]) == Some((300, 75)));
        assert_eq!((k.covered, k.seen()), (2, 1));
    }
}
