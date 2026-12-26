//! Groups of shapes and pictures of a sheet: making them and taking them apart, one level at a time.
use ooxml::light_sort::LightSort as _;
use crate::edit::{Editor, R};
use crate::objects::{anchor, bbox};
use crate::objects_many::{around, emu, frame_of, is_drawn, prefix, put_anchor, set_frame, take_out, DML, EMU};
use crate::{Anchor, Content, Object, Sheet, Workbook};
use ooxml::tree::{Child, Elem, Tree};

const FILLS: [&str; 6] = ["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"];

/// The first number for a new shape.
fn free_id(t: &Tree) -> u32 {
    let mut id = 1u32;
    t.root.walk(&mut |e| if e.is("cNvPr") { id = id.max(e.attr("id").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0).saturating_add(1)) });
    id
}
fn number(e: Option<&Elem>, k: &str) -> f64 {
    e.and_then(|e| e.attr(k)).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(0.).clamp(-1e13, 1e13)
}
fn yes(e: &Elem, k: &str) -> bool {
    matches!(e.attr(k).as_deref(), Some("1" | "true"))
}

/// Puts there a drawing, a chart or all the ways of one that has several.
fn put_at(t: &mut Tree, x: &mut Elem, to: [f64; 4]) -> Option<()> {
    if x.is("AlternateContent") {
        let mut any = None;
        for c in x.elems_mut().flat_map(|c| c.elems_mut()).filter(|c| is_drawn(c) || c.is("graphicFrame")) {
            any = Some(put_at(t, c, to)?);
        }
        return any;
    }
    set_frame(if x.is("graphicFrame") { x.child_mut("xfrm")? } else { frame_of(t, x)? }, to)
}

