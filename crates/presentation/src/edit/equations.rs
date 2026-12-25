//! The equations of a slide: finding them, putting and changing them, and how they are kept.
//!
//! PowerPoint writes a shape with equations twice (`mc:AlternateContent`): as it is, and as a picture for who
//! does not know them. On reading, only the shape is left in the slide, so that everything treats it as any
//! other. On saving, the pair goes back as it came if the shape is the same; if not, with a new picture.
use super::*;
use document::equations::{omml, Equation, Row};
use ooxml::math_run::{self, MARK, SPACE_A14};
use std::sync::Mutex;

/// Pixels per point of the picture, and the most on a side.
const DETAIL: f32 = 3.;
const MAX_SIDE: f32 = 2000.;

/// The shapes as they came, by the number of what is in their place.
pub(super) type Originals = Arc<std::collections::HashMap<u32, Elem>>;

/// The picture of a shape with equations, and where it goes on the slide.
#[derive(Clone)]
pub(super) struct Picture {
    /// The shape and the masters it was made from.
    of: (String, u64, String),
    bbox: [f32; 4],
    png: Arc<Vec<u8>>,
}
/// Those already made, by the part and the number of the shape: they are for the next save too, and for the
/// one in another thread.
pub(super) type Pictures = Arc<Mutex<std::collections::HashMap<(String, u32), Picture>>>;

/// Takes out of their pairs the shapes in `e`, also those in groups.
fn unwrap(e: &mut Elem) {
    if let Some(s) = math_run::unwrapped(e) {
        *e = s;
    } else if e.is("grpSp") {
        e.elems_mut().for_each(unwrap);
    }
}
/// The same in a whole slide. Returns the shapes with equations as they were.
pub(super) fn straighten(sld: &mut Elem) -> Option<Originals> {
    let t = sld.child_mut("cSld")?.child_mut("spTree")?;
    let mut o = std::collections::HashMap::new();
    for e in t.elems_mut().filter(|e| math_run::inside(e)) {
        let mut s = e.clone();
        unwrap(&mut s);
        // What could not be taken out is as any other pair.
        if !s.is("AlternateContent") {
            o.insert(e.id, std::mem::replace(e, s));
        }
    }
    (!o.is_empty()).then(|| Arc::new(o))
}

/// An equation of a paragraph, by its place.
fn find(tx: &Elem, at: BodyPos) -> Option<&Elem> {
    let p = tx.elems().filter(|e| e.is("p")).nth(at.p)?;
    let mut i = 0;
    for r in p.elems() {
        if i == at.i {
            if let Some(m) = math_run::of_elem(r) {
                return Some(m);
            }
        }
        i += text_edit::child_len(r);
    }
    None
}
/// How the letters of an equation look: as those next to it, with the font of equations.
fn letters(near: Option<&Elem>, pa: &str) -> impl Fn(document::equations::Style) -> String {
    use document::equations::Char;
    let mut attrs = String::new();
    let mut fill = String::new();
    for (k, v) in near.map(|r| r.list()).unwrap_or_default() {
        if matches!(k, "lang" | "altLang" | "sz") {
            attrs += &format!(" {k}=\"{v}\"");
        }
    }
    if let Some(f) = near.and_then(|r| r.elems().find(|c| matches!(c.local(), "solidFill" | "gradFill" | "pattFill" | "noFill"))) {
        f.write(&mut fill);
    }
    if !attrs.contains(" lang=") {
        attrs.insert_str(0, &format!(" lang=\"{}\"", crate::text_language()));
    }
    let pa = pa.to_string();
    move |s| {
        let (b, i) = match s.letter {
            _ if s.normal => ("", "0"),
            Char::Bold => (" b=\"1\"", "0"),
            Char::BoldItalic => (" b=\"1\"", "1"),
            Char::Upright => ("", "0"),
            _ => ("", "1"),
        };
        format!("<{pa}:rPr{attrs}{b} i=\"{i}\">{fill}<{pa}:latin typeface=\"Cambria Math\" panose=\"02040503050406030204\" pitchFamily=\"18\" charset=\"0\"/></{pa}:rPr>")
    }
}
/// A new `m:oMath` with `f` as content. From `old`, the pieces that say the same are kept.
fn omath(a: &mut Tree, old: Option<&Elem>, f: &Row, near: Option<&Elem>, pa: &str) -> Elem {
    let pre = old.map_or("m", |v| v.prefix()).to_string();
    let empty = format!("<{pre}:oMath xmlns:{pre}=\"{}\"/>", omml::SPACE_M);
    let mut root = match old {
        Some(v) => v.childless(),
        None => a.from_text(&empty),
    };
    // What is new is written with the usual prefix.
    if pre != "m" {
        root.set_attr("xmlns:m", omml::SPACE_M);
    }
    let had: Vec<&Elem> = old.map(|v| v.elems().collect()).unwrap_or_default();
    let plan = old.map_or_else(|| vec![None; f.len()], |v| omml::preserve(&omml::pieces(&v.to_node()), f));
    let look = letters(near, pa);
    for (e, k) in f.iter().zip(plan) {
        if let Some(x) = k.and_then(|k| had.get(k)) {
            root.children.push(Child::E((*x).clone()));
            continue;
        }
        let s = format!("<m:oMath xmlns:m=\"{}\">{}</m:oMath>", omml::SPACE_M, omml::write_with(&vec![e.clone()], &look));
        root.children.extend(a.from_text(&s).children);
    }
    root
}

