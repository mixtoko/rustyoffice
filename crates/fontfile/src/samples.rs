//! Small PostScript fonts made in code, for the tests and the seeds of the fuzzer.

/// A CFF font by hand: `.notdef`, `A` (a square through a subroutine) and `Aacute`-like glyph
/// made with `endchar` from two others.
pub fn cff() -> Vec<u8> {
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
    debug_assert_eq!(top.len(), top_len);
    cat(&[&head, &name, &top, &strings, &gsubrs, &charset, &glyphs])
}

fn encrypt(b: &[u8], mut r: u16) -> Vec<u8> {
    [0u8; 4].iter().chain(b).map(|p| {
        let c = p ^ (r >> 8) as u8;
        r = (c as u16).wrapping_add(r).wrapping_mul(52845).wrapping_add(22719);
        c
    }).collect()
}
/// A Type 1 font by hand: a triangle, in code 5; its private part in binary or in hexadecimal.
pub fn type1(hex: bool) -> Vec<u8> {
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

/// A CID-keyed CFF font of `n` glyphs, all the same square, with their CIDs backwards.
pub fn cid(n: u16) -> Vec<u8> {
    // An index of `n` equal items.
    let index = |n: u16, x: &[u8]| {
        let mut o = n.to_be_bytes().to_vec();
        if n > 0 {
            o.push(4);
            (0..=n as u32).for_each(|k| o.extend_from_slice(&(1 + k * x.len() as u32).to_be_bytes()));
            (0..n).for_each(|_| o.extend_from_slice(x));
        }
        o
    };
    let int = |v: usize| [&[29][..], &(v as u32).to_be_bytes()].concat();
    // 0 0 rmoveto, 100 vlineto...: numbers are written with 139 added.
    let glyphs = index(n, &[139, 139, 21, 239, 239, 39, 6, 14]);
    let mut charset = vec![0u8];
    (1..n).rev().for_each(|c| charset.extend_from_slice(&c.to_be_bytes()));
    let select = [&[3, 0, 1, 0, 0, 0][..], &n.to_be_bytes()].concat();
    let private = index(1, &[139, 139, 18]);
    let top_len = 5 + 6 + 7 + 6 + 7 + 3;
    let base = 4 + index(1, b"T").len() + index(1, &vec![0; top_len]).len() + 2 + 2;
    let top = [
        &[139, 139, 139, 12, 30][..], &int(base), &[15],
        &int(base + charset.len()), &[12, 37],
        &int(base + charset.len() + select.len()), &[17],
        &int(base + charset.len() + select.len() + glyphs.len()), &[12, 36],
        &[139, 12, 34],
    ].concat();
    debug_assert_eq!(top.len(), top_len);
    [&[1, 0, 4, 1][..], &index(1, b"T"), &index(1, &top), &[0, 0], &[0, 0], &charset, &select, &glyphs, &private].concat()
}

/// A TrueType file from its tables, without their sums.
fn tables(t: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut o = [&[0, 1, 0, 0][..], &(t.len() as u16).to_be_bytes(), &[0; 6]].concat();
    let mut at = 12 + 16 * t.len();
    for (n, b) in t {
        o.extend_from_slice(*n);
        for v in [0, at, b.len()] {
            o.extend_from_slice(&(v as u32).to_be_bytes());
        }
        at += b.len();
    }
    t.iter().for_each(|x| o.extend_from_slice(&x.1));
    o
}

/// The tables of a font of `n` glyphs that are all the first one, `glyf`.
fn font_of(n: u16, glyf: Vec<u8>, cmap: Vec<u8>) -> Vec<u8> {
    let mut head = vec![0; 54];
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    head[51] = 1;
    let mut hhea = vec![0; 36];
    hhea[4..6].copy_from_slice(&900u16.to_be_bytes());
    hhea[35] = 1;
    let maxp = [&[0, 1, 0, 0][..], &n.to_be_bytes()].concat();
    // From 0 to the end, and back to 0: every other glyph is it.
    let loca: Vec<u8> = (0..=n as u32).flat_map(|k| (if k % 2 == 1 { glyf.len() as u32 } else { 0 }).to_be_bytes()).collect();
    tables(&[(b"head", head), (b"hhea", hhea), (b"hmtx", vec![1, 0, 0, 0]), (b"maxp", maxp), (b"loca", loca), (b"glyf", glyf), (b"cmap", cmap)])
}

/// A font with `n` glyphs that are the same data: `size` contours with no order, or, if
/// `whole`, a line of `size` points.
pub fn same_glyph(n: u16, size: u16, whole: bool) -> Vec<u8> {
    let mut glyf = if whole { 1u16.to_be_bytes().to_vec() } else { size.to_be_bytes().to_vec() };
    glyf.extend([0; 8]);
    if whole {
        glyf.extend((size - 1).to_be_bytes());
        glyf.extend([0, 0]);
        // Each flag for 256 points: to the right by 1, up by 1.
        (0..size.div_ceil(256)).for_each(|_| glyf.extend([0x01 | 2 | 16 | 4 | 32 | 8, 255]));
        glyf.extend(vec![1; 2 * size as usize]);
    } else {
        // Ends that go up until the last one.
        (0..size - 1).for_each(|k| glyf.extend(k.to_be_bytes()));
        glyf.extend([0, 0]);
    }
    glyf.resize(glyf.len().next_multiple_of(4), 0);
    // Each character from U+0020 is a glyph.
    let mut cmap = vec![0, 0, 0, 1, 0, 3, 0, 10, 0, 0, 0, 12];
    for v in [12 << 16, 28, 0, 1, 0x20, 0x20 + n as u32 - 1, 0] {
        cmap.extend((v as u32).to_be_bytes());
    }
    font_of(n, glyf, cmap)
}

/// A font with a space and, in `A`, a square; for what it lacks it draws nothing.
pub fn space_and_square() -> Vec<u8> {
    let shorts = |v: &[i16]| v.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>();
    // One contour of four points, all of them on it, without instructions.
    let glyf = [shorts(&[1, 0, 0, 500, 500, 3, 0]), vec![1; 4], shorts(&[0, 500, 0, -500, 0, 0, 500, 0]), vec![0; 2]].concat();
    let mut cmap = vec![0, 0, 0, 1, 0, 3, 0, 10, 0, 0, 0, 12];
    for v in [12 << 16, 40, 0, 2, 0x20, 0x20, 1, 0x41, 0x41, 2] {
        cmap.extend((v as u32).to_be_bytes());
    }
    let len = glyf.len() as u32;
    let mut font = font_of(3, glyf, cmap);
    // Of its three glyphs, only the last one has an outline.
    let at = font.windows(4).position(|t| t == b"loca").expect("it has the table") + 8;
    let at = u32::from_be_bytes(font[at..at + 4].try_into().unwrap()) as usize;
    font[at..at + 16].copy_from_slice(&[0, 0, 0, len].map(u32::to_be_bytes).concat());
    font
}

/// A font with 64 character maps of `long` parts that lead nowhere (the most, 1 << 17).
pub fn zero_maps(long: usize) -> Vec<u8> {
    let mut cmap = [&[0u8, 0][..], &64u16.to_be_bytes()].concat();
    for _ in 0..64 {
        cmap.extend([0, 3, 0, 1, 0, 0, 2, 4]);
    }
    for v in [12 << 16, 16 + 12 * long as u32, 0, long as u32] {
        cmap.extend(v.to_be_bytes());
    }
    for k in 0..long as u32 {
        // Beyond the glyphs a font may have: none.
        for v in [k, k, 1 << 20] {
            cmap.extend((v as u32).to_be_bytes());
        }
    }
    font_of(4, vec![0; 12], cmap)
}
