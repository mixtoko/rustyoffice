//! Windows metafiles of 16 bits (WMF).
use super::bitmap::{self, Source};
use super::play::{decode, pen, Brush, Dc, Font, Object, Player, COPY, MAX_RECORDS, P};
use super::{colorref, from, i16_, u16_, u32_};
use crate::{Command, Fonts};

const PLACEABLE: u32 = 0x9AC6_CDD7;
/// Objects a file may have at the same time.
const MAX_OBJECTS: usize = 65_536;

pub fn is_wmf(b: &[u8]) -> bool {
    u32_(b, 0) == PLACEABLE || matches!(u16_(b, 0), 1 | 2) && u16_(b, 2) == 9 && matches!(u16_(b, 4), 0x100 | 0x300)
}
fn records(b: &[u8]) -> &[u8] {
    let b = if u32_(b, 0) == PLACEABLE { from(b, 22) } else { b };
    from(b, 2 * u16_(b, 2) as usize)
}
/// Function and parameters of each record.
fn each(b: &[u8]) -> impl Iterator<Item = (u16, &[u8])> {
    let mut b = records(b);
    std::iter::from_fn(move || {
        let n = (u32_(b, 0) as usize).saturating_mul(2);
        let f = u16_(b, 4);
        if b.len() < 6 || n < 6 || f == 0 {
            return None;
        }
        let d = &b[6..n.min(b.len()).max(6)];
        b = from(b, n);
        Some((f, d))
    })
    .take(MAX_RECORDS)
}

/// Rectangle the header says: left, top, width and height, and units per inch.
fn header(b: &[u8]) -> Option<([f64; 4], f64)> {
    if u32_(b, 0) != PLACEABLE {
        return None;
    }
    let r = [i16_(b, 6), i16_(b, 8), i16_(b, 10), i16_(b, 12)];
    let inch = u16_(b, 14) as f64;
    (r[2] != r[0] && r[3] != r[1]).then_some(([r[0], r[1], r[2] - r[0], r[3] - r[1]], if inch > 0. { inch } else { 96. }))
}
/// The first window the records set.
fn window(b: &[u8]) -> Option<[f64; 4]> {
    let (mut org, mut ext) = ((0., 0.), None);
    for (f, d) in each(b).take(200) {
        match f {
            0x20B => org = (i16_(d, 2), i16_(d, 0)),
            0x20C => ext = Some((i16_(d, 2), i16_(d, 0))),
            _ => {}
        }
        if let (Some(e), true) = (ext, !matches!(f, 0x20B | 0x20C)) {
            return (e.0 != 0. && e.1 != 0.).then_some([org.0, org.1, e.0, e.1]);
        }
    }
    ext.filter(|e| e.0 != 0. && e.1 != 0.).map(|e| [org.0, org.1, e.0, e.1])
}

pub fn size(b: &[u8]) -> Option<(f64, f64)> {
    if let Some((r, inch)) = header(b) {
        return Some((r[2].abs() / inch * 96., r[3].abs() / inch * 96.));
    }
    // Without a header there is no real size: only the proportions count.
    let w = window(b)?;
    let k = 400. / w[2].abs().max(w[3].abs());
    Some((w[2].abs() * k, w[3].abs() * k))
}

/// An EMF of the same picture kept in pieces inside comments: it has more detail.
fn enhanced(b: &[u8]) -> Option<Vec<u8>> {
    let mut o = vec![];
    // Function, size and the marks of these comments ("WMFC", kind 1).
    let pieces = each(b).filter(|(f, d)| *f == 0x626 && u16_(d, 0) == 15 && u32_(d, 4) == 0x4346_4D57 && u32_(d, 8) == 1);
    for (_, d) in pieces {
        let piece = from(d, 38);
        o.extend_from_slice(&piece[..(u32_(d, 26) as usize).min(piece.len())]);
        if u32_(d, 30) == 0 {
            break;
        }
    }
    super::emf::is_emf(&o).then_some(o)
}

