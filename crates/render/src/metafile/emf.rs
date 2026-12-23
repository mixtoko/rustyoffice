//! Enhanced metafiles (EMF). In the files that also have EMF+ records (`plus`) those are the
//! ones that draw, unless they have something that is not understood and the others can do.
use super::bitmap::{self, Source};
use super::play::{corners, decode, pen, then, Brush, Contour, Dc, Font, Matrix, Object, Player, COPY, IDENTITY, MAX_RECORDS, P};
use super::plus::Plus;
use super::{colorref, f32_, from, i16_, i32_, u16_, u32_};
use crate::{Color, Command, Fonts};
use std::collections::HashMap;

const MAX_OBJECTS: usize = 65_536;

pub fn is_emf(b: &[u8]) -> bool {
    u32_(b, 0) == 1 && b.get(40..44) == Some(b" EMF")
}

struct Header {
    /// Rectangle of the picture, in device pixels.
    frame: [f64; 4],
    per_mm: P,
    /// Size in millimetres.
    mm: P,
}
fn rect(b: &[u8], i: usize) -> [f64; 4] {
    [i32_(b, i), i32_(b, i + 4), i32_(b, i + 8), i32_(b, i + 12)]
}
fn header(b: &[u8]) -> Header {
    let ratio = |a: f64, b: f64| if a > 0. && b > 0. { a / b } else { 96. / 25.4 };
    let per_mm = (ratio(i32_(b, 72), i32_(b, 80)), ratio(i32_(b, 76), i32_(b, 84)));
    let f = rect(b, 24);
    let mut frame = [f[0] / 100. * per_mm.0, f[1] / 100. * per_mm.1, f[2] / 100. * per_mm.0, f[3] / 100. * per_mm.1];
    if !(frame[2] > frame[0] && frame[3] > frame[1]) {
        // A broken frame: the box of what is drawn.
        let r = rect(b, 8);
        frame = [r[0], r[1], (r[2] + 1.).max(r[0] + 1.), (r[3] + 1.).max(r[1] + 1.)];
    }
    Header { frame, per_mm, mm: ((frame[2] - frame[0]) / per_mm.0, (frame[3] - frame[1]) / per_mm.1) }
}
pub fn size(b: &[u8]) -> Option<(f64, f64)> {
    let h = header(b);
    Some((h.mm.0 / 25.4 * 96., h.mm.1 / 25.4 * 96.))
}

fn matrix(d: &[u8], i: usize) -> Matrix {
    std::array::from_fn(|k| f32_(d, i + 4 * k))
}
fn points(d: &[u8], at: usize, n: usize, short: bool) -> Vec<P> {
    let d = from(d, at);
    if short {
        d.chunks_exact(4).take(n).map(|c| (i16_(c, 0), i16_(c, 2))).collect()
    } else {
        d.chunks_exact(8).take(n).map(|c| (i32_(c, 0), i32_(c, 4))).collect()
    }
}
fn wide(d: &[u8], at: usize, n: usize) -> String {
    let v = from(d, at).chunks_exact(2).take(n).map(|c| u16::from_le_bytes([c[0], c[1]]));
    char::decode_utf16(v).map(|c| c.unwrap_or('\u{FFFD}')).collect()
}

/// Kind and data (with its header) of each record.
fn each(b: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
    let mut i = (u32_(b, 4) as usize).max(8);
    std::iter::from_fn(move || {
        let (kind, len) = (u32_(b, i), u32_(b, i.saturating_add(4)) as usize);
        let d = b.get(i..i.saturating_add(len).min(b.len())).filter(|d| d.len() >= 8 && kind != 14)?;
        i += len;
        Some((kind, d))
    })
    .take(MAX_RECORDS)
}
/// The EMF+ records of a comment.
fn plus_of(kind: u32, d: &[u8]) -> Option<&[u8]> {
    if kind != 70 || d.get(12..16) != Some(b"EMF+") {
        return None;
    }
    d.get(16..12usize.saturating_add(u32_(d, 8) as usize).min(d.len()).max(16))
}

