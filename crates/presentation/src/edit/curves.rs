//! Shapes as curves: reading their points, writing them back, new curves and the operations
//! that make one shape of several. Points are always those of the page, with the rotation and
//! the flips of the shape already in them.
use ooxml::theme::next::Kind;
use super::stroke::xf_of;
use super::*;
use super::paint::LineChange;
use crate::blend::{self, BlendError};
use crate::look::{FillLook, LineLook};
use crate::boolean::{self, BoolError, BoolOp};
use crate::curve::{Curve, Pt};
use ooxml::light_sort::LightSort as _;
use render::geometry;

const K: f64 = EMU as f64;

/// How one of the two shapes that others go between is seen.
#[derive(Clone, Copy, Debug, Default)]
pub struct StepLook {
    pub fill: FillLook,
    /// Of the fill, from 0 to 1.
    pub transparency: f32,
    pub line: Option<LineLook>,
}
/// The shapes between two others.
#[derive(Clone, Copy, Debug, Default)]
pub struct Steps {
    pub steps: usize,
    /// For the colours and the line to go from one to another too: how each one is.
    pub looks: Option<[StepLook; 2]>,
    /// All of them, the two there were too, in a group.
    pub grouped: bool,
}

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

/// Whether what is behind a shape is hidden by its fill, its own or that of its style.
fn has_fill(s: &Elem) -> bool {
    let own = s.child("spPr").and_then(|p| p.elems().find(|e| e.local().ends_with("Fill")));
    match own {
        Some(f) => !f.is("noFill"),
        None => s.child("style").and_then(|s| s.child("fillRef")).is_some_and(|f| f.attr("idx").is_some_and(|i| i != "0" && i != "1000")),
    }
}
/// A copy of a shape becomes one of its own, without the text and the place in the layout.
pub(super) fn another(s: &mut Elem, next: &mut u32) {
    s.remove("txBody");
    s.walk_mut(&mut |e| {
        if e.is("cNvPr") {
            e.set_attr("id", &next.to_string());
            *next += 1;
        } else if e.is("nvPr") {
            e.remove("ph");
        }
    });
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
        self.put_usual(i, if closed { Kind::Shape } else { Kind::Line }, |e| e.insert_with(
            i,
            |p, a, n| {
                let geo = geometry_text(c, a, [x0, y0, x1 - x0, y1 - y0]);
                let (name, style, ln) = if closed { (ooxml::word("Polígono"), stroke::style(p, a, 2, 1, "lt1"), String::new()) } else { (ooxml::word("Curva"), stroke::style(p, a, 1, 0, "tx1"), format!("<{a}:noFill/><{a}:ln w=\"19050\"/>")) };
                Ok(format!("<{p}:sp><{p}:nvSpPr><{p}:cNvPr id=\"{n}\" name=\"{name} {n}\"/><{p}:cNvSpPr/><{p}:nvPr/></{p}:nvSpPr><{p}:spPr>{}{geo}{ln}</{p}:spPr>{style}</{p}:sp>", stroke::xfrm_txt(a, g)))
            },
            |_| {},
        ))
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
    /// Cuts shapes where they overlap. Each piece looks as what was seen there, at its place in the
    /// stack; the largest one of a shape goes on being it, with its text. Returns the pieces.
    pub fn fragment_shapes(&mut self, i: usize, ids: &[u32]) -> R<Vec<u32>> {
        self.free(i, ids)?;
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let mut next = next_cnv(&x.0.root);
            let t = scoped(&x.0).ok_or("diapositiva sin formas")?;
            let chosen: Vec<Elem> = t.elems().filter(|f| ids.contains(&f.id)).cloned().collect();
            let curves = chosen.iter().map(curve_of).collect::<Option<Vec<_>>>().ok_or("solo se pueden combinar formas, no imágenes, tablas ni grupos")?;
            let mut pieces = boolean::fragment(&curves).map_err(|e| match e {
                BoolError::Empty => "no hay nada que fragmentar: las formas tienen que ser cerradas",
                BoolError::TooComplex => "esas formas tienen demasiados puntos",
            })?;
            let n = chosen.len();
            if pieces.len() == n && pieces.iter().all(|p| (0..n).filter(|k| p.is_of(*k)).count() == 1) {
                return Err("no hay nada que fragmentar: las formas no se tocan".into());
            }
            pieces.light_sort_by(|a, b| b.area.total_cmp(&a.area));
            // The front one with a fill is what is seen; without any, the front one.
            let filled: Vec<bool> = chosen.iter().map(has_fill).collect();
            let of: Vec<usize> = pieces.iter().map(|p| (0..n).rev().find(|k| p.is_of(*k) && filled[*k]).or_else(|| (0..n).rev().find(|k| p.is_of(*k))).unwrap_or(0)).collect();
            let mut out = vec![];
            for (k, f) in chosen.iter().enumerate() {
                let mut own = vec![];
                for (p, _) in pieces.iter().zip(&of).filter(|(_, o)| **o == k) {
                    let mut s = if own.is_empty() { f.clone() } else { x.0.copy(f) };
                    put_curve(&mut x.0, &mut s, &p.curve, &pa)?;
                    if !own.is_empty() {
                        another(&mut s, &mut next);
                    }
                    out.push(s.id);
                    own.push(Child::E(s));
                }
                let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
                let at = t.children.iter().position(|h| matches!(h, Child::E(e) if e.id == f.id)).ok_or("la forma ya no está")?;
                let gone = own.is_empty().then(|| crate::animation::ids_of(t, &[f.id]));
                t.children.splice(at..at + 1, own);
                if let Some(gone) = gone {
                    crate::animation::prune(&mut x.0.root, &gone);
                }
            }
            stroke::reconnect(&mut x.0);
            Ok(out)
        })
    }
    /// Shapes on the way from one to another, in front of the one behind. Returns them all, or the
    /// group they are in.
    pub fn blend_shapes(&mut self, i: usize, ids: [(u32, [f32; 4]); 2], s: &Steps) -> R<Vec<u32>> {
        self.free(i, &ids.map(|d| d.0))?;
        let steps = s.steps.clamp(1, blend::MAX_STEPS);
        self.at_once(|e| {
            let (ends, new) = e.make(None, |e| {
                let x = e.touch(i)?;
                let pa = prefix(&mut x.0.root, A, "a");
                let mut next = next_cnv(&x.0.root);
                let t = scoped(&x.0).ok_or("diapositiva sin formas")?;
                let v: Vec<Elem> = t.elems().filter(|f| ids.iter().any(|d| d.0 == f.id)).cloned().collect();
                let [a, b] = &v[..] else { return Err("elige dos formas".into()) };
                let (Some(p), Some(q)) = (curve_of(a), curve_of(b)) else { return Err("solo se pueden combinar formas, no imágenes, tablas ni grupos".into()) };
                let way = blend::Blend::new(&p, &q, steps).map_err(|e| match e {
                    BlendError::Kinds => "tienen que ser dos formas cerradas o dos líneas",
                    BlendError::TooComplex => "esas formas tienen demasiados puntos",
                })?;
                let mut new = vec![];
                for k in 1..=steps {
                    let t = k as f64 / (steps + 1) as f64;
                    let mut f = x.0.copy(if t <= 0.5 { a } else { b });
                    put_curve(&mut x.0, &mut f, &way.at(t), &pa)?;
                    another(&mut f, &mut next);
                    new.push(f);
                }
                let ends = [a.id, b.id];
                let ids: Vec<u32> = new.iter().map(|f| f.id).collect();
                let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
                let at = t.children.iter().position(|h| matches!(h, Child::E(f) if f.id == ends[1])).ok_or("la forma ya no está")?;
                t.children.splice(at..at, new.into_iter().map(Child::E));
                Ok((ends, ids))
            })?;
            if let Some(looks) = &s.looks {
                // In the order they are in, and not in that they were chosen.
                let [a, b] = if ends[0] == ids[0].0 { [&looks[0], &looks[1]] } else { [&looks[1], &looks[0]] };
                for (k, id) in new.iter().enumerate() {
                    e.look_between(i, *id, a, b, (k + 1) as f32 / (steps + 1) as f32)?;
                }
            }
            let all: Vec<u32> = [ends[0]].into_iter().chain(new).chain([ends[1]]).collect();
            if !s.grouped {
                return Ok(all);
            }
            let boxes: Vec<(u32, [f32; 4])> = all.iter().map(|id| (*id, ids.iter().find(|d| d.0 == *id).map_or([0.; 4], |d| d.1))).collect();
            Ok(vec![e.group_shapes(i, &boxes)?])
        })
    }
    /// Colours and line of a shape on the way between two.
    fn look_between(&mut self, i: usize, id: u32, a: &StepLook, b: &StepLook, t: f32) -> R<()> {
        let part = |x: f32, y: f32| x + (y - x) * t;
        // One that has no colour goes out of the one of the other, or into it.
        let fill = match (a.fill, b.fill) {
            (FillLook::Solid(x), FillLook::Solid(y)) => Some((arrange::mixed(x, y, t), part(a.transparency, b.transparency))),
            (FillLook::Solid(x), FillLook::Nothing) => Some((x, part(a.transparency, 1.))),
            (FillLook::Nothing, FillLook::Solid(y)) => Some((y, part(1., b.transparency))),
            _ => None,
        };
        if let Some((c, see)) = fill {
            self.set_fill(i, &[id], &FillLook::Solid(c), see)?;
        }
        let (x, y) = match (a.line, b.line) {
            (Some(x), Some(y)) => (x, y),
            (Some(x), None) => (x, LineLook { transparency: 1., ..x }),
            (None, Some(y)) => (LineLook { transparency: 1., ..y }, y),
            (None, None) => return Ok(()),
        };
        let c = LineChange { width: Some(part(x.width, y.width)), color: Some(arrange::mixed(x.color, y.color, t)), transparency: Some(part(x.transparency, y.transparency)), ..Default::default() };
        self.change_line(i, &[id], &[], &c)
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
    fn fragments_look_as_before() {
        let mut e = Editor::blank_drawing();
        let a = e.insert_geometry(0, "a", "rect", [100., 100., 100., 100.]).unwrap();
        let m = e.insert_geometry(0, "m", "rect", [0., 0., 10., 10.]).unwrap();
        let b = e.insert_geometry(0, "b", "rect", [150., 150., 100., 100.]).unwrap();
        e.set_color(0, &[a], false, Some(0xFF0000)).unwrap();
        e.set_color(0, &[b], false, Some(0x0000FF)).unwrap();
        for (id, s) in [(a, "back"), (b, "front")] {
            e.write(0, id, 0, BodyPos::default(), BodyPos::default(), s, &[]).unwrap();
        }
        let was = xml(&mut e);
        let v = e.fragment_shapes(0, &[a, b]).unwrap();
        let drawn = e.draw(0, &mut render::Fonts::default()).unwrap().1;
        assert_eq!(drawn.iter().map(|f| f.id).collect::<Vec<_>>(), [a, m, b, *v.iter().find(|i| ![a, b].contains(i)).unwrap()], "each one where its look was");
        let fills: Vec<_> = drawn.iter().filter(|f| f.id != m).map(|f| (f.look.fill, f.bbox)).collect();
        use crate::FillLook::Solid;
        assert_eq!(fills, [(Solid(0xFF0000), [100., 100., 100., 100.]), (Solid(0x0000FF), [150., 150., 100., 100.]), (Solid(0x0000FF), [150., 150., 50., 50.])]);
        let now = xml(&mut e);
        assert_eq!([now.matches("back<").count(), now.matches("front<").count()], [1, 1]);
        let numbers: std::collections::HashSet<_> = now.split("cNvPr id=\"").skip(1).map(|s| s.split('"').next().unwrap()).collect();
        assert_eq!(numbers.len(), now.matches("cNvPr id=").count());
        assert!(e.undo(false));
        assert_eq!(xml(&mut e), was);
        assert!(e.undo(true));
        assert_eq!(xml(&mut e), now);
        assert_eq!(Editor::new(e.bytes().unwrap()).unwrap().draw(0, &mut render::Fonts::default()).unwrap().1.len(), 4);
        // Nothing to cut: nothing is done.
        let n = e.done.len();
        assert!(e.fragment_shapes(0, &[a, m]).is_err() && e.fragment_shapes(0, &[m]).is_err() && e.done.len() == n);
    }
    /// What has no fill does not hide what is behind it.
    #[test]
    fn a_frame_without_fill_leaves_the_look_of_what_is_behind() {
        let mut e = Editor::blank_drawing();
        let a = e.insert_geometry(0, "a", "rect", [100., 100., 100., 100.]).unwrap();
        let b = e.insert_geometry(0, "b", "rect", [150., 100., 100., 100.]).unwrap();
        e.set_color(0, &[a], false, Some(0xFF0000)).unwrap();
        e.set_color(0, &[b], false, None).unwrap();
        assert_eq!(e.fragment_shapes(0, &[a, b]).unwrap().len(), 3);
        let v = e.draw(0, &mut render::Fonts::default()).unwrap().1;
        assert_eq!(v.iter().filter(|f| f.look.fill == crate::FillLook::Solid(0xFF0000)).count(), 2);
    }
    #[test]
    fn shapes_between_two() {
        let mut e = Editor::blank_drawing();
        let c = [[100., 100., 100., 100.], [400., 200., 50., 60.]];
        let (a, b) = (e.insert_geometry(0, "a", "rect", c[0]).unwrap(), e.insert_geometry(0, "b", "ellipse", c[1]).unwrap());
        e.write(0, a, 0, BodyPos::default(), BodyPos::default(), "words", &[]).unwrap();
        let was = xml(&mut e);
        let line = |width, color| Some(LineLook { width, color, transparency: 0. });
        let looks = [StepLook { fill: FillLook::Solid(0xFF0000), transparency: 0., line: line(1., 0) }, StepLook { fill: FillLook::Solid(0x0000FF), transparency: 0.5, line: line(5., 0) }];
        let v = e.blend_shapes(0, [(a, c[0]), (b, c[1])], &Steps { steps: 3, looks: Some(looks), grouped: false }).unwrap();
        let drawn = |e: &mut Editor| e.draw(0, &mut render::Fonts::default()).unwrap().1;
        let d = drawn(&mut e);
        assert_eq!(d.iter().map(|f| f.id).collect::<Vec<_>>(), v);
        assert_eq!((v.len(), v[0], v[4], d[2].bbox), (5, a, b, [250., 150., 75., 80.]));
        assert_eq!((d[2].look.fill, d[2].look.line.unwrap().width), (FillLook::Solid(0x800080), 3.));
        assert!((d[2].look.transparency.unwrap() - 0.25).abs() < 0.01);
        assert_eq!(xml(&mut e).matches("words").count(), 1);
        assert!(e.undo(false));
        assert_eq!(xml(&mut e), was);
        // Chosen the other way round it is the same, here in a group.
        let g = e.blend_shapes(0, [(b, c[1]), (a, c[0])], &Steps { steps: 3, looks: Some([looks[1], looks[0]]), grouped: true }).unwrap();
        assert!(g.len() == 1 && e.is_group(0, g[0]) && drawn(&mut e).len() == 1);
        let v = e.ungroup(0, g[0]).unwrap();
        let d = drawn(&mut e);
        assert_eq!((v.len(), d[1].look.fill), (5, FillLook::Solid(0xBF0040)));
        assert!(e.undo(false) && e.undo(false));
        assert_eq!(xml(&mut e), was);
        // A line and a shape do not go together.
        let l = e.insert_line(0, (0., 0.), (50., 60.), ["none", "none"], [None, None]).unwrap();
        let was = (xml(&mut e), e.done.len());
        assert!(e.blend_shapes(0, [(a, c[0]), (l, [0.; 4])], &Steps { steps: 3, ..Default::default() }).is_err());
        assert_eq!((xml(&mut e), e.done.len()), was);
    }
    #[test]
    fn a_protected_shape_is_not_blended() {
        let mut e = Editor::blank_drawing();
        let c = [[100., 100., 100., 100.], [400., 200., 50., 60.]];
        let v = c.map(|c| e.insert_geometry(0, "a", "rect", c).unwrap());
        e.set_lock(0, &[v[1]], Some(true), None).unwrap();
        let (was, n) = (xml(&mut e), e.done.len());
        for grouped in [false, true] {
            let said = e.blend_shapes(0, [(v[0], c[0]), (v[1], c[1])], &Steps { steps: 3, grouped, ..Default::default() }).unwrap_err();
            assert_eq!(said, e.fragment_shapes(0, &v).unwrap_err());
        }
        assert_eq!((xml(&mut e), e.done.len()), (was, n));
    }
    /// The effects stay in the piece with the number of the shape; those of one that is gone go too.
    #[test]
    fn effects_of_what_is_cut() {
        let mut e = Editor::blank_drawing();
        let a = e.insert_geometry(0, "a", "rect", [100., 100., 100., 100.]).unwrap();
        let b = e.insert_geometry(0, "b", "rect", [150., 150., 100., 100.]).unwrap();
        // All of it behind the other one: nothing of it is left.
        let c = e.insert_geometry(0, "c", "rect", [300., 100., 20., 20.]).unwrap();
        let d = e.insert_geometry(0, "d", "rect", [290., 90., 50., 50.]).unwrap();
        for id in [a, b, c] {
            e.set_color(0, &[id], false, Some(0xFF0000)).unwrap();
            e.make(None, |e| crate::animation::add(&mut e.touch(0)?.0, &[id], crate::animation::Effect::Fade, false)).unwrap();
        }
        e.set_color(0, &[d], false, Some(0x0000FF)).unwrap();
        let was = xml(&mut e);
        // Those of the file, which are not those of here.
        let numbers = |x: &str, of: &str| x.split(of).skip(1).map(|s| s.split('"').next().unwrap().parse().unwrap()).collect::<std::collections::BTreeSet<u32>>();
        let (moved, all) = (numbers(&was, "spTgt spid=\""), numbers(&was, "cNvPr id=\""));
        assert!(moved.len() == 3 && moved.is_subset(&all));
        let v = e.fragment_shapes(0, &[a, b, c, d]).unwrap();
        let now = xml(&mut e);
        assert!(v.len() == 5 && !v.contains(&c) && v.contains(&d), "{v:?}");
        // The last one was that of the shape that is gone.
        let left: std::collections::BTreeSet<u32> = moved.iter().copied().take(2).collect();
        assert_eq!(numbers(&now, "spTgt spid=\""), left);
        assert!(left.is_subset(&numbers(&now, "cNvPr id=\"")) && !numbers(&now, "cNvPr id=\"").contains(moved.last().unwrap()));
        assert_eq!(e.animation_list(0).len(), 2);
        assert!(e.undo(false));
        assert_eq!(xml(&mut e), was);
        assert!(e.undo(true));
        assert_eq!(xml(&mut e), now);
    }
    /// The largest there may be.
    #[test]
    fn as_much_as_is_allowed() {
        let mut e = Editor::blank_drawing();
        let mut ids: Vec<u32> = vec![];
        for k in 0..40 {
            let (s, c) = (k as f32 * std::f32::consts::TAU / 40.).sin_cos();
            ids.push(e.insert_geometry(0, "a", "ellipse", [300. + 90. * c, 300. + 90. * s, 200., 200.]).unwrap());
        }
        let t = testdir::CpuTimer::start();
        let v = e.fragment_shapes(0, &ids).unwrap();
        println!("{} pieces {:?}", v.len(), t.elapsed());
        assert!(v.len() > 1500 && t.elapsed().as_secs_f32() < 3., "{} {:?}", v.len(), t.elapsed());
        // Two with as many points as fit in a hundred steps.
        let ring = |x: f64, turn: f64| {
            let p = |k: usize| {
                let (s, c) = (k as f64 * std::f64::consts::TAU / 1000. + turn).sin_cos();
                let r = if k % 2 == 0 { 100. } else { 80. };
                Node::corner((x + r * c, 200. + r * s))
            };
            Curve { contours: vec![Contour { nodes: (0..1000).map(p).collect(), closed: true, part: 0 }], parts: vec![(true, true)] }
        };
        let (a, b) = (e.insert_curve(0, &ring(200., 0.)).unwrap(), e.insert_curve(0, &ring(600., 1.)).unwrap());
        let look = |c| StepLook { fill: FillLook::Solid(c), transparency: 0., line: Some(LineLook { width: 1., color: 0, transparency: 0. }) };
        let t = testdir::CpuTimer::start();
        e.blend_shapes(0, [(a, [0.; 4]), (b, [0.; 4])], &Steps { steps: 100, looks: Some([look(0xFF0000), look(0x0000FF)]), grouped: true }).unwrap();
        println!("100 steps {:?}", t.elapsed());
        assert!(t.elapsed().as_secs_f32() < 3., "{:?}", t.elapsed());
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
