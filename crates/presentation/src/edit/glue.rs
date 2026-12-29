//! Own glue points of a shape, besides the middle of its four sides, and the fixed guides of
//! the pages. A point travels in our extension of the shape as fractions of its box (without
//! its flips); a connector says there which one each end uses, and `idx` keeps the nearest
//! side for the programs that do not know about it.
use super::stroke::xf_of;
#[cfg(test)]
use super::stroke::Xf;
use super::*;

pub use ooxml::connector::{glue_site, FIXED, MAX_GLUE};
use ooxml::connector::flipped;

/// Most guides of a document.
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
/// The guides in `presentation.xml`.
fn guides_in(pres: &Elem) -> Vec<Guide> {
    let Some(l) = pres.child("extLst").and_then(|l| l.elems().find(|e| e.is("ext") && e.attr("uri").as_deref() == Some(GUIDES_URI))).and_then(|e| e.child("sldGuideLst")) else { return vec![] };
    l.elems().filter(|g| g.is("guide")).take(MAX_GUIDES).filter_map(guide_of).collect()
}
fn guide_of(g: &Elem) -> Option<Guide> {
    Some(Guide { vertical: g.attr("orient").as_deref() != Some("horz"), at: g.attr("pos")?.parse::<f32>().ok().filter(|v| v.is_finite())? / GUIDE })
}
/// Writes the guides in a copy of `presentation.xml`; those that were there keep their colour and
/// their name, also when they are moved.
pub(super) fn write_guides(pres: &mut Tree, v: &[Guide]) {
    let v = &v[..v.len().min(MAX_GUIDES)];
    let there = guides_in(&pres.root);
    if there == v {
        return;
    }
    let pp = pres.root.prefix().to_string();
    let n = |l: &str| if pp.is_empty() { l.to_string() } else { format!("{pp}:{l}") };
    if pres.root.child("extLst").is_none() {
        let e = pres.new(&n("extLst"));
        pres.root.children.push(Child::E(e));
    }
    let is_guides = |h: &Child| matches!(h, Child::E(e) if e.is("ext") && e.attr("uri").as_deref() == Some(GUIDES_URI));
    let old = pres.root.child("extLst").and_then(|l| l.children.iter().find(|h| is_guides(h))).and_then(|h| match h { Child::E(e) => Some(e.clone()), _ => None });
    let mut elems: Vec<Option<Elem>> = old.iter().filter_map(|e| e.child("sldGuideLst")).flat_map(|l| l.elems()).filter(|g| g.is("guide")).take(MAX_GUIDES).filter(|g| guide_of(g).is_some()).map(|g| Some(g.clone())).collect();
    // First those that have not moved; when none came or went, the others by their place in the list.
    let mut kept: Vec<Option<Elem>> = v.iter().map(|g| there.iter().zip(&mut elems).find(|(t, e)| e.is_some() && *t == g).and_then(|(_, e)| e.take())).collect();
    if there.len() == v.len() {
        for ((k, e), (g, t)) in kept.iter_mut().zip(&mut elems).zip(v.iter().zip(&there)) {
            if k.is_none() && g.vertical == t.vertical {
                *k = e.take();
            }
        }
    }
    let mut used: std::collections::HashSet<u32> = kept.iter().flatten().filter_map(|e| e.attr("id")?.parse().ok()).collect();
    let list: Vec<Child> = v.iter().zip(kept).map(|(g, e)| {
        let pos = ((g.at * GUIDE).round() as i64).to_string();
        Child::E(match e {
            Some(mut e) => {
                e.set_attr("pos", &pos);
                e
            }
            None => {
                let id = (1..).find(|k| !used.contains(k)).unwrap_or(1);
                used.insert(id);
                pres.from_text(&format!("<p15:guide xmlns:p15=\"{P15}\" id=\"{id}\"{} pos=\"{pos}\" userDrawn=\"1\"/>", if g.vertical { "" } else { " orient=\"horz\"" }))
            }
        })
    }).collect();
    let mut ext = old.filter(|e| e.child("sldGuideLst").is_some()).unwrap_or_else(|| pres.from_text(&format!("<{}><p15:sldGuideLst xmlns:p15=\"{P15}\"/></{}>", n(&format!("ext uri=\"{GUIDES_URI}\"")), n("ext"))));
    if let Some(l) = ext.child_mut("sldGuideLst") {
        l.children = list;
    }
    let Some(l) = pres.root.child_mut("extLst") else { return };
    l.children.retain(|h| !is_guides(h));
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
                    let of = page::odf_ext_mut(&mut x.0, &mut f, &pp).ok_or("la forma está dañada")?;
                    of.remove_attr("glue");
                    of.remove_attr("ways");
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
    fn guides_keep_their_colour() {
        let mut e = Editor::blank();
        e.set_guides([100., 200., 300.].map(|at| Guide { vertical: true, at }).to_vec()).unwrap();
        let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
        let p = e.pres_part.clone();
        let mut x = String::from_utf8(q.part(&p).unwrap()).unwrap();
        for (at, c) in [(800, "AA0000"), (1600, "00AA00"), (2400, "0000AA")] {
            let a = format!("pos=\"{at}\" userDrawn=\"1\"");
            assert!(x.contains(&a), "{x}");
            x = x.replace(&format!("{a}/>"), &format!("{a}><p15:clr><a:srgbClr val=\"{c}\"/></p15:clr></p15:guide>"));
        }
        q.set(&p, x.into_bytes());
        let b = q.write_linked().unwrap();
        // One goes, one comes, one moves, and all of them with the size of the page.
        type Change = fn(&mut Editor, Vec<Guide>);
        let all: [(Change, &str); 4] = [
            (|e, mut v| { v.remove(0); e.set_guides(v).unwrap() }, "1600 00AA00, 2400 0000AA"),
            (|e, mut v| { v.insert(0, Guide { vertical: false, at: 50. }); e.set_guides(v).unwrap() }, "400 -, 800 AA0000, 1600 00AA00, 2400 0000AA"),
            (|e, mut v| { v[1].at = 210.; e.set_guides(v).unwrap() }, "800 AA0000, 1680 00AA00, 2400 0000AA"),
            (|e, _| e.set_slide_size(480., 540., false).unwrap(), "- AA0000, - 00AA00, - 0000AA"),
        ];
        for (k, (change, want)) in all.iter().enumerate() {
            let mut e = Editor::new(b.clone()).unwrap();
            let v = e.guides();
            change(&mut e, v);
            let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
            let x = String::from_utf8(q.part(&p).unwrap()).unwrap();
            let l = &x[x.find("<p15:sldGuideLst").unwrap()..x.find("</p15:sldGuideLst>").unwrap()];
            let value = |t: &str, a: &str| t.split_once(a).and_then(|(_, t)| t.split('"').next()).unwrap_or("-").to_string();
            let guides: Vec<&str> = l.split("<p15:guide ").skip(1).collect();
            let got = guides.iter().map(|g| format!("{} {}", if k == 3 { "-".into() } else { value(g, "pos=\"") }, value(g, "srgbClr val=\""))).collect::<Vec<_>>().join(", ");
            assert_eq!(got, *want, "{k}");
            let ids: std::collections::HashSet<String> = guides.iter().map(|g| value(g, "id=\"")).collect();
            assert_eq!(ids.len(), guides.len(), "{l}");
        }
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
