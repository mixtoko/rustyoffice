//! Changing what letters have that Word keeps in its newer elements (`crate::letters`).
use super::*;
use ooxml::font_features::{self as ff, Group};

pub(super) const W14: &str = "http://schemas.microsoft.com/office/word/2010/wordml";

impl Editor {
    fn w14(&mut self, name: &str) -> Elem {
        let mut e = self.tree.new(&format!("w14:{name}"));
        // Declared here, so that it can go to any other document.
        e.set_attr("xmlns:w14", W14);
        e
    }
    /// What some letters ask of their font on their own.
    fn own_features(r: &Elem) -> String {
        let name = r.child("rFonts").and_then(|f| f.attr("ascii").or_else(|| f.attr("hAnsi"))).unwrap_or_default();
        let mut o = ff::split(&name).1.map(|f| format!("!{f}")).unwrap_or_default();
        for x in r.elems() {
            if let Some(f) = crate::letters::said(x.local(), &x.to_node()) {
                o = ff::over(&o, &f);
            }
        }
        o
    }
    fn set_features(&mut self, r: &mut Elem, f: &str) {
        for (g, n) in ff::OF_WORD {
            r.remove(n);
            let mut e = self.w14(n);
            match ff::to_word(f, g) {
                Some(Ok(v)) => e.set_attr("w14:val", v),
                Some(Err(v)) => {
                    for s in v {
                        let mut x = self.tree.new("w14:styleSet");
                        x.set_attr("w14:id", &s.to_string());
                        e.children.push(Child::E(x));
                    }
                }
                None => continue,
            }
            insert(r, e, R_ORDER);
        }
        r.remove("features");
        let rest = if f.starts_with(ff::WHOLE) { f.to_string() } else { ff::of(f, Group::Other) };
        if !rest.is_empty() {
            let mut e = self.tree.new("ro:features");
            e.set_attr("xmlns:ro", ooxml::chart::ODF_URI);
            e.set_attr(&format!("{}:val", self.pre), &rest);
            insert(r, e, R_ORDER);
        }
    }
    /// Changes one of the groups; without anything, it is again as in the style.
    pub(super) fn ask_font(&mut self, r: &mut Elem, g: Group, now: &str) {
        let f = ff::with(&Self::own_features(r), g, now);
        // They are no longer in the name.
        if let Some(e) = r.child_mut("rFonts") {
            for (k, v) in e.attributes() {
                if let (n, Some(_)) = ff::split(&v) {
                    e.set_attr(&k, n);
                }
            }
        }
        self.set_features(r, &f);
    }
    /// The name for a new font. If it comes with features, as `Name:onum`, they are set apart; those
    /// that came with the name of the one before go with it.
    pub(super) fn font_with_features<'a>(&mut self, r: &mut Elem, name: &'a str) -> &'a str {
        let (n, f) = ff::split(name);
        match f {
            Some(f) => self.set_features(r, &format!("!{f}")),
            None if Self::own_features(r).starts_with(ff::WHOLE) => self.set_features(r, ""),
            None => {}
        }
        n
    }
    /// Letters that let see what is behind.
    pub(super) fn fade(&mut self, r: &mut Elem, opacity: u8, color: Option<u32>) {
        let own = r.child("color").and_then(|c| u32::from_str_radix(&c.attr("val")?, 16).ok());
        r.remove("textFill");
        let c = own.or(color);
        if c.is_none() {
            // As Word does: LibreOffice does not draw faded letters whose colour is automatic.
            r.remove("color");
            let e = self.e("color", &[("val", "000000"), ("themeColor", "text1")]);
            insert(r, e, R_ORDER);
        }
        let mut x = self.w14(if c.is_some() { "srgbClr" } else { "schemeClr" });
        x.set_attr("w14:val", &c.map_or("tx1".into(), |c| format!("{:06X}", c & 0xFF_FFFF)));
        if opacity < 100 {
            let mut a = self.tree.new("w14:alpha");
            a.set_attr("w14:val", &((100 - opacity as u32) * 1000).to_string());
            x.children.push(Child::E(a));
        }
        let mut s = self.tree.new("w14:solidFill");
        s.children.push(Child::E(x));
        let mut e = self.w14("textFill");
        e.children.push(Child::E(s));
        insert(r, e, R_ORDER);
    }
    /// The colour of the text has changed: that of its fill is the same, as faded as it was.
    pub(super) fn recolored(&mut self, r: &mut Elem, color: Option<u32>) {
        let Some(f) = r.child("textFill").map(Elem::to_node) else { return };
        let mut c = PropC::default();
        crate::letters::apply(&mut c, "textFill", &f);
        r.remove("textFill");
        if c.fx.opacity < 100 {
            self.fade(r, c.fx.opacity, color);
        }
    }
    pub(super) fn turn_letters(&mut self, r: &mut Elem, degrees: u16, fit: bool) {
        r.remove("eastAsianLayout");
        let mut e = self.e("eastAsianLayout", &[("vert", if degrees == 0 { "0" } else { "1" })]);
        if degrees != 0 && !fit {
            e.set_attr(&format!("{}:vertCompress", self.pre), "1");
        }
        if degrees == 270 {
            // Word only turns them the other way.
            e.set_attr("xmlns:ro", ooxml::chart::ODF_URI);
            e.set_attr("ro:turn", "270");
        }
        insert(r, e, R_ORDER);
    }
}
