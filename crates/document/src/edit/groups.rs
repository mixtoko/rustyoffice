//! Shapes and pictures put together in a group (`wpg:wgp`), and taken apart again.
use super::objects::{emu, figure, frame, frame_mut, from_emu, ANCHOR_ORDER, WP};
use super::*;

const WPG: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
/// More than anybody chooses by hand.
const MAX_OBJECTS: usize = 200;

fn is_group(f: &Elem) -> bool {
    f.is("wgp") || f.is("grpSp")
}
/// The namespaces declared from an element down to the one with an identifier.
pub(super) fn namespaces(from: &Elem, id: u32) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = vec![];
    let mut at = Some(from);
    for k in std::iter::once(None).chain(from.path(id).unwrap_or_default().into_iter().map(Some)) {
        if let Some(k) = k {
            at = at.and_then(|e| e.children.get(k)).and_then(|h| if let Child::E(x) = h { Some(x) } else { None });
        }
        for (k, uri) in at.into_iter().flat_map(|e| e.list()).filter(|a| a.0.starts_with("xmlns")) {
            v.retain(|x| x.0 != k);
            v.push((k.into(), uri.into()));
        }
    }
    v
}
fn declare(e: &mut Elem, v: &[(String, String)]) {
    // The closest one counts.
    for (k, uri) in v.iter().rev() {
        if !e.list().iter().any(|a| a.0 == k) {
            e.set_attr(k, uri);
        }
    }
}
fn properties(f: &Elem) -> Option<&Elem> {
    f.elems().find(|x| x.is("spPr") || x.is("grpSpPr"))
}
fn properties_mut(f: &mut Elem) -> Option<&mut Elem> {
    f.elems_mut().find(|x| x.is("spPr") || x.is("grpSpPr"))
}
/// `a:off`, `a:ext`, `a:chOff` and `a:chExt` of a figure, in points.
type Transform = [(f32, f32); 4];
fn transform(f: &Elem) -> Option<Transform> {
    let x = properties(f)?.child("xfrm")?;
    let two = |k: &str, a: &str, b: &str| x.child(k).map(|e| (from_emu(e, a), from_emu(e, b)));
    let ext = two("ext", "cx", "cy")?;
    Some([two("off", "x", "y").unwrap_or_default(), ext, two("chOff", "x", "y").unwrap_or_default(), two("chExt", "cx", "cy").unwrap_or(ext)])
}
/// The name and number of a figure inside a group: `cNvPr`, which pictures keep one level down.
fn own_name(f: &Elem) -> Option<&Elem> {
    f.child("cNvPr").or_else(|| f.child("nvPicPr")?.child("cNvPr"))
}

impl Editor {
    /// Places a figure: its corner and its size. What a group had inside is seen at the new size.
    fn set_transform(&mut self, f: &mut Elem, bbox: [f32; 4]) -> R<()> {
        let group = is_group(f);
        let before = transform(f);
        let sp = properties_mut(f).ok_or("dibujo no válido")?;
        let a = sp.elems().find(|x| ["xfrm", "prstGeom", "custGeom"].contains(&x.local())).map_or("a".to_string(), |x| x.prefix().to_string());
        if sp.child("xfrm").is_none() {
            let x = self.tree.from_text(&format!("<{a}:xfrm xmlns:{a}=\"{A}\"/>"));
            sp.children.insert(0, Child::E(x));
        }
        let x = sp.child_mut("xfrm").ok_or("dibujo no válido")?;
        let mut put = |name: &str, (ka, kb): (&str, &str), v: (f32, f32)| {
            let mut e = match x.child(name) {
                Some(e) => e.clone(),
                None => Elem::new(self.tree.new_id(), &format!("{a}:{name}")),
            };
            e.set_attr(ka, &emu(v.0));
            e.set_attr(kb, &emu(v.1));
            x.remove(name);
            insert(x, e, &["off", "ext", "chOff", "chExt"]);
        };
        put("off", ("x", "y"), (bbox[0], bbox[1]));
        put("ext", ("cx", "cy"), (bbox[2], bbox[3]));
        if group {
            let [_, _, off, ext] = before.unwrap_or([(0., 0.), (bbox[2], bbox[3]), (0., 0.), (bbox[2], bbox[3])]);
            put("chOff", ("x", "y"), off);
            put("chExt", ("cx", "cy"), ext);
        }
        Ok(())
    }
    /// The run a drawing goes in, at the start of a paragraph.
    fn put_drawings(&mut self, target: u32, v: Vec<Elem>) -> R<()> {
        let (p, i, mut x) = self.place(target)?;
        let k = after_ppr(&x);
        let mut runs = vec![];
        for d in v {
            let mut r = self.e("r", &[]);
            r.children.push(Child::E(d));
            runs.push(r);
        }
        if self.doc.track_changes {
            runs = vec![self.as_inserted(runs)];
        }
        x.children.splice(k..k, runs.into_iter().map(Child::E));
        self.set_paragraph(p, i, x);
        Ok(())
    }

