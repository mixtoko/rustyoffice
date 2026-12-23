//! Windows metafiles (WMF, EMF and EMF+): the records are played into draw commands at the
//! size asked for, so they are sharp at any zoom and stay vectors in a PDF. Nothing here runs
//! unless a picture is one of them. SVG pictures (`crate::svg`) go the same way.
//!
//! What a GDI program does by reading the pixels underneath (most raster operations) has no
//! equivalent in commands; the usual pair of a mask and a picture is turned into transparency.
//! Clip regions that are not rectangles are replaced by the rectangle around them.
use crate::{Canvas, Color, Command, Figure, Fonts, Paint, Painter};
use ooxml::stand_in;
use std::borrow::Cow;
use std::sync::Arc;

mod bitmap;
pub use bitmap::png as png_of;
mod emf;
mod play;
mod plus;
#[cfg(test)]
mod tests;
mod wmf;

/// Largest metafile once decompressed.
const MAX_BYTES: u64 = 128 << 20;
/// A metafile inside a metafile is drawn, but not the ones inside that one.
const MAX_DEPTH: u8 = 2;

pub(crate) fn u16_(b: &[u8], i: usize) -> u16 {
    b.get(i..i.saturating_add(2)).map_or(0, |s| u16::from_le_bytes([s[0], s[1]]))
}
pub(crate) fn i16_(b: &[u8], i: usize) -> f64 {
    u16_(b, i) as i16 as f64
}
pub(crate) fn u32_(b: &[u8], i: usize) -> u32 {
    b.get(i..i.saturating_add(4)).map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}
pub(crate) fn i32_(b: &[u8], i: usize) -> f64 {
    u32_(b, i) as i32 as f64
}
/// A float of the file; what is not a number is 0.
pub(crate) fn f32_(b: &[u8], i: usize) -> f64 {
    let v = f32::from_bits(u32_(b, i));
    if v.is_finite() { v as f64 } else { 0. }
}
/// The bytes from `i` on, or none.
pub(crate) fn from(b: &[u8], i: usize) -> &[u8] {
    b.get(i..).unwrap_or(&[])
}
/// COLORREF (0x00BBGGRR) to 0xRRGGBB.
pub(crate) fn colorref(v: u32) -> Color {
    (v & 0xFF) << 16 | v & 0xFF00 | v >> 16 & 0xFF
}

fn plain(b: &[u8]) -> bool {
    emf::is_emf(b) || wmf::is_wmf(b) || crate::svg::is_svg(b)
}
const GZIP: [u8; 3] = [0x1F, 0x8B, 8];

/// Whether `b` is a metafile or an SVG (.wmf, .emf, .svg, or one of them compressed: .wmz, .emz, .svgz).
pub fn is_metafile(b: &[u8]) -> bool {
    if !b.starts_with(&GZIP) {
        return plain(b);
    }
    let mut head = vec![];
    let _ = std::io::Read::read_to_end(&mut std::io::Read::take(flate2::read::GzDecoder::new(b), 4096), &mut head);
    plain(&head)
}
fn unpacked(b: &[u8]) -> Cow<'_, [u8]> {
    if !b.starts_with(&GZIP) {
        return Cow::Borrowed(b);
    }
    let mut v = vec![];
    // What was read before an error is still useful.
    let _ = std::io::Read::read_to_end(&mut std::io::Read::take(flate2::read::GzDecoder::new(b), MAX_BYTES), &mut v);
    Cow::Owned(v)
}

/// Size it asks for, in pixels at 96 per inch.
pub fn size(b: &[u8]) -> Option<(f32, f32)> {
    let b = unpacked(b);
    let (w, h) = if emf::is_emf(&b) { emf::size(&b)? } else if crate::svg::is_svg(&b) { crate::svg::size(&b)? } else { wmf::size(&b)? };
    let ok = |v: f64| v.is_finite() && v > 0.;
    (ok(w) && ok(h)).then_some((w.clamp(1., 30_000.) as f32, h.clamp(1., 30_000.) as f32))
}

/// Draw commands of a metafile that fill the rectangle from (0, 0) to (`w`, `h`).
pub fn read(b: &[u8], f: &mut Fonts, w: f32, h: f32) -> Option<Vec<Command>> {
    if !(w > 0. && h > 0. && w.is_finite() && h.is_finite()) {
        return None;
    }
    let b = unpacked(b);
    if emf::is_emf(&b) {
        emf::play(&b, f, w as f64, h as f64)
    } else if wmf::is_wmf(&b) {
        wmf::play(&b, f, w as f64, h as f64)
    } else if crate::svg::is_svg(&b) {
        crate::svg::play(&b, f, w as f64, h as f64)
    } else {
        None
    }
}

