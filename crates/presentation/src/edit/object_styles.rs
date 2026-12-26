//! Styles of shapes with a name: a look (fill, line, effects and letters) that is put on some shapes, and that
//! changes them when it changes. PPTX has none: they go in an extension of `p:presentation`, as
//! `odf::slides::object_styles` reads and writes them, each one with a shape that has its look. The shapes
//! say which one is theirs and have all their look written, so that who does not know it sees the same.
use super::arrange::wear;
use super::page::{odf_ext_mut, ODF_URI};
use super::*;
use crate::text_edit::{LETTER_ATTRS, LETTER_PARTS};

const URI: &str = "urn:rustyoffice:styles";
/// The styles of LibreOffice are some thirty.
const MOST: usize = 500;
/// The longest name.
pub const LONGEST: usize = 200;
const FILLS: [&str; 5] = ["noFill", "solidFill", "gradFill", "pattFill", "blipFill"];
/// What is said of the look out of it: the exact hatch, the way a gradient runs and the size of the arrowheads.
const TOLD: [&str; 3] = ["hatch", "gradient", "tips"];

#[derive(Clone, Debug, PartialEq)]
pub struct ObjectStyle {
    pub name: String,
    /// What it does not have, in ODF, is of this one.
    pub parent: Option<String>,
    sample: Elem,
}
fn own_ext(pres: &Elem) -> Option<&Elem> {
    pres.child("extLst")?.elems().find(|e| e.is("ext") && e.attr("uri").as_deref() == Some(URI))?.child("styles")
}
fn told<'a>(s: &'a Elem) -> Option<&'a Elem> {
    let nv = s.elems().find(|e| e.local().starts_with("nv"))?;
    nv.child("nvPr")?.child("extLst")?.elems().find(|e| e.is("ext") && e.attr("uri").as_deref() == Some(ODF_URI))?.child("odf")
}
fn style_of(s: &Elem) -> Option<String> {
    told(s)?.attr("style").filter(|n| !n.is_empty())
}
fn name_style(a: &mut Tree, s: &mut Elem, name: Option<&str>) {
    let pp = s.prefix().to_string();
    match name {
        Some(n) => {
            if let Some(o) = odf_ext_mut(a, s, if pp.is_empty() { "p" } else { &pp }) {
                o.set_attr("style", n);
            }
        }
        None if told(s).is_some() => {
            if let Some(o) = odf_ext_mut(a, s, &pp) {
                o.remove_attr("style");
            }
        }
        None => {}
    }
}
/// The parts of `e` with those names, written.
fn said(e: Option<&Elem>, names: &[&str]) -> String {
    let mut o = String::new();
    e.into_iter().flat_map(|e| e.elems()).filter(|c| names.contains(&c.local())).for_each(|c| c.write(&mut o));
    o
}
fn letters(s: &Elem) -> Option<&Elem> {
    s.child("txBody")?.elems().filter(|p| p.is("p")).find_map(|p| p.elems().find_map(|r| r.child("rPr")).or(p.child("endParaRPr")))
}
/// What the style changes from one look to another, in a shape: only what it had as in the first one.
fn follow(a: &mut Tree, s: &mut Elem, old: &Elem, new: &Elem, pa: &str) {
    let swap = |a: &mut Tree, to: &mut Elem, (old, new): (Option<&Elem>, Option<&Elem>), names: &[&str], order: &[&str]| {
        let (was, will) = (said(old, names), said(new, names));
        if was == will || said(Some(to), names) != was {
            return;
        }
        names.iter().for_each(|k| while to.remove(k) {});
        for e in new.into_iter().flat_map(|e| e.elems()).filter(|c| names.contains(&c.local())) {
            let e = a.copy(e);
            insert(to, e, order);
        }
    };
    let (line, pic) = (s.is("cxnSp"), s.is("pic"));
    // What the style does not say is of the theme, and it has to go with the rest.
    if !pic {
        swap(a, s, (Some(old), Some(new)), &["style"], SP_ORDER);
    }
    let (was, will) = (old.child("spPr"), new.child("spPr"));
    if let Some(sp) = s.child_mut("spPr") {
        if !line && !pic {
            swap(a, sp, (was, will), &FILLS, SPPR_ORDER);
        }
        swap(a, sp, (was, will), &["ln"], SPPR_ORDER);
        swap(a, sp, (was, will), &["effectLst", "effectDag"], SPPR_ORDER);
    }
    for k in TOLD {
        let of = |e: &Elem| told(e).and_then(|t| t.attr(k));
        let (was, will) = (of(old), of(new));
        if was != will && of(s) == was {
            let pp = s.prefix().to_string();
            if let Some(o) = odf_ext_mut(a, s, if pp.is_empty() { "p" } else { &pp }) {
                match &will {
                    Some(v) => o.set_attr(k, v),
                    None => o.remove_attr(k),
                }
            }
        }
    }
    let (Some(was), Some(will)) = (letters(old), letters(new)) else { return };
    let Some(mut tx) = s.child("txBody").cloned() else { return };
    let end = BodyPos { p: text_edit::para_count(&tx).saturating_sub(1), i: usize::MAX };
    text_edit::format_with(a, &mut tx, BodyPos::default(), end, pa, &mut |a, r| {
        for k in LETTER_ATTRS {
            let (was, will) = (was.attr(k), will.attr(k));
            if was != will && r.attr(k) == was {
                match &will {
                    Some(v) => r.set_attr(k, v),
                    None => r.remove_attr(k),
                }
            }
        }
        for k in [&FILLS[..], &["ln"], &["effectLst"], &["highlight"], &["uLn"], &["uFill"], &["latin"], &["ea"], &["cs"], &["sym"]] {
            debug_assert!(k.iter().all(|k| *k == "blipFill" || LETTER_PARTS.contains(k)));
            swap(a, r, (Some(was), Some(will)), k, text_edit::RPR_ORDER);
        }
    });
    *s.child_mut("txBody").expect("it was there") = tx;
}