pub fn play(b: &[u8], f: &mut Fonts, w: f64, h: f64) -> Option<Vec<Command>> {
    if let Some(b) = enhanced(b) {
        return super::emf::play(&b, f, w, h);
    }
    let place = header(b).map(|x| x.0).or_else(|| window(b));
    if let Some(r) = place {
        return Some(run(b, f, w, h, r));
    }
    // Nothing says what part is seen: whatever is drawn.
    let v = run(b, f, 1000., 1000., [0., 0., 1000., 1000.]);
    let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    let mut add = |x: f32, y: f32| r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)];
    for c in &v {
        match c {
            Command::Rect { x, y, w, h, .. } | Command::Image { x, y, w, h, .. } => {
                add(*x, *y);
                add(x + w, y + h);
            }
            Command::Figure(g) => g.contours.iter().flat_map(|c| &c.0).for_each(|p| add(p.0, p.1)),
            Command::Text { x, y, size, shape, .. } => {
                add(*x, y - size);
                add(x + shape.width * size, *y);
            }
            _ => {}
        }
    }
    let r = r.map(|v| v as f64);
    (r[2] > r[0] && r[3] > r[1]).then(|| run(b, f, w, h, [r[0], r[1], r[2] - r[0], r[3] - r[1]]))
}

/// The objects of a file; a new one takes the first free place.
#[derive(Default)]
struct Table {
    v: Vec<Option<Object>>,
    /// There is none free before this one.
    free: usize,
}
impl Table {
    fn add(&mut self, o: Object) {
        while self.v.get(self.free).is_some_and(|o| o.is_some()) {
            self.free += 1;
        }
        if self.free < self.v.len() {
            self.v[self.free] = Some(o);
        } else if self.v.len() < MAX_OBJECTS {
            self.v.push(Some(o));
        }
    }
}

