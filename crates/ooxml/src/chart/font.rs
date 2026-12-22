//! The letters of the texts of a chart: reading them, and writing only what changes.
use super::write as w;
use crate::theme::{font_name, Color, Theme};
use crate::tree::{escape, insert, Child, Elem};
use crate::xml::Node;

/// What an element says about its text. What it does not say is that of the whole chart.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Font {
    pub name: Option<String>,
    /// In points.
    pub size: Option<f32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub color: Option<Color>,
}
/// Smallest and largest size, in points, that DrawingML admits.
pub const SIZES: (f32, f32) = (1., 4000.);
/// Children of a run format, in order.
const RUN: &[&str] = &["ln", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "effectLst", "effectDag", "highlight", "uLnTx", "uLn", "uFillTx", "uFill", "latin", "ea", "cs", "sym", "hlinkClick", "hlinkMouseOver", "rtl", "extLst"];
const FILLS: [&str; 6] = ["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"];

impl Font {
    pub fn is_empty(&self) -> bool {
        *self == Font::default()
    }
    /// This one, with what it does not say taken from another.
    pub fn over(&self, base: &Font) -> Font {
        Font {
            name: self.name.clone().or_else(|| base.name.clone()),
            size: self.size.or(base.size),
            bold: self.bold.or(base.bold),
            italic: self.italic.or(base.italic),
            color: self.color.or(base.color),
        }
    }
    /// From an `a:rPr` or an `a:defRPr`.
    fn of_run(r: &Node, theme: &Theme) -> Font {
        let on = |k: &str| r.attr(k).map(|v| matches!(v, "1" | "true" | "on"));
        let name = r.child("latin").and_then(|l| l.attr("typeface")).map(|n| match n {
            "+mn-lt" => &*theme.minor,
            "+mj-lt" => &*theme.major,
            n => n.trim(),
        });
        Font {
            name: name.filter(|n| !n.is_empty() && !n.starts_with('+')).map(|n| font_name(n).into()),
            size: r.num::<f32>("sz").map(|s| s / 100.).filter(|s| s.is_finite() && *s >= SIZES.0).map(|s| s.min(SIZES.1)),
            bold: on("b"),
            italic: on("i"),
            color: r.child("solidFill").and_then(|f| theme.color_dml(f)),
        }
    }
    /// That of a text: of its first piece, over that of its paragraph.
    fn of_text(t: &Node, theme: &Theme) -> Font {
        let Some(p) = t.all_items("p").find(|p| p.child("r").is_some()).or_else(|| t.child("p")) else { return Font::default() };
        let part = |r: Option<&Node>| r.map(|r| Font::of_run(r, theme)).unwrap_or_default();
        part(p.child("r").and_then(|r| r.child("rPr"))).over(&part(p.path(&["pPr", "defRPr"])))
    }
    /// That of a title, a legend, an axis, some labels or the whole chart.
    pub fn of(e: &Node, theme: &Theme) -> Font {
        e.path(&["tx", "rich"]).or_else(|| e.child("txPr")).map(|t| Font::of_text(t, theme)).unwrap_or_default()
    }
    /// As the format of a run.
    pub(super) fn run(&self, tag: &str, lang: &str) -> String {
        let mut o = format!("<a:{tag}{lang}");
        if let Some(s) = self.size {
            o += &format!(" sz=\"{}\"", hundredths(s));
        }
        for (k, v) in [("b", self.bold), ("i", self.italic)] {
            if let Some(v) = v {
                o += &format!(" {k}=\"{}\"", v as u8);
            }
        }
        o.push('>');
        o += &self.color.map(w::fill).unwrap_or_default();
        o += &self.name.as_deref().map(latin).unwrap_or_default();
        o + &format!("</a:{tag}>")
    }
    /// `c:txPr`; nothing if there is nothing to say.
    pub(super) fn text_format(&self) -> String {
        self.turned_format(None)
    }
    /// The same, with its texts turned.
    pub(super) fn turned_format(&self, turn: Option<f32>) -> String {
        let turn = turn.map(|t| format!(" rot=\"{}\" vert=\"horz\"", rotation(t))).unwrap_or_default();
        if self.is_empty() && turn.is_empty() { String::new() } else { format!("<c:txPr><a:bodyPr{turn}/><a:lstStyle/><a:p><a:pPr>{}</a:pPr><a:endParaRPr lang=\"en-US\"/></a:p></c:txPr>", self.run("defRPr", "")) }
    }
}
/// Degrees to the left as DrawingML wants them.
fn rotation(t: f32) -> i32 {
    (-t.clamp(-90., 90.) * 60_000.).round() as i32
}
/// Turns the texts of an axis. The rest of their format stays.
pub(super) fn turn(m: &mut super::edit::Maker, e: &mut Elem, t: Option<f32>, order: &[&str]) {
    if e.child("txPr").is_none() {
        return m.put(e, "txPr", Some(Font::default().turned_format(t)).filter(|s| !s.is_empty()).as_deref(), order);
    }
    let Some(x) = e.child_mut("txPr") else { return };
    if x.child("bodyPr").is_none() {
        let b = m.make("<a:bodyPr/>");
        x.children.insert(0, Child::E(b));
    }
    if let Some(b) = x.child_mut("bodyPr") {
        attribute(b, "rot", t.map(|t| rotation(t).to_string()).as_deref());
        if t.is_some() {
            b.set_attr("vert", "horz");
        }
    }
}
fn hundredths(s: f32) -> u32 {
    (s.clamp(SIZES.0, SIZES.1) * 100.).round() as u32
}
fn latin(n: &str) -> String {
    format!("<a:latin typeface=\"{}\"/>", escape(font_name(n)))
}

