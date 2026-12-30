//! Shapes that lean: along their width, along their height or both. The outline becomes a curve,
//! which every format can say; a straight line goes on being one.
use super::curves::{curve_of, put_curve};
use super::stroke::{carry_out, set_xf, xf_of, Xf};
use super::*;
use crate::curve::Pt;

/// Most degrees a shape can lean at once.
pub const MAX_SLANT: f32 = 80.;
/// Groups inside of groups that are followed.
const MAX_DEPTH: usize = 20;

/// How much something leans, in degrees: its top to the right, and its right side down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Slant {
    pub across: f32,
    pub down: f32,
}
impl Slant {
    /// Where a point goes, if the one at `c` stays.
    pub fn point(&self, p: (f32, f32), c: (f32, f32)) -> (f32, f32) {
        let q = self.go_to((p.0 as f64, p.1 as f64), (c.0 as f64, c.1 as f64));
        (q.0 as f32, q.1 as f32)
    }
    fn go_to(&self, p: Pt, c: Pt) -> Pt {
        let k = |d: f32| (d.clamp(-MAX_SLANT, MAX_SLANT) as f64).to_radians().tan();
        let x = p.0 - (p.1 - c.1) * k(self.across);
        // One after the other: both at once could leave it without area.
        (x, p.1 + (x - c.0) * k(self.down))
    }
}

fn lean(x: &mut Tree, f: &mut Elem, s: Slant, c: Pt, pa: &str, depth: usize) -> R<()> {
    const NO: &str = "solo se pueden inclinar formas, no imágenes ni tablas";
    if f.is("grpSp") {
        if depth == 0 {
            return Err(NO.into());
        }
        let mut inside = carry_out(x, f.clone(), pa);
        for e in &mut inside {
            lean(x, e, s, c, pa, depth - 1)?;
        }
        let b = inside.iter().filter_map(xf_of).map(|x| x.bounding_box()).fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |m, c| [m[0].min(c[0]), m[1].min(c[1]), m[2].max(c[0] + c[2]), m[3].max(c[1] + c[3])]);
        if b[0] > b[2] {
            return Err(NO.into());
        }
        let mut inside = inside.into_iter();
        for h in &mut f.children {
            if matches!(h, Child::E(e) if matches!(e.local(), "sp" | "cxnSp" | "pic" | "grpSp" | "graphicFrame" | "AlternateContent")) {
                if let Some(e) = inside.next() {
                    *h = Child::E(e);
                }
            }
        }
        inside::set_frame(x, f, [b[0], b[1], b[2] - b[0], b[3] - b[1]], pa);
        return Ok(());
    }
    let line = f.is("cxnSp") && super::stroke::connector::preset_of(f).is_some_and(|p| matches!(p.as_str(), "line" | "straightConnector1"));
    if let Some(g) = xf_of(f).filter(|_| line) {
        let [a, b] = g.ends().map(|p| s.point(p, (c.0 as f32, c.1 as f32)));
        set_xf(x, f, Xf::from_ends(a, b), pa);
        return Ok(());
    }
    let mut v = curve_of(f).ok_or(NO)?;
    v.transform(|p| s.go_to(p, c));
    put_curve(x, f, &v, pa)
}

impl Editor {
    /// Makes shapes lean around `c`, in the coordinates of the page. Those that cannot stay as they are, and
    /// why the first of them cannot is what it gives; if none can, it is an error.
    pub fn slant_shapes(&mut self, i: usize, ids: &[u32], s: Slant, c: (f32, f32)) -> R<Option<String>> {
        if s == Slant::default() {
            return Ok(None);
        }
        if !(s.across.abs() <= MAX_SLANT && s.down.abs() <= MAX_SLANT) {
            return Err("ese ángulo no vale".into());
        }
        let mut why = None;
        let mut free = vec![];
        for id in ids {
            match self.free(i, &[*id]) {
                Ok(()) => free.push(*id),
                Err(e) => why = why.or(Some(e)),
            }
        }
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let mut some = false;
            for id in &free {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                match lean(&mut x.0, &mut f, s, (c.0 as f64, c.1 as f64), &pa, MAX_DEPTH) {
                    Ok(()) => {
                        *Self::shape_mut(&mut x.0, *id)? = f;
                        some = true;
                    }
                    Err(e) => why = why.take().or(Some(e)),
                }
            }
            if !some {
                return Err(why.take().unwrap_or_default());
            }
            stroke::reconnect(&mut x.0);
            Ok(why)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use render::Fonts;

    fn xml(e: &mut Editor) -> String {
        String::from_utf8(e.xml(0).unwrap().0.write()).unwrap()
    }
    fn box_of(e: &mut Editor, id: u32) -> [f32; 4] {
        e.draw(0, &mut Fonts::default()).unwrap().1.iter().find(|f| f.id == id).unwrap().bbox
    }
    fn near(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.05)
    }