fn run(b: &[u8], fonts: &mut Fonts, w: f64, h: f64, place: [f64; 4]) -> Vec<Command> {
    let mut p = Player::new(fonts, w, h);
    p.dc = Dc { mode: 8, window: place, viewport: [0., 0., w, h], ..Dc::default() };
    let mut objects = Table::default();
    for (f, d) in each(b) {
        if p.full {
            break;
        }
        // Parameters go in reverse: `n(0)` is the last one of the call.
        let n = |i: usize| i16_(d, 2 * i);
        // Rectangle whose bottom is parameter `i`.
        let rect = |i: usize| [n(i + 3), n(i + 2), n(i + 1), n(i)];
        let points = |at: usize, k: usize| -> Vec<P> { from(d, at).chunks_exact(4).take(k).map(|c| (i16_(c, 0), i16_(c, 2))).collect() };
        match f {
            0x1E => p.save(),
            0x127 => p.restore(n(0) as i32),
            0x102 => p.dc.opaque = n(0) as i32 != 1,
            0x103 => {
                // Units are always those of the header: only the direction of the modes counts.
            }
            0x104 => p.dc.rop = u16_(d, 0) as u32,
            0x12E => p.dc.align = u16_(d, 0) as u32,
            0x201 => p.dc.back_color = colorref(u32_(d, 0)),
            0x209 => p.dc.text_color = colorref(u32_(d, 0)),
            0x20B => (p.dc.window[0], p.dc.window[1]) = (n(1), n(0)),
            0x20C if n(0) != 0. && n(1) != 0. => (p.dc.window[2], p.dc.window[3]) = (n(1), n(0)),
            0x20F => {
                p.dc.window[0] += n(1);
                p.dc.window[1] += n(0);
            }
            0x410 if n(0) != 0. && n(2) != 0. => {
                p.dc.window[3] *= n(1) / n(0);
                p.dc.window[2] *= n(3) / n(2);
            }
            0x213 => {
                let to = (n(1), n(0));
                let v = vec![p.map(to)];
                p.line_to(v, to);
            }
            0x214 => p.dc.at = (n(1), n(0)),
            0x416 => {
                let v = p.map_all(&super::play::corners(rect(0)));
                p.clip_to(&v, false);
            }
            0x12C if u16_(d, 0) == 0 => p.dc.clip = None,
            0x12C => {
                if let Some(Some(Object::Region(r))) = objects.v.get(u16_(d, 0) as usize) {
                    // Regions are in pixels, which here are the units of the header.
                    let v = p.map_all(&super::play::corners(*r));
                    p.clip_to(&v, true);
                }
            }
            0x228 | 0x12B => {
                let at = |i: usize| objects.v.get(u16_(d, 2 * i) as usize).and_then(|o| o.clone());
                let (region, brush) = if f == 0x228 { (at(1), at(0)) } else { (at(0), None) };
                if let Some(Object::Region(r)) = region {
                    let brush = if let Some(Object::Brush(b)) = brush { b } else { p.dc.brush.clone() };
                    p.fill_rect(r, brush);
                }
            }
            0x418 => p.ellipse(rect(0)),
            0x41B => p.rect(rect(0)),
            0x61C => p.round_rect(rect(2), n(1), n(0)),
            0x817 => p.arc(rect(4), (n(3), n(2)), (n(1), n(0)), 0),
            0x81A => p.arc(rect(4), (n(3), n(2)), (n(1), n(0)), 2),
            0x830 => p.arc(rect(4), (n(3), n(2)), (n(1), n(0)), 1),
            0x324 | 0x325 => {
                let v = points(2, u16_(d, 0) as usize);
                p.poly(&v, f == 0x324);
            }
            0x538 => {
                let k = u16_(d, 0) as usize;
                let mut at = 2 + 2 * k;
                let mut v = vec![];
                for i in 0..k.min(d.len() / 2) {
                    let n = u16_(d, 2 + 2 * i) as usize;
                    v.push((p.map_all(&points(at, n)), true));
                    at += 4 * n;
                }
                p.draw(v, true, true);
            }
            0x41F => {
                let (x, y) = (n(3), n(2));
                p.fill_rect([x, y, x + 1., y + 1.], Some(Brush::Solid(colorref(u32_(d, 0)), 1.)));
            }
            0x61D => p.pattern([n(5), n(4), n(5) + n(3), n(4) + n(2)], u32_(d, 0)),
            0x521 => {
                let k = (u16_(d, 0) as usize).min(d.len());
                let t = from(d, 2);
                let t = decode(&t[..k.min(t.len())], p.dc.font.charset);
                let at = 2 + k + k % 2;
                p.text(&t, (i16_(d, at + 2), i16_(d, at)), None, None);
            }
            0xA32 => {
                let (k, flags) = (u16_(d, 4) as usize, u16_(d, 6));
                let boxed = flags & 6 != 0;
                let at = if boxed { 16 } else { 8 };
                let t = from(d, at);
                let steps = from(d, at + k + k % 2);
                let steps: Vec<f64> = steps.chunks_exact(2).take(k).map(|c| i16_(c, 0)).collect();
                let t = decode(&t[..k.min(t.len())], p.dc.font.charset);
                let back = (flags & 2 != 0 && boxed).then(|| [i16_(d, 8), i16_(d, 10), i16_(d, 12), i16_(d, 14)]);
                p.text(&t, (i16_(d, 2), i16_(d, 0)), (steps.len() == k && k > 0).then_some(&steps[..]), back);
            }
            0xF43 | 0xB41 | 0x940 | 0xD33 => bits(&mut p, f, d),
            0x12D => match objects.v.get(u16_(d, 0) as usize) {
                Some(Some(Object::Pen(x))) => p.dc.pen = x.clone(),
                Some(Some(Object::Brush(x))) => p.dc.brush = x.clone(),
                Some(Some(Object::Font(x))) => p.dc.font = x.clone(),
                _ => {}
            },
            0x1F0 => {
                let i = u16_(d, 0) as usize;
                if let Some(o) = objects.v.get_mut(i) {
                    *o = None;
                    objects.free = objects.free.min(i);
                }
            }
            0x2FA => objects.add(Object::Pen(pen(u16_(d, 0) as u32, i16_(d, 2), colorref(u32_(d, 6))))),
            0x2FC => objects.add(Object::Brush(brush(u16_(d, 0) as u32, u32_(d, 2)))),
            0x2FB => {
                let name = from(d, 18);
                let name = &name[..name.iter().position(|c| *c == 0).unwrap_or(name.len()).min(64)];
                let flag = |i: usize| d.get(i).is_some_and(|v| *v != 0);
                let charset = d.get(13).copied().unwrap_or(0);
                objects.add(
                    Object::Font(Font {
                        name: decode(name, 0),
                        height: i16_(d, 0),
                        width: i16_(d, 2).abs(),
                        angle: i16_(d, 4),
                        bold: u16_(d, 8) >= 600,
                        italic: flag(10),
                        underline: flag(11),
                        strike: flag(12),
                        charset,
                    }),
                );
            }
            0x142 | 0x1F9 => {
                let b = if f == 0x142 { bitmap::packed(from(d, 4), &mut p.pixels_left) } else { None };
                let color = if let Some(Source::Pixels(b)) = b { b.mean() } else { 0x80_8080 };
                objects.add(Object::Brush(Some(Brush::Solid(color, 1.))));
            }
            0x6FF => objects.add(Object::Region([i16_(d, 14), i16_(d, 16), i16_(d, 18), i16_(d, 20)])),
            0xF7 | 0x6FE => objects.add(Object::Other),
            _ => {}
        }
    }
    p.finish()
}

