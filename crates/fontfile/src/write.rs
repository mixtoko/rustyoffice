//! Writes a TrueType font: simple glyphs without instructions, character maps, advances and,
//! for the ligatures, a `GSUB` table. The font engine reads nothing else of fonts from files.
use crate::outline::Outline;
use std::collections::BTreeMap;

/// Most ligatures in a font.
pub const MAX_LIGATURES: usize = 512;
/// Largest `glyf` table.
const MAX_GLYF: usize = 32 << 20;

/// A font to be written. Glyph 0 is what is drawn for missing characters.
#[derive(Clone, Debug, Default)]
pub struct NewFont {
    pub family: String,
    pub bold: bool,
    pub italic: bool,
    /// Units to the em of the outlines.
    pub units: u16,
    /// Above and below the baseline, and between lines, in ems.
    pub ascent: f32,
    pub descent: f32,
    pub gap: f32,
    /// Outline, and advance in ems.
    pub glyphs: Vec<(Outline, f32)>,
    pub chars: BTreeMap<u32, u16>,
    pub ligatures: Vec<(Vec<u16>, u16)>,
}

struct W(Vec<u8>);
impl W {
    fn u16(&mut self, v: u16) -> &mut W {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    fn i16(&mut self, v: i16) -> &mut W {
        self.u16(v as u16)
    }
    fn u32(&mut self, v: u32) -> &mut W {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    fn set(&mut self, at: usize, v: u16) {
        self.0[at..at + 2].copy_from_slice(&v.to_be_bytes());
    }
}
fn w() -> W {
    W(vec![])
}

struct Bounds {
    b: [i16; 4],
    points: usize,
    contours: usize,
}

/// One simple glyph; nothing if it is blank or does not fit.
fn glyph(o: &Outline) -> (Vec<u8>, Option<Bounds>) {
    let none = (vec![], None);
    let points = o.points();
    if points == 0 || points > u16::MAX as usize || o.contours.len() > i16::MAX as usize {
        return none;
    }
    let mut at = Vec::with_capacity(points);
    let mut b = [i16::MAX, i16::MAX, i16::MIN, i16::MIN];
    for p in o.contours.iter().flatten() {
        // Differences between points have to fit too.
        if !(p.x.abs() < 16_000. && p.y.abs() < 16_000.) {
            return none;
        }
        let (x, y) = (p.x.round() as i16, p.y.round() as i16);
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        at.push((x, y, p.on));
    }
    let mut d = w();
    d.i16(o.contours.len() as i16);
    b.iter().for_each(|v| {
        d.i16(*v);
    });
    let mut end = 0;
    for c in &o.contours {
        end += c.len();
        d.u16((end - 1) as u16);
    }
    d.u16(0);
    let (mut flags, mut xs, mut ys): (Vec<u8>, Vec<u8>, Vec<u8>) = (vec![], vec![], vec![]);
    let (mut px, mut py) = (0i16, 0i16);
    for (x, y, on) in at {
        let mut f = on as u8;
        for (d, out, short, same) in [(x - px, &mut xs, 2, 16), (y - py, &mut ys, 4, 32)] {
            match d {
                0 => f |= same,
                -255..=255 => {
                    f |= short | if d > 0 { same } else { 0 };
                    out.push(d.unsigned_abs() as u8);
                }
                _ => out.extend_from_slice(&d.to_be_bytes()),
            }
        }
        flags.push(f);
        (px, py) = (x, y);
    }
    let mut i = 0;
    while i < flags.len() {
        let n = flags[i..].iter().take(256).take_while(|f| **f == flags[i]).count();
        if n > 2 {
            d.0.extend_from_slice(&[flags[i] | 8, (n - 1) as u8]);
            i += n;
        } else {
            d.0.push(flags[i]);
            i += 1;
        }
    }
    d.0.extend_from_slice(&xs);
    d.0.extend_from_slice(&ys);
    (d.0, Some(Bounds { b, points, contours: o.contours.len() }))
}

fn cmap(chars: &BTreeMap<u32, u16>) -> Vec<u8> {
    // Runs of characters whose glyphs follow each other.
    let mut runs: Vec<(u32, u32, u16)> = vec![];
    for (&c, &g) in chars {
        match runs.last_mut() {
            Some(r) if r.1 + 1 == c && r.2 as u32 + (c - r.0) == g as u32 && (c & 0xFFFF) != 0xFFFF => r.1 = c,
            _ => runs.push((c, c, g)),
        }
    }
    let low: Vec<_> = runs.iter().filter(|r| r.1 < 0xFFFF).chain([&(0xFFFF, 0xFFFF, 0)]).collect();
    let n = low.len();
    let short = 16 + 8 * n <= u16::MAX as usize;
    let mut o = w();
    let four = 4 + if short { 16 } else { 8 };
    o.u16(0).u16(1 + short as u16);
    if short {
        o.u16(3).u16(1).u32(four as u32);
    }
    let twelve = four + if short { 16 + 8 * n } else { 0 };
    o.u16(3).u16(10).u32(twelve as u32);
    if short {
        let k = n.ilog2();
        let range = 2u16 << k;
        o.u16(4).u16((16 + 8 * n) as u16).u16(0).u16(2 * n as u16).u16(range).u16(k as u16).u16(2 * n as u16 - range);
        low.iter().for_each(|r| { o.u16(r.1 as u16); });
        o.u16(0);
        low.iter().for_each(|r| { o.u16(r.0 as u16); });
        low.iter().for_each(|r| { o.u16(if r.0 == 0xFFFF { 1 } else { r.2.wrapping_sub(r.0 as u16) }); });
        low.iter().for_each(|_| { o.u16(0); });
    }
    o.u16(12).u16(0).u32(16 + 12 * runs.len() as u32).u32(0).u32(runs.len() as u32);
    for r in runs {
        o.u32(r.0).u32(r.1).u32(r.2 as u32);
    }
    o.0
}

fn gsub(v: &[(Vec<u16>, u16)]) -> Option<Vec<u8>> {
    let mut by: BTreeMap<u16, Vec<&(Vec<u16>, u16)>> = BTreeMap::new();
    for l in v.iter().filter(|l| (2..=8).contains(&l.0.len())).take(MAX_LIGATURES) {
        by.entry(l.0[0]).or_default().push(l);
    }
    if by.is_empty() {
        return None;
    }
    let mut o = w();
    // Header; both scripts share one; one feature; one lookup.
    o.u16(1).u16(0).u16(10).u16(10 + 26).u16(10 + 26 + 14);
    o.u16(2).0.extend_from_slice(b"DFLT");
    o.u16(14).0.extend_from_slice(b"latn");
    o.u16(14).u16(4).u16(0);
    o.u16(0).u16(0xFFFF).u16(1).u16(0);
    // (ScriptList: 2 + 12 + 4 + 8 bytes.)
    o.u16(1).0.extend_from_slice(b"liga");
    o.u16(8).u16(0).u16(1).u16(0);
    o.u16(1).u16(4);
    o.u16(4).u16(0).u16(1).u16(8);
    let sub = o.0.len();
    o.u16(1).u16(0).u16(by.len() as u16);
    let sets = o.0.len();
    by.iter().for_each(|_| { o.u16(0); });
    for (k, set) in by.values_mut().enumerate() {
        // The longest first: `ffi` before `ff`.
        set.sort_by_key(|l| std::cmp::Reverse(l.0.len()));
        let at = o.0.len();
        o.set(sets + 2 * k, (at - sub) as u16);
        o.u16(set.len() as u16);
        set.iter().for_each(|_| { o.u16(0); });
        for (j, l) in set.iter().enumerate() {
            let here = o.0.len();
            o.set(at + 2 + 2 * j, (here - at) as u16);
            o.u16(l.1).u16(l.0.len() as u16);
            l.0[1..].iter().for_each(|g| { o.u16(*g); });
        }
    }
    let cover = o.0.len() - sub;
    o.set(sub + 2, cover as u16);
    o.u16(1).u16(by.len() as u16);
    by.keys().for_each(|g| { o.u16(*g); });
    Some(o.0)
}

fn names(f: &NewFont) -> Vec<u8> {
    let style = ["Regular", "Bold", "Italic", "Bold Italic"][f.bold as usize + 2 * f.italic as usize];
    let family: String = f.family.chars().take(100).collect();
    let plain: String = family.chars().filter(|c| c.is_ascii_alphanumeric()).take(50).collect();
    let v = [(1u16, family.clone()), (2, style.into()), (4, format!("{family} {style}")), (6, format!("{}-{}", if plain.is_empty() { "Font" } else { &plain }, style.replace(' ', "")))];
    let mut o = w();
    o.u16(0).u16(v.len() as u16).u16(6 + 12 * v.len() as u16);
    let mut text = vec![];
    for (id, s) in v {
        let b: Vec<u8> = s.encode_utf16().flat_map(|u| u.to_be_bytes()).collect();
        o.u16(3).u16(1).u16(0x409).u16(id).u16(b.len() as u16).u16(text.len() as u16);
        text.extend_from_slice(&b);
    }
    o.0.extend_from_slice(&text);
    o.0
}

/// The glyphs of a font as they are written, one after another: their outlines are not kept.
pub(crate) struct Glyphs {
    em: f32,
    /// Largest `glyf`.
    most: usize,
    count: usize,
    glyf: Vec<u8>,
    loca: W,
    hmtx: W,
    all: [i16; 4],
    points: usize,
    contours: usize,
    widest: u16,
}

impl Glyphs {
    pub fn new(units: u16, most: usize) -> Glyphs {
        Glyphs { em: units as f32, most: most.min(MAX_GLYF), count: 0, glyf: vec![], loca: w(), hmtx: w(), all: [i16::MAX, i16::MAX, i16::MIN, i16::MIN], points: 0, contours: 0, widest: 0 }
    }
    /// The number given to the glyph; `None` if it does not fit.
    pub fn add(&mut self, o: &Outline, advance: f32) -> Option<u16> {
        let k = u16::try_from(self.count).ok().filter(|k| *k < u16::MAX)?;
        let (d, b) = glyph(o);
        if self.glyf.len() + d.len() + 3 > self.most {
            return None;
        }
        self.loca.u32(self.glyf.len() as u32);
        self.glyf.extend_from_slice(&d);
        self.glyf.resize(self.glyf.len().next_multiple_of(4), 0);
        let a = (advance * self.em).round().clamp(0., 65_000.) as u16;
        self.widest = self.widest.max(a);
        self.hmtx.u16(a).i16(b.as_ref().map_or(0, |b| b.b[0]));
        if let Some(b) = b {
            let all = self.all;
            self.all = [all[0].min(b.b[0]), all[1].min(b.b[1]), all[2].max(b.b[2]), all[3].max(b.b[3])];
            self.points = self.points.max(b.points);
            self.contours = self.contours.max(b.contours);
        }
        self.count += 1;
        Some(k)
    }
}

impl NewFont {
    /// The font file; `None` if it has too much for one.
    pub fn build(&self) -> Option<Vec<u8>> {
        let mut g = Glyphs::new(self.units, MAX_GLYF);
        for (o, advance) in &self.glyphs {
            g.add(o, *advance)?;
        }
        self.with(g)
    }

    /// The font file with some glyphs already written, in place of its own.
    pub(crate) fn with(&self, g: Glyphs) -> Option<Vec<u8>> {
        let Glyphs { em, count: n, glyf, mut loca, hmtx, mut all, points, contours, widest, .. } = g;
        if n == 0 || !(16..=16384).contains(&self.units) {
            return None;
        }
        let scaled = |v: f32| (v * em).round().clamp(-32_000., 32_000.) as i16;
        loca.u32(glyf.len() as u32);
        if all[0] > all[2] {
            all = [0; 4];
        }
        let (up, down, gap) = (scaled(self.ascent), scaled(self.descent), scaled(self.gap));
        let mut head = w();
        head.u32(0x10000).u32(0x10000).u32(0).u32(0x5F0F_3CF5).u16(0b11).u16(self.units).u32(0).u32(0).u32(0).u32(0);
        all.iter().for_each(|v| { head.i16(*v); });
        head.u16(self.bold as u16 | (self.italic as u16) << 1).u16(6).i16(2).i16(1).i16(0);
        let mut hhea = w();
        hhea.u32(0x10000).i16(up).i16(-down).i16(gap).u16(widest).i16(0).i16(0).i16(all[2]).i16(1).i16(0).i16(0);
        hhea.u32(0).u32(0).i16(0).u16(n as u16);
        let mut maxp = w();
        maxp.u32(0x10000).u16(n as u16).u16(points as u16).u16(contours as u16).u16(0).u16(0).u16(2);
        (0..8).for_each(|_| { maxp.u16(0); });
        let mut os2 = w();
        let first = self.chars.keys().next().map_or(0, |c| (*c).min(0xFFFF)) as u16;
        let last = self.chars.keys().next_back().map_or(0, |c| (*c).min(0xFFFF)) as u16;
        os2.u16(4).i16(scaled(0.5)).u16(if self.bold { 700 } else { 400 }).u16(5).u16(0);
        for v in [0.65, 0.7, 0., 0.14, 0.65, 0.7, 0., 0.48, 0.05, 0.26] {
            os2.i16(scaled(v));
        }
        os2.i16(0).0.extend_from_slice(&[0; 10]);
        os2.u32(1).u32(0).u32(0).u32(0).u32(0x2020_2020);
        os2.u16(if self.bold || self.italic { (self.italic as u16) | (self.bold as u16) << 5 } else { 64 }).u16(first).u16(last);
        os2.i16(up).i16(-down).i16(gap).u16(up.max(0) as u16).u16(down.max(0) as u16).u32(1).u32(0).i16(scaled(0.5)).i16(scaled(0.7)).u16(0).u16(32).u16(8);
        let mut post = w();
        post.u32(0x30000).u32(if self.italic { (-12i32 << 16) as u32 } else { 0 }).i16(scaled(-0.1)).i16(scaled(0.05));
        (0..5).for_each(|_| { post.u32(0); });
        // In order of their names: readers look for them by halves.
        let mut t: Vec<(&[u8; 4], Vec<u8>)> = vec![];
        if let Some(g) = gsub(&self.ligatures) {
            t.push((b"GSUB", g));
        }
        t.extend([(b"OS/2" as &[u8; 4], os2.0), (b"cmap", cmap(&self.chars)), (b"glyf", glyf), (b"head", head.0), (b"hhea", hhea.0), (b"hmtx", hmtx.0), (b"loca", loca.0), (b"maxp", maxp.0), (b"name", names(self)), (b"post", post.0)]);
        Some(assemble(&t))
    }
}

fn sum(b: &[u8]) -> u32 {
    b.chunks(4).fold(0u32, |s, c| {
        let mut x = [0; 4];
        x[..c.len()].copy_from_slice(c);
        s.wrapping_add(u32::from_be_bytes(x))
    })
}
fn assemble(t: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let k = t.len() as u16;
    let pot = 1u16 << k.ilog2();
    let mut o = w();
    o.u32(0x10000).u16(k).u16(pot * 16).u16(k.ilog2() as u16).u16((k - pot) * 16);
    let mut at = 12 + 16 * t.len();
    let mut head = 0;
    for (n, d) in t {
        if *n == b"head" {
            head = at;
        }
        o.0.extend_from_slice(*n);
        o.u32(sum(d)).u32(at as u32).u32(d.len() as u32);
        at += d.len().next_multiple_of(4);
    }
    for (_, d) in t {
        o.0.extend_from_slice(d);
        o.0.resize(o.0.len().next_multiple_of(4), 0);
    }
    let whole = 0xB1B0_AFBAu32.wrapping_sub(sum(&o.0));
    o.0[head + 8..head + 12].copy_from_slice(&whole.to_be_bytes());
    o.0
}
