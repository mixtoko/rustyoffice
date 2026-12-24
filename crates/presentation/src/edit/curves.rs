//! Shapes as curves: reading their points, writing them back, new curves and the operations
//! that make one shape of several. Points are always those of the page, with the rotation and
//! the flips of the shape already in them.
use super::stroke::xf_of;
use super::*;
use crate::boolean::{self, BoolError, BoolOp};
use crate::curve::{Curve, Pt};
use render::geometry;

const K: f64 = EMU as f64;

fn turn(p: Pt, degrees: f32) -> Pt {
    if degrees == 0. {
        return p;
    }
    let (s, c) = (degrees as f64).to_radians().sin_cos();
    (p.0 * c - p.1 * s, p.0 * s + p.1 * c)
}

/// The curve of a shape, if it is one that has an outline.
pub(super) fn curve_of(s: &Elem) -> Option<Curve> {
    // A dimension line is not only its line: it would lose its length and what goes around it.
    if !matches!(s.local(), "sp" | "cxnSp") || s.is("cxnSp") && glue::attr(s, "measure").is_some() {
        return None;
    }
    let g = xf_of(s)?;
    let pr = s.child("spPr")?;
    let v = match (pr.child("custGeom"), pr.child("prstGeom")) {
        (Some(c), _) => geometry::custom_curves(&c.to_node(), g.w, g.h),
        (_, Some(p)) => {
            let n = p.to_node();
            let aj = |k: &str| n.child("avLst")?.all_items("gd").find(|d| d.attr("name") == Some(k))?.attr("fmla")?.strip_prefix("val ")?.trim().parse::<f32>().ok().filter(|x| x.is_finite());
            geometry::preset_curves(n.attr("prst").unwrap_or("rect"), &aj, g.w, g.h)?
        }
        _ => geometry::preset_curves("rect", &|_| None, g.w, g.h)?,
    };
    let mut c = Curve::from_paths(&v);
    let (w, h) = (g.w as f64, g.h as f64);
    let m = ((g.x + g.w / 2.) as f64, (g.y + g.h / 2.) as f64);
    c.transform(|p| {
        let q = turn((if g.fh { w - p.0 } else { p.0 } - w / 2., if g.fv { h - p.1 } else { p.1 } - h / 2.), g.rot);
        (q.0 + m.0, q.1 + m.1)
    });
    c.is_valid().then_some(c)
}
/// Gives a shape the outline of a curve, keeping its rotation, look and text.
pub(super) fn put_curve(a: &mut Tree, s: &mut Elem, c: &Curve, pa: &str) -> R<()> {
    if !c.is_valid() {
        return Err("esa curva no vale".into());
    }
    let rot = xf_of(s).map_or(0., |g| g.rot);
    let mut c = c.clone();
    c.transform(|p| turn(p, -rot));
    let [x0, y0, x1, y1] = c.bounds();
    let (w, h) = (x1 - x0, y1 - y0);
    // The middle stays where it was drawn.
    let m = turn(((x0 + x1) / 2., (y0 + y1) / 2.), rot);
    let geo = geometry_text(&c, pa, [x0, y0, w, h]);
    let e = a.from_text(&geo);
    stroke::set_xf(a, s, stroke::Xf { x: (m.0 - w / 2.) as f32, y: (m.1 - h / 2.) as f32, w: w as f32, h: h as f32, rot, fh: false, fv: false }, pa);
    let pr = s.child_mut("spPr").ok_or("la forma no tiene contorno")?;
    pr.remove("prstGeom");
    pr.remove("custGeom");
    insert(pr, e, SPPR_ORDER);
    if s.is("cxnSp") {
        // A connector with its own points is a shape like any other.
        label::to_shape(s);
    }
    Ok(())
}
fn geometry_text(c: &Curve, a: &str, [x0, y0, w, h]: [f64; 4]) -> String {
    format!("<{a}:custGeom><{a}:avLst/><{a}:gdLst/><{a}:ahLst/><{a}:cxnLst/><{a}:rect l=\"l\" t=\"t\" r=\"r\" b=\"b\"/><{a}:pathLst>{}</{a}:pathLst></{a}:custGeom>", c.path_list(a, x0, y0, w, h, K))
}

