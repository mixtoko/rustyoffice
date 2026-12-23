//! Lines taken apart into their segments and joined end to end, and a place in the stack next to
//! another shape.
use super::curves::{curve_of, put_curve};
use super::*;
use crate::curve::{Contour, Curve, Node};

/// Most lines one shape is taken apart into.
const MAX_LINES: usize = 1000;
/// Ends this near, in points, are the same one.
const SAME: f64 = 0.5;

fn far(a: &Node, b: &Node) -> f64 {
    (a.p.0 - b.p.0).hypot(a.p.1 - b.p.1)
}
fn backwards(v: &mut [Node]) {
    v.reverse();
    v.iter_mut().for_each(|n| std::mem::swap(&mut n.before, &mut n.after));
}
/// One line of several, each one from the end that is nearest. Closed if it ends where it starts.
fn chain(mut rest: Vec<Vec<Node>>) -> Option<Contour> {
    if rest.is_empty() {
        return None;
    }
    let mut line = rest.remove(0);
    while !rest.is_empty() {
        let (first, last) = (*line.first()?, *line.last()?);
        // Which one, whether it goes after the last point or before the first, and turned round.
        let (k, after, turned, d) = rest
            .iter()
            .enumerate()
            .filter_map(|(k, v)| Some((k, v.first()?, v.last()?)))
            .flat_map(|(k, a, b)| [(k, true, false, far(&last, a)), (k, true, true, far(&last, b)), (k, false, false, far(&first, b)), (k, false, true, far(&first, a))])
            .min_by(|a, b| a.3.total_cmp(&b.3))?;
        let mut v = rest.remove(k);
        if turned {
            backwards(&mut v);
        }
        let (mut a, mut b) = if after { (line, v) } else { (v, line) };
        if d < SAME {
            let n = b.remove(0);
            let l = a.last_mut()?;
            // Its handle goes with the point.
            l.after = (n.after.0 + l.p.0 - n.p.0, n.after.1 + l.p.1 - n.p.1);
        }
        a.append(&mut b);
        line = a;
    }
    let closed = line.len() > 3 && far(line.first()?, line.last()?) < SAME;
    if closed {
        let l = line.pop()?;
        line[0].before = l.before;
    }
    Some(Contour { nodes: line, closed, part: 0 })
}

