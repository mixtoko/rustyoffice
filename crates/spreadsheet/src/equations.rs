//! The equations in the shapes of a sheet, and how they are kept.
//!
//! Excel writes a shape with equations twice (`mc:AlternateContent`): as it is, and as a picture for who does not
//! know them. The pair stays in the drawing while it is edited, and only what it is counts: what the others see
//! is made again on saving, and only for those that are not as they were in the file.
use crate::edit::{Editor, R};
use crate::shapes::Shape;
use crate::{Object, Range, Sheet, Workbook};
use ooxml::math_run::{self, in_pair, in_pair_mut};
use ooxml::parts::add_part;
use ooxml::theme::Theme;
use ooxml::tree::{escape, Child, Elem, Tree};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

const DML: &str = "http://schemas.openxmlformats.org/drawingml/2006";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/// How deep groups are looked into.
const DEEP: usize = 20;
/// Most pictures made for a drawing: the other shapes are seen with the letters of their equations.
const MAX_PICTURES: usize = 500;
/// Pixels of all of them, as they are drawn: some hundreds as big as usual, or a few that fill the screen.
const MAX_PIXELS: f32 = 64e6;

/// Pixels of the picture for each one of the sheet, and its longest side.
pub const DETAIL: f32 = 3.;
pub const MAX_SIDE: f32 = 2000.;

/// What is seen of a shape, and what its equations say.
#[derive(Clone, Debug)]
pub struct Picture {
    pub png: Vec<u8>,
    pub said: String,
}
/// Draws a shape of that size, in pixels, as it stands before it is turned.
pub type Painting = Box<dyn FnMut(&Shape, (f32, f32), &Theme) -> Option<Picture>>;
static PAINTER: OnceLock<fn() -> Painting> = OnceLock::new();
/// Who draws the shapes. Without anybody, those who do not know equations see their letters.
pub fn paint_with(f: fn() -> Painting) {
    let _ = PAINTER.set(f);
}
/// The pictures already made, by what they are of: they are for the next save too, also in another thread.
pub(crate) type Made = Arc<Mutex<HashMap<u64, Option<Arc<Picture>>>>>;

/// What an anchor has that is like that: by itself, or in a pair with what is seen in its place.
pub(crate) fn held(e: &Elem, is: impl Fn(&Elem) -> bool) -> Option<&Elem> {
    e.elems().find(|x| is(x)).or_else(|| e.elems().find_map(in_pair).filter(|x| is(x)))
}
pub(crate) fn held_mut(e: &mut Elem, is: impl Fn(&Elem) -> bool) -> Option<&mut Elem> {
    let k = e.elems().position(|x| is(x) || in_pair(x).is_some_and(&is))?;
    let x = e.elems_mut().nth(k)?;
    if in_pair(x).is_some() { in_pair_mut(x) } else { Some(x) }
}

fn told(e: &Elem) -> String {
    let mut s = String::new();
    e.write(&mut s);
    s
}
/// What has to be written twice in an anchor or a group: the pairs, and the shapes with equations that are not
/// in one.
fn each<'a>(e: &'a Elem, deep: usize, f: &mut dyn FnMut(&'a Elem)) {
    for x in e.elems() {
        if in_pair(x).is_some() || x.is("sp") && math_run::inside(x) {
            f(x);
        } else if x.is("grpSp") && deep < DEEP {
            each(x, deep + 1, f);
        }
    }
}
/// The size in pixels of a shape of an anchor, and of those in it if it is a group.
fn sizes(x: &Elem, size: (f32, f32)) -> HashMap<u32, (f32, f32)> {
    let mut o = HashMap::from([(x.id, size)]);
    if x.is("grpSp") {
        o.extend(ooxml::smartart::members(&x.to_node(), size, false).iter().map(|m| (m.1.id, (m.0[2] * size.0, m.0[3] * size.1))));
    }
    o
}

