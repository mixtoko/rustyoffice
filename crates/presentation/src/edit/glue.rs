//! Own glue points of a shape, besides the middle of its four sides, and the fixed guides of
//! the pages. A point travels in our extension of the shape as fractions of its box (without
//! its flips); a connector says there which one each end uses, and `idx` keeps the nearest
//! side for the programs that do not know about it.
use super::stroke::{xf_of, Xf};
use super::*;

/// Most own points of a shape, and most guides.
pub const MAX_GLUE: usize = 32;
pub const MAX_GUIDES: usize = 100;
const GUIDES_URI: &str = "{EFAFB233-063F-42B5-8137-9DF3F51BA10A}";
const P15: &str = "http://schemas.microsoft.com/office/powerpoint/2012/main";
/// Units of a guide in a point.
const GUIDE: f32 = 8.;

/// A fixed guide: vertical or not, and where it is in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    pub vertical: bool,
    pub at: f32,
}

/// `x,y;x,y…`, each from 0 to 1.
pub(crate) fn points(s: &str) -> Vec<(f32, f32)> {
    s.split(';').take(MAX_GLUE).filter_map(|p| p.split_once(',')).filter_map(|(x, y)| Some((x.parse::<f32>().ok()?, y.parse::<f32>().ok()?))).filter(|p| (0. ..=1.).contains(&p.0) && (0. ..=1.).contains(&p.1)).collect()
}
/// An attribute of our extension of a shape.
pub(super) fn attr(s: &Elem, k: &str) -> Option<String> {
    let nv = s.elems().find(|e| e.local().starts_with("nv"))?;
    nv.child("nvPr")?.child("extLst")?.elems().find(|e| e.is("ext") && e.attr("uri").as_deref() == Some(page::ODF_URI))?.child("odf")?.attr(k)
}
pub(super) fn glue_of(s: &Elem) -> Vec<(f32, f32)> {
    attr(s, "glue").map_or(vec![], |g| points(&g))
}
/// Added to the side of a connection that is kept when the shapes move, instead of taking the
/// side that faces the other end: chosen by hand, or of another program, which always says the
/// side. Past every `glue_site`.
pub const FIXED: u8 = 160;