/// Leaves the texts of an element with that font. Only what it does not say already is written, in
/// all their pieces; the rest of the format of each stays.
pub(super) fn put(m: &mut super::edit::Maker, e: &mut Elem, new: &Font, theme: &Theme, order: &[&str]) {
    let old = Font::of(&e.to_node(), theme);
    if old == *new {
        return;
    }
    let rich = e.child("tx").is_some_and(|t| t.child("rich").is_some());
    if !rich && e.child("txPr").is_none() {
        return m.put(e, "txPr", Some(&new.text_format()), order);
    }
    let t = if rich { e.child_mut("tx").and_then(|t| t.child_mut("rich")) } else { e.child_mut("txPr") };
    let Some(t) = t else { return };
    if t.child("p").is_none() {
        let p = m.make("<a:p/>");
        t.children.push(Child::E(p));
    }
    let fill = new.color.filter(|_| old.color != new.color).map(|c| m.make(&w::fill(c)));
    let name = new.name.as_deref().filter(|_| old.name != new.name).map(|n| m.make(&latin(n)));
    let mut change = |r: &mut Elem| {
        if old.size != new.size {
            attribute(r, "sz", new.size.map(|s| hundredths(s).to_string()).as_deref());
        }
        if old.bold != new.bold {
            attribute(r, "b", new.bold.map(|b| if b { "1" } else { "0" }));
        }
        if old.italic != new.italic {
            attribute(r, "i", new.italic.map(|b| if b { "1" } else { "0" }));
        }
        if old.color != new.color {
            FILLS.iter().for_each(|f| {
                r.remove(f);
            });
            if let Some(f) = &fill {
                insert(r, f.clone(), RUN);
            }
        }
        if old.name != new.name {
            r.remove("latin");
            if let Some(n) = &name {
                insert(r, n.clone(), RUN);
            }
        }
    };
    for p in t.elems_mut().filter(|e| e.is("p")) {
        if p.child("pPr").is_none() {
            p.children.insert(0, Child::E(m.make("<a:pPr/>")));
        }
        if let Some(q) = p.child_mut("pPr") {
            if q.child("defRPr").is_none() {
                let r = m.make("<a:defRPr/>");
                insert(q, r, &["lnSpc", "spcBef", "spcAft", "buClrTx", "buClr", "buSzTx", "buSzPct", "buSzPts", "buFontTx", "buFont", "buNone", "buAutoNum", "buChar", "buBlip", "tabLst", "defRPr", "extLst"]);
            }
            q.child_mut("defRPr").into_iter().for_each(&mut change);
        }
        for r in p.elems_mut().filter(|e| e.is("r") || e.is("fld")) {
            // Without a format of its own it has that of the paragraph.
            r.child_mut("rPr").into_iter().for_each(&mut change);
        }
    }
}
fn attribute(e: &mut Elem, k: &str, v: Option<&str>) {
    match v {
        Some(v) => e.set_attr(k, v),
        None => e.remove_attr(k),
    }
}
