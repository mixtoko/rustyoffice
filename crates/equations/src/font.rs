//! The math font: constants, italic correction, accent attachment and glyph variants that
//! grow, from the OpenType MATH table. It is loaded from the system the first time it is needed.
use render::{Face, Fonts};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use swash::{tag_from_bytes, FontRef};

/// Fonts with a MATH table, from the one closest to Word to the most common.
const CANDIDATES: [&str; 6] = ["Cambria Math", "STIX Two Math", "Libertinus Math", "Latin Modern Math", "DejaVu Math TeX Gyre", "Noto Sans Math"];

/// Indices of the constants, in the order of the `MathConstants` table.
pub mod k {
    pub const SCRIPT_SCALE: usize = 0;
    pub const SCRIPT_SCRIPT_SCALE: usize = 1;
    pub const DELIM_MIN: usize = 2;
    pub const DISPLAY_OP_MIN: usize = 3;
    pub const AXIS: usize = 5;
    pub const ACCENT_BASE_HEIGHT: usize = 6;
    pub const SUB_SHIFT_DOWN: usize = 8;
    pub const SUB_TOP_MAX: usize = 9;
    pub const SUB_DROP_MIN: usize = 10;
    pub const SUP_SHIFT_UP: usize = 11;
    pub const SUP_SHIFT_UP_CRAMPED: usize = 12;
    pub const SUP_BOTTOM_MIN: usize = 13;
    pub const SUP_DROP_MAX: usize = 14;
    pub const SUBSUP_GAP_MIN: usize = 15;
    pub const SUP_BOTTOM_MAX_WITH_SUB: usize = 16;
    pub const SPACE_AFTER_SCRIPT: usize = 17;
    pub const UPPER_LIMIT_GAP: usize = 18;
    pub const UPPER_LIMIT_RISE: usize = 19;
    pub const LOWER_LIMIT_GAP: usize = 20;
    pub const LOWER_LIMIT_DROP: usize = 21;
    pub const STACK_TOP: usize = 22;
    pub const STACK_TOP_D: usize = 23;
    pub const STACK_BOTTOM: usize = 24;
    pub const STACK_BOTTOM_D: usize = 25;
    pub const STACK_GAP: usize = 26;
    pub const STACK_GAP_D: usize = 27;
    pub const STRETCH_GAP_ABOVE: usize = 30;
    pub const STRETCH_GAP_BELOW: usize = 31;
    pub const NUM_SHIFT_UP: usize = 32;
    pub const NUM_SHIFT_UP_D: usize = 33;
    pub const DEN_SHIFT_DOWN: usize = 34;
    pub const DEN_SHIFT_DOWN_D: usize = 35;
    pub const NUM_GAP: usize = 36;
    pub const NUM_GAP_D: usize = 37;
    pub const FRACTION_RULE: usize = 38;
    pub const DEN_GAP: usize = 39;
    pub const DEN_GAP_D: usize = 40;
    pub const SKEWED_GAP_H: usize = 41;
    pub const SKEWED_GAP_V: usize = 42;
    pub const OVERBAR_GAP: usize = 43;
    pub const OVERBAR_RULE: usize = 44;
    pub const OVERBAR_EXTRA: usize = 45;
    pub const UNDERBAR_GAP: usize = 46;
    pub const UNDERBAR_RULE: usize = 47;
    pub const UNDERBAR_EXTRA: usize = 48;
    pub const RADICAL_GAP: usize = 49;
    pub const RADICAL_GAP_D: usize = 50;
    pub const RADICAL_RULE: usize = 51;
    pub const RADICAL_EXTRA: usize = 52;
    pub const RADICAL_KERN_BEFORE_DEGREE: usize = 53;
    pub const RADICAL_KERN_AFTER_DEGREE: usize = 54;
    pub const RADICAL_DEGREE_RISE: usize = 55;
    pub const N: usize = 56;
}

