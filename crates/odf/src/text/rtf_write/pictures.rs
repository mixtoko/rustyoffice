//! Pictures: PNG and JPEG and the metafiles of Windows as they are; the rest, as PNG.
use super::*;

pub struct Picture {
    /// Its words, without its size on paper, and its bytes in hexadecimal.
    words: String,
    hex: String,
}

fn hex(b: &[u8]) -> String {
    const D: &[u8; 16] = b"0123456789abcdef";
    let mut o = String::with_capacity(b.len() * 2 + b.len() / 64 + 1);
    for l in b.chunks(64) {
        for x in l {
            o.push(D[(x >> 4) as usize] as char);
            o.push(D[(x & 15) as usize] as char);
        }
        o.push('\n');
    }
    o
}
fn read(b: &[u8]) -> Option<Picture> {
    let pixels = |b: &[u8]| render::image_read::dimensions(b).map(|(w, h)| format!("\\picw{w}\\pich{h}"));
    if b.starts_with(b"\x89PNG") {
        return Some(Picture { words: format!("\\pngblip{}", pixels(b)?), hex: hex(b) });
    }
    if b.starts_with(&[0xFF, 0xD8]) {
        return Some(Picture { words: format!("\\jpegblip{}", pixels(b)?), hex: hex(b) });
    }
    let millimetres = |b: &[u8]| render::metafile::size(b).map(|(w, h)| format!("\\picw{}\\pich{}", (w * 2540. / 72.).round() as i64, (h * 2540. / 72.).round() as i64));
    if b.get(40..44) == Some(b" EMF") {
        return Some(Picture { words: format!("\\emfblip{}", millimetres(b)?), hex: hex(b) });
    }
    if b.starts_with(&[0xD7, 0xCD, 0xC6, 0x9A]) && b.len() > 40 {
        // Without the header that says its size, which goes in the words.
        return Some(Picture { words: format!("\\wmetafile8{}", millimetres(b)?), hex: hex(&b[22..]) });
    }
    let png = render::metafile::any_as_png(b)?;
    Some(Picture { words: format!("\\pngblip{}", pixels(&png)?), hex: hex(&png) })
}

impl RtfWriter<'_> {
    /// `\pict` of a picture of the document, at that size in points.
    pub(super) fn pict(&mut self, middle: usize, w: f32, h: f32, properties: &str) -> Option<String> {
        let d = self.d;
        let p = self.pictures.entry(middle).or_insert_with(|| d.media.get(middle).and_then(|m| read(&m.1).filter(|_| !crate::outside::is(&m.1))));
        let Some(p) = p else {
            self.warn("Alguna imagen no se pudo guardar en RTF.");
            return None;
        };
        let more = if properties.is_empty() { String::new() } else { format!("{{\\*\\picprop{properties}}}") };
        Some(format!("{{\\pict{more}{}\\picwgoal{}\\pichgoal{}\n{}}}", p.words, tw(w).max(1), tw(h).max(1), p.hex))
    }
    /// One in the text with something cut: the size is that of the whole picture.
    pub(super) fn cropped(&mut self, middle: usize, clip: &[f64; 4], s: &crate::slides::model::Shape) {
        let clip = clip.map(|c| c.clamp(-2., 0.95));
        let left = [(1. - clip[0] - clip[2]).max(0.02), (1. - clip[1] - clip[3]).max(0.02)];
        let (w, h) = ((s.bbox.w as f64 / 12_700. / left[0]) as f32, (s.bbox.h as f64 / 12_700. / left[1]) as f32);
        let mut cut = String::new();
        for (k, name) in ["cropl", "cropt", "cropr", "cropb"].iter().enumerate() {
            let _ = write!(cut, "\\pic{name}{}", (clip[k] * if k % 2 == 0 { w } else { h } as f64 * 20.).round() as i64);
        }
        let alt = s.description.as_deref().filter(|d| !d.is_empty()).map(|d| shapes::words("wzDescription", d)).unwrap_or_default();
        if let Some(p) = self.pict(middle, w.min(1580.), h.min(1580.), &alt) {
            let changed = self.changed();
            let _ = write!(self.o, "{{{changed}{{\\*\\shppict{}}}}}", p.replacen("\\picwgoal", &format!("{cut}\\picwgoal"), 1));
        }
    }
    pub(super) fn image(&mut self, im: &Image) {
        let washout = if im.washout { shapes::property("pictureContrast", 19_661) + &shapes::property("pictureBrightness", 22_938) } else { String::new() };
        let Some(a) = &im.anchor else {
            let alt = if im.description.is_empty() { String::new() } else { shapes::words("wzDescription", &im.description) };
            if let Some(p) = self.pict(im.middle, im.width, im.height, &(alt + &washout)) {
                let changed = self.changed();
                let _ = write!(self.o, "{{{changed}{{\\*\\shppict{p}}}}}");
            }
            return;
        };
        let Some(p) = self.pict(im.middle, im.width, im.height, "") else { return };
        let more = format!("{}{}{}{washout}", shapes::unseen(&im.kept.word), shapes::property("shapeType", 75), shapes::raw("pib", &p));
        self.shape(a, (im.width, im.height), "", &im.description, &more, None);
    }
}
