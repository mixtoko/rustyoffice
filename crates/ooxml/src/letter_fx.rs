//! The looks of the letters of slides, drawings and shapes that are more than an attribute of their
//! `a:rPr`: only their outline, a shadow, what is seen through them, and the line over them, which
//! DrawingML does not have and goes in the extension with what only ODF says.
use crate::text_edit::{solid, Underline, RPR_ORDER};
use crate::tree::{insert, Child, Elem, Tree};
use crate::xml::Node;

/// The shadow that is written: that of the letters of LibreOffice, soft and to the lower right.
pub const SHADOW: &str = "<a:outerShdw blurRad=\"38100\" dist=\"38100\" dir=\"2700000\" algn=\"tl\"><a:srgbClr val=\"000000\"><a:alpha val=\"43000\"/></a:srgbClr></a:outerShdw>";
const SHADOWS: [&str; 3] = ["innerShdw", "outerShdw", "prstShdw"];
/// What goes after a shadow in its list.
const AFTER_SHADOW: [&str; 2] = ["reflection", "softEdge"];
pub const ODF_URI: &str = "urn:rustyoffice:odf";
const OVER: &str = "style:text-overline-";

/// A line over the letters, and its colour if it is not theirs.
pub type Overline = Option<(Underline, Option<u32>)>;

fn named(pre: &str, l: &str) -> String {
    if pre.is_empty() { l.into() } else { format!("{pre}:{l}") }
}
/// Letters without a fill and with a line: only their outline is seen. LibreOffice fills them with
/// white and says nothing else of the line. White ones with a line of PowerPoint are not hollow.
fn is_hollow(rpr: &Elem) -> bool {
    let white = |f: &Elem| f.child("srgbClr").is_some_and(|c| c.attr("val").is_some_and(|v| is_white(&v)) && c.elems().next().is_none());
    let Some(line) = rpr.child("ln") else { return false };
    let Some(fill) = line.child("solidFill") else { return false };
    rpr.child("noFill").is_some() || SAYS.iter().all(|k| line.attr(k).is_none()) && rpr.child("solidFill").is_some_and(white) && !white(fill)
}
/// What PowerPoint says of a line.
const SAYS: [&str; 4] = ["w", "cap", "cmpd", "algn"];
fn is_white(c: &str) -> bool {
    c.eq_ignore_ascii_case("FFFFFF")
}
/// The fill of the outline of letters that are only that (`is_hollow`).
pub fn hollow_ink(rpr: &Node) -> Option<&Node> {
    let white = |f: &Node| f.child("srgbClr").is_some_and(|c| c.attr("val").is_some_and(is_white) && c.children.is_empty());
    let line = rpr.child("ln")?;
    let fill = line.child("solidFill")?;
    (rpr.child("noFill").is_some() || SAYS.iter().all(|k| line.attr(k).is_none()) && rpr.child("solidFill").is_some_and(white) && !white(fill)).then_some(fill)
}
/// The line around letters that have their own colour too, and its thickness in points.
pub fn rim(rpr: &Node) -> Option<(&Node, f32)> {
    let line = rpr.child("ln").filter(|_| rpr.child("noFill").is_none() && hollow_ink(rpr).is_none())?;
    let w = line.num::<f32>("w").filter(|w| w.is_finite()).unwrap_or(9525.) / 12_700.;
    Some((line.child("solidFill")?, crate::shapes::seen_width(w, 0.1, 50.)))
}
/// The fill that says the colour of the letters.
fn ink(rpr: &mut Elem) -> Option<&mut Elem> {
    if is_hollow(rpr) { rpr.child_mut("ln")?.child_mut("solidFill") } else { rpr.child_mut("solidFill") }
}

