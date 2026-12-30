//! What is done with several objects of a sheet at once: placing, removing and ordering them, and
//! how they follow the cells. Each is one step to undo.
use ooxml::light_sort::LightSort as _;
use crate::edit::{err, Editor, R};
use crate::edit::Axis2;
use crate::equations::{held, held_mut};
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
            Anchor::TwoCell(..) | Anchor::OnSide(..) => Hold::Cells,
            Anchor::OneCell(..) | Anchor::OneCellOnSide(..) => Hold::Moves,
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
    /// The same box for something that lies on its side, if `side`: held by the cells that the file says, which
    /// are others. When they would be out of the sheet it stays as it is.
    pub(crate) fn lying(self, h: &Sheet, hold: Hold, side: bool) -> Anchor {
        if !side || hold == Hold::Nothing {
            return self;
        }
        let own = bbox(h, &self);
        let [x, y, w, t] = on_its_side(own);
        if x < -0.5 || y < -0.5 {
            return self;
        }
        let from = point(h, x.max(0.), y.max(0.));
        if hold == Hold::Cells { Anchor::OnSide(from, point(h, x + w, y + t)) } else { Anchor::OneCellOnSide(from, own[2], own[3]) }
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
/// The box `seen` with the place and the size that something not turned says it has, when they are nearly those
/// its cells give. LibreOffice has the columns a little wider: with what the cells measure here, what does not
/// follow them was smaller and more to the left for it every time.
fn own_box(x: &Elem, seen: [f64; 4]) -> [f64; 4] {
    let frame = x.child(if x.is("grpSp") { "grpSpPr" } else { "spPr" }).and_then(|s| s.child("xfrm"));
    let Some(f) = frame.filter(|f| f.attr("rot").is_none_or(|r| r.trim() == "0")) else { return seen };
    let part = |k: &str, names: [&str; 2], seen: [f64; 2]| {
        let v = names.map(|n| f.child(k).and_then(|e| e.attr(n)?.trim().parse::<f64>().ok()).map_or(f64::NAN, |v| v / EMU));
        if v.iter().zip(seen).all(|(a, b)| a.is_finite() && *a >= 0. && (a - b).abs() <= 2. + a.max(b) * 0.15) { v } else { seen }
    };
    let ([x, y], [w, t]) = (part("off", ["x", "y"], [seen[0], seen[1]]), part("ext", ["cx", "cy"], [seen[2], seen[3]]));
    [x, y, w, t]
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
    let side = x.or(held(e, is_drawn)).is_some_and(lies);
    let [x, y, w, al] = if side { on_its_side(bbox(h, a)) } else { bbox(h, a) };
    let (p, q) = match a {
        Anchor::TwoCell(p, q) if !side => (*p, *q),
        Anchor::OnSide(p, q) if side => (*p, *q),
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
        if let Some(f) = held_mut(e, is_drawn).and_then(|d| frame_of(t, d)) {
            set_frame(f, bbox(h, a));
        }
    }
}
/// Puts what an anchor has in another box of the sheet.
pub(crate) fn set_box(t: &mut Tree, n: usize, h: &Sheet, o: &mut Object, to: [f64; 4]) -> Option<()> {
    let old = bbox(h, &o.anchor);
    // What only moves is as big as it was, also a line without height.
    // A line may go straight across or down.
    let least = if matches!(&o.content, Content::Shape(s) if s.line) && to[2].max(to[3]) >= 1. { 0. } else { 1. };
    let side = |now: f64, was: f64| if (now - was).abs() < 0.01 { was.max(0.) } else { now.clamp(least, 1e6) };
    let to = [to[0].clamp(0., 1e8), to[1].clamp(0., 1e8), side(to[2], old[2]), side(to[3], old[3])];
    let mut e = std::mem::replace(anchor(t, n)?, Elem::new(0, ""));
    let side = held(&e, is_drawn).is_some_and(lies);
    let new = Anchor::like(o.anchor.hold(), h, to).lying(h, o.anchor.hold(), side);
    let done = (|| {
        let [x, y, w, al] = to;
        // It is only said between two cells: see `free_objects`.
        if side && !e.is("twoCellAnchor") {
            put_anchor(t, &mut e, &new, h, None);
        }
        match e.local() {
            "twoCellAnchor" => {
                let [x, y, w, al] = if side { on_its_side(to) } else { to };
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
        if let Some(d) = held_mut(&mut e, is_drawn) {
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

/// Where an object is left by a turn, how much it is turned then and over which sides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stood {
    pub object: usize,
    pub to: [f64; 4],
    pub turn: f32,
    pub flip: (bool, bool),
}
impl Sheet {
    /// Some objects turned all together around the centre of the box around them. `None` if one of
    /// them cannot be. They do not go out of the sheet: all move together.
    pub fn turned_together(&self, items: &[usize], degrees: f32) -> Option<Vec<Stood>> {
        let v: Vec<(usize, &Object)> = items.iter().map(|k| Some((*k, self.objects.get(*k).filter(|o| o.content.turns_with_others())?))).collect::<Option<_>>()?;
        let [x, y, w, t] = around(v.iter().map(|o| bbox(self, &o.1.anchor)))?;
        let (cx, cy) = (x + w / 2., y + t / 2.);
        let (sin, cos) = f64::from(degrees).to_radians().sin_cos();
        let round = |v: f64| if (v - v.round()).abs() < 1e-6 { v.round() } else { v };
        let mut out: Vec<Stood> = v
            .iter()
            .map(|(k, o)| {
                let [x, y, w, t] = bbox(self, &o.anchor);
                let (dx, dy) = (x + w / 2. - cx, y + t / 2. - cy);
                let (mx, my) = (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos);
                let straight = |s: &crate::shapes::Shape| s.line && s.rotation == 0. && matches!(&s.outline, crate::shapes::Outline::Preset(p, _) if p == "line" || p == "straightConnector1");
                let (turn, flip) = match &o.content {
                    // One that goes straight is where its ends are.
                    Content::Shape(s) if straight(s) => {
                        let (a, b) = (if s.flip.0 { -w } else { w }, if s.flip.1 { -t } else { t });
                        let (a, b) = (round(a * cos - b * sin), round(a * sin + b * cos));
                        return Stood { object: *k, to: [mx - a.abs() / 2., my - b.abs() / 2., a.abs(), b.abs()], turn: 0., flip: (a < 0., b < 0.) };
                    }
                    Content::Shape(s) => (s.rotation, s.flip),
                    Content::Image(p) => (p.turn, p.flip),
                    Content::Group(g) => (g.turn.unwrap_or(0.), g.flip),
                    _ => (0., (false, false)),
                };
                Stood { object: *k, to: [mx - w / 2., my - t / 2., w, t], turn: (turn + degrees).rem_euclid(360.), flip }
            })
            .collect();
        for k in 0..2 {
            let out_by = out.iter().map(|s| s.to[k]).fold(0., f64::min);
            out.iter_mut().for_each(|s| s.to[k] -= out_by);
        }
        Some(out)
    }
}

impl Editor {
    /// Turns several all together, in one step.
    pub fn turn_together(&mut self, l: &mut Workbook, i: usize, items: &[usize], degrees: f32) -> R<()> {
        if !degrees.is_finite() {
            return Err("Escribe un número".into());
        }
        let to = l.sheets.get(i).and_then(|h| h.turned_together(items, degrees)).ok_or("este objeto no se puede cambiar")?;
        let to: Vec<_> = to.iter().map(|x| (x.object, x.turn, Some(x.flip), Some(x.to))).collect();
        self.whole(l, (i, Range::single(0, 0)), |s, l| s.unrecorded(|s| s.stand_shapes(l, i, &to)))
    }
    /// Changes the drawing of a sheet and its objects in one go.
    pub(crate) fn touch_drawing<T>(&mut self, l: &mut Workbook, i: usize, f: impl FnOnce(&mut Tree, &mut Sheet) -> R<T>) -> R<T> {
        self.touch_drawn(l, i, true, f)
    }
    /// The same. `moves`: the glued lines follow what has another place. Without it, nothing has, and the objects
    /// may not be yet what the drawing says.
    pub(crate) fn touch_drawn<T>(&mut self, l: &mut Workbook, i: usize, moves: bool, f: impl FnOnce(&mut Tree, &mut Sheet) -> R<T>) -> R<T> {
        if l.sheets.get(i).ok_or("No existe esa hoja")?.forbids(crate::protection::Permission::Objects) {
            return Err("La hoja está protegida".into());
        }
        self.settle_cameras(l);
        let d = self.drawing(i).ok_or("no se encuentra el dibujo")?;
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.package.refresh();
            s.drawn += 1;
            let h = Arc::make_mut(&mut l.sheets[i]);
            edit(&mut s.package, &d, |a| {
                let lines = moves.then(|| crate::joints::joints(a, h));
                let r = f(a, h);
                if let (Ok(_), Some(lines)) = (&r, lines) {
                    lines.follow(a, h);
                }
                Ok(r)
            })
            .map_err(err)?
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
                let side = anchor(t, o.n).and_then(|e| held(e, is_drawn)).is_some_and(lies);
                let new = Anchor::like(hold, h, bbox(h, &o.anchor)).lying(h, hold, side);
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
    pub fn settle_items(&mut self, l: &mut Workbook, i: usize, to: &[(Item, [f64; 4])], held: &[usize], hold: Option<Hold>, turn: Option<(&[usize], f32)>) -> R<()> {
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| {
                if !to.is_empty() {
                    s.place_items(l, i, to)?;
                }
                if let Some((items, degrees)) = turn {
                    s.stand_shapes(l, i, &items.iter().map(|k| (*k, degrees, None, None)).collect::<Vec<_>>())?;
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
        // Lying on its side with its cells partly out of the sheet, those that it says have to be said again.
        let over = |o: &Object| op.is_none() && matches!(o.anchor, Anchor::TwoCell(..)) && o.content.turn().is_some_and(|t| ooxml::on_its_side(t.into()));
        if !h.objects.iter().any(|o| (o.anchor.hold() != Hold::Cells || over(o)) && only(o)) {
            return Ok(());
        }
        let Some(d) = self.drawing(i) else { return Ok(()) };
        let mut t = Tree::read(&self.package.part(&d).map_err(err)?).map_err(err)?;
        let mut changed = false;
        for o in h.objects.iter().filter(|o| only(o)) {
            let absolute = match o.anchor.hold() {
                Hold::Cells if over(o) => {
                    let Some(x) = anchor(&mut t, o.n) else { continue };
                    let mut e = std::mem::replace(x, Elem::new(0, ""));
                    put_anchor(&mut t, &mut e, &o.anchor, h, None);
                    if let Some(x) = anchor(&mut t, o.n) {
                        *x = e;
                    }
                    changed = true;
                    continue;
                }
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
            let seen = bbox(h, &o.anchor);
            let [x, y, w, al] = anchor(&mut t, o.n).and_then(|e| held(e, is_drawn)).map_or(seen, |e| own_box(e, seen));
            // Its size is told apart from that of its cells by the one that it keeps.
            let side = anchor(&mut t, o.n).and_then(|e| held(e, is_drawn)).is_some_and(lies) && match o.anchor {
                Anchor::OneCellOnSide(..) => true,
                Anchor::Absolute(..) => on_its_side(seen)[..2].iter().all(|v| *v > -0.5),
                _ => false,
            };
            let mut e = std::mem::replace(anchor(&mut t, o.n).unwrap(), Elem::new(0, ""));
            if let Some(f) = held_mut(&mut e, is_drawn).filter(|x| lies(x)).and_then(|x| frame_of(&mut t, x)) {
                set_frame(f, seen);
            }
            if let (Anchor::OneCell(p, ..), Some(from)) = (&o.anchor, e.child_mut("from").filter(|_| o.content.turn().is_some_and(|t| ooxml::on_its_side(t.into())))) {
                set_corner(from, p);
            }
            if let Some(x) = anchor(&mut t, o.n) {
                *x = e;
            }
            let [x, y, w, al] = if side { on_its_side([x, y, w, al]) } else { [x, y, w, al] };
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
    // Two objects may share an anchor: it goes only once.
    let mut n = n.to_vec();
    n.sort_unstable();
    n.dedup();
    let mut at = 0;
    t.root.children.retain(|c| {
        let Child::E(_) = c else { return true };
        at += 1;
        n.binary_search(&(at - 1)).is_err()
    });
    h.objects.retain(|o| n.binary_search(&o.n).is_err());
    h.objects.iter_mut().for_each(|o| o.n -= n.partition_point(|x| *x < o.n));
}

#[cfg(test)]
#[path = "objects_many_tests.rs"]
mod tests;
