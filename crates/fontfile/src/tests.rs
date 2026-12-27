use super::*;
use crate::samples::{cff, type1};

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
fn the_owner_says_if_it_may_be_carried() {
    let b = sample().build().unwrap();
    let e = (0..).map(|i| 12 + 16 * i).find(|i| b[*i..].starts_with(b"OS/2")).unwrap();
    let at = u32::from_be_bytes(b[e + 8..e + 12].try_into().unwrap()) as usize + 8;
    let says = |k: u16| {
        let mut b = b.clone();
        b[at..at + 2].copy_from_slice(&k.to_be_bytes());
        may_be_carried(&b)
    };
    assert!([0, 4, 8, 0x100, 0x104, 6, 0xA].iter().all(|k| says(*k)));
    assert!([2, 0x102, 0x200, 0x208].iter().all(|k| !says(*k)));
    // Cut anywhere, or with its table out of the file, it says nothing.
    let mut out = b.clone();
    out[e + 8..e + 12].fill(0xFF);
    assert!(may_be_carried(&out) && (0..b.len()).step_by(7).all(|n| may_be_carried(&b[..n])));
    // In a collection, each of its own.
    let both = |k: [u16; 2]| {
        let mut o = [&b"ttcf\0\x01\0\0\0\0\0\x02"[..], &20u32.to_be_bytes(), &(20 + b.len() as u32).to_be_bytes()].concat();
        for (i, k) in k.into_iter().enumerate() {
            let mut b = b.clone();
            b[at..at + 2].copy_from_slice(&k.to_be_bytes());
            // Its places are counted from the start of the file.
            let moved = (at - 8 + 20 + i * b.len()) as u32;
            b[e + 8..e + 12].copy_from_slice(&moved.to_be_bytes());
            o.extend(b);
        }
        o
    };
    assert!(may_be_carried(&both([0, 8])) && !may_be_carried(&both([0, 2])) && !may_be_carried(&both([2, 0])));
    assert!((0..30).all(|n| may_be_carried(&both([0, 0])[..n])) && !may_be_carried(b"ttcf\0\x01\0\0\xFF\xFF\xFF\xFF"));
}

#[test]
fn written_and_read_again() {
    let b = sample().build().unwrap();
    let p = Program::parse(b.clone(), &mut MAX_WORK.clone()).unwrap();
    assert_eq!((p.count(), p.units()), (5, 1000));
    let mut work = 1000;
    assert_eq!(p.outline(2, &mut work).unwrap(), square(20., 520.));
    // The same font comes out of reading it whole.
    let again = rebuild(b.clone(), "Test (PDF)", true, false, &mut MAX_WORK.clone()).unwrap();
    assert_eq!(rebuild(again.clone(), "Test (PDF)", true, false, &mut MAX_WORK.clone()).unwrap(), again);
    let Program::TrueType(t) = Program::parse(again, &mut MAX_WORK.clone()).unwrap() else { panic!() };
    assert_eq!(t.by_char('i' as u32), Some(2));
    assert_eq!(t.by_char(0x1F600), Some(3));
    assert_eq!(t.t.advance(2), Some(0.7));
    assert_eq!(truetype::ligatures(&t.t, 9, &mut 100), [(vec![1, 2], 4)]);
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
    // Compressed, as PowerPoint does, it is told apart from a damaged one.
    let mut packed = e.clone();
    packed[12] |= 4;
    assert!(from_eot(&packed).is_none() && is_compressed_eot(&packed));
    assert!([&e[..], &b, b"", &e[..20]].iter().all(|b| !is_compressed_eot(b)));
    assert!(from_eot(&e[..40]).is_none() || from_eot(&e[..40]).unwrap().len() < 40);
}

#[test]
fn compact_fonts() {
    let p = Program::parse(cff(), &mut MAX_WORK.clone()).unwrap();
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

#[test]
fn postscript_fonts() {
    for hex in [false, true] {
        let p = Program::parse(type1(hex), &mut MAX_WORK.clone()).unwrap();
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
            if let Some(p) = Program::parse(b.clone(), &mut MAX_WORK.clone()) {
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

#[test]
fn glyphs_by_their_cid() {
    let p = Program::parse(samples::cid(300), &mut MAX_WORK.clone()).unwrap();
    let Program::Cff(c, _) = &p else { panic!() };
    assert_eq!((c.count(), c.cid), (300, true));
    // They go backwards, after the first.
    assert_eq!([0, 1, 299, 150, 300, 70_000].map(|k| c.by_cid(k)), [Some(0), Some(299), Some(1), Some(150), None, None]);
    assert_eq!(c.outline(7, &mut 1000).unwrap().contours[0].len(), 4);
}

#[test]
fn fonts_that_ask_for_more_than_they_are() {
    // All the work is counted, and what is written goes with what was read.
    let mut work = MAX_WORK;
    let f = samples::same_glyph(65_000, 600, true);
    assert!(f.len() < 2 << 20);
    let out = rebuild(f.clone(), "X", false, false, &mut work).unwrap();
    assert!(out.len() < f.len() * GROWTH + 4 * MIN_ROOM + (4 << 20), "{} from {}", out.len(), f.len());
    let mut work = MAX_WORK;
    assert!(rebuild(samples::zero_maps(1 << 17), "X", false, false, &mut work).is_none());
    assert!(work < MAX_WORK - (1 << 20));
    let mut work = 100_000;
    let _ = rebuild(samples::same_glyph(40_000, 32_000, false), "X", false, false, &mut work);
    assert_eq!(rebuild(f, "X", false, false, &mut work), None);
}

/// A font of a collection on its own, and what is broken or repeats what it has.
#[test]
fn a_font_of_a_collection_goes_alone() {
    let f = samples::same_glyph(5, 20, true);
    let n = u16::from_be_bytes([f[4], f[5]]) as usize;
    let begin = 40;
    let mut c = [&b"ttcf\0\x01\0\0\0\0\0\x02"[..], &(begin as u32).to_be_bytes(), &(begin as u32).to_be_bytes(), &[0; 20], &f].concat();
    for i in 0..n {
        let at = begin + 12 + 16 * i + 8;
        let old = u32::from_be_bytes(c[at..at + 4].try_into().unwrap());
        c[at..at + 4].copy_from_slice(&(old + begin as u32).to_be_bytes());
    }
    let one = alone(&c, begin).unwrap();
    let chars = |b: &[u8]| truetype::Tables::parse(b.to_vec()).unwrap().chars(&mut MAX_WORK.clone());
    assert!(!chars(&f).is_empty() && chars(&one) == chars(&f));
    assert_eq!(alone(&f, 0).as_deref(), Some(&f[..]));
    // Every table is all the file.
    let mut all = c.clone();
    for i in 0..n {
        let at = begin + 12 + 16 * i + 8;
        all[at..at + 4].fill(0);
        let len = all.len() as u32;
        all[at + 4..at + 8].copy_from_slice(&len.to_be_bytes());
    }
    assert_eq!(alone(&all, begin), None);
    for k in 0..c.len() {
        let _ = alone(&c[..k], begin);
    }
    for k in begin..begin + 12 + 16 * n {
        for v in [0, 0x7F, 0xFF] {
            let mut b = c.clone();
            b[k] = v;
            assert!(alone(&b, begin).is_none_or(|x| x.len() <= b.len() + 4));
        }
    }
    assert!(alone(&c, usize::MAX).is_none() && alone(&c, 0).is_none_or(|b| b.len() <= c.len() + 4));
}
