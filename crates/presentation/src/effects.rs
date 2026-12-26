//! The effects of a shape: its own, those of its placeholder or those of its style.
use crate::{Batch, Slide};
use ooxml::theme::Color;
use ooxml::xml::Node;
pub(crate) use render::effects::{Bevel, Effects, Made};

impl Slide<'_, '_> {
    /// The list of effects of a shape: its own, inherited or from its style, with its colour.
    pub(crate) fn effect_list<'n>(&'n self, sp: &[&'n Node], s: &Node) -> Option<(&'n Node, Option<Color>)> {
        if let Some(l) = sp.iter().find_map(|p| p.child("effectLst").or(p.child("effectDag"))) {
            return Some((l, None));
        }
        self.effects_of_theme(s.path(&["style", "effectRef"])?)
    }
    /// Those of the theme that an `effectRef` asks for, with its colour.
    pub(crate) fn effects_of_theme(&self, r: &Node) -> Option<(&Node, Option<Color>)> {
        let i = r.num::<usize>("idx").filter(|i| *i > 0)?;
        Some((self.format("effectStyleLst", i - 1)?.child("effectLst")?, self.theme.color_dml(r)))
    }
    pub(crate) fn effects(&self, sp: &[&Node], s: &Node) -> Effects {
        let bevel = self.bevel(sp, s);
        let Some((l, ph)) = self.effect_list(sp, s) else { return Effects { bevel, ..Effects::default() } };
        Effects { bevel, ..Effects::read(l, ph, &self.theme) }
    }
    /// The bevel of the front of a shape, its own or of its style, seen from the front: whatever its profile, as
    /// wide as it says and with the light where it comes from.
    fn bevel(&self, sp: &[&Node], s: &Node) -> Option<Bevel> {
        let own = |k: &str| sp.iter().find_map(|p| p.child(k));
        let style = || self.format("effectStyleLst", s.path(&["style", "effectRef"])?.num::<usize>("idx")?.checked_sub(1)?);
        let solid = own("sp3d").or_else(|| style()?.child("sp3d"))?;
        let scene = own("scene3d").or_else(|| style()?.child("scene3d"));
        let b = solid.child("bevelT")?;
        let length = |k: &str| b.num::<f32>(k).filter(|v| v.is_finite()).map_or(6., |v| v / crate::EMU).clamp(0., 200.);
        let (wide, tall) = (length("w"), length("h"));
        if wide < 0.5 || tall < 0.25 {
            return None;
        }
        // It stays where it is when the shape turns.
        let turn = own("xfrm").and_then(|x| x.num::<f32>("rot")).filter(|v| v.is_finite()).unwrap_or(0.) / 60_000.;
        let from: f32 = match scene.and_then(|x| x.child("lightRig")).and_then(|l| l.attr("dir")).unwrap_or("t") {
            "tr" => 45.,
            "r" => 90.,
            "br" => 135.,
            "b" => 180.,
            "bl" => 225.,
            "l" => 270.,
            "tl" => 315.,
            _ => 0.,
        };
        let (x, y) = (from - turn).to_radians().sin_cos();
        // The steeper it is, the more it shows.
        let k = (tall / wide).min(1.).sqrt();
        Some(Bevel { wide, by: (-x * wide * 0.6, y * wide * 0.6), opacity: [0.6 * k, 0.45 * k] })
    }
}
impl Slide<'_, '_> {
    /// The glow of all the letters of a text. One that only some of them have is not drawn.
    pub(crate) fn letters(&self, text: &Node) -> Effects {
        let mut runs = text.all_items("p").flat_map(|p| p.all_items("r")).map(|r| r.path(&["rPr", "effectLst", "glow"]));
        let of = |g: &Node| {
            let (c, a) = self.theme.color_alpha(g, None)?;
            Some((c, a as f32, g.num::<f32>("rad").map(|v| v / crate::EMU).filter(|v| *v >= 0.5)?.min(500.))).filter(|g| g.1 > 0.)
        };
        let glow = runs.next().flatten().and_then(of);
        Effects { glow: glow.filter(|_| runs.all(|g| g.and_then(of) == glow)), ..Effects::default() }
    }
}
/// Puts the glow of what is drawn from `begin` on under it.
pub(crate) fn glow(f: &Effects, begin: usize, made: &mut Made, o: &mut Batch) {
    let Some(c) = f.glow_of(begin, made, &o.cmds) else { return };
    o.cmds.insert(begin, c);
    for m in &mut o.para_marks {
        if m.1 .0 >= begin {
            m.1 = (m.1 .0 + 1, m.1 .1 + 1);
        }
    }
}
