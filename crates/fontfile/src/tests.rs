use super::*;

fn square(x: f32, side: f32) -> Outline {
    let p = |x, y| Point { x, y, on: true };
    Outline { contours: vec![vec![p(x, 0.), p(x, side), p(x + side, side), p(x + side, 0.)]] }
}
fn sample() -> NewFont {
    let mut f = NewFont { family: "Test (PDF)".into(), bold: true, units: 1000, ascent: 0.9, descent: 0.2, gap: 0.03, ..Default::default() };
    for (k, a) in [(0., 0.5), (10., 0.6), (20., 0.7), (30., 1.1), (40., 1.5)] {
        f.glyphs.push((square(k, 500. + k), a));
    }
    for (c, g) in [('f', 1), ('i', 2), ('\u{1F600}', 3)] {
        f.chars.insert(c as u32, g);
    }
    f.ligatures = vec![(vec![1, 2], 4)];
    f
}

#[test]
fn written_and_read_again() {
    let b = sample().build().unwrap();
    let p = Program::parse(b.clone()).unwrap();
    assert_eq!((p.count(), p.units()), (5, 1000));
    let mut work = 1000;
    assert_eq!(p.outline(2, &mut work).unwrap(), square(20., 520.));
    // The same font comes out of reading it whole.
    let again = rebuild(b.clone(), "Test (PDF)", true, false, &mut MAX_WORK.clone()).unwrap();
    assert_eq!(rebuild(again.clone(), "Test (PDF)", true, false, &mut MAX_WORK.clone()).unwrap(), again);
    let Program::TrueType(t) = Program::parse(again).unwrap() else { panic!() };
    assert_eq!(t.by_char('i' as u32), Some(2));
    assert_eq!(t.by_char(0x1F600), Some(3));
    assert_eq!(t.t.advance(2), Some(0.7));
    assert_eq!(truetype::ligatures(&t.t, 9), [(vec![1, 2], 4)]);
}

#[test]
fn the_font_engine_reads_it() {
    let b = sample().build().unwrap();
    let f = swash::FontRef::from_index(&b, 0).unwrap();
    assert_eq!(f.charmap().map('f'), 1);
    assert_eq!(f.charmap().map('\u{1F600}'), 3);
    assert_eq!(f.charmap().map('z'), 0);
    let m = f.metrics(&[]);
    assert!((m.ascent - 900.).abs() < 1. && (m.descent - 200.).abs() < 1. && (m.leading - 30.).abs() < 1.);
    assert_eq!(f.glyph_metrics(&[]).advance_width(1), 600.);
    assert!(f.attributes().weight().0 >= 600, "{:?}", f.attributes().parts());
    let shape = |s: &str| {
        let mut cx = swash::shape::ShapeContext::new();
        let mut sh = cx.builder(f).script(swash::text::Script::Latin).size(1000.).build();
        sh.add_str(s);
        let mut v = vec![];
        sh.shape_with(|c| v.extend(c.glyphs.iter().map(|g| (g.id, g.advance))));
        v
    };
    assert_eq!(shape("if"), [(2, 700.), (1, 600.)]);
    assert_eq!(shape("fif"), [(4, 1500.), (1, 600.)]);
    let mut cx = swash::scale::ScaleContext::new();
    let mut s = cx.builder(f).size(1000.).hint(false).build();
    let o = s.scale_outline(2).unwrap();
    let b = o.bounds();
    assert_eq!((b.min.x, b.max.x, b.max.y), (20., 540., 520.));
}

#[test]
fn eot_round_trip() {
    let b = sample().build().unwrap();
    let e = to_eot(&b, "Test", true, false);
    assert_ne!(e, b);
    assert_eq!(from_eot(&e).unwrap(), b);
    assert_eq!(from_eot(&b).unwrap(), b);
    assert!(from_eot(&e[..40]).is_none() || from_eot(&e[..40]).unwrap().len() < 40);
}

/// A CFF font by hand: `.notdef`, `A` (a square through a subroutine) and `Aacute`-like glyph
/// made with `endchar` from two others.
fn cff() -> Vec<u8> {
    let index = |v: &[&[u8]]| {
        let mut o = (v.len() as u16).to_be_bytes().to_vec();
        if v.is_empty() {
            return o;
        }
        o.push(1);
        let mut at = 1u8;
        o.push(at);
        for x in v {
            at += x.len() as u8;
            o.push(at);
        }
        v.iter().for_each(|x| o.extend_from_slice(x));
        o
    };
    let n = |v: i32| vec![28, (v >> 8) as u8, v as u8];
    let cat = |v: &[&[u8]]| v.concat();
    // Global subroutine 0 (called as -107): 100 hlineto-style square.
    let sub = cat(&[&n(500), &n(500), &n(-500), &[6, 11]]);
    let square = cat(&[&n(50), &n(0), &[21], &n(-107), &[29, 14]]);
    let accent = cat(&[&n(100), &n(200), &n(65), &n(66), &[14]]);
    let glyphs = index(&[&[14], &square, &square, &accent]);
    let head = [1u8, 0, 4, 1].to_vec();
    let name = index(&[b"T"]);
    let gsubrs = index(&[&sub]);
    let strings = index(&[b"odd"]);
    // Offsets are written with five bytes, so that the size of the DICT is known.
    let five = |v: usize| { let mut o = vec![29]; o.extend_from_slice(&(v as u32).to_be_bytes()); o };
    let top_len = 6 * 2 + 5;
    let base = head.len() + name.len() + top_len + strings.len() + gsubrs.len();
    let charset = [0u8, 0, 34, 0, 35, (391u16 >> 8) as u8, 391u16 as u8];
    let top = index(&[&cat(&[&five(base), &[15], &five(base + charset.len()), &[17]])]);
    assert_eq!(top.len(), top_len);
    cat(&[&head, &name, &top, &strings, &gsubrs, &charset, &glyphs])
}

