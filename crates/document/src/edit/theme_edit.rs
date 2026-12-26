//! The colours and the letters of the document: those of its theme, and what the styles take from them.
use super::*;
use ooxml::theme::picked::{dml, of_theme, plain, wml};
use ooxml::theme::{Theme, COLOR_NAMES};

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const THEME_TYPE: &str = "application/vnd.openxmlformats-officedocument.theme+xml";
/// The colour of the headings that the program makes, and what it is of the theme.
const OWN_HEADING: &str = "1F4E79";
/// How dark the first accent is made for them, in hexadecimal.
const DARK: &str = "80";

/// The twelve colours, the letters of the headings and those of the text.
pub type ColorsAndFonts = ([u32; 12], String, String);

impl Editor {
    /// Those in use now: the letters are those that the headings and the text are seen with.
    pub fn colors_and_fonts(&mut self) -> ColorsAndFonts {
        let t = self.theme();
        let (heading, body) = self.style_fonts();
        (t.colors, heading.unwrap_or_else(|| t.major.clone()), body.unwrap_or(t.minor))
    }
    /// The letters of the first heading and of the text by the styles.
    fn style_fonts(&mut self) -> (Option<String>, Option<String>) {
        let v = self.list_styles();
        let body = v.iter().find(|s| s.default && !s.character).map(|s| s.letters.font.to_string());
        let heading = v.iter().find(|s| !s.character && s.id.starts_with(|c: char| c != '+') && s.para.outline == Some(0)).map(|s| s.letters.font.to_string());
        (heading, body)
    }
    /// The theme as a part that can be changed, new if there is none.
    pub(super) fn theme_part(&mut self) -> R<usize> {
        let p = match self.part_of("theme") {
            Some(p) => p,
            None => self.new_theme()?,
        };
        self.load_part(&p).ok_or_else(|| "no se puede leer el tema".into())
    }
    /// The theme has to be in the file once something is coloured by its name.
    pub(super) fn needs_theme(&mut self) {
        if self.with_theme {
            return;
        }
        self.with_theme = true;
        if self.part_of("theme").is_none() {
            // Without it the colours written beside the names are still right.
            let _ = self.new_theme();
        }
    }
    /// Gives an element its colour, in the attribute `own`: `val` or `color` for what is drawn with
    /// it, `fill` for what is behind. One picked from the theme goes with its name.
    pub(super) fn paint(&mut self, e: &mut Elem, own: &str, c: Option<u32>) {
        painted(e, own, c);
        self.theme_for(c);
    }
    pub(super) fn theme_for(&mut self, c: Option<u32>) {
        if c.is_some_and(|c| of_theme(c).is_some()) {
            self.needs_theme();
        }
    }
    /// A `shd` of one colour.
    pub(super) fn shaded(&mut self, c: Option<u32>) -> Elem {
        let mut x = self.e("shd", &[("val", "clear"), ("color", "auto")]);
        self.paint(&mut x, "fill", c);
        x
    }
    /// A colour in DrawingML, by its name if it was picked from the theme.
    pub(super) fn named(&mut self, c: u32, pre: &str) -> String {
        self.theme_for(Some(c));
        dml(pre, c, "")
    }
    fn new_theme(&mut self) -> R<String> {
        let t = Theme::default();
        let p = format!("{}/theme/theme1.xml", self.part.rsplit_once('/').map_or("word", |d| d.0));
        self.q.refresh();
        let from = self.part.clone();
        ooxml::parts::add_part(&mut self.q, &from, &p, ooxml::theme::xml("Office", &t.colors, &t.major, &t.minor).into_bytes(), "theme", THEME_TYPE).map_err(err)?;
        Ok(p)
    }
    /// Changes the colours and the letters of the whole document. What has a colour or a letter of
    /// its own, given by hand, keeps it.
    pub fn set_colors_and_fonts(&mut self, sel: Selection, name: &str, colors: [u32; 12], heading: &str, body: &str) -> R<Selection> {
        let old = self.colors_and_fonts();
        if (&old.0, old.1.as_str(), old.2.as_str()) == (&colors, heading, body) {
            return Ok(sel);
        }
        let (t, s) = (self.theme_part()?, self.styles_part()?);
        self.load_parts();
        if let Some(p) = self.part_of("numbering") {
            self.load_part(&p);
        }
        self.step(sel, false, |e| {
            e.not_recorded();
            e.change_theme(t, name, colors, heading, body)?;
            let mut new = Theme::default();
            (new.colors, new.major, new.minor) = (colors, heading.into(), body.into());
            let split = heading != body;
            let r = &e.others[s].tree.root;
            let id = r.id;
            let changed: Vec<(usize, Elem)> = r.children.iter().enumerate().filter_map(|(i, h)| {
                let Child::E(x) = h else { return None };
                let mut y = x.clone();
                restyle(&mut y, &old, &new, split);
                (format!("{:?}", y.to_node()) != format!("{:?}", x.to_node())).then_some((i, y))
            }).collect();
            for (i, x) in changed {
                e.subst(id, i, 1, vec![Child::E(x)]);
            }
            e.rewrite_theme_values(&[t, s], &new);
            Ok(sel)
        })
    }
    /// The colours and the letters written beside those of the theme, everywhere but in the `done` parts.
    fn rewrite_theme_values(&mut self, done: &[usize], new: &Theme) {
        let body = self.tree.root.child("body");
        let parts = self.others.iter().enumerate().filter(|(k, _)| !done.contains(k)).map(|(_, p)| &p.tree.root);
        let mut changes = vec![];
        for r in body.into_iter().chain(parts) {
            // As one stretch: a long document has them in every paragraph.
            let stale = |h: &Child| matches!(h, Child::E(x) if { let mut some = false; x.walk(&mut |y| some = some || !theme_values(y, new).is_empty()); some });
            let Some(a) = r.children.iter().position(stale) else { continue };
            let b = r.children.iter().rposition(stale).unwrap_or(a) + 1;
            let mut v = r.children[a..b].to_vec();
            for h in &mut v {
                if let Child::E(x) = h {
                    x.walk_mut(&mut |y| theme_values(y, new).into_iter().for_each(|(k, v)| y.set_attr(&k, &v)));
                }
            }
            changes.push((r.id, a, b - a, v));
        }
        for (id, at, n, v) in changes {
            self.subst(id, at, n, v);
        }
    }
    fn change_theme(&mut self, t: usize, name: &str, colors: [u32; 12], heading: &str, body: &str) -> R<()> {
        const DAMAGED: &str = "el tema está dañado";
        let root = self.others[t].tree.root.clone();
        let pa = root.namespace(A).unwrap_or_else(|| root.prefix().to_string());
        let n = |l: &str| if pa.is_empty() { l.to_string() } else { format!("{pa}:{l}") };
        let el = root.child("themeElements").ok_or(DAMAGED)?;
        let mut cs = el.child("clrScheme").ok_or(DAMAGED)?.clone();
        cs.set_attr("name", name);
        cs.children.retain(|h| matches!(h, Child::E(c) if !COLOR_NAMES.contains(&c.local())));
        for (j, (k, c)) in COLOR_NAMES.iter().zip(colors).enumerate() {
            let x = self.tree.from_text(&format!("<{}><{} val=\"{c:06X}\"/></{}>", n(k), n("srgbClr"), n(k)));
            cs.children.insert(j, Child::E(x));
        }
        let mut new = vec![cs];
        if let Some(mut fs) = el.child("fontScheme").cloned() {
            fs.set_attr("name", name);
            for (k, f) in [("majorFont", heading), ("minorFont", body)] {
                let x = self.tree.from_text(&format!("<{} typeface=\"{}\"/>", n("latin"), ooxml::tree::escape(f)));
                if let Some(m) = fs.child_mut(k) {
                    m.remove("latin");
                    m.children.insert(0, Child::E(x));
                }
            }
            new.push(fs);
        }
        let id = el.id;
        for x in new {
            let i = el.children.iter().position(|h| matches!(h, Child::E(y) if y.local() == x.local())).ok_or(DAMAGED)?;
            self.subst(id, i, 1, vec![Child::E(x)]);
        }
        Ok(())
    }
}