    /// Whether an object is a group.
    pub fn is_group(&self, id: u32) -> bool {
        self.root(id).find(id).filter(|e| e.is("drawing")).and_then(frame).and_then(figure).is_some_and(|f| f.is("wgp"))
    }
    /// Puts floating shapes and pictures in a group. Each one comes with its box on the page, the
    /// lowest first; the group hangs from paragraph `target`, whose top is at `top`.
    /// Gives back the group too.
    pub fn group_objects(&mut self, sel: Selection, items: &[(u32, [f32; 4])], target: u32, top: f32) -> R<(Selection, u32)> {
        if items.len() < 2 || items.len() > MAX_OBJECTS {
            return Err("elige varios objetos con Mayús y un clic en cada uno".into());
        }
        if items.iter().any(|x| x.1.iter().any(|v| !v.is_finite())) {
            return Err("dibujo no válido".into());
        }
        for (id, _) in items {
            let d = self.root(*id).find(*id).filter(|e| e.is("drawing")).ok_or("ese objeto no se puede cambiar aquí")?;
            let m = frame(d).ok_or("dibujo no válido")?;
            if !m.is("anchor") {
                return Err("los objetos en línea con el texto no se agrupan: elige antes otro ajuste".into());
            }
            if !figure(m).is_some_and(|f| f.is("wsp") || f.is("pic") || f.is("wgp")) {
                return Err("solo se agrupan formas e imágenes".into());
            }
            if self.part_of_id(*id) != self.part_of_id(target) {
                return Err("los objetos tienen que estar en el mismo texto".into());
            }
        }
        let least = |k: usize| items.iter().map(|x| x.1[k]).fold(f32::MAX, f32::min);
        let most = |k: usize| items.iter().map(|x| x.1[k] + x.1[k + 2]).fold(f32::MIN, f32::max);
        let (x, y) = (least(0), least(1));
        let (w, h) = ((most(0) - x).clamp(1., 4000.), (most(1) - y).clamp(1., 4000.));
        let n = self.max_docpr() + 1;
        let mut new = 0;
        let s = self.step(sel, false, |e| {
            let mut figures = vec![];
            let mut anchor = None;
            for (id, b) in items {
                let p = e.paragraph_of(*id).ok_or("no se encuentra el párrafo del objeto")?;
                let (pp, i, mut xp) = e.place(p)?;
                // What declares them may go away on keeping only one of two versions.
                let ns = namespaces(&xp, *id);
                open_alternate(&mut xp, *id);
                let m = xp.find(*id).and_then(frame).ok_or("dibujo no válido")?;
                let f = figure(m).ok_or("dibujo no válido")?;
                let ns = [ns, namespaces(m, f.id)].concat();
                if anchor.is_none() {
                    let mut a = m.childless();
                    declare(&mut a, &ns);
                    a.children = m.children.iter().filter(|h| matches!(h, Child::E(x) if x.local().starts_with("wrap"))).cloned().collect();
                    anchor = Some(a);
                }
                let doc_pr = m.child("docPr").cloned();
                let mut f = f.clone();
                declare(&mut f, &ns);
                e.set_transform(&mut f, [b[0] - x, b[1] - y, b[2], b[3]])?;
                e.inside_group(&mut f, doc_pr.as_ref());
                figures.push(Child::E(f));
                e.out_of_its_place(p, &mut xp, *id)?;
                e.set_paragraph(pp, i, xp);
            }
            let mut anchor = anchor.ok_or("dibujo no válido")?;
            let pre = anchor.prefix().to_string();
            let (cx, cy, across) = (emu(w), emu(h), e.placed_from(target));
            let called = ooxml::word("Grupo");
            let mut d = e.xml(&format!(
                "<w:drawing><{pre}:anchor xmlns:{pre}=\"{WP}\"><{pre}:simplePos x=\"0\" y=\"0\"/><{pre}:positionH relativeFrom=\"{across}\"><{pre}:posOffset>{}</{pre}:posOffset></{pre}:positionH><{pre}:positionV relativeFrom=\"paragraph\"><{pre}:posOffset>{}</{pre}:posOffset></{pre}:positionV><{pre}:extent cx=\"{cx}\" cy=\"{cy}\"/><{pre}:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/><{pre}:docPr id=\"{n}\" name=\"{called} {n}\"/><{pre}:cNvGraphicFramePr/><a:graphic xmlns:a=\"{A}\"><a:graphicData uri=\"{WPG}\"><wpg:wgp xmlns:wpg=\"{WPG}\"><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm></wpg:grpSpPr></wpg:wgp></a:graphicData></a:graphic></{pre}:anchor></w:drawing>",
                emu(x.clamp(-2000., 4000.)),
                emu((y - top).clamp(-4000., 4000.)),
            ));
            let a = frame_mut(&mut d).ok_or("dibujo no válido")?;
            for h in a.elems() {
                insert(&mut anchor, h.clone(), ANCHOR_ORDER);
            }
            let g = anchor.child_mut("graphic").and_then(|g| g.child_mut("graphicData")).and_then(|g| g.child_mut("wgp")).ok_or("dibujo no válido")?;
            g.children.extend(figures);
            d.children = vec![Child::E(anchor)];
            new = d.id;
            e.put_drawings(target, vec![d])?;
            e.near(sel.1, None)
        })?;
        Ok((s, new))
    }
    /// How a figure is written inside a group: with its name in it.
    fn inside_group(&mut self, f: &mut Elem, doc_pr: Option<&Elem>) {
        let pre = f.prefix().to_string();
        if f.is("wgp") {
            f.name = format!("{pre}:grpSp").into();
        }
        let copied = |to: &mut Elem| {
            for k in ["id", "name", "descr", "title", "hidden"] {
                if let Some(v) = doc_pr.and_then(|d| d.attr(k)) {
                    to.set_attr(k, &v);
                }
            }
        };
        if let Some(c) = f.child_mut("nvPicPr").and_then(|n| n.child_mut("cNvPr")) {
            copied(c);
        } else if !f.is("pic") {
            f.remove("cNvPr");
            let mut c = self.tree.from_text(&format!("<{pre}:cNvPr id=\"0\" name=\"\"/>"));
            copied(&mut c);
            f.children.insert(0, Child::E(c));
        }
    }

