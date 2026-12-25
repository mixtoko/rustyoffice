//! The letters, the paragraphs and the lists of the text of a shape, from DrawingML to OpenDocument and back.
use super::shapes::{cm, hex, yes, Find, EMU};
use super::{color_hex, escaped, points, short};
use crate::slides::model::UNDERLINES;
use crate::slides::write_odp::numbering;
use ooxml::theme::{Color, Theme};
use ooxml::xml::Node;
use std::fmt::Write;

fn length(p: &Node, k: &str) -> Option<f64> {
    p.num::<f64>(k).filter(|v| v.is_finite()).map(|v| (v / EMU).clamp(-2000., 2000.))
}

/// The properties of some letters.
pub fn letters(f: Option<&Node>, usual: Option<Color>, major: bool, theme: &Theme) -> String {
    let attr = |k: &str| f.and_then(|f| f.attr(k));
    let color = |p: &[&str]| f.and_then(|f| f.path(p)).and_then(|c| theme.color_dml(c));
    let number = |k: &str| f.and_then(|f| f.num::<f64>(k)).filter(|v| v.is_finite());
    // Those of a link are of the colour of the links, unless they say theirs.
    let link = f.filter(|f| f.child("hlinkClick").is_some());
    let of_link = link.filter(|f| !ooxml::link::own_colour(f)).and_then(|_| theme.by_name("hlink"));
    let mut a = String::new();
    let _ = write!(a, " fo:font-size=\"{}pt\"", short(number("sz").map_or(11., |s| s / 100.).clamp(1., 400.)));
    let _ = write!(a, " fo:color=\"{}\"", hex(of_link.or(color(&["solidFill"])).or(usual).unwrap_or(0)));
    if yes(f, "b") {
        a += " fo:font-weight=\"bold\"";
    }
    if yes(f, "i") {
        a += " fo:font-style=\"italic\"";
    }
    if let Some(u) = attr("u").or(link.map(|_| "sng")).filter(|u| *u != "none") {
        let u = UNDERLINES.iter().find(|x| x.0 == u).unwrap_or(&UNDERLINES[0]);
        let line = color(&["uFill", "solidFill"]).map_or("font-color".into(), hex);
        let _ = write!(a, " style:text-underline-style=\"{}\" style:text-underline-type=\"{}\" style:text-underline-width=\"{}\" style:text-underline-color=\"{line}\"", u.1, u.2, u.3);
        if u.0 == "words" {
            a += " style:text-underline-mode=\"skip-white-space\"";
        }
    }
    a += match attr("strike") {
        None | Some("noStrike") => "",
        Some("dblStrike") => " style:text-line-through-style=\"solid\" style:text-line-through-type=\"double\"",
        _ => " style:text-line-through-style=\"solid\" style:text-line-through-type=\"single\"",
    };
    a += match attr("cap") {
        Some("all") => " fo:text-transform=\"uppercase\"",
        Some("small") => " fo:font-variant=\"small-caps\"",
        _ => "",
    };
    if let Some(p) = number("spc").filter(|p| *p != 0.) {
        let _ = write!(a, " fo:letter-spacing=\"{}pt\"", short((p / 100.).clamp(-400., 400.)));
    }
    if let Some(b) = number("baseline").map(|b| (b / 1000.).round().clamp(-100., 100.)).filter(|b| *b != 0.) {
        let _ = write!(a, " style:text-position=\"{b}% 66%\"");
    }
    if let Some(c) = color(&["highlight"]) {
        let _ = write!(a, " fo:background-color=\"{}\"", hex(c));
    }
    // Without a font, it has that of the theme: LibreOffice would give it one of its own.
    let face = match f.and_then(|f| f.child("latin")).and_then(|l| l.attr("typeface")) {
        Some(t) if t.starts_with("+mj") => &theme.major,
        Some(t) if !t.starts_with('+') => t,
        None if major => &theme.major,
        _ => &*theme.minor,
    };
    if !face.is_empty() {
        let _ = write!(a, " fo:font-family=\"{}\"", escaped(face));
    }
    a
}

