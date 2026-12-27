//! Clipboard formats shared by every system. What is copied carries its text, already known, and
//! other formats (HTML, PNG, shapes) that are made only when another program asks for them, once,
//! outside the window's thread where the system allows it. Pasting reads through `Source`, which
//! each system implements, so the app decides what to take without knowing where it runs.
//! Also the conversions some systems need: Windows' "HTML Format" header and DIB bitmaps.
use std::sync::{Arc, OnceLock};

pub const HTML: &str = "text/html";
/// Rich text for programs that take it before HTML.
pub const RTF: &str = "text/rtf";
pub const PNG: &str = "image/png";
/// Shapes from RustyImpress or RustyDraw, to paste them still editable in another window.
pub const SHAPES: &str = "application/x-rustyoffice-shapes";
/// Images other programs offer, in the order they are preferred.
pub const IMAGES: [&str; 6] = [PNG, "image/jpeg", "image/gif", "image/bmp", "image/webp", "image/tiff"];
/// The most that is read from another program.
pub const MAX_READ: usize = 64 << 20;

/// Makes the formats of a copy besides plain text. Runs on whatever thread asks.
pub trait Render: Send + Sync {
    /// Formats offered, best first.
    fn formats(&self) -> Vec<&'static str>;
    fn render(&self, mime: &str) -> Option<Vec<u8>>;
}

/// Something already made: an image copied as it is, or HTML known in advance.
pub struct Ready(pub &'static str, pub Arc<Vec<u8>>);
impl Render for Ready {
    fn formats(&self) -> Vec<&'static str> {
        vec![self.0]
    }
    fn render(&self, mime: &str) -> Option<Vec<u8>> {
        (mime == self.0).then(|| self.1.to_vec())
    }
}
/// Several renderers offered together, the first one's formats first.
pub struct Both(pub Arc<dyn Render>, pub Arc<dyn Render>);
impl Render for Both {
    fn formats(&self) -> Vec<&'static str> {
        let mut v = self.0.formats();
        v.extend(self.1.formats().into_iter().filter(|m| !v.contains(m)).collect::<Vec<_>>());
        v
    }
    fn render(&self, mime: &str) -> Option<Vec<u8>> {
        if self.0.formats().contains(&mime) {
            self.0.render(mime)
        } else {
            self.1.render(mime)
        }
    }
}

/// What was copied here.
pub struct Offer {
    /// Plain text; empty when only an image was copied.
    pub text: String,
    extra: Option<Arc<dyn Render>>,
    made: Vec<(&'static str, OnceLock<Option<Arc<Vec<u8>>>>)>,
}
impl std::fmt::Debug for Offer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Offer").field("text", &self.text).field("formats", &self.formats().collect::<Vec<_>>()).finish()
    }
}
impl Offer {
    pub fn new(text: String, extra: Option<Arc<dyn Render>>) -> Arc<Offer> {
        let made = extra.as_ref().map(|e| e.formats()).unwrap_or_default().into_iter().map(|m| (m, OnceLock::new())).collect();
        Arc::new(Offer { text, extra, made })
    }
    /// Plain text only (the X11 clipboard's own conversions, and tests).
    #[cfg(any(test, all(unix, not(target_os = "macos"))))]
    pub fn text(text: impl Into<String>) -> Arc<Offer> {
        Self::new(text.into(), None)
    }
    pub fn has_text(&self) -> bool {
        !self.text.is_empty()
    }
    /// Formats besides plain text, best first.
    pub fn formats(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.made.iter().map(|m| m.0)
    }
    pub fn has(&self, mime: &str) -> bool {
        self.made.iter().any(|m| m.0 == mime)
    }
    /// The data of a format, made the first time it is asked for.
    pub fn get(&self, mime: &str) -> Option<Arc<Vec<u8>>> {
        let (m, cell) = self.made.iter().find(|m| m.0 == mime)?;
        let e = self.extra.as_ref()?;
        cell.get_or_init(|| {
            // A broken renderer must not take the clipboard thread down with it.
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| e.render(m))).ok().flatten().map(Arc::new)
        })
        .clone()
    }
    /// HTML as text, if offered.
    #[cfg(test)]
    pub fn html(&self) -> Option<String> {
        self.get(HTML).map(|v| String::from_utf8_lossy(&v).into_owned())
    }
}

