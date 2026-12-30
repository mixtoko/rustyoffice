//! Fills of the shapes over the cells of a sheet: `xdr:sp` and `draw:custom-shape` say them with
//! the same words as those of a slide.
use super::dom::{self, Xml};
use super::model::{Color, Gradient, Hatch, Rect};
use super::{hatch, pictures, read_odp, read_pptx, write_odp, write_pptx};
use ooxml::theme::Theme;
use ooxml::xml::Node;
use std::collections::BTreeMap;
use std::fmt::Write;

/// A property of `style:graphic-properties`, without its prefix.
type Prop<'a> = dyn Fn(&str) -> Option<String> + 'a;
/// A `draw:gradient`, `draw:opacity` or `draw:hatch` by its name, as [`written`] leaves it.
type Named<'a> = dyn Fn(&str, &str) -> Option<String> + 'a;

/// One of those that have a name, which it takes from what it says.
fn place(named: &mut BTreeMap<String, String>, kind: &str, inside: &str) -> String {
    let name = format!("{}_{:016x}", if kind == "opacity" { "Transparencia" } else { "Fondo" }, ooxml::fingerprint(inside.as_bytes()));
    named.entry(name.clone()).or_insert_with(|| format!("<draw:{kind} draw:name=\"{name}\" {inside}</draw:{kind}>"));
    name
}
/// The lines that stand for a pattern of dots, bricks or checks, as LibreOffice chooses them.
fn dotted(prst: &str) -> (f32, i64, u8) {
    let (angle, hundredths, lines) = match prst {
        "pct5" => (45., 25, 1),
        "pct10" | "divot" => (45., 20, 1),
        "pct20" => (45., 25, 2),
        "pct25" | "openDmnd" => (45., 20, 2),
        "pct30" => (45., 18, 2),
        "pct40" | "weave" | "lgConfetti" => (45., 15, 2),
        "pct60" => (45., 13, 3),
        "pct70" => (45., 11, 3),
        "pct75" => (45., 10, 3),
        "pct80" => (45., 7, 3),
        "pct90" => (45., 5, 3),
        "horzBrick" => (0., 30, 2),
        "diagBrick" | "dotDmnd" => (45., 30, 2),
        "smCheck" => (45., 5, 2),
        "lgCheck" | "solidDmnd" => (45., 10, 2),
        "dotGrid" => (0., 40, 2),
        "sphere" => (0., 10, 3),
        "plaid" => (0., 15, 3),
        "trellis" | "smConfetti" => (45., 8, 2),
        "zigZag" => (0., 8, 1),
        "wave" => (0., 10, 1),
        "shingle" => (135., 15, 1),
        _ => (45., 13, 2),
    };
    (angle, hundredths * 3600, lines)
}
/// The name of the lines of a pattern: it says which one it is, and what the lines were, to know it again.
fn pattern_name(prst: &str, h: &Hatch) -> String {
    let prst: String = prst.chars().filter(char::is_ascii_alphanumeric).take(20).collect();
    format!("Trama_{prst}_{:016x}", ooxml::fingerprint(hatch::odf_def("", h).as_bytes()))
}
/// The pattern that some lines stand for, if nobody has changed them.
fn pattern_of<'a>(name: &'a str, h: &Hatch) -> Option<&'a str> {
    let prst = name.strip_prefix("Trama_")?.split_once('_')?.0;
    (!prst.is_empty() && pattern_name(prst, h) == name).then_some(prst)
}
/// The attributes of the fill of an `spPr` that has a gradient or a pattern; those of one colour are not for this.
pub(crate) fn to_odf(sp: &Node, theme: &Theme, b: &Rect, named: &mut BTreeMap<String, String>) -> Option<String> {
    if let Some(f) = sp.child("gradFill") {
        let g = Gradient { stays: matches!(f.attr("rotWithShape"), Some("0" | "false")), ..read_pptx::gradient(f, theme, None)? };
        let (w, h) = b.around();
        // Programs that know of no gradients take the first colour.
        let plain = write_odp::hex(g.stops.first()?.1.rgb);
        let (d, veil) = write_odp::gradient_parts(&g.on_page(b).circle_to_odf(w as i64, h as i64), None)?;
        let mut o = format!(" draw:fill=\"gradient\" draw:fill-color=\"{plain}\" draw:fill-gradient-name=\"{}\"", place(named, "gradient", &d));
        match veil {
            Some(Ok(d)) => _ = write!(o, " draw:opacity=\"100%\" draw:opacity-name=\"{}\"", place(named, "opacity", &d)),
            Some(Err(a)) => _ = write!(o, " draw:opacity=\"{a}%\""),
            None => {}
        }
        return Some(o);
    }
    let f = sp.child("pattFill")?;
    let of = |k: &str| f.child(k).and_then(|x| read_pptx::color(theme, x, None));
    let (fg, bg) = (of("fgClr").unwrap_or(Color::from_rgb(0)), of("bgClr").filter(|c| c.alpha > 0.));
    let prst = f.attr("prst").unwrap_or("");
    let h = hatch::from_pattern(prst, fg, bg, None).unwrap_or_else(|| {
        let (angle, distance, lines) = dotted(prst);
        Hatch { color: fg, background: bg, angle, distance, lines }
    });
    let name = pattern_name(prst, &h);
    named.entry(name.clone()).or_insert_with(|| hatch::odf_def(&name, &h));
    let under = bg.map_or("false".into(), |c| format!("true\" draw:fill-color=\"{}", write_odp::hex(c.rgb)));
    let see = bg.filter(|c| c.alpha < 0.999).map_or(String::new(), |c| format!(" draw:opacity=\"{}%\"", crate::percent(c.alpha as f64)));
    Some(format!(" draw:fill=\"hatch\" draw:fill-hatch-name=\"{name}\" draw:fill-hatch-solid=\"{under}\"{see}"))
}
/// The attributes of the fill of one that has a picture. `path`: where it is in the ODS; `own`: its size.
pub(crate) fn picture_to_odf(f: &Node, b: &Rect, path: &str, own: Option<(i64, i64)>, named: &mut BTreeMap<String, String>) -> String {
    let area = if matches!(f.attr("rotWithShape"), Some("0" | "false")) { pictures::around(b) } else { [b.w, b.h] };
    let tile = f.child("tile").map(|t| pictures::from_pptx(t, own)).or_else(|| pictures::once(f.path(&["stretch", "fillRect"])?, area));
    let name = place(named, "fill-image", &format!("xlink:href=\"{}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\">", dom::xml_escape(path)));
    let see = f.path(&["blip", "alphaModFix"]).and_then(|a| a.num::<f32>("amt")).filter(|a| (0. ..99_900.).contains(a)).map_or(String::new(), |a| format!(" draw:opacity=\"{}%\"", crate::percent(a as f64 / 100_000.)));
    format!(" draw:fill=\"bitmap\" draw:fill-image-name=\"{name}\"{see}{}", pictures::to_odf(tile.as_ref(), None, b))
}
/// The place of a fill with a picture, that is not known until the pictures are read.
pub(crate) const PICTURE: &str = "<a:blipFill/>";
/// What goes there, with the relationship of the picture and its size.
pub(crate) fn picture_from_odf(prop: &Prop, b: &Rect, rel: &str, own: Option<(i64, i64)>) -> String {
    // What names the picture says nothing of how it is.
    let own_name = |k: &str| prop(k.split_once(':').map_or(k, |k| k.1));
    let tile = pictures::from_odf(&own_name, own).map(|mut t| {
        let sides = ["draw:fill-image-width", "draw:fill-image-height"].map(|k| (k, own_name(k)));
        pictures::parts(&mut t, b, |k| sides.iter().find(|s| s.0 == k)?.1.as_deref());
        t
    });
    write_pptx::blip_fill(rel, tile.as_ref(), alpha_of(prop), Some(pictures::around(b)))
}
fn alpha_of(prop: &Prop) -> f32 {
    prop("opacity").and_then(|v| v.trim().strip_suffix('%')?.trim().parse::<f32>().ok()).filter(|a| a.is_finite()).map_or(1., |a| (a / 100.).clamp(0., 1.))
}
/// One with a name as [`from_odf`] reads it: the sheets are read without prefixes.
pub(crate) fn written(n: &Node) -> String {
    let mut o = format!("<draw:{} xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\"", n.name);
    let say = |o: &mut String, n: &Node, prefix: &dyn Fn(&str) -> &'static str| {
        for k in ["style", "start-color", "end-color", "start-intensity", "end-intensity", "start", "end", "angle", "border", "cx", "cy", "color", "distance", "rotation", "offset", "color-value", "stop-opacity"] {
            if let Some(v) = n.attr(k) {
                let _ = write!(o, " {}:{k}=\"{}\"", prefix(k), dom::xml_escape(v));
            }
        }
    };
    say(&mut o, n, &|_| "draw");
    o.push('>');
    for s in n.children.iter().filter(|s| s.is("gradient-stop") || s.is("opacity-stop")).take(50) {
        let _ = write!(o, "<loext:{}", s.name);
        say(&mut o, s, &|k| if k == "color-value" { "loext" } else { "svg" });
        o += "/>";
    }
    let _ = write!(o, "</draw:{}>", n.name);
    o
}
/// The fill in OOXML of a shape that has a gradient, a hatch or a transparency that changes.
pub(crate) fn from_odf(prop: &Prop, named: &Named, b: &Rect) -> Option<String> {
    let of = |k: &str, kind: &str| dom::read(named(kind, &prop(k)?)?.as_bytes()).ok();
    let alpha = alpha_of(prop);
    let color = || prop("fill-color").and_then(|c| read_odp::color(&c)).unwrap_or(0x729FCF);
    let mut x = Xml::default();
    match prop("fill").as_deref() {
        Some("hatch") => {
            let under = (prop("fill-hatch-solid").as_deref() == Some("true")).then(|| Color { rgb: color(), alpha, auto: false });
            let (h, name) = (hatch::from_odf(&of("fill-hatch-name", "hatch")?, under), prop("fill-hatch-name")?);
            write_pptx::pattern(&mut x, &h, pattern_of(&name, &h));
        }
        Some("bitmap") => return prop("fill-image-name").and_then(|n| named("fill-image", &n)).map(|_| PICTURE.into()),
        fill => {
            let veil = prop("opacity-name").filter(|n| !n.is_empty()).and_then(|_| of("opacity-name", "opacity"));
            let mut g = match (fill, veil) {
                (Some("gradient"), v) => {
                    let mut g = read_odp::gradient(&of("fill-gradient-name", "gradient")?, alpha);
                    if let Some(v) = v {
                        read_odp::veil(&mut g, read_odp::see_through(&v, 0));
                    }
                    g
                }
                (_, Some(v)) => read_odp::see_through(&v, color()),
                _ => return None,
            };
            let (w, h) = b.around();
            g.circle_from_odf(w as i64, h as i64);
            write_pptx::gradient(&mut x, &g.in_shape(b));
        }
    }
    Some(x.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dots and bricks are lines in ODF, as LibreOffice writes them, and themselves again on the way back.
    #[test]
    fn patterns_there_and_back() {
        let theme = Theme::default();
        let b = Rect { w: 900_000, h: 600_000, ..Default::default() };
        for prst in ["pct5", "pct50", "pct90", "horzBrick", "diagBrick", "smCheck", "weave", "wave", "wdUpDiag", "dkHorz", "diagCross"] {
            let x = format!("<spPr><pattFill prst=\"{prst}\"><fgClr><srgbClr val=\"C00000\"/></fgClr><bgClr><srgbClr val=\"FFFF99\"/></bgClr></pattFill></spPr>");
            let mut named = BTreeMap::new();
            let said = to_odf(&Node::read(x.as_bytes()).unwrap(), &theme, &b, &mut named).unwrap();
            let (name, d) = named.into_iter().next().unwrap();
            assert!(said.contains("draw:fill=\"hatch\"") && said.contains(&name) && said.contains("#ffff99"), "{said}");
            let back = |d: &str| from_odf(&|k| Some(match k { "fill" => "hatch", "fill-hatch-solid" => "true", "fill-color" => "#ffff99", "fill-hatch-name" => &name, _ => return None }.into()), &|_, _| Some(d.replace("<draw:hatch", "<draw:hatch xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\"")), &b).unwrap();
            assert!(back(&d).contains(&format!("prst=\"{prst}\"")) && back(&d).contains("C00000"), "{}", back(&d));
            // With other lines it is no longer that one.
            let other = back(&d.replace("#c00000", "#00c000"));
            assert!(!other.contains(prst) || hatch::of_preset(prst).is_some(), "{other}");
        }
    }
}