impl Editor {
    /// The equation at a position of a text.
    pub fn equation_at(&mut self, i: usize, body: u32, at: BodyPos) -> Option<Equation> {
        let m = find(self.xml(i).ok()?.0.root.find(body)?, at)?;
        Some(crate::equation::read(&m.to_node()))
    }
    /// Whether there can be some there: in the slides, and not in their masters.
    pub fn takes_equations(&self, i: usize) -> bool {
        i < MASTER
    }
    /// Puts an equation in the place of a range. In a paragraph with nothing else it is on its own.
    pub fn insert_equation(&mut self, i: usize, shape: u32, body: u32, from: BodyPos, until: BodyPos, f: &Row, format: &[TextFormat]) -> R<(u32, BodyPos)> {
        if f.is_empty() {
            return Ok((body, until));
        }
        if i >= MASTER {
            return Err("las ecuaciones van en las diapositivas, no en su patrón".into());
        }
        self.text(i, shape, body, false, |a, t, p| {
            let at = if from != until { text_edit::delete(a, t, from, until, p) } else { from };
            let alone = text_edit::len(t, at.p) == 0;
            text_edit::write_object(a, t, at, p, |a, mut near| {
                format.iter().for_each(|f| text_edit::apply(a, &mut near, f, p));
                let mut m = omath(a, None, f, Some(&near), p);
                if alone {
                    let mut all = a.from_text(&format!("<m:oMathPara xmlns:m=\"{}\"/>", omml::SPACE_M));
                    m.remove_attr("xmlns:m");
                    all.children.push(Child::E(m));
                    m = all;
                }
                let mut e = a.from_text(&format!("<a14:m xmlns:a14=\"{SPACE_A14}\"/>"));
                e.children.push(Child::E(m));
                e
            })
        })
    }
    /// The same for several places of a text, in order, where there is what each of them says. `end`, that
    /// comes after them, is given back where it is then.
    pub fn insert_equations(&mut self, i: usize, shape: u32, body: u32, v: &[(BodyPos, usize, Row, Vec<TextFormat>)], mut end: BodyPos) -> R<(u32, BodyPos)> {
        self.group(|e| {
            let mut body = body;
            for (at, long, f, format) in v.iter().rev() {
                body = e.insert_equation(i, shape, body, *at, BodyPos { i: at.i + long, ..*at }, f, format)?.0;
                if end.p == at.p {
                    end.i = (end.i + MARK.len_utf8()).saturating_sub(*long);
                }
            }
            Ok((body, end))
        })
    }
    /// Changes the equation at a position. With nothing in it, it goes.
    pub fn change_equation(&mut self, i: usize, shape: u32, body: u32, at: BodyPos, f: &Row) -> R<(u32, BodyPos)> {
        let old = self.equation_at(i, body, at).ok_or("no se encuentra la ecuación")?;
        let after = BodyPos { p: at.p, i: at.i + MARK.len_utf8() };
        if f.is_empty() {
            return self.delete_text(i, shape, body, at, after);
        }
        if old.root == *f {
            return Ok((body, after));
        }
        self.text(i, shape, body, false, |a, t, p| {
            let Some(id) = find(t, at).map(|m| m.id) else { return at };
            let Some(m) = t.find_mut(id) else { return at };
            let near = math_run::letters_elem(m).cloned();
            let holder = match m.child("oMathPara").is_some() {
                true => m.child_mut("oMathPara"),
                false => Some(m),
            };
            let Some(h) = holder else { return at };
            let is = |c: &Child| matches!(c, Child::E(e) if e.is("oMath"));
            let Some(k) = h.children.iter().position(is) else { return at };
            // Several, one under another, are a single one from here on.
            let single = h.children.iter().filter(|c| is(c)).count() == 1;
            let Child::E(first) = &h.children[k] else { return at };
            let mut n = omath(a, Some(first).filter(|_| single), f, near.as_ref(), p);
            if !single {
                n.name = first.name.clone();
            }
            h.children.retain(|c| !is(c));
            h.children.insert(k.min(h.children.len()), Child::E(n));
            after
        })
    }
    /// A text box with an equation of its own, in the middle of the slide, as big as it is.
    pub fn insert_equation_box(&mut self, i: usize, f: &Row, fonts: &mut Fonts) -> R<(u32, u32, BodyPos)> {
        let (w, h) = self.size_of(i);
        self.group(|e| {
            let id = e.insert_text_box(i, [w / 4., h / 2. - 15., w / 2., 30.])?;
            let (body, end) = e.insert_equation(i, id, 0, BodyPos::default(), BodyPos::default(), f, &[])?;
            let (cmds, v) = e.draw_shape(i, id, fonts)?;
            let text = v.text.as_ref().ok_or("la forma ya no está")?;
            let wide = text.checkpoints.iter().map(|c| c.shape.width * c.size).fold(0., f32::max);
            let wide = (wide + v.bbox[2] - text.bbox[2] + 1.).max(20.);
            let high = (text.height + v.bbox[3] - text.bbox[3]).max(20.);
            drop(cmds);
            e.make(None, |e| {
                let x = &mut e.touch(i)?.0;
                let pa = prefix(&mut x.root, A, "a");
                let mut s = Self::shape_mut(x, id)?.clone();
                set_xfrm(x, &mut s, [(w - wide) / 2., (h - high) / 2., wide, high], &pa);
                if let Some(b) = s.child_mut("txBody").and_then(|t| t.child_mut("bodyPr")) {
                    b.set_attr("wrap", "none");
                }
                *Self::shape_mut(x, id)? = s;
                Ok(())
            })?;
            Ok((id, body, end))
        })
    }