/// Runs a parser of another program's data: a bug in it gives nothing instead of taking the
/// whole program down (pasting runs on the window's thread).
pub fn guarded<T>(f: impl FnOnce() -> Option<T>) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok().flatten()
}

/// What a paste can read from the clipboard, whichever system provides it.
pub trait Source {
    fn text(&mut self) -> Option<String>;
    /// Whether the clipboard carries this format; no data is transferred.
    fn has(&mut self, mime: &str) -> bool;
    fn read(&mut self, mime: &str) -> Option<Vec<u8>>;
    /// An image in a format the app can insert, converted to PNG if it is not one it reads.
    fn image(&mut self) -> Option<Vec<u8>> {
        for m in IMAGES {
            if self.has(m) {
                if let Some(b) = self.read(m).and_then(|b| guarded(|| insertable_image(b))) {
                    return Some(b);
                }
            }
        }
        None
    }
    /// HTML as text, if there is any.
    fn html(&mut self) -> Option<String> {
        if !self.has(HTML) {
            return None;
        }
        decode_text(&self.read(HTML)?)
    }
    /// What a page says, from a program that offers it without its text.
    fn html_as_text(&mut self) -> Option<String> {
        let h = self.html()?;
        guarded(|| {
            use document::plain::{from_document, to_docx, Format};
            let mut q = ooxml::Package::from_bytes(to_docx(h.as_bytes(), Format::Html).ok()?.0).ok()?;
            let part = q.primary().ok()?;
            let n = q.xml(&part).ok()?;
            let d = document::Document::read(&mut q, &part, &n, &mut Default::default()).ok()?;
            let t = String::from_utf8(from_document(&d, Format::Text, None, "").0).ok()?;
            let t = t.trim_start_matches('\u{feff}').trim_end().to_string();
            (!t.is_empty()).then_some(t)
        })
    }
    /// RTF from a program that offers no HTML (WordPad, TextEdit), as HTML.
    fn rtf_as_html(&mut self) -> Option<String> {
        if !self.has(RTF) {
            return None;
        }
        let b = self.read(RTF)?;
        guarded(|| {
            let c = binary::rtf::to_docx(&b).ok()?;
            let mut q = ooxml::Package::from_bytes(c.bytes).ok()?;
            let part = q.primary().ok()?;
            let n = q.xml(&part).ok()?;
            let d = document::Document::read(&mut q, &part, &n, &mut Default::default()).ok()?;
            Some(document::export::html(&d, ""))
        })
    }
}

/// A clipboard in memory, for tests and screenshots.
#[derive(Default)]
pub struct Memory(pub Option<Arc<Offer>>);
impl Source for Memory {
    fn text(&mut self) -> Option<String> {
        self.0.as_ref().filter(|o| o.has_text()).map(|o| o.text.clone())
    }
    fn has(&mut self, mime: &str) -> bool {
        self.0.as_ref().is_some_and(|o| o.has(mime))
    }
    fn read(&mut self, mime: &str) -> Option<Vec<u8>> {
        self.0.as_ref()?.get(mime).map(|v| v.to_vec())
    }
}

/// PNG, JPEG, GIF and BMP go in as they are; WebP and TIFF become PNG. Photos taken with the
/// camera on its side are left upright: in a document nobody looks at what their EXIF data says.
pub fn insertable_image(b: Vec<u8>) -> Option<Vec<u8>> {
    if b.is_empty() || b.len() > MAX_READ {
        return None;
    }
    if render::image_size(&b).is_some() {
        return Some(render::orientation::upright(b));
    }
    let png = to_png(&b)?;
    render::orientation::turned(png, render::orientation::of(&b))
}
/// Any image the app reads, as PNG (what every program takes).
pub fn to_png(b: &[u8]) -> Option<Vec<u8>> {
    if b.starts_with(b"\x89PNG") {
        return Some(b.to_vec());
    }
    let (w, h) = render::canvas::image_dims(b)?;
    if w as u64 * h as u64 > 64 << 20 {
        return None;
    }
    encode_png(&render::image_read::decode(b)?.into_rgba8())
}
pub fn encode_png(im: &image::RgbaImage) -> Option<Vec<u8>> {
    render::image_write::png(im, im.width(), im.height(), image::ExtendedColorType::Rgba8)
}

