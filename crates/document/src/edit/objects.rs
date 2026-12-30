//! Images, shapes and text boxes: size, position, text wrapping, border, crop, alternative
//! text, and new shapes. Only DrawingML drawings (`w:drawing`) and the objects with a document
//! inside; other old VML ones are shown but not changed.
use super::*;
use std::borrow::Cow;

const EMU: f32 = 12700.;
pub(super) const WP: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const RNS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const WPS: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";

/// How an object is placed relative to the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrapper {
    /// Like one more character of the line.
    Inline,
    Square,
    Narrow,
    TopAndBottom,
    Behind,
    InFront,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectInfo {
    /// `w:drawing` element.
    pub id: u32,
    pub width: f32,
    pub height: f32,
    pub wrapper: Wrapper,
    pub image: bool,
    /// Shape or text box: it has a fill.
    pub shape: bool,
    pub border: Option<(f32, u32)>,
    pub fill: Option<u32>,
    /// Cropped fractions: left, top, right and bottom.
    pub clip: [f32; 4],
    /// Brightness, colours and transparency of a picture.
    pub look: ooxml::picture::Look,
    pub alt_text: String,
    pub name: String,
    /// Whether it is as high as its text asks for, if it is a box that can be.
    pub grows: Option<bool>,
}
/// The line and the fill of an object, as they are seen.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectPaint {
    pub line: Option<(f32, u32)>,
    /// DrawingML name of the dash.
    pub dash: String,
    pub fill: Option<u32>,
    /// It has a gradient, a picture or a pattern.
    pub other_fill: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeKind {
    Rectangle,
    Rounded,
    Ellipse,
    Arrow,
    Line,
    /// Text box: rectangle with the text wrapped around.
    TextBox,
    /// Any other, by its DrawingML name.
    Preset(&'static str),
}
#[derive(Clone, Debug, PartialEq)]
pub struct NewShape {
    pub kind: ShapeKind,
    pub fill: Option<u32>,
    pub shape_outline: Option<(f32, u32)>,
    pub text: String,
    pub width: f32,
    /// Of a line that goes up, negative.
    pub height: f32,
    /// Where: from the left edge of the page (or the column, if none) and from the top of the
    /// paragraph.
    pub x: Option<f32>,
    pub y: f32,
}

pub(super) fn emu(v: f32) -> String {
    ((v * EMU).round() as i64).to_string()
}
pub(super) fn from_emu(e: &Elem, k: &str) -> f32 {
    e.attr(k).and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).map_or(0., |v| v / EMU)
}
/// The `wp:inline` or `wp:anchor` of a drawing.
pub(super) fn frame(d: &Elem) -> Option<&Elem> {
    d.elems().find(|x| x.is("inline") || x.is("anchor"))
}
pub(super) fn frame_mut(d: &mut Elem) -> Option<&mut Elem> {
    d.elems_mut().find(|x| x.is("inline") || x.is("anchor"))
}
/// The figure inside: `pic:pic`, `wps:wsp`, `wpg:wgp`…
pub(super) fn figure(m: &Elem) -> Option<&Elem> {
    m.child("graphic")?.child("graphicData")?.elems().next()
}
pub(super) fn figure_mut(m: &mut Elem) -> Option<&mut Elem> {
    m.child_mut("graphic")?.child_mut("graphicData")?.elems_mut().next()
}
pub(super) fn sppr_mut(f: &mut Elem) -> Option<&mut Elem> {
    f.elems_mut().find(|x| x.is("spPr") || x.is("grpSpPr"))
}
/// Whether the body of a box says that it grows with its text and never gets lower than it was drawn.
fn marked_growing(b: &Elem) -> bool {
    b.child("extLst").is_some_and(|l| l.elems().any(|x| x.attr("uri").as_deref() == Some(ooxml::GROWS)))
}
fn put_fit(e: &mut Editor, b: &mut Elem, fit: &str) {
    b.children.retain(|c| !matches!(c, Child::E(x) if ["noAutofit", "normAutofit", "spAutoFit"].iter().any(|k| x.is(k))));
    let at = b.children.iter().position(|c| matches!(c, Child::E(x) if x.is("prstTxWarp"))).map_or(0, |k| k + 1);
    let fit = e.xml(&format!("<a:{fit} xmlns:a=\"{A}\"/>"));
    b.children.insert(at, Child::E(fit));
}
/// Whether the height of a shape may follow its text: a level box with a text of its own.
fn can_grow(f: &Elem) -> bool {
    let sp = f.child("spPr");
    let level = |k: &str| sp.and_then(|s| s.child("xfrm")).and_then(|x| x.attr(k)).is_none_or(|v| matches!(v.trim(), "" | "0" | "false"));
    let body = f.child("bodyPr");
    f.is("wsp")
        && f.child("txbx").is_some_and(|t| t.attr("id").is_none())
        && sp.is_some_and(|s| s.child("custGeom").is_none() && s.child("prstGeom").and_then(|g| g.attr("prst")).is_none_or(|g| g == "rect"))
        && ["rot", "flipH", "flipV"].iter().all(|k| level(k))
        && body.is_some_and(|b| b.attr("vert").is_none_or(|v| v == "horz") && b.child("prstTxWarp").is_none_or(|w| w.attr("prst").as_deref() == Some("textNoShape")))
}
/// The width, height and turn of a drawing.
type TurnedBox = (f32, f32, f32);
fn turned_box(d: &Elem) -> Option<TurnedBox> {
    let m = frame(d)?;
    let e = m.child("extent")?;
    let sp = figure(m)?.elems().find(|x| x.is("spPr") || x.is("grpSpPr"))?;
    let turn = sp.child("xfrm").and_then(|x| x.attr("rot")).and_then(|r| r.trim().parse::<f32>().ok()).filter(|r| r.is_finite()).unwrap_or(0.) / 60_000.;
    Some((from_emu(e, "cx"), from_emu(e, "cy"), turn))
}
/// What sticks out of a turned drawing on the sides and above and below. When it is closer to
/// lying on its side, Word measures from the box already on its side (`swapped`); others do not.
fn sticks_out((w, h, turn): TurnedBox, swapped: bool) -> [f32; 2] {
    let (across, down) = crate::art::turned_size(turn, w, h);
    let (w, h) = if swapped && (45. ..135.).contains(&turn.rem_euclid(180.)) { (h, w) } else { (w, h) };
    [((across - w) / 2.).max(0.), ((down - h) / 2.).max(0.)]
}
/// Writes in `wp:effectExtent` what sticks out of a drawing that is turned, whose box has changed.
/// What it had for other things, such as a shadow, stays, and so does its way of measuring.
pub(super) fn keep_effect(tree: &mut Tree, d: &mut Elem, was: Option<TurnedBox>) {
    let Some(now) = turned_box(d) else { return };
    let shape = frame(d).and_then(figure).is_some_and(|f| !f.is("pic"));
    let Some(m) = frame_mut(d) else { return };
    let had = m.child("effectExtent").map(|e| ["l", "t", "r", "b"].map(|k| from_emu(e, k).clamp(0., 4000.)));
    if now.2 % 180. == 0. && was.is_none_or(|w| w.2 % 180. == 0.) {
        return;
    }
    let far = |swapped: bool| {
        let before = was.map_or([0.; 2], |w| sticks_out(w, swapped));
        had.map_or(0., |v| (0..4).map(|k| (v[k] - before[k % 2]).abs()).sum::<f32>())
    };
    let swapped = if far(shape) <= far(!shape) { shape } else { !shape };
    let (before, after) = (was.map_or([0.; 2], |w| sticks_out(w, swapped)), sticks_out(now, swapped));
    let v = [0, 1, 2, 3].map(|k| emu(after[k % 2] + had.map_or(0., |v| (v[k] - before[k % 2]).clamp(0., 500.))));
    if m.child("effectExtent").is_none() {
        let e = tree.from_text(&format!("<{}:effectExtent/>", m.prefix()));
        insert(m, e, ANCHOR_ORDER);
    }
    if let Some(e) = m.child_mut("effectExtent") {
        for (k, v) in ["l", "t", "r", "b"].iter().zip(&v) {
            e.set_attr(k, v);
        }
    }
}
fn wrapper_of(m: &Elem) -> Wrapper {
    if m.is("inline") {
        return Wrapper::Inline;
    }
    let behind = matches!(m.attr("behindDoc").as_deref(), Some("1" | "true"));
    if m.child("wrapTopAndBottom").is_some() {
        Wrapper::TopAndBottom
    } else if m.child("wrapTight").is_some() || m.child("wrapThrough").is_some() {
        Wrapper::Narrow
    } else if m.child("wrapSquare").is_some() {
        Wrapper::Square
    } else if behind {
        Wrapper::Behind
    } else {
        Wrapper::InFront
    }
}
fn color_of(x: Option<&Elem>) -> Option<u32> {
    let s = x?.child("solidFill")?;
    s.child("srgbClr").and_then(|c| u32::from_str_radix(&c.attr("val")?, 16).ok())
}
pub(super) const ANCHOR_ORDER: &[&str] = &["simplePos", "positionH", "positionV", "extent", "effectExtent", "wrapNone", "wrapSquare", "wrapTight", "wrapThrough", "wrapTopAndBottom", "docPr", "cNvGraphicFramePr", "graphic"];
/// Puts how the text goes round an object where it has to be in its `wp:anchor`.
pub(super) fn insert_wrap(m: &mut Elem, x: Elem) {
    insert(m, x, ANCHOR_ORDER);
}
const FILLS: [&str; 6] = ["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"];
const LINE_ORDER: &[&str] = &["noFill", "solidFill", "gradFill", "pattFill", "prstDash", "custDash", "round", "bevel", "miter", "headEnd", "tailEnd", "extLst"];
const SPPR_ORDER: &[&str] = &["xfrm", "custGeom", "prstGeom", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "ln", "effectLst", "effectDag", "scene3d", "sp3d", "extLst"];