/// Only the outline of the letters, or whole. `color` is theirs, for when they do not say it.
pub fn set_outline(a: &mut Tree, rpr: &mut Elem, on: bool, color: u32, pre: &str) {
    if on == is_hollow(rpr) {
        return;
    }
    let fill = ink(rpr).cloned().unwrap_or_else(|| solid(a, pre, color));
    for k in ["ln", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"] {
        rpr.remove(k);
    }
    if on {
        let mut ln = a.new(&named(pre, "ln"));
        ln.set_attr("w", "9525");
        ln.children.push(Child::E(fill));
        insert(rpr, ln, RPR_ORDER);
        let none = a.new(&named(pre, "noFill"));
        insert(rpr, none, RPR_ORDER);
    } else {
        insert(rpr, fill, RPR_ORDER);
    }
}
/// The colour of hollow letters is that of their outline. False if they are not so.
pub(crate) fn hollow_color(a: &mut Tree, rpr: &mut Elem, c: Option<u32>, pre: &str) -> bool {
    if !is_hollow(rpr) {
        return false;
    }
    let mut fill = solid(a, pre, c.unwrap_or(0));
    if c.is_none() {
        let mut text = a.new(&named(pre, "schemeClr"));
        text.set_attr("val", "tx1");
        fill.children = vec![Child::E(text)];
    }
    if let Some(f) = ink(rpr) {
        f.children = fill.children;
    }
    true
}
/// How much of what is behind is not seen through them, in per cent.
pub fn set_opacity(a: &mut Tree, rpr: &mut Elem, opacity: u8, color: u32, pre: &str) {
    if ink(rpr).is_none() {
        if opacity >= 100 && !rpr.children.iter().any(|c| matches!(c, Child::E(e) if e.local().ends_with("Fill"))) {
            // What it inherits may be seen through.
            let s = solid(a, pre, color);
            return insert(rpr, s, RPR_ORDER);
        }
        for k in ["noFill", "gradFill", "blipFill", "pattFill", "grpFill"] {
            rpr.remove(k);
        }
        let s = solid(a, pre, color);
        insert(rpr, s, RPR_ORDER);
    }
    let alpha = (opacity < 100).then(|| {
        let mut e = a.new(&named(pre, "alpha"));
        e.set_attr("val", &(opacity as u32 * 1000).to_string());
        e
    });
    let Some(c) = ink(rpr).and_then(|f| f.elems_mut().next()) else { return };
    for k in ["alpha", "alphaMod", "alphaOff"] {
        c.remove(k);
    }
    c.children.extend(alpha.map(Child::E));
}
/// What was seen through some letters is still so with another colour.
pub(crate) fn alpha_of(rpr: &mut Elem) -> Option<Elem> {
    ink(rpr)?.elems().next()?.child("alpha").cloned()
}
pub(crate) fn put_alpha(rpr: &mut Elem, alpha: Elem) {
    if let Some(c) = ink(rpr).and_then(|f| f.elems_mut().next()) {
        c.children.push(Child::E(alpha));
    }
}
pub fn set_shadow(a: &mut Tree, rpr: &mut Elem, on: bool, pre: &str) {
    if rpr.child("effectLst").is_none() {
        // Empty, it takes away that of its style.
        let e = a.new(&named(pre, "effectLst"));
        insert(rpr, e, RPR_ORDER);
    }
    let Some(list) = rpr.child_mut("effectLst") else { return };
    if on && SHADOWS.iter().any(|k| list.child(k).is_some()) {
        return;
    }
    for k in SHADOWS {
        list.remove(k);
    }
    if on {
        let prefix = if pre.is_empty() { String::new() } else { format!("{pre}:") };
        let s = a.from_text(&SHADOW.replace("<a:", &format!("<{prefix}")).replace("</a:", &format!("</{prefix}")));
        let at = list.children.iter().position(|c| matches!(c, Child::E(e) if AFTER_SHADOW.contains(&e.local()))).unwrap_or(list.children.len());
        list.children.insert(at, Child::E(s));
    }
}
pub fn has_shadow(effects: &Node) -> bool {
    SHADOWS.iter().any(|k| effects.child(k).is_some())
}