/// Position right after the size of a PNG, where the resolution goes.
const AFTER_HEADER: usize = 33;

/// The PNG saying how many of its pixels go in an inch, so that it is pasted at its real size.
pub fn with_resolution(mut png: Vec<u8>, ppi: f32) -> Vec<u8> {
    let per_metre = (ppi / 0.0254).round() as u32;
    if png.len() < AFTER_HEADER || !(1. ..1e6).contains(&ppi) {
        return png;
    }
    let mut c = b"pHYs".to_vec();
    c.extend_from_slice(&per_metre.to_be_bytes());
    c.extend_from_slice(&per_metre.to_be_bytes());
    c.push(1);
    let crc = !c.iter().fold(!0u32, |r, b| (0..8).fold(r ^ *b as u32, |r, _| (r >> 1) ^ if r & 1 == 1 { 0xEDB8_8320 } else { 0 }));
    c.splice(0..0, 9u32.to_be_bytes());
    c.extend_from_slice(&crc.to_be_bytes());
    png.splice(AFTER_HEADER..AFTER_HEADER, c);
    png
}

/// Size in pixels of 1/96 inch that an image of `size` has by itself, from the resolution a PNG, a
/// JPEG or a BMP gives; without it, its own size.
pub fn own_size(b: &[u8], size: (u32, u32)) -> (u32, u32) {
    let Some((.., x, y)) = guarded(|| ooxml::picture::dimensions(b)) else { return size };
    // From 20 to 5000 pixels an inch: anything else is a mistake.
    if !(20. ..5000.).contains(&x) || !(20. ..5000.).contains(&y) {
        return size;
    }
    let side = |n: u32, per_inch: f64| ((n as f64 * 96. / per_inch).round() as u32).max(1);
    (side(size.0, x), side(size.1, y))
}
/// The same in points, for a picture that is already in a document.
pub fn own_points(b: &[u8]) -> Option<(f32, f32)> {
    let (w, h, _) = render::image_size(b)?;
    let (w, h) = own_size(b, (w, h));
    Some((w as f32 * 0.75, h as f32 * 0.75))
}

