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