/// Reasonable values, in thousandths of an em, for a font without a MATH table.
const DEFAULTS: [i16; k::N] = [
    70, 55, 1300, 1300, 150, 250, 450, 650, 150, 350, 50, 360, 290, 110, 250, 200, 350, 40, 110, 180, 170, 600, 440, 680, 350, 690, 200, 450, 300, 600, 200, 170, 400, 680, 340, 690,
    40, 120, 50, 40, 120, 350, 100, 120, 50, 50, 120, 50, 50, 50, 150, 50, 50, 280, -550, 60,
];

#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub glyph: u16,
    pub begin: u16,
    pub end: u16,
    pub advance: u16,
    pub extensor: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Construction {
    /// Variants from smallest to largest, with their size.
    pub variants: Vec<(u16, u16)>,
    /// Parts from bottom to top (or left to right) to assemble any size.
    pub montage: Vec<Part>,
}

pub struct Mat {
    pub face: Arc<Face>,
    pub upem: f32,
    /// Has a MATH table: otherwise the constants are approximate and there are no variants.
    pub custom: bool,
    k: [i16; k::N],
    italic_correction: HashMap<u16, i16>,
    accent: HashMap<u16, i16>,
    vert: HashMap<u16, Construction>,
    horiz: HashMap<u16, Construction>,
    pub overlap: u16,
    bboxes: Mutex<HashMap<u16, [f32; 4]>>,
}

fn u16_(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]))
}
fn i16_(b: &[u8], i: usize) -> Option<i16> {
    u16_(b, i).map(|x| x as i16)
}
/// Glyphs of a coverage table, in order.
fn coverage(b: &[u8], o: usize) -> Vec<u16> {
    let mut v = vec![];
    match u16_(b, o) {
        Some(1) => {
            let n = u16_(b, o + 2).unwrap_or(0) as usize;
            for i in 0..n {
                match u16_(b, o + 4 + 2 * i) {
                    Some(g) => v.push(g),
                    None => break,
                }
            }
        }
        Some(2) => {
            let n = u16_(b, o + 2).unwrap_or(0) as usize;
            for i in 0..n {
                let r = o + 4 + 6 * i;
                let (Some(a), Some(z), Some(begin)) = (u16_(b, r), u16_(b, r + 2), u16_(b, r + 4)) else { break };
                for g in a..=z.max(a) {
                    let k = begin as usize + (g - a) as usize;
                    if v.len() <= k {
                        v.resize(k + 1, 0);
                    }
                    v[k] = g;
                    if v.len() > 65_536 {
                        return v;
                    }
                }
            }
        }
        _ => {}
    }
    v
}
/// Value table (`MathValueRecord`) per glyph.
fn values(b: &[u8], o: usize) -> HashMap<u16, i16> {
    let mut m = HashMap::new();
    let Some(c) = u16_(b, o) else { return m };
    let n = u16_(b, o + 2).unwrap_or(0) as usize;
    for (i, g) in coverage(b, o + c as usize).into_iter().enumerate().take(n) {
        if let Some(v) = i16_(b, o + 4 + 4 * i) {
            m.insert(g, v);
        }
    }
    m
}
fn constructs(b: &[u8], base: usize, cover_buf: usize, n: usize, from: usize) -> HashMap<u16, Construction> {
    let mut m = HashMap::new();
    if cover_buf == 0 {
        return m;
    }
    for (i, g) in coverage(b, base + cover_buf).into_iter().enumerate().take(n) {
        let Some(off) = u16_(b, from + 2 * i).filter(|o| *o != 0) else { continue };
        let c = base + off as usize;
        let mut con = Construction::default();
        let nv = u16_(b, c + 2).unwrap_or(0) as usize;
        for j in 0..nv.min(64) {
            if let (Some(v), Some(a)) = (u16_(b, c + 4 + 4 * j), u16_(b, c + 6 + 4 * j)) {
                con.variants.push((v, a));
            }
        }
        if let Some(mo) = u16_(b, c).filter(|o| *o != 0) {
            let a = c + mo as usize;
            let np = u16_(b, a + 4).unwrap_or(0) as usize;
            for j in 0..np.min(32) {
                let p = a + 6 + 10 * j;
                let (Some(glyph), Some(begin), Some(end), Some(advance), Some(fl)) = (u16_(b, p), u16_(b, p + 2), u16_(b, p + 4), u16_(b, p + 6), u16_(b, p + 8)) else { break };
                con.montage.push(Part { glyph, begin, end, advance, extensor: fl & 1 != 0 });
            }
        }
        m.insert(g, con);
    }
    m
}