/// Size of the whole picture and where its corner is, when only the part inside `clip`
/// (fractions taken off each side) fills `w` by `h`.
fn uncropped(w: f32, h: f32, clip: [f32; 4]) -> (f32, f32, f32, f32) {
    let r = clip.map(|v| if v.is_finite() { v.clamp(0., 0.99) } else { 0. });
    let (fw, fh) = (w / (1. - r[0] - r[2]).max(0.01), h / (1. - r[1] - r[3]).max(0.01));
    (fw, fh, -r[0] * fw, -r[1] * fh)
}

/// The picture as `w` by `h` pixels 0xAARRGGBB.
pub(crate) fn pixels(b: &[u8], f: &mut Fonts, w: usize, h: usize, clip: [f32; 4], depth: u8) -> Option<Vec<u32>> {
    if depth >= MAX_DEPTH || w == 0 || h == 0 {
        return None;
    }
    let (fw, fh, dx, dy) = uncropped(w as f32, h as f32, clip);
    let commands = read(b, f, fw, fh)?;
    let mut p = Painter::nested(depth + 1);
    // Painted over white and over black: what differs is the transparency.
    let mut white = vec![0xFF_FFFFu32; w * h];
    p.paint(&mut Canvas::new(&mut white, w, h), &commands, 1., dx, dy);
    let rows = (1 << 20) / w + 1;
    let mut black = vec![];
    for (k, band) in white.chunks_mut(rows * w).enumerate() {
        black.clear();
        black.resize(band.len(), 0u32);
        p.paint(&mut Canvas::new(&mut black, w, band.len() / w), &commands, 1., dx, dy - (k * rows) as f32);
        for (a, b) in band.iter_mut().zip(&black) {
            *a = unblend(*a & 0xFF_FFFF, *b & 0xFF_FFFF);
        }
    }
    Some(white)
}

/// Colour and opacity of a pixel, from how it looks over white and over black.
fn unblend(white: u32, black: u32) -> u32 {
    if white == black {
        return 0xFF00_0000 | white;
    }
    let part = |v: u32, s: u32| v >> s & 0xFF;
    let clear = [16, 8, 0].map(|s| part(white, s).saturating_sub(part(black, s))).into_iter().max().unwrap_or(0);
    let a = 255 - clear;
    if a == 0 {
        return 0;
    }
    let c = |s| (part(black, s) * 255 / a).min(255) << s;
    a << 24 | c(16) | c(8) | c(0)
}

/// The picture as a PNG of `w` by `h` pixels.
pub fn png(b: &[u8], f: &mut Fonts, w: u32, h: u32, clip: [f32; 4]) -> Option<Vec<u8>> {
    if w as u64 * h as u64 > crate::canvas::MAX_PIXELS {
        return None;
    }
    let px = pixels(b, f, w as usize, h as usize, clip, 0)?;
    let rgba = px.iter().flat_map(|p| { let [a, r, g, b] = p.to_be_bytes(); [r, g, b, a] }).collect();
    bitmap::png(w, h, rgba, true)
}

/// A PNG for the programs that cannot show the picture, twice as large as it asks for.
pub fn fallback(b: &[u8], f: &mut Fonts) -> Option<Vec<u8>> {
    let (w, h) = size(b)?;
    let k = 2f32.min(3000. / w).min(3000. / h);
    png(b, f, (w * k).ceil().max(1.) as u32, (h * k).ceil().max(1.) as u32, [0.; 4])
}

/// Any picture that can be shown, as a PNG.
pub fn any_as_png(b: &[u8]) -> Option<Vec<u8>> {
    if stand_in::of(b).is_some() {
        return stand_in::now(b).map(|b| b.to_vec());
    }
    if is_metafile(b) || crate::svg::readable(b) {
        return fallback(b, &mut Fonts::default());
    }
    let im = crate::image_read::decode(b)?.into_rgba8();
    let (w, h) = im.dimensions();
    bitmap::png(w, h, im.into_raw(), true)
}

/// The picture a command paints.
fn picture_of(c: &Command) -> Option<&Arc<Vec<u8>>> {
    match c {
        Command::Image { data, .. } => Some(data),
        Command::Figure(g) => match &g.fill {
            Some(Paint::Image { data, .. }) => Some(data),
            Some(Paint::Tiled(t)) => Some(&t.data),
            _ => None,
        },
        _ => None,
    }
}
/// The metafile a command paints.
fn metafile_of(c: &Command) -> Option<&Arc<Vec<u8>>> {
    picture_of(c).filter(|d| is_metafile(d))
}
/// The same commands with what is seen of the embedded objects whose picture does not say it.
/// `None` if there are none.
fn stood_in(commands: &[Command]) -> Option<Vec<Command>> {
    if !commands.iter().any(|c| picture_of(c).is_some_and(|d| stand_in::of(d).is_some())) {
        return None;
    }
    let mut v = commands.to_vec();
    for c in &mut v {
        let d = match c {
            Command::Image { data, .. } => data,
            Command::Figure(g) => match &mut g.fill {
                Some(Paint::Image { data, .. }) => data,
                Some(Paint::Tiled(t)) => &mut t.data,
                _ => continue,
            },
            _ => continue,
        };
        if stand_in::of(d).is_some() {
            *d = stand_in::now(d).unwrap_or_else(|| Arc::new(stand_in::NO_PICTURE.to_vec()));
        }
    }
    Some(v)
}