/// The line over some letters, of what the extension says of them (`name=value;...`).
pub fn overline(said: &str) -> Overline {
    let of = |k: &str| said.split(';').filter_map(|p| p.split_once('=')).find(|p| p.0.strip_prefix(OVER) == Some(k)).map(|p| p.1);
    let bold = matches!(of("width"), Some("bold" | "thick"));
    let kind = match of("style")? {
        "none" => return None,
        _ if of("type") == Some("double") => Underline::Double,
        "solid" if of("mode") == Some("skip-white-space") => Underline::Words,
        "wave" => Underline::Wave,
        "dotted" => Underline::Points,
        "dash" | "long-dash" | "dot-dash" | "dot-dot-dash" => Underline::Dashed,
        _ if bold => Underline::Thick,
        _ => Underline::Simple,
    };
    let color = of("color").and_then(|c| c.strip_prefix('#')).filter(|c| c.len() == 6).and_then(|c| u32::from_str_radix(c, 16).ok());
    Some((kind, color))
}
fn overline_said((kind, color): (Underline, Option<u32>)) -> String {
    let (style, more) = match kind {
        Underline::Simple => ("solid", ""),
        Underline::Double => ("solid", "type=double"),
        Underline::Thick => ("solid", "width=bold"),
        Underline::Points => ("dotted", ""),
        Underline::Dashed => ("dash", ""),
        Underline::Wave => ("wave", ""),
        Underline::Words => ("solid", "mode=skip-white-space"),
    };
    let mut o = format!("{OVER}style={style}");
    if !more.is_empty() {
        o += &format!(";{OVER}{more}");
    }
    if let Some(c) = color {
        o += &format!(";{OVER}color=#{:06x}", c & 0xFF_FFFF);
    }
    o
}
pub fn set_overline(a: &mut Tree, rpr: &mut Elem, line: Overline, pre: &str) {
    let ours = |e: &Elem| e.attr("uri").as_deref() == Some(ODF_URI) && e.child("odf").is_some();
    let ext = rpr.child_mut("extLst").and_then(|l| l.elems_mut().find(|e| ours(e)));
    let was = ext.as_ref().and_then(|e| e.child("odf")?.attr("letters")).unwrap_or_default();
    let said: Vec<String> = was.split(';').filter(|p| !p.is_empty() && !p.starts_with(OVER)).map(str::to_string).chain(line.map(overline_said)).collect();
    let said = said.join(";");
    if let Some(odf) = ext.and_then(|e| e.child_mut("odf")) {
        if !said.is_empty() {
            return odf.set_attr("letters", &said);
        }
        odf.remove_attr("letters");
        // One left with nothing goes away.
        let empty = |c: &Child| {
            let mut s = String::new();
            if let Child::E(e) = c {
                e.child("odf").filter(|o| ours(e) && o.children.is_empty()).inspect(|o| o.write(&mut s));
            }
            !s.is_empty() && s.matches("=\"").count() == s.matches(" xmlns").count()
        };
        if let Some(l) = rpr.child_mut("extLst") {
            l.children.retain(|c| !empty(c));
            if l.elems().next().is_none() {
                rpr.remove("extLst");
            }
        }
        return;
    }
    if said.is_empty() {
        return;
    }
    let ext = a.from_text(&format!("<{0} uri=\"{ODF_URI}\"><ro:odf xmlns:ro=\"{ODF_URI}\" letters=\"{said}\"/></{0}>", named(pre, "ext")));
    match rpr.child_mut("extLst") {
        Some(l) => l.children.push(Child::E(ext)),
        None => {
            let mut l = a.new(&named(pre, "extLst"));
            l.children.push(Child::E(ext));
            insert(rpr, l, RPR_ORDER);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_edit::{apply, TextFormat as F};

    fn after(x: &str, v: &[F]) -> String {
        let mut t = Tree::read(x.as_bytes()).unwrap();
        let mut r = t.root.clone();
        v.iter().for_each(|f| apply(&mut t, &mut r, f, "a"));
        let mut s = String::new();
        r.write(&mut s);
        s
    }
    const RED: &str = "<a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>";

    #[test]
    fn hollow_letters_keep_their_colour() {
        let on = F::Outline(true, 0x112233);
        let x = after(&format!("<a:rPr>{RED}</a:rPr>"), &[on.clone()]);
        assert_eq!(x, format!("<a:rPr><a:ln w=\"9525\">{RED}</a:ln><a:noFill/></a:rPr>"));
        // Twice is once, and back.
        assert_eq!(after(&x, &[on.clone()]), x);
        assert_eq!(after(&x, &[F::Outline(false, 0)]), format!("<a:rPr>{RED}</a:rPr>"));
        assert!(after("<a:rPr/>", &[on.clone()]).contains("112233"));
        // As LibreOffice writes them, on a filled white.
        let white = RED.replace("FF0000", "FFFFFF");
        let x = format!("<a:rPr><a:ln>{RED}</a:ln>{white}</a:rPr>");
        assert_eq!(after(&x, &[F::Outline(false, 0)]), format!("<a:rPr>{RED}</a:rPr>"));
        let ink = |x: &str| hollow_ink(&crate::xml::Node::read(x.replace("<a:rPr>", "<a:rPr xmlns:a=\"a\">").as_bytes()).unwrap()).is_some();
        assert!(ink(&x) && !ink(&x.replace("FFFFFF", "FFFF00")) && !ink(&format!("<a:rPr><a:ln>{white}</a:ln>{white}</a:rPr>")));
        // White ones with a line of PowerPoint: their colour is that of the inside.
        let x = format!("<a:rPr><a:ln w=\"12700\">{RED}</a:ln>{white}</a:rPr>");
        assert!(!ink(&x) && after(&x, &[F::Color(Some(0x00FF00))]) == x.replace("FFFFFF", "00FF00"), "{x}");
        // Another colour is for the outline, and what is seen through them stays.
        let x = after("<a:rPr/>", &[on, F::Opacity(40, 0), F::Color(Some(0x00FF00))]);
        assert_eq!(x, "<a:rPr><a:ln w=\"9525\"><a:solidFill><a:srgbClr val=\"00FF00\"><a:alpha val=\"40000\"/></a:srgbClr></a:solidFill></a:ln><a:noFill/></a:rPr>");
        assert!(after(&x, &[F::Color(None)]).contains("schemeClr val=\"tx1\""));
        assert_eq!(after(&x, &[F::Clear]), "<a:rPr/>");
    }
    #[test]
    fn seen_through_and_shadows() {
        let x = after(&format!("<a:rPr>{RED}</a:rPr>"), &[F::Opacity(25, 0)]);
        assert!(x.contains("FF0000\"><a:alpha val=\"25000\"/>"), "{x}");
        assert_eq!(after(&x, &[F::Opacity(100, 0)]), format!("<a:rPr>{RED}</a:rPr>"));
        // The glow stays, and the shadow goes in its place.
        let g = "<a:rPr><a:effectLst><a:glow rad=\"5\"/><a:softEdge rad=\"5\"/></a:effectLst></a:rPr>";
        let x = after(g, &[F::Shadow(true), F::Shadow(true)]);
        let at = |k: &str| x.find(k).unwrap();
        assert!(at("glow") < at("outerShdw") && at("outerShdw") < at("softEdge") && x.matches("<a:outerShdw").count() == 1, "{x}");
        assert_eq!(after(&x, &[F::Shadow(false)]), g);
    }
    #[test]
    fn a_line_over_them() {
        for k in [Underline::Simple, Underline::Double, Underline::Thick, Underline::Points, Underline::Dashed, Underline::Wave, Underline::Words] {
            for c in [None, Some(0x00AAFF)] {
                assert_eq!(overline(&overline_said((k, c))), Some((k, c)));
            }
        }
        assert_eq!((overline(""), overline("style:text-overline-style=none"), overline("style:text-overline-style")), (None, None, None));
        // What else ODF said stays.
        let ext = |s: &str| format!("<a:rPr b=\"1\"><a:extLst><a:ext uri=\"{ODF_URI}\"><ro:odf xmlns:ro=\"{ODF_URI}\" letters=\"{s}\"/></a:ext></a:extLst></a:rPr>");
        let line = F::Overline(Some((Underline::Double, Some(0xFF))));
        let said = "style:text-overline-style=solid;style:text-overline-type=double;style:text-overline-color=#0000ff";
        assert_eq!(after("<a:rPr b=\"1\"/>", &[line.clone()]), ext(said));
        assert_eq!(after(&ext("style:text-scale=80%;style:text-overline-style=wave"), &[line]), ext(&format!("style:text-scale=80%;{said}")));
        assert_eq!(after(&ext("style:text-scale=80%;style:text-overline-style=wave"), &[F::Overline(None)]), ext("style:text-scale=80%"));
        assert_eq!(after(&ext(said), &[F::Clear, F::Bold(true)]), "<a:rPr b=\"1\"/>");
    }
}