/// Which own point (from 1) each end of a connector uses; `FIXED / 4` for a side that is kept and
/// 0 for one that is chosen again (`sides`, with a 1 for each end that is kept: both, without it).
pub(super) fn joins_attr(s: &Elem) -> [u8; 2] {
    let two = |k: &str, f: &dyn Fn(&str) -> u8| attr(s, k).map_or([0; 2], |v| {
        let mut k = v.split(',').map(f);
        [k.next().unwrap_or(0), k.next().unwrap_or(0)]
    });
    let own = two("joins", &|n| n.parse::<u8>().ok().filter(|n| *n as usize <= MAX_GLUE).unwrap_or(0));
    let sides = match attr(s, "sides") {
        Some(_) => two("sides", &|n| if n == "1" { FIXED / 4 } else { 0 }),
        None => [FIXED / 4; 2],
    };
    [0, 1].map(|k| if own[k] == 0 { sides[k] } else { own[k] })
}
/// Writes the own points used in a connector, or takes the note away.
pub(super) fn set_joins(a: &mut Tree, s: &mut Elem, own: [u8; 2], pp: &str) {
    if own == joins_attr(s) {
        return;
    }
    let Some(e) = page::odf_ext_mut(a, s, pp) else { return };
    for (k, v) in joins_values(own) {
        match v {
            Some(v) => e.set_attr(k, &v),
            None => e.remove_attr(k),
        }
    }
}
fn joins_values(own: [u8; 2]) -> [(&'static str, Option<String>); 2] {
    let text = |v: [String; 2]| Some(v.join(",")).filter(|s| s != ",");
    let one = |k: u8, fixed: bool| if k == 0 || (k == FIXED / 4) != fixed { String::new() } else if fixed { "1".into() } else { k.to_string() };
    let sides = own.contains(&0).then(|| own.map(|k| one(k, true)).join(","));
    [("joins", text(own.map(|k| one(k, false)))), ("sides", sides)]
}
/// The same as attributes of a new connector.
pub(super) fn joins_text(own: [u8; 2]) -> String {
    joins_values(own).into_iter().filter_map(|(k, v)| Some(format!(" {k}=\"{}\"", v?))).collect()
}
/// The side a point is nearest to: 0 top, 1 left, 2 bottom, 3 right.
fn side(p: (f32, f32)) -> u8 {
    let d = [p.1, p.0, 1. - p.1, 1. - p.0];
    (0..4u8).min_by(|a, b| d[*a as usize].total_cmp(&d[*b as usize])).unwrap_or(0)
}
/// Connection number of an own point (`k` from 0) at `p`: `4 * (k + 1)` plus its side, so that
/// the remainder of 4 is always a side.
pub fn glue_site(k: usize, p: (f32, f32), flip: (bool, bool)) -> u8 {
    (k.min(MAX_GLUE - 1) as u8 + 1) * 4 + side(flipped(p, flip))
}
fn flipped(p: (f32, f32), (h, v): (bool, bool)) -> (f32, f32) {
    (if h { 1. - p.0 } else { p.0 }, if v { 1. - p.1 } else { p.1 })
}
impl Xf {
    /// Any connection of a shape with these own points: where it is, and its number.
    pub(super) fn site(&self, k: u8, glue: &[(f32, f32)]) -> Option<((f32, f32), u8)> {
        let own = (k / 4) as usize;
        let p = glue.get(own.checked_sub(1)?)?;
        let q = flipped(*p, (self.fh, self.fv));
        Some((self.rotated((self.x + q.0 * self.w, self.y + q.1 * self.h)), glue_site(own - 1, *p, (self.fh, self.fv))))
    }
}

/// The guides in `presentation.xml`.
fn guides_in(pres: &Elem) -> Vec<Guide> {
    let Some(l) = pres.child("extLst").and_then(|l| l.elems().find(|e| e.is("ext") && e.attr("uri").as_deref() == Some(GUIDES_URI))).and_then(|e| e.child("sldGuideLst")) else { return vec![] };
    l.elems().filter(|g| g.is("guide")).take(MAX_GUIDES).filter_map(|g| Some(Guide { vertical: g.attr("orient").as_deref() != Some("horz"), at: g.attr("pos")?.parse::<f32>().ok().filter(|v| v.is_finite())? / GUIDE })).collect()
}
/// Writes the guides in a copy of `presentation.xml`; those that were there keep their colour.
pub(super) fn write_guides(pres: &mut Tree, v: &[Guide]) {
    let pp = pres.root.prefix().to_string();
    let n = |l: &str| if pp.is_empty() { l.to_string() } else { format!("{pp}:{l}") };
    if pres.root.child("extLst").is_none() {
        let e = pres.new(&n("extLst"));
        pres.root.children.push(Child::E(e));
    }
    let l: String = v.iter().take(MAX_GUIDES).enumerate().map(|(k, g)| format!("<p15:guide id=\"{}\"{} pos=\"{}\" userDrawn=\"1\"/>", k + 1, if g.vertical { "" } else { " orient=\"horz\"" }, (g.at * GUIDE).round() as i64)).collect();
    let ext = pres.from_text(&format!("<{}><p15:sldGuideLst xmlns:p15=\"{P15}\">{l}</p15:sldGuideLst></{}>", n(&format!("ext uri=\"{GUIDES_URI}\"")), n("ext")));
    let Some(l) = pres.root.child_mut("extLst") else { return };
    l.children.retain(|h| !matches!(h, Child::E(e) if e.is("ext") && e.attr("uri").as_deref() == Some(GUIDES_URI)));
    if !v.is_empty() {
        l.children.push(Child::E(ext));
    }
    if l.children.is_empty() {
        pres.root.remove("extLst");
    }
}

impl Editor {
    /// The fixed guides of the document.
    pub fn guides(&self) -> Vec<Guide> {
        match self.state.doc.as_ref().and_then(|d| d.guides.clone()) {
            Some(v) => v,
            None => guides_in(&self.pres.root),
        }
    }
    pub fn set_guides(&mut self, v: Vec<Guide>) -> R<()> {
        if v.len() > MAX_GUIDES || !v.iter().all(|g| g.at.is_finite() && g.at.abs() < 1e5) {
            return Err("no caben más guías".into());
        }
        // The pages do not look different: nothing is drawn again.
        self.make(None, |e| {
            let mut d = e.state.doc.as_deref().cloned().unwrap_or_default();
            d.guides = Some(v);
            e.state.doc = Some(Arc::new(d));
            Ok(())
        })
    }
    /// Adds a glue point to a shape, at a place of the page.
    pub fn add_glue_point(&mut self, i: usize, id: u32, at: (f32, f32)) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pp = x.0.root.prefix().to_string();
            let mut f = Self::shape_mut(&mut x.0, id)?.clone();
            let g = xf_of(&f).filter(|_| matches!(f.local(), "sp" | "pic")).ok_or("esa forma no puede tener puntos de adhesión")?;
            let mut v = glue_of(&f);
            if v.len() >= MAX_GLUE {
                return Err("esa forma ya tiene demasiados puntos de adhesión".into());
            }
            let p = stroke::rotate_point(at, (g.x + g.w / 2., g.y + g.h / 2.), -g.rot);
            let q = (((p.0 - g.x) / g.w.max(1e-3)).clamp(0., 1.), ((p.1 - g.y) / g.h.max(1e-3)).clamp(0., 1.));
            v.push(flipped(q, (g.fh, g.fv)));
            let text = v.iter().map(|p| format!("{:.4},{:.4}", p.0, p.1)).collect::<Vec<_>>().join(";");
            page::odf_ext_mut(&mut x.0, &mut f, &pp).ok_or("la forma está dañada")?.set_attr("glue", &text);
            *Self::shape_mut(&mut x.0, id)? = f;
            Ok(())
        })
    }
    /// Takes the own glue points of some shapes away; what was joined there goes to a side.
    pub fn clear_glue_points(&mut self, i: usize, ids: &[u32]) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pp = x.0.root.prefix().to_string();
            for id in ids {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                if attr(&f, "glue").is_some() {
                    page::odf_ext_mut(&mut x.0, &mut f, &pp).ok_or("la forma está dañada")?.remove_attr("glue");
                    *Self::shape_mut(&mut x.0, *id)? = f;
                }
            }
            stroke::reconnect(&mut x.0);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 0.05 && (a.1 - b.1).abs() < 0.05
    }
    #[test]
    fn a_connector_stays_on_its_own_point() {
        let mut e = Editor::blank_drawing();
        let a = e.insert_geometry(0, "a", "rect", [100., 100., 100., 100.]).unwrap();
        let b = e.insert_geometry(0, "b", "rect", [400., 100., 100., 100.]).unwrap();
        e.add_glue_point(0, a, (120., 170.)).unwrap();
        let v = e.draw(0, &mut render::Fonts::default()).unwrap().1;
        let g = v.iter().find(|f| f.id == a).unwrap().glue.clone();
        assert_eq!(g, [(0.2, 0.7)]);
        let k = glue_site(0, g[0], (false, false));
        assert_eq!((k / 4, k % 4), (1, 1));
        let c = e.insertar_conector(0, (120., 170.), (400., 150.), ["none", "none"], [Some(Union { shape: a, position: k }), Some(Union { shape: b, position: 1 })], ConnectorKind::Straight).unwrap();
        let ends = |e: &mut Editor| {
            let (c, rot, fh, fv) = e.site_of(0, c).unwrap();
            Xf { x: c[0], y: c[1], w: c[2], h: c[3], rot, fh, fv }.ends()
        };
        assert!(near(ends(&mut e)[0], (120., 170.)), "{:?}", ends(&mut e));
        // It follows the shape, stretched, turned and flipped.
        e.set_boxes(0, &[(a, [0., 0., 200., 200.])]).unwrap();
        assert!(near(ends(&mut e)[0], (40., 140.)));
        e.flip_shapes(0, &[a], true).unwrap();
        assert!(near(ends(&mut e)[0], (160., 140.)));
        assert_eq!(e.joins(0, c)[0], Some(Union { shape: a, position: 4 + 3 }), "now on the right");
        // It is saved.
        let mut o = Editor::new(e.bytes().unwrap()).unwrap();
        let ids: Vec<u32> = o.draw(0, &mut render::Fonts::default()).unwrap().1.iter().map(|f| f.id).collect();
        assert_eq!(o.joins(0, ids[2])[0].map(|u| u.position), Some(7));
        // Without the point, the connector goes to a side.
        e.clear_glue_points(0, &[a]).unwrap();
        assert_eq!(e.joins(0, c)[0], Some(Union { shape: a, position: 3 }));
        assert!(!String::from_utf8(e.xml(0).unwrap().0.write()).unwrap().contains("joins="));
        assert!(e.add_glue_point(0, c, (0., 0.)).is_err());
    }
    #[test]
    fn guides_are_saved_and_undone() {
        let mut e = Editor::blank_drawing();
        assert!(e.guides().is_empty());
        let show = e.version(0);
        let v = vec![Guide { vertical: true, at: 100. }, Guide { vertical: false, at: 250.5 }];
        e.set_guides(v.clone()).unwrap();
        assert_eq!((e.guides(), e.version(0)), (v.clone(), show));
        let b = e.bytes().unwrap();
        let mut o = Editor::new(b).unwrap();
        assert_eq!(o.guides(), v);
        o.set_guides(vec![]).unwrap();
        assert!(Editor::new(o.bytes().unwrap()).unwrap().guides().is_empty());
        assert!(e.undo(false) && e.guides().is_empty());
        assert!(e.set_guides(vec![Guide { vertical: true, at: f32::NAN }]).is_err());
        assert!(points("0.5,0.5;2,1;x;0,1").len() == 2);
    }
}