/// A drawing made elsewhere, to put in the line.
pub struct NewGraphic<'a> {
    pub graphic: &'a str,
    pub name: &'a str,
    pub description: Option<&'a str>,
    /// In EMU.
    pub size: (i64, i64),
    /// Data, extension and content type.
    pub pictures: Vec<(Vec<u8>, String, &'a str)>,
    /// The part and the workbook of its charts.
    pub charts: Vec<(Vec<u8>, Vec<u8>)>,
    /// What the relationships of the pictures, and those of the charts, are called in it, before their number.
    pub names: &'a str,
}

impl Editor {
    /// `w:drawing` element at that position of a paragraph.
    pub fn object_at(&self, s: TextPos) -> Option<u32> {
        let p = self.paragraph(s.p)?;
        let mut i = 0u32;
        for t in &p.chunks {
            if i == s.i && matches!(t.content, RunContent::Object(_)) {
                let (_, f) = runs(&p.fonts).find(|(a, y)| *a == i && !y.text && y.len == 1)?;
                return self.root(s.p).find(f.id).filter(|e| e.is("drawing") || embedded::is_framed(e)).map(|e| e.id);
            }
            i += t.content.len() as u32;
            if i > s.i {
                break;
            }
        }
        None
    }
    /// A drawing. An object with a document inside, as if it were a picture (see `embedded`).
    pub(super) fn drawing(&self, id: u32) -> Option<Cow<'_, Elem>> {
        let e = self.root(id).find(id)?;
        if e.is("drawing") { Some(Cow::Borrowed(e)) } else { embedded::as_drawing(e).map(Cow::Owned) }
    }
    pub fn alt_text(&self, id: u32) -> Option<String> {
        frame(&*self.drawing(id)?)?.child("docPr")?.attr("descr")
    }
    pub fn object_info(&self, id: u32) -> Option<ObjectInfo> {
        let d = self.drawing(id)?;
        let m = frame(&d)?;
        let ext = m.child("extent")?;
        let f = figure(m);
        let sp = f.and_then(|f| f.elems().find(|x| x.is("spPr") || x.is("grpSpPr")));
        let ln = sp.and_then(|s| s.child("ln"));
        let mut clip = [0.; 4];
        if let Some(r) = f.and_then(|f| f.child("blipFill")).and_then(|b| b.child("srcRect")) {
            for (i, k) in ["l", "t", "r", "b"].iter().enumerate() {
                clip[i] = r.attr(k).and_then(|v| v.parse::<f32>().ok()).map_or(0., |v| (v / 100_000.).clamp(0., 0.95));
            }
        }
        Some(ObjectInfo {
            id,
            width: from_emu(ext, "cx"),
            height: from_emu(ext, "cy"),
            wrapper: wrapper_of(m),
            image: f.is_some_and(|f| f.is("pic")) && matches!(d, Cow::Borrowed(_)),
            shape: f.is_some_and(|f| f.is("wsp")),
            border: color_of(ln).map(|c| (ln.map_or(0.75, |l| from_emu(l, "w").max(0.25)), c)),
            fill: color_of(sp),
            clip,
            look: f.and_then(|f| f.child("blipFill")).and_then(|b| b.child("blip")).map(ooxml::picture::Look::of_elem).unwrap_or_default(),
            name: m.child("docPr").and_then(|d| d.attr("name")).unwrap_or_default(),
            alt_text: m.child("docPr").and_then(|d| d.attr("descr")).unwrap_or_default(),
            grows: f.filter(|f| can_grow(f)).map(|f| f.child("bodyPr").is_some_and(|b| b.child("spAutoFit").is_some() || marked_growing(b))),
        })
    }
    /// Makes a text box as high as its text asks for, or as high as it says and no more.
    pub fn object_grows(&mut self, sel: Selection, id: u32, grows: bool) -> R<Selection> {
        self.with_drawing(sel, id, |e, d| {
            let f = frame_mut(d).and_then(figure_mut).filter(|f| can_grow(f)).ok_or("ese objeto no se puede cambiar aquí")?;
            let b = f.child_mut("bodyPr").ok_or("ese objeto no se puede cambiar aquí")?;
            if (b.child("spAutoFit").is_some() || marked_growing(b)) == grows {
                return Ok(());
            }
            if let Some(l) = b.child_mut("extLst") {
                l.children.retain(|c| !matches!(c, Child::E(x) if x.attr("uri").as_deref() == Some(ooxml::GROWS)));
                if l.elems().next().is_none() {
                    b.remove("extLst");
                }
            }
            put_fit(e, b, if grows { "spAutoFit" } else { "noAutofit" });
            Ok(())
        })
    }
    /// How the boxes that were drawn here with a height look now, before saving: `full` those that their
    /// text fills. The others are written with a fixed height, or other programs would shrink them. It
    /// changes nothing of what is seen here, and it is not a step.
    pub fn settle_boxes(&mut self, boxes: &[(u32, bool)]) {
        for (id, full) in boxes {
            let body = |d: &Elem| Some(d.elems().find(|x| x.is("inline") || x.is("anchor")).and_then(figure)?.child("bodyPr")?.clone());
            let Some(mut b) = self.root(*id).find(*id).filter(|d| d.is("drawing")).and_then(body) else { continue };
            if !marked_growing(&b) || b.child("spAutoFit").is_some() == *full {
                continue;
            }
            put_fit(self, &mut b, if *full { "spAutoFit" } else { "noAutofit" });
            if let Some(x) = self.elem_mut(*id).and_then(frame_mut).and_then(figure_mut).and_then(|f| f.child_mut("bodyPr")) {
                *x = b;
            }
        }
    }

    /// Changes a drawing inside its paragraph, as one undoable step.
    pub(super) fn with_drawing(&mut self, sel: Selection, id: u32, f: impl FnOnce(&mut Editor, &mut Elem) -> R<()>) -> R<Selection> {
        if self.drawing(id).is_none() {
            return Err("ese objeto no se puede cambiar aquí".into());
        }
        // It waits for the change to be accepted.
        if self.paragraph_of(id).is_some_and(|p| self.drawing_is_struck(p, id)) {
            return Err("ese objeto está eliminado".into());
        }
        // The closest paragraph that contains it.
        let root = self.root(id);
        let c = root.path(id).ok_or("no se encuentra el objeto")?;
        let k = (0..c.len()).rev().find(|k| root.at_path(&c[..*k]).is_some_and(|x| x.is("p"))).ok_or("no se encuentra el párrafo del objeto")?;
        let p = root.at_path(&c[..k]).ok_or("no se encuentra el párrafo del objeto")?.id;
        self.step(sel, false, |e| {
            let (pp, i, mut x) = e.place(p)?;
            // How a drawing is cannot be in a tracked change, but for one that is new.
            e.unrecorded |= e.doc.track_changes && super::changes::rev_of(&x, id).is_none_or(|r| !r.is("ins"));
            open_alternate(&mut x, id);
            let d = x.find_mut(id).ok_or("no se encuentra el objeto")?;
            e.change_drawing(d, f)?;
            e.set_paragraph(pp, i, x);
            Ok(sel)
        })
    }
    /// Changes a drawing, or an object with a document inside as if it were a picture.
    pub(super) fn change_drawing(&mut self, d: &mut Elem, f: impl FnOnce(&mut Editor, &mut Elem) -> R<()>) -> R<()> {
        if d.is("drawing") {
            let was = turned_box(d);
            let said = super::relative::plain(d);
            f(self, d)?;
            super::relative::back(d, said);
            if turned_box(d) != was {
                keep_effect(&mut self.tree, d, was);
            }
            return Ok(());
        }
        let was = embedded::as_drawing(d).ok_or("ese objeto no se puede cambiar aquí")?;
        let mut now = was.clone();
        f(self, &mut now)?;
        embedded::put_back(&mut self.tree, d, &was, &now)
    }
    /// New element with the prefix and namespace of an element that is already there.
    fn elem_as(&mut self, together: &Elem, s: &str) -> Elem {
        let pre = together.prefix().to_string();
        let s = s.replace("<x:", &format!("<{pre}:")).replace("</x:", &format!("</{pre}:"));
        self.tree.from_text(&s)
    }

    pub fn object_size(&mut self, sel: Selection, id: u32, width: f32, height: f32) -> R<Selection> {
        self.with_drawing(sel, id, |e, d| {
            let m = frame_mut(d).ok_or("dibujo no válido")?;
            // A line may have no height, or no width.
            let least = |k: &str| m.child("extent").map_or(2., |x| from_emu(x, k).clamp(0., 2.));
            let (w, h) = (width.clamp(least("cx"), 4000.), height.clamp(least("cy"), 4000.));
            // What a group holds is measured with the size it had, even if it did not say it.
            let had = m.child("extent").map(|x| (from_emu(x, "cx"), from_emu(x, "cy")));
            let group = figure_mut(m).filter(|f| f.is("wgp")).and_then(sppr_mut).and_then(|s| s.child_mut("xfrm"));
            if let (Some(x), Some(had)) = (group.filter(|x| x.child("chExt").is_none()), had) {
                let a = x.prefix().to_string();
                let c = e.tree.from_text(&format!("<{a}:chExt cx=\"{}\" cy=\"{}\"/>", emu(had.0), emu(had.1)));
                if x.child("chOff").is_none() {
                    let o = e.tree.from_text(&format!("<{a}:chOff x=\"0\" y=\"0\"/>"));
                    x.children.push(Child::E(o));
                }
                x.children.push(Child::E(c));
            }
            if let Some(x) = m.child_mut("extent") {
                x.set_attr("cx", &emu(w));
                x.set_attr("cy", &emu(h));
            }
            if let Some(x) = figure_mut(m).and_then(sppr_mut).and_then(|s| s.child_mut("xfrm")).and_then(|x| x.child_mut("ext")) {
                x.set_attr("cx", &emu(w));
                x.set_attr("cy", &emu(h));
            }
            Ok(())
        })
    }
    /// How far down from the top of its paragraph an object is, if that is how its place is said.
    pub fn hangs_down(&self, id: u32) -> Option<f32> {
        let d = self.drawing(id)?;
        let v = frame(&d)?.child("positionV").filter(|v| v.attr("relativeFrom").as_deref() == Some("paragraph"))?;
        let v = v.child("posOffset")?.text().trim().parse::<f32>().ok()? / EMU;
        v.is_finite().then_some(v)
    }
    /// What the place across of what hangs from a paragraph is said from.
    pub(super) fn placed_from(&self, p: u32) -> &'static str {
        if self.in_cell(p) || self.at_the_foot(p) { "column" } else { "page" }
    }
    /// Moves a floating object to another position: `x` from the edge of the page, or from that
    /// of the text of its cell or its footnote, and `y` from the start of paragraph `target`, which becomes its anchor.
    pub fn move_object(&mut self, sel: Selection, id: u32, x: f32, target: u32, y: f32) -> R<Selection> {
        self.move_object_to(sel, id, x, TextPos { p: target, i: 0 }, y)
    }
    /// Where the part of a paragraph that a position is in begins: after the last page or column break before it.
    fn part_start(&self, s: TextPos) -> u32 {
        let t = self.logical(s.p);
        t.bytes().take(s.i as usize).rposition(|b| matches!(b, 0xB | 0xC)).map_or(0, |k| k as u32 + 1)
    }
    /// Like `move_object`, to hang from the part of the paragraph where `to` is: after a page break in
    /// it, the object goes to the page that part is in.
    pub fn move_object_to(&mut self, sel: Selection, id: u32, x: f32, to: TextPos, y: f32) -> R<Selection> {
        self.move_object_from(sel, id, x, to, y, "paragraph")
    }
    /// Like `move_object_to`, with `y` from the top of the page: what hangs from the text does not go below it.
    pub fn move_object_on_page(&mut self, sel: Selection, id: u32, x: f32, to: TextPos, y: f32) -> R<Selection> {
        if self.placed_from(to.p) != "page" {
            return Err("los objetos en línea se mueven con el texto".into());
        }
        self.move_object_from(sel, id, x, to, y, "page")
    }
    fn move_object_from(&mut self, sel: Selection, id: u32, x: f32, to: TextPos, y: f32, from: &str) -> R<Selection> {
        let target = to.p;
        let (x, y) = (x.clamp(-2000., 4000.), y.clamp(-4000., 4000.));
        let current = {
            let root = self.root(id);
            let c = root.path(id).ok_or("no se encuentra el objeto")?;
            let k = (0..c.len()).rev().find(|k| root.at_path(&c[..*k]).is_some_and(|x| x.is("p"))).ok_or("no se encuentra el párrafo")?;
            root.at_path(&c[..k]).map(|p| p.id).unwrap_or(0)
        };
        if self.drawing_is_struck(current, id) {
            return Err("ese objeto está eliminado".into());
        }
        let across = self.placed_from(if target == 0 { current } else { target });
        let fit = |e: &mut Editor, m: &mut Elem| -> R<()> {
            if !m.is("anchor") {
                return Err("los objetos en línea se mueven con el texto".into());
            }
            let pre = m.prefix().to_string();
            for (k, rel, v) in [("positionH", across, x), ("positionV", from, y)] {
                let mut n = m.child(k).cloned().ok_or("dibujo no válido")?;
                n.set_attr("relativeFrom", rel);
                n.children.retain(|h| !matches!(h, Child::E(e) if e.is("align") || e.is("posOffset")));
                m.remove(k);
                let o = e.tree.from_text(&format!("<{pre}:posOffset>{}</{pre}:posOffset>", emu(v)));
                n.children.push(Child::E(o));
                insert(m, n, ANCHOR_ORDER);
            }
            Ok(())
        };
        let old = runs(&self.fonts(current)).find(|(_, r)| r.id == id).map(|r| r.0);
        let part = if target == 0 { 0 } else { self.part_start(to) };
        if target == 0 || target == current && old.is_none_or(|i| self.part_start(TextPos { p: current, i }) == part) {
            return self.with_drawing(sel, id, |e, d| fit(e, frame_mut(d).ok_or("dibujo no válido")?));
        }
        // To another paragraph: the drawing's run goes to the start of that one, or of that part of it.
        if self.doc.track_changes {
            self.move_drawing_tracked(sel, id, current, TextPos { p: target, i: part }, |e, d| fit(e, frame_mut(d).ok_or("dibujo no válido")?))?;
            return self.near(sel.1, None);
        }
        self.step(sel, false, |e| {
            let (pa, ia, mut xa) = e.place(current)?;
            open_alternate(&mut xa, id);
            let c = path(&xa, id).ok_or("no se encuentra el objeto")?;
            let r = xa.at_path(&c[..c.len() - 1]).ok_or("no se encuentra el objeto")?.clone();
            // It takes the same element, with its identifiers, and the run properties.
            let mut run = r.childless();
            run.id = e.tree.new_id();
            run.children = r.children.iter().filter(|h| matches!(h, Child::E(x) if x.id == id)).cloned().collect();
            if let Some(rpr) = r.child("rPr") {
                let c = e.tree.copy(rpr);
                run.children.insert(0, Child::E(c));
            }
            let d = run.elems_mut().find(|x| x.id == id).ok_or("no se encuentra el objeto")?;
            e.change_drawing(d, |e, d| fit(e, frame_mut(d).ok_or("dibujo no válido")?))?;
            // Out of the old place.
            if let Some(r) = xa.at_path_mut(&c[..c.len() - 1]) {
                r.children.retain(|h| !matches!(h, Child::E(x) if x.id == id));
            }
            if xa.at_path(&c[..c.len() - 1]).is_some_and(stub) {
                if let Some(x) = xa.at_path_mut(&c[..c.len() - 2]) {
                    x.children.remove(c[c.len() - 2]);
                }
            }
            e.set_paragraph(pa, ia, xa);
            if part > 0 {
                e.reread()?;
            }
            e.take_along(&mut run, current, target)?;
            let (pb, ib, mut xb) = e.place(target)?;
            if part > 0 {
                let i = if target == current && old.is_some_and(|i| i < part) { part - 1 } else { part };
                let mut f = e.fonts(target);
                e.put_new(&mut xb, &mut f, i, vec![run]);
            } else {
                let k = after_ppr(&xb);
                xb.children.insert(k, Child::E(run));
            }
            e.set_paragraph(pb, ib, xb);
            e.near(sel.1, None)
        })
    }
    /// In line, with text wrapped around, behind or in front.
    pub fn wrap(&mut self, sel: Selection, id: u32, how: Wrapper) -> R<Selection> {
        let n = self.max_docpr() + 1;
        self.with_drawing(sel, id, |e, d| {
            let m = frame(d).ok_or("dibujo no válido")?.clone();
            // One that already follows an outline keeps it.
            if how == Wrapper::Narrow && wrapper_of(&m) == how {
                return Ok(());
            }
            let mut new = if how == Wrapper::Inline {
                if m.is("inline") {
                    return Ok(());
                }
                e.elem_as(&m, "<x:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"/>")
            } else if m.is("inline") {
                let s = format!(
                    "<x:anchor distT=\"0\" distB=\"0\" distL=\"114300\" distR=\"114300\" simplePos=\"0\" relativeHeight=\"{}\" behindDoc=\"0\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><x:simplePos x=\"0\" y=\"0\"/><x:positionH relativeFrom=\"column\"><x:posOffset>0</x:posOffset></x:positionH><x:positionV relativeFrom=\"paragraph\"><x:posOffset>0</x:posOffset></x:positionV></x:anchor>",
                    251_658_240 + n
                );
                e.elem_as(&m, &s)
            } else {
                m.childless()
            };
            // The prefixes declared in the old one (ours, in every picture just inserted) are used inside.
            for (k, v) in m.attributes() {
                if k.starts_with("xmlns") && new.plain_attr(&k).is_none() {
                    new.set_attr(&k, &v);
                }
            }
            // The usual things carry over as is: size, name and figure.
            for h in m.elems() {
                let passes = if new.is("inline") { matches!(h.local(), "extent" | "effectExtent" | "docPr" | "cNvGraphicFramePr" | "graphic") } else { !h.local().starts_with("wrap") };
                if passes && new.child(h.local()).is_none() {
                    insert(&mut new, h.clone(), ANCHOR_ORDER);
                }
            }
            if new.is("anchor") {
                new.set_attr("behindDoc", if how == Wrapper::Behind { "1" } else { "0" });
                let w = match how {
                    Wrapper::Square => "<x:wrapSquare wrapText=\"bothSides\"/>",
                    Wrapper::Narrow => "<x:wrapTight wrapText=\"bothSides\"><x:wrapPolygon edited=\"0\"><x:start x=\"0\" y=\"0\"/><x:lineTo x=\"0\" y=\"21600\"/><x:lineTo x=\"21600\" y=\"21600\"/><x:lineTo x=\"21600\" y=\"0\"/><x:lineTo x=\"0\" y=\"0\"/></x:wrapPolygon></x:wrapTight>",
                    Wrapper::TopAndBottom => "<x:wrapTopAndBottom/>",
                    _ => "<x:wrapNone/>",
                };
                let w = e.elem_as(&m, w);
                insert(&mut new, w, ANCHOR_ORDER);
                // With the text pushed aside, some space is needed.
                if matches!(how, Wrapper::Square | Wrapper::Narrow) && new.attr("distL").as_deref() == Some("0") {
                    new.set_attr("distL", "114300");
                    new.set_attr("distR", "114300");
                }
            }
            let k = d.children.iter().position(|h| matches!(h, Child::E(x) if x.id == m.id)).ok_or("dibujo no válido")?;
            d.children[k] = Child::E(new);
            Ok(())
        })
    }
    /// Largest drawing identifier of the document, which must be unique.
    pub(super) fn max_docpr(&self) -> u32 {
        let mut n = 0u32;
        let mut show = |x: &Elem| {
            if x.is("docPr") || x.is("cNvPr") {
                n = n.max(x.attr("id").and_then(|v| v.parse().ok()).unwrap_or(0));
            }
        };
        self.tree.root.walk(&mut show);
        for p in &self.others {
            p.tree.root.walk(&mut show);
        }
        n.min(u32::MAX / 4)
    }
    pub fn set_alt_text(&mut self, sel: Selection, id: u32, text: &str) -> R<Selection> {
        self.describe_object(sel, id, None, text)
    }
    /// The name of an object, if it is given, and what it shows.
    pub fn describe_object(&mut self, sel: Selection, id: u32, name: Option<&str>, text: &str) -> R<Selection> {
        let clean = |t: &str, most: usize| t.chars().filter(|c| !c.is_control()).take(most).collect::<String>();
        let t = clean(text, 2000);
        self.with_drawing(sel, id, |_, d| {
            let x = frame_mut(d).and_then(|m| m.child_mut("docPr")).ok_or("dibujo no válido")?;
            if let Some(n) = name {
                x.set_attr("name", clean(n, 200).trim());
            }
            if t.trim().is_empty() {
                x.remove_attr("descr");
            } else {
                x.set_attr("descr", t.trim());
            }
            Ok(())
        })
    }
    /// How the line and the fill of an object are seen, with the colours of the theme and those of
    /// its style.
    pub fn object_paint(&mut self, id: u32) -> Option<ObjectPaint> {
        let theme = self.theme();
        let d = self.drawing(id)?;
        let f = figure(frame(&d)?)?;
        let sp = f.elems().find(|x| x.is("spPr") || x.is("grpSpPr"));
        let of_style = |k: &str| f.child("style").and_then(|s| s.child(k)).filter(|r| r.attr("idx").is_some_and(|i| i != "0"));
        let color = |x: Option<&Elem>, k: &str| match x.and_then(|x| x.elems().find(|c| FILLS.contains(&c.local()))) {
            Some(c) if c.is("solidFill") => theme.color_dml(&c.to_node()),
            Some(_) => None,
            None => of_style(k).and_then(|r| theme.color_dml(&r.to_node())),
        };
        let ln = sp.and_then(|s| s.child("ln"));
        let width = ln.filter(|l| l.attr("w").is_some()).map(|l| from_emu(l, "w").max(0.25));
        let width = width.or_else(|| theme.line_width(of_style("lnRef").map(Elem::to_node).as_ref())).unwrap_or(0.75);
        Some(ObjectPaint {
            line: color(ln, "lnRef").map(|c| (width, c)),
            dash: ln.and_then(ooxml::dash::of_elem).unwrap_or_else(|| "solid".into()),
            fill: color(sp, "fillRef"),
            other_fill: sp.is_some_and(|s| ["gradFill", "blipFill", "pattFill", "grpFill"].iter().any(|k| s.child(k).is_some())),
        })
    }
    /// Border of an image or outline of a shape; `None` removes it.
    pub fn object_border(&mut self, sel: Selection, id: u32, border: Option<(f32, u32)>) -> R<Selection> {
        self.object_line(sel, id, border, None)
    }
    /// The same with its dash, by its DrawingML name; without it, it keeps the one it has. Heads,
    /// joins and double lines stay.
    pub fn object_line(&mut self, sel: Selection, id: u32, border: Option<(f32, u32)>, dash: Option<&str>) -> R<Selection> {
        if self.is_embedded(id) {
            return Err("este objeto no tiene borde".into());
        }
        let now = self.object_paint(id).and_then(|p| p.line);
        self.with_drawing(sel, id, |e, d| {
            let s = frame_mut(d).and_then(figure_mut).and_then(sppr_mut).ok_or("este objeto no tiene borde")?;
            let a = s.elems().find(|x| x.is("xfrm") || x.is("prstGeom")).map_or("a".to_string(), |x| x.prefix().to_string());
            let Some((g, c)) = border else {
                s.remove("ln");
                let x = e.tree.from_text(&format!("<{a}:ln><{a}:noFill/></{a}:ln>"));
                insert(s, x, SPPR_ORDER);
                return Ok(());
            };
            let mut ln = s.child("ln").cloned().unwrap_or_else(|| e.tree.from_text(&format!("<{a}:ln/>")));
            s.remove("ln");
            if now.is_none_or(|n| (n.0 - g).abs() > 0.01) || ln.attr("w").is_none() {
                ln.set_attr("w", &emu(g.clamp(0.25, 20.)));
            }
            if now.is_none_or(|n| n.1 != c) {
                ln.children.retain(|h| !matches!(h, Child::E(x) if FILLS.contains(&x.local())));
                let c = e.named(c, &format!("{a}:"));
                let x = e.tree.from_text(&format!("<{a}:solidFill>{c}</{a}:solidFill>"));
                ln.children.insert(0, Child::E(x));
            }
            if let Some(dash) = dash {
                ln.remove("prstDash");
                ln.remove("custDash");
                let x = e.tree.from_text(&format!("<{a}:prstDash val=\"{dash}\"/>"));
                insert(&mut ln, x, LINE_ORDER);
            }
            insert(s, ln, SPPR_ORDER);
            Ok(())
        })
    }
    /// Changes how a shape looks: each group of its properties for what it has now, in XML with the
    /// prefixes `a` and `r`. `pictures`, the new ones: the number they have in it, their extension,
    /// their type and their bytes.
    pub fn set_shape_look(&mut self, sel: Selection, id: u32, parts: &[(&[&str], &str)], pictures: Vec<(String, &str, &str, Vec<u8>)>) -> R<Selection> {
        if !self.object_info(id).is_some_and(|i| i.shape) {
            return Err("solo las formas tienen relleno".into());
        }
        let ns = {
            let root = self.root(id);
            let f = root.find(id).and_then(frame).and_then(figure).ok_or("forma no válida")?;
            super::groups::namespaces(root, f.id)
        };
        let part = self.part_at(id);
        let dir = part.rsplit_once('/').map_or("word", |d| d.0).to_string();
        self.q.refresh();
        let mut numbers = vec![];
        for (name, ext, kind, data) in pictures {
            let n = (1..).find(|n| !self.q.exists(&format!("{dir}/media/imagen{n}.{ext}"))).unwrap_or(1);
            numbers.push((name, ooxml::parts::add_part(&mut self.q, &part, &format!("{dir}/media/imagen{n}.{ext}"), data, "image", kind).map_err(err)?));
        }
        self.with_drawing(sel, id, |e, d| {
            let s = frame_mut(d).and_then(figure_mut).and_then(sppr_mut).ok_or("forma no válida")?;
            for (instead_of, xml) in parts {
                for k in *instead_of {
                    s.remove(k);
                }
                let read = e.tree.from_text(&format!("<x xmlns:a=\"{A}\" xmlns:r=\"{RNS}\">{xml}</x>"));
                for c in read.children {
                    let Child::E(mut c) = c else { continue };
                    let mut uses_r = false;
                    c.walk_mut(&mut |e| {
                        if let Some(n) = e.attr("r:embed").and_then(|v| numbers.iter().find(|n| n.0 == v)) {
                            e.set_attr("r:embed", &n.1);
                        }
                        uses_r |= e.list().iter().any(|a| a.0.starts_with("r:"));
                    });
                    // Where those prefixes are not the ones of the document.
                    for (k, uri) in [("xmlns:a", A), ("xmlns:r", RNS)] {
                        if (k == "xmlns:a" || uses_r) && !ns.iter().any(|n| n.0 == k && n.1 == uri) {
                            c.set_attr(k, uri);
                        }
                    }
                    insert(s, c, SPPR_ORDER);
                }
            }
            Ok(())
        })
    }
    /// Fill of a shape; `None` leaves it transparent.
    pub fn object_fill(&mut self, sel: Selection, id: u32, color: Option<u32>) -> R<Selection> {
        self.with_drawing(sel, id, |e, d| {
            let f = frame_mut(d).and_then(figure_mut).filter(|f| f.is("wsp")).ok_or("solo las formas tienen relleno")?;
            let s = sppr_mut(f).ok_or("forma no válida")?;
            let a = s.elems().find(|x| x.is("xfrm") || x.is("prstGeom")).map_or("a".to_string(), |x| x.prefix().to_string());
            for k in FILLS {
                s.remove(k);
            }
            let x = match color {
                Some(c) => format!("<{a}:solidFill>{}</{a}:solidFill>", e.named(c, &format!("{a}:"))),
                None => format!("<{a}:noFill/>"),
            };
            let x = e.tree.from_text(&x);
            insert(s, x, SPPR_ORDER);
            Ok(())
        })
    }
    /// Crops an image on its sides (fractions). What is shown keeps its scale.
    pub fn crop_object(&mut self, sel: Selection, id: u32, r: [f32; 4]) -> R<Selection> {
        let was = self.object_info(id).map_or([0.; 4], |i| i.clip);
        // A side may have more, or some room added: it stays if it is not changed.
        let r: [f32; 4] = std::array::from_fn(|k| if r[k] == was[k] { r[k] } else if r[k].is_finite() { r[k].clamp(0., 0.9) } else { 0. });
        if r[0] + r[2] > 0.9501 || r[1] + r[3] > 0.9501 {
            return Err("no puede quedar sin nada que ver".into());
        }
        let before = self.object_info(id).ok_or("ese objeto no se puede cambiar aquí")?;
        if !before.image {
            return Err("solo se recortan las imágenes".into());
        }
        let a = before.clip;
        let kx = (1. - r[0] - r[2]) / (1. - a[0] - a[2]).max(0.05);
        let ky = (1. - r[1] - r[3]) / (1. - a[1] - a[3]).max(0.05);
        let (w, h) = (before.width * kx, before.height * ky);
        self.with_drawing(sel, id, |e, d| {
            let m = frame_mut(d).ok_or("dibujo no válido")?;
            // What the text goes round stays on the same part of the picture.
            let followed = ooxml::contour::Contour::of_anchor(&m.to_node()).filter(|c| !c.is_whole());
            if let (Some(c), Some(w)) = (followed.and_then(|c| c.uncropped(a).cropped(r)), ["wrapTight", "wrapThrough"].into_iter().find(|k| m.child(k).is_some())) {
                let side = m.child(w).and_then(|w| w.attr("wrapText")).unwrap_or_else(|| "bothSides".into());
                let x = e.tree.from_text(&c.word(&m.prefix().to_string(), &ooxml::tree::escape(&side)));
                m.remove(w);
                insert(m, x, ANCHOR_ORDER);
            }
            for x in [m.child_mut("extent")].into_iter().flatten() {
                x.set_attr("cx", &emu(w));
                x.set_attr("cy", &emu(h));
            }
            let f = figure_mut(m).ok_or("dibujo no válido")?;
            if let Some(x) = sppr_mut(f).and_then(|s| s.child_mut("xfrm")).and_then(|x| x.child_mut("ext")) {
                x.set_attr("cx", &emu(w));
                x.set_attr("cy", &emu(h));
            }
            let b = f.child_mut("blipFill").ok_or("imagen no válida")?;
            let pre = b.elems().find(|x| x.is("blip")).map_or("a".to_string(), |x| x.prefix().to_string());
            b.remove("srcRect");
            if r.iter().any(|v| *v != 0.) {
                let v: Vec<String> = r.iter().map(|x| ((x * 100_000.).round() as i64).to_string()).collect();
                let x = e.tree.from_text(&format!("<{pre}:srcRect l=\"{}\" t=\"{}\" r=\"{}\" b=\"{}\"/>", v[0], v[1], v[2], v[3]));
                let k = b.children.iter().position(|h| matches!(h, Child::E(y) if y.is("blip"))).map_or(0, |k| k + 1);
                b.children.insert(k, Child::E(x));
            }
            Ok(())
        })
    }
    /// Changes the data of an image (for example, rotated). With `swap_size`, width and height are swapped.
    pub fn change_image(&mut self, sel: Selection, id: u32, data: Vec<u8>, ext: &str, swap_size: bool) -> R<Selection> {
        let before = self.object_info(id).ok_or("ese objeto no se puede cambiar aquí")?;
        if !before.image {
            return Err("eso no es una imagen".into());
        }
        let dir = self.part.rsplit_once('/').map_or("word", |d| d.0).to_string();
        let n = (1..).find(|n| !self.q.exists(&format!("{dir}/media/imagen{n}.{ext}"))).unwrap_or(1);
        let kind = if ext == "jpg" { "image/jpeg".into() } else { format!("image/{ext}") };
        self.q.refresh();
        let part = self.part_at(id);
        let rel = ooxml::parts::add_part(&mut self.q, &part, &format!("{dir}/media/imagen{n}.{ext}"), data, "image", &kind).map_err(err)?;
        let (w, h) = if swap_size { (before.height, before.width) } else { (before.width, before.height) };
        self.with_drawing(sel, id, |_, d| {
            let m = frame_mut(d).ok_or("dibujo no válido")?;
            if let Some(x) = m.child_mut("extent") {
                x.set_attr("cx", &emu(w));
                x.set_attr("cy", &emu(h));
            }
            let f = figure_mut(m).ok_or("dibujo no válido")?;
            if let Some(x) = sppr_mut(f).and_then(|s| s.child_mut("xfrm")).and_then(|x| x.child_mut("ext")) {
                x.set_attr("cx", &emu(w));
                x.set_attr("cy", &emu(h));
            }
            let b = f.child_mut("blipFill").and_then(|b| b.child_mut("blip")).ok_or("imagen no válida")?;
            b.set_attr("r:embed", &rel);
            // The drawing it came from is no longer what is shown.
            if let Some(l) = b.child_mut("extLst") {
                l.children.retain(|h| !matches!(h, Child::E(x) if x.child("svgBlip").is_some()));
            }
            if b.child("extLst").is_some_and(|l| l.elems().next().is_none()) {
                b.remove("extLst");
            }
            Ok(())
        })
    }

    pub fn set_picture_look(&mut self, sel: Selection, id: u32, look: ooxml::picture::Look) -> R<Selection> {
        self.with_drawing(sel, id, |e, d| {
            let b = frame_mut(d).and_then(figure_mut).and_then(|f| f.child_mut("blipFill")).and_then(|b| b.child_mut("blip")).ok_or("eso no es una imagen")?;
            look.put(&mut e.tree, b);
            Ok(())
        })
    }

    /// Inserts a floating shape or text box next to the cursor.
    pub fn insert_shape(&mut self, sel: Selection, f: &NewShape) -> R<Selection> {
        let n = self.max_docpr() + 1;
        let (w, h) = match f.kind {
            // Flat or upright, but not a point.
            ShapeKind::Line if f.height.abs() >= 4. => (f.width.clamp(0., 2000.), f.height.abs().min(2000.)),
            ShapeKind::Line => (f.width.clamp(4., 2000.), f.height.abs()),
            _ => (f.width.clamp(4., 2000.), f.height.clamp(4., 2000.)),
        };
        let flip = if f.kind == ShapeKind::Line && f.height < 0. { " flipV=\"1\"" } else { "" };
        let geo = match f.kind {
            ShapeKind::Rectangle | ShapeKind::TextBox => "rect",
            ShapeKind::Rounded => "roundRect",
            ShapeKind::Ellipse => "ellipse",
            ShapeKind::Arrow => "rightArrow",
            ShapeKind::Line => "line",
            ShapeKind::Preset(g) => g,
        };
        let fill = match (f.kind, f.fill) {
            (ShapeKind::Line, _) | (_, None) => "<a:noFill/>".to_string(),
            (_, Some(c)) => format!("<a:solidFill>{}</a:solidFill>", self.named(c, "a:")),
        };
        let ln = match f.shape_outline {
            Some((g, c)) => format!("<a:ln w=\"{}\"><a:solidFill>{}</a:solidFill></a:ln>", emu(g.clamp(0.25, 20.)), self.named(c, "a:")),
            None => "<a:ln><a:noFill/></a:ln>".into(),
        };
        let paragraphs: String = if f.kind == ShapeKind::Line {
            String::new()
        } else {
            let t: String = f.text.chars().filter(|c| *c == '\n' || !c.is_control()).take(5000).collect();
            let v: Vec<String> = t.split('\n').map(|l| format!("<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\"/>{}</w:pPr>{}</w:p>", if f.kind == ShapeKind::TextBox { "" } else { "<w:jc w:val=\"center\"/>" }, if l.is_empty() { String::new() } else { format!("<w:r><w:rPr><w:color w:val=\"000000\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>", ooxml::tree::escape(l)) })).collect();
            format!("<wps:txbx><w:txbxContent>{}</w:txbxContent></wps:txbx>", v.join(""))
        };
        let body = format!("<wps:bodyPr rot=\"0\" vert=\"horz\" wrap=\"square\" lIns=\"91440\" tIns=\"45720\" rIns=\"91440\" bIns=\"45720\" anchor=\"{}\" anchorCtr=\"0\">{}</wps:bodyPr>", if f.kind == ShapeKind::TextBox { "t" } else { "ctr" }, if f.kind == ShapeKind::TextBox { format!("<a:spAutoFit/>{}", ooxml::grows_mark()) } else { "<a:noAutofit/>".into() });
        let (fitting, behind) = if f.kind == ShapeKind::TextBox { ("<wp:wrapSquare wrapText=\"bothSides\"/>", 0) } else { ("<wp:wrapNone/>", 0) };
        let name = match f.kind {
            ShapeKind::TextBox => ooxml::word("Cuadro de texto"),
            ShapeKind::Line => ooxml::word("Línea"),
            _ => ooxml::word("Forma"),
        };
        let xml = format!(
            "<w:drawing xmlns:wp=\"{WP}\" xmlns:a=\"{A}\" xmlns:wps=\"{WPS}\"><wp:anchor distT=\"0\" distB=\"0\" distL=\"114300\" distR=\"114300\" simplePos=\"0\" relativeHeight=\"{}\" behindDoc=\"{behind}\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><wp:simplePos x=\"0\" y=\"0\"/><wp:positionH relativeFrom=\"{rel_x}\"><wp:posOffset>{pos_x}</wp:posOffset></wp:positionH><wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>{pos_y}</wp:posOffset></wp:positionV><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/>{fitting}<wp:docPr id=\"{n}\" name=\"{name} {n}\"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri=\"{WPS}\"><wps:wsp>{}<wps:spPr><a:xfrm{flip}><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"{geo}\"><a:avLst/></a:prstGeom>{fill}{ln}</wps:spPr>{paragraphs}{body}</wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing>",
            251_658_240 + n,
            match f.kind {
                ShapeKind::Line => "<wps:cNvCnPr/>",
                ShapeKind::TextBox => "<wps:cNvSpPr txBox=\"1\"/>",
                _ => "<wps:cNvSpPr/>",
            },
            cx = emu(w),
            cy = emu(h),
            rel_x = if f.x.is_some() { self.placed_from(sel.1.p) } else { "column" },
            pos_x = emu(f.x.unwrap_or(0.).clamp(-2000., 4000.)),
            pos_y = emu(f.y.clamp(-4000., 4000.)),
        );
        let xml = self.as_usual(xml);
        self.insert_drawing(sel, &xml)
    }
    /// Puts what was drawn by hand over the text: a line whose box begins at `x` from the edge of the page, or of its cell,
    /// and at `y` from the top of the paragraph.
    pub fn insert_ink(&mut self, sel: Selection, s: &ooxml::ink::Stroke, x: f32, y: f32) -> R<Selection> {
        let s = s.sound().ok_or("no hay nada dibujado")?;
        let [_, _, w, h] = s.bbox();
        let (n, edge) = (self.max_docpr() + 1, emu(s.width / 2.));
        let xml = format!(
            "<w:drawing xmlns:wp=\"{WP}\" xmlns:a=\"{A}\" xmlns:wps=\"{WPS}\"><wp:anchor distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\" simplePos=\"0\" relativeHeight=\"{}\" behindDoc=\"0\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><wp:simplePos x=\"0\" y=\"0\"/><wp:positionH relativeFrom=\"{}\"><wp:posOffset>{}</wp:posOffset></wp:positionH><wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>{}</wp:posOffset></wp:positionV><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"{edge}\" t=\"{edge}\" r=\"{edge}\" b=\"{edge}\"/><wp:wrapNone/><wp:docPr id=\"{n}\" name=\"{} {n}\"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri=\"{WPS}\"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm>{}<a:noFill/>{}</wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing>",
            251_658_240 + n,
            self.placed_from(sel.1.p),
            emu(x.clamp(-2000., 4000.)),
            emu(y.clamp(-4000., 4000.)),
            ooxml::word("Línea a mano alzada"),
            s.geometry(),
            s.line("a"),
            cx = emu(w),
            cy = emu(h),
        );
        self.insert_drawing(sel, &xml)
    }
    /// Room for something put in the line, in points: that of the text there, of its column or cell if it is in one.
    pub fn room_in_line(&self, at: TextPos) -> [f32; 2] {
        [self.text_width(at.p).max(36.), 600.]
    }
    /// Puts a drawing (`a:graphic`) in the line. Its pictures, each with its extension and type,
    /// are named in it with `names` and their number.
    pub fn insert_graphic(&mut self, sel: Selection, g: &NewGraphic) -> R<Selection> {
        let part = self.part_at(sel.1.p);
        let dir = part.rsplit_once('/').map_or("word", |d| d.0).to_string();
        self.q.refresh();
        let mut graphic = g.graphic.to_string();
        // From the last one: the name of the first starts that of the tenth.
        for (i, (data, ext, kind)) in g.pictures.iter().enumerate().rev() {
            let n = (1..).find(|n| !self.q.exists(&format!("{dir}/media/imagen{n}.{ext}"))).unwrap_or(1);
            let rel = ooxml::parts::add_part(&mut self.q, &part, &format!("{dir}/media/imagen{n}.{ext}"), data.clone(), "image", kind).map_err(err)?;
            graphic = graphic.replace(&format!("r:embed=\"{}{i}\"", g.names), &format!("r:embed=\"{rel}\""));
        }
        for (i, (xml, book)) in g.charts.iter().enumerate().rev() {
            let rel = self.put_carried(&part, xml, book)?.ok_or("ese tipo de gráfico no puede ir dentro de un grupo")?;
            graphic = graphic.replace(&format!("r:id=\"{}{i}\"", g.names), &format!("r:id=\"{rel}\""));
        }
        let n = self.max_docpr() + 1;
        let name = if g.name.is_empty() { format!("Dibujo {n}") } else { g.name.to_string() };
        let xml = format!(
            "<w:drawing xmlns:wp=\"{WP}\" xmlns:a=\"{A}\" xmlns:wps=\"{WPS}\" xmlns:wpg=\"http://schemas.microsoft.com/office/word/2010/wordprocessingGroup\" xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{}\" cy=\"{}\"/><wp:docPr id=\"{n}\" name=\"{}\"{}/>{graphic}</wp:inline></w:drawing>",
            g.size.0.max(0),
            g.size.1.max(0),
            ooxml::tree::escape(&name),
            g.description.map_or(String::new(), |d| format!(" descr=\"{}\"", ooxml::tree::escape(d))),
        );
        self.insert_drawing(sel, &xml)
    }
    /// Writes a drawing at the cursor, in a run of its own.
    pub(super) fn insert_drawing(&mut self, sel: Selection, xml: &str) -> R<Selection> {
        let sel = self.out_of_cap(sel);
        let xml = xml.to_string();
        self.step(sel, false, |e| {
            let a = e.delete_before(sel)?;
            e.reread()?;
            let f = e.fonts(a.p);
            let (pp, i, mut x) = e.place(a.p)?;
            // A marker is written and replaced with the drawing.
            let at = e.insert_mark(&mut x, &f, a.i);
            let mut tab = None;
            let old_ids: HashSet<u32> = f.iter().map(|y| y.id).collect();
            x.walk(&mut |y| {
                if y.is("tab") && !old_ids.contains(&y.id) && y.id != 0 && tab.is_none_or(|t| y.id > t) {
                    tab = Some(y.id)
                }
            });
            let d = e.xml(&xml);
            let t = tab.and_then(|t| x.find_mut(t)).ok_or("no se puede poner aquí")?;
            *t = d;
            e.set_paragraph(pp, i, x);
            let s = TextPos { p: a.p, i: at + 1 };
            Ok((s, s))
        })
    }

    /// What will have to be laid out again, without taking it.
    pub fn pending_change(&self) -> Change {
        self.change
    }
    /// Paragraph (of the tree) that contains an element.
    pub(super) fn paragraph_of(&self, id: u32) -> Option<u32> {
        let root = self.root(id);
        let c = root.path(id)?;
        let k = (0..c.len()).rev().find(|k| root.at_path(&c[..*k]).is_some_and(|x| x.is("p")))?;
        root.at_path(&c[..k]).map(|p| p.id)
    }
    /// Removes the drawing, and its run if it is left empty.
    pub(super) fn take_drawing(x: &mut Elem, id: u32) -> Option<Elem> {
        let c = path(x, id)?;
        let (k, parent) = c.split_last()?;
        let r = x.at_path_mut(parent)?;
        let d = match r.children.remove(*k) {
            Child::E(d) => d,
            _ => return None,
        };
        if x.at_path(parent).is_some_and(stub) {
            if let Some((j, grandparent)) = parent.split_last() {
                if let Some(a) = x.at_path_mut(grandparent) {
                    a.children.remove(*j);
                }
            }
        }
        Some(d)
    }
    pub fn delete_object(&mut self, sel: Selection, id: u32) -> R<Selection> {
        if self.drawing(id).is_none() {
            return Err("ese objeto no se puede borrar aquí".into());
        }
        let p = self.paragraph_of(id).ok_or("no se encuentra el párrafo del objeto")?;
        if self.doc.track_changes {
            return self.delete_drawing_tracked(sel, id, p);
        }
        self.step(sel, false, |e| {
            e.hand_over(id)?;
            let (pp, i, mut x) = e.place(p)?;
            open_alternate(&mut x, id);
            Self::take_drawing(&mut x, id).ok_or("no se encuentra el objeto")?;
            e.set_paragraph(pp, i, x);
            e.near(sel.1, None)
        })
    }
    /// Moves an inline object to another place in the text.
    pub fn move_inline(&mut self, sel: Selection, id: u32, target: TextPos) -> R<Selection> {
        if self.object_info(id).is_none_or(|i| i.wrapper != Wrapper::Inline) {
            return Err("solo se llevan así los objetos en línea".into());
        }
        let p = self.paragraph_of(id).ok_or("no se encuentra el párrafo del objeto")?;
        if self.doc.track_changes {
            return self.move_drawing_tracked(sel, id, p, target, |_, _| Ok(()));
        }
        let f = self.fonts(p);
        let old = runs(&f).find(|(_, y)| y.id == id).map(|x| x.0);
        self.step(sel, false, |e| {
            let (pp, i, mut x) = e.place(p)?;
            open_alternate(&mut x, id);
            let mut d = Self::take_drawing(&mut x, id).ok_or("no se encuentra el objeto")?;
            e.take_along(&mut d, p, target.p)?;
            e.set_paragraph(pp, i, x);
            e.reread()?;
            // What comes after the old place, in the same paragraph, has shifted by one.
            let a = match old {
                Some(v) if target.p == p && target.i > v => TextPos { p, i: target.i - 1 },
                _ => target,
            };
            let f = e.fonts(a.p);
            let (pp, i, mut x) = e.place(a.p)?;
            let at = e.insert_mark(&mut x, &f, a.i);
            let old_ids: HashSet<u32> = f.iter().map(|y| y.id).collect();
            let mut tab = None;
            x.walk(&mut |y| {
                if y.is("tab") && !old_ids.contains(&y.id) && y.id != 0 && tab.is_none_or(|t| y.id > t) {
                    tab = Some(y.id)
                }
            });
            let t = tab.and_then(|t| x.find_mut(t)).ok_or("no se puede poner aquí")?;
            *t = d;
            e.set_paragraph(pp, i, x);
            let s = TextPos { p: a.p, i: at + 1 };
            Ok((s, s))
        })
    }
    /// Bytes of an image and its extension.
    pub fn image_data(&mut self, id: u32) -> Option<(Vec<u8>, String)> {
        let d = self.drawing(id)?;
        let m = frame(&d)?;
        let b = figure(m)?.child("blipFill")?.child("blip")?;
        let rel = b.attr("embed")?;
        let part = match self.part_of_id(id) {
            Some(i) => self.others[i].name.clone(),
            None => self.part.clone(),
        };
        let r = self.q.relationships(&part).remove(&rel).filter(|r| !r.external)?;
        let ext = r.target.rsplit('.').next().unwrap_or("png").to_lowercase();
        Some((self.q.part(&r.target).ok()?, ext))
    }
    /// Text of a shape or a text box, with one paragraph per line.
    pub fn shape_text(&self, id: u32) -> Option<String> {
        let d = self.drawing(self.text_owner(id))?;
        let f = figure(frame(&d)?)?;
        let c = f.child("txbx")?.child("txbxContent")?;
        let mut v = vec![];
        for p in c.elems().filter(|x| x.is("p")) {
            let mut s = String::new();
            p.walk(&mut |x| {
                if x.is("t") {
                    s.push_str(&x.text());
                }
            });
            // One that is struck out whole is no longer a line of it.
            if s.is_empty() && crate::compare::resolve::mark_change(p).is_some_and(crate::compare::resolve::deletes) {
                continue;
            }
            v.push(s);
        }
        Some(v.join("\n"))
    }
    /// Changes the text of a shape, keeping the format of the first paragraph and of its first run.
    pub fn set_shape_text(&mut self, sel: Selection, id: u32, text: &str) -> R<Selection> {
        let t: String = text.chars().filter(|c| *c == '\n' || !c.is_control()).take(5000).collect();
        let id = self.text_owner(id);
        if self.doc.track_changes && self.shape_text(id).as_ref() == Some(&t) {
            return Ok(sel);
        }
        let mut recorded = false;
        let said = self.unrecorded;
        let r = self.with_drawing(sel, id, |e, d| {
            let c = e.text_box(Self::own_shape(d)?)?;
            let ppr = c.elems().find(|x| x.is("p")).and_then(|p| p.child("pPr")).cloned();
            let rpr = c.elems().find(|x| x.is("p")).and_then(|p| p.elems().find(|r| r.is("r"))).and_then(|r| r.child("rPr")).cloned();
            // With what is not on the page, there is nothing to strike out.
            recorded = e.doc.track_changes && c.elems().all(|x| x.is("p") && e.order.contains_key(&x.id));
            if !recorded {
                c.children.retain(|h| !matches!(h, Child::E(y) if y.is("p")));
            }
            let mut new = vec![];
            for l in t.split('\n') {
                let mut p = e.e("p", &[]);
                if let Some(x) = &ppr {
                    p.children.push(Child::E(e.tree.copy(x)));
                }
                if !l.is_empty() {
                    let mut r = e.e("r", &[]);
                    if let Some(x) = &rpr {
                        r.children.push(Child::E(e.tree.copy(x)));
                    }
                    let mut w = e.e("t", &[]);
                    w.set_attr("xml:space", "preserve");
                    w.set_text(l);
                    r.children.push(Child::E(w));
                    p.children.push(Child::E(r));
                }
                new.push(Child::E(p));
            }
            if recorded {
                e.put_in_cell(c, new);
            } else {
                c.children.append(&mut new);
            }
            Ok(())
        });
        if recorded && r.is_ok() {
            self.unrecorded = said;
        }
        r
    }
}
