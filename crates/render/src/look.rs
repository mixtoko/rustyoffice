//! Pictures with their brightness, contrast and colours changed. The changed copy is made once
//! and shared while someone shows it; one with nothing to change is given back as it is.
use crate::canvas::MAX_PIXELS;
use ooxml::picture::{Look, Tone};
use std::sync::{Arc, Mutex, Weak};

/// Changed pictures get no larger: it is enough for a page on paper, and they are kept in memory.
const LARGEST: u32 = 2400;

struct Made {
    from: Weak<Vec<u8>>,
    look: Look,
    to: Weak<Vec<u8>>,
}
static MADE: Mutex<Vec<Made>> = Mutex::new(Vec::new());

/// The picture as it has to be seen. One that cannot be read stays as it is.
pub fn adjusted(data: &Arc<Vec<u8>>, look: &Look) -> Arc<Vec<u8>> {
    let look = look.tidy();
    if look.is_plain() {
        return data.clone();
    }
    let known = |v: &mut Vec<Made>| {
        v.retain(|m| m.from.strong_count() > 0 && m.to.strong_count() > 0);
        v.iter().find(|m| m.look == look && std::ptr::eq(m.from.as_ptr(), Arc::as_ptr(data))).and_then(|m| m.to.upgrade())
    };
    if let Some(d) = MADE.lock().ok().and_then(|mut v| known(&mut v)) {
        return d;
    }
    let Some(new) = change(data, &look).map(Arc::new) else { return data.clone() };
    if let Ok(mut v) = MADE.lock() {
        // Another thread may have made it in the meantime.
        if let Some(d) = known(&mut v) {
            return d;
        }
        v.push(Made { from: Arc::downgrade(data), look, to: Arc::downgrade(&new) });
    }
    new
}

/// What each level becomes with that brightness and contrast, as Office and LibreOffice do.
fn levels(l: &Look) -> [u8; 256] {
    let c = l.contrast * 100.;
    let slope = if c >= 0. { 128. / (128. - 1.27 * c) } else { (128. + 1.27 * c) / 128. };
    let off = (l.bright * 255.).round();
    std::array::from_fn(|i| ((i as f32 + off / 2. - 128.) * slope + 128. + off / 2.).round().clamp(0., 255.) as u8)
}

fn change(b: &[u8], l: &Look) -> Option<Vec<u8>> {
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
    let photo = b.starts_with(&[0xFF, 0xD8]) && l.alpha >= 1.;
    let t = levels(l);
    let mut p = im.into_rgba8();
    for q in p.pixels_mut() {
        if l.tone != Tone::Color {
            let mut y = ((q[0] as u32 * 54 + q[1] as u32 * 183 + q[2] as u32 * 19) >> 8) as u8;
            if l.tone == Tone::BlackWhite {
                y = if y >= 128 { 255 } else { 0 };
            }
            (q[0], q[1], q[2]) = (y, y, y);
        }
        for c in 0..3 {
            q[c] = t[q[c] as usize];
        }
        if l.alpha < 1. {
            q[3] = (q[3] as f32 * l.alpha).round() as u8;
        }
    }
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
        crate::image_read::decode(&adjusted(d, &l)).unwrap().into_rgba8().get_pixel(1, 1).0
    }
    #[test]
    fn each_change() {
        let d = png([200, 100, 50, 255]);
        let l = Look::default();
        assert!(Arc::ptr_eq(&adjusted(&d, &l), &d), "with nothing to change, the same");
        assert_eq!(pixel(&d, Look { bright: 0.2, ..l }), [251, 151, 101, 255]);
        assert_eq!(pixel(&d, Look { bright: -0.4, ..l }), [98, 0, 0, 255]);
        assert_eq!(pixel(&d, Look { contrast: -1., ..l }), [129, 128, 127, 255]);
        assert_eq!(pixel(&d, Look { contrast: 0.5, ..l }), [255, 72, 0, 255]);
        let y = (200 * 54 + 100 * 183 + 50 * 19) / 256;
        assert_eq!(pixel(&d, Look { tone: Tone::Grey, ..l }), [y as u8, y as u8, y as u8, 255]);
        assert_eq!(pixel(&d, Look { tone: Tone::BlackWhite, ..l }), [0, 0, 0, 255]);
        assert_eq!(pixel(&d, Look { alpha: 0.5, ..l }), [200, 100, 50, 128]);
        // Made once while it is in use, and forgotten after.
        let g = Look { bright: 0.1, ..l };
        let a = adjusted(&d, &g);
        assert!(Arc::ptr_eq(&a, &adjusted(&d, &g)));
        let other = png([200, 100, 50, 255]);
        assert!(!Arc::ptr_eq(&a, &adjusted(&other, &g)));
        let bad = Arc::new(b"not a picture".to_vec());
        assert!(Arc::ptr_eq(&adjusted(&bad, &g), &bad));
    }
}
