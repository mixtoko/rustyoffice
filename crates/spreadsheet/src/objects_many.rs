//! What is done with several objects of a sheet at once: placing, removing and ordering them, and
//! how they follow the cells. Each is one step to undo.
use ooxml::light_sort::LightSort as _;
use crate::edit::{err, Editor, R};
use crate::edit::Axis2;
use crate::structure::Op;
use crate::objects::{anchor, bbox, point};
use crate::{Anchor, Content, Object, Point, Range, Sheet, Workbook};
use ooxml::parts::edit;
use ooxml::tree::{Child, Elem, Tree};
use std::sync::Arc;

pub(crate) const DML: &str = "http://schemas.openxmlformats.org/drawingml/2006";
pub(crate) const EMU: f64 = 9525.;

/// Something that floats over the cells, by its place in its list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Item {
    Object(usize),
    Control(usize),
}
impl Item {
    pub fn object(self) -> Option<usize> {
        if let Item::Object(k) = self { Some(k) } else { None }
    }
}
/// Where it goes among the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Front,
    Forward,
    Backward,
    Back,
}
/// What it does when the cells below move or change their size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Moves and changes its size with them.
    Cells,
    /// Only moves.
    Moves,
    Nothing,
}
impl Anchor {
    pub fn hold(&self) -> Hold {
        match self {
            Anchor::TwoCell(..) => Hold::Cells,
            Anchor::OneCell(..) => Hold::Moves,
            Anchor::Absolute(..) => Hold::Nothing,
        }
    }
    /// One that holds like this to that box of the sheet.
    pub(crate) fn like(hold: Hold, h: &Sheet, [x, y, w, t]: [f64; 4]) -> Anchor {
        let (x, y) = (x.max(0.), y.max(0.));
        match hold {
            Hold::Cells => Anchor::TwoCell(point(h, x, y), point(h, x + w, y + t)),
            Hold::Moves => Anchor::OneCell(point(h, x, y), w, t),
            Hold::Nothing => Anchor::Absolute(x, y, w, t),
        }
    }
}
impl Sheet {
    /// Left, top, width and height in pixels.
    pub fn item_box(&self, x: Item) -> Option<[f64; 4]> {
        match x {
            Item::Object(k) => self.objects.get(k).map(|o| bbox(self, &o.anchor)),
            Item::Control(k) => self.controls.get(k).map(|c| crate::controls::place(self, c)),
        }
    }
}
/// The box around several.
pub fn around(v: impl IntoIterator<Item = [f64; 4]>) -> Option<[f64; 4]> {
    let ends = v.into_iter().map(|b| [b[0], b[1], b[0] + b[2], b[1] + b[3]]).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])?;
    Some([ends[0], ends[1], ends[2] - ends[0], ends[3] - ends[1]])
}

