use super::*;
use crate::Dash;

/// Bytes of integers of 16 and 32 bits and of floats, one after another.
fn w16(v: &[i32]) -> Vec<u8> {
    v.iter().flat_map(|v| (*v as i16).to_le_bytes()).collect()
}
fn w32(v: &[i64]) -> Vec<u8> {
    v.iter().flat_map(|v| (*v as u32).to_le_bytes()).collect()
}
fn floats(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|v| v.to_le_bytes()).collect()
}
fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(|c| c.to_le_bytes()).collect()
}

/// EMF of 100 by 100 pixels at 96 per inch, with these records (kind and data).
fn emf(records: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut h = w32(&[1, 108, 0, 0, 100, 100, 0, 0, 2646, 2646]);
    h.extend(b" EMF");
    h.extend(w32(&[0x10000, 0, 0, 1, 0, 0, 0, 960, 960, 254, 254, 0, 0, 0, 0, 0]));
    assert_eq!(h.len(), 108);
    for (k, d) in records {
        h.extend(w32(&[*k as i64, 8 + d.len().next_multiple_of(4) as i64]));
        h.extend(d);
        h.resize(h.len().next_multiple_of(4), 0);
    }
    h.extend(w32(&[14, 20, 0, 16, 20]));
    h
}
fn wmf(records: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut b = w32(&[0x9AC6_CDD7]);
    b.extend(w16(&[0, 0, 0, 100, 100, 96, 0, 0, 0]));
    b.extend(w16(&[1, 9, 0x300, 0, 0, 10, 0, 0, 0]));
    for (f, d) in records {
        b.extend(w32(&[3 + d.len() as i64 / 2]));
        b.extend(f.to_le_bytes());
        b.extend(d);
    }
    b.extend(w32(&[3]));
    b.extend([0, 0]);
    b
}
/// An EMF with only EMF+ records (kind, flags and data).
fn plus(records: &[(u16, u16, Vec<u8>)]) -> Vec<u8> {
    let mut d = vec![];
    let head = (0x4001, 0, w32(&[0xDBC0_1002, 1, 96, 96]));
    for (k, f, x) in [head].iter().chain(records) {
        let n = x.len().next_multiple_of(4);
        d.extend(k.to_le_bytes());
        d.extend(f.to_le_bytes());
        d.extend(w32(&[12 + n as i64, n as i64]));
        d.extend(x);
        d.resize(d.len().next_multiple_of(4), 0);
    }
    let mut c = w32(&[4 + d.len() as i64]);
    c.extend(b"EMF+");
    c.extend(d);
    emf(&[(70, c)])
}
fn commands(b: &[u8]) -> Vec<Command> {
    read(b, &mut Fonts::default(), 100., 100.).expect("a metafile")
}
/// Painted at 100 by 100: 0xAARRGGBB.
fn painted(b: &[u8]) -> impl Fn(usize, usize) -> u32 {
    let px = pixels(b, &mut Fonts::default(), 100, 100, [0.; 4], 0).expect("a metafile");
    move |x, y| px[y * 100 + x]
}

#[test]
fn emf_shapes_and_state() {
    let b = emf(&[
        (39, w32(&[1, 0, 0x0000FF, 0])), // red brush
        (37, w32(&[1])),
        (37, w32(&[0x8000_0008])), // no pen
        (43, w32(&[10, 10, 50, 50])),
        (33, vec![]),
        (35, floats(&[1., 0., 0., 1., 50., 0.])),
        (30, w32(&[10, 10, 30, 90])),
        (43, w32(&[10, 10, 50, 50])),
        (34, w32(&[-1])),
        (37, w32(&[0x8000_0004])),
        (59, vec![]),
        (27, w32(&[10, 60])),
        (54, w32(&[50, 60])),
        (54, w32(&[50, 90])),
        (61, vec![]),
        (60, vec![]),
        (62, w32(&[0, 0, 0, 0])),
    ]);
    assert!(is_metafile(&b));
    let (w, h) = size(&b).unwrap();
    assert!((w - 100.).abs() < 0.1 && (h - 100.).abs() < 0.1, "{w} {h}");
    let p = painted(&b);
    assert_eq!(p(20, 20), 0xFFFF_0000);
    assert_eq!(p(70, 20), 0xFFFF_0000, "moved by the transform");
    assert_eq!((p(90, 20), p(5, 5)), (0, 0), "clipped, and nothing painted");
    assert_eq!((p(48, 70), p(15, 88)), (0xFF00_0000, 0), "the path is a triangle");
}