/// The properties of a paragraph whose first letters have that size. In a list, the margin is that of the list.
pub fn paragraph(p: Option<&Node>, size: f64, listed: bool) -> String {
    let align = match p.and_then(|p| p.attr("algn")) {
        Some("ctr") => "center",
        Some("r") => "end",
        Some("just" | "dist") => "justify",
        _ => "start",
    };
    let mut a = format!(" fo:text-align=\"{align}\"");
    let Some(p) = p else { return a };
    for (k, name) in [("marL", "margin-left"), ("indent", "text-indent"), ("marR", "margin-right")] {
        if let Some(v) = length(p, k).filter(|v| *v != 0. && !(listed && k != "marR")) {
            let _ = write!(a, " fo:{name}=\"{}\"", cm(v));
        }
    }
    let said = |k: &str, unit: &str| p.path(&[k, unit]).and_then(|v| v.num::<f64>("val")).filter(|v| v.is_finite() && *v >= 0.);
    if let Some(v) = said("lnSpc", "spcPct").filter(|v| *v != 100_000.) {
        let _ = write!(a, " fo:line-height=\"{}%\"", short((v / 1000.).clamp(1., 10_000.)));
    } else if let Some(v) = said("lnSpc", "spcPts") {
        let _ = write!(a, " fo:line-height=\"{}pt\"", short((v / 100.).clamp(1., 2000.)));
    }
    for (k, side) in [("spcBef", "top"), ("spcAft", "bottom")] {
        // Those in per cent do not exist here.
        if let Some(v) = said(k, "spcPts").map(|v| v / 100.).or_else(|| said(k, "spcPct").map(|v| v / 100_000. * size)).filter(|v| *v > 0.) {
            let _ = write!(a, " fo:margin-{side}=\"{}pt\"", short(v.min(2000.)));
        }
    }
    a
}

/// The level of a list style with the bullet or the number of a paragraph, if it has one.
pub fn list(p: Option<&Node>, theme: &Theme) -> Option<String> {
    let p = p?;
    let (left, first) = (length(p, "marL").unwrap_or(0.), length(p, "indent").unwrap_or(0.));
    let place = format!("<style:list-level-properties text:space-before=\"{}\" text:min-label-width=\"{}\"/>", cm((left + first).max(0.)), cm((-first).max(0.)));
    let color = p.child("buClr").and_then(|c| theme.color_dml(c)).map_or(String::new(), |c| format!(" fo:color=\"{}\"", hex(c)));
    let size = p.path(&["buSzPct"]).and_then(|s| s.num::<f64>("val")).filter(|v| v.is_finite()).map_or(String::new(), |v| format!(" fo:font-size=\"{}%\"", short((v / 1000.).clamp(1., 400.))));
    if let Some(c) = p.child("buChar").and_then(|b| b.attr("char")).and_then(|c| c.chars().next()) {
        let font = p.child("buFont").and_then(|f| f.attr("typeface")).filter(|f| !f.starts_with('+')).map_or(String::new(), |f| format!(" fo:font-family=\"{}\"", escaped(f)));
        return Some(format!("<text:list-level-style-bullet text:level=\"1\" text:bullet-char=\"{}\">{place}<style:text-properties{font}{color}{size}/></text:list-level-style-bullet>", escaped(&c.to_string())));
    }
    let n = p.child("buAutoNum")?;
    let (kind, before, after) = numbering(n.attr("type").unwrap_or("arabicPeriod"));
    let start = n.num::<u32>("startAt").unwrap_or(1).clamp(1, 32_767);
    Some(format!("<text:list-level-style-number text:level=\"1\" style:num-format=\"{kind}\" style:num-prefix=\"{before}\" style:num-suffix=\"{after}\" text:start-value=\"{start}\">{place}<style:text-properties{color}{size}/></text:list-level-style-number>"))
}

/// Finds a property by its name.
type Of<'a> = dyn Fn(&str) -> Option<String> + 'a;

