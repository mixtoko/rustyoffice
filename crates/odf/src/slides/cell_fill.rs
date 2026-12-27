//! Fills and effects of the shapes over the cells of a sheet: `xdr:sp` and `draw:custom-shape` say them with
//! the same words as those of a slide.
use super::dom::{self, El, Xml};
use super::model::{Color, Gradient, Rect};
use super::{hatch, look, read_odp, read_pptx, write_odp, write_pptx};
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
    let Some(h) = hatch::from_pattern(prst, fg, bg, None) else {
        // Dots and bricks are the colour that they look like from afar.
        let part = prst.strip_prefix("pct").and_then(|p| p.parse::<f64>().ok()).filter(|p| (0. ..=100.).contains(p)).unwrap_or(50.) / 100.;
        let c = bg.map_or(fg.rgb & 0xFF_FFFF, |b| ooxml::theme::mix(b.rgb & 0xFF_FFFF, fg.rgb & 0xFF_FFFF, part));
        return Some(format!(" draw:fill=\"solid\" draw:fill-color=\"{}\"", write_odp::hex(c)));
    };
    let name = format!("Trama_{:016x}", ooxml::fingerprint(hatch::odf_def("", &h).as_bytes()));
    named.entry(name.clone()).or_insert_with(|| hatch::odf_def(&name, &h));
    let under = bg.map_or("false".into(), |c| format!("true\" draw:fill-color=\"{}", write_odp::hex(c.rgb)));
    let see = bg.filter(|c| c.alpha < 0.999).map_or(String::new(), |c| format!(" draw:opacity=\"{}%\"", (c.alpha * 100.).round()));
    Some(format!(" draw:fill=\"hatch\" draw:fill-hatch-name=\"{name}\" draw:fill-hatch-solid=\"{under}\"{see}"))
}
/// The shadow, the glow and the soft edges of an `spPr`.
pub(crate) fn effects_to_odf(sp: &Node, theme: &Theme) -> String {
    let Some(e) = sp.child("effectLst") else { return String::new() };
    let radius = |k: &str| e.child(k).and_then(|n| n.num::<i64>("rad")).filter(|r| *r > 0).map(|r| r.min(36_000_000));
    let glow = radius("glow").and_then(|r| Some((read_pptx::color(theme, e.child("glow")?, None)?, r)));
    look::odf_style(&look::Look { shadow: look::shadow_of(sp, theme), glow, soft: radius("softEdge"), ..Default::default() }, false)
}
/// Those that go in an `a:effectLst`, which comes whole.
pub(crate) fn effects_from_odf(prop: &Prop) -> String {
    const SAID: [&str; 11] = ["draw:shadow", "draw:shadow-color", "draw:shadow-opacity", "draw:shadow-offset-x", "draw:shadow-offset-y", "loext:shadow-blur", "loext:glow-radius", "loext:glow-color", "loext:glow-transparency", "loext:softedge-radius", "loext:glow-text-radius"];
    let said = SAID.map(|k| k.split_once(':').and_then(|k| prop(k.1)));
    let l = look::from_odf(&El::new("draw:custom-shape"), |k| said[SAID.iter().position(|s| *s == k)?].as_deref());
    look::pptx_effects(&look::Look { shadow: l.shadow, glow: l.glow, soft: l.soft, ..Default::default() })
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
    let alpha = prop("opacity").and_then(|v| v.trim().strip_suffix('%')?.trim().parse::<f32>().ok()).filter(|a| a.is_finite()).map_or(1., |a| (a / 100.).clamp(0., 1.));
    let color = || prop("fill-color").and_then(|c| read_odp::color(&c)).unwrap_or(0x729FCF);
    let mut x = Xml::default();
    match prop("fill").as_deref() {
        Some("hatch") => {
            let under = (prop("fill-hatch-solid").as_deref() == Some("true")).then(|| Color { rgb: color(), alpha, auto: false });
            write_pptx::pattern(&mut x, &hatch::from_odf(&of("fill-hatch-name", "hatch")?, under));
        }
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