pub(crate) fn emu(v: f64) -> i64 {
    (v * EMU).round() as i64
}
/// The prefix of an element, with its colon.
pub(crate) fn prefix(e: &Elem) -> String {
    if e.prefix().is_empty() { String::new() } else { format!("{}:", e.prefix()) }
}
fn set_corner(e: &mut Elem, p: &Point) -> Option<()> {
    for (k, v) in [("col", i64::from(p.col)), ("colOff", emu(p.dx)), ("row", i64::from(p.row)), ("rowOff", emu(p.dy))] {
        e.child_mut(k)?.set_text(&v.to_string());
    }
    Some(())
}
fn set_size(e: &mut Elem, w: f64, t: f64) {
    e.set_attr("cx", &emu(w).to_string());
    e.set_attr("cy", &emu(t).to_string());
}
fn corner(t: &mut Tree, pre: &str, name: &str, p: &Point) -> Elem {
    let mut e = t.new(&format!("{pre}{name}"));
    for k in ["col", "colOff", "row", "rowOff"] {
        e.children.push(Child::E(t.new(&format!("{pre}{k}"))));
    }
    let _ = set_corner(&mut e, p);
    e
}
/// Whether something turned so much has its width where its height was.
fn lying(frame: &Elem) -> bool {
    let turn = frame.attr("rot").and_then(|r| r.parse::<f64>().ok()).unwrap_or(0.) / 60_000.;
    ooxml::on_its_side(turn)
}
/// Whether what is drawn is turned that much.
fn lies(x: &Elem) -> bool {
    x.child(if x.is("grpSp") { "grpSpPr" } else { "spPr" }).and_then(|s| s.child("xfrm")).is_some_and(lying)
}
/// Excel, and LibreOffice as it does, say the cells of something that lies on its side as if it had
/// been turned a quarter: its box around the same centre, with its width and its height exchanged.
/// This goes from one to the other.
pub(crate) fn on_its_side([x, y, w, t]: [f64; 4]) -> [f64; 4] {
    [x + (w - t) / 2., y + (t - w) / 2., t, w]
}
/// The thing drawn inside of an anchor or a group: what is not its place nor how it is used.
pub(crate) fn is_drawn(e: &Elem) -> bool {
    ["sp", "cxnSp", "pic", "grpSp"].iter().any(|n| e.is(n))
}
/// The box of its own that a shape, a picture or a group keeps, made if it has none.
pub(crate) fn frame_of<'a>(t: &mut Tree, x: &'a mut Elem) -> Option<&'a mut Elem> {
    let sp = x.child_mut(if x.is("grpSp") { "grpSpPr" } else { "spPr" })?;
    if sp.child("xfrm").is_none() {
        let mut f = t.from_text(&format!("<a:xfrm xmlns:a=\"{DML}/main\"/>"));
        f.children.clear();
        sp.children.insert(0, Child::E(f));
    }
    let f = sp.child_mut("xfrm")?;
    let pre = prefix(f);
    for (at, k, names) in [(0, "off", ["x", "y"]), (1, "ext", ["cx", "cy"])] {
        if f.child(k).is_none() {
            let mut e = t.new(&format!("{pre}{k}"));
            names.iter().for_each(|n| e.set_attr(n, "0"));
            f.children.insert(at.min(f.children.len()), Child::E(e));
        }
    }
    Some(f)
}
/// Puts that box in a frame: it is always that of before turning it.
pub(crate) fn set_frame(f: &mut Elem, [x, y, w, t]: [f64; 4]) -> Option<()> {
    let off = f.child_mut("off")?;
    off.set_attr("x", &emu(x).to_string());
    off.set_attr("y", &emu(y).to_string());
    set_size(f.child_mut("ext")?, w, t);
    Some(())
}
/// Writes an anchor in the element that has it, whatever kind it was. `x` is what is drawn, if it is
/// not there yet.
pub(crate) fn put_anchor(t: &mut Tree, e: &mut Elem, a: &Anchor, h: &Sheet, x: Option<&Elem>) {
    let pre = prefix(e);
    let side = x.or(e.elems().find(|e| is_drawn(e))).is_some_and(lies);
    let [x, y, w, al] = if side { on_its_side(bbox(h, a)) } else { bbox(h, a) };
    let (p, q) = match a {
        Anchor::TwoCell(p, q) if !side => (*p, *q),
        _ => (point(h, x, y), point(h, x + w, y + al)),
    };
    e.children.retain(|c| !matches!(c, Child::E(e) if ["from", "to", "pos", "ext"].iter().any(|k| e.is(k))));
    e.name = format!("{pre}twoCellAnchor").into();
    match a.hold() {
        Hold::Cells => e.remove_attr("editAs"),
        Hold::Moves => e.set_attr("editAs", "oneCell"),
        Hold::Nothing => e.set_attr("editAs", "absolute"),
    }
    let ends = [corner(t, &pre, "from", &p), corner(t, &pre, "to", &q)];
    e.children.splice(0..0, ends.map(Child::E));
    // Over the edge of the sheet, its own box is what says how big it is.
    if side {
        if let Some(f) = e.elems_mut().find(|e| is_drawn(e)).and_then(|d| frame_of(t, d)) {
            set_frame(f, bbox(h, a));
        }
    }
}
/// Puts what an anchor has in another box of the sheet.
pub(crate) fn set_box(t: &mut Tree, n: usize, h: &Sheet, o: &mut Object, to: [f64; 4]) -> Option<()> {
    let old = bbox(h, &o.anchor);
    // What only moves is as big as it was, also a line without height.
    let side = |now: f64, was: f64| if (now - was).abs() < 0.01 { was.max(0.) } else { now.clamp(1., 1e6) };
    let to = [to[0].clamp(0., 1e8), to[1].clamp(0., 1e8), side(to[2], old[2]), side(to[3], old[3])];
    let new = Anchor::like(o.anchor.hold(), h, to);
    let mut e = std::mem::replace(anchor(t, n)?, Elem::new(0, ""));
    let done = (|| {
        let [x, y, w, al] = to;
        match e.local() {
            "twoCellAnchor" => {
                let [x, y, w, al] = if e.elems().find(|e| is_drawn(e)).is_some_and(lies) { on_its_side(to) } else { to };
                set_corner(e.child_mut("from")?, &point(h, x, y))?;
                set_corner(e.child_mut("to")?, &point(h, x + w, y + al))?;
            }
            "oneCellAnchor" => {
                set_corner(e.child_mut("from")?, &point(h, x, y))?;
                set_size(e.child_mut("ext")?, w, al);
            }
            "absoluteAnchor" => {
                let p = e.child_mut("pos")?;
                p.set_attr("x", &emu(x).to_string());
                p.set_attr("y", &emu(y).to_string());
                set_size(e.child_mut("ext")?, w, al);
            }
            _ => return None,
        }
        // LibreOffice looks at the size of the shape itself unless it follows the cells.
        if let Some(d) = e.elems_mut().find(|e| is_drawn(e)) {
            if let Some(f) = frame_of(t, d) {
                set_frame(f, to);
            }
        }
        Some(())
    })();
    *t.root.elems_mut().nth(n)? = e;
    done?;
    o.anchor = new;
    Some(())
}