#[test]
fn emf_text_with_its_own_distances() {
    let mut t = w32(&[0, 0, 0, 0, 1, 0, 0, 10, 50, 3, 76, 0, 0, 0, 0, 0, 84]);
    t.extend(wide("abc"));
    t.resize(76, 0);
    t.extend(w32(&[30, 20, 10]));
    let mut f = w32(&[1, -12, 0, 0, 0, 700]);
    f.extend([1, 0, 0, 0, 0, 0, 0, 0]);
    f.extend(wide("Carlito"));
    f.resize(4 + 92, 0);
    let b = emf(&[(82, f), (37, w32(&[1])), (18, w32(&[1])), (24, w32(&[0x00FF00])), (22, w32(&[24])), (84, t)]);
    let v = commands(&b);
    let [Command::Text { x, y, size, color, shape, .. }] = &v[..] else { panic!("{v:?}") };
    assert_eq!((x.round(), y.round(), size.round(), *color), (10., 50., 12., 0x00FF00));
    let at: Vec<f32> = shape.glyphs.iter().map(|g| (g.x * size).round()).collect();
    assert_eq!((&at[..], (shape.width * size).round()), (&[0., 30., 50.][..], 60.));
}

/// A font taller than its width asks for: the letters are narrowed, as in the brackets of a formula.
#[test]
fn emf_letters_with_a_width_of_their_own() {
    let drawn = |width: i64| {
        let mut t = w32(&[0, 0, 0, 0, 1, 0, 0, 10, 50, 1, 76, 0, 0, 0, 0, 0, 80]);
        t.extend(wide("M"));
        t.resize(76, 0);
        t.extend(w32(&[20]));
        let mut f = w32(&[1, -40, width, 0, 0, 400]);
        f.extend([0; 8]);
        f.extend(wide("Carlito"));
        f.resize(4 + 92, 0);
        commands(&emf(&[(82, f), (37, w32(&[1])), (18, w32(&[1])), (22, w32(&[24])), (84, t)]))
    };
    let width = |k: i64| {
        let v = drawn(k);
        let [Command::Figure(g)] = &v[..] else { panic!("{v:?}") };
        let (a, b) = g.contours.iter().flat_map(|c| &c.0).fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.0), m.1.max(p.0)));
        b - a
    };
    assert!(matches!(drawn(0)[..], [Command::Text { .. }]));
    assert!((width(40) / width(10) - 4.).abs() < 0.1, "{} {}", width(40), width(10));
}

/// DIB of 2 by 2 pixels and 24 bits, from the top row.
fn dib(px: [u32; 4]) -> Vec<u8> {
    let mut b = w32(&[40, 2, 2]);
    b.extend(w16(&[1, 24]));
    b.extend(w32(&[0, 0, 0, 0, 0, 0]));
    for r in [&px[2..], &px[..2]] {
        r.iter().for_each(|c| b.extend(&c.to_le_bytes()[..3]));
        b.extend([0, 0]);
    }
    b
}
fn stretch(rop: i64, px: [u32; 4]) -> (u32, Vec<u8>) {
    let mut d = w32(&[0, 0, 0, 0, 0, 0, 0, 0, 2, 2, 80, 40, 120, 16, 0, rop, 100, 100]);
    d.extend(dib(px));
    (81, d)
}

