//! Writing inside a shape: which one of a drawing is at a point, where its text is, and the first
//! thing written in one that has no text yet.
use super::objects::{figure, figure_mut, frame, frame_mut};
use super::*;

/// Groups inside groups that are looked into.
const DEEP: usize = 32;

/// A shape of a drawing that takes text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Writable {
    /// Its element.
    pub shape: u32,
    /// The beginning and the end of its text, if it has a paragraph to write in.
    pub text: Option<Selection>,
    /// Its box in that of the drawing, before turning it, and the degrees it is turned.
    pub bbox: [f32; 4],
    pub turn: f32,
    /// Where its text goes: 0 at the top, 0.5 in the middle and 1 at the bottom.
    pub anchor: f32,
}

fn num(e: &Elem, k: &str) -> f32 {
    e.attr(k).and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(0.)
}
fn pair(x: &Elem, k: &str, a: &str, b: &str) -> (f32, f32) {
    x.child(k).map_or((0., 0.), |e| (num(e, a), num(e, b)))
}
fn on(x: &Elem, k: &str) -> bool {
    matches!(x.attr(k).as_deref(), Some("1" | "true"))
}
/// The box with the text, not that of the copy for old programs.
fn body(e: &Elem) -> Option<&Elem> {
    e.elems().filter(|x| !x.is("Fallback")).find_map(|x| if x.is("txbxContent") { Some(x) } else { body(x) })
}
/// A line has no inside, and the letters of a WordArt are not laid out as text.
fn takes_text(w: &Elem) -> bool {
    let warp = w.child("bodyPr").and_then(|b| b.child("prstTxWarp")).and_then(|x| x.attr("prst"));
    let geometry = w.child("spPr").and_then(|s| s.child("prstGeom")).and_then(|g| g.attr("prst"));
    w.child("cNvCnPr").is_none() && w.child("linkedTxbx").is_none() && geometry.as_deref() != Some("line") && warp.is_none_or(|p| p == "textNoShape")
}