/// Text another program left: UTF-8 or UTF-16 with its byte order mark (some browsers), without
/// the NUL some programs add at the end.
pub fn decode_text(v: &[u8]) -> Option<String> {
    let s = match v {
        [0xFF, 0xFE, r @ ..] => String::from_utf16_lossy(&r.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        [0xFE, 0xFF, r @ ..] => String::from_utf16_lossy(&r.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        [0xEF, 0xBB, 0xBF, r @ ..] => String::from_utf8_lossy(r).into_owned(),
        r => String::from_utf8_lossy(r).into_owned(),
    };
    let s = s.trim_matches('\0');
    (!s.trim().is_empty()).then(|| s.to_string())
}

// ---------- Windows: "HTML Format" ----------

#[cfg_attr(not(any(windows, clip_check)), allow(dead_code))]
const FRAGMENT_START: &str = "<!--StartFragment-->";
#[cfg_attr(not(any(windows, clip_check)), allow(dead_code))]
const FRAGMENT_END: &str = "<!--EndFragment-->";

/// HTML with the header Windows programs expect (byte offsets of the document and the fragment).
#[cfg_attr(not(any(windows, clip_check)), allow(dead_code))]
pub fn cf_html(html: &str) -> Vec<u8> {
    let body = match (html.find(FRAGMENT_START), html.find(FRAGMENT_END)) {
        (Some(a), Some(b)) if a < b => html.to_string(),
        _ => format!("<html><body>{FRAGMENT_START}{html}{FRAGMENT_END}</body></html>"),
    };
    let header = |a: usize, b: usize, c: usize, d: usize| format!("Version:0.9\r\nStartHTML:{a:010}\r\nEndHTML:{b:010}\r\nStartFragment:{c:010}\r\nEndFragment:{d:010}\r\n");
    let n = header(0, 0, 0, 0).len();
    let a = body.find(FRAGMENT_START).unwrap_or(0) + FRAGMENT_START.len();
    let b = body.find(FRAGMENT_END).unwrap_or(body.len());
    let mut o = header(n, n + body.len(), n + a, n + b).into_bytes();
    o.extend_from_slice(body.as_bytes());
    o
}
/// The HTML inside Windows' "HTML Format", with the fragment marks our readers look for.
#[cfg_attr(not(any(windows, clip_check)), allow(dead_code))]
pub fn from_cf_html(v: &[u8]) -> Option<String> {
    let s = String::from_utf8_lossy(v.split(|b| *b == 0).next().unwrap_or(v));
    let field = |k: &str| -> Option<usize> {
        let i = s.find(k)? + k.len();
        let n: String = s[i..].chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect();
        n.parse::<i64>().ok().filter(|x| *x >= 0).map(|x| x as usize)
    };
    let fragment = field("StartFragment:").zip(field("EndFragment:")).filter(|(a, b)| a <= b && *b <= s.len());
    let document = field("StartHTML:").zip(field("EndHTML:")).filter(|(a, b)| a <= b && *b <= s.len());
    let html = match (document, fragment) {
        (Some((a, b)), _) if s.is_char_boundary(a) && s.is_char_boundary(b) => s[a..b].to_string(),
        (_, Some((a, b))) if s.is_char_boundary(a) && s.is_char_boundary(b) => format!("{FRAGMENT_START}{}{FRAGMENT_END}", &s[a..b]),
        // Without a usable header: whatever follows the first tag.
        _ => s[s.find('<')?..].to_string(),
    };
    (!html.trim().is_empty()).then_some(html)
}

// ---------- Windows: DIB bitmaps ----------

/// A device-independent bitmap (`CF_DIB` or `CF_DIBV5`: a header with no file header) as PNG.
/// 24 and 32 bits, uncompressed or with bit masks; 1, 4 and 8 bits with a palette.
#[cfg_attr(not(any(windows, clip_check)), allow(dead_code))]
pub fn dib_to_png(b: &[u8]) -> Option<Vec<u8>> {
    let u16_at = |i: usize| b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]]));
    let u32_at = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    let size = u32_at(0)? as usize;
    if !(40..=1024).contains(&size) {
        return None;
    }
    let w = u32_at(4)? as i32;
    let h = u32_at(8)? as i32;
    let bits = u16_at(14)?;
    let compression = u32_at(16)?;
    let used = u32_at(32)? as usize;
    let (tw, th) = (w.unsigned_abs(), h.unsigned_abs());
    if w <= 0 || th == 0 || tw as u64 * th as u64 > 64 << 20 {
        return None;
    }
    let top_down = h < 0;
    // Masks: inside a V4/V5 header, or right after a plain one.
    let (masks, mut data) = match compression {
        0 => (None, size),
        3 | 6 if size >= 52 => (Some([u32_at(40)?, u32_at(44)?, u32_at(48)?, if size >= 56 { u32_at(52)? } else { 0 }]), size),
        3 => (Some([u32_at(40)?, u32_at(44)?, u32_at(48)?, 0]), size + 12),
        6 => (Some([u32_at(40)?, u32_at(44)?, u32_at(48)?, u32_at(52)?]), size + 16),
        _ => return None,
    };
    let palette: Vec<[u8; 3]> = if bits <= 8 {
        let n = if used == 0 { 1usize << bits } else { used.min(256) };
        let p = (0..n).map(|k| b.get(data + 4 * k..data + 4 * k + 3).map(|c| [c[2], c[1], c[0]])).collect::<Option<Vec<_>>>()?;
        data += 4 * n;
        p
    } else {
        vec![]
    };
    if !matches!(bits, 1 | 4 | 8 | 16 | 24 | 32) || (bits == 16 && masks.is_none() && compression != 0) {
        return None;
    }
    let stride = (tw as usize * bits as usize).div_ceil(32) * 4;
    if b.len() < data + stride * th as usize {
        return None;
    }
    let channel = |v: u32, m: u32| -> u8 {
        if m == 0 {
            return 255;
        }
        let x = (v & m) >> m.trailing_zeros();
        let max = m >> m.trailing_zeros();
        ((x as u64 * 255 + max as u64 / 2) / max as u64) as u8
    };
    let masks = masks.unwrap_or(if bits == 16 { [0x7C00, 0x3E0, 0x1F, 0] } else { [0xFF0000, 0xFF00, 0xFF, 0] });
    let mut im = image::RgbaImage::new(tw, th);
    let mut any_alpha = false;
    for y in 0..th as usize {
        let row = &b[data + stride * y..data + stride * (y + 1)];
        let ty = if top_down { y } else { th as usize - 1 - y };
        for x in 0..tw as usize {
            let px = match bits {
                1 | 4 | 8 => {
                    let bit = x * bits as usize;
                    let i = (row[bit / 8] >> (8 - bits as usize - bit % 8)) & ((1u16 << bits) - 1) as u8;
                    let c = palette.get(i as usize).copied().unwrap_or([0, 0, 0]);
                    [c[0], c[1], c[2], 255]
                }
                16 => {
                    let v = u16::from_le_bytes([row[2 * x], row[2 * x + 1]]) as u32;
                    [channel(v, masks[0]), channel(v, masks[1]), channel(v, masks[2]), 255]
                }
                24 => [row[3 * x + 2], row[3 * x + 1], row[3 * x], 255],
                _ => {
                    let v = u32::from_le_bytes([row[4 * x], row[4 * x + 1], row[4 * x + 2], row[4 * x + 3]]);
                    let a = if compression == 0 { (v >> 24) as u8 } else { channel(v, masks[3]) };
                    any_alpha |= a != 0 && (compression == 0 || masks[3] != 0);
                    [channel(v, masks[0]), channel(v, masks[1]), channel(v, masks[2]), a]
                }
            };
            im.put_pixel(x as u32, ty as u32, image::Rgba(px));
        }
    }
    // Plain 32-bit bitmaps usually leave the fourth byte at zero: that is opaque, not invisible.
    if bits == 32 && !any_alpha {
        im.pixels_mut().for_each(|p| p[3] = 255);
    }
    encode_png(&im)
}