#[test]
fn bitmaps_and_masks() {
    let b = emf(&[stretch(0xCC0020, [0xFF0000, 0x00FF00, 0x0000FF, 0xFFFFFF])]);
    let p = painted(&b);
    assert_eq!([p(5, 5), p(95, 5), p(5, 95), p(95, 95)], [0xFFFF_0000, 0xFF00_FF00, 0xFF00_00FF, 0xFFFF_FFFF]);
    // Where the mask is white what is underneath stays; where it is black, the picture.
    let b = emf(&[stretch(0x8800C6, [0xFFFFFF, 0, 0, 0xFFFFFF]), stretch(0xEE0086, [0, 0x00FF00, 0, 0])]);
    let v = commands(&b);
    assert_eq!(v.iter().filter(|c| matches!(c, Command::Image { .. })).count(), 1, "one picture with its transparency");
    let p = painted(&b);
    assert_eq!([p(5, 5), p(95, 5), p(5, 95), p(95, 95)], [0, 0xFF00_FF00, 0xFF00_0000, 0]);
}

#[test]
fn wmf_objects_reuse_places() {
    let b = wmf(&[
        (0x20B, w16(&[0, 0])),
        (0x20C, w16(&[200, 200])),
        (0x2FC, [w16(&[0]), w32(&[0xFF0000]), w16(&[0])].concat()), // blue brush: 0
        (0x2FA, w16(&[5, 0, 0, 0, 0])),                             // no pen: 1
        (0x12D, w16(&[0])),
        (0x12D, w16(&[1])),
        (0x41B, w16(&[100, 100, 0, 0])),
        (0x1F0, w16(&[0])),
        (0x2FC, [w16(&[0]), w32(&[0x00FF00]), w16(&[0])].concat()), // green, in place 0
        (0x12D, w16(&[0])),
        (0x324, w16(&[3, 100, 100, 200, 100, 200, 200])),
    ]);
    assert_eq!(size(&b), Some((100., 100.)));
    let p = painted(&b);
    assert_eq!([p(20, 20), p(90, 60), p(60, 90)], [0xFF00_00FF, 0xFF00_FF00, 0]);
    // Without a header the window says what is seen.
    assert_eq!(size(&b[22..]), Some((400., 400.)));
    assert_eq!(painted(&b[22..])(20, 20), 0xFF00_00FF);
}

#[test]
fn wmf_text() {
    let mut t = w16(&[20, 10, 5, 0]);
    t.extend(b"a\xF1o\x801\0");
    let b = wmf(&[(0x102, w16(&[1])), (0xA32, t)]);
    let v = commands(&b);
    assert!(v.iter().any(|c| matches!(c, Command::Text { shape, .. } if &*shape.text == "año€1")), "{v:?}");
}

#[test]
fn plus_records() {
    let brush = [w32(&[0xDBC0_1002, 4, 0, 0]), floats(&[0., 0., 100., 50.]), w32(&[0xFFFF_0000, 0xFF00_00FF, 0, 0])].concat();
    let b = plus(&[
        (0x4008, 0x101, brush),
        (0x400A, 0, [w32(&[1, 1]), floats(&[0., 0., 100., 50.])].concat()),
        (0x402D, 0, floats(&[0., 50.])),
        (0x400E, 0x8000, [w32(&[0x8000_FF00]), floats(&[0., 0., 40., 40.])].concat()),
    ]);
    let p = painted(&b);
    let (a, z) = (p(2, 25), p(97, 25));
    assert!(a & 0xFF_0000 > 0xF0_0000 && z & 0xFF > 0xF0, "{a:X} {z:X}");
    let c = p(20, 70);
    assert!((0x7E..=0x82).contains(&(c >> 24)) && c >> 8 & 0xFF > 0xFA, "half transparent: {c:X}");
    assert_eq!(p(80, 80), 0);
}