/// Commands per unit of a PDF or SVG page: a metafile is a bitmap in them only if it is turned
/// or clipped by a shape, with this many pixels per unit.
const PIXELS_PER_UNIT: f32 = 3.;

/// The same commands with the metafiles, and what stands for an embedded object, replaced by
/// what they draw, for outputs that keep vectors. `None` if there are none (the usual case). `fonts` is created if text needs it.
pub fn expand(commands: &[Command], fonts: &mut Option<Box<Fonts>>) -> Option<Vec<Command>> {
    if let Some(v) = stood_in(commands) {
        return Some(expand(&v, fonts).unwrap_or(v));
    }
    if !commands.iter().any(|c| metafile_of(c).is_some()) {
        return None;
    }
    let f = &mut **fonts.get_or_insert_with(Default::default);
    let mut o = Vec::with_capacity(commands.len() + 64);
    for c in commands {
        let Some(data) = metafile_of(c) else {
            o.push(c.clone());
            continue;
        };
        match c {
            Command::Image { x, y, w, h, clip, .. } => {
                let (fw, fh, dx, dy) = uncropped(*w, *h, *clip);
                match read(data, f, fw, fh) {
                    Some(v) => {
                        o.push(Command::Clip { x: *x, y: *y, w: *w, h: *h });
                        nest(v, x + dx, y + dy, f, &mut o);
                        o.push(Command::EndClip);
                    }
                    None => o.push(c.clone()),
                }
            }
            Command::Figure(g) => {
                let mut g: Figure = (**g).clone();
                let picture = match &mut g.fill {
                    Some(Paint::Image { data, clip, m, look, .. }) => Some((data, clip, m, look)),
                    Some(Paint::Tiled(t)) => Some((&mut t.data, &mut t.clip, &mut t.m, &mut t.look)),
                    _ => None,
                };
                if let Some((data, clip, m, look)) = picture {
                    *look = Default::default();
                    let side = |a: f32, b: f32| (a.hypot(b) * PIXELS_PER_UNIT).clamp(1., 3000.) as u32;
                    if let Some(p) = png(data, f, side(m[0], m[1]), side(m[2], m[3]), *clip) {
                        (*data, *clip) = (Arc::new(p), [0.; 4]);
                    }
                }
                o.push(Command::Figure(Box::new(g)));
            }
            _ => {}
        }
    }
    Some(o)
}

/// Adds the commands of a metafile, moved; the metafiles inside it, as bitmaps.
fn nest(v: Vec<Command>, dx: f32, dy: f32, f: &mut Fonts, o: &mut Vec<Command>) {
    let bitmap = |d: &mut Arc<Vec<u8>>, clip: &mut [f32; 4], w: f32, h: f32, f: &mut Fonts| {
        if is_metafile(d) {
            let side = |v: f32| (v.abs() * PIXELS_PER_UNIT).clamp(1., 3000.) as u32;
            if let Some(p) = pixels(d, f, side(w) as usize, side(h) as usize, *clip, 1) {
                let rgba = p.iter().flat_map(|p| { let [a, r, g, b] = p.to_be_bytes(); [r, g, b, a] }).collect();
                if let Some(p) = bitmap::png(side(w), side(h), rgba, true) {
                    (*d, *clip) = (Arc::new(p), [0.; 4]);
                }
            }
        }
    };
    for mut c in v {
        match &mut c {
            Command::Rect { x, y, .. } | Command::Overlay { x, y, .. } | Command::Text { x, y, .. } | Command::Clip { x, y, .. } => {
                *x += dx;
                *y += dy;
            }
            Command::Image { x, y, w, h, data, clip, .. } => {
                *x += dx;
                *y += dy;
                bitmap(data, clip, *w, *h, f);
            }
            Command::Line { x0, y0, x1, y1, .. } => {
                *x0 += dx;
                *x1 += dx;
                *y0 += dy;
                *y1 += dy;
            }
            Command::Polygon { points, .. } => points.iter_mut().for_each(|p| *p = (p.0 + dx, p.1 + dy)),
            Command::Figure(g) => {
                g.transform(&|p| (p.0 + dx, p.1 + dy));
                if let Some(Paint::Image { data, clip, m, .. }) = &mut g.fill {
                    bitmap(data, clip, m[0].hypot(m[1]), m[2].hypot(m[3]), f);
                }
            }
            Command::EndClip | Command::ScreenOnly(_) => {}
        }
        o.push(c);
    }
}