pub fn play(b: &[u8], fonts: &mut Fonts, w: f64, h: f64) -> Option<Vec<Command>> {
    let head = header(b);
    let f = head.frame;
    let (kx, ky) = (w / (f[2] - f[0]), h / (f[3] - f[1]));
    let mut p = Player::new(fonts, w, h);
    p.base = [kx, 0., 0., ky, -f[0] * kx, -f[1] * ky];
    p.per_mm = head.per_mm;
    let mut objects: HashMap<u32, Object> = HashMap::new();
    let mut plus: Option<Plus> = None;
    for (kind, d) in each(b) {
        if p.full {
            break;
        }
        match plus_of(kind, d) {
            Some(x) => {
                let e = plus.get_or_insert_with(|| Plus::new(each(b).filter_map(|(k, d)| plus_of(k, d))));
                e.comment(&mut p, x);
                // The older records only draw where the newer ones let them.
                p.mute = e.active && !e.gdi;
            }
            None => record(&mut p, &mut objects, kind, d),
        }
    }
    Some(p.finish())
}

fn record(p: &mut Player, objects: &mut HashMap<u32, Object>, kind: u32, d: &[u8]) {
    let n = |i: usize| i32_(d, i);
    match kind {
        // Beziers, polygons and lines, with coordinates of 32 and 16 bits.
        2..=6 | 85..=89 => {
            let short = kind >= 85;
            let v = points(d, 28, u32_(d, 24) as usize, short);
            let Some(&end) = v.last() else { return };
            match kind {
                2 | 85 => {
                    let c = p.curve(&p.map_all(&v));
                    p.draw(vec![(c, false)], false, true);
                }
                3 | 86 => p.poly(&v, true),
                4 | 87 => p.poly(&v, false),
                5 | 88 => {
                    let mut c = vec![p.map(p.dc.at)];
                    c.extend(p.map_all(&v));
                    let mut c = p.curve(&c);
                    c.remove(0);
                    p.line_to(c, end);
                }
                _ => {
                    let v = p.map_all(&v);
                    p.line_to(v, end);
                }
            }
        }
        7 | 8 | 90 | 91 => {
            let (k, total) = (u32_(d, 24) as usize, u32_(d, 28) as usize);
            let k = k.min(d.len() / 4);
            let all = points(d, 32usize.saturating_add(4 * k), total, kind >= 90);
            let closed = matches!(kind, 8 | 91);
            let (mut v, mut at): (Vec<Contour>, usize) = (vec![], 0);
            for j in 0..k {
                let n = u32_(d, 32 + 4 * j) as usize;
                let end = at.saturating_add(n).min(all.len());
                v.push((p.map_all(&all[at..end]), closed));
                at = end;
            }
            p.draw(v, closed, true);
        }
        56 | 92 => {
            let k = u32_(d, 24) as usize;
            let short = kind == 92;
            let v = points(d, 28, k, short);
            let types = from(d, 28 + v.len() * if short { 4 } else { 8 });
            poly_draw(p, &v, types);
        }
        9 if n(8) != 0. && n(12) != 0. => (p.dc.window[2], p.dc.window[3]) = (n(8), n(12)),
        10 => (p.dc.window[0], p.dc.window[1]) = (n(8), n(12)),
        11 if n(8) != 0. && n(12) != 0. => (p.dc.viewport[2], p.dc.viewport[3]) = (n(8), n(12)),
        12 => (p.dc.viewport[0], p.dc.viewport[1]) = (n(8), n(12)),
        31 | 32 if [8, 12, 16, 20].iter().all(|i| n(*i) != 0.) => {
            let v = if kind == 31 { &mut p.dc.viewport } else { &mut p.dc.window };
            v[2] *= n(8) / n(12);
            v[3] *= n(16) / n(20);
        }
        15 => {
            let (x, y) = (n(8), n(12));
            p.fill_rect([x, y, x + 1., y + 1.], Some(Brush::Solid(colorref(u32_(d, 16)), 1.)));
        }
        17 => p.dc.mode = u32_(d, 8).clamp(1, 8),
        18 => p.dc.opaque = u32_(d, 8) != 1,
        20 => p.dc.rop = u32_(d, 8),
        22 => p.dc.align = u32_(d, 8),
        24 => p.dc.text_color = colorref(u32_(d, 8)),
        25 => p.dc.back_color = colorref(u32_(d, 8)),
        26 => {
            if let Some(c) = &mut p.dc.clip {
                let (o, q) = (super::play::apply(&p.base, (0., 0.)), super::play::apply(&p.base, (n(8), n(12))));
                *c = [c[0] + q.0 - o.0, c[1] + q.1 - o.1, c[2] + q.0 - o.0, c[3] + q.1 - o.1];
            }
        }
        27 => p.dc.at = (n(8), n(12)),
        30 => {
            let v = p.map_all(&corners(rect(d, 8)));
            p.clip_to(&v, false);
        }
        33 => p.save(),
        34 => p.restore(n(8) as i32),
        35 => p.dc.world = matrix(d, 8),
        36 => {
            let m = matrix(d, 8);
            p.dc.world = match u32_(d, 32) {
                1 => IDENTITY,
                2 => then(&m, &p.dc.world),
                3 => then(&p.dc.world, &m),
                _ => m,
            };
        }
        37 => {
            let id = u32_(d, 8);
            match if id & 0x8000_0000 != 0 { stock(id & 0x7FFF_FFFF) } else { objects.get(&id).cloned() } {
                Some(Object::Pen(x)) => p.dc.pen = x,
                Some(Object::Brush(x)) => p.dc.brush = x,
                Some(Object::Font(x)) => p.dc.font = x,
                _ => {}
            }
        }
        40 => {
            objects.remove(&u32_(d, 8));
        }
        38 | 39 | 82 | 93 | 94 | 95 if objects.len() < MAX_OBJECTS => {
            let id = u32_(d, 8);
            let o = match kind {
                38 => Object::Pen(pen(u32_(d, 12), n(16), colorref(u32_(d, 24)))),
                39 => Object::Brush(super::wmf::brush(u32_(d, 12), u32_(d, 16))),
                82 => Object::Font(font(d)),
                95 => {
                    // Geometric pens have a brush of their own; the others are one pixel wide.
                    let (style, brush) = (u32_(d, 28), u32_(d, 36));
                    let x = pen(style, if style & 0x1_0000 != 0 { n(32) } else { 0. }, colorref(u32_(d, 40)));
                    Object::Pen(x.filter(|_| brush != 1))
                }
                _ => {
                    let at = |i: usize| from(d, u32_(d, i) as usize);
                    let color = match bitmap::dib(at(16), at(24), &mut p.pixels_left) {
                        // One of 1 bit takes the colours of the context.
                        Some(Source::Pixels(b)) if kind == 93 => blend(p.dc.back_color, p.dc.text_color, b.mean()),
                        Some(Source::Pixels(b)) => b.mean(),
                        _ => 0x80_8080,
                    };
                    Object::Brush(Some(Brush::Solid(color, 1.)))
                }
            };
            objects.insert(id, o);
        }
        41 => {
            let (c, r) = ((n(8), n(12)), u32_(d, 16) as f64);
            let (a, sweep) = (-f32_(d, 20).to_radians(), -f32_(d, 24).clamp(-360., 360.).to_radians());
            let v = Player::arc_points([c.0 - r, c.1 - r, c.0 + r, c.1 + r], a, sweep);
            let end = v[v.len() - 1];
            let v = p.map_all(&v);
            p.line_to(v, end);
        }
        42 => p.ellipse(rect(d, 8)),
        43 => p.rect(rect(d, 8)),
        44 => p.round_rect(rect(d, 8), n(24), n(28)),
        45 | 46 | 47 | 55 => {
            let k = match kind {
                45 => 0,
                46 => 1,
                47 => 2,
                _ => 3,
            };
            p.arc(rect(d, 8), (n(24), n(28)), (n(32), n(36)), k);
        }
        54 => {
            let to = (n(8), n(12));
            let v = vec![p.map(to)];
            p.line_to(v, to);
        }
        57 => p.dc.clockwise = u32_(d, 8) == 2,
        59 => {
            p.path.clear();
            p.recording = true;
        }
        60 => p.recording = false,
        61 => {
            if let Some(c) = p.path.last_mut().filter(|_| p.recording) {
                c.1 = true;
                // What follows starts where the figure did.
            }
        }
        62..=64 => p.draw_path(kind != 64, kind != 62),
        67 => {
            p.recording = false;
            let v: Vec<P> = std::mem::take(&mut p.path).into_iter().flat_map(|c| c.0).collect();
            match u32_(d, 8) {
                5 => p.clip_to(&v, true),
                1 => p.clip_to(&v, false),
                _ => {}
            }
        }
        68 => {
            p.recording = false;
            p.path.clear();
        }
        71 | 74 => {
            let at = if kind == 71 { 32 } else { 28 };
            let brush = match objects.get(&u32_(d, 28)).filter(|_| kind == 71) {
                Some(Object::Brush(b)) => b.clone(),
                _ => p.dc.brush.clone(),
            };
            for r in region(from(d, at)) {
                if p.full {
                    break;
                }
                p.fill_rect(r, brush.clone());
            }
        }
        75 => {
            let r = region(from(d, 16));
            let v: Vec<P> = r.iter().flat_map(|r| corners(*r)).map(|q| super::play::apply(&p.base, q)).collect();
            match u32_(d, 12) {
                5 if u32_(d, 8) == 0 => p.dc.clip = None,
                5 => p.clip_to(&v, true),
                1 => p.clip_to(&v, false),
                _ => {}
            }
        }
        83 | 84 | 96 | 97 => {
            let each = if kind < 96 { 1 } else { (u32_(d, 36) as usize).min(d.len() / 40) };
            let first = if kind < 96 { 36 } else { 40 };
            for k in 0..each {
                let t = first + 40 * k;
                let (len, flags) = ((u32_(d, t + 8) as usize).min(d.len()), u32_(d, t + 16));
                let at = u32_(d, t + 12) as usize;
                let s = if matches!(kind, 84 | 97) {
                    wide(d, at, len)
                } else {
                    let x = from(d, at);
                    decode(&x[..len.min(x.len())], p.dc.font.charset)
                };
                // Letters given by their number in the font cannot be known here.
                if flags & 0x10 != 0 {
                    continue;
                }
                let step = if flags & 0x2000 != 0 { 2 } else { 1 };
                let dx = from(d, u32_(d, t + 36) as usize);
                let dx: Vec<f64> = dx.chunks_exact(4 * step).take(len).map(|c| i32_(c, 0)).collect();
                let back = (flags & 2 != 0).then(|| rect(d, t + 20));
                p.text(&s, (n(t), n(t + 4)), (dx.len() == len && len > 0).then_some(&dx[..]), back);
            }
        }
        108 => {
            let (len, flags) = ((u32_(d, 16) as usize).min(d.len()), u32_(d, 20));
            let at = if flags & 0x100 != 0 { 36 } else { 52 };
            let s = if flags & 0x200 != 0 {
                let x = from(d, at);
                decode(&x[..len.min(x.len())], p.dc.font.charset)
            } else {
                wide(d, at, len)
            };
            p.text(&s, (n(8), n(12)), None, None);
        }
        // Bitmaps: destination, then where the header and the pixels are.
        76 | 77 | 78 | 114 | 116 => {
            let r = [n(24), n(28), n(32), n(36)];
            let rop = u32_(d, 40);
            let at = |i: usize| from(d, u32_(d, i) as usize);
            if u32_(d, 84) == 0 {
                if kind < 79 {
                    p.pattern([r[0], r[1], r[0] + r[2], r[1] + r[3]], rop);
                }
                return;
            }
            let Some(s) = bitmap::dib(at(84), at(92), &mut p.pixels_left) else { return };
            let wh = if matches!(kind, 77 | 114 | 116) { (n(100), n(104)) } else { (r[2], r[3]) };
            let s = match s {
                Source::Pixels(mut b) => {
                    // The source is another device: its rows count from the top.
                    b.upwards = false;
                    if kind == 114 {
                        // Constant opacity, and that of each pixel with the colour already multiplied.
                        let (all, each) = (rop >> 16 & 0xFF, rop >> 24 == 1 && b.alpha);
                        b.each(|q| {
                            let a = if each { q[3] as u32 } else { 255 };
                            let c = |v: u8| if each && a > 0 { (v as u32 * 255 / a).min(255) as u8 } else { v };
                            [c(q[0]), c(q[1]), c(q[2]), (a * all / 255) as u8]
                        });
                    } else if kind == 116 {
                        let key = colorref(rop).to_be_bytes();
                        b.each(|q| [q[0], q[1], q[2], if q[..3] == key[1..] { 0 } else { 255 }]);
                    } else {
                        b.alpha = false;
                    }
                    Source::Pixels(b.part(n(44), n(48), wh.0, wh.1))
                }
                s => s,
            };
            p.bitmap(s, r[0], r[1], r[2], r[3], if matches!(kind, 114 | 116) { COPY } else { rop });
        }
        80 | 81 => {
            let at = |i: usize| from(d, u32_(d, i) as usize);
            let Some(s) = bitmap::dib(at(48), at(56), &mut p.pixels_left) else { return };
            let s = match s {
                Source::Pixels(mut b) => {
                    b.alpha = false;
                    Source::Pixels(b.part(n(32), n(36), n(40), n(44)))
                }
                s => s,
            };
            let (w, h, rop) = if kind == 81 { (n(72), n(76), u32_(d, 68)) } else { (n(40), n(44), COPY) };
            p.bitmap(s, n(24), n(28), w, h, rop);
        }
        118 => gradient(p, d),
        _ => {}
    }
}

