//! Outlines of shapes between DrawingML and ODF, for what is not a presentation.
use super::dom::Xml;
use super::model::{Cmd, Kind, Path, Rect, Shape};
use ooxml::xml::Node;
use std::collections::HashMap;

fn emu(pt: f64) -> super::model::Emu {
    (pt * 12_700.).round() as super::model::Emu
}
/// `draw:enhanced-geometry` of an `spPr`. The size, in points.
pub(crate) fn to_odf(sp: &Node, (w, h): (f64, f64), (fh, fv): (bool, bool)) -> String {
    let kind = match sp.children.iter().find(|h| h.is("prstGeom") || h.is("custGeom")) {
        Some(g) if g.is("custGeom") => Kind::Custom(super::read_pptx::paths(g, &render::geometry::sized_guides(g, emu(w) as f32, emu(h) as f32))),
        Some(g) => {
            let gd = g.child("avLst").into_iter().flat_map(|l| l.all_items("gd")).take(50);
            let aj = gd.filter_map(|d| Some((d.attr("name")?.to_string(), d.attr("fmla")?.strip_prefix("val ")?.trim().parse::<i64>().ok()?))).collect();
            Kind::Geom { prst: g.attr("prst").unwrap_or("rect").into(), aj }
        }
        None => Kind::Geom { prst: "rect".into(), aj: vec![] },
    };
    let mut s = Shape::fresh(kind);
    s.bbox = Rect { w: emu(w), h: emu(h), fh, fv, ..Default::default() };
    super::write_odp::odf_geometry(&s)
}
fn dml(k: &Kind) -> String {
    let mut x = Xml::default();
    super::write_pptx::geometry(&mut x, k);
    x.0
}
/// `a:prstGeom` or `a:custGeom` of a `draw:enhanced-geometry`, and whether it is mirrored.
pub(crate) fn from_odf(g: &Node, (w, h): (f64, f64)) -> (String, (bool, bool)) {
    let attr = |k: &str| g.attr(k.rsplit(':').next().unwrap_or(k));
    let equations: HashMap<&str, &str> = g.all_items("equation").filter_map(|e| Some((e.attr("name")?, e.attr("formula")?))).take(2000).collect();
    let bbox = Rect { w: emu(w), h: emu(h), ..Default::default() };
    let kind = super::read_odp::outline(&attr, equations, &bbox, &mut |_| {});
    let on = |k: &str| g.attr(k) == Some("true");
    (dml(&kind), (on("mirror-horizontal"), on("mirror-vertical")))
}
const SHADES: [(&str, f32); 4] = [("lighten", 0.4), ("lightenLess", 0.2), ("darkenLess", -0.2), ("darken", -0.4)];
/// How much lighter or darker the `fill` of a path says it is.
pub(super) fn shade_of(fill: &str) -> f32 {
    SHADES.iter().find(|s| s.0 == fill).map_or(0., |s| s.1)
}
/// The attribute for a path with a fill of the shade `k`.
pub(super) fn fill_of(k: f32) -> String {
    SHADES.iter().find(|s| (s.1 - k).abs() < 0.05).map_or(String::new(), |s| format!(" fill=\"{}\"", s.0))
}
/// `a:custGeom` of a curve or of a line drawn by hand: `d` as in SVG.
pub(crate) fn from_path(d: &str, view: &str) -> Option<String> {
    let v: Vec<f64> = view.split_whitespace().filter_map(|x| x.parse().ok()).collect();
    let [x0, y0, w, h] = v[..] else { return None };
    let mut c = super::geometry::svg_path(d, w.max(1.), h.max(1.));
    // As in LibreOffice, only what is closed has an inside.
    c.fill = super::read_odp::closed(&c.cmds);
    super::read_odp::move_to(&mut c, -x0, -y0);
    (1..100_000).contains(&c.cmds.len()).then(|| dml(&Kind::Custom(vec![c])))
}
/// `a:custGeom` of the points of a polygon.
pub(crate) fn from_points(points: &str, view: &str, closed: bool) -> Option<String> {
    let v: Vec<f64> = view.split_whitespace().filter_map(|x| x.parse().ok()).collect();
    let [x0, y0, w, h] = v[..] else { return None };
    let mut cmds = vec![];
    for p in points.split_whitespace().take(20_000) {
        let (x, y) = p.split_once(',')?;
        let (x, y) = (x.parse::<f64>().ok()? - x0, y.parse::<f64>().ok()? - y0);
        cmds.push(if cmds.is_empty() { Cmd::M(x, y) } else { Cmd::L(x, y) });
    }
    if closed {
        cmds.push(Cmd::Z);
    }
    (cmds.len() > 1).then(|| dml(&Kind::Custom(vec![Path { w: w.max(1.), h: h.max(1.), cmds, fill: closed, line: true, shade: 0. }])))
}