#[test]
fn compressed_and_nested() {
    use std::io::Write;
    let b = emf(&[(43, w32(&[10, 10, 50, 50]))]);
    let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
    z.write_all(&b).unwrap();
    let z = z.finish().unwrap();
    assert!(is_metafile(&z) && !is_metafile(&z[..10]));
    assert_eq!(commands(&z).len(), commands(&b).len());
    // One inside another, with itself as the picture of the innermost.
    let image = |b: &[u8]| [w32(&[0xDBC0_1002, 2, 3, b.len() as i64]), b.to_vec()].concat();
    let put = |b: &[u8]| {
        plus(&[(0x4008, 0x501, image(b)), (0x401A, 1, [w32(&[0, 2]), floats(&[0., 0., 9., 9., 0., 0., 100., 100.])].concat())])
    };
    let one = put(&b);
    assert_eq!(painted(&one)(30, 30), 0xFFFF_FFFF, "the white rectangle");
    painted(&put(&put(&one)))(0, 0);
}

#[test]
fn vectors_for_other_outputs() {
    let b = Arc::new(emf(&[(43, w32(&[10, 10, 50, 50])), stretch(0xCC0020, [0; 4])]));
    let image = |d: &Arc<Vec<u8>>| Command::Image { x: 200., y: 300., w: 50., h: 50., data: d.clone(), clip: [0.; 4] };
    let mut f = None;
    assert!(expand(&[image(&Arc::new(vec![0x89, b'P']))], &mut f).is_none() && f.is_none(), "costs nothing without metafiles");
    let v = expand(&[image(&b)], &mut f).unwrap();
    assert!(matches!(&v[..], [Command::Clip { x: 200., .. }, Command::Figure(_), Command::Image { .. }, Command::EndClip]), "{v:?}");
    let Command::Figure(g) = &v[1] else { panic!() };
    let p = g.contours[0].0[0];
    assert!((p.0 - 205.).abs() < 0.1 && (p.1 - 305.).abs() < 0.1, "{p:?}");
}

#[test]
fn cropped() {
    let b = emf(&[(39, w32(&[1, 0, 0x0000FF, 0])), (37, w32(&[1])), (37, w32(&[0x8000_0008])), (43, w32(&[50, 0, 100, 100]))]);
    let px = pixels(&b, &mut Fonts::default(), 10, 10, [0.5, 0., 0., 0.], 0).unwrap();
    assert!(px.iter().all(|p| *p == 0xFFFF_0000));
}

#[test]
fn dashes_and_modes() {
    // MM_LOMETRIC: tenths of a millimetre, upwards.
    let b = emf(&[(17, w32(&[2])), (12, w32(&[0, 100])), (38, w32(&[1, 1, 0, 0, 0])), (37, w32(&[1])), (27, w32(&[0, 0])), (54, w32(&[127, 127]))]);
    let v = commands(&b);
    let [Command::Figure(g)] = &v[..] else { panic!("{v:?}") };
    let q = g.contours[0].0[1];
    assert!((q.0 - 48.).abs() < 0.2 && (q.1 - 52.).abs() < 0.2, "{q:?}");
    assert_eq!(g.stroke.unwrap().dash, Dash::Dashed);
}

#[test]
fn broken_files() {
    let good = [
        emf(&[(43, w32(&[10, 10, 50, 50])), stretch(0xCC0020, [0; 4])]),
        wmf(&[(0x41B, w16(&[100, 100, 0, 0]))]),
        plus(&[(0x400E, 0x8000, [w32(&[0x8000_FF00]), floats(&[0., 0., 40., 40.])].concat())]),
    ];
    let mut f = Fonts::default();
    for b in good {
        for n in 0..b.len() {
            let _ = read(&b[..n], &mut f, 10., 10.);
            let mut c = b.clone();
            c[n] = 0xFF;
            let _ = (read(&c, &mut f, 10., 10.), size(&c));
        }
    }
    assert!(read(b"nada", &mut f, 10., 10.).is_none());
}