fn poly_draw(p: &mut Player, v: &[P], types: &[u8]) {
    let mut k = 0;
    while let (Some(&q), Some(&t)) = (v.get(k), types.get(k)) {
        match t & 6 {
            6 => p.dc.at = q,
            4 if k + 2 < v.len() => {
                let mut c = vec![p.map(p.dc.at)];
                c.extend(p.map_all(&v[k..k + 3]));
                let mut c = p.curve(&c);
                c.remove(0);
                p.line_to(c, v[k + 2]);
                k += 2;
            }
            _ => {
                let c = vec![p.map(q)];
                p.line_to(c, q);
            }
        }
        if types.get(k).is_some_and(|t| t & 1 != 0) {
            if let Some(c) = p.path.last_mut().filter(|_| p.recording) {
                c.1 = true;
            }
        }
        k += 1;
    }
}

/// Rectangles of a region.
fn region(d: &[u8]) -> Vec<[f64; 4]> {
    let k = (u32_(d, 8) as usize).min(d.len() / 16);
    from(d, 32).chunks_exact(16).take(k).map(|c| rect(c, 0)).collect()
}

fn font(d: &[u8]) -> Font {
    let flag = |i: usize| d.get(i).is_some_and(|v| *v != 0);
    let name = wide(d, 40, 32);
    Font {
        name: name.split('\0').next().unwrap_or("").to_string(),
        height: i32_(d, 12),
        width: i32_(d, 16).abs(),
        angle: i32_(d, 20),
        bold: u32_(d, 28) >= 600,
        italic: flag(32),
        underline: flag(33),
        strike: flag(34),
        charset: d.get(35).copied().unwrap_or(0),
    }
}