impl Workbook {
    /// Whether an object is a group that can be taken apart: a SmartArt cannot.
    pub fn is_group(&self, i: usize, k: usize) -> bool {
        self.sheets.get(i).and_then(|h| h.objects.get(k)).is_some_and(|o| matches!(o.content, Content::Group(_)) && !o.art)
    }
    /// Whether an object can go in a group.
    pub fn can_join(&self, i: usize, k: usize) -> bool {
        self.sheets.get(i).and_then(|h| h.objects.get(k)).is_some_and(|o| matches!(o.content, Content::Shape(_) | Content::Image(_) | Content::Group(_) | Content::Chart(_)) && !o.art)
    }
}
impl Editor {
    /// Makes a group of several objects, in the place of the one in front. Returns its number.
    pub fn group_items(&mut self, l: &mut Workbook, i: usize, items: &[usize]) -> R<usize> {
        let mut v = items.to_vec();
        v.light_sort();
        v.dedup();
        if v.len() < 2 {
            return Err("Elige antes dos objetos o más".into());
        }
        if v.iter().any(|k| !l.can_join(i, *k)) {
            return Err("Solo se pueden agrupar formas, líneas, imágenes y gráficos".into());
        }
        self.whole(l, (i, crate::Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| {
                let last = s.touch_drawn(l, i, false, |t, h| {
                    let bad = "este objeto no se puede cambiar";
                    let old: Vec<Object> = v.iter().filter_map(|k| h.objects.get(*k).cloned()).collect();
                    // A damaged file can have two in one anchor, that would go with it.
                    let places: std::collections::HashSet<usize> = old.iter().map(|o| o.n).collect();
                    if places.len() != old.len() {
                        return Err(bad.into());
                    }
                    let all = around(old.iter().map(|o| bbox(h, &o.anchor))).ok_or(bad)?;
                    let front = old.last().ok_or(bad)?.clone();
                    let mut inside = vec![];
                    for o in &old {
                        let e = anchor(t, o.n).ok_or(bad)?;
                        let mut x = e.elems().find(|e| is_drawn(e) || e.is("graphicFrame") || e.is("AlternateContent")).cloned().ok_or(bad)?;
                        x.declare_from(e, &[]);
                        put_at(t, &mut x, bbox(h, &o.anchor)).ok_or(bad)?;
                        inside.push(x);
                    }
                    let id = free_id(t);
                    let [x, y, w, al] = all.map(emu);
                    let mut g = t.from_text(&format!(
                        "<xdr:grpSp xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\"><xdr:nvGrpSpPr><xdr:cNvPr id=\"{id}\" name=\"{} {id}\"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{al}\"/><a:chOff x=\"{x}\" y=\"{y}\"/><a:chExt cx=\"{w}\" cy=\"{al}\"/></a:xfrm></xdr:grpSpPr></xdr:grpSp>",
                        ooxml::word("Grupo")
                    ));
                    g.children.extend(inside.into_iter().map(Child::E));
                    let mut e = t.from_text(&format!("<xdr:twoCellAnchor xmlns:xdr=\"{DML}/spreadsheetDrawing\"><xdr:clientData/></xdr:twoCellAnchor>"));
                    let new = Anchor::like(front.anchor.hold(), h, all);
                    put_anchor(t, &mut e, &new, h, None);
                    let at = e.children.len() - 1;
                    e.children.insert(at, Child::E(g));
                    *anchor(t, front.n).ok_or(bad)? = e;
                    let gone: Vec<usize> = old[..old.len() - 1].iter().map(|o| o.n).collect();
                    take_out(t, h, &gone);
                    let n = front.n - gone.iter().filter(|x| **x < front.n).count();
                    h.objects.iter().position(|o| o.n == n).ok_or_else(|| bad.to_string())
                })?;
                s.read_again(l, i, last, 1)?;
                Ok(last)
            })
        })
    }
    /// Takes a group apart: what it had stays where it was, one over another as before. Returns
    /// their numbers.
    pub fn ungroup_item(&mut self, l: &mut Workbook, i: usize, k: usize) -> R<Vec<usize>> {
        if !l.is_group(i, k) {
            return Err("Elige antes un grupo pulsando en él".into());
        }
        self.whole(l, (i, crate::Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| {
                let count = s.touch_drawn(l, i, false, |t, h| {
                    let bad = "este grupo no se puede separar";
                    let o = h.objects[k].clone();
                    let e = anchor(t, o.n).ok_or(bad)?;
                    let mut g = crate::equations::held(e, |x| x.is("grpSp")).cloned().ok_or(bad)?;
                    let root = e.clone();
                    // What is declared outside goes with each one.
                    g.elems_mut().for_each(|x| x.declare_from(&root, &[]));
                    let v = apart(t, &g, bbox(h, &o.anchor), o.anchor.hold(), h).ok_or(bad)?;
                    if v.is_empty() || h.objects.len() + v.len() > 5001 {
                        return Err(bad.into());
                    }
                    let n = v.len();
                    // The place of the group in the file is that of its first element.
                    let at = t.root.children.iter().enumerate().filter(|c| matches!(c.1, Child::E(_))).nth(o.n).ok_or(bad)?.0;
                    t.root.children.splice(at..=at, v.into_iter().map(Child::E));
                    h.objects.iter_mut().filter(|x| x.n > o.n).for_each(|x| x.n += n - 1);
                    h.objects.splice(k..=k, (0..n).map(|j| Object { n: o.n + j, ..o.clone() }));
                    Ok(n)
                })?;
                s.read_again(l, i, k, count)?;
                Ok((k..k + count).collect())
            })
        })
    }
    /// The same with the groups that there are among several. Returns what all of them are now.
    pub fn ungroup_items(&mut self, l: &mut Workbook, i: usize, items: &[usize]) -> R<Vec<usize>> {
        let mut v = items.to_vec();
        v.light_sort();
        v.dedup();
        if !v.iter().any(|k| l.is_group(i, *k)) {
            return Err("Elige antes un grupo pulsando en él".into());
        }
        self.whole(l, (i, crate::Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| {
                let mut out: Vec<usize> = vec![];
                for k in v.into_iter().rev() {
                    let new = if l.is_group(i, k) { s.ungroup_item(l, i, k)? } else { vec![k] };
                    out.iter_mut().for_each(|x| *x += new.len() - 1);
                    out.splice(0..0, new);
                }
                Ok(out)
            })
        })
    }
    /// Reads from the drawing what some objects are now.
    pub(crate) fn read_again(&mut self, l: &mut Workbook, i: usize, k: usize, count: usize) -> R<()> {
        self.read_those_again(l, i, &(k..k + count).collect::<Vec<_>>())
    }
    /// The same with any of them, in order: the drawing is read once for all.
    pub(crate) fn read_those_again(&mut self, l: &mut Workbook, i: usize, items: &[usize]) -> R<()> {
        let d = self.drawing(i).ok_or("no se encuentra el dibujo")?;
        self.package.refresh();
        let n = self.package.xml(&d).map_err(crate::edit::err)?;
        let theme = l.styles.theme.clone();
        let mut out = Sheet::default();
        {
            let h = &l.sheets[i];
            (out.width, out.height) = (h.width.clone(), h.height.clone());
            let v: Vec<(usize, &ooxml::xml::Node)> = items.iter().filter_map(|k| h.objects.get(*k)).filter_map(|o| Some((o.n, n.children.get(o.n)?))).collect();
            crate::reader::some_objects(&v, &mut self.package, &d, &theme, &mut out);
        }
        if out.objects.len() != items.len() {
            return Err("este objeto no se puede cambiar".into());
        }
        let h = std::sync::Arc::make_mut(&mut l.sheets[i]);
        items.iter().zip(out.objects).for_each(|(k, o)| h.objects[*k] = o);
        Ok(())
    }
}
/// The anchors for what a group has, from the back to the front.
fn apart(t: &mut Tree, g: &Elem, [gx, gy, gw, gh]: [f64; 4], hold: crate::objects_many::Hold, h: &Sheet) -> Option<Vec<Elem>> {
    let props = g.child("grpSpPr")?;
    let f = props.child("xfrm");
    let part = |k: &str| f.and_then(|f| f.child(k));
    let (cx, cy) = (number(part("chOff"), "x"), number(part("chOff"), "y"));
    let (cw, ch) = (number(part("chExt"), "cx"), number(part("chExt"), "cy"));
    let scale = |to: f64, of: f64| if of >= 1. { to * EMU / of } else { 1. };
    let (sx, sy) = (scale(gw, cw), scale(gh, ch));
    let (turn, flip) = f.map_or((0., (false, false)), |f| (number(Some(f), "rot"), (yes(f, "flipH"), yes(f, "flipV"))));
    let (sin, cos) = (turn / 60_000.).to_radians().sin_cos();
    let fill = props.elems().find(|e| FILLS.iter().any(|n| e.is(n)) && !e.is("grpFill")).cloned();
    // Puts something where it is seen, and says where that is.
    let settle = |t: &mut Tree, x: &mut Elem| -> Option<[f64; 4]> {
        let chart = x.is("graphicFrame");
        let f = if chart { x.child_mut("xfrm")? } else { frame_of(t, x)? };
        let (off, ext) = (f.child("off").cloned(), f.child("ext").cloned());
        let (w, al) = (number(ext.as_ref(), "cx") / EMU * sx, number(ext.as_ref(), "cy") / EMU * sy);
        let (mx, my) = ((number(off.as_ref(), "x") - cx) / EMU * sx + w / 2., (number(off.as_ref(), "y") - cy) / EMU * sy + al / 2.);
        // Around the centre of the group, turned over and then turned.
        let (mut dx, mut dy) = (mx - gw / 2., my - gh / 2.);
        if flip.0 {
            dx = -dx;
        }
        if flip.1 {
            dy = -dy;
        }
        let (dx, dy) = (dx * cos - dy * sin, dx * sin + dy * cos);
        let to = [(gx + gw / 2. + dx - w / 2.).clamp(0., 1e8), (gy + gh / 2. + dy - al / 2.).clamp(0., 1e8), w.clamp(0., 1e6), al.clamp(0., 1e6)];
        if !chart {
            let own = number(Some(f), "rot");
            let new = (if flip.0 != flip.1 { -own } else { own } + turn).rem_euclid(21_600_000.);
            if new != own {
                f.set_attr("rot", &(new as i64).to_string());
            }
            for (k, on) in [("flipH", flip.0), ("flipV", flip.1)] {
                if on {
                    if yes(f, k) { f.remove_attr(k) } else { f.set_attr(k, "1") }
                }
            }
            for (k, a, b) in [("off", ("x", to[0]), ("y", to[1])), ("ext", ("cx", to[2]), ("cy", to[3]))] {
                let e = f.child_mut(k)?;
                e.set_attr(a.0, &emu(a.1).to_string());
                e.set_attr(b.0, &emu(b.1).to_string());
            }
            // The fill of the group, for those that had it.
            if let Some(p) = x.child_mut(if x.is("grpSp") { "grpSpPr" } else { "spPr" }) {
                if let Some(e) = p.child_mut("grpFill") {
                    *e = match &fill {
                        Some(f) => t.copy(f),
                        None => t.from_text(&format!("<a:noFill xmlns:a=\"{DML}/main\"/>")),
                    };
                }
            }
        }
        Some(to)
    };
    let known = |x: &Elem| is_drawn(x) || x.is("graphicFrame");
    let mut v = vec![];
    for x in g.elems() {
        let mut x = x.clone();
        x.declare_from(g, &[]);
        let to = if known(&x) {
            settle(t, &mut x)?
        } else if x.is("AlternateContent") {
            // The same thing in several ways, all of them in the same place.
            let mut to = None;
            for c in x.elems_mut().flat_map(|c| c.elems_mut()).filter(|c| known(c)) {
                let own = settle(t, c)?;
                to = to.or(Some(own));
            }
            let Some(to) = to else { continue };
            to
        } else {
            continue;
        };
        let pre = prefix(&x);
        let mut e = t.from_text(&format!("<xdr:twoCellAnchor xmlns:xdr=\"{DML}/spreadsheetDrawing\"/>"));
        put_anchor(t, &mut e, &Anchor::like(hold, h, to), h, Some(&x));
        let client = if pre == "xdr:" { t.new("xdr:clientData") } else { t.from_text(&format!("<xdr:clientData xmlns:xdr=\"{DML}/spreadsheetDrawing\"/>")) };
        e.children.push(Child::E(x));
        e.children.push(Child::E(client));
        v.push(e);
    }
    Some(v)
}