/// Makes what is seen in the place of the shapes of a drawing.
struct Stand<'a> {
    /// As they are in the file.
    same: HashSet<String>,
    sizes: HashMap<u32, (f32, f32)>,
    /// Gives the relationship of the picture of a shape, and what it says.
    picture: &'a mut dyn FnMut(&Elem, (f32, f32)) -> Option<(String, String)>,
    changed: bool,
}
impl Stand<'_> {
    /// Puts right the pairs of an anchor or a group.
    fn settle(&mut self, t: &mut Tree, e: &mut Elem, deep: usize) {
        for x in e.elems_mut() {
            let pair = in_pair(x).cloned();
            if pair.is_none() && x.is("grpSp") {
                if deep < DEEP {
                    self.settle(t, x, deep + 1);
                }
                continue;
            }
            let has = math_run::inside(pair.as_ref().unwrap_or(x));
            if pair.is_none() && !(x.is("sp") && has) || self.same.contains(&told(x)) {
                continue;
            }
            self.changed = true;
            match pair {
                None => {
                    let instead = self.instead(t, x, 0);
                    let own = std::mem::replace(x, Elem::new(0, ""));
                    *x = math_run::wrapped(t, own, Some(instead));
                }
                Some(own) if has => {
                    let instead = self.instead(t, &own, 0);
                    if x.child("Fallback").is_none() {
                        let pre = if x.prefix().is_empty() { String::new() } else { format!("{}:", x.prefix()) };
                        let f = t.new(&format!("{pre}Fallback"));
                        x.children.push(Child::E(f));
                    }
                    if let Some(f) = x.child_mut("Fallback") {
                        f.children = vec![Child::E(instead)];
                    }
                }
                // There is nothing in it that the others do not know.
                Some(_) => {
                    if let Some(own) = math_run::taken_out(x) {
                        *x = own;
                    }
                }
            }
        }
    }
    /// What is seen of a shape, or of a group, without equations.
    fn instead(&mut self, t: &mut Tree, x: &Elem, deep: usize) -> Elem {
        if let Some(own) = math_run::taken_out(x) {
            let mut own = own;
            own.id = in_pair(x).map_or(own.id, |x| x.id);
            return self.instead(t, &own, deep);
        }
        let mut o = x.clone();
        if x.is("grpSp") {
            if deep < DEEP {
                for e in o.elems_mut() {
                    *e = self.instead(t, e, deep + 1);
                }
            }
            return o;
        }
        if !x.is("sp") || !math_run::inside(x) {
            return o;
        }
        let size = self.sizes.get(&x.id).copied().unwrap_or((100., 100.));
        if let Some((id, said)) = (self.picture)(x, size) {
            return t.from_text(&filled(x, &id, &said));
        }
        // The letters of each equation, with their size.
        let mut pieces = vec![];
        o.walk(&mut |e| pieces.extend(math_run::of_elem(e).map(|m| (e.id, m.clone()))));
        for (id, m) in pieces {
            let mut letters = String::new();
            m.walk(&mut |e| if e.is("t") { letters += &e.text() });
            let size = math_run::letters_elem(&m).and_then(|r| r.attr("sz")).and_then(|v| v.parse::<u32>().ok()).map_or(String::new(), |v| format!(" sz=\"{v}\""));
            let run = t.from_text(&format!("<a:r xmlns:a=\"{DML}/main\"><a:rPr{size}/><a:t>{}</a:t></a:r>", escape(&letters)));
            if let Some(e) = o.find_mut(id) {
                *e = run;
            }
        }
        o
    }
}
/// A box filled with a picture in the place of a shape, that cannot be written in, as Excel does. Turned, it is a
/// picture: LibreOffice turns the box and not what fills it.
fn filled(x: &Elem, id: &str, said: &str) -> String {
    let name = x.child("nvSpPr").and_then(|n| n.child("cNvPr"));
    let of = |k: &str| name.and_then(|n| n.attr(k)).map(|v| escape(&v)).unwrap_or_default();
    // Turned as the shape is. What the picture shows is already turned over.
    let mut turned = false;
    let place = x.child("spPr").and_then(|p| p.child("xfrm")).map_or(String::new(), |f| {
        let mut f = f.clone();
        f.remove_attr("flipH");
        f.remove_attr("flipV");
        turned = f.attr("rot").is_some_and(|r| r != "0");
        told(&f)
    });
    let said: String = said.trim().chars().take(1000).collect();
    let locks = ["Grp", "Rot", "ChangeAspect", "Move", "Resize", "EditPoints", "AdjustHandles", "ChangeArrowheads", "ChangeShapeType", "TextEdit"].map(|k| format!(" no{k}=\"1\"")).concat();
    if turned {
        return format!(
            "<xdr:pic xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\"><xdr:nvPicPr><xdr:cNvPr id=\"{}\" name=\"{}\" descr=\"{}\"/><xdr:cNvPicPr><a:picLocks{}/></xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill><a:blip xmlns:r=\"{REL}\" r:embed=\"{}\"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr>{place}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic>",
            of("id"),
            of("name"),
            escape(&said),
            locks.replace(" noTextEdit=\"1\"", ""),
            escape(id)
        );
    }
    format!(
        "<xdr:sp xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\" macro=\"\" textlink=\"\"><xdr:nvSpPr><xdr:cNvPr id=\"{}\" name=\"{}\" descr=\"{}\"/><xdr:cNvSpPr><a:spLocks{locks}/></xdr:cNvSpPr></xdr:nvSpPr><xdr:spPr>{place}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:blipFill rotWithShape=\"1\"><a:blip xmlns:r=\"{REL}\" r:embed=\"{}\"/><a:stretch><a:fillRect/></a:stretch></a:blipFill></xdr:spPr><xdr:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr><a:noFill/></a:rPr><a:t> </a:t></a:r></a:p></xdr:txBody></xdr:sp>",
        of("id"),
        of("name"),
        escape(&said),
        escape(id)
    )
}

/// The text of a shape that is not in a file yet, to be written in.
pub fn body_of(s: &Shape) -> Tree {
    Tree::read(s.body().as_bytes()).unwrap_or_else(|_| Tree::read(b"<txBody/>").expect("it is right"))
}