/// Objects that always exist.
fn stock(id: u32) -> Option<Object> {
    let solid = |c| Object::Brush(Some(Brush::Solid(c, 1.)));
    Some(match id {
        0 => solid(0xFF_FFFF),
        1 => solid(0xC0_C0C0),
        2 => solid(0x80_8080),
        3 => solid(0x40_4040),
        4 => solid(0),
        5 => Object::Brush(None),
        6 => Object::Pen(pen(0, 0., 0xFF_FFFF)),
        7 => Object::Pen(pen(0, 0., 0)),
        8 => Object::Pen(None),
        10..=17 => Object::Font(Font { bold: id == 13, ..Font::default() }),
        18 => solid(0xFF_FFFF),
        19 => Object::Pen(pen(0, 0., 0)),
        _ => return None,
    })
}

/// `a` where `m` is white and `b` where it is black.
fn blend(a: Color, b: Color, m: Color) -> Color {
    ooxml::theme::mix(b, a, (m & 0xFF) as f64 / 255.)
}

fn gradient(p: &mut Player, d: &[u8]) {
    let (nv, nt) = ((u32_(d, 24) as usize).min(d.len() / 16), (u32_(d, 28) as usize).min(d.len() / 8));
    let mode = u32_(d, 32);
    let vertex = |k: u32| -> Option<(P, Color)> {
        let k = k as usize;
        if k >= nv {
            return None;
        }
        let v = from(d, 36 + 16 * k);
        let c = |i: usize| (u16_(v, i) >> 8) as u32;
        Some(((i32_(v, 0), i32_(v, 4)), c(8) << 16 | c(10) << 8 | c(12)))
    };
    let at = 36 + 16 * nv;
    for k in 0..nt {
        if p.full {
            return;
        }
        if mode == 2 {
            let i = at + 12 * k;
            if let (Some(a), Some(b), Some(c)) = (vertex(u32_(d, i)), vertex(u32_(d, i + 4)), vertex(u32_(d, i + 8))) {
                // A triangle with a colour in each corner: the mean one.
                let color = ooxml::theme::mix(ooxml::theme::mix(a.1, b.1, 0.5), c.1, 1. / 3.);
                let v = vec![(p.map_all(&[a.0, b.0, c.0]), true)];
                p.paint(v, Some(&Brush::Solid(color, 1.)), None);
            }
            continue;
        }
        let i = at + 8 * k;
        if let (Some(a), Some(b)) = (vertex(u32_(d, i)), vertex(u32_(d, i + 4))) {
            let to = if mode == 0 { (b.0 .0, a.0 .1) } else { (a.0 .0, b.0 .1) };
            let brush = Brush::Linear(a.0, to, vec![(0., a.1, 1.), (1., b.1, 1.)]);
            p.fill_rect([a.0 .0, a.0 .1, b.0 .0, b.0 .1], Some(brush));
        }
    }
}

/// A context for the EMF+ records, apart from that of the others.
pub fn plus_dc() -> Dc {
    Dc { mode: 8, pen: None, brush: None, opaque: false, ..Dc::default() }
}
