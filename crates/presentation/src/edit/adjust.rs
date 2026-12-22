//! Adjust values of preset shapes: how round a corner is, how thick an arrow, where a callout
//! points. Written in `a:prstGeom/a:avLst`.
use super::*;
use crate::fontwork::Warp;
use ooxml::xml::Node;

/// The preset of a shape and the adjust values its file says, if it has handles to change them.
pub(crate) fn of_shape(s: &Node) -> Option<Box<Warp>> {
    let g = s.child("spPr")?.child("prstGeom")?;
    let prst = g.attr("prst").filter(|p| render::adjust::has_handles(p))?;
    let read = |g: &Node| Some((g.attr("name")?.to_string(), g.attr("fmla")?.strip_prefix("val ")?.trim().parse::<f64>().ok().filter(|v| v.is_finite())?));
    Some(Box::new((prst.to_string(), g.child("avLst").into_iter().flat_map(|l| l.all_items("gd")).take(8).filter_map(read).collect())))
}

impl Editor {
    /// Changes the adjust values of the preset shape `id`.
    pub fn set_adjust(&mut self, i: usize, id: u32, adj: &[(String, f64)]) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let mut f = Self::shape_mut(&mut x.0, id)?.clone();
            let gds: String = adj.iter().filter(|a| a.1.is_finite()).take(8).map(|(k, v)| format!("<{pa}:gd name=\"{}\" fmla=\"val {}\"/>", ooxml::tree::escape(k), v.round() as i64)).collect();
            let mut n = 0;
            for s in sites_mut(&mut f) {
                let Some(g) = s.child_mut("spPr").and_then(|p| p.child_mut("prstGeom")) else { continue };
                g.remove("avLst");
                let av = x.0.from_text(&format!("<{pa}:avLst>{gds}</{pa}:avLst>"));
                g.children.insert(0, Child::E(av));
                n += 1;
            }
            if n == 0 {
                return Err("esta forma no tiene puntos de ajuste".into());
            }
            *Self::shape_mut(&mut x.0, id)? = f;
            Ok(())
        })
    }
}
