//! What the next shape, line or text box will look like: the `a:objectDefaults` of the theme, where
//! Office keeps the one that was made the usual one.
use crate::tree::{insert, Child, Elem, Tree};

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Shape,
    Line,
    Text,
}
/// Letters that go in the shape itself; what is `None` is as it would be.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Letters {
    pub font: Option<String>,
    /// In points.
    pub size: Option<f32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    /// As `ooxml::theme::picked` has them: with its place in the theme, if it has one.
    pub color: Option<u32>,
}

/// The order of the children of a `spPr`, of a shape and of what gives a run its letters.
const PAINT: &[&str] = &["xfrm", "custGeom", "prstGeom", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "ln", "effectLst", "effectDag", "scene3d", "sp3d", "extLst"];
const SHAPE: &[&str] = &["nvSpPr", "nvCxnSpPr", "cNvPr", "cNvSpPr", "cNvCnPr", "cNvCxnSpPr", "spPr", "style", "txBody", "txbx", "linkedTxbx", "bodyPr", "extLst"];
const LETTERS: &[&str] = &["ln", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "effectLst", "effectDag", "highlight", "uLnTx", "uLn", "uFillTx", "uFill", "latin", "ea", "cs", "sym", "hlinkClick", "hlinkMouseOver", "rtl", "extLst"];
/// What is not of the look: where it is and what its shape is, and what only its own part can find.
const OWN: &[&str] = &["xfrm", "custGeom", "prstGeom", "blipFill", "grpFill", "extLst"];
const FILLS: &[&str] = &["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"];
const SAID: &[&str] = &["sz", "b", "i", "u", "strike", "cap", "spc"];

impl Kind {
    fn tag(self) -> &'static str {
        match self {
            Kind::Shape => "spDef",
            Kind::Line => "lnDef",
            Kind::Text => "txDef",
        }
    }
    /// Which of them says how this one is: a `sp`, a `cxnSp` or a `wsp`.
    pub fn of(shape: &Elem) -> Kind {
        let deep = |k: &str| shape.child(k).or_else(|| shape.child("nvSpPr").and_then(|n| n.child(k)));
        let preset = shape.child("spPr").and_then(|s| s.child("prstGeom")).and_then(|g| g.attr("prst"));
        if shape.is("cxnSp") || shape.child("cNvCnPr").is_some() || preset.is_some_and(|p| p == "line" || p.contains("Connector")) {
            Kind::Line
        } else if deep("cNvSpPr").and_then(|c| c.attr("txBox")).is_some_and(|v| v == "1" || v == "true") {
            Kind::Text
        } else {
            Kind::Shape
        }
    }
}

/// `e` as a part of `t` with that prefix, without what is of other vocabularies.
fn moved(t: &mut Tree, e: &Elem, own: &str, to: &str) -> Elem {
    let mut e = t.copy(e);
    fn change(e: &mut Elem, own: &str, to: &str) {
        let name = if to.is_empty() { e.local().to_string() } else { format!("{to}:{}", e.local()) };
        e.name = name.into();
        let foreign: Vec<String> = e.attributes().into_iter().map(|a| a.0).filter(|k| k.contains(':') || k == "xmlns").collect();
        foreign.iter().for_each(|k| e.remove_attr(k));
        e.children.retain(|c| matches!(c, Child::E(x) if x.prefix() == own && !x.is("extLst")));
        e.elems_mut().for_each(|x| change(x, own, to));
    }
    change(&mut e, own, to);
    e
}
/// The prefix that the drawing words have in there.
fn prefix(e: &Elem) -> Option<String> {
    let mut found = None;
    e.walk(&mut |x| {
        if found.is_none() && matches!(x.local(), "xfrm" | "prstGeom" | "bodyPr" | "ln" | "solidFill" | "p") && x.prefix() != e.prefix() {
            found = Some(x.prefix().to_string());
        }
    });
    found
}
fn body(shape: &Elem) -> Option<&Elem> {
    shape.child("bodyPr").or_else(|| shape.child("txBody")?.child("bodyPr"))
}