    /// Takes a group apart. Its corner is at (`x`, `y`) of the page, and what was in it hangs from
    /// paragraph `target`, whose top is at `top`. Gives back what it held too.
    pub fn ungroup_object(&mut self, sel: Selection, id: u32, (x, y): (f32, f32), target: u32, top: f32) -> R<(Selection, Vec<u32>)> {
        if !self.is_group(id) {
            return Err("eso no es un grupo".into());
        }
        if self.part_of_id(id) != self.part_of_id(target) {
            return Err("los objetos tienen que estar en el mismo texto".into());
        }
        let p = self.paragraph_of(id).ok_or("no se encuentra el párrafo del objeto")?;
        let mut n = self.max_docpr() + 1;
        let mut ids = vec![];
        let s = self.step(sel, false, |e| {
            let (pp, i, mut xp) = e.place(p)?;
            let ns = namespaces(&xp, id);
            open_alternate(&mut xp, id);
            let m = xp.find(id).and_then(frame).ok_or("dibujo no válido")?.clone();
            let g = figure(&m).ok_or("dibujo no válido")?;
            let ns = [ns, namespaces(&m, g.id)].concat();
            let sp = properties(g);
            let turned = |k: &str| sp.and_then(|s| s.child("xfrm")).and_then(|t| t.attr(k)).is_some_and(|v| !matches!(&*v, "0" | "false"));
            if ["rot", "flipH", "flipV"].iter().any(|k| turned(k)) {
                return Err("el grupo está girado: no se puede desagrupar".into());
            }
            let ext = m.child("extent").map_or((1., 1.), |x| (from_emu(x, "cx"), from_emu(x, "cy")));
            let [_, _, off, inner] = transform(g).unwrap_or([(0., 0.), ext, (0., 0.), ext]);
            let k = (if inner.0 > 0. { ext.0 / inner.0 } else { 1. }, if inner.1 > 0. { ext.1 / inner.1 } else { 1. });
            let fill = sp.and_then(|s| s.elems().find(|f| ["solidFill", "gradFill", "pattFill", "noFill"].contains(&f.local()))).cloned();
            let mut drawings = vec![];
            for f in g.elems().filter(|f| !matches!(f.local(), "cNvPr" | "cNvGrpSpPr" | "grpSpPr" | "extLst")) {
                if !(f.is("wsp") || f.is("pic") || f.is("grpSp")) {
                    return Err("el grupo tiene dentro algo que no se puede sacar".into());
                }
                let [at, size, ..] = transform(f).ok_or("dibujo no válido")?;
                let mut f = f.clone();
                declare(&mut f, &ns);
                let (w, h) = ((size.0 * k.0).clamp(0., 4000.), (size.1 * k.1).clamp(0., 4000.));
                e.set_transform(&mut f, [0., 0., w, h])?;
                // The filling of the group was that of what says so.
                if let Some(s) = properties_mut(&mut f).filter(|s| s.child("grpFill").is_some()) {
                    let j = s.children.iter().position(|h| matches!(h, Child::E(x) if x.is("grpFill"))).unwrap_or(0);
                    match &fill {
                        Some(c) => s.children[j] = Child::E(e.tree.copy(c)),
                        None => {
                            s.children.remove(j);
                        }
                    }
                }
                let name = own_name(&f).cloned();
                if !f.is("pic") {
                    f.remove("cNvPr");
                }
                let uri = match f.local() {
                    "pic" => "http://schemas.openxmlformats.org/drawingml/2006/picture",
                    "wsp" => "http://schemas.microsoft.com/office/word/2010/wordprocessingShape",
                    _ => {
                        f.name = format!("{}:wgp", f.prefix()).into();
                        WPG
                    }
                };
                let across = e.placed_from(target);
                drawings.push(e.floating(&m, &ns, f, name.as_ref(), n, uri, across, [x + (at.0 - off.0) * k.0, y + (at.1 - off.1) * k.1 - top, w, h]));
                n += 1;
            }
            if drawings.is_empty() {
                return Err("el grupo está vacío".into());
            }
            ids = drawings.iter().map(|d| d.id).collect();
            e.out_of_its_place(p, &mut xp, id)?;
            e.set_paragraph(pp, i, xp);
            e.put_drawings(target, drawings)?;
            e.near(sel.1, None)
        })?;
        Ok((s, ids))
    }
    /// A drawing with a figure alone, wrapped like the group it was in.
    #[allow(clippy::too_many_arguments)]
    fn floating(&mut self, group: &Elem, ns: &[(String, String)], f: Elem, name: Option<&Elem>, n: u32, uri: &str, across: &str, [x, y, w, h]: [f32; 4]) -> Elem {
        let pre = group.prefix().to_string();
        let mut anchor = if group.is("anchor") {
            let mut a = group.childless();
            a.children = group.children.iter().filter(|h| matches!(h, Child::E(x) if x.local().starts_with("wrap"))).cloned().collect();
            self.tree.copy(&a)
        } else {
            self.tree.from_text(&format!("<{pre}:anchor distT=\"0\" distB=\"0\" distL=\"114300\" distR=\"114300\" simplePos=\"0\" relativeHeight=\"{}\" behindDoc=\"0\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><{pre}:wrapNone/></{pre}:anchor>", 251_658_240 + n))
        };
        declare(&mut anchor, ns);
        let called = ooxml::word("Objeto");
        let mut d = self.xml(&format!(
            "<w:drawing><{pre}:anchor xmlns:{pre}=\"{WP}\"><{pre}:simplePos x=\"0\" y=\"0\"/><{pre}:positionH relativeFrom=\"{across}\"><{pre}:posOffset>{}</{pre}:posOffset></{pre}:positionH><{pre}:positionV relativeFrom=\"paragraph\"><{pre}:posOffset>{}</{pre}:posOffset></{pre}:positionV><{pre}:extent cx=\"{}\" cy=\"{}\"/><{pre}:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/><{pre}:docPr id=\"{n}\" name=\"{called} {n}\"/><{pre}:cNvGraphicFramePr/><a:graphic xmlns:a=\"{A}\"><a:graphicData uri=\"{uri}\"/></a:graphic></{pre}:anchor></w:drawing>",
            emu(x.clamp(-2000., 4000.)),
            emu(y.clamp(-4000., 4000.)),
            emu(w),
            emu(h),
        ));
        for h in frame(&d).into_iter().flat_map(|a| a.elems()) {
            insert(&mut anchor, h.clone(), ANCHOR_ORDER);
        }
        if let Some(p) = anchor.child_mut("docPr") {
            for k in ["name", "descr", "title"] {
                if let Some(v) = name.and_then(|c| c.attr(k)).filter(|v| !v.is_empty()) {
                    p.set_attr(k, &v);
                }
            }
        }
        if let Some(g) = anchor.child_mut("graphic").and_then(|g| g.child_mut("graphicData")) {
            g.children.push(Child::E(f));
        }
        d.children = vec![Child::E(anchor)];
        super::objects::keep_effect(&mut self.tree, &mut d, None);
        d
    }
}