#[test]
fn compact_fonts() {
    let p = Program::parse(cff()).unwrap();
    assert_eq!((p.count(), p.name(1), p.name(3)), (4, Some(&b"A"[..]), Some(&b"odd"[..])));
    assert_eq!((p.by_name(b"B"), p.by_code(b'A'), p.by_code(b'C')), (Some(2), Some(1), None));
    let mut work = 1000;
    let o = p.outline(1, &mut work).unwrap();
    let pts: Vec<_> = o.contours[0].iter().map(|p| (p.x, p.y)).collect();
    assert_eq!(pts, [(100., 0.), (1100., 0.), (1100., 1000.), (100., 1000.)]);
    let a = p.outline(3, &mut work).unwrap();
    assert_eq!(a.contours.len(), 2);
    assert_eq!((a.contours[1][0].x, a.contours[1][0].y), (300., 400.));
    // Out of work: nothing, not a hang.
    assert!(p.outline(1, &mut 3).is_none());
}

fn encrypt(b: &[u8], mut r: u16) -> Vec<u8> {
    [0u8; 4].iter().chain(b).map(|p| {
        let c = p ^ (r >> 8) as u8;
        r = (c as u16).wrapping_add(r).wrapping_mul(52845).wrapping_add(22719);
        c
    }).collect()
}
fn type1(hex: bool) -> Vec<u8> {
    let n = |v: i32| { let mut o = vec![255u8]; o.extend_from_slice(&v.to_be_bytes()); o };
    let mut private = b"dup /Private 8 dict dup begin /lenIV 4 def /Subrs 1 array\n".to_vec();
    let mut entry = |begin: &str, code: Vec<u8>, end: &str| {
        let c = encrypt(&code, 4330);
        private.extend_from_slice(format!("{begin} {} RD ", c.len()).as_bytes());
        private.extend_from_slice(&c);
        private.extend_from_slice(end.as_bytes());
    };
    // Subroutine 0: a line right.
    entry("dup 0", [n(500), vec![6, 11]].concat(), " NP\n");
    entry("ND 2 index /CharStrings 2 dict dup begin /A", [n(50), n(600), vec![13], n(10), vec![4], n(0), vec![10], n(500), vec![7, 9, 14]].concat(), " ND\n");
    entry("/.notdef", [n(0), n(600), vec![13, 14]].concat(), " ND\nend end");
    let mut f = b"%!PS-AdobeFont-1.0: T\n/FontMatrix [0.001 0 0 0.001 0 0] readonly def\n/Encoding 256 array 0 1 255 {1 index exch /.notdef put} for\ndup 5 /A put readonly def\ncurrentfile eexec\n".to_vec();
    let e = encrypt(&private, 55665);
    if hex {
        f.extend(e.iter().flat_map(|b| format!("{b:02x}").into_bytes()));
    } else {
        f.extend_from_slice(&e);
    }
    f
}

#[test]
fn postscript_fonts() {
    for hex in [false, true] {
        let p = Program::parse(type1(hex)).unwrap();
        assert_eq!((p.count(), p.by_code(5), p.by_name(b".notdef")), (2, Some(0), Some(1)));
        let o = p.outline(0, &mut 1000).unwrap();
        let pts: Vec<_> = o.contours[0].iter().map(|p| (p.x, p.y)).collect();
        assert_eq!(pts, [(100., 20.), (1100., 20.), (1100., 1020.)]);
    }
}

#[test]
fn a_cubic_stays_close() {
    let mut p = Pen::new([1., 0., 0., 1., 0., 0.]);
    p.curve_by([0., 552., 448., 448., 552., 0.]);
    let o = p.finish().unwrap();
    let c = &o.contours[0];
    // A quarter of a circle of radius 1000 around (1000, 0), its points on it.
    for q in c.iter().filter(|q| q.on) {
        assert!(((q.x - 1000.).hypot(q.y) - 1000.).abs() < 1., "{q:?}");
    }
    assert!(c.len() > 4 && c.len() < 20);
}

#[test]
fn damage_does_no_harm() {
    // Every byte of each kind changed in a few ways, and every cut.
    for f in [sample().build().unwrap(), cff(), type1(false)] {
        let play = |b: Vec<u8>| {
            if let Some(p) = Program::parse(b.clone()) {
                let mut work = 100_000;
                for g in 0..p.count().min(8) as u16 {
                    let _ = p.outline(g, &mut work);
                    let _ = p.name(g);
                }
            }
            let _ = rebuild(b, "X", false, false, &mut MAX_WORK.clone());
        };
        for i in 0..f.len() {
            for v in [0u8, 1, 0x7F, 0xFF, f[i] ^ 0x80] {
                let mut b = f.clone();
                b[i] = v;
                play(b);
            }
            play(f[..i].to_vec());
        }
    }
}