/// See [`Editor::paint`]; without looking at whether the document has a theme.
pub(super) fn painted(e: &mut Elem, own: &str, c: Option<u32>) {
    let names = if own == "fill" { ["themeFill", "themeFillTint", "themeFillShade"] } else { ["themeColor", "themeTint", "themeShade"] };
    for k in names {
        e.remove_attr(k);
    }
    let pre = e.prefix().to_string();
    let mut set = |k: &str, v: &str| e.set_attr(&if pre.is_empty() { k.to_string() } else { format!("{pre}:{k}") }, v);
    set(own, &c.map_or("auto".into(), |c| format!("{:06X}", plain(c))));
    let Some((name, lighter, darker)) = c.and_then(wml) else { return };
    for (k, v) in names.into_iter().zip([Some(name), lighter.as_deref(), darker.as_deref()]) {
        if let Some(v) = v {
            set(k, v);
        }
    }
}

/// The letters of a style of the program for a document with a theme that is not the usual one.
pub(super) fn of_the_theme(paragraph: &str, letters: &str, t: &Theme) -> String {
    let usual = Theme::default();
    if (&t.colors, &t.major, &t.minor) == (&usual.colors, &usual.major, &usual.minor) {
        return letters.to_string();
    }
    let dark = crate::styles::vary(t.colors[4], None, Some(DARK));
    let s = letters.replace(&format!("w:val=\"{OWN_HEADING}\""), &format!("w:val=\"{dark:06X}\" w:themeColor=\"accent1\" w:themeShade=\"{DARK}\""));
    let heading = paragraph.contains("outlineLvl") && t.major != t.minor;
    if heading { format!("<w:rFonts w:asciiTheme=\"majorHAnsi\" w:hAnsiTheme=\"majorHAnsi\"/>{s}") } else { s }
}