impl Mat {
    fn from_face(face: Arc<Face>) -> Mat {
        let f = face.font();
        let upem = f.metrics(&[]).units_per_em.max(1) as f32;
        let mut m = Mat {
            upem,
            custom: false,
            k: DEFAULTS.map(|v| v),
            italic_correction: HashMap::new(),
            accent: HashMap::new(),
            vert: HashMap::new(),
            horiz: HashMap::new(),
            overlap: (upem * 0.02) as u16,
            bboxes: Mutex::new(HashMap::new()),
            face: face.clone(),
        };
        // The default constants are in thousandths: they are converted to font units.
        for (i, v) in m.k.iter_mut().enumerate() {
            if i > k::SCRIPT_SCRIPT_SCALE && i != k::RADICAL_DEGREE_RISE {
                *v = (*v as f32 * upem / 1000.) as i16;
            }
        }
        let Some(b) = f.table(tag_from_bytes(b"MATH")).filter(|b| b.len() > 10) else { return m };
        let (c, g, v) = (u16_(b, 4).unwrap_or(0) as usize, u16_(b, 6).unwrap_or(0) as usize, u16_(b, 8).unwrap_or(0) as usize);
        if c != 0 && b.len() >= c + 214 {
            for i in 0..4 {
                m.k[i] = i16_(b, c + 2 * i).unwrap_or(m.k[i]);
            }
            for i in 0..51 {
                m.k[4 + i] = i16_(b, c + 8 + 4 * i).unwrap_or(0);
            }
            m.k[k::RADICAL_DEGREE_RISE] = i16_(b, c + 212).unwrap_or(60);
            m.custom = true;
        }
        if g != 0 {
            if let Some(o) = u16_(b, g).filter(|o| *o != 0) {
                m.italic_correction = values(b, g + o as usize);
            }
            if let Some(o) = u16_(b, g + 2).filter(|o| *o != 0) {
                m.accent = values(b, g + o as usize);
            }
        }
        if v != 0 {
            m.overlap = u16_(b, v).unwrap_or(0);
            let (cv, ch) = (u16_(b, v + 2).unwrap_or(0) as usize, u16_(b, v + 4).unwrap_or(0) as usize);
            let (nv, nh) = (u16_(b, v + 6).unwrap_or(0) as usize, u16_(b, v + 8).unwrap_or(0) as usize);
            m.vert = constructs(b, v, cv, nv, v + 10);
            m.horiz = constructs(b, v, ch, nh, v + 10 + 2 * nv);
        }
        m
    }
    fn font(&self) -> FontRef<'_> {
        self.face.font()
    }
    /// Constant in font units (or a percentage, for the scale ones).
    pub fn k(&self, i: usize) -> f32 {
        self.k[i] as f32
    }
    pub fn glyph(&self, c: char) -> u16 {
        self.font().charmap().map(c)
    }
    pub fn advance(&self, g: u16) -> f32 {
        self.font().glyph_metrics(&[]).advance_width(g)
    }
    pub fn italic_correction(&self, g: u16) -> f32 {
        self.italic_correction.get(&g).copied().unwrap_or(0) as f32
    }
    pub fn accent(&self, g: u16) -> Option<f32> {
        self.accent.get(&g).map(|v| *v as f32)
    }
    pub fn vertical(&self, g: u16) -> Option<&Construction> {
        self.vert.get(&g)
    }
    pub fn horizontal(&self, g: u16) -> Option<&Construction> {
        self.horiz.get(&g)
    }
    /// Ink box of the glyph: min x, min y, max x, max y, in font units.
    pub fn bbox(&self, g: u16) -> [f32; 4] {
        if let Some(c) = self.bboxes.lock().ok().and_then(|m| m.get(&g).copied()) {
            return c;
        }
        let c = self.glyf_rect(g).unwrap_or_else(|| self.outline_rect(g));
        if let Ok(mut m) = self.bboxes.lock() {
            if m.len() > 20_000 {
                m.clear();
            }
            m.insert(g, c);
        }
        c
    }
    fn glyf_rect(&self, g: u16) -> Option<[f32; 4]> {
        let f = self.font();
        let head = f.table(tag_from_bytes(b"head"))?;
        let loca = f.table(tag_from_bytes(b"loca"))?;
        let glyf = f.table(tag_from_bytes(b"glyf"))?;
        let len = i16_(head, 50)? != 0;
        let i = g as usize;
        let (a, z) = if len {
            let r = |k: usize| loca.get(4 * k..4 * k + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
            (r(i)?, r(i + 1)?)
        } else {
            (u16_(loca, 2 * i)? as usize * 2, u16_(loca, 2 * i + 2)? as usize * 2)
        };
        if z <= a {
            return Some([0.; 4]);
        }
        Some([i16_(glyf, a + 2)? as f32, i16_(glyf, a + 4)? as f32, i16_(glyf, a + 6)? as f32, i16_(glyf, a + 8)? as f32])
    }
    fn outline_rect(&self, g: u16) -> [f32; 4] {
        let mut cx = swash::scale::ScaleContext::new();
        let mut s = cx.builder(self.font()).size(self.upem).build();
        match s.scale_outline(g) {
            Some(o) => {
                let b = o.bounds();
                [b.min.x, b.min.y, b.max.x, b.max.y]
            }
            None => [0., 0., self.advance(g), self.upem * 0.7],
        }
    }
}