/// The `rPr` of some letters, or the `endParaRPr` of a paragraph, without its end. `paint`: that of the whole shape.
/// `usual`: the automatic colour.
pub fn read_letters(tag: &str, of: &Of, paint: Option<&str>, usual: &str, find: &Find) -> String {
    let size = of("font-size").and_then(|s| points(&s)).filter(|s| *s > 0.).unwrap_or(18.).clamp(1., 400.);
    let mut o = format!("<a:{tag} sz=\"{}\"", (size * 100.).round() as i64);
    if of("font-weight").is_some_and(|w| w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600)) {
        o += " b=\"1\"";
    }
    if of("font-style").is_some_and(|w| w == "italic" || w == "oblique") {
        o += " i=\"1\"";
    }
    let line = of("text-underline-style").filter(|w| w != "none");
    if let Some(u) = &line {
        let double = of("text-underline-type").as_deref() == Some("double");
        let heavy = matches!(of("text-underline-width").as_deref(), Some("bold" | "thick"));
        let words = of("text-underline-mode").as_deref() == Some("skip-white-space") && u == "solid" && !double && !heavy;
        let same = |x: &&(&str, &str, &str, &str)| x.1 == u && (x.2 == "double") == double;
        let kind = UNDERLINES.iter().filter(same).find(|x| (x.3 == "bold") == heavy).or_else(|| UNDERLINES.iter().find(same)).or_else(|| UNDERLINES.iter().find(|x| x.1 == u)).map_or("sng", |x| x.0);
        let _ = write!(o, " u=\"{}\"", if words { "words" } else { kind });
    }
    if of("text-line-through-style").is_some_and(|w| w != "none") {
        o += if of("text-line-through-type").as_deref() == Some("double") { " strike=\"dblStrike\"" } else { " strike=\"sngStrike\"" };
    }
    if of("font-variant").as_deref() == Some("small-caps") {
        o += " cap=\"small\"";
    } else if of("text-transform").as_deref() == Some("uppercase") {
        o += " cap=\"all\"";
    }
    if let Some(p) = of("letter-spacing").and_then(|v| points(&v)).filter(|p| *p != 0.) {
        let _ = write!(o, " spc=\"{}\"", (p.clamp(-400., 400.) * 100.).round() as i64);
    }
    let rise = of("text-position").map_or(0, |v| crate::slides::read_odp::rise(&v).clamp(-100, 100));
    if rise != 0 {
        let _ = write!(o, " baseline=\"{}\"", rise * 1000);
    }
    o.push('>');
    let solid = |c: &str| format!("<a:solidFill><a:srgbClr val=\"{c}\"/></a:solidFill>");
    let color = |k: &str| of(k).as_deref().and_then(color_hex);
    o += &paint.map_or_else(|| solid(&color("color").unwrap_or_else(|| usual.into())), String::from);
    if let Some(c) = color("background-color") {
        let _ = write!(o, "<a:highlight><a:srgbClr val=\"{c}\"/></a:highlight>");
    }
    if let Some(c) = color("text-underline-color").filter(|_| line.is_some()) {
        let _ = write!(o, "<a:uFill>{}</a:uFill>", solid(&c));
    }
    if let Some(f) = of("font-family").or_else(|| of("font-name").and_then(|n| find("font", &n, "", ""))) {
        let _ = write!(o, "<a:latin typeface=\"{}\"/>", escaped(f.trim_matches('\'')));
    }
    o
}

/// Where a paragraph is inside the lists: the style of its list and its level, from 1.
pub struct Listed<'a> {
    pub style: &'a str,
    pub level: usize,
}
/// The paragraphs of a text, also those of its lists. Of an item with several, only the first has a bullet.
pub fn paragraphs<'a>(n: &'a Node, list: Option<(&'a str, usize)>, o: &mut Vec<(&'a Node, Option<Listed<'a>>)>) {
    let mut first = true;
    for h in &n.children {
        if o.len() >= 2000 {
            return;
        }
        match &*h.name {
            "p" | "h" => {
                o.push((h, list.filter(|_| first && n.is("list-item")).map(|(style, level)| Listed { style, level })));
                first = false;
            }
            "list" => {
                let style = h.attr("style-name").or(list.map(|l| l.0)).unwrap_or("");
                h.children.iter().filter(|i| i.is("list-item") || i.is("list-header")).for_each(|i| paragraphs(i, Some((style, list.map_or(1, |l| (l.1 + 1).min(10)))), o));
            }
            _ => {}
        }
    }
}