impl Editor {
    /// Those of a drawing seen with this width and height, from the one at the back to the one in front.
    pub fn writable_shapes(&self, drawing: u32, size: (f32, f32)) -> Vec<Writable> {
        let Some(d) = self.root(drawing).find(drawing) else { return vec![] };
        let mut v = vec![];
        let whole = [0., 0., size.0, size.1];
        if !d.is("drawing") {
            // An old one (VML): only if it already has its text.
            v.extend(self.text_of(d).map(|t| Writable { shape: d.id, text: Some(t), bbox: whole, turn: 0., anchor: 0. }));
            return v;
        }
        let Some(f) = frame(d).and_then(figure) else { return v };
        if f.is("wsp") {
            // What goes on from another box is written in that one.
            let owner = self.text_owner(drawing);
            if owner != drawing {
                let text = self.root(owner).find(owner).and_then(|o| self.text_of(o));
                v.extend(text.map(|t| Writable { shape: f.id, text: Some(t), bbox: whole, turn: 0., anchor: 0. }));
            } else {
                v.extend(self.writable(f, whole, 0.));
            }
        } else {
            self.writable_in(f, whole, &|c, turn| (c, turn), 0, &mut v);
        }
        v
    }
    fn text_of(&self, e: &Elem) -> Option<Selection> {
        let mut ps = vec![];
        body(e)?.walk(&mut |x| if x.is("p") && self.paragraph(x.id).is_some() { ps.push(x.id) });
        let (a, z) = (*ps.first()?, *ps.last()?);
        Some((TextPos { p: a, i: 0 }, TextPos { p: z, i: self.len(z) }))
    }
    fn writable(&self, w: &Elem, bbox: [f32; 4], turn: f32) -> Option<Writable> {
        let anchor = match w.child("bodyPr").and_then(|b| b.attr("anchor")).as_deref() {
            Some("ctr") => 0.5,
            Some("b") => 1.,
            _ => 0.,
        };
        takes_text(w).then(|| Writable { shape: w.id, text: self.text_of(w), bbox, turn, anchor })
    }
    /// `out` takes a box of this group, and its turn, to those of the drawing.
    fn writable_in(&self, g: &Elem, whole: [f32; 4], out: &dyn Fn([f32; 4], f32) -> ([f32; 4], f32), depth: usize, v: &mut Vec<Writable>) {
        if depth > DEEP {
            return;
        }
        let Some(x) = g.child("grpSpPr").and_then(|p| p.child("xfrm")) else { return };
        let ((ox, oy), (cw, ch)) = (pair(x, "chOff", "x", "y"), pair(x, "chExt", "cx", "cy"));
        let (ex, ey) = (if cw > 0. { whole[2] / cw } else { 1. }, if ch > 0. { whole[3] / ch } else { 1. });
        let flip = (on(x, "flipH"), on(x, "flipV"));
        for s in g.elems() {
            let nested = s.is("grpSp") || s.is("wgp");
            let Some(own) = s.child(if nested { "grpSpPr" } else { "spPr" }).and_then(|p| p.child("xfrm")) else { continue };
            let ((a, b), (w, h)) = (pair(own, "off", "x", "y"), pair(own, "ext", "cx", "cy"));
            let mut c = [(a - ox) * ex, (b - oy) * ey, w * ex, h * ey];
            let mut turn = num(own, "rot") / 60_000.;
            if flip.0 {
                c[0] = whole[2] - c[0] - c[2];
            }
            if flip.1 {
                c[1] = whole[3] - c[1] - c[3];
            }
            if flip.0 != flip.1 {
                turn = -turn;
            }
            if nested {
                // What it has goes round its centre with it.
                let inner = move |i: [f32; 4], t: f32| {
                    let (sin, cos) = turn.to_radians().sin_cos();
                    let (dx, dy) = (i[0] + (i[2] - c[2]) / 2., i[1] + (i[3] - c[3]) / 2.);
                    let (mx, my) = (c[0] + c[2] / 2. + dx * cos - dy * sin, c[1] + c[3] / 2. + dx * sin + dy * cos);
                    out([mx - i[2] / 2., my - i[3] / 2., i[2], i[3]], t + turn)
                };
                self.writable_in(s, [0., 0., c[2], c[3]], &inner, depth + 1, v);
            } else if s.is("wsp") {
                let (bbox, turn) = out(c, turn);
                v.extend(self.writable(s, bbox, turn));
            }
        }
    }
    /// The drawing whose text has a paragraph, the closest one.
    pub fn drawing_around(&self, p: u32) -> Option<u32> {
        let c = self.path(p)?;
        let r = self.root(p);
        (0..c.len()).rev().filter_map(|k| r.at_path(&c[..k])).find(|x| x.is("drawing") || x.is("pict") || x.is("object")).map(|x| x.id)
    }
    /// Does something to the text of a shape that has none: its first paragraph is made for it, and
    /// not if in the end nothing was written there. All of it is one step, that goes on with what is
    /// typed next.
    pub fn write_first(&mut self, sel: Selection, drawing: u32, shape: u32, f: impl FnOnce(&mut Editor, Selection) -> R<Selection>) -> R<Selection> {
        let (mut idle, mut typed) = (false, false);
        let r = self.as_one(|e| {
            let said = e.unrecorded;
            let s = e.open_text(sel, drawing, shape)?;
            // The letters are recorded; the room for them is nothing that is seen.
            e.unrecorded = said;
            let (p, version) = (s.0.p, e.version());
            let fresh = e.root(p).find(p).cloned();
            let r = f(e, s)?;
            typed = e.done.last().is_some_and(|u| u.opened);
            let same = e.root(shape).find(shape).and_then(body).is_some_and(|b| b.elems().count() == 1 && b.elems().next() == fresh.as_ref());
            if !same {
                return Ok(r);
            }
            if e.version() == version {
                idle = true;
                return Err("sin cambios".into());
            }
            e.with_drawing(sel, drawing, |_, d| {
                let w = d.find_mut(shape).ok_or("no se encuentra el objeto")?;
                w.children.retain(|h| !matches!(h, Child::E(y) if y.is("txbx")));
                Ok(())
            })
        });
        if idle {
            return Ok(sel);
        }
        if let Some(u) = self.done.last_mut().filter(|_| typed && r.is_ok()) {
            u.opened = true;
            self.first_words = u.id;
        }
        r
    }
    /// Room for text in a shape: an empty paragraph, in the middle as Word has it.
    fn open_text(&mut self, sel: Selection, drawing: u32, shape: u32) -> R<Selection> {
        let mut p = 0;
        self.with_drawing(sel, drawing, |e, d| {
            let w = d.find_mut(shape).filter(|w| takes_text(w)).ok_or("solo las formas llevan texto")?;
            let c = e.text_box(w)?;
            let mut x = e.e("p", &[]);
            let mut look = e.e("pPr", &[]);
            look.children.push(Child::E(e.e("jc", &[("val", "center")])));
            x.children.push(Child::E(look));
            p = x.id;
            c.children.push(Child::E(x));
            Ok(())
        })?;
        let s = TextPos { p, i: 0 };
        if self.paragraph(p).is_none() {
            return Err("ese objeto no se puede cambiar aquí".into());
        }
        Ok((s, s))
    }
    /// The box for the text of a shape (`wps:wsp`), made if it has none.
    pub(super) fn text_box<'a>(&mut self, f: &'a mut Elem) -> R<&'a mut Elem> {
        if f.child("txbx").is_none() {
            let pre = f.prefix().to_string();
            let x = self.tree.from_text(&format!("<{pre}:txbx><w:txbxContent/></{pre}:txbx>"));
            let k = f.children.iter().position(|h| matches!(h, Child::E(y) if y.is("bodyPr"))).unwrap_or(f.children.len());
            f.children.insert(k, Child::E(x));
        }
        f.child_mut("txbx").and_then(|x| x.child_mut("txbxContent")).ok_or_else(|| "forma no válida".into())
    }
    /// The figure of a drawing that is a shape.
    pub(super) fn own_shape(d: &mut Elem) -> R<&mut Elem> {
        frame_mut(d).and_then(figure_mut).filter(|f| f.is("wsp")).ok_or_else(|| "solo las formas llevan texto".into())
    }
}