impl Editor {
    /// Takes the outline of shapes apart, one line for each segment. Returns the lines.
    pub fn split_lines(&mut self, i: usize, ids: &[u32]) -> R<Vec<u32>> {
        self.free(i, ids)?;
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let mut next = next_cnv(&x.0.root);
            let mut lines = vec![];
            for id in ids {
                let f = Self::shape_mut(&mut x.0, *id)?.clone();
                let Some(c) = curve_of(&f) else { continue };
                let v: Vec<[Node; 2]> = c.contours.iter().flat_map(|c| (0..c.segments()).map(|k| c.segment(k).0)).map(|s| [Node { p: s[0], before: s[0], after: s[1] }, Node { p: s[3], before: s[2], after: s[3] }]).filter(|v| far(&v[0], &v[1]) > 1e-3 || v[0].after != v[0].p).collect();
                if v.len() < 2 {
                    continue;
                }
                if v.len() > MAX_LINES {
                    return Err("esas formas tienen demasiados puntos".into());
                }
                let mut text = String::new();
                text_of(&f, &mut text);
                if !text.trim().is_empty() {
                    return Err("la forma tiene texto: quítalo antes de dividirla".into());
                }
                let mut own = vec![];
                for n in v {
                    let mut s = x.0.copy(&f);
                    put_curve(&mut x.0, &mut s, &Curve { contours: vec![Contour { nodes: n.to_vec(), closed: false, part: 0 }], parts: vec![(false, true)] }, &pa)?;
                    let nofill = x.0.new(&format!("{pa}:noFill"));
                    if let Some(p) = s.child_mut("spPr") {
                        ["solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "noFill"].iter().for_each(|k| {
                            p.remove(k);
                        });
                        insert(p, nofill, SPPR_ORDER);
                    }
                    s.remove("txBody");
                    s.walk_mut(&mut |el| {
                        if el.is("cNvPr") {
                            el.set_attr("id", &next.to_string());
                            next += 1;
                        }
                    });
                    if let Some(nv) = s.child_mut("nvSpPr").and_then(|n| n.child_mut("nvPr")) {
                        nv.remove("ph");
                    }
                    lines.push(s.id);
                    own.push(Child::E(s));
                }
                let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
                let removed = crate::animation::ids_of(t, &[*id]);
                let k = t.children.iter().position(|h| matches!(h, Child::E(f) if f.id == *id)).ok_or("la forma ya no está")?;
                t.children.splice(k..k + 1, own);
                crate::animation::prune(&mut x.0.root, &removed);
            }
            if lines.is_empty() {
                return Err("no hay nada que dividir: elige una línea o una forma con varios lados".into());
            }
            stroke::reconnect(&mut x.0);
            Ok(lines)
        })
    }
    /// Makes one line of several, with the look of the one at the back; a closed shape if its
    /// ends meet.
    pub fn join_lines(&mut self, i: usize, ids: &[u32]) -> R<u32> {
        self.free(i, ids)?;
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
            let chosen: Vec<&Elem> = t.elems().filter(|f| ids.contains(&f.id)).collect();
            let curves = chosen.iter().map(|f| curve_of(f)).collect::<Option<Vec<_>>>().unwrap_or_default();
            let v: Vec<Vec<Node>> = curves.into_iter().flat_map(|c| c.contours).filter(|c| !c.nodes.is_empty()).map(|c| if c.closed { vec![] } else { c.nodes }).collect();
            if v.len() < 2 || v.len() > MAX_LINES || v.iter().any(Vec::is_empty) {
                return Err("elige dos líneas abiertas o más".into());
            }
            let mut first = chosen[0].clone();
            let id = first.id;
            let others: Vec<u32> = chosen[1..].iter().map(|f| f.id).collect();
            let c = chain(v).ok_or("elige dos líneas abiertas o más")?;
            let closed = c.closed;
            put_curve(&mut x.0, &mut first, &Curve { contours: vec![c], parts: vec![(closed, true)] }, &pa)?;
            *Self::shape_mut(&mut x.0, id)? = first;
            let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
            let removed = crate::animation::ids_of(t, &others);
            t.children.retain(|h| !matches!(h, Child::E(f) if others.contains(&f.id)));
            crate::animation::prune(&mut x.0.root, &removed);
            stroke::reconnect(&mut x.0);
            Ok(id)
        })
    }
    /// Puts shapes just in front of another one, or just behind it, in the order they are in.
    pub fn z_beside(&mut self, i: usize, ids: &[u32], other: u32, front: bool) -> R<()> {
        if ids.contains(&other) {
            return Err("elige otro objeto".into());
        }
        self.make(None, |e| {
            let x = e.touch(i)?;
            Self::shape_mut(&mut x.0, other)?;
            let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
            let mut v = vec![];
            t.children.retain(|h| match h {
                Child::E(f) if ids.contains(&f.id) => {
                    v.push(h.clone());
                    false
                }
                _ => true,
            });
            let k = t.children.iter().position(|h| matches!(h, Child::E(f) if f.id == other)).ok_or("la forma ya no está")? + front as usize;
            t.children.splice(k..k, v);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shapes(e: &mut Editor) -> Vec<ShapeView> {
        e.draw(0, &mut render::Fonts::default()).unwrap().1
    }

    #[test]
    fn apart_and_together_again() {
        let mut e = Editor::blank_drawing();
        let r = e.insert_geometry(0, "x", "rect", [100., 80., 200., 90.]).unwrap();
        e.rotate_shapes(0, &[(r, [100., 80., 200., 90.], 30.)]).unwrap();
        let was = e.curve(0, r).unwrap();
        let v = e.split_lines(0, &[r]).unwrap();
        assert_eq!(v.len(), 4);
        assert_eq!(shapes(&mut e).iter().map(|f| f.id).collect::<Vec<_>>(), v);
        assert!(e.split_lines(0, &v).is_err(), "single lines");
        // Written and read again: four lines, each with its own number.
        let mut o = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(shapes(&mut o).len(), 4);
        // Joined in any order they close.
        e.z_order(0, &[v[1]], true).unwrap();
        let id = e.join_lines(0, &v).unwrap();
        let c = e.curve(0, id).unwrap();
        assert!(c.contours.len() == 1 && c.contours[0].closed && c.len() == 4, "{c:?}");
        let (a, b) = (was.bounds(), c.bounds());
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.1), "{a:?} {b:?}");
        assert!(e.undo(false) && e.undo(false) && e.undo(false));
        assert_eq!(shapes(&mut e).len(), 1);
    }

    #[test]
    fn curves_keep_their_handles_and_apart_ends_get_a_line() {
        let mut e = Editor::blank_drawing();
        let r = e.insert_geometry(0, "x", "ellipse", [100., 80., 200., 90.]).unwrap();
        let was = e.curve(0, r).unwrap();
        let v = e.split_lines(0, &[r]).unwrap();
        assert!(v.len() >= 4);
        // Without the last one it is open.
        let id = e.join_lines(0, &v[..v.len() - 1]).unwrap();
        assert!(!e.curve(0, id).unwrap().contours[0].closed);
        let id = e.join_lines(0, &[id, v[v.len() - 1]]).unwrap();
        let c = e.curve(0, id).unwrap();
        assert!(c.contours[0].closed && c.len() == was.len());
        assert!(was.bounds().iter().zip(c.bounds()).all(|(a, b)| (a - b).abs() < 0.2));
        assert!(e.join_lines(0, &[id, id]).is_err());
        let a = e.insert_line(0, (0., 0.), (50., 0.), ["none"; 2], [None, None]).unwrap();
        let b = e.insert_line(0, (90., 40.), (60., 40.), ["none"; 2], [None, None]).unwrap();
        let id = e.join_lines(0, &[a, b]).unwrap();
        let c = e.curve(0, id).unwrap();
        assert!(c.contours.len() == 1 && c.len() == 4 && !c.contours[0].closed, "{c:?}");
        let t = e.insert_text_box(0, [0., 0., 50., 20.]).unwrap();
        assert!(e.join_lines(0, &[t, id]).is_err());
    }

    #[test]
    fn beside_another() {
        let mut e = Editor::blank_drawing();
        let v: Vec<u32> = (0..5).map(|k| e.insert_geometry(0, "x", "rect", [10. * k as f32, 10., 50., 50.]).unwrap()).collect();
        let order = |e: &mut Editor| shapes(e).iter().map(|f| v.iter().position(|x| *x == f.id).unwrap()).collect::<Vec<_>>();
        e.z_beside(0, &[v[0], v[1]], v[3], true).unwrap();
        assert_eq!(order(&mut e), [2, 3, 0, 1, 4]);
        e.z_beside(0, &[v[4]], v[2], false).unwrap();
        assert_eq!(order(&mut e), [4, 2, 3, 0, 1]);
        assert!(e.z_beside(0, &[v[4]], v[4], false).is_err() && e.z_beside(0, &[v[4]], 0, false).is_err());
        e.undo(false);
        assert_eq!(order(&mut e), [2, 3, 0, 1, 4]);
    }
}