impl Editor {
    /// Puts a new shape with a text that is already written, as one step. Returns its number.
    pub fn insert_written(&mut self, l: &mut Workbook, i: usize, to: [f64; 4], s: &Shape, body: &Elem) -> R<usize> {
        self.insert_all_written(l, i, &[(to, s, body)]).map(|v| v[0])
    }
    /// Several of them, in one step.
    pub fn insert_all_written(&mut self, l: &mut Workbook, i: usize, v: &[([f64; 4], &Shape, &Elem)]) -> R<Vec<usize>> {
        self.whole(l, (i, Range::single(0, 0)), |e, l| {
            e.unrecorded(|e| {
                v.iter()
                    .map(|(to, s, body)| {
                        let k = e.insert_shape(l, i, *to, s)?;
                        e.put_text(l, i, k, 0, body, &[])?;
                        Ok(k)
                    })
                    .collect()
            })
        })
    }
    /// Leaves the drawings that have changed as they are written: the shapes with equations in pairs, with what
    /// is seen of them where equations are not known.
    pub(crate) fn pair_equations(&mut self, l: &Workbook) {
        let mut used = HashSet::new();
        let mut painter = None;
        for i in 0..self.parts.len().min(l.sheets.len()) {
            self.pair_those_of(l, i, &mut painter, &mut used);
        }
        self.equations.lock().unwrap_or_else(|e| e.into_inner()).retain(|k, _| used.contains(k));
    }
    fn pair_those_of(&mut self, l: &Workbook, i: usize, painter: &mut Option<Option<Painting>>, used: &mut HashSet<u64>) -> Option<()> {
        let d = self.drawing(i)?;
        let now = self.package.changed(&d)?;
        let says = |w: &[u8]| memchr::memmem::find(&now, w).is_some();
        if !says(b"oMath") && !says(b"\"a14\"") {
            return None;
        }
        self.package.refresh();
        let mut t = Tree::read(&now).ok()?;
        let same = {
            let changes = std::mem::take(&mut self.package.changes);
            let was = self.package.part(&d).ok();
            self.package.changes = changes;
            let mut same = HashSet::new();
            if let Some(was) = was.and_then(|b| Tree::read(&b).ok()) {
                was.root.elems().for_each(|a| each(a, 0, &mut |x| _ = same.insert(told(x))));
            }
            same
        };
        let h: &Sheet = l.sheets.get(i)?;
        let theme = &l.styles.theme;
        let look = format!("{theme:?}");
        let objects: HashMap<usize, &Object> = h.objects.iter().map(|o| (o.n, o)).collect();
        let made = self.equations.clone();
        let mut made = made.lock().unwrap_or_else(|e| e.into_inner());
        let mut ids: HashMap<u64, Option<(String, String)>> = HashMap::new();
        let q = &mut self.package;
        let mut left = MAX_PIXELS;
        let mut picture = |x: &Elem, size: (f32, f32)| {
            let key = ooxml::fingerprint_of(&[told(x).as_bytes(), &size.0.to_bits().to_le_bytes(), &size.1.to_bits().to_le_bytes(), look.as_bytes()]);
            if let Some(id) = ids.get(&key) {
                return id.clone();
            }
            // Also those that are made already: what is saved does not depend on what was saved before.
            let k = DETAIL.min(MAX_SIDE / size.0.max(size.1));
            left -= (size.0 * k).max(1.) * (size.1 * k).max(1.);
            if ids.len() >= MAX_PICTURES || !(left >= 0.) {
                return None;
            }
            used.insert(key);
            let p = made.entry(key).or_insert_with(|| {
                let draw = painter.get_or_insert_with(|| PAINTER.get().map(|f| f())).as_mut()?;
                draw(&Shape { rotation: 0., ..Shape::read(&x.to_node(), theme) }, size, theme).map(Arc::new)
            });
            let id = p.as_ref().and_then(|p| {
                let name = (1..).map(|k| format!("xl/media/equation{k}.png")).find(|n| !q.exists(n))?;
                Some((add_part(q, &d, &name, p.png.clone(), "image", "image/png").ok()?, p.said.clone()))
            });
            ids.insert(key, id.clone());
            id
        };
        let mut all = vec![];
        let mut s = Stand { same, sizes: HashMap::new(), picture: &mut picture, changed: false };
        for (n, a) in t.root.elems().enumerate() {
            let mut any = false;
            each(a, 0, &mut |x| any |= !s.same.contains(&told(x)));
            if any {
                all.push((n, a.clone()));
            }
        }
        for (n, mut a) in all {
            let size = objects.get(&n).map_or((100., 100.), |o| crate::shape_write::size_of(h, o));
            s.sizes = held(&a, |x| x.is("sp") || x.is("grpSp")).map(|x| sizes(x, size)).unwrap_or_default();
            s.settle(&mut t, &mut a, 0);
            *t.root.elems_mut().nth(n)? = a;
        }
        if s.changed {
            self.package.set(&d, t.write());
        }
        Some(())
    }
}

#[cfg(test)]
#[path = "equations_tests.rs"]
mod tests;