/// What an element that takes something from the theme has to have written beside it, if it is not
/// so already: the programs that do not look at the theme go by that.
fn theme_values(y: &Elem, new: &Theme) -> Vec<(String, String)> {
    let pre = y.prefix();
    let n = |l: &str| if pre.is_empty() { l.to_string() } else { format!("{pre}:{l}") };
    let mut v = vec![];
    let mut put = |k: &str, s: String| if y.attr(k).as_deref() != Some(&s) { v.push((n(k), s)) };
    if y.is("rFonts") {
        for (own, themed) in [("ascii", "asciiTheme"), ("hAnsi", "hAnsiTheme")] {
            match y.attr(themed) {
                // Without a name written there is nothing to be wrong.
                Some(t) if y.attr(own).is_some() => put(own, if t.starts_with("major") { new.major.clone() } else { new.minor.clone() }),
                _ => {}
            }
        }
    }
    for (c, tint, shade, own) in [("themeColor", "themeTint", "themeShade", if y.is("color") { "val" } else { "color" }), ("themeFill", "themeFillTint", "themeFillShade", "fill")] {
        let Some(k) = y.attr(c).and_then(|t| new.by_name(&t)) else { continue };
        put(own, format!("{:06X}", crate::styles::vary(k, y.attr(tint).as_deref(), y.attr(shade).as_deref())));
    }
    v
}

/// A style, or what they all start from, with the letters and the colours of the new theme.
fn restyle(x: &mut Elem, old: &ColorsAndFonts, new: &Theme, split: bool) {
    let heading = x.is("style") && x.attr("type").as_deref() == Some("paragraph") && (x.child("pPr").is_some_and(|p| p.child("outlineLvl").is_some()) || x.child("name").and_then(|n| n.attr("val")).is_some_and(|n| n.eq_ignore_ascii_case("title")));
    let pre = x.prefix().to_string();
    let n = |l: &str| if pre.is_empty() { l.to_string() } else { format!("{pre}:{l}") };
    // The headings, and what all the styles start from, may not say their letters.
    let put = |x: &mut Elem| {
        if !x.children.iter().any(|h| matches!(h, Child::E(r) if r.is("rPr"))) {
            insert(x, Elem::new(0, &n("rPr")), doc_styles::STYLE_ORDER);
        }
        if let Some(r) = x.child_mut("rPr").filter(|r| r.child("rFonts").is_none()) {
            let mut f = Elem::new(0, &n("rFonts"));
            let kind = if heading { "majorHAnsi" } else { "minorHAnsi" };
            f.set_attr(&n("asciiTheme"), kind);
            f.set_attr(&n("hAnsiTheme"), kind);
            // After the style of the letters, which is the first.
            let at = usize::from(r.children.first().is_some_and(|h| matches!(h, Child::E(s) if s.is("rStyle"))));
            r.children.insert(at, Child::E(f));
        }
    };
    if heading && split {
        put(x);
    } else if x.is("docDefaults") {
        x.child_mut("rPrDefault").map(put);
    }
    fn each(x: &mut Elem, f: &mut dyn FnMut(&mut Elem)) {
        f(x);
        x.children.iter_mut().for_each(|h| if let Child::E(y) = h { each(y, f) });
    }
    each(x, &mut |y| {
        match y.local() {
            "rFonts" => {
                let themed = y.attr("asciiTheme").or_else(|| y.attr("hAnsiTheme"));
                let plain = y.attr("ascii").or_else(|| y.attr("hAnsi"));
                // One of its own that is that of the headings or of the text is now that of the theme.
                let major = match (&themed, &plain) {
                    (Some(t), _) => t.starts_with("major"),
                    (None, Some(f)) if heading && *f == old.1 => true,
                    (None, Some(f)) if *f == old.2 => heading && split,
                    _ => return,
                };
                let (kind, name) = if major { ("majorHAnsi", &new.major) } else { ("minorHAnsi", &new.minor) };
                for (k, v) in [("ascii", name.as_str()), ("hAnsi", name), ("asciiTheme", kind), ("hAnsiTheme", kind)] {
                    y.set_attr(&n(k), v);
                }
            }
            "color" if heading && y.attr("themeColor").is_none() && y.attr("val").as_deref() == Some(OWN_HEADING) => {
                y.set_attr(&n("themeColor"), "accent1");
                y.set_attr(&n("themeShade"), DARK);
            }
            _ => {}
        }
        theme_values(y, new).into_iter().for_each(|(k, v)| y.set_attr(&k, &v));
    });
}

#[cfg(test)]
#[path = "theme_edit_tests.rs"]
mod tests;