    /// The slide `d` as it is written: with its equations in pairs.
    pub(super) fn write_equations(&mut self, i: usize, d: &Slide, xml: &mut std::borrow::Cow<'_, Tree>, rels: &mut Tree, new_ct: &mut Vec<(String, String)>, written: &mut Vec<String>) -> R<()> {
        let Some(t) = tree_of(&xml.root) else { return Ok(()) };
        let mut same = vec![];
        let mut other = vec![];
        for (k, e) in t.children.iter().enumerate() {
            let Child::E(e) = e else { continue };
            if !math_run::inside(e) || e.is("AlternateContent") {
                continue;
            }
            let as_it_was = d.equations.as_ref().and_then(|o| o.get(&e.id)).filter(|o| {
                let mut o = (*o).clone();
                unwrap(&mut o);
                o == *e
            });
            match as_it_was {
                Some(o) => same.push((k, o.clone())),
                None => other.push((k, e.id)),
            }
        }
        if same.is_empty() && other.is_empty() {
            return Ok(());
        }
        let pictures = self.pictures_of(i, d, &xml.root, rels, &other)?;
        let a = xml.to_mut();
        let pa = prefix(&mut a.root, A, "a");
        let rp = prefix(&mut a.root, RNS, "r");
        let dir = dir_of(&d.part).to_string();
        for ((k, id), p) in other.into_iter().zip(pictures) {
            let Some(Child::E(s)) = tree_of(&a.root).and_then(|t| t.children.get(k)) else { continue };
            let s = s.clone();
            let instead = p.map(|p| {
                let part = self.saved_part(&format!("{} {id}", d.part), "ppt/media", "equation", "png");
                self.q.set(&part, (*p.png).clone());
                written.push(part.clone());
                let rid = add_rel(rels, &dir, "image", &part, false);
                new_ct.push((part, "image/png".into()));
                a.from_text(&stand_in(&s, p.bbox, &rid, (&pa, &rp)))
            });
            let pair = math_run::wrapped(a, s, instead);
            if let Some(h) = scoped_root(a).and_then(|t| t.children.get_mut(k)) {
                *h = Child::E(pair);
            }
        }
        for (k, o) in same {
            if let Some(h) = scoped_root(a).and_then(|t| t.children.get_mut(k)) {
                *h = Child::E(o);
            }
        }
        Ok(())
    }
    /// The pictures of some shapes of a slide, by their numbers. They depend only on what is written, so they
    /// are the same whoever makes them.
    fn pictures_of(&mut self, i: usize, d: &Slide, root: &Elem, rels: &Tree, ids: &[(usize, u32)]) -> R<Vec<Option<Picture>>> {
        let Some(t) = tree_of(root) else { return Ok(vec![]) };
        let links = list_rels(rels, dir_of(&d.part));
        let layout = links.values().find(|r| r.kind == "slideLayout").map(|r| r.target.clone()).unwrap_or_default();
        let of = |k: usize| {
            let mut s = String::new();
            if let Some(Child::E(e)) = t.children.get(k) {
                e.write(&mut s);
            }
            (s, self.state.generation, layout.clone())
        };
        let made = self.equation_pictures.clone();
        let mut made = made.lock().unwrap_or_else(|e| e.into_inner());
        let have: Vec<Option<Picture>> = ids.iter().map(|(k, id)| made.get(&(d.part.clone(), *id)).filter(|p| p.of == of(*k)).cloned()).collect();
        let keys: Vec<_> = ids.iter().map(|(k, _)| of(*k)).collect();
        // Those of shapes that are no longer there are not needed.
        made.retain(|(part, id), _| *part != d.part || ids.iter().any(|x| x.1 == *id));
        if have.iter().all(|p| p.is_some()) {
            return Ok(have);
        }
        // A reader of its own: what is hidden here, or being written, is of who is looking.
        let mut reader = Reader::new(&mut self.q, &self.pres.root.to_node(), &list_rels(&self.pres_rels, dir_of(&self.pres_part)));
        reader.layers = Default::default();
        reader.page = d.size;
        let (mut fonts, mut painter) = (Fonts::default(), render::Painter::default());
        let (page, views, _) = reader.draw(&mut self.q, &mut fonts, root.to_node(), links, number(i), true, None);
        let mut o = vec![];
        for (((_, id), have), of) in ids.iter().zip(have).zip(keys) {
            let p = have.or_else(|| {
                let v = views.iter().find(|v| v.id == *id)?;
                let (bbox, png) = picture(&page, v, &mut painter)?;
                Some(Picture { of, bbox, png: Arc::new(png) })
            });
            if let Some(p) = &p {
                made.insert((d.part.clone(), *id), p.clone());
            }
            o.push(p);
        }
        Ok(o)
    }
}
fn scoped_root(a: &mut Tree) -> Option<&mut Elem> {
    a.root.child_mut("cSld")?.child_mut("spTree")
}

