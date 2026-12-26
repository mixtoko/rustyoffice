//! The look that new shapes, lines and text boxes have: the one that was made the usual one, that the
//! theme keeps (`ooxml::theme::next`).
use super::objects::{figure, figure_mut, frame, frame_mut};
use super::theme_edit::painted;
use super::*;
use ooxml::theme::next::{self, Kind, Letters, Next};
use ooxml::theme::picked::from_wml;

fn shape_of(d: &Elem) -> Option<&Elem> {
    frame(d).and_then(figure).filter(|f| f.is("wsp"))
}
/// The letters that the text of a shape has of its own.
fn letters(shape: &Elem) -> Letters {
    let first = shape.child("txbx").and_then(|t| t.child("txbxContent")?.child("p"));
    let look = first.and_then(|p| p.elems().find_map(|r| r.child("rPr").filter(|_| r.is("r"))).or_else(|| p.child("pPr")?.child("rPr")));
    let Some(r) = look else { return Letters::default() };
    let val = |k: &str| r.child(k).map(|e| e.attr("val").unwrap_or_else(|| "1".into()));
    let on = |k: &str| val(k).map(|v| !matches!(&*v, "0" | "false" | "off" | "none"));
    Letters {
        font: r.child("rFonts").and_then(|f| f.attr("ascii")),
        size: val("sz").and_then(|s| s.parse::<f32>().ok()).map(|s| s / 2.),
        bold: on("b"),
        italic: on("i"),
        underline: on("u"),
        color: r.child("color").and_then(|c| {
            let k = |k: &str| c.attr(k);
            let own = u32::from_str_radix(&k("val")?, 16).ok().filter(|c| *c <= 0xFFFFFF)?;
            Some(own | k("themeColor").and_then(|n| from_wml(&n, k("themeTint").as_deref(), k("themeShade").as_deref())).unwrap_or(0))
        }),
    }
}

impl Editor {
    /// The next shapes, lines or text boxes will look like this one. Tells which of them.
    pub fn make_usual(&mut self, sel: Selection, id: u32) -> R<(Selection, Kind)> {
        let shape = self.drawing(id).and_then(|d| shape_of(&d).cloned()).ok_or("Eso no es una forma")?;
        let t = self.theme_part()?;
        let mut new = self.others[t].tree.clone();
        next::remember(&mut new, &shape, Some(letters(&shape))).ok_or("el tema está dañado")?;
        let mut said = String::new();
        new.root.child("objectDefaults").ok_or("el tema está dañado")?.write(&mut said);
        let sel = self.step(sel, false, |e| {
            e.not_recorded();
            let r = &e.others[t].tree.root;
            let at = |k: &str| r.children.iter().position(|c| matches!(c, Child::E(x) if x.is(k)));
            // Where it is, or after what goes before it.
            let (i, n) = at("objectDefaults").map_or_else(|| (at("themeElements").map_or(0, |k| k + 1), 0), |i| (i, 1));
            let id = r.id;
            let x = e.tree.from_text(&said);
            e.subst(id, i, n, vec![Child::E(x)]);
            Ok(sel)
        })?;
        Ok((sel, Kind::of(&shape)))
    }
    /// A new drawing, painted as the usual ones if the theme says how they are.
    pub(super) fn as_usual(&mut self, xml: String) -> String {
        let Some(p) = self.part_of("theme") else { return xml };
        let Ok(mut t) = Tree::read(xml.as_bytes()) else { return xml };
        let Some(kind) = shape_of(&t.root).map(Kind::of) else { return xml };
        let next = match self.others.iter().find(|o| o.name == p) {
            Some(o) => Next::read(&o.tree, kind),
            None => self.q.part(&p).ok().and_then(|b| Next::of_part(&b, kind)),
        };
        let Some(next) = next else { return xml };
        let theme = self.theme();
        let mut root = t.root.clone();
        let Some(shape) = frame_mut(&mut root).and_then(figure_mut) else { return xml };
        if next.put(&mut t, shape).is_none() {
            return xml;
        }
        let (l, align) = (next.letters(&theme), next.align());
        let mut look = String::new();
        if let Some(f) = &l.font {
            let f = ooxml::tree::escape(f);
            look += &format!("<w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\"/>");
        }
        for (k, v) in [("b", l.bold), ("i", l.italic)] {
            if let Some(v) = v {
                look += &format!("<w:{k} w:val=\"{}\"/>", v as u8);
            }
        }
        if let Some(c) = l.color {
            let mut e = t.new("w:color");
            painted(&mut e, "val", Some(c));
            e.write(&mut look);
        }
        if let Some(s) = l.size {
            look += &format!("<w:sz w:val=\"{}\"/>", (s * 2.).round());
        }
        if let Some(v) = l.underline {
            look += &format!("<w:u w:val=\"{}\"/>", if v { "single" } else { "none" });
        }
        let look = (!look.is_empty()).then(|| t.from_text(&format!("<w:rPr>{look}</w:rPr>")));
        for p in shape.child_mut("txbx").and_then(|b| b.child_mut("txbxContent")).into_iter().flat_map(|c| c.elems_mut()) {
            if let (Some(a), Some(pr)) = (&align, p.child_mut("pPr")) {
                let v = match &**a {
                    "ctr" => "center",
                    "r" => "right",
                    "just" | "dist" => "both",
                    _ => "left",
                };
                pr.remove("jc");
                let j = t.from_text(&format!("<w:jc w:val=\"{v}\"/>"));
                pr.children.push(Child::E(j));
            }
            let Some(look) = &look else { continue };
            // What is typed later has the letters of the end of the paragraph.
            if let Some(pr) = p.child_mut("pPr") {
                let r = t.copy(look);
                pr.children.push(Child::E(r));
            }
            for r in p.elems_mut().filter(|r| r.is("r")) {
                r.remove("rPr");
                let l = t.copy(look);
                r.children.insert(0, Child::E(l));
            }
        }
        let mut o = String::new();
        root.write(&mut o);
        o
    }
}