    #[test]
    fn a_rectangle_leans() {
        let mut e = Editor::blank_drawing();
        let id = e.insert_geometry(0, "a", "rect", [100., 100., 100., 50.]).unwrap();
        e.write(0, id, 0, BodyPos::default(), BodyPos::default(), "words", &[]).unwrap();
        let was = xml(&mut e);
        e.slant_shapes(0, &[id], Slant { across: 45., down: 0. }, (150., 125.)).unwrap();
        let v = e.curve(0, id).unwrap();
        // The top goes to the right.
        let p: Vec<(i64, i64)> = v.contours[0].nodes.iter().map(|n| (n.p.0.round() as i64, n.p.1.round() as i64)).collect();
        assert_eq!(p, [(125, 100), (225, 100), (175, 150), (75, 150)]);
        assert!(near(box_of(&mut e, id), [75., 100., 150., 50.]) && xml(&mut e).contains("words"));
        // The other way it is as it was.
        e.slant_shapes(0, &[id], Slant { across: -45., down: 0. }, (150., 125.)).unwrap();
        assert!(near(box_of(&mut e, id), [100., 100., 100., 50.]));
        assert!(e.undo(false) && e.undo(false));
        assert_eq!(xml(&mut e), was);
        e.slant_shapes(0, &[id], Slant { across: 0., down: 45. }, (150., 125.)).unwrap();
        assert!(near(box_of(&mut e, id), [100., 50., 100., 150.]));
        assert!(e.slant_shapes(0, &[id], Slant { across: 90., down: 0. }, (0., 0.)).is_err());
        assert!(e.slant_shapes(0, &[id], Slant { across: f32::NAN, down: 0. }, (0., 0.)).is_err());
    }
    /// A group, turned and all, leans as its shapes would out of it.
    #[test]
    fn groups_lines_and_pictures() {
        let mut e = Editor::blank_drawing();
        let r = e.insert_geometry(0, "a", "ellipse", [100., 100., 100., 50.]).unwrap();
        let l = e.insert_line(0, (100., 200.), (200., 300.), ["none", "triangle"], [None, None]).unwrap();
        let g = e.group_shapes(0, &[(r, [100., 100., 100., 50.]), (l, [100., 200., 100., 100.])]).unwrap();
        e.rotate_shapes(0, &[(g, [100., 100., 100., 200.], 90.)]).unwrap();
        let s = Slant { across: 30., down: 10. };
        let places = |e: &mut Editor| -> Vec<[f32; 4]> {
            let v = e.ungroup(0, g).unwrap();
            v.iter().map(|id| if *id == l { let (b, ..) = e.site_of(0, l).unwrap(); b } else { let b = e.curve(0, *id).unwrap().bounds(); b.map(|x| x as f32) }).collect()
        };
        e.slant_shapes(0, &[g], s, (150., 200.)).unwrap();
        assert!(e.is_group(0, g) && xml(&mut e).contains("cxnSp"));
        let whole = box_of(&mut e, g);
        let grouped = places(&mut e);
        assert!(e.undo(false) && e.undo(false));
        let v = e.ungroup(0, g).unwrap();
        e.slant_shapes(0, &v, s, (150., 200.)).unwrap();
        let loose: Vec<[f32; 4]> = v.iter().map(|id| if *id == l { e.site_of(0, l).unwrap().0 } else { e.curve(0, *id).unwrap().bounds().map(|x| x as f32) }).collect();
        assert!(grouped.iter().zip(&loose).all(|(a, b)| near(*a, *b)), "{grouped:?} {loose:?}");
        assert!(whole[2] > 100. && whole[3] > 100., "{whole:?}");
        // What cannot lean is said, and the others do it.
        let r = v[0];
        let p = e.insert_image(0, vec![1], "png", 100, 50).unwrap();
        let (was, place, held) = (xml(&mut e), box_of(&mut e, r), e.site_of(0, p).unwrap().0);
        assert!(e.slant_shapes(0, &[p], s, (0., 0.)).is_err());
        assert_eq!(xml(&mut e), was);
        assert!(e.slant_shapes(0, &[p, r], s, (0., 0.)).unwrap().is_some());
        assert!(!near(box_of(&mut e, r), place) && near(e.site_of(0, p).unwrap().0, held));
        assert!(e.undo(false));
        assert_eq!(xml(&mut e), was);
        // The same with one that is protected.
        let other = v[1];
        e.set_lock(0, &[other], Some(true), None).unwrap();
        let held = e.site_of(0, other).unwrap().0;
        assert!(e.slant_shapes(0, &[other, r], s, (0., 0.)).unwrap().is_some());
        assert!(!near(box_of(&mut e, r), place) && near(e.site_of(0, other).unwrap().0, held));
    }
}
