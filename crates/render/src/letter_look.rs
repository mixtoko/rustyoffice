//! Letters that are not drawn as their font has them: wider or narrower, hollow, with a shadow or
//! in relief. The look goes with the shape, so that what moves, turns or cuts a text needs not know.
use crate::fontwork::{outline, Cache, Contours};
use crate::{Color, Shape};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LetterLook {
    /// How wide each letter is, 1 as in its font. The places and advances of the glyphs count it.
    pub stretch: f32,
    pub outline: bool,
    /// A line around letters that keep their colour: its own and how thick it is, in ems.
    pub rim: Option<(Color, f32)>,
    pub shadow: bool,
    /// 1 raised, -1 sunken.
    pub relief: i8,
    /// In per cent: with less than 100, what is behind is seen through them.
    pub opacity: u8,
}
impl Default for LetterLook {
    fn default() -> Self {
        LetterLook { stretch: 1., outline: false, rim: None, shadow: false, relief: 0, opacity: 100 }
    }
}
/// How far a shadow falls, in ems.
const SHADOW: f32 = 0.06;
const RELIEF: f32 = 0.035;

fn luma(c: Color) -> u32 {
    ((c >> 16 & 255) * 299 + (c >> 8 & 255) * 587 + (c & 255) * 114) / 1000
}

impl LetterLook {
    /// Only what changes how they are painted, not where.
    pub fn is_painted_plain(&self) -> bool {
        !self.outline && self.rim.is_none() && !self.shadow && self.relief == 0 && self.opacity >= 100
    }
    /// What is painted under the letters: how far to the right and down in ems, and its colour.
    pub fn under(&self, color: Color) -> Option<(f32, Color)> {
        match self.relief {
            0 if self.shadow => Some((SHADOW, if luma(color) > 180 { 0x404040 } else { 0xB4B4B4 })),
            0 => None,
            r => Some((RELIEF * r.signum() as f32, if luma(color) > 180 || luma(color) < 40 { 0x808080 } else { crate::figure::shaded(color, -0.6) })),
        }
    }
    /// The colour of the letters themselves: black ones in relief are white, as those of Word.
    pub fn inside(&self, color: Color) -> Color {
        if self.outline || self.relief != 0 && luma(color) < 40 { 0xFFFFFF } else { color }
    }
    /// The colour of the line around them and its thickness in ems.
    pub fn contour(&self, color: Color) -> Option<(Color, f32)> {
        if self.outline { Some((color, 0.03)) } else { self.rim }
    }
}

impl Shape {
    /// With another look, and `gap` ems more after each letter.
    pub fn dressed(&self, look: LetterLook, gap: f32) -> Shape {
        let k = look.stretch / self.look.stretch;
        let mut more = 0.;
        let glyphs = self
            .glyphs
            .iter()
            .map(|g| {
                let mut g = *g;
                g.x = g.x * k + more;
                g.advance = g.advance * k + gap;
                more += gap;
                g
            })
            .collect();
        Shape { text: self.text.clone(), faces: self.faces.clone(), glyphs, width: self.width * k + more, rtl: self.rtl, look }
    }
}

/// The outlines of the letters of a font, kept from one time to the next.
#[derive(Default)]
pub struct Outlines(Cache);
impl Outlines {
    /// Each letter of a text as closed lines, where it is painted.
    pub fn letters(&mut self, s: &Shape, (x, y): (f32, f32), size: f32, rotation: f32) -> Vec<Contours> {
        let (sn, cs) = rotation.to_radians().sin_cos();
        s.glyphs
            .iter()
            .filter_map(|g| {
                let o = outline(&mut self.0, s.faces.get(g.face as usize)?, g.id);
                let at = |p: &(f32, f32)| {
                    let (u, v) = ((g.x + p.0 * s.look.stretch) * size, (g.y + p.1) * size);
                    (x + u * cs - v * sn, y - u * sn - v * cs)
                };
                (!o.is_empty()).then(|| o.iter().map(|(c, closed)| (c.iter().map(at).collect(), *closed)).collect())
            })
            .collect()
    }
}