/// When they are saved in a PPTX.
pub const STYLES_UNSEEN: &str = "los estilos de objeto solo los ve RustyOffice: en otros programas las formas conservan su aspecto, pero no el estilo";

impl Editor {
    /// If there is some style.
    pub fn has_object_styles(&self) -> bool {
        match self.state.doc.as_ref().and_then(|d| d.styles.as_ref()) {
            Some(v) => !v.is_empty(),
            None => own_ext(&self.pres.root).is_some_and(|l| l.child("style").is_some()),
        }
    }
    /// If they were changed since it was opened.
    pub fn changed_object_styles(&self) -> bool {
        self.state.doc.as_ref().is_some_and(|d| d.styles.is_some())
    }
    /// If some shape of the slides has one: LibreOffice puts a good number of them in every file.
    pub fn uses_object_styles(&mut self) -> bool {
        self.has_object_styles() && (0..self.num()).any(|i| {
            let mut found = false;
            if let Ok(x) = self.xml(i) {
                x.0.root.walk(&mut |c| found |= matches!(c.local(), "sp" | "cxnSp" | "pic") && style_of(c).is_some());
            }
            found
        })
    }
    /// The styles there are, in order.
    pub fn object_styles(&self) -> Vec<ObjectStyle> {
        if let Some(v) = self.state.doc.as_ref().and_then(|d| d.styles.as_ref()) {
            return v.to_vec();
        }
        let Some(l) = own_ext(&self.pres.root) else { return vec![] };
        l.elems().filter(|e| e.is("style")).take(MOST).filter_map(|e| {
            let name = e.attr("name").filter(|n| !n.is_empty())?;
            let mut sample = e.child("sp")?.clone();
            sample.declare_from(&self.pres.root, &[P, A]);
            Some(ObjectStyle { parent: e.attr("parent").filter(|p| *p != name), name, sample })
        }).collect()
    }
    /// That of a shape, if there is one of that name.
    pub fn object_style_of(&mut self, i: usize, id: u32) -> Option<String> {
        let (x, _) = self.xml(i).ok()?;
        let s = tree_of(&x.root)?.find(id)?;
        // In an `mc:AlternateContent`, what is seen.
        let s = if s.is("AlternateContent") { s.elems().next()?.elems().next()? } else { s };
        style_of(s)
    }
    /// Puts a style on some shapes; with `None` they have none, and keep their look.
    pub fn put_object_style(&mut self, i: usize, ids: &[u32], name: Option<&str>) -> R<()> {
        let style = match name {
            Some(n) => Some(self.object_styles().into_iter().find(|s| s.name == n).ok_or("ese estilo ya no está")?),
            None => None,
        };
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            for id in ids {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                for s in sites_mut(&mut f) {
                    if !matches!(s.local(), "sp" | "cxnSp" | "pic") {
                        continue;
                    }
                    if let Some(st) = &style {
                        dress(&mut x.0, s, &st.sample, &pa);
                    }
                    name_style(&mut x.0, s, name);
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            Ok(())
        })
    }
    /// Makes a style, or changes the one of that name and all that have it, with the look of a shape, that
    /// is given it too. One undo step.
    pub fn set_object_style(&mut self, name: &str, i: usize, id: u32, look: &Look) -> R<()> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > LONGEST || name.chars().any(char::is_control) {
            return Err("ese nombre no vale para un estilo".into());
        }
        let mut styles = self.object_styles();
        let at = styles.iter().position(|s| s.name == name);
        if at.is_none() && styles.len() >= MOST {
            return Err("no caben más estilos".into());
        }
        let sample = {
            let x = &self.xml(i)?.0;
            let s = tree_of(&x.root).and_then(|t| t.find(id)).ok_or("la forma ya no está")?;
            let s = if s.is("AlternateContent") { s.elems().next().and_then(|c| c.elems().next()).unwrap_or(s) } else { s };
            if !matches!(s.local(), "sp" | "cxnSp") {
                return Err("de esto no se puede sacar un estilo".into());
            }
            if s.child("spPr").is_some_and(|p| p.child("blipFill").is_some()) {
                return Err("un estilo no puede llevar una imagen de relleno".into());
            }
            sample(s, look, &x.root)?
        };
        self.group(|e| {
            let mut changes = vec![];
            match at {
                Some(k) => {
                    let old = std::mem::replace(&mut styles[k].sample, sample.clone());
                    if old != sample {
                        changes.push((name.to_string(), old, sample));
                    }
                }
                None => styles.push(ObjectStyle { name: name.into(), parent: None, sample }),
            }
            // Those that come from it, each one once.
            let mut k = 0;
            while k < changes.len() {
                let (of, old, new) = changes[k].clone();
                for s in styles.iter_mut().filter(|s| s.parent.as_deref() == Some(&of)) {
                    if changes.iter().any(|c| c.0 == s.name) {
                        continue;
                    }
                    let mut t = Tree::read(EMPTY.as_bytes()).map_err(|_| "no se puede")?;
                    let was = s.sample.clone();
                    let mut now = was.clone();
                    follow(&mut t, &mut now, &old, &new, "a");
                    if now != was {
                        s.sample = now.clone();
                        changes.push((s.name.clone(), was, now));
                    }
                }
                k += 1;
            }
            if !changes.is_empty() {
                e.follow_styles(&changes)?;
            }
            e.change_doc(|d| d.styles = Some(Arc::new(styles)))?;
            e.put_object_style(i, &[id], Some(name))
        })
    }
    /// Takes it away: the shapes keep their look, and the styles that come from it, that of its own.
    pub fn remove_object_style(&mut self, name: &str) -> R<()> {
        let mut styles = self.object_styles();
        let k = styles.iter().position(|s| s.name == name).ok_or("ese estilo ya no está")?;
        let parent = styles.remove(k).parent;
        for s in styles.iter_mut().filter(|s| s.parent.as_deref() == Some(name)) {
            s.parent = parent.clone().filter(|p| *p != s.name);
        }
        self.group(|e| {
            e.with_style(&|n| n == name, &mut |a, s, _| name_style(a, s, None))?;
            e.change_doc(|d| d.styles = Some(Arc::new(styles)))
        })
    }
    fn follow_styles(&mut self, changes: &[(String, Elem, Elem)]) -> R<()> {
        self.with_style(&|n| changes.iter().any(|c| c.0 == n), &mut |a, s, pa| {
            let Some(c) = style_of(s).and_then(|n| changes.iter().find(|c| c.0 == n)) else { return };
            follow(a, s, &c.1, &c.2, pa);
        })
    }
    /// All the shapes with some styles, in the slides and in the masters.
    fn with_style(&mut self, which: &dyn Fn(&str) -> bool, f: &mut dyn FnMut(&mut Tree, &mut Elem, &str)) -> R<()> {
        self.ensure_masters();
        let behind = (0..self.masters().len()).filter(|k| self.masters()[*k].class != master::Class::Theme).map(|k| MASTER + k);
        let all: Vec<usize> = (0..self.num()).chain(behind).collect();
        for i in all {
            let mut ids = vec![];
            // A damaged slide has none.
            let Ok(x) = self.xml(i) else { continue };
            x.0.root.walk(&mut |c| {
                if matches!(c.local(), "sp" | "cxnSp" | "pic") && style_of(c).is_some_and(|n| which(&n)) {
                    ids.push(c.id);
                }
            });
            if ids.is_empty() {
                continue;
            }
            self.make(None, |e| {
                let x = e.touch(i)?;
                let pa = prefix(&mut x.0.root, A, "a");
                for id in ids {
                    let Some(mut s) = x.0.root.find(id).cloned() else { continue };
                    f(&mut x.0, &mut s, &pa);
                    if let Some(to) = x.0.root.find_mut(id) {
                        *to = s;
                    }
                }
                Ok(())
            })?;
        }
        Ok(())
    }
    /// The extension with them, if they changed.
    pub(super) fn write_object_styles(&self, pres: &mut Tree, n: &dyn Fn(&str) -> String) {
        let Some(v) = self.state.doc.as_ref().and_then(|d| d.styles.as_ref()) else { return };
        if let Some(l) = pres.root.child_mut("extLst") {
            l.children.retain(|h| !matches!(h, Child::E(e) if e.is("ext") && e.attr("uri").as_deref() == Some(URI)));
        }
        if v.is_empty() {
            return;
        }
        let mut o = format!("<{} uri=\"{URI}\"><ro:styles xmlns:ro=\"{URI}\">", n("ext"));
        for s in v.iter() {
            let parent = s.parent.as_ref().map_or(String::new(), |p| format!(" parent=\"{}\"", ooxml::tree::escape(p)));
            o += &format!("<ro:style name=\"{}\"{parent}>", ooxml::tree::escape(&s.name));
            s.sample.write(&mut o);
            o += "</ro:style>";
        }
        o += &format!("</ro:styles></{}>", n("ext"));
        let e = pres.from_text(&o);
        page::ext_list(pres).children.push(Child::E(e));
    }
}
const EMPTY: &str = "<p:sp xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><p:nvSpPr><p:cNvPr id=\"2\" name=\"\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"720000\" cy=\"720000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr/><a:t>a</a:t></a:r></a:p></p:txBody></p:sp>";
/// The shape that has the look of a style, from another one.
fn sample(s: &Elem, look: &Look, root: &Elem) -> R<Elem> {
    let mut t = Tree::read(EMPTY.as_bytes()).map_err(|_| "no se puede")?;
    let mut o = t.root.clone();
    // The alignment of its lines is not of the style.
    wear(&mut t, &mut o, &look.without_lines(), "a");
    tell(&mut t, &mut o, s);
    o.declare_from(root, &[]);
    Ok(o)
}
fn tell(a: &mut Tree, to: &mut Elem, from: &Elem) {
    let v: Vec<_> = TOLD.iter().map(|k| (*k, told(from).and_then(|t| t.attr(k)))).collect();
    if told(to).is_none() && v.iter().all(|x| x.1.is_none()) {
        return;
    }
    let pp = to.prefix().to_string();
    if let Some(o) = odf_ext_mut(a, to, if pp.is_empty() { "p" } else { &pp }) {
        for (k, v) in v {
            match v {
                Some(v) => o.set_attr(k, &v),
                None => o.remove_attr(k),
            }
        }
    }
}
/// Puts the look of a style on a shape. A picture of the style as a fill stays where it is.
fn dress(a: &mut Tree, s: &mut Elem, sample: &Elem, pa: &str) {
    let kept = sample.child("spPr").filter(|p| p.child("blipFill").is_some()).and_then(|_| s.child("spPr")).map(|p| p.elems().filter(|c| FILLS.contains(&c.local())).cloned().collect::<Vec<_>>());
    wear(a, s, &arrange::look_of(sample, Some((0, BodyPos::default())), true), pa);
    tell(a, s, sample);
    if let (Some(v), Some(p)) = (kept, s.child_mut("spPr")) {
        FILLS.iter().for_each(|k| while p.remove(k) {});
        v.into_iter().for_each(|c| insert(p, c, SPPR_ORDER));
    }
}

#[cfg(test)]
#[path = "object_styles_tests.rs"]
mod tests;