static FONT: Mutex<Option<Arc<Mat>>> = Mutex::new(None);

/// The math font, loaded the first time. With none installed, an ordinary one with
/// approximate measurements.
pub fn font(f: &mut Fonts) -> Arc<Mat> {
    let mut g = FONT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(m) = g.as_ref() {
        return m.clone();
    }
    let m = CANDIDATES
        .iter()
        .find_map(|n| {
            let c = f.exact(n)?;
            let m = Mat::from_face(c);
            m.custom.then_some(m)
        })
        .unwrap_or_else(|| {
            let c = ["DejaVu Serif", "Liberation Serif", "Noto Serif"].iter().find_map(|n| f.exact(n)).unwrap_or_else(|| f.find("Caladea", false, false));
            Mat::from_face(c)
        });
    let m = Arc::new(m);
    *g = Some(m.clone());
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn math_table() {
        let mut f = Fonts::default();
        let m = font(&mut f);
        if !m.custom {
            eprintln!("sin fuente matemática en el sistema: {}", m.face.family);
            return;
        }
        assert!(m.k(k::SCRIPT_SCALE) > 40. && m.k(k::SCRIPT_SCALE) < 100.);
        assert!(m.k(k::AXIS) > 0.);
        let p = m.glyph('(');
        let c = m.vertical(p).expect("los paréntesis crecen");
        assert!(c.variants.len() > 1);
        assert!(!c.montage.is_empty());
        let s = m.glyph('∑');
        assert!(m.vertical(s).is_some_and(|c| !c.variants.is_empty()));
        let x = m.glyph('∫');
        assert!(m.italic_correction(x) > 0.);
        let bbox = m.bbox(m.glyph('x'));
        assert!(bbox[3] > 0. && bbox[2] > bbox[0]);
        assert!(m.accent(m.glyph('\u{302}')).is_some());
    }
}