/// Makes the look of a shape the one of the next ones. `letters` are those of its text, if the shape
/// does not say them in the words of drawings. `None` if it is not a theme.
pub fn remember(theme: &mut Tree, shape: &Elem, letters: Option<Letters>) -> Option<()> {
    let kind = Kind::of(shape);
    let own = prefix(shape)?;
    let to = theme.root.namespace(A).unwrap_or_else(|| theme.root.prefix().to_string());
    let n = |l: &str| if to.is_empty() { l.to_string() } else { format!("{to}:{l}") };
    theme.root.is("theme").then_some(())?;
    let mut def = theme.new(&n(kind.tag()));
    let mut sp = theme.new(&n("spPr"));
    for c in shape.child("spPr")?.elems().filter(|c| !OWN.contains(&c.local())) {
        let mut c = moved(theme, c, &own, &to);
        // Its ends are those of the tool that draws the next one.
        c.remove("headEnd");
        c.remove("tailEnd");
        sp.children.push(Child::E(c));
    }
    def.children.push(Child::E(sp));
    let mut b = match body(shape) {
        Some(b) => moved(theme, b, &own, &to),
        None => theme.new(&n("bodyPr")),
    };
    b.remove("prstTxWarp");
    def.children.push(Child::E(b));
    let mut list = theme.new(&n("lstStyle"));
    if kind != Kind::Line {
        let mut p = theme.new(&n("defPPr"));
        let text = shape.child("txBody");
        let first = text.and_then(|t| t.child("p"));
        if let Some(a) = first.and_then(|p| p.child("pPr")?.attr("algn")) {
            p.set_attr("algn", &a);
        }
        let mut r = theme.new(&n("defRPr"));
        // What the run says is over what its text body does.
        let said = [text.and_then(|t| t.child("lstStyle")?.child("lvl1pPr")?.child("defRPr")), first.and_then(|p| p.child("r").and_then(|r| r.child("rPr")).or_else(|| p.child("endParaRPr")))];
        for x in said.into_iter().flatten() {
            for k in SAID {
                if let Some(v) = x.attr(k) {
                    r.set_attr(k, &v);
                }
            }
            for c in x.elems().filter(|c| matches!(c.local(), "solidFill" | "gradFill" | "noFill" | "latin" | "ea" | "cs")) {
                let c = moved(theme, c, &own, &to);
                r.children.retain(|h| !matches!(h, Child::E(o) if o.is(c.local()) || FILLS.contains(&o.local()) && FILLS.contains(&c.local())));
                insert(&mut r, c, LETTERS);
            }
        }
        if let Some(l) = letters {
            write(theme, &mut r, &l, &to);
        }
        p.children.push(Child::E(r));
        list.children.push(Child::E(p));
    }
    def.children.push(Child::E(list));
    if let Some(s) = shape.child("style") {
        let mut m = theme.new(&n("style"));
        m.children = s.elems().filter(|c| c.prefix() == own).map(|c| Child::E(moved(theme, c, &own, &to))).collect();
        def.children.push(Child::E(m));
    }
    if theme.root.child("objectDefaults").is_none() {
        let o = theme.new(&n("objectDefaults"));
        insert(&mut theme.root, o, &["themeElements", "objectDefaults", "extraClrSchemeLst", "custClrLst", "extLst"]);
    }
    let all = theme.root.child_mut("objectDefaults")?;
    all.remove(kind.tag());
    insert(all, def, &["spDef", "lnDef", "txDef", "extLst"]);
    Some(())
}
fn write(t: &mut Tree, r: &mut Elem, l: &Letters, a: &str) {
    let on = |v: bool| if v { "1" } else { "0" };
    if let Some(s) = l.size.filter(|s| s.is_finite()) {
        r.set_attr("sz", &format!("{}", (s.clamp(1., 4000.) * 100.).round()));
    }
    for (k, v) in [("b", l.bold), ("i", l.italic)] {
        if let Some(v) = v {
            r.set_attr(k, on(v));
        }
    }
    if let Some(v) = l.underline {
        r.set_attr("u", if v { "sng" } else { "none" });
    }
    let pre = if a.is_empty() { String::new() } else { format!("{a}:") };
    if let Some(c) = l.color {
        r.children.retain(|h| !matches!(h, Child::E(o) if FILLS.contains(&o.local())));
        let e = t.from_text(&format!("<{pre}solidFill>{}</{pre}solidFill>", super::picked::dml(&pre, c, "")));
        insert(r, e, LETTERS);
    }
    if let Some(f) = &l.font {
        r.remove("latin");
        let e = t.from_text(&format!("<{pre}latin typeface=\"{}\"/>", crate::tree::escape(f)));
        insert(r, e, LETTERS);
    }
}