/// An image as a 32-bit bottom-up DIB for `CF_DIB`, transparency blended on white: most programs
/// that read DIBs ignore the alpha byte.
#[cfg_attr(not(any(windows, clip_check)), allow(dead_code))]
pub fn image_to_dib(b: &[u8]) -> Option<Vec<u8>> {
    let (w, h) = render::canvas::image_dims(b)?;
    if w == 0 || h == 0 || w as u64 * h as u64 > 64 << 20 {
        return None;
    }
    let im = render::image_read::decode(b)?.into_rgba8();
    let mut o = Vec::with_capacity(40 + 4 * w as usize * h as usize);
    for v in [40u32, w, h] {
        o.extend(v.to_le_bytes());
    }
    o.extend(1u16.to_le_bytes());
    o.extend(32u16.to_le_bytes());
    o.extend(0u32.to_le_bytes());
    o.extend((4 * w * h).to_le_bytes());
    // 96 dpi in pixels per metre, no palette.
    for v in [3780u32, 3780, 0, 0] {
        o.extend(v.to_le_bytes());
    }
    for y in (0..h).rev() {
        for x in 0..w {
            let p = im.get_pixel(x, y).0;
            let a = p[3] as u32;
            let blend = |c: u8| ((c as u32 * a + 255 * (255 - a)) / 255) as u8;
            o.extend([blend(p[2]), blend(p[1]), blend(p[0]), 255]);
        }
    }
    Some(o)
}