impl Editor {
    /// The points of a shape on the page. `None` if it has none that can be edited (images,
    /// tables, groups).
    pub fn curve(&mut self, i: usize, id: u32) -> Option<Curve> {
        let t = scoped(&self.xml(i).ok()?.0)?;
        curve_of(t.elems().find(|e| e.id == id)?)
    }
    /// Changes the points of a shape, which becomes a curve if it was not.
    pub fn set_curve(&mut self, i: usize, id: u32, c: &Curve) -> R<()> {
        self.free(i, &[id])?;
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let mut f = Self::shape_mut(&mut x.0, id)?.clone();
            put_curve(&mut x.0, &mut f, c, &pa)?;
            *Self::shape_mut(&mut x.0, id)? = f;
            stroke::reconnect(&mut x.0);
            Ok(())
        })
    }
    /// Turns shapes into curves that look the same. Returns how many could be.
    pub fn to_curves(&mut self, i: usize, ids: &[u32]) -> R<usize> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let mut n = 0;
            for id in ids {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                let Some(c) = curve_of(&f) else { continue };
                put_curve(&mut x.0, &mut f, &c, &pa)?;
                *Self::shape_mut(&mut x.0, *id)? = f;
                n += 1;
            }
            if n == 0 {
                return Err("esa forma no se puede convertir en curva".into());
            }
            stroke::reconnect(&mut x.0);
            Ok(n)
        })
    }
    /// A new curve with the theme's look. Without fill if it is open.
    pub fn insert_curve(&mut self, i: usize, c: &Curve) -> R<u32> {
        if !c.is_valid() {
            return Err("hacen falta al menos dos puntos".into());
        }
        let closed = c.contours.iter().any(|c| c.closed);
        let [x0, y0, x1, y1] = c.bounds();
        let g = stroke::Xf { x: x0 as f32, y: y0 as f32, w: (x1 - x0) as f32, h: (y1 - y0) as f32, ..Default::default() };
        self.insert_with(
            i,
            |p, a, n| {
                let geo = geometry_text(c, a, [x0, y0, x1 - x0, y1 - y0]);
                let (name, style, ln) = if closed { (ooxml::word("Polígono"), stroke::style(p, a, 2, 1, "lt1"), String::new()) } else { (ooxml::word("Curva"), stroke::style(p, a, 1, 0, "tx1"), format!("<{a}:noFill/><{a}:ln w=\"19050\"/>")) };
                Ok(format!("<{p}:sp><{p}:nvSpPr><{p}:cNvPr id=\"{n}\" name=\"{name} {n}\"/><{p}:cNvSpPr/><{p}:nvPr/></{p}:nvSpPr><{p}:spPr>{}{geo}{ln}</{p}:spPr>{style}</{p}:sp>", stroke::xfrm_txt(a, g)))
            },
            |_| {},
        )
    }
    /// Makes one shape of several: the one at the back keeps its look and its text and gets the
    /// new outline, at the place of the one at the front.
    pub fn combine_shapes(&mut self, i: usize, ids: &[u32], op: BoolOp) -> R<u32> {
        self.free(i, ids)?;
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
            let chosen: Vec<&Elem> = t.elems().filter(|f| ids.contains(&f.id)).collect();
            if chosen.len() < 2 {
                return Err("hacen falta dos formas o más".into());
            }
            let curves = chosen.iter().map(|f| curve_of(f)).collect::<Option<Vec<_>>>().ok_or("solo se pueden combinar formas, no imágenes, tablas ni grupos")?;
            let c = boolean::combine(&curves, op).map_err(|e| match e {
                BoolError::Empty => "no queda nada: las formas tienen que ser cerradas y tocarse",
                BoolError::TooComplex => "esas formas tienen demasiados puntos",
            })?;
            let mut first = chosen[0].clone();
            let id = first.id;
            let others: Vec<u32> = chosen[1..].iter().map(|f| f.id).collect();
            let last = others[others.len() - 1];
            let removed = crate::animation::ids_of(t, &others);
            put_curve(&mut x.0, &mut first, &c, &pa)?;
            let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
            let place = t.children.iter().position(|h| matches!(h, Child::E(f) if f.id == last)).unwrap_or(0);
            t.children[place] = Child::E(first);
            let mut k = 0;
            t.children.retain(|h| {
                k += 1;
                k - 1 == place || !matches!(h, Child::E(f) if f.id == id || others.contains(&f.id))
            });
            crate::animation::prune(&mut x.0.root, &removed);
            stroke::reconnect(&mut x.0);
            Ok(id)
        })
    }
    /// Gives shapes the width, the height or both of the first one, around their middles.
    pub fn same_size(&mut self, i: usize, ids: &[u32], width: bool, height: bool) -> R<()> {
        // The first one gives its size and stays as it is.
        self.free(i, ids.get(1..).unwrap_or_default())?;
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let model = ids.first().and_then(|id| Self::shape_mut(&mut x.0, *id).ok().and_then(|f| sites_mut(f).into_iter().find_map(|s| xf_of(s)))).ok_or("la forma ya no está")?;
            for id in ids.iter().skip(1) {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                for s in sites_mut(&mut f) {
                    let Some(g) = xf_of(s) else { continue };
                    let (w, h) = (if width { model.w } else { g.w }, if height { model.h } else { g.h });
                    let c = [g.x + (g.w - w) / 2., g.y + (g.h - h) / 2., w, h];
                    set_xfrm(&mut x.0, s, c, &pa);
                    frame::scale_table(s, c, &[]);
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            stroke::reconnect(&mut x.0);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::{Contour, Node, NodeKind};

    fn xml(e: &mut Editor) -> String {
        String::from_utf8(e.xml(0).unwrap().0.write()).unwrap()
    }
    fn near(a: &Curve, b: &Curve) -> bool {
        a.len() == b.len() && a.contours.iter().flat_map(|c| &c.nodes).zip(b.contours.iter().flat_map(|c| &c.nodes)).all(|(a, b)| [(a.p, b.p), (a.before, b.before), (a.after, b.after)].iter().all(|(p, q)| (p.0 - q.0).abs() < 0.02 && (p.1 - q.1).abs() < 0.02))
    }

    /// It would be seen with its length, and saved without it.
    #[test]
    fn a_dimension_line_is_not_a_curve() {
        let mut e = Editor::blank_drawing();
        let id = e.insertar_cota(0, (50., 50.), (250., 50.)).unwrap();
        let was = xml(&mut e);
        assert!(e.curve(0, id).is_none() && e.to_curves(0, &[id]).is_err());
        assert_eq!(xml(&mut e), was);
        // With others, it stays as it is.
        let r = e.insert_geometry(0, "x", "rect", [100., 80., 200., 90.]).unwrap();
        assert_eq!(e.to_curves(0, &[id, r]).unwrap(), 1);
        let v = e.draw(0, &mut render::Fonts::default()).unwrap().1;
        assert!(v.iter().any(|f| f.id == id && f.measure.is_some()));
    }

    #[test]
    fn a_shape_becomes_a_curve_and_looks_the_same() {
        let mut e = Editor::blank_drawing();
        for prst in ["ellipse", "roundRect", "can", "heart", "rightArrow"] {
            let id = e.insert_geometry(0, "x", prst, [100., 80., 200., 90.]).unwrap();
            e.rotate_shapes(0, &[(id, [100., 80., 200., 90.], 30.)]).unwrap();
            e.flip_shapes(0, &[id], true).unwrap();
            let a = e.curve(0, id).unwrap();
            assert_eq!(e.to_curves(0, &[id]).unwrap(), 1);
            let b = e.curve(0, id).unwrap();
            assert!(near(&a, &b), "{prst}\n{a:?}\n{b:?}");
            assert!(e.undo(false));
            assert!(xml(&mut e).contains(&format!("prst=\"{prst}\"")));
            e.undo(true);
        }
        assert!(xml(&mut e).contains("cubicBezTo") && !xml(&mut e).contains("prstGeom"));
        // It is saved and read again.
        let mut o = Editor::new(e.bytes().unwrap()).unwrap();
        let ids: Vec<u32> = o.draw(0, &mut render::Fonts::default()).unwrap().1.iter().map(|f| f.id).collect();
        assert!(ids.len() == 5 && ids.iter().all(|id| o.curve(0, *id).is_some()));
    }
    #[test]
    fn points_move_and_a_connector_can_be_one() {
        let mut e = Editor::blank_drawing();
        let id = e.insert_geometry(0, "x", "rect", [100., 100., 100., 50.]).unwrap();
        e.rotate_shapes(0, &[(id, [100., 100., 100., 50.], 90.)]).unwrap();
        let mut c = e.curve(0, id).unwrap();
        c.move_nodes(&[(0, 0)], (37., -20.));
        c.set_kind(&[(0, 2)], NodeKind::Smooth);
        e.set_curve(0, id, &c).unwrap();
        assert!(near(&c, &e.curve(0, id).unwrap()), "the rest of the points do not move although the box does");
        let k = e.insert_line(0, (0., 0.), (50., 60.), ["none", "none"], [None, None]).unwrap();
        e.to_curves(0, &[k]).unwrap();
        assert!(!xml(&mut e).contains("cxnSp"));
        assert_eq!(e.curve(0, k).unwrap().len(), 2);
        let bad = Curve { contours: vec![Contour { nodes: vec![Node::corner((f64::INFINITY, 0.)); 3], closed: true, part: 0 }], parts: vec![(true, true)] };
        assert!(e.set_curve(0, k, &bad).is_err() && e.insert_curve(0, &bad).is_err());
        assert!(e.curve(0, 9999).is_none());
    }
    #[test]
    fn combining_keeps_the_back_one() {
        let mut e = Editor::blank_drawing();
        let a = e.insert_geometry(0, "a", "rect", [100., 100., 100., 100.]).unwrap();
        let m = e.insert_geometry(0, "m", "rect", [0., 0., 10., 10.]).unwrap();
        let b = e.insert_geometry(0, "b", "ellipse", [150., 150., 100., 100.]).unwrap();
        for (op, n) in [(BoolOp::Merge, 1), (BoolOp::Subtract, 1), (BoolOp::Intersect, 1), (BoolOp::Combine, 2)] {
            let r = e.combine_shapes(0, &[b, a], op).unwrap();
            assert_eq!(r, a);
            let v = e.draw(0, &mut render::Fonts::default()).unwrap().1;
            assert_eq!(v.iter().map(|f| f.id).collect::<Vec<_>>(), [m, a], "at the front, where the last one was");
            assert_eq!(e.curve(0, a).unwrap().contours.len(), n);
            assert!(e.undo(false), "one step");
            assert_eq!(e.draw(0, &mut render::Fonts::default()).unwrap().1.len(), 3);
        }
        assert!(e.combine_shapes(0, &[a, m], BoolOp::Intersect).is_err());
        assert!(e.combine_shapes(0, &[a], BoolOp::Merge).is_err());
        let n = e.done.len();
        assert!(e.combine_shapes(0, &[a, m], BoolOp::Intersect).is_err() && e.done.len() == n);
        e.same_size(0, &[a, m, b], true, false).unwrap();
        assert_eq!(e.site_of(0, m).unwrap().0, [-45., 0., 100., 10.]);
    }
}