/// Whether it is the one that every document of LibreOffice has: nobody chose it.
fn of_libreoffice(def: &Elem) -> bool {
    let color = |e: Option<&Elem>| e.and_then(|e| e.child("solidFill")?.child("srgbClr")?.attr("val"));
    let sp = def.child("spPr");
    def.child("style").is_none() && color(sp).as_deref() == Some("729FCF") && color(sp.and_then(|s| s.child("ln"))).as_deref() == Some("3465A4")
}
/// How the next one will be, read from a theme.
pub struct Next(Elem);
impl Next {
    pub fn read(theme: &Tree, kind: Kind) -> Option<Next> {
        let all = theme.root.child("objectDefaults")?;
        // Most themes have it with nothing in it.
        all.child(kind.tag()).filter(|d| d.child("spPr").is_some() && !of_libreoffice(d)).cloned().map(Next)
    }
    /// The same from its part, that is looked at only if it has something to say.
    pub fn of_part(theme: &[u8], kind: Kind) -> Option<Next> {
        std::str::from_utf8(theme).is_ok_and(|s| s.contains(kind.tag())).then(|| Next::read(&Tree::read(theme).ok()?, kind)).flatten()
    }
    fn list(&self) -> Option<&Elem> {
        let l = self.0.child("lstStyle")?;
        l.child("defPPr").or_else(|| l.child("lvl1pPr"))
    }
    /// The way its paragraphs are aligned.
    pub fn align(&self) -> Option<String> {
        self.list()?.attr("algn")
    }
    pub fn letters(&self, theme: &super::Theme) -> Letters {
        let Some(r) = self.list().and_then(|p| p.child("defRPr")) else { return Letters::default() };
        let on = |k: &str| r.attr(k).map(|v| !matches!(&*v, "0" | "false" | "none"));
        Letters {
            font: r.child("latin").and_then(|l| l.attr("typeface")).filter(|f| !f.is_empty()),
            size: r.attr("sz").and_then(|s| s.parse::<f32>().ok()).filter(|s| (100. ..=400_000.).contains(s)).map(|s| s / 100.),
            bold: on("b"),
            italic: on("i"),
            underline: on("u"),
            color: r.child("solidFill").and_then(|f| {
                let n = f.to_node();
                Some(theme.color_dml(&n)? | super::picked::from_dml(&n).unwrap_or(0))
            }),
        }
    }
    /// Paints a new shape of the tree `t` as it says. What the shape is stays: its place, its outline and
    /// its ends.
    pub fn put(&self, t: &mut Tree, shape: &mut Elem) -> Option<()> {
        let own = self.0.prefix().to_string();
        let to = prefix(shape)?;
        let n = |l: &str| if to.is_empty() { l.to_string() } else { format!("{to}:{l}") };
        let sp = shape.child_mut("spPr")?;
        let ends: Vec<Elem> = sp.child("ln").into_iter().flat_map(|l| l.elems()).filter(|e| e.is("headEnd") || e.is("tailEnd")).cloned().collect();
        // What it does not say stays as it was: a line has nothing inside.
        let said = self.0.child("spPr")?;
        let by_style = |k: &str| self.0.child("style").and_then(|s| s.child(k)?.attr("idx")).is_some_and(|i| i != "0");
        let (fill, line) = (said.elems().any(|e| FILLS.contains(&e.local())) || by_style("fillRef"), said.child("ln").is_some() || by_style("lnRef"));
        sp.children.retain(|c| match c {
            Child::E(e) if FILLS.contains(&e.local()) => !fill,
            Child::E(e) if e.is("ln") => !line,
            Child::E(e) => matches!(e.local(), "xfrm" | "custGeom" | "prstGeom" | "extLst"),
            Child::T(_) => false,
        });
        for c in said.elems().filter(|c| !OWN.contains(&c.local())) {
            let c = moved(t, c, &own, &to);
            insert(sp, c, PAINT);
        }
        if !ends.is_empty() {
            if sp.child("ln").is_none() {
                let l = t.new(&n("ln"));
                insert(sp, l, PAINT);
            }
            let ln = sp.child_mut("ln")?;
            for e in ends {
                ln.remove(e.local());
                insert(ln, e, &["noFill", "solidFill", "gradFill", "pattFill", "prstDash", "custDash", "round", "bevel", "miter", "headEnd", "tailEnd", "extLst"]);
            }
        }
        shape.remove("style");
        if let Some(s) = self.0.child("style") {
            let pre = shape.prefix().to_string();
            let mut m = t.new(&if pre.is_empty() { "style".to_string() } else { format!("{pre}:style") });
            m.children = s.elems().map(|c| Child::E(moved(t, c, &own, &to))).collect();
            insert(shape, m, SHAPE);
        }
        if let Some(b) = self.0.child("bodyPr").filter(|b| !b.attributes().is_empty() || b.elems().next().is_some()) {
            let mut b = moved(t, b, &own, &to);
            let place = if shape.child("bodyPr").is_some() { Some(shape) } else { shape.child_mut("txBody") };
            if let Some(old) = place.and_then(|p| p.child_mut("bodyPr")) {
                b.name = old.name.clone();
                // What is bent stays bent.
                let warp = old.child("prstTxWarp").cloned();
                *old = b;
                warp.into_iter().for_each(|w| old.children.insert(0, Child::E(w)));
            }
        }
        Some(())
    }
    /// The letters for the text of a shape of a slide or of a sheet, in each of its runs.
    pub fn put_letters(&self, t: &mut Tree, shape: &mut Elem) -> Option<()> {
        let own = self.0.prefix().to_string();
        let to = prefix(shape)?;
        let list = self.list()?.clone();
        for p in shape.child_mut("txBody")?.elems_mut().filter(|p| p.is("p")) {
            if let Some(a) = list.attr("algn") {
                if p.child("pPr").is_none() {
                    let e = t.new(&if to.is_empty() { "pPr".to_string() } else { format!("{to}:pPr") });
                    p.children.insert(0, Child::E(e));
                }
                p.child_mut("pPr")?.set_attr("algn", &a);
            }
            let Some(said) = list.child("defRPr") else { continue };
            for r in p.elems_mut() {
                let Some(r) = (if r.is("endParaRPr") { Some(r) } else { r.child_mut("rPr") }) else { continue };
                for k in SAID {
                    if let Some(v) = said.attr(k) {
                        r.set_attr(k, &v);
                    }
                }
                for c in said.elems().filter(|c| c.prefix() == own && LETTERS[1..].contains(&c.local())) {
                    let c = moved(t, c, &own, &to);
                    r.children.retain(|h| !matches!(h, Child::E(o) if o.is(c.local()) || FILLS.contains(&o.local()) && FILLS.contains(&c.local())));
                    insert(r, c, LETTERS);
                }
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SP: &str = "<p:sp xmlns:p=\"p\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><p:nvSpPr><p:cNvPr id=\"2\" name=\"x\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm/><a:prstGeom prst=\"ellipse\"/><a:solidFill><a:schemeClr val=\"accent2\"/></a:solidFill><a:ln w=\"38100\"><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></a:ln></p:spPr><p:style><a:lnRef idx=\"2\"><a:schemeClr val=\"accent1\"/></a:lnRef></p:style><p:txBody><a:bodyPr anchor=\"b\"/><a:lstStyle/><a:p><a:pPr algn=\"r\"/><a:r><a:rPr sz=\"2400\" b=\"1\"><a:solidFill><a:schemeClr val=\"accent3\"/></a:solidFill><a:latin typeface=\"Lato\"/><a:hlinkClick/></a:rPr><a:t>x</a:t></a:r></a:p></p:txBody></p:sp>";
    fn text(t: &Elem) -> String {
        let mut o = String::new();
        t.write(&mut o);
        o
    }

    #[test]
    fn the_next_ones_are_like_it() {
        let usual = crate::theme::Theme::default();
        let mut t = Tree::read(crate::theme::xml("Office", &usual.colors, "A", "B").as_bytes()).unwrap();
        assert!(Next::read(&t, Kind::Shape).is_none());
        let shape = Tree::read(SP.as_bytes()).unwrap().root;
        assert_eq!(Kind::of(&shape), Kind::Shape);
        remember(&mut t, &shape, None).unwrap();
        remember(&mut t, &shape, None).unwrap();
        let said = String::from_utf8(t.write()).unwrap();
        assert_eq!(said.matches("<a:spDef>").count(), 1, "{said}");
        assert!(said.contains("</a:themeElements><a:objectDefaults><a:spDef><a:spPr><a:solidFill><a:schemeClr val=\"accent2\"/></a:solidFill><a:ln w=\"38100\">"), "{said}");
        assert!(said.contains("<a:defPPr algn=\"r\"><a:defRPr sz=\"2400\" b=\"1\"><a:solidFill><a:schemeClr val=\"accent3\"/></a:solidFill><a:latin typeface=\"Lato\"/></a:defRPr></a:defPPr>"), "{said}");
        let next = Next::of_part(said.as_bytes(), Kind::Shape).unwrap();
        assert!(Next::of_part(said.as_bytes(), Kind::Line).is_none());
        let l = next.letters(&usual);
        assert_eq!((l.size, l.bold, l.italic, l.font.as_deref(), l.color.map(|c| c & 0xFFFFFF)), (Some(24.), Some(true), None, Some("Lato"), Some(usual.colors[6])));
        // In a sheet, where the words have other prefixes.
        let mut s = Tree::read(b"<x:sp xmlns:x=\"x\" xmlns:d=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><x:nvSpPr><x:cNvSpPr/></x:nvSpPr><x:spPr><d:xfrm/><d:prstGeom prst=\"rect\"/><d:noFill/></x:spPr><x:txBody><d:bodyPr/><d:lstStyle/><d:p><d:endParaRPr lang=\"es\" sz=\"100\"/></d:p></x:txBody></x:sp>").unwrap();
        let mut e = s.root.clone();
        next.put(&mut s, &mut e).unwrap();
        next.put_letters(&mut s, &mut e).unwrap();
        let x = text(&e);
        assert!(x.contains("<d:prstGeom prst=\"rect\"/><d:solidFill><d:schemeClr val=\"accent2\"/></d:solidFill><d:ln w=\"38100\"><d:solidFill>"), "{x}");
        assert!(x.contains("</x:spPr><x:style><d:lnRef idx=\"2\"><d:schemeClr val=\"accent1\"/></d:lnRef></x:style><x:txBody><d:bodyPr anchor=\"b\"/>"), "{x}");
        assert!(x.contains("<d:pPr algn=\"r\"/><d:endParaRPr lang=\"es\" sz=\"2400\" b=\"1\"><d:solidFill><d:schemeClr val=\"accent3\"/></d:solidFill><d:latin typeface=\"Lato\"/></d:endParaRPr>") && !x.contains("noFill"), "{x}");
    }
    #[test]
    fn a_line_keeps_its_ends() {
        let usual = crate::theme::Theme::default();
        let mut t = Tree::read(crate::theme::xml("Office", &usual.colors, "A", "B").as_bytes()).unwrap();
        let line = |ln: &str| Tree::read(format!("<p:cxnSp xmlns:p=\"p\" xmlns:a=\"a\"><p:nvCxnSpPr/><p:spPr><a:xfrm/><a:prstGeom prst=\"line\"/>{ln}</p:spPr></p:cxnSp>").as_bytes()).unwrap();
        remember(&mut t, &line("<a:ln w=\"5\"><a:prstDash val=\"dash\"/><a:tailEnd type=\"oval\"/></a:ln>").root, None).unwrap();
        let next = Next::read(&t, Kind::Line).unwrap();
        let mut new = line("<a:ln w=\"1\"><a:headEnd type=\"triangle\"/></a:ln>");
        let mut e = new.root.clone();
        next.put(&mut new, &mut e).unwrap();
        assert!(text(&e).contains("<a:ln w=\"5\"><a:prstDash val=\"dash\"/><a:headEnd type=\"triangle\"/></a:ln>"), "{}", text(&e));
    }
}