/// Pixels painted twice, on black and on white, give back their transparency: what changes with
/// the background is how much of it shows through. `black` and `white` are 0xRRGGBB.
pub fn png_from_two_backgrounds(black: &[u32], white: &[u32], w: usize, h: usize) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || black.len() != w * h || white.len() != w * h {
        return None;
    }
    let mut im = image::RgbaImage::new(w as u32, h as u32);
    for (i, p) in im.pixels_mut().enumerate() {
        let (k, b) = (black[i], white[i]);
        let ch = |v: u32, s: u32| ((v >> s) & 0xFF) as i32;
        // 255 - (white - black) for the channel that changed most.
        let a = 255 - [16, 8, 0].iter().map(|s| (ch(b, *s) - ch(k, *s)).clamp(0, 255)).max().unwrap_or(0);
        let c = |s: u32| if a == 0 { 0 } else { ((ch(k, s) * 255 + a / 2) / a).min(255) as u8 };
        *p = image::Rgba([c(16), c(8), c(0), a as u8]);
    }
    encode_png(&im)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Counting(AtomicUsize);
    impl Render for Counting {
        fn formats(&self) -> Vec<&'static str> {
            vec![HTML, PNG]
        }
        fn render(&self, mime: &str) -> Option<Vec<u8>> {
            self.0.fetch_add(1, Ordering::SeqCst);
            (mime == HTML).then(|| b"<b>x</b>".to_vec())
        }
    }

    #[test]
    fn a_png_with_its_resolution_keeps_its_real_size() {
        let png = encode_png(&image::RgbaImage::new(150, 75)).unwrap();
        assert_eq!(own_size(&png, (150, 75)), (150, 75));
        let b = with_resolution(png, 144.);
        assert_eq!(own_size(&b, (150, 75)), (100, 50));
        // Still a good PNG for everyone (its checksum included).
        assert_eq!(image::load_from_memory(&b).unwrap().width(), 150);
        assert_eq!(own_size(&b[..40], (150, 75)), (150, 75));
        // The same in a JPEG, by inch and by centimetre; one that says nothing true is as many pixels.
        let jpeg = |unit: u8, n: u16| [&b"\xFF\xD8\xFF\xE0\0\x10JFIF\0\x01\x01"[..], &[unit], &n.to_be_bytes(), &n.to_be_bytes(), b"\0\0\xFF\xC0\0\x0B\x08\0\x4B\0\x96\x01\x01\x11\0\xFF\xD9\0\0\0\0\0\0\0\0"].concat();
        for (b, want) in [(jpeg(1, 144), (100, 50)), (jpeg(2, 100), (57, 28)), (jpeg(0, 1), (150, 75)), (jpeg(1, 2), (150, 75))] {
            assert_eq!(own_size(&b, (150, 75)), want);
        }
    }

    #[test]
    fn formats_are_made_once_and_only_when_asked() {
        let r = Arc::new(Counting(AtomicUsize::new(0)));
        let o = Offer::new("x".into(), Some(r.clone()));
        assert_eq!(o.formats().collect::<Vec<_>>(), [HTML, PNG]);
        assert_eq!(r.0.load(Ordering::SeqCst), 0, "copying makes nothing");
        assert_eq!(o.html().as_deref(), Some("<b>x</b>"));
        assert_eq!(o.html().as_deref(), Some("<b>x</b>"));
        assert_eq!(r.0.load(Ordering::SeqCst), 1, "made once");
        assert!(o.get(PNG).is_none() && o.get(PNG).is_none());
        assert_eq!(r.0.load(Ordering::SeqCst), 2, "a failure is remembered too");
        assert!(o.get("text/rtf").is_none());
        let mut m = Memory(Some(o));
        assert_eq!(m.text().as_deref(), Some("x"));
        assert_eq!(m.html().as_deref(), Some("<b>x</b>"));
        assert!(m.image().is_none());
    }

    #[test]
    fn a_renderer_that_panics_gives_nothing() {
        struct Bad;
        impl Render for Bad {
            fn formats(&self) -> Vec<&'static str> {
                vec![HTML]
            }
            fn render(&self, _: &str) -> Option<Vec<u8>> {
                panic!("broken")
            }
        }
        let o = Offer::new(String::new(), Some(Arc::new(Bad)));
        assert!(o.get(HTML).is_none());
        let both = Offer::new("t".into(), Some(Arc::new(Both(Arc::new(Ready(PNG, Arc::new(vec![1]))), Arc::new(Ready(HTML, Arc::new(b"h".to_vec())))))));
        assert_eq!(both.formats().collect::<Vec<_>>(), [PNG, HTML]);
        assert_eq!(both.get(HTML).as_deref().map(|v| v.as_slice()), Some(&b"h"[..]));
    }

    #[test]
    fn utf16_and_utf8() {
        let mut v = vec![0xFF, 0xFE];
        v.extend("<b>ñ</b>".encode_utf16().flat_map(|u| u.to_le_bytes()));
        assert_eq!(decode_text(&v).as_deref(), Some("<b>ñ</b>"));
        assert_eq!(decode_text(b"\xEF\xBB\xBF<p>a</p>\0").as_deref(), Some("<p>a</p>"));
        assert_eq!(decode_text(b"  "), None);
    }

    #[test]
    fn windows_html_format_both_ways() {
        let h = "<html><body><!--StartFragment--><table><tr><td>ñ</td></tr></table><!--EndFragment--></body></html>";
        let v = cf_html(h);
        let s = String::from_utf8(v.clone()).unwrap();
        let n = |k: &str| s[s.find(k).unwrap() + k.len()..][..10].parse::<usize>().unwrap();
        assert_eq!(&s[n("StartFragment:")..n("EndFragment:")], "<table><tr><td>ñ</td></tr></table>", "offsets are in bytes");
        assert_eq!(&s[n("StartHTML:")..n("EndHTML:")], h);
        assert_eq!(from_cf_html(&v).as_deref(), Some(h));
        // A bare fragment gets the marks; what Excel writes (StartHTML -1) still reads.
        let w = String::from_utf8(cf_html("<b>a</b>")).unwrap();
        assert!(w.contains("<!--StartFragment--><b>a</b><!--EndFragment-->"));
        let excel = "Version:1.0\r\nStartHTML:-1\r\nEndHTML:-1\r\nStartFragment:0000000080\r\nEndFragment:0000000088\r\n<b>a</b>";
        let excel = excel.replace("0000000080", &format!("{:010}", excel.find("<b>").unwrap())).replace("0000000088", &format!("{:010}", excel.len()));
        assert_eq!(from_cf_html(excel.as_bytes()).as_deref(), Some("<!--StartFragment--><b>a</b><!--EndFragment-->"));
        assert_eq!(from_cf_html(b"Version:0.9\r\nStartHTML:999999\r\nEndHTML:5\r\n<p>x</p>\0garbage").as_deref(), Some("<p>x</p>"));
        assert_eq!(from_cf_html(b"no html"), None);
    }

    fn sample() -> image::RgbaImage {
        let mut im = image::RgbaImage::new(3, 2);
        im.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        im.put_pixel(1, 0, image::Rgba([0, 255, 0, 255]));
        im.put_pixel(2, 0, image::Rgba([0, 0, 255, 255]));
        im.put_pixel(0, 1, image::Rgba([10, 20, 30, 255]));
        im.put_pixel(1, 1, image::Rgba([255, 255, 255, 255]));
        im.put_pixel(2, 1, image::Rgba([0, 0, 0, 255]));
        im
    }

    #[test]
    fn dib_round_trip() {
        let png = encode_png(&sample()).unwrap();
        let dib = image_to_dib(&png).unwrap();
        assert_eq!(dib.len(), 40 + 4 * 6);
        let back = image::load_from_memory(&dib_to_png(&dib).unwrap()).unwrap().into_rgba8();
        assert_eq!(back, sample(), "32 bits, bottom-up, fourth byte read as opaque");
    }

    #[test]
    fn dib_variants() {
        // 24 bits top-down, rows padded to four bytes.
        let mut d = vec![];
        for v in [40u32, 2, (-2i32) as u32] {
            d.extend(v.to_le_bytes());
        }
        d.extend(1u16.to_le_bytes());
        d.extend(24u16.to_le_bytes());
        d.extend([0u8; 24]);
        d.extend([0, 0, 255, 255, 0, 0, 0, 0]); // red, blue, padding
        d.extend([0, 255, 0, 255, 255, 255, 0, 0]); // green, white, padding
        let im = image::load_from_memory(&dib_to_png(&d).unwrap()).unwrap().into_rgba8();
        assert_eq!(im.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(im.get_pixel(1, 0).0, [0, 0, 255, 255]);
        assert_eq!(im.get_pixel(1, 1).0, [255, 255, 255, 255]);
        // 8 bits with a two-colour palette.
        let mut p = vec![];
        for v in [40u32, 1, 1] {
            p.extend(v.to_le_bytes());
        }
        p.extend(1u16.to_le_bytes());
        p.extend(8u16.to_le_bytes());
        p.extend([0u8; 16]);
        p.extend(2u32.to_le_bytes());
        p.extend([0u8; 4]);
        p.extend([0, 0, 0, 0, 0, 128, 255, 0]);
        p.extend([1, 0, 0, 0]);
        let im = image::load_from_memory(&dib_to_png(&p).unwrap()).unwrap().into_rgba8();
        assert_eq!(im.get_pixel(0, 0).0, [255, 128, 0, 255]);
        // V5 header with an alpha mask keeps the transparency.
        let mut v5 = vec![];
        for v in [124u32, 1, 1] {
            v5.extend(v.to_le_bytes());
        }
        v5.extend(1u16.to_le_bytes());
        v5.extend(32u16.to_le_bytes());
        v5.extend(3u32.to_le_bytes());
        v5.extend([0u8; 20]);
        for m in [0x00FF0000u32, 0xFF00, 0xFF, 0xFF000000] {
            v5.extend(m.to_le_bytes());
        }
        v5.resize(124, 0);
        v5.extend([30, 20, 10, 128]);
        let im = image::load_from_memory(&dib_to_png(&v5).unwrap()).unwrap().into_rgba8();
        assert_eq!(im.get_pixel(0, 0).0, [10, 20, 30, 128]);
    }

    #[test]
    fn broken_dibs_give_nothing() {
        let png = encode_png(&sample()).unwrap();
        let dib = image_to_dib(&png).unwrap();
        for cut in [0, 10, 39, 40, dib.len() - 1] {
            assert!(dib_to_png(&dib[..cut]).is_none(), "{cut}");
        }
        let mut huge = dib.clone();
        huge[4..8].copy_from_slice(&100_000u32.to_le_bytes());
        huge[8..12].copy_from_slice(&100_000u32.to_le_bytes());
        assert!(dib_to_png(&huge).is_none());
        let mut rle = dib;
        rle[16] = 1;
        assert!(dib_to_png(&rle).is_none(), "compressed bitmaps are not read");
    }

    #[test]
    fn transparency_from_two_backgrounds() {
        // Opaque red, half-transparent blue, nothing.
        let black = [0xFF0000, 0x000080, 0x000000];
        let white = [0xFF0000, 0x7F7FFF, 0xFFFFFF];
        let im = image::load_from_memory(&png_from_two_backgrounds(&black, &white, 3, 1).unwrap()).unwrap().into_rgba8();
        assert_eq!(im.get_pixel(0, 0).0, [255, 0, 0, 255]);
        let p = im.get_pixel(1, 0).0;
        assert!((p[3] as i32 - 128).abs() <= 1 && p[2] >= 254 && p[0] == 0, "{p:?}");
        assert_eq!(im.get_pixel(2, 0).0[3], 0);
        assert!(png_from_two_backgrounds(&black, &white[..2], 3, 1).is_none());
    }

    #[test]
    fn webp_and_tiff_become_png() {
        let mut t = vec![];
        image::DynamicImage::ImageRgba8(sample()).write_to(&mut std::io::Cursor::new(&mut t), image::ImageFormat::Tiff).unwrap();
        let p = insertable_image(t).unwrap();
        assert!(p.starts_with(b"\x89PNG"));
        let png = encode_png(&sample()).unwrap();
        assert_eq!(insertable_image(png.clone()), Some(png), "PNG goes in untouched");
        assert!(insertable_image(b"nope".to_vec()).is_none());
    }
}