/// What a shape draws, with nothing behind it, and the box it takes on the page.
fn picture(page: &Page, v: &ShapeView, painter: &mut render::Painter) -> Option<([f32; 4], Vec<u8>)> {
    let mut cmds = page.commands.get(v.commands.0..v.commands.1)?.to_vec();
    render::for_paper(&mut cmds);
    let b = render::sprite::bounds(&cmds)?;
    // What is far out of the page is not seen.
    let (l, t) = (b[0].max(-page.width).floor(), b[1].max(-page.height).floor());
    let (r, d) = (b[2].min(page.width * 2.).ceil(), b[3].min(page.height * 2.).ceil());
    let (w, h) = (r - l, d - t);
    // Also if it is not a number.
    if !(w >= 1. && h >= 1.) {
        return None;
    }
    let k = DETAIL.min(MAX_SIDE / w.max(h));
    let (pw, ph) = (((w * k).round() as usize).max(1), ((h * k).round() as usize).max(1));
    let mut over = |color: u32| {
        let mut px = vec![color; pw * ph];
        painter.paint(&mut render::Canvas::new(&mut px, pw, ph), &cmds, k, -l * k, -t * k);
        px
    };
    let (light, dark) = (over(0xFFFFFF), over(0));
    let png = render::image_write::fast_png(&render::clear::pixels(&light, &dark), pw as u32, ph as u32)?;
    Some(([l, t, w, h], png))
}
/// What is in the place of a shape for who does not know its equations: a box filled with its picture, which
/// cannot be written in, as PowerPoint does. It says what they say.
fn stand_in(s: &Elem, bbox: [f32; 4], rid: &str, (pa, rp): (&str, &str)) -> String {
    let p = s.prefix();
    let name = s.elems().find(|n| n.local().starts_with("nv")).and_then(|n| n.child("cNvPr"));
    let of = |k: &str| name.and_then(|n| n.attr(k)).map(|v| ooxml::tree::escape(&v)).unwrap_or_default();
    let mut said = String::new();
    text_of(s, &mut said);
    let said: String = said.trim().chars().take(1000).collect();
    let locks = ["Grp", "Rot", "ChangeAspect", "Move", "Resize", "EditPoints", "AdjustHandles", "ChangeArrowheads", "ChangeShapeType", "TextEdit"].map(|k| format!(" no{k}=\"1\"")).concat();
    let place = xfrm_xml(bbox).replace("<a:", &format!("<{pa}:")).replace("</a:", &format!("</{pa}:"));
    let lang = crate::text_language();
    format!(
        "<{p}:sp><{p}:nvSpPr><{p}:cNvPr id=\"{}\" name=\"{}\" descr=\"{}\"/><{p}:cNvSpPr><{pa}:spLocks{locks}/></{p}:cNvSpPr><{p}:nvPr/></{p}:nvSpPr><{p}:spPr>{place}<{pa}:prstGeom prst=\"rect\"><{pa}:avLst/></{pa}:prstGeom><{pa}:blipFill><{pa}:blip {rp}:embed=\"{rid}\"/><{pa}:stretch><{pa}:fillRect/></{pa}:stretch></{pa}:blipFill></{p}:spPr><{p}:txBody><{pa}:bodyPr/><{pa}:lstStyle/><{pa}:p><{pa}:r><{pa}:rPr lang=\"{lang}\"><{pa}:noFill/></{pa}:rPr><{pa}:t> </{pa}:t></{pa}:r></{pa}:p></{p}:txBody></{p}:sp>",
        of("id"),
        of("name"),
        ooxml::tree::escape(&said)
    )
}

#[cfg(test)]
#[path = "equations_tests.rs"]
mod tests;