impl Editor {
    /// Changes the drawing of a sheet and its objects in one go.
    pub(crate) fn touch_drawing<T>(&mut self, l: &mut Workbook, i: usize, f: impl FnOnce(&mut Tree, &mut Sheet) -> R<T>) -> R<T> {
        if l.sheets.get(i).ok_or("No existe esa hoja")?.forbids(crate::protection::Permission::Objects) {
            return Err("La hoja está protegida".into());
        }
        let d = self.drawing(i).ok_or("no se encuentra el dibujo")?;
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.package.refresh();
            let h = Arc::make_mut(&mut l.sheets[i]);
            edit(&mut s.package, &d, |a| Ok(f(a, h))).map_err(err)?
        })
    }
    /// Puts each one in its box of the sheet, in pixels.
    pub fn place_items(&mut self, l: &mut Workbook, i: usize, to: &[(Item, [f64; 4])]) -> R<()> {
        if to.iter().any(|x| !x.1.iter().all(|v| v.is_finite())) {
            return Err("Escribe un número".into());
        }
        let objects: Vec<(usize, [f64; 4])> = to.iter().filter_map(|x| Some((x.0.object()?, x.1))).collect();
        let controls: Vec<(usize, [f64; 4])> = to.iter().filter_map(|x| if let Item::Control(k) = x.0 { Some((k, x.1)) } else { None }).collect();
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| {
                if !objects.is_empty() {
                    s.touch_drawing(l, i, |t, h| {
                        for (k, b) in &objects {
                            let mut o = h.objects.get(*k).ok_or("ese objeto ya no está")?.clone();
                            set_box(t, o.n, h, &mut o, *b).ok_or("este objeto no se puede cambiar")?;
                            h.objects[*k] = o;
                        }
                        Ok(())
                    })?;
                }
                if controls.is_empty() {
                    return Ok(());
                }
                let to: Vec<_> = controls.iter().map(|(k, b)| (*k, crate::controls::corners(&l.sheets[i], *b))).collect();
                s.move_controls(l, i, &to)
            })
        })
    }
    /// Removes several.
    pub fn remove_items(&mut self, l: &mut Workbook, i: usize, items: &[Item]) -> R<()> {
        let mut objects: Vec<usize> = items.iter().filter_map(|x| x.object()).collect();
        let mut controls: Vec<usize> = items.iter().filter_map(|x| if let Item::Control(k) = x { Some(*k) } else { None }).collect();
        for v in [&mut objects, &mut controls] {
            v.light_sort();
            v.dedup();
        }
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| {
                for k in controls.into_iter().rev() {
                    s.remove_control(l, i, k)?;
                }
                // Those with parts of their own go one by one, from the last.
                let mut left = vec![];
                for k in objects.into_iter().rev() {
                    if l.slicer(i, k).is_some() {
                        s.remove_object(l, i, k)?;
                        left.iter_mut().for_each(|x| *x -= 1);
                    } else {
                        left.push(k);
                    }
                }
                if left.is_empty() {
                    return Ok(());
                }
                s.touch_drawing(l, i, |t, h| {
                    let n = left.iter().map(|k| h.objects.get(*k).map(|o| o.n)).collect::<Option<Vec<usize>>>().ok_or("ese objeto ya no está")?;
                    take_out(t, h, &n);
                    Ok(())
                })
            })
        })
    }
    /// Moves some in front of or behind the others. Returns where they are now, as they came. The
    /// controls are always in front.
    pub fn order_items(&mut self, l: &mut Workbook, i: usize, items: &[usize], to: Order) -> R<Vec<usize>> {
        let count = l.sheets.get(i).ok_or("No existe esa hoja")?.objects.len();
        if items.iter().any(|k| *k >= count) {
            return Err("ese objeto ya no está".into());
        }
        let chosen = |k: &usize| items.contains(k);
        let mut v: Vec<usize> = (0..count).collect();
        match to {
            Order::Front => v.light_sort_by_key(chosen),
            Order::Back => v.light_sort_by_key(|k| !chosen(k)),
            Order::Forward => (0..count.saturating_sub(1)).rev().for_each(|p| if chosen(&v[p]) && !chosen(&v[p + 1]) { v.swap(p, p + 1) }),
            Order::Backward => (1..count).for_each(|p| if chosen(&v[p]) && !chosen(&v[p - 1]) { v.swap(p, p - 1) }),
        }
        if v.iter().enumerate().all(|(a, b)| a == *b) {
            return Ok(items.to_vec());
        }
        self.touch_drawing(l, i, |t, h| {
            // Each goes to the place in the file that another one leaves.
            let places: Vec<usize> = h.objects.iter().map(|o| o.n).collect();
            let mut out = Vec::with_capacity(count);
            for n in &places {
                out.push(Some(std::mem::replace(anchor(t, *n).ok_or("este objeto no se puede cambiar")?, Elem::new(0, ""))));
            }
            let mut slots: std::collections::HashMap<usize, usize> = places.iter().enumerate().map(|(p, n)| (*n, v[p])).collect();
            for (n, e) in t.root.elems_mut().enumerate() {
                if let Some(x) = slots.remove(&n).and_then(|k| out[k].take()) {
                    *e = x;
                }
            }
            h.objects = v.iter().zip(&places).map(|(k, n)| Object { n: *n, ..h.objects[*k].clone() }).collect();
            Ok(())
        })?;
        Ok(items.iter().filter_map(|k| v.iter().position(|x| x == k)).collect())
    }
    /// How they follow the cells. A slicer never changes its size with them.
    pub fn hold_items(&mut self, l: &mut Workbook, i: usize, items: &[usize], hold: Hold) -> R<()> {
        self.touch_drawing(l, i, |t, h| {
            for k in items {
                let o = h.objects.get(*k).ok_or("ese objeto ya no está")?.clone();
                let hold = if matches!(o.content, Content::Slicer(_)) && hold == Hold::Cells { Hold::Moves } else { hold };
                let new = Anchor::like(hold, h, bbox(h, &o.anchor));
                let mut e = std::mem::replace(anchor(t, o.n).ok_or("este objeto no se puede cambiar")?, Elem::new(0, ""));
                put_anchor(t, &mut e, &new, h, None);
                if let Some(x) = anchor(t, o.n) {
                    *x = e;
                }
                h.objects[*k].anchor = new;
            }
            Ok(())
        })
    }
    /// Places some and says how others follow the cells, in one step.
    pub fn settle_items(&mut self, l: &mut Workbook, i: usize, to: &[(Item, [f64; 4])], held: &[usize], hold: Option<Hold>, turn: Option<(usize, f32)>) -> R<()> {
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| {
                if !to.is_empty() {
                    s.place_items(l, i, to)?;
                }
                if let Some((k, degrees)) = turn {
                    s.turn_shape(l, i, k, degrees)?;
                }
                hold.map_or(Ok(()), |hold| s.hold_items(l, i, held, hold))
            })
        })
    }
    /// Before the cells of a sheet move, or after they change their size: the objects that keep
    /// theirs stop saying in which cell they end. If `op` moves all their cells together, or none,
    /// they go on saying it: other programs have columns a little wider, and would show them smaller.
    pub(crate) fn free_objects(&mut self, l: &Workbook, i: usize, op: Option<&Op>, only: impl Fn(&Object) -> bool) -> R<()> {
        let h = &l.sheets[i];
        if !h.objects.iter().any(|o| o.anchor.hold() != Hold::Cells && only(o)) {
            return Ok(());
        }
        let Some(d) = self.drawing(i) else { return Ok(()) };
        let mut t = Tree::read(&self.package.part(&d).map_err(err)?).map_err(err)?;
        let mut changed = false;
        for o in h.objects.iter().filter(|o| only(o)) {
            let absolute = match o.anchor.hold() {
                Hold::Cells => continue,
                Hold::Moves => false,
                Hold::Nothing => true,
            };
            let Some(pre) = anchor(&mut t, o.n).filter(|e| e.is("twoCellAnchor")).map(|e| prefix(e)) else { continue };
            if let (Some(Op::Shift { axis, en, n }), Some(e)) = (op, anchor(&mut t, o.n)) {
                let place = |k: &str| e.child(k)?.child(if *axis == Axis2::Rows { "row" } else { "col" })?.text().trim().parse::<u32>().ok();
                let first = i64::from(*en) + (-n).max(0);
                if place("from").zip(place("to")).is_some_and(|(a, b)| b < *en || i64::from(a) >= first) && !absolute {
                    continue;
                }
            }
            let [x, y, w, al] = bbox(h, &o.anchor);
            let (mut size, mut at) = (t.new(&format!("{pre}ext")), t.new(&format!("{pre}pos")));
            set_size(&mut size, w, al);
            at.set_attr("x", &emu(x).to_string());
            at.set_attr("y", &emu(y).to_string());
            let Some(e) = anchor(&mut t, o.n) else { continue };
            e.remove_attr("editAs");
            e.name = format!("{pre}{}", if absolute { "absoluteAnchor" } else { "oneCellAnchor" }).into();
            if let Some(to) = e.child_mut("to") {
                *to = size;
            }
            if let Some(from) = e.child_mut("from").filter(|_| absolute) {
                *from = at;
            }
            changed = true;
        }
        if changed {
            self.package.set(&d, t.write());
        }
        Ok(())
    }
}
/// Takes the anchors at those places out of a drawing, and what they were out of the sheet.
pub(crate) fn take_out(t: &mut Tree, h: &mut Sheet, n: &[usize]) {
    let mut at = 0;
    t.root.children.retain(|c| {
        let Child::E(_) = c else { return true };
        at += 1;
        !n.contains(&(at - 1))
    });
    h.objects.retain(|o| !n.contains(&o.n));
    h.objects.iter_mut().for_each(|o| o.n -= n.iter().filter(|x| **x < o.n).count());
}

#[cfg(test)]
#[path = "objects_many_tests.rs"]
mod tests;
