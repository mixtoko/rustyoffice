//! The effects of the shapes and the pictures over the cells. ODF has a shadow, a glow and a soft edge;
//! what else Excel has (inner shadows, reflections, bevels) goes along, and is there again in the XLSX.
use super::excel_kept;
use crate::slides::look::{self, Look, Mirror};
use crate::slides::ppt_kept::{Rule, NONE};
use ooxml::theme::Theme;
use ooxml::xml::Node;

static SHAPE: Rule = Rule {
    name: "a:spPr",
    whole: &["a:effectLst", "a:scene3d", "a:sp3d"],
    order: &["a:xfrm", "a:custGeom", "a:prstGeom", "a:noFill", "a:solidFill", "a:gradFill", "a:blipFill", "a:pattFill", "a:grpFill", "a:ln", "a:effectLst", "a:effectDag", "a:scene3d", "a:sp3d", "a:extLst"],
    ..NONE
};
pub const SAID: &str = "Algunos efectos de las formas y las imágenes se guardan, pero otros programas no los enseñan: reflejos, relieves y sombras interiores.";

/// Attributes of `style:graphic-properties` and of the element itself.
pub fn odf(x: &Node, theme: &Theme) -> (String, String) {
    let Some(pr) = x.child("spPr") else { return Default::default() };
    let l = look::effects_of(pr, theme);
    (look::odf_style(&l, false), look::odf_own(&l) + &excel_kept::attr(&excel_kept::of(&SHAPE, pr)))
}
/// What goes in `xdr:spPr` after its outline. `prop`: an attribute of its style, without prefix; `shown`: whether
/// those of the style are its own, and not those of its letters.
pub fn xlsx(m: &Node, prop: &dyn Fn(&str) -> Option<String>, shown: bool) -> String {
    let mut l = if shown { look::effects_from_odf(&|k| prop(k.rsplit(':').next()?)) } else { Look::default() };
    l.mirror = m.attr("ro:reflection").map(|v| Box::new(Mirror(v.chars().take(400).collect())));
    let mut o = look::pptx_effects(&l);
    excel_kept::over(&SHAPE, &excel_kept::read(&SHAPE, m.attr("ro:excel")), 0, &mut o);
    o
}