/// The `pPr` of a paragraph.
pub fn read_paragraph(of: &Of, align: &str, list: Option<&Listed>, find: &Find) -> String {
    let emu = |v: f64| (v.clamp(-2000., 2000.) * EMU).round() as i64;
    let length = |k: &str| of(k).and_then(|v| points(&v)).filter(|v| v.is_finite());
    let level = list.map(|l| l.level.to_string());
    let in_list = |k: &str| list.and_then(|l| find("list", l.style, level.as_deref()?, k));
    let kind = in_list("");
    let (mut left, mut first) = (length("margin-left").unwrap_or(0.), length("text-indent").unwrap_or(0.));
    if kind.is_some() {
        let of = |k: &str| in_list(k).and_then(|v| points(&v));
        (left, first) = match of("margin-left") {
            Some(m) => (m, of("text-indent").unwrap_or(0.)),
            None => {
                let width = of("min-label-width").unwrap_or(0.);
                (of("space-before").unwrap_or(0.) + width, -width)
            }
        };
    }
    let mut a = String::from("<a:pPr");
    for (k, v) in [("marL", left.max(0.)), ("marR", length("margin-right").unwrap_or(0.).max(0.)), ("indent", first)] {
        if emu(v) != 0 {
            let _ = write!(a, " {k}=\"{}\"", emu(v));
        }
    }
    let _ = write!(a, " algn=\"{align}\">");
    match of("line-height") {
        Some(v) if v.ends_with('%') => {
            if let Some(p) = v.trim_end_matches('%').trim().parse::<f64>().ok().filter(|p| p.is_finite() && *p > 0. && *p != 100.) {
                let _ = write!(a, "<a:lnSpc><a:spcPct val=\"{}\"/></a:lnSpc>", (p.min(10_000.) * 1000.).round() as i64);
            }
        }
        v => {
            if let Some(p) = v.and_then(|v| points(&v)).or_else(|| length("line-height-at-least")).filter(|p| p.is_finite() && *p > 0.) {
                let _ = write!(a, "<a:lnSpc><a:spcPts val=\"{}\"/></a:lnSpc>", (p.min(1584.) * 100.).round() as i64);
            }
        }
    }
    for (k, name) in [("margin-top", "spcBef"), ("margin-bottom", "spcAft")] {
        if let Some(p) = length(k).filter(|p| *p > 0.) {
            let _ = write!(a, "<a:{name}><a:spcPts val=\"{}\"/></a:{name}>", (p.min(1584.) * 100.).round() as i64);
        }
    }
    let color = in_list("color").as_deref().and_then(color_hex).map_or(String::new(), |c| format!("<a:buClr><a:srgbClr val=\"{c}\"/></a:buClr>"));
    let size = in_list("font-size").and_then(|v| v.strip_suffix('%')?.parse::<f64>().ok()).filter(|v| (25. ..=400.).contains(v) && *v != 100.).map_or(String::new(), |v| format!("<a:buSzPct val=\"{}\"/>", (v * 1000.) as i64));
    match kind.as_deref() {
        Some("list-level-style-bullet") => {
            if let Some(c) = in_list("bullet-char").and_then(|c| c.chars().next()) {
                let font = in_list("font-family").map_or(String::new(), |f| format!("<a:buFont typeface=\"{}\"/>", escaped(f.trim_matches('\''))));
                let _ = write!(a, "{color}{size}{font}<a:buChar char=\"{}\"/>", escaped(&c.to_string()));
            }
        }
        Some("list-level-style-number") => {
            if let Some(f) = in_list("num-format").filter(|f| !f.is_empty()) {
                let base = match &*f {
                    "a" => "alphaLc",
                    "A" => "alphaUc",
                    "i" => "romanLc",
                    "I" => "romanUc",
                    _ => "arabic",
                };
                let end = match (in_list("num-prefix").as_deref(), in_list("num-suffix").as_deref()) {
                    (Some("("), Some(")")) => "ParenBoth",
                    (_, Some(")")) => "ParenR",
                    (_, None | Some("")) if base == "arabic" => "Plain",
                    _ => "Period",
                };
                let start = in_list("start-value").and_then(|v| v.parse::<u32>().ok()).filter(|v| (2..=32_767).contains(v)).map_or(String::new(), |v| format!(" startAt=\"{v}\""));
                let _ = write!(a, "{color}{size}<a:buAutoNum type=\"{base}{end}\"{start}/>");
            }
        }
        _ => {}
    }
    a + "</a:pPr>"
}

#[cfg(test)]
mod tests {
    use super::super::shapes::xlsx;
    use ooxml::xml::Node;

    #[test]
    fn letters_without_a_colour_are_seen_over_the_fill() {
        let m = Node::read(b"<custom-shape style-name=\"g\" width=\"3cm\" height=\"2cm\"><p>One</p></custom-shape>").unwrap();
        for (fill, is) in [("#4472c4", "FFFFFF"), ("#f2f2f2", "000000")] {
            let r = xlsx(&m, &|family, _, _, k| (family == "graphic" && k == "fill-color").then(|| fill.to_string())).unwrap();
            let run = &r.xml[r.xml.find("<a:rPr").unwrap()..];
            assert!(run.contains(is), "{fill}: {run}");
        }
    }
    /// Lists inside lists have an end, and what is written is a number.
    #[test]
    fn odd_lists_and_lengths() {
        let deep = format!("<custom-shape width=\"3cm\" height=\"2cm\">{}<p>One</p>{}</custom-shape>", "<list><list-item>".repeat(40), "</list-item></list>".repeat(40));
        let odd = |_: &str, _: &str, _: &str, k: &str| Some(if k.is_empty() { "list-level-style-number".to_string() } else { "1e300cm".into() });
        for find in [&odd as &super::Find, &|_, _, _, _| Some("NaNpt".into())] {
            let r = xlsx(&Node::read(deep.as_bytes()).unwrap(), find).unwrap();
            assert!(r.xml.contains("One") && !r.xml.contains("NaN\"") && !r.xml.contains("inf"), "{}", r.xml);
        }
    }
}