/// Brush of GDI from its style and its colour.
pub fn brush(style: u32, color: u32) -> Option<Brush> {
    match style {
        1 => None,
        2 => Some(Brush::Hatch(colorref(color))),
        3..=8 => Some(Brush::Solid(0x80_8080, 1.)),
        _ => Some(Brush::Solid(colorref(color), 1.)),
    }
}

/// The records that carry a bitmap.
fn bits(p: &mut Player, f: u16, d: &[u8]) {
    let n = |i: usize| i16_(d, 2 * i);
    // Raster operation, source (x, y, w, h), destination (x, y, w, h) and where the bitmap is.
    let (rop, s, t, at) = match f {
        0xF43 => (u32_(d, 0), [n(6), n(5), n(4), n(3)], [n(10), n(9), n(8), n(7)], 22),
        0xD33 => (COPY, [n(4), n(3), n(6), n(5)], [n(8), n(7), n(6), n(5)], 18),
        // Without a bitmap these are shorter, by one word more.
        0xB41 if d.len() < 40 => (u32_(d, 0), [0.; 4], [n(10), n(9), n(8), n(7)], usize::MAX),
        0xB41 => (u32_(d, 0), [n(5), n(4), n(3), n(2)], [n(9), n(8), n(7), n(6)], 20),
        _ if d.len() < 40 => (u32_(d, 0), [0.; 4], [n(8), n(7), n(6), n(5)], usize::MAX),
        _ => (u32_(d, 0), [n(3), n(2), n(5), n(4)], [n(7), n(6), n(5), n(4)], 16),
    };
    if at == usize::MAX {
        return p.pattern([t[0], t[1], t[0] + t[2], t[1] + t[3]], rop);
    }
    match bitmap::packed(from(d, at), &mut p.pixels_left) {
        Some(Source::Pixels(b)) => p.bitmap(Source::Pixels(b.part(s[0], s[1], s[2], s[3])), t[0], t[1], t[2], t[3], rop),
        Some(b) => p.bitmap(b, t[0], t[1], t[2], t[3], rop),
        None => {}
    }
}
